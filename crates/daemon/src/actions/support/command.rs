//! Action-side view of the shared subprocess helpers and the action wall-clock ceilings.
//!
//! The bounded runner, `CommandOutcome` and the PowerShell command constructors live in the
//! platform's `command` module; the ceilings are part of the action contract and live next to
//! `max_execution_duration` in the core crate. This module keeps both reachable under the
//! action-family import paths.

pub(in crate::actions) use synector_core::models::budget::{ARCHIVE_TIMEOUT, SCRIPT_TIMEOUT};
pub(in crate::actions) use synector_platform::command::{
    apply_no_window, powershell_command, powershell_helper_command, run_command_bounded_async,
    run_command_bounded_tracked_async, run_system_tool, CommandCancellation,
    UTILITY_TIMEOUT,
};

pub(in crate::actions) fn ps_single_quoted(value: &str) -> String {
    synector_platform::win_args::ps_single_quoted(value)
}
