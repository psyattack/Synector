use std::collections::{HashMap, HashSet};
use std::time::Instant;

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};

use crate::models::Rule;

/// How late an exact-time schedule still counts as on time. The scheduler ticks once a second, so
/// the window covers a delayed tick without turning a start-up or a wake-up into a catch-up run.
const EXACT_WINDOW: chrono::TimeDelta = chrono::TimeDelta::seconds(2);

/// Outcome of a calendar schedule check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ScheduleDue {
    /// Not the moment yet, or the rule already ran for this period.
    NotDue,
    /// The scheduled moment is here.
    Due,
    /// The exact-time window closed without a run: this occurrence is skipped.
    Missed,
}

/// Scheduler admission clocks. `rule_last_triggered` stays on [`DaemonEngine`] because the
/// daemon's hotkey-toggle path stamps it; the tick-level retry throttle and the
/// resource-threshold dwell tracker live here.
#[derive(Default)]
pub(super) struct Scheduler {
    /// Instant of the last scheduler *attempt* (accepted or rejected). It only throttles
    /// tick-level retries so a rejected run is not retried every 250 ms; the cooldown gate
    /// reads `rule_last_triggered`, which is stamped when a run is accepted.
    pub(super) last_attempt: HashMap<String, Instant>,
    /// The period (a date or a year-month) a rule's exact-time occurrence was last reported
    /// missed in, so one skipped occurrence logs once instead of every tick until the period ends.
    missed: HashMap<String, String>,
    /// Since when each `(rule, pid)` pair has been above its resource thresholds.
    resource_since: HashMap<(String, u32), Instant>,
}

impl Scheduler {
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// Drops every admitted-run clock of a rule that no longer exists.
    pub(super) fn forget_rule(&mut self, rule_id: &str) {
        self.last_attempt.remove(rule_id);
        self.missed.remove(rule_id);
        self.resource_since
            .retain(|(id, _), _| id.as_str() != rule_id);
    }

    /// Reports whether this period's exact-time miss still needs a log line.
    pub(super) fn first_miss(&mut self, rule_id: &str, period: &str) -> bool {
        match self.missed.get(rule_id) {
            Some(reported) if reported == period => false,
            _ => {
                self.missed.insert(rule_id.to_string(), period.to_string());
                true
            }
        }
    }

    /// Interval schedules. A persisted `last_executed_at` seeds the accepted-run clock so the
    /// next run happens one interval later, and a rejected attempt is retried once per
    /// interval instead of every tick. Returns whether a run is due now.
    pub(super) fn interval_due(
        &mut self,
        rule: &Rule,
        last_triggered: &mut HashMap<String, Instant>,
        now_instant: Instant,
        now_local: chrono::DateTime<chrono::Local>,
        interval: u64,
        target_datetime: Option<&str>,
    ) -> bool {
        if interval == 0 {
            return false;
        }

        // If a specific first execution date & time is set, ensure current time >= target.
        if let Some(target) = target_datetime {
            let cur_datetime = now_local.format("%Y-%m-%d %H:%M:%S").to_string();
            let target_cmp = if target.len() == 16 {
                format!("{target}:00")
            } else {
                target.to_string()
            };
            if cur_datetime < target_cmp && !last_triggered.contains_key(&rule.id) {
                return false;
            }
        }

        let interval_due = match last_triggered.get(&rule.id) {
            Some(last) => last.elapsed().as_secs() >= interval,
            None => {
                if let Some(last_str) = &rule.last_executed_at {
                    match chrono::NaiveDateTime::parse_from_str(last_str, "%Y-%m-%d %H:%M:%S") {
                        Ok(last_dt) => {
                            let elapsed_secs = now_local
                                .naive_local()
                                .signed_duration_since(last_dt)
                                .num_seconds();
                            if elapsed_secs >= 0 && (elapsed_secs as u64) < interval {
                                // Seed the in-memory clock from the persisted run so the next
                                // one happens one interval later. This is not a trigger: the
                                // cooldown keeps measuring the last accepted run.
                                let virtual_start = now_instant
                                    - std::time::Duration::from_secs(elapsed_secs as u64);
                                last_triggered.insert(rule.id.clone(), virtual_start);
                                false
                            } else {
                                true
                            }
                        }
                        Err(_) => target_datetime.is_some(),
                    }
                } else if target_datetime.is_some() {
                    true
                } else {
                    // No run yet: the first tick starts the interval clock and later ticks
                    // measure the interval from that attempt.
                    match self.last_attempt.get(&rule.id).copied() {
                        Some(attempt) => attempt.elapsed().as_secs() >= interval,
                        None => {
                            self.last_attempt.insert(rule.id.clone(), now_instant);
                            false
                        }
                    }
                }
            }
        };

        // A rejected attempt is retried once per interval, not every 250 ms tick.
        let retry_throttled = last_triggered.contains_key(&rule.id)
            && self
                .last_attempt
                .get(&rule.id)
                .is_some_and(|attempt| attempt.elapsed().as_secs() < interval);

        if interval_due && !retry_throttled {
            self.last_attempt.insert(rule.id.clone(), now_instant);
            true
        } else {
            false
        }
    }

