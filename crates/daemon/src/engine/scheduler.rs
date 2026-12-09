use std::collections::{HashMap, HashSet};
use std::time::Instant;

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};

use synector_core::models::Rule;

/// How late an exact-time schedule still counts as on time. The scheduler ticks once a second, so
/// the window covers a delayed tick without turning a start-up or a wake-up into a catch-up run.
const EXACT_WINDOW: chrono::TimeDelta = chrono::TimeDelta::seconds(2);

/// Identity of one trigger entry inside a rule: the rule id plus the entry's position in
/// `Rule::triggers`. Runtime-only, so an entry's state never outlives the daemon or a trigger
/// edit, and a rule that changes its trigger list starts every entry from a fresh clock.
pub(super) type TriggerKey = (String, usize);

/// The accepted run of one trigger entry.
#[derive(Clone, Copy, Debug)]
pub(super) struct TriggerClock {
    /// Monotonic instant: interval scheduling must not double-fire across a wall-clock jump.
    accepted_at: Instant,
    /// Local wall clock of the same run: calendar schedules compare it against their period.
    accepted_local: NaiveDateTime,
}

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

/// Scheduler admission clocks. The rule-wide cooldown clock stays on [`DaemonEngine`]; this state
/// is per trigger entry, because one rule can carry several schedules and each one keeps its own
/// period guard.
#[derive(Default)]
pub(super) struct Scheduler {
    /// Instant of the last scheduler *attempt* of one entry (accepted or rejected). It only
    /// throttles tick-level retries so a rejected run is not retried every 250 ms; the cooldown
    /// gate reads the engine clock, which is stamped when a run is accepted.
    pub(super) last_attempt: HashMap<TriggerKey, Instant>,
    /// Last accepted run of each entry: the interval and one-shot clocks plus the calendar guard.
    accepted: HashMap<TriggerKey, TriggerClock>,
    /// The period (a date or a year-month) an entry's exact-time occurrence was last reported
    /// missed in, so one skipped occurrence logs once instead of every tick until the period ends.
    missed: HashMap<TriggerKey, String>,
    /// Since when each `(entry, pid)` pair has been above its resource thresholds.
    resource_since: HashMap<(TriggerKey, u32), Instant>,
}

impl Scheduler {
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// Drops every admitted-run clock of a rule that no longer exists, or whose trigger list
    /// changed: entry state is keyed by position, so a rewritten list must not inherit it.
    pub(super) fn forget_rule(&mut self, rule_id: &str) {
        self.last_attempt.retain(|(id, _), _| id != rule_id);
        self.accepted.retain(|(id, _), _| id != rule_id);
        self.missed.retain(|(id, _), _| id != rule_id);
        self.resource_since.retain(|((id, _), _), _| id != rule_id);
    }

    /// Stamps the accepted run of one trigger entry.
    pub(super) fn mark_accepted(
        &mut self,
        key: TriggerKey,
        now_instant: Instant,
        now_local: chrono::DateTime<chrono::Local>,
    ) {
        self.accepted.insert(
            key,
            TriggerClock {
                accepted_at: now_instant,
                accepted_local: now_local.naive_local(),
            },
        );
    }

    /// Test-only: whether the entry already holds an accepted-run clock, seeded or stamped.
    #[cfg(test)]
    pub(super) fn has_accepted_clock(&self, key: &TriggerKey) -> bool {
        self.accepted.contains_key(key)
    }

