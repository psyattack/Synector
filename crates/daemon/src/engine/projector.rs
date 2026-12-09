use std::collections::{HashMap, HashSet};

use synector_core::ipc::DaemonState;
use synector_core::models::Action;

use super::executions::{ActiveExecutionItem, OwnedResource};
use super::DaemonEngine;

/// Builds the [`DaemonState`] snapshot the GUI renders. It is a read-only view over the engine:
/// [`DaemonEngine::get_current_state`] keeps the two state mutations (event drain and quota
/// rollover) and delegates the aggregation to this projector.
pub(super) struct StateProjector<'a> {
    engine: &'a DaemonEngine,
}

impl<'a> StateProjector<'a> {
    pub(super) fn new(engine: &'a DaemonEngine) -> Self {
        Self { engine }
    }

    pub(super) fn project(&self) -> DaemonState {
        let active_rules = self
            .engine
            .config
            .rules
            .iter()
            .filter(|rule| rule.is_enabled)
            .count();
        let total_rules = self.engine.config.rules.len();

        let active_overlay_ids = crate::overlay_manager::get_active_overlay_ids();
        let active_rule_executions = self.active_rule_executions(&active_overlay_ids);
        let active_test_rule_ids = self.engine.executions.recurring_rule_ids().cloned().collect();

        synector_platform::telemetry::update_engine_stats(
            active_rules,
            active_rule_executions.len(),
            None,
            None,
        );

        let (update_progress, update_status) = self.engine.update_progress_snapshot();

        DaemonState {
            autorun_enabled: synector_platform::autorun::is_autorun_enabled(synector_platform::autorun::APP_NAME),
            rules_paused: self.engine.rules_paused,
            uptime_secs: self.engine.start_time.elapsed().as_secs(),
            daemon_memory_bytes: synector_platform::telemetry::daemon_memory_bytes(),
            active_rules_count: active_rules,
            total_rules_count: total_rules,
            config: self.engine.config.clone(),
            logs: self.engine.logs.clone(),
            active_rule_executions,
            active_overlay_ids,
            active_test_rule_ids,
            available_update: self.engine.update.available().cloned(),
            update_progress,
            update_status,
            pending_open_update_modal: self.engine.update.pending_open_modal(),
            pending_auto_start_update: self.engine.update.pending_auto_start(),
        }
    }

    /// Active executions grouped per rule, plus the runs implied by an owned process or overlay so
    /// the GUI can render a rule as running while its resource lives.
    fn active_rule_executions(
        &self,
        active_overlay_ids: &HashSet<String>,
    ) -> HashMap<String, synector_core::ipc::ActiveRuleExecutionState> {
        let mut active_rule_executions = HashMap::new();
        let mut grouped: HashMap<String, Vec<&ActiveExecutionItem>> = HashMap::new();
        for item in self.engine.executions.active_executions() {
            grouped.entry(item.rule_id.clone()).or_default().push(item);
        }
        for (rule_id, items) in grouped {
            let active_count = items.len();
            if let Some(latest) = items.into_iter().max_by_key(|item| item.started_at) {
                active_rule_executions.insert(rule_id, synector_core::ipc::ActiveRuleExecutionState {
                    active_count,
                    current_step: latest.step_index,
                    total_steps: latest.total_steps,
                });
            }
        }

        // Live resources keep their rule visible as running after the pipeline finished; the step
        // index points at the action that owns the resource.
        for resource in self.engine.executions.owned_resources() {
            if resource.lifetime() == synector_core::models::ResourceLifetime::Detach {
                // A detached overlay is recorded for stop cleanup, not as a live resource.
                continue;
            }
            if active_rule_executions.contains_key(resource.rule_id()) {
                continue;
            }
            let Some(rule) = self
                .engine
                .config
                .rules
                .iter()
                .find(|r| r.id == resource.rule_id())
            else {
                continue;
            };
            let step_idx = rule
                .actions
                .iter()
                .position(|action| match (action, resource) {
                    (Action::StartProcess { lifetime, .. }, OwnedResource::Process(process)) => {
                        *lifetime == process.lifetime
                    }
                    (Action::Overlay { lifetime, .. }, OwnedResource::Overlay(overlay)) => {
                        *lifetime == overlay.lifetime
                    }
                    _ => false,
                })
                .unwrap_or(0);
            active_rule_executions.insert(
                resource.rule_id().to_string(),
                synector_core::ipc::ActiveRuleExecutionState {
                    active_count: 1,
                    current_step: step_idx,
                    total_steps: rule.actions.len(),
                },
            );
        }

        // Track rules with active showing overlays
        if !active_overlay_ids.is_empty() {
            for rule in &self.engine.config.rules {
                if !active_rule_executions.contains_key(&rule.id) {
                    let overlay_step = rule.actions.iter().enumerate().find_map(|(idx, a)| {
                        match a {
                            Action::Overlay { overlay_id, custom_overlay, .. } => {
                                let id = custom_overlay.as_ref().map(|o| o.id.as_str()).unwrap_or(overlay_id.as_str());
                                if active_overlay_ids.contains(id) {
                                    Some(idx)
                                } else {
                                    None
                                }
                            }
                            Action::IfElse { then_actions, else_if_branches, else_actions, .. } => {
                                let in_then = then_actions.iter().any(|sub| match sub {
                                    Action::Overlay { overlay_id, custom_overlay, .. } => {
                                        let id = custom_overlay.as_ref().map(|o| o.id.as_str()).unwrap_or(overlay_id.as_str());
                                        active_overlay_ids.contains(id)
                                    }
                                    _ => false,
                                });
                                let in_elseif = else_if_branches.iter().any(|b| b.actions.iter().any(|sub| match sub {
                                    Action::Overlay { overlay_id, custom_overlay, .. } => {
                                        let id = custom_overlay.as_ref().map(|o| o.id.as_str()).unwrap_or(overlay_id.as_str());
                                        active_overlay_ids.contains(id)
                                    }
                                    _ => false,
                                }));
                                let in_else = else_actions.iter().any(|sub| match sub {
                                    Action::Overlay { overlay_id, custom_overlay, .. } => {
                                        let id = custom_overlay.as_ref().map(|o| o.id.as_str()).unwrap_or(overlay_id.as_str());
                                        active_overlay_ids.contains(id)
                                    }
                                    _ => false,
                                });
                                if in_then || in_elseif || in_else {
                                    Some(idx)
                                } else {
                                    None
                                }
                            }
                            _ => None,
                        }
                    });

                    if let Some(step_idx) = overlay_step {
                        active_rule_executions.insert(
                            rule.id.clone(),
                            synector_core::ipc::ActiveRuleExecutionState {
                                active_count: 1,
                                current_step: step_idx,
                                total_steps: rule.actions.len(),
                            },
                        );
                    }
                }
            }
        }

        // Track rules in active recurring test execution (e.g. interval triggers)
        for rule_id in self.engine.executions.recurring_rule_ids() {
            if !active_rule_executions.contains_key(rule_id) {
                let total_steps = self.engine.config.rules.iter().find(|r| &r.id == rule_id)
                    .map(|r| r.actions.len().max(1))
                    .unwrap_or(1);
                active_rule_executions.insert(rule_id.clone(), synector_core::ipc::ActiveRuleExecutionState {
                    active_count: 1,
                    current_step: 0,
                    total_steps,
                });
            }
        }

        active_rule_executions
    }
}