    /// Daily schedules: due after `daily_time` on a configured weekday, once per day, with
    /// rejected attempts retried after a short suppression window. In exact-time mode the run is
    /// due only inside [`EXACT_WINDOW`] after the target; a later tick reports the day as missed.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn daily_due(
        &mut self,
        rule: &Rule,
        now_instant: Instant,
        now_local: chrono::DateTime<chrono::Local>,
        daily_time: &str,
        days_of_week: &[u8],
        exact: bool,
    ) -> ScheduleDue {
        let current_dow = now_local.weekday().number_from_monday() as u8;
        if !days_of_week.is_empty() && !days_of_week.contains(&current_dow) {
            return ScheduleDue::NotDue;
        }

        let today = now_local.format("%Y-%m-%d").to_string();
        let already_executed_today = rule
            .last_executed_at
            .as_deref()
            .is_some_and(|ts| ts.starts_with(&today));
        let retry_suppressed = self
            .last_attempt
            .get(&rule.id)
            .is_some_and(|attempt| attempt.elapsed().as_secs() < 3);
        if already_executed_today || retry_suppressed {
            return ScheduleDue::NotDue;
        }

        let Some(target) = parse_time(daily_time)
            .map(|time| now_local.date_naive().and_time(time))
        else {
            return ScheduleDue::NotDue;
        };
        let now = now_local.naive_local();
        if now < target {
            return ScheduleDue::NotDue;
        }
        if exact && now - target > EXACT_WINDOW {
            return ScheduleDue::Missed;
        }

        // The accepted run stamps `rule_last_triggered`; stamping it here would make the
        // cooldown reject that very run.
        self.last_attempt.insert(rule.id.clone(), now_instant);
        ScheduleDue::Due
    }

    /// Monthly schedules: due from `day_of_month` at `daily_time` onward, once per month. In
    /// exact-time mode only that day's window counts; later days report the month as missed. A
    /// day the month does not have (the 31st in February) never arrives, as before.
    pub(super) fn monthly_due(
        rule: &Rule,
        now_local: chrono::DateTime<chrono::Local>,
        day_of_month: Option<u8>,
        daily_time: Option<&str>,
        exact: bool,
    ) -> ScheduleDue {
        let year_month = now_local.format("%Y-%m").to_string();
        let already_executed_this_month = rule
            .last_executed_at
            .as_deref()
            .is_some_and(|ts| ts.starts_with(&year_month));
        if already_executed_this_month {
            return ScheduleDue::NotDue;
        }

        let target_day = day_of_month.unwrap_or(1).clamp(1, 31);
        let Some(target_date) =
            NaiveDate::from_ymd_opt(now_local.year(), now_local.month(), u32::from(target_day))
        else {
            return ScheduleDue::NotDue;
        };
        let Some(time) = parse_time(daily_time.unwrap_or("12:00:00")) else {
            return ScheduleDue::NotDue;
        };
        let target = target_date.and_time(time);
        let now = now_local.naive_local();
        if now < target {
            return ScheduleDue::NotDue;
        }
        if exact && now - target > EXACT_WINDOW {
            return ScheduleDue::Missed;
        }
        ScheduleDue::Due
    }

    /// One-shot schedules: due from `target` onward until the run is accepted; a rejected run
    /// keeps the one-shot armed. In exact-time mode a target outside [`EXACT_WINDOW`] reports the
    /// one-shot as missed.
    pub(super) fn oneshot_due(
        rule: &Rule,
        last_triggered: &HashMap<String, Instant>,
        now_local: chrono::DateTime<chrono::Local>,
        target: &str,
        exact: bool,
    ) -> ScheduleDue {
        if last_triggered.contains_key(&rule.id) {
            return ScheduleDue::NotDue;
        }
        let Some(target) = parse_datetime(target) else {
            return ScheduleDue::NotDue;
        };
        let now = now_local.naive_local();
        if now < target {
            return ScheduleDue::NotDue;
        }
        if exact && now - target > EXACT_WINDOW {
            return ScheduleDue::Missed;
        }
        ScheduleDue::Due
    }

    /// Drops resource-threshold dwell entries for rules that were disabled or processes that
    /// disappeared, so the trigger restarts its dwell from a fresh sighting.
    pub(super) fn retain_resource_tracking(
        &mut self,
        active_rule_ids: &HashSet<&str>,
        active_pids: &HashSet<u32>,
    ) {
        self.resource_since.retain(|(rule_id, pid), _| {
            active_rule_ids.contains(rule_id.as_str()) && active_pids.contains(pid)
        });
    }

    /// Since when `(rule, pid)` has been above its thresholds; inserts `now` on first sight.
    pub(super) fn resource_since(&mut self, rule_id: &str, pid: u32, now: Instant) -> Instant {
        *self
            .resource_since
            .entry((rule_id.to_string(), pid))
            .or_insert(now)
    }

    pub(super) fn reset_resource_dwell(&mut self, rule_id: &str, pid: u32, now: Instant) {
        self.resource_since
            .insert((rule_id.to_string(), pid), now);
    }

    pub(super) fn clear_resource_dwell(&mut self, rule_id: &str, pid: u32) {
        self.resource_since.remove(&(rule_id.to_string(), pid));
    }

    pub(super) fn clear_resource_tracking(&mut self) {
        self.resource_since.clear();
    }

    pub(super) fn resource_tracking_is_empty(&self) -> bool {
        self.resource_since.is_empty()
    }
}

