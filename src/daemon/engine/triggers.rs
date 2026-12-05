use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::daemon::watcher::{ProcessEvent, ProcessWatcher};
use crate::models::{Action, ProcessMatchMode, ProcessTriggerEvent, ResourceLifetime, Rule, RuleCondition, RuleConditionItem, ScheduleType, SystemEventType, Trigger};

use super::executions::ExecutionOrigin;
use super::scheduler::{ScheduleDue, TriggerKey};
use super::DaemonEngine;

impl DaemonEngine {
    pub async fn tick_process_events(&mut self) -> bool {
        self.drain_action_events();
        let events = self.watcher.poll_changes();
        let had_events = !events.is_empty();
        for event in events {
            self.handle_process_event(event).await;
        }
        had_events
    }

    /// Matches an optional device filter against the interface path reported by Windows.
    /// An empty filter accepts any device; otherwise the filter is a case-insensitive
    /// substring, which works for IDs (`VID_1234`), interface paths and drive letters.
    pub fn device_filter_matches(filter: Option<&str>, device_id: Option<&str>) -> bool {
        crate::daemon::conditions::device_filter_matches(filter, device_id)
    }

    pub fn matches_process(pattern: &str, actual: &str, mode: ProcessMatchMode) -> bool {
        crate::daemon::conditions::matches_process(pattern, actual, mode)
    }

    #[allow(dead_code)] // Facade kept for callers and tests; production paths use `conditions`.
    pub fn evaluate_condition(condition: &RuleCondition) -> bool {
        crate::daemon::conditions::evaluate_condition(condition)
    }

    pub fn evaluate_rule_conditions(conditions: &[RuleConditionItem]) -> bool {
        crate::daemon::conditions::evaluate_rule_conditions(conditions)
    }

