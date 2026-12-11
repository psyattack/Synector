//! The frozen process dispatch sequence.
//!
//! The order is a product contract (AGENTS.md "Execution model"): logging and the panic hook →
//! standalone overlay fast path → runtime argument validation → `--help` → pending-update
//! evaluation → update-file cleanup → `--status` → `--run-rule` → self-elevation → daemon or GUI.
//! Every stage that handles the invocation returns instead of falling through, so no later stage
//! can run as a side effect of an earlier one.
//!
//! The rule-authoring interface is a separate console executable with its own parser; the
//! application neither accepts its spellings nor knows its code.
//!
//! [U13-001]: runtime validation sits before update cleanup, elevation and the daemon/GUI start
//! so a typo cannot launch the elevated GUI.

use crate::app::args::{
    parse_run_rule_argument, validate_runtime_arguments, Argument, LaunchContext, RunRuleArgument,
    RuntimeArgumentError, RUNTIME_USAGE,
};
use crate::app::{cleanup, console, run_rule, spawn, status};

/// Runs logging start-up and then the frozen dispatch stages.
pub(crate) fn run() {
    let logging_report = synector_core::logging::init();
    synector_core::logging::install_panic_hook();
    report_logging_init(&logging_report);

    let launch = LaunchContext::from_env();

    // 0. Update restart handshake: the build this process replaced may still be exiting. Waiting
    //    here keeps the fresh process from racing the single-instance guard and the daemon pipe.
    if let Some(pid) = launch.wait_for_pid() {
        wait_for_process_exit(pid);
    }

    // 1. Fast-path: standalone overlay window processes should NEVER touch update files or single
    //    instance mutexes.
    if let Some(overlay) = launch.overlay() {
        if let Err(e) = synector_ui::overlay_window::run_overlay_window(
            overlay.overlay_id,
            overlay.calibration,
            overlay.override_text,
            overlay.duration_ms,
            overlay.overlay_data,
        ) {
            synector_core::logging::error("OVERLAY", &format!("Failed to launch overlay window: {e}"));
            eprintln!("Failed to launch overlay window: {e}");
        }
        return;
    }

    // 2. Reject a mistyped or malformed runtime argument before any side effect: unknown flags must
    //    not fall through to update cleanup, UAC self-elevation and a daemon/GUI start ([U13-001]).
    if let Err(error) = validate_runtime_arguments(launch.argv()) {
        report_runtime_usage_error(&error);
    }

    // 3. A bare help request prints the application usage and returns before any side effect. The
    //    rule-authoring CLI has its own executable and help text.
    if launch.contains(Argument::Help) {
        console::ensure_console();
        println!("{RUNTIME_USAGE}");
        return;
    }

    // 4. A freshly applied update has to prove it can run before anything else touches its files:
    //    a start that finds an unconfirmed marker rolls a portable copy back or reports an installed
    //    failure. It runs before the update cleanup, which deletes the `<exe>.old` it may need, and
    //    only for the roles that stay alive — a status or run-rule client must not restart the
    //    application behind the console command that is running.
    if is_runtime_role(&launch) {
        evaluate_pending_update(&launch);
    }

    // 5. Clean up update files: the `.old` executable unconditionally, temporary update files only
    //    while the daemon is offline (it may be downloading into one of them).
    cleanup::run_update_cleanup();

    // 6. One-shot daemon status report.
    if launch.contains(Argument::Status) {
        status::report_status();
        return;
    }

    // 7. Direct rule execution via a shortcut: --run-rule <rule_id>.
    match parse_run_rule_argument(launch.argv()) {
        RunRuleArgument::RuleId(rule_id) => {
            run_rule::run_direct_rule(&rule_id);
            return;
        }
        RunRuleArgument::MissingValue => {
            eprintln!("Usage error: --run-rule requires a non-empty rule id.");
            std::process::exit(2);
        }
        RunRuleArgument::Absent => {}
    }

    // 8. Auto-elevate to Administrator rights by default for system-wide ETW & UIPI input control.
    //    The decision reads the token's integrity level: a Windows 11 "highest available" task can
    //    start this build with a full token at Medium integrity, which has the UAC flag but no
    //    administrator rights, so it must relaunch like any other unelevated start. The relaunch
    //    carries ELEVATION_RETRY and never elevates again.
    #[cfg(windows)]
    if !launch.no_elevate() && !launch.elevation_retry() {
        if crate::app::elevation::relaunch_elevated(&launch) {
            synector_core::logging::info("APP", "Not elevated: relaunching Synector as administrator");
            return;
        }
        if !synector_platform::process_info::is_elevated() {
            synector_core::logging::warn(
                "APP",
                "Self-elevation did not produce administrator rights; continuing unelevated",
            );
        }
    }
    #[cfg(windows)]
    if !launch.no_elevate()
        && launch.elevation_retry()
        && !synector_platform::process_info::is_elevated()
    {
        synector_core::logging::warn(
            "APP",
            "The elevated relaunch still runs without administrator rights; continuing",
        );
    }

    if launch.is_daemon() {
        synector_daemon::run_daemon();
    } else {
        // Both default execution and --gui ensure background daemon is running before opening GUI.
        if let Err(err) = spawn::ensure_daemon_running(launch.no_elevate()) {
            synector_core::logging::error("DAEMON", &err);
            eprintln!("{err}");
        }
        if let Err(e) = synector_ui::run_gui() {
            synector_core::logging::error("GUI", &format!("Failed to launch GUI: {e}"));
            eprintln!("Failed to launch GUI: {e}");
        }
    }
}

