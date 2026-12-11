//! Wall-clock ceilings for one daemon-side execution of an action.
//!
//! These are part of the IPC contract, not of any handler: the GUI tests a step by sending the
//! action to the daemon and waiting for the reply, so the client's round-trip bound is
//! [`max_execution_duration`] plus a fixed slack window (see `ipc::client`). Where an action has a
//! ceiling, the platform helpers that run its subprocesses enforce the same value, which is why the
//! constants live here instead of next to those helpers.

use std::time::Duration;

use super::{duration_from_secs, Action, RuleControlOperation, WaitMode};

/// Upper bound for an action whose own contract has no finite ceiling. The value is the validated
/// maximum for a `Wait` timeout; it is a safety net that lets the inline step-test round-trip
/// terminate, never an expected duration.
pub const UNBOUNDED_ACTION_CEILING: Duration = Duration::from_secs(86_400);

/// Archive payloads are large.
pub const ARCHIVE_TIMEOUT: Duration = Duration::from_secs(600);

/// Elevation waits for a UAC prompt.
pub const ELEVATION_TIMEOUT: Duration = Duration::from_secs(120);

/// A system tool that only flips a switch.
pub const UTILITY_TIMEOUT: Duration = Duration::from_secs(20);

/// The audio helper talks to a COM endpoint; slow paths exist but are bounded.
pub const AUDIO_HELPER_TIMEOUT: Duration = Duration::from_secs(30);

/// One outbound webhook request.
pub const WEBHOOK_TIMEOUT: Duration = Duration::from_secs(15);

/// Longest wall-clock time one daemon-side execution of `action` may legitimately occupy.
///
/// The values are the ceilings the handlers themselves enforce on their helper subprocesses; the
/// slack covers an action that issues more than one helper. An action without a ceiling of its own
/// — a `Wait` on a condition without a timeout, a user script, an infinite macro — reports
/// [`UNBOUNDED_ACTION_CEILING`] so a legitimate long run is never cut short by the client.
///
/// A new action must state its ceiling here: the match is exhaustive on purpose.
pub fn max_execution_duration(action: &Action) -> Duration {
    match action {
        Action::Wait { mode, seconds, timeout_sec, .. } => match mode {
            WaitMode::Timer => duration_from_secs(*seconds).unwrap_or_default(),
            WaitMode::UntilCondition if *timeout_sec > 0.0 => {
                duration_from_secs(*timeout_sec).unwrap_or_default()
            }
            WaitMode::UntilCondition => UNBOUNDED_ACTION_CEILING,
        },
        Action::ExecuteScript { run_in_window, .. } => {
            // A script launched in its own window returns as soon as the window is spawned. A
            // background script has no deadline of its own — it ends when it exits or the run is
            // stopped — so only the client's safety net bounds an inline step test.
            if *run_in_window {
                Duration::ZERO
            } else {
                UNBOUNDED_ACTION_CEILING
            }
        }
        Action::StartProcess { run_as_admin, .. } => {
            // Elevation waits for the UAC prompt; a plain spawn returns immediately.
            if *run_as_admin {
                ELEVATION_TIMEOUT
            } else {
                Duration::ZERO
            }
        }
        Action::KillProcess { .. }
        | Action::Firewall { .. }
        | Action::Notification { .. }
        | Action::PowerPlan { .. }
        | Action::SystemPower { .. }
        | Action::DiscordRpcSet { .. } => UTILITY_TIMEOUT,
        Action::AudioControl { .. } | Action::AudioFormat { .. } | Action::DefaultDevice { .. } => {
            AUDIO_HELPER_TIMEOUT
        }
        Action::HttpWebhook { .. } => WEBHOOK_TIMEOUT,
        Action::IfElse { then_actions, else_if_branches, else_actions, .. } => {
            // Exactly one branch runs, so the longest branch bounds the action.
            let mut longest =
                action_sequence_duration(then_actions).max(action_sequence_duration(else_actions));
            for branch in else_if_branches {
                longest = longest.max(action_sequence_duration(&branch.actions));
            }
            longest
        }
        Action::RuleControl { wait, operation, .. } => match operation {
            RuleControlOperation::Call if *wait => UNBOUNDED_ACTION_CEILING,
            _ => Duration::ZERO,
        },
        Action::Macro { .. } | Action::Archive { .. } | Action::FileSystem { .. } => {
            // An infinite macro, an archive (its zip path has no deadline) or a large file
            // copy has no guaranteed internal ceiling.
            UNBOUNDED_ACTION_CEILING
        }
        Action::Window { .. }
        | Action::ProcessTuning { .. }
        | Action::PlaySound { .. }
        | Action::Check { .. }
        | Action::Display { .. }
        | Action::TrimWorkingSet { .. }
        | Action::DiscordRpcClear
        | Action::Overlay { .. } => Duration::ZERO,
    }
}

/// Wall clock of a sequentially executed action list.
fn action_sequence_duration(actions: &[Action]) -> Duration {
    actions.iter().fold(Duration::ZERO, |total, action| {
        total.saturating_add(max_execution_duration(action))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ScriptType;

    /// A script waits for its own exit, so the client must not apply a shorter action ceiling: a
    /// backup that takes an hour is a normal run, not a hung daemon.
    #[test]
    fn test_a_background_script_reports_the_unbounded_ceiling() {
        let background = Action::ExecuteScript {
            interpreter: ScriptType::PowerShell,
            script: "Start-Sleep -Seconds 3600".into(),
            run_in_window: false,
        };
        assert_eq!(max_execution_duration(&background), UNBOUNDED_ACTION_CEILING);

        let in_window = Action::ExecuteScript {
            interpreter: ScriptType::PowerShell,
            script: String::new(),
            run_in_window: true,
        };
        assert_eq!(max_execution_duration(&in_window), Duration::ZERO);
    }
}