    pub async fn handle_process_event(&mut self, event: ProcessEvent) {
        let action_str = if event.is_started { "started" } else { "stopped" };
        self.log(
            "INFO",
            "PROCESS",
            &format!("Process {} (PID: {}) {}", event.process_name, event.pid, action_str),
        );

        let rules = self.config.rules.clone();

        if event.is_started {
            for rule in &rules {
                if !rule.is_enabled {
                    continue;
                }

                for (index, trigger) in rule.triggers.iter().enumerate() {
                    let Trigger::Process { process_name, match_mode, single_instance, event: trigger_event } = trigger else {
                        continue;
                    };
                    if !Self::matches_process(process_name, &event.process_name, *match_mode) {
                        continue;
                    }

                    // Every matching process entry tracks the live instances, including entries
                    // that fire on exit: a single-instance exit entry must know when its last one
                    // ends.
                    let is_first = if *single_instance {
                        let pids = self.active_rule_pids.entry((rule.id.clone(), index)).or_default();
                        let is_first = pids.is_empty();
                        pids.insert(event.pid);
                        is_first
                    } else {
                        true
                    };

                    if *trigger_event != ProcessTriggerEvent::Started {
                        continue;
                    }

                    if !is_first {
                        if !rule.actions.is_empty() {
                            self.log(
                                "INFO",
                                "RULE",
                                &format!(
                                    "Rule '{}' skipped (Single Instance): another instance of {} is already running (PID: {})",
                                    rule.name, event.process_name, event.pid
                                ),
                            );
                        }
                        continue;
                    }

                    if !rule.actions.is_empty() {
                        let _ = self.trigger(rule, Some(index), ExecutionOrigin::Process, &event.process_name, event.pid, HashMap::new()).await;
                    }
                }
            }
            return;
        }

        // Process STOPPED:
        let rules_map: HashMap<String, Rule> = rules.iter().map(|r| (r.id.clone(), r.clone())).collect();

        // Track which single-instance entries have completely terminated (all instances closed).
        let mut exited_entries: HashSet<(String, usize)> = HashSet::new();
        for rule in &rules {
            for (index, trigger) in rule.triggers.iter().enumerate() {
                let Trigger::Process { process_name, match_mode, single_instance, .. } = trigger else {
                    continue;
                };
                if *single_instance && Self::matches_process(process_name, &event.process_name, *match_mode) {
                    let key = (rule.id.clone(), index);
                    if let Some(pids) = self.active_rule_pids.get_mut(&key) {
                        pids.remove(&event.pid);
                        if pids.is_empty() {
                            exited_entries.insert(key);
                        }
                    }
                }
            }
        }
        let mut exited_rule_ids: HashSet<String> = HashSet::new();
        for key in &exited_entries {
            self.active_rule_pids.remove(key);
            exited_rule_ids.insert(key.0.clone());
        }

        // 1. Release the resources that were bound to this process lifetime. The PID is the
        // identity: a same-named process must not tear down another instance's resources. A
        // single-instance rule defers until its last tracked instance has exited.
        let to_release = self.executions.take_owned_where(|resource| {
            if resource.lifetime() != ResourceLifetime::UntilTriggerProcessExit {
                return false;
            }
            let single_instance = rules_map.get(resource.rule_id()).is_some_and(|rule| {
                rule.triggers.iter().any(|trigger| {
                    matches!(trigger, Trigger::Process { single_instance: true, .. })
                })
            });
            if single_instance {
                exited_rule_ids.contains(resource.rule_id())
            } else {
                resource.primary().pid == event.pid
            }
        });
        self.release_owned_resources(
            to_release,
            &format!("because '{}' terminated", event.process_name),
        );

        // 1.1. Also signal overlay_manager to auto-close any standalone overlays with close_with_target == true
        crate::daemon::overlay_manager::check_process_terminated(&event.process_name);

        // 2. Fire the entries whose process trigger watches the exit event. A single-instance
        // entry waits for its last tracked instance, mirroring the launch path's gate.
        for rule in &rules {
            if !rule.is_enabled {
                continue;
            }

            for (index, trigger) in rule.triggers.iter().enumerate() {
                let Trigger::Process { process_name, match_mode, single_instance, event: ProcessTriggerEvent::Exited } = trigger else {
                    continue;
                };
                if !Self::matches_process(process_name, &event.process_name, *match_mode) {
                    continue;
                }
                if *single_instance && !exited_entries.contains(&(rule.id.clone(), index)) {
                    continue;
                }
                if rule.actions.is_empty() {
                    continue;
                }
                let _ = self.trigger(rule, Some(index), ExecutionOrigin::Process, &event.process_name, event.pid, HashMap::new()).await;
            }
        }

        // 3. Auto-clear Discord RPC if configured on process rules
        for rule in &rules {
            let watches_exit = rule.triggers.iter().any(|trigger| {
                let Trigger::Process { process_name, match_mode, .. } = trigger else {
                    return false;
                };
                Self::matches_process(process_name, &event.process_name, *match_mode)
            });
            if watches_exit {
                let has_auto_clear = rule.actions.iter().any(|a| matches!(a, Action::DiscordRpcSet { auto_clear_on_process_exit: true, .. }));
                if has_auto_clear {
                    let _ = crate::daemon::discord_rpc::clear_presence().await;
                }
            }
        }
    }

    pub async fn handle_system_event(&mut self, event: SystemEventType, device_id: Option<&str>) {
        self.drain_action_events();
        let event_name = format!("{:?}", event);
        self.log("INFO", "SYSTEM", &format!("System Event: {}", event_name));

        let rules = self.config.rules.clone();
        for rule in &rules {
            if !rule.is_enabled {
                continue;
            }
            if self.executions.has_recurring_test(&rule.id) {
                continue;
            }

            for (index, trigger) in rule.triggers.iter().enumerate() {
                let Trigger::SystemEvent { event_type, device_id_filter, .. } = trigger else {
                    continue;
                };
                if *event_type == event
                    && Self::device_filter_matches(device_id_filter.as_deref(), device_id)
                {
                    let _ = self.trigger(rule, Some(index), ExecutionOrigin::SystemEvent, &event_name, 0, HashMap::new()).await;
                }
            }
        }
    }