/// True when this invocation becomes the running application rather than a one-shot client.
fn is_runtime_role(launch: &LaunchContext) -> bool {
    if launch.contains(Argument::Status) {
        return false;
    }
    !matches!(parse_run_rule_argument(launch.argv()), RunRuleArgument::RuleId(_))
}

/// Decides what a pending update marker means for this start.
///
/// The marker is written before the restart and cleared by a daemon that stays up. Finding one from
/// an earlier attempt means the new build never proved itself: the portable copy is restored from
/// <exe>.old, while an installed copy cannot replace its own files and reports the failure.
fn evaluate_pending_update(launch: &LaunchContext) {
    use synector_core::ipc::InstallMode;
    use synector_platform::updater::health::{self, FailureKind, StartupState};

    let version = env!("CARGO_PKG_VERSION");
    let restart_as_daemon = launch.is_daemon();
    match health::startup_state(version, restart_as_daemon) {
        StartupState::Failed(InstallMode::Portable) => {
            synector_core::logging::error(
                "UPDATER",
                "The updated build did not start; restoring the previous executable",
            );
            health::write_failure_notice(FailureKind::RolledBack, version);
            if let Err(error) = synector_daemon::update::rollback_failed_update(restart_as_daemon) {
                synector_core::logging::error("UPDATER", &error);
            }
        }
        StartupState::Failed(InstallMode::Installed) => {
            synector_core::logging::error(
                "UPDATER",
                "The installed update did not start correctly; reinstall Synector from the release page",
            );
            health::write_failure_notice(FailureKind::Failed, version);
        }
        StartupState::None | StartupState::InProgress => {}
    }
}

/// Waits for the process a fresh update produced, bounded so a recycled pid cannot hang start-up.
#[cfg(windows)]
fn wait_for_process_exit(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};

    let Ok(handle) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else {
        return;
    };
    unsafe {
        let _ = WaitForSingleObject(handle, 15_000);
        let _ = CloseHandle(handle);
    }
}

/// Reports a malformed runtime invocation on stderr and exits with the usage status.
fn report_runtime_usage_error(error: &RuntimeArgumentError) -> ! {
    // Release builds are GUI-subsystem executables; reattach the parent console so the usage error
    // is actually visible when a console launches the app with a malformed command line.
    console::ensure_console();
    synector_core::logging::error("APP", &format!("Invalid command line: {error}"));
    eprintln!("error: {error}");
    eprintln!("{RUNTIME_USAGE}");
    std::process::exit(2);
}

/// Surfaces a logging-init failure once.
///
/// `logging::init` already reports the first file-logging failure on stderr, but its return value
/// used to be discarded, so a degraded run stayed silent. A release GUI-subsystem build has no
/// console, so this explicit line is the diagnostic trace for a broken log directory.
fn report_logging_init(report: &synector_core::logging::InitReport) {
    if let Some(error) = &report.error {
        eprintln!("[Synector] File logging is unavailable for this run: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_logging_init_report_is_surfaced_without_panicking() {
        // A healthy report prints nothing; a failed one prints one diagnostic line. Both must be
        // side-effect free for the rest of start-up.
        report_logging_init(&synector_core::logging::InitReport { error: None });
        report_logging_init(&synector_core::logging::InitReport {
            error: Some("logs directory is not writable".to_string()),
        });
    }
}