    /// Reports whether this period's exact-time miss still needs a log line.
    pub(super) fn first_miss(&mut self, key: &TriggerKey, period: &str) -> bool {
        match self.missed.get(key) {
            Some(reported) if reported == period => false,
            _ => {
                self.missed.insert(key.clone(), period.to_string());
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
        key: &TriggerKey,
        now_instant: Instant,
        now_local: chrono::DateTime<chrono::Local>,
        interval: u64,
        target_datetime: Option<&str>,
    ) -> bool {
        if interval == 0 {
            return false;
        }

        let accepted = self.accepted.get(key).copied();

        // If a specific first execution date & time is set, ensure current time >= target.
        if let Some(target) = target_datetime {
            let cur_datetime = now_local.format("%Y-%m-%d %H:%M:%S").to_string();
            let target_cmp = if target.len() == 16 {
                format!("{target}:00")
            } else {
                target.to_string()
            };
            if cur_datetime < target_cmp && accepted.is_none() {
                return false;
            }
        }

        let interval_due = match accepted {
            Some(clock) => clock.accepted_at.elapsed().as_secs() >= interval,
            None => {
                if let Some(last_str) = &rule.last_executed_at {
                    match NaiveDateTime::parse_from_str(last_str, "%Y-%m-%d %H:%M:%S") {
                        Ok(last_dt) => {
                            let elapsed_secs = now_local
                                .naive_local()
                                .signed_duration_since(last_dt)
                                .num_seconds();
                            if elapsed_secs >= 0 && (elapsed_secs as u64) < interval {
                                // Seed the entry's clock from the persisted run so the next one
                                // happens one interval later. The rule-wide cooldown clock stays
                                // untouched: it keeps measuring the last accepted run.
                                let virtual_start = now_instant
                                    - std::time::Duration::from_secs(elapsed_secs as u64);
                                self.accepted.insert(
                                    key.clone(),
                                    TriggerClock {
                                        accepted_at: virtual_start,
                                        accepted_local: last_dt,
                                    },
                                );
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
                    match self.last_attempt.get(key).copied() {
                        Some(attempt) => attempt.elapsed().as_secs() >= interval,
                        None => {
                            self.last_attempt.insert(key.clone(), now_instant);
                            false
                        }
                    }
                }
            }
        };

        // A rejected attempt is retried once per interval, not every 250 ms tick.
        let retry_throttled = self.accepted.contains_key(key)
            && self
                .last_attempt
                .get(key)
                .is_some_and(|attempt| attempt.elapsed().as_secs() < interval);

        if interval_due && !retry_throttled {
            self.last_attempt.insert(key.clone(), now_instant);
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
        key: &TriggerKey,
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

        let today = now_local.date_naive();
        let already_executed_today = self
            .accepted
            .get(key)
            .map(|clock| clock.accepted_local.date() == today)
            .or_else(|| {
                // The persisted stamp is written per rule, not per entry, so it can only answer
                // for a rule that has exactly one trigger. That case still covers a restart.
                if rule.triggers.len() != 1 {
                    return None;
                }
                persisted_run_date(rule).map(|date| date == today)
            })
            .unwrap_or(false);
        let retry_suppressed = self
            .last_attempt
            .get(key)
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

        // The accepted run stamps the entry clock; stamping it here would make the
        // cooldown reject that very run.
        self.last_attempt.insert(key.clone(), now_instant);
        ScheduleDue::Due
    }

    /// Monthly schedules: due from `day_of_month` at `daily_time` onward, once per month. In
    /// exact-time mode only that day's window counts; later days report the month as missed. A
    /// day the month does not have (the 31st in February) never arrives, as before.
    pub(super) fn monthly_due(
        &self,
        rule: &Rule,
        key: &TriggerKey,
        now_local: chrono::DateTime<chrono::Local>,
        day_of_month: Option<u8>,
        daily_time: Option<&str>,
        exact: bool,
    ) -> ScheduleDue {
        let year_month = now_local.format("%Y-%m").to_string();
        let already_executed_this_month = self
            .accepted
            .get(key)
            .map(|clock| clock.accepted_local.format("%Y-%m").to_string() == year_month)
            .or_else(|| {
                // See `daily_due`: the persisted stamp only answers for a single-trigger rule.
                if rule.triggers.len() != 1 {
                    return None;
                }
                rule.last_executed_at
                    .as_deref()
                    .map(|ts| ts.starts_with(&year_month))
            })
            .unwrap_or(false);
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
        &self,
        key: &TriggerKey,
        now_local: chrono::DateTime<chrono::Local>,
        target: &str,
        exact: bool,
    ) -> ScheduleDue {
        if self.accepted.contains_key(key) {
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

    /// Drops resource-threshold dwell entries for entries that were disabled or processes that
    /// disappeared, so the trigger restarts its dwell from a fresh sighting.
    pub(super) fn retain_resource_tracking(
        &mut self,
        active_keys: &HashSet<TriggerKey>,
        active_pids: &HashSet<u32>,
    ) {
        self.resource_since.retain(|(key, pid), _| {
            active_keys.contains(key) && active_pids.contains(pid)
        });
    }

    /// Since when `(entry, pid)` has been above its thresholds; inserts `now` on first sight.
    pub(super) fn resource_since(
        &mut self,
        key: &TriggerKey,
        pid: u32,
        now: Instant,
    ) -> Instant {
        *self
            .resource_since
            .entry((key.clone(), pid))
            .or_insert(now)
    }

    pub(super) fn reset_resource_dwell(&mut self, key: &TriggerKey, pid: u32, now: Instant) {
        self.resource_since
            .insert((key.clone(), pid), now);
    }

    pub(super) fn clear_resource_dwell(&mut self, key: &TriggerKey, pid: u32) {
        self.resource_since.remove(&(key.clone(), pid));
    }

    pub(super) fn clear_resource_tracking(&mut self) {
        self.resource_since.clear();
    }

    pub(super) fn resource_tracking_is_empty(&self) -> bool {
        self.resource_since.is_empty()
    }
}

/// Local date of the rule's persisted last run, used as the single-trigger restart guard.
fn persisted_run_date(rule: &Rule) -> Option<NaiveDate> {
    NaiveDateTime::parse_from_str(rule.last_executed_at.as_deref()?, "%Y-%m-%d %H:%M:%S")
        .ok()
        .map(|last| last.date())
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
    use synector_core::models::{Rule, Trigger};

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

    fn key(rule_id: &str, index: usize) -> TriggerKey {
        (rule_id.to_string(), index)
    }

    #[test]
    fn exact_daily_fires_only_inside_the_window() {
        let mut r = rule("daily");
        r.triggers = vec![Trigger::Schedule {
            schedule_type: synector_core::models::ScheduleType::Daily,
            interval_sec: 0,
            daily_time: Some("12:00:00".to_string()),
            days_of_week: vec![],
            exact_time: true,
            day_of_month: None,
            target_datetime: None,
        }];
        let mut scheduler = Scheduler::default();
        let now = Instant::now();
        let k = key("daily", 0);

        assert_eq!(
            scheduler.daily_due(&r, &k, now, local(11, 59, 59), "12:00:00", &[], true),
            ScheduleDue::NotDue,
            "before the target is not due"
        );
        assert_eq!(
            scheduler.daily_due(&r, &k, now, local(12, 0, 1), "12:00:00", &[], true),
            ScheduleDue::Due,
            "the tick after the target fires"
        );

        // A daemon that was not there for the target reports the day as missed.
        let mut scheduler = Scheduler::default();
        assert_eq!(
            scheduler.daily_due(&r, &k, now, local(12, 0, 5), "12:00:00", &[], true),
            ScheduleDue::Missed
        );
        // The old behaviour still catches up.
        let mut scheduler = Scheduler::default();
        assert_eq!(
            scheduler.daily_due(&r, &k, now, local(12, 0, 5), "12:00:00", &[], false),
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
        let k = key("daily_hm", 0);

        assert_eq!(
            scheduler.daily_due(&r, &k, now, monday, "12:00", &[monday_dow], true),
            ScheduleDue::Due,
            "an HH:MM target fires inside its window"
        );

        let mut scheduler = Scheduler::default();
        let other_day = monday_dow % 7 + 1;
        assert_eq!(
            scheduler.daily_due(&r, &k, now, monday, "12:00", &[other_day], true),
            ScheduleDue::NotDue,
            "a weekday outside the configured set never fires"
        );

        let mut already_ran = rule("daily_ran");
        already_ran.last_executed_at = Some("2026-06-15 11:00:00".to_string());
        already_ran.triggers = vec![Trigger::Schedule {
            schedule_type: synector_core::models::ScheduleType::Daily,
            interval_sec: 0,
            daily_time: Some("12:00:00".to_string()),
            days_of_week: vec![],
            exact_time: true,
            day_of_month: None,
            target_datetime: None,
        }];
        assert_eq!(
            scheduler.daily_due(
                &already_ran,
                &key("daily_ran", 0),
                now,
                local(12, 0, 1),
                "12:00:00",
                &[],
                true
            ),
            ScheduleDue::NotDue,
            "an already executed day stays done"
        );
    }

    #[test]
    fn a_second_daily_entry_keeps_its_own_period_guard() {
        let mut r = rule("daily_twice");
        r.triggers = vec![
            Trigger::Schedule {
                schedule_type: synector_core::models::ScheduleType::Daily,
                interval_sec: 0,
                daily_time: Some("09:00:00".to_string()),
                days_of_week: vec![],
                exact_time: false,
                day_of_month: None,
                target_datetime: None,
            },
            Trigger::Schedule {
                schedule_type: synector_core::models::ScheduleType::Daily,
                interval_sec: 0,
                daily_time: Some("18:00:00".to_string()),
                days_of_week: vec![],
                exact_time: false,
                day_of_month: None,
                target_datetime: None,
            },
        ];
        // The rule already ran at 09:00 today: the persisted rule stamp must not silence the
        // second entry, which has its own clock.
        r.last_executed_at = Some("2026-06-15 09:00:00".to_string());
        let mut scheduler = Scheduler::default();

        assert_eq!(
            scheduler.daily_due(
                &r,
                &key("daily_twice", 1),
                Instant::now(),
                local(18, 0, 1),
                "18:00:00",
                &[],
                false
            ),
            ScheduleDue::Due,
            "the second entry is not suppressed by the rule-level stamp"
        );
    }

    #[test]
    fn exact_monthly_only_fires_on_its_day() {
        let r = rule("monthly");
        let scheduler = Scheduler::default();
        let k = key("monthly", 0);

        assert_eq!(
            scheduler.monthly_due(&r, &k, local(12, 0, 1), Some(15), Some("12:00:00"), true),
            ScheduleDue::Due
        );
        assert_eq!(
            scheduler.monthly_due(&r, &k, local(12, 0, 5), Some(15), Some("12:00:00"), true),
            ScheduleDue::Missed
        );
        assert_eq!(
            scheduler.monthly_due(&r, &k, local(12, 0, 5), Some(15), Some("12:00:00"), false),
            ScheduleDue::Due,
            "the catch-up behaviour still fires later in the month"
        );
        assert_eq!(
            scheduler.monthly_due(&r, &k, local(12, 0, 1), Some(16), Some("12:00:00"), true),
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
            scheduler.monthly_due(&r, &k, february, Some(31), Some("12:00:00"), true),
            ScheduleDue::NotDue
        );
    }

    #[test]
    fn exact_oneshot_reports_a_missed_target() {
        let scheduler = Scheduler::default();
        let k = key("once", 0);
        let target = "2026-06-15 12:00:00";

        assert_eq!(
            scheduler.oneshot_due(&k, local(11, 59, 59), target, true),
            ScheduleDue::NotDue
        );
        assert_eq!(
            scheduler.oneshot_due(&k, local(12, 0, 1), target, true),
            ScheduleDue::Due
        );
        assert_eq!(
            scheduler.oneshot_due(&k, local(12, 0, 30), target, true),
            ScheduleDue::Missed
        );
        assert_eq!(
            scheduler.oneshot_due(&k, local(12, 0, 30), target, false),
            ScheduleDue::Due,
            "the catch-up behaviour still fires late"
        );

        // A target without seconds parses like the model's `YYYY-MM-DD HH:MM` form.
        assert_eq!(
            scheduler.oneshot_due(&k, local(12, 0, 1), "2026-06-15 12:00", true),
            ScheduleDue::Due
        );
    }

    #[test]
    fn a_missed_period_is_reported_once() {
        let mut scheduler = Scheduler::default();
        let k = key("rule", 0);
        assert!(scheduler.first_miss(&k, "2026-06-15"));
        assert!(!scheduler.first_miss(&k, "2026-06-15"));
        assert!(scheduler.first_miss(&k, "2026-06-16"));
        scheduler.forget_rule("rule");
        assert!(scheduler.first_miss(&k, "2026-06-16"));
    }
}