    pub async fn tick_schedule(&mut self) {
        self.drain_action_events();
        let now_instant = Instant::now();
        let now_local = chrono::Local::now();
        let rules = self.config.rules.clone();

        for rule in &rules {
            if !rule.is_enabled {
                continue;
            }
            if self.executions.has_recurring_test(&rule.id) {
                continue;
            }

            for (index, trigger) in rule.triggers.iter().enumerate() {
                let Trigger::Schedule {
                    schedule_type,
                    interval_sec,
                    daily_time,
                    days_of_week,
                    day_of_month,
                    target_datetime,
                    exact_time,
                } = trigger
                else {
                    continue;
                };
                let key: TriggerKey = (rule.id.clone(), index);

                match schedule_type {
                    ScheduleType::Interval => {
                        let interval = *interval_sec;
                        if self.scheduler.interval_due(
                            rule,
                            &key,
                            now_instant,
                            now_local,
                            interval,
                            target_datetime.as_deref(),
                        ) {
                            let _ = self.trigger(
                                rule,
                                Some(index),
                                ExecutionOrigin::Schedule,
                                &format!("Schedule Interval {}s", interval),
                                0,
                                HashMap::new(),
                            ).await;
                        }
                    }
                    ScheduleType::Daily => {
                        if let Some(t_str) = daily_time {
                            match self.scheduler.daily_due(
                                rule,
                                &key,
                                now_instant,
                                now_local,
                                t_str,
                                days_of_week,
                                *exact_time,
                            ) {
                                ScheduleDue::Due => {
                                    let _ = self.trigger(
                                        rule,
                                        Some(index),
                                        ExecutionOrigin::Schedule,
                                        &format!("Daily Schedule {}", t_str),
                                        0,
                                        HashMap::new(),
                                    ).await;
                                }
                                ScheduleDue::Missed => {
                                    self.report_missed(
                                        rule,
                                        &key,
                                        &now_local.format("%Y-%m-%d").to_string(),
                                        &format!("daily schedule {t_str}"),
                                    );
                                }
                                ScheduleDue::NotDue => {}
                            }
                        }
                    }
                    ScheduleType::Monthly => {
                        let target_day = day_of_month.unwrap_or(1).clamp(1, 31);
                        let target_time_str = daily_time.as_deref().unwrap_or("12:00:00");
                        match self.scheduler.monthly_due(
                            rule,
                            &key,
                            now_local,
                            *day_of_month,
                            daily_time.as_deref(),
                            *exact_time,
                        ) {
                            ScheduleDue::Due => {
                                let _ = self.trigger(
                                    rule,
                                    Some(index),
                                    ExecutionOrigin::Schedule,
                                    &format!("Monthly Schedule (Day {}, {})", target_day, target_time_str),
                                    0,
                                    HashMap::new(),
                                ).await;
                            }
                            ScheduleDue::Missed => {
                                self.report_missed(
                                    rule,
                                    &key,
                                    &now_local.format("%Y-%m").to_string(),
                                    &format!("monthly schedule (day {target_day}, {target_time_str})"),
                                );
                            }
                            ScheduleDue::NotDue => {}
                        }
                    }
                    ScheduleType::OneShot => {
                        if let Some(target) = target_datetime {
                            match self.scheduler.oneshot_due(
                                &key,
                                now_local,
                                target,
                                *exact_time,
                            ) {
                                ScheduleDue::Due => {
                                    let started = self.trigger(
                                        rule,
                                        Some(index),
                                        ExecutionOrigin::Schedule,
                                        &format!("One-Shot Schedule {}", target),
                                        0,
                                        HashMap::new(),
                                    ).await;
                                    // Only a run that actually started consumes the one-shot: a rule
                                    // that is waiting for its conditions must stay armed.
                                    if started.is_some() {
                                        self.disable_one_shot_rule(&rule.id);
                                    }
                                }
                                ScheduleDue::Missed => {
                                    self.log(
                                        "INFO",
                                        "RULE",
                                        &format!(
                                            "Rule '{}': exact-time one-shot schedule {} was missed; the rule is disabled",
                                            rule.name, target
                                        ),
                                    );
                                    self.disable_one_shot_rule(&rule.id);
                                }
                                ScheduleDue::NotDue => {}
                            }
                        }
                    }
                    ScheduleType::AppStartup => {
                        // Handled on initial startup
                    }
                    _ => {}
                }
            }
        }
    }