/// Parses a validated zero-padded `HH:MM` or `HH:MM:SS` schedule time.
fn parse_time(value: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(value, "%H:%M:%S")
        .or_else(|_| NaiveTime::parse_from_str(value, "%H:%M"))
        .ok()
}

/// Parses a validated `YYYY-MM-DD HH:MM[:SS]` one-shot target.
fn parse_datetime(value: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M"))
        .ok()
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Rule;

    /// A local wall-clock instant on a date far from any DST switch.
    fn local(hour: u32, minute: u32, second: u32) -> chrono::DateTime<chrono::Local> {
        chrono::NaiveDate::from_ymd_opt(2026, 6, 15)
            .and_then(|date| date.and_hms_opt(hour, minute, second))
            .expect("a valid test time")
            .and_local_timezone(chrono::Local)
            .earliest()
            .expect("the test time exists in the local zone")
    }

    fn rule(id: &str) -> Rule {
        Rule {
            id: id.to_string(),
            name: id.to_string(),
            ..Rule::default()
        }
    }

    #[test]
    fn exact_daily_fires_only_inside_the_window() {
        let r = rule("daily");
        let mut scheduler = Scheduler::default();
        let now = Instant::now();

        assert_eq!(
            scheduler.daily_due(&r, now, local(11, 59, 59), "12:00:00", &[], true),
            ScheduleDue::NotDue,
            "before the target is not due"
        );
        assert_eq!(
            scheduler.daily_due(&r, now, local(12, 0, 1), "12:00:00", &[], true),
            ScheduleDue::Due,
            "the tick after the target fires"
        );

        // A daemon that was not there for the target reports the day as missed.
        let mut scheduler = Scheduler::default();
        assert_eq!(
            scheduler.daily_due(&r, now, local(12, 0, 5), "12:00:00", &[], true),
            ScheduleDue::Missed
        );
        // The old behaviour still catches up.
        let mut scheduler = Scheduler::default();
        assert_eq!(
            scheduler.daily_due(&r, now, local(12, 0, 5), "12:00:00", &[], false),
            ScheduleDue::Due
        );
    }

    #[test]
    fn exact_daily_accepts_minutes_and_respects_weekdays_and_runs() {
        let r = rule("daily_hm");
        let mut scheduler = Scheduler::default();
        let now = Instant::now();
        let monday = local(12, 0, 1);
        let monday_dow = {
            use chrono::Datelike;
            monday.weekday().number_from_monday() as u8
        };

        assert_eq!(
            scheduler.daily_due(&r, now, monday, "12:00", &[monday_dow], true),
            ScheduleDue::Due,
            "an HH:MM target fires inside its window"
        );

        let mut scheduler = Scheduler::default();
        let other_day = monday_dow % 7 + 1;
        assert_eq!(
            scheduler.daily_due(&r, now, monday, "12:00", &[other_day], true),
            ScheduleDue::NotDue,
            "a weekday outside the configured set never fires"
        );

        let mut already_ran = rule("daily_ran");
        already_ran.last_executed_at = Some("2026-06-15 11:00:00".to_string());
        assert_eq!(
            scheduler.daily_due(&already_ran, now, local(12, 0, 1), "12:00:00", &[], true),
            ScheduleDue::NotDue,
            "an already executed day stays done"
        );
    }

    #[test]
    fn exact_monthly_only_fires_on_its_day() {
        let r = rule("monthly");

        assert_eq!(
            Scheduler::monthly_due(&r, local(12, 0, 1), Some(15), Some("12:00:00"), true),
            ScheduleDue::Due
        );
        assert_eq!(
            Scheduler::monthly_due(&r, local(12, 0, 5), Some(15), Some("12:00:00"), true),
            ScheduleDue::Missed
        );
        assert_eq!(
            Scheduler::monthly_due(&r, local(12, 0, 5), Some(15), Some("12:00:00"), false),
            ScheduleDue::Due,
            "the catch-up behaviour still fires later in the month"
        );
        assert_eq!(
            Scheduler::monthly_due(&r, local(12, 0, 1), Some(16), Some("12:00:00"), true),
            ScheduleDue::NotDue,
            "the target day is still ahead"
        );
        // February has no 31st: the occurrence never arrives, as before.
        let february = chrono::NaiveDate::from_ymd_opt(2026, 2, 28)
            .and_then(|date| date.and_hms_opt(23, 0, 0))
            .expect("a valid test time")
            .and_local_timezone(chrono::Local)
            .earliest()
            .expect("the test time exists in the local zone");
        assert_eq!(
            Scheduler::monthly_due(&r, february, Some(31), Some("12:00:00"), true),
            ScheduleDue::NotDue
        );
    }

    #[test]
    fn exact_oneshot_reports_a_missed_target() {
        let r = rule("once");
        let last = HashMap::new();
        let target = "2026-06-15 12:00:00";

        assert_eq!(
            Scheduler::oneshot_due(&r, &last, local(11, 59, 59), target, true),
            ScheduleDue::NotDue
        );
        assert_eq!(
            Scheduler::oneshot_due(&r, &last, local(12, 0, 1), target, true),
            ScheduleDue::Due
        );
        assert_eq!(
            Scheduler::oneshot_due(&r, &last, local(12, 0, 30), target, true),
            ScheduleDue::Missed
        );
        assert_eq!(
            Scheduler::oneshot_due(&r, &last, local(12, 0, 30), target, false),
            ScheduleDue::Due,
            "the catch-up behaviour still fires late"
        );

        // A target without seconds parses like the model's `YYYY-MM-DD HH:MM` form.
        assert_eq!(
            Scheduler::oneshot_due(&r, &last, local(12, 0, 1), "2026-06-15 12:00", true),
            ScheduleDue::Due
        );
    }

    #[test]
    fn a_missed_period_is_reported_once() {
        let mut scheduler = Scheduler::default();
        assert!(scheduler.first_miss("rule", "2026-06-15"));
        assert!(!scheduler.first_miss("rule", "2026-06-15"));
        assert!(scheduler.first_miss("rule", "2026-06-16"));
        scheduler.forget_rule("rule");
        assert!(scheduler.first_miss("rule", "2026-06-16"));
    }
}
