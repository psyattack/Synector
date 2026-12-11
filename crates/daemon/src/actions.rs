use std::collections::HashMap;
use std::sync::Arc;

use synector_platform::command::CommandCancellation;
use synector_core::models::{Action, ResourceLifetime};

/// A process or overlay that a step created and the pipeline now owns.
///
/// The process carries the PID captured at spawn, the overlay the generation of the show that is
/// on screen, so teardown can target exactly that object instead of a name or a global id.
#[derive(Debug, Clone, PartialEq)]
pub enum SpawnedResource {
    Process {
        pid: u32,
        image_path: String,
        lifetime: ResourceLifetime,
    },
    Overlay {
        overlay_id: String,
        generation: u64,
        lifetime: ResourceLifetime,
    },
}

impl SpawnedResource {
    pub fn lifetime(&self) -> ResourceLifetime {
        match self {
            Self::Process { lifetime, .. } | Self::Overlay { lifetime, .. } => *lifetime,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActionOutcome {
    Continue(Option<String>),
    /// The step created resources the pipeline may have to tear down later. A branch collects the
    /// resources of every nested step, so ownership works inside If/Else too.
    ContinueOwned {
        output: Option<String>,
        owned: Vec<SpawnedResource>,
    },
    AbortPipeline { reason: String },
}

mod filesystem;
mod overlay;
mod script;
mod support {
    pub(super) mod command;
}
mod system;
mod webhook;
mod window;

use self::system::set_firewall_rule;

pub use self::filesystem::{execute_archive, execute_file_system};
pub use self::system::is_firewall_rule_active;
pub use self::window::has_matching_window;

// The action families themselves are platform capabilities; these re-exports keep the daemon's
// action surface in one place without duplicating a single implementation.
pub use synector_platform::audio::set_master_volume_scalar;
pub use synector_platform::input::{release_all_simulated_inputs, INPUT_INJECTION_ENABLED};
pub use synector_platform::macro_playback::{
    calculate_sleep_ms, execute_macro_event, has_any_active_macro, is_macro_running,
    stop_all_active_macros, stop_macro_by_id_or_name,
};
pub use synector_platform::process::{
    is_process_alive, kill_process_tree_by_pid, kill_process_tree_by_pid_blocking, trim_working_set,
};

pub struct ActionRunner;

impl ActionRunner {
    #[cfg(test)]
    pub async fn execute(action: &Action, context: &HashMap<String, String>) -> Result<ActionOutcome, String> {
        Self::execute_with_output(action, context).await
    }

    pub async fn execute_with_output(
        action: &Action,
        context: &HashMap<String, String>,
    ) -> Result<ActionOutcome, String> {
        Self::execute_with_output_cancellable(action, context, None).await
    }

    /// Executes one step with an optional process-tree kill switch. A manual step test passes a
    /// [`CommandCancellation`] so `StopTestStep` can terminate a script's whole tree; a pipeline
    /// run passes the token its `ExecGuard` cancels when the run is stopped or the daemon shuts
    /// down, which is the only thing that ends a script without a deadline.
    pub async fn execute_with_output_cancellable(
        action: &Action,
        context: &HashMap<String, String>,
        cancel: Option<Arc<CommandCancellation>>,
    ) -> Result<ActionOutcome, String> {
        match action {
            Action::ExecuteScript { interpreter, script, run_in_window } => {
                let res = Self::run_script_internal_with_cancel(
                    interpreter,
                    script,
                    *run_in_window,
                    context,
                    cancel,
                )
                .await?;
                Ok(ActionOutcome::Continue(res))
            }
            other => Self::execute_void_action_cancellable(other, context, cancel).await,
        }
    }

    async fn run_script_internal_with_cancel(
        interpreter: &synector_core::models::ScriptType,
        script: &str,
        run_in_window: bool,
        context: &HashMap<String, String>,
        cancel: Option<Arc<CommandCancellation>>,
    ) -> Result<Option<String>, String> {
        script::run_script_internal(interpreter, script, run_in_window, context, cancel).await
    }

    async fn execute_void_action_cancellable(
        action: &Action,
        context: &HashMap<String, String>,
        cancel: Option<Arc<CommandCancellation>>,
    ) -> Result<ActionOutcome, String> {
        match action {
            Action::Wait { mode, seconds, condition, timeout_sec, timeout_policy } => {
                match mode {
                    synector_core::models::WaitMode::Timer => {
                        let delay = synector_core::models::duration_from_secs(*seconds)
                            .map_err(|err| format!("wait: {err}"))?;
                        tokio::time::sleep(delay).await;
                        Ok(ActionOutcome::Continue(None))
                    }
                    synector_core::models::WaitMode::UntilCondition => {
                        // A missing condition cannot become true; refusing it here beats
                        // silently succeeding on the first poll (and burning the timeout).
                        let Some(condition) = condition else {
                            return Err(
                                "wait: until_condition mode needs a condition".to_string()
                            );
                        };
                        let timeout = synector_core::models::duration_from_secs(*timeout_sec)
                            .map_err(|err| format!("wait timeout: {err}"))?;
                        let has_timeout = *timeout_sec > 0.0;
                        let start = std::time::Instant::now();

                        // "Rule started" is a state check, but a short pipeline can start and
                        // finish between two polls; remembering the rule's start counter lets the
                        // wait notice that start even after the pipeline is gone.
                        let rule_start_baseline =
                            if let synector_core::models::WaitCondition::RuleStarted { rule_id } = condition {
                                let target = Self::interpolate_tokens(rule_id, context);
                                let target = target.trim().to_string();
                                let starts = crate::rule_activity::snapshot(&target).starts;
                                Some((target, starts))
                            } else {
                                None
                            };

                        loop {
                            let satisfied = match Some(condition) {
                                Some(synector_core::models::WaitCondition::ProcessStarted { process_name, match_mode }) => {
                                    let proc = Self::interpolate_tokens(process_name, context);
                                    let map = synector_platform::process_info::snapshot_process_map();
                                    map.values().any(|name| crate::conditions::matches_process(&proc, name, *match_mode))
                                }
                                Some(synector_core::models::WaitCondition::ProcessExited { process_name, match_mode }) => {
                                    let proc = Self::interpolate_tokens(process_name, context);
                                    let map = synector_platform::process_info::snapshot_process_map();
                                    !map.values().any(|name| crate::conditions::matches_process(&proc, name, *match_mode))
                                }
                                Some(synector_core::models::WaitCondition::WindowOpened { process_name, match_mode }) => {
                                    let proc = Self::interpolate_tokens(process_name, context);
                                    has_matching_window(&proc, *match_mode)
                                }
                                Some(synector_core::models::WaitCondition::WindowClosed { process_name, match_mode }) => {
                                    let proc = Self::interpolate_tokens(process_name, context);
                                    !has_matching_window(&proc, *match_mode)
                                }
                                Some(synector_core::models::WaitCondition::Hotkey { key_combination }) => {
                                    let combo = Self::interpolate_tokens(key_combination, context);
                                    crate::hotkeys::parse_hotkey_vkeys(&combo)
                                        .map(|vkeys| crate::hotkeys::is_hotkey_combination_pressed(&vkeys))
                                        .unwrap_or(false)
                                }
                                Some(synector_core::models::WaitCondition::File { path, condition }) => {
                                    let p = Self::interpolate_tokens(path, context);
                                    match condition {
                                        synector_core::models::WaitFileCondition::Exists => std::path::Path::new(&p).exists(),
                                        synector_core::models::WaitFileCondition::Deleted => !std::path::Path::new(&p).exists(),
                                    }
                                }
                                Some(synector_core::models::WaitCondition::RuleStarted { rule_id }) => {
                                    let target = Self::interpolate_tokens(rule_id, context);
                                    let target = target.trim();
                                    if target.is_empty() {
                                        false
                                    } else {
                                        let snapshot = crate::rule_activity::snapshot(target);
                                        snapshot.active > 0
                                            || rule_start_baseline.as_ref().is_some_and(
                                                |(baseline_target, starts)| {
                                                    baseline_target == target && snapshot.starts > *starts
                                                },
                                            )
                                    }
                                }
                                Some(synector_core::models::WaitCondition::RuleStopped { rule_id }) => {
                                    let target = Self::interpolate_tokens(rule_id, context);
                                    let target = target.trim();
                                    !target.is_empty()
                                        && !crate::rule_activity::is_running(target)
                                }
                                None => false,
                            };

                            if satisfied {
                                return Ok(ActionOutcome::Continue(None));
                            }

                            if has_timeout && start.elapsed() >= timeout {
                                match timeout_policy {
                                    synector_core::models::WaitTimeoutPolicy::Abort => {
                                        return Ok(ActionOutcome::AbortPipeline {
                                            reason: format!("Wait condition timed out after {:.1}s", timeout_sec),
                                        });
                                    }
                                    synector_core::models::WaitTimeoutPolicy::Continue => {
                                        return Ok(ActionOutcome::Continue(None));
                                    }
                                }
                            }

                            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        }
                    }
                }
            }

            Action::Check { condition } => {
                let satisfied = crate::conditions::evaluate_condition(condition);
                if satisfied {
                    Ok(ActionOutcome::Continue(None))
                } else {
                    Ok(ActionOutcome::AbortPipeline {
                        reason: "Check condition not met".to_string(),
                    })
                }
            }

            Action::Firewall { process_name, action } => {
                let proc_name = Self::interpolate_tokens(process_name, context);
                set_firewall_rule(&proc_name, *action).await?;
                Ok(ActionOutcome::Continue(None))
            }

            Action::IfElse { conditions, then_actions, else_if_branches, else_actions } => {
                let is_true = if !conditions.is_empty() {
                    crate::conditions::evaluate_rule_conditions(conditions)
                } else {
                    true
                };
                let mut last_output: Option<String> = None;
                let mut owned: Vec<SpawnedResource> = Vec::new();
                if is_true {
                    for sub_action in then_actions {
                        let outcome = Box::pin(Self::execute_with_output_cancellable(sub_action, context, cancel.clone())).await?;
                        if let Err(abort) = absorb_sub_outcome(outcome, &mut last_output, &mut owned) {
                            return Ok(abort);
                        }
                    }
                } else {
                    let mut matched = false;
                    for branch in else_if_branches {
                        if !branch.conditions.is_empty() && crate::conditions::evaluate_rule_conditions(&branch.conditions) {
                            for sub_action in &branch.actions {
                                let outcome = Box::pin(Self::execute_with_output_cancellable(sub_action, context, cancel.clone())).await?;
                                if let Err(abort) = absorb_sub_outcome(outcome, &mut last_output, &mut owned) {
                                    return Ok(abort);
                                }
                            }
                            matched = true;
                            break;
                        }
                    }
                    if !matched {
                        for sub_action in else_actions {
                            let outcome = Box::pin(Self::execute_with_output_cancellable(sub_action, context, cancel.clone())).await?;
                            if let Err(abort) = absorb_sub_outcome(outcome, &mut last_output, &mut owned) {
                                return Ok(abort);
                            }
                        }
                    }
                }
                // The branch output feeds `{PrevOutput}` / `{StepN.Output}` in the parent
                // pipeline; discarding it made a nested ExecuteScript unusable. A branch that
                // started owned resources hands them up with the output.
                if owned.is_empty() {
                    Ok(ActionOutcome::Continue(last_output))
                } else {
                    Ok(ActionOutcome::ContinueOwned {
                        output: last_output,
                        owned,
                    })
                }
            }

            Action::RuleControl { rule_id, operation, wait } => {
                let target = Self::interpolate_tokens(rule_id, context);
                let caller = crate::rule_call::caller_from_context(context);
                match operation {
                    synector_core::models::RuleControlOperation::Call => {
                        crate::rule_call::call_rule(&target, *wait, caller).await?
                    }
                    synector_core::models::RuleControlOperation::Stop => {
                        crate::rule_call::stop_rule(&target, caller).await?
                    }
                }
                Ok(ActionOutcome::Continue(None))
            }

            Action::StartProcess { lifetime, .. } => {
                let spawned = synector_platform::process::execute_start(action, context).await?;
                match spawned {
                    Some(spawned) if *lifetime != ResourceLifetime::Detach => {
                        Ok(ActionOutcome::ContinueOwned {
                            output: None,
                            owned: vec![SpawnedResource::Process {
                                pid: spawned.pid,
                                image_path: spawned.image_path,
                                lifetime: *lifetime,
                            }],
                        })
                    }
                    _ => Ok(ActionOutcome::Continue(None)),
                }
            }

            Action::Overlay { lifetime, .. } => {
                let shown = overlay::execute(action, context)?;
                match shown {
                    // Even a detached overlay is recorded for the run: it must not count as a
                    // running resource, but stopping the rule still hides the exact show it made.
                    Some((overlay_id, generation)) => Ok(ActionOutcome::ContinueOwned {
                        output: None,
                        owned: vec![SpawnedResource::Overlay {
                            overlay_id,
                            generation,
                            lifetime: *lifetime,
                        }],
                    }),
                    None => Ok(ActionOutcome::Continue(None)),
                }
            }

            other => {
                Self::execute_standard_void_action(other, context).await?;
                Ok(ActionOutcome::Continue(None))
            }
        }
    }

    pub(crate) async fn execute_standard_void_action(action: &Action, context: &HashMap<String, String>) -> Result<(), String> {
        match action {
            Action::StartProcess { .. } => {
                let _ = synector_platform::process::execute_start(action, context).await?;
                Ok(())
            }
            Action::KillProcess { .. } | Action::ProcessTuning { .. }
            | Action::TrimWorkingSet { .. } => synector_platform::process::execute(action, context).await,
            Action::Window { .. } => window::execute(action, context),
            Action::PowerPlan { .. } | Action::SystemPower { .. } | Action::Notification { .. }
            | Action::PlaySound { .. } | Action::Display { .. } => system::execute(action, context).await,
            Action::DiscordRpcSet { .. } | Action::DiscordRpcClear => system::execute_discord(action, context).await,
            Action::HttpWebhook { .. } => webhook::execute(action, context).await,
            Action::AudioControl { .. } | Action::AudioFormat { .. } | Action::DefaultDevice { .. } => synector_platform::audio::execute(action, context).await,
            Action::ExecuteScript { .. } => script::execute(action, context, None).await,
            Action::Macro { .. } => synector_platform::macro_playback::execute(action, context).await,
            Action::Archive { .. } => filesystem::execute_archive_action(action, context).await,
            Action::FileSystem { .. } => filesystem::execute_fs_action(action, context),
            Action::Overlay { .. } => {
                let _ = overlay::execute(action, context)?;
                Ok(())
            }
            Action::Wait { .. } | Action::Check { .. } | Action::Firewall { .. } | Action::IfElse { .. }
            | Action::RuleControl { .. } => {
                unreachable!("control-flow actions are dispatched by execute_void_action_cancellable")
            }
        }
    }

    pub fn interpolate_tokens(text: &str, context: &HashMap<String, String>) -> String {
        synector_platform::tokens::interpolate_tokens(text, context)
    }
}

/// Folds one nested If/Else step's outcome into the branch's output/resource accumulators.
/// An abort is handed back unchanged so the parent pipeline halts with the nested reason.
fn absorb_sub_outcome(
    outcome: ActionOutcome,
    last_output: &mut Option<String>,
    owned: &mut Vec<SpawnedResource>,
) -> Result<(), ActionOutcome> {
    match outcome {
        ActionOutcome::Continue(output) => {
            if output.is_some() {
                *last_output = output;
            }
            Ok(())
        }
        ActionOutcome::ContinueOwned {
            output,
            owned: sub_owned,
        } => {
            if output.is_some() {
                *last_output = output;
            }
            owned.extend(sub_owned);
            Ok(())
        }
        ActionOutcome::AbortPipeline { reason } => {
            Err(ActionOutcome::AbortPipeline { reason })
        }
    }
}

#[cfg(test)]
mod tests;