    /// Logs a skipped exact-time occurrence once per period, so the ticks that keep seeing the
    /// closed window do not flood the log.
    fn report_missed(&mut self, rule: &Rule, key: &TriggerKey, period: &str, what: &str) {
        if self.scheduler.first_miss(key, period) {
            self.log(
                "INFO",
                "RULE",
                &format!(
                    "Rule '{}': exact-time {what} was missed; the run is skipped",
                    rule.name
                ),
            );
        }
    }

    /// Disables a one-shot rule that ran or whose exact-time window closed, and persists the
    /// change once so a restart does not re-arm it.
    fn disable_one_shot_rule(&mut self, rule_id: &str) {
        let mut disabled = false;
        if let Some(stored) = self.config.rules.iter_mut().find(|rule| rule.id == rule_id) {
            if stored.is_enabled {
                stored.is_enabled = false;
                disabled = true;
            }
        }
        if disabled {
            self.persist_rules();
            self.refresh_live_rules();
        }
    }

    /// Samples the foreground window once and triggers matching `window_focus` entries. Returns
    /// whether any enabled rule follows the foreground window, so the daemon loop can back off
    /// when none does.
    #[cfg(windows)]
    pub async fn tick_window_focus(&mut self) -> bool {
        let has_focus_rules = self.config.rules.iter().any(|r| {
            r.is_enabled
                && r.triggers
                    .iter()
                    .any(|trigger| matches!(trigger, Trigger::WindowFocus { .. }))
        });
        if !has_focus_rules {
            self.last_foreground_pid = None;
            return false;
        }

        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        let hwnd = unsafe { GetForegroundWindow() };
        let (fg_pid, is_null) = if hwnd.0.is_null() {
            (0, true)
        } else {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            (pid, pid == 0)
        };

        if is_null {
            if let Some(old_id) = self.last_foreground_pid.take() {
                let snap = ProcessWatcher::snapshot_process_map();
                if let Some(old_name) = snap.get(&old_id).cloned() {
                    let rules = self.config.rules.clone();
                    for rule in &rules {
                        if !rule.is_enabled {
                            continue;
                        }
                        for (index, trigger) in rule.triggers.iter().enumerate() {
                            let Trigger::WindowFocus {
                                process_name,
                                on_focus_lost,
                                ..
                            } = trigger
                            else {
                                continue;
                            };
                            if *on_focus_lost
                                && Self::matches_process(
                                    process_name,
                                    &old_name,
                                    ProcessMatchMode::Exact,
                                )
                            {
                                let _ = self
                                    .trigger(
                                        rule,
                                        Some(index),
                                        ExecutionOrigin::Process,
                                        &format!("WindowFocus Lost {}", old_name),
                                        old_id,
                                        HashMap::new(),
                                    )
                                    .await;
                            }
                        }
                    }
                }
            }
            return true;
        }

        if fg_pid != 0 && self.last_foreground_pid != Some(fg_pid) {
            let old_pid = self.last_foreground_pid;
            self.last_foreground_pid = Some(fg_pid);

            let snap = ProcessWatcher::snapshot_process_map();
            let rules = self.config.rules.clone();
            if let Some(fg_name) = snap.get(&fg_pid).cloned() {
                for rule in &rules {
                    if !rule.is_enabled {
                        continue;
                    }
                    for (index, trigger) in rule.triggers.iter().enumerate() {
                        let Trigger::WindowFocus {
                            process_name,
                            on_focus_gained,
                            ..
                        } = trigger
                        else {
                            continue;
                        };
                        if *on_focus_gained
                            && Self::matches_process(
                                process_name,
                                &fg_name,
                                ProcessMatchMode::Exact,
                            )
                        {
                            let _ = self
                                .trigger(
                                    rule,
                                    Some(index),
                                    ExecutionOrigin::Process,
                                    &format!("WindowFocus Gained {}", fg_name),
                                    fg_pid,
                                    HashMap::new(),
                                )
                                .await;
                        }
                    }
                }
            }

            if let Some(old_id) = old_pid {
                if let Some(old_name) = snap.get(&old_id).cloned() {
                    for rule in &rules {
                        if !rule.is_enabled {
                            continue;
                        }
                        for (index, trigger) in rule.triggers.iter().enumerate() {
                            let Trigger::WindowFocus {
                                process_name,
                                on_focus_lost,
                                ..
                            } = trigger
                            else {
                                continue;
                            };
                            if *on_focus_lost
                                && Self::matches_process(
                                    process_name,
                                    &old_name,
                                    ProcessMatchMode::Exact,
                                )
                            {
                                let _ = self
                                    .trigger(
                                        rule,
                                        Some(index),
                                        ExecutionOrigin::Process,
                                        &format!("WindowFocus Lost {}", old_name),
                                        old_id,
                                        HashMap::new(),
                                    )
                                    .await;
                            }
                        }
                    }
                }
            }
        }

        true
    }

    pub async fn tick_resource_threshold(&mut self) {
        let rules = self.config.rules.clone();
        let has_resource_rules = rules.iter().any(|r| {
            r.is_enabled
                && r.triggers
                    .iter()
                    .any(|trigger| matches!(trigger, Trigger::ResourceThreshold { .. }))
        });
        if !has_resource_rules {
            if !self.scheduler.resource_tracking_is_empty() {
                self.scheduler.clear_resource_tracking();
            }
            return;
        }

        let snap = ProcessWatcher::get_detailed_snapshot();
        let active_pids: HashSet<u32> = snap.iter().map(|p| p.pid).collect();
        let active_keys: HashSet<TriggerKey> = rules
            .iter()
            .filter(|rule| rule.is_enabled)
            .flat_map(|rule| {
                rule.triggers
                    .iter()
                    .enumerate()
                    .filter(|(_, trigger)| {
                        matches!(trigger, Trigger::ResourceThreshold { .. })
                    })
                    .map(|(index, _)| (rule.id.clone(), index))
            })
            .collect();
        self.scheduler.retain_resource_tracking(&active_keys, &active_pids);

        for rule in &rules {
            if !rule.is_enabled {
                continue;
            }
            for (index, trigger) in rule.triggers.iter().enumerate() {
                let Trigger::ResourceThreshold { process_name, ram_mb, cpu_percent, duration_sec } = trigger else {
                    continue;
                };
                let key: TriggerKey = (rule.id.clone(), index);
                for proc in &snap {
                    if Self::matches_process(process_name, &proc.name, ProcessMatchMode::Exact) {
                        let mem_mb = proc.memory_bytes / (1024 * 1024);
                        // Mirror `evaluate_condition`: every configured limit must hold, and a
                        // CPU-only rule fires on CPU alone.
                        let over_mem = ram_mb.is_none_or(|limit| mem_mb >= limit);
                        let over_cpu = cpu_percent.is_none_or(|limit| proc.cpu_percent >= limit);
                        let over_threshold =
                            over_mem && over_cpu && (ram_mb.is_some() || cpu_percent.is_some());

                        if over_threshold {
                            let now = Instant::now();
                            let start = self.scheduler.resource_since(&key, proc.pid, now);
                            if start.elapsed().as_secs() >= *duration_sec {
                                self.scheduler.reset_resource_dwell(&key, proc.pid, now);
                                let detail = match (ram_mb, cpu_percent) {
                                    (Some(_), Some(_)) => format!("{} MB, {:.0}% CPU", mem_mb, proc.cpu_percent),
                                    (Some(_), None) => format!("{} MB", mem_mb),
                                    (None, Some(_)) => format!("{:.0}% CPU", proc.cpu_percent),
                                    (None, None) => String::new(),
                                };
                                let _ = self.trigger(
                                    rule,
                                    Some(index),
                                    ExecutionOrigin::SystemEvent,
                                    &format!("Resource Threshold: {} ({})", proc.name, detail),
                                    proc.pid,
                                    HashMap::new(),
                                ).await;
                            }
                        } else {
                            self.scheduler.clear_resource_dwell(&key, proc.pid);
                        }
                    }
                }
            }
        }
    }
}
