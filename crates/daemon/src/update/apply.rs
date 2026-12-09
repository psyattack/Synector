use std::path::Path;
use std::process::Command;

use synector_core::arg_spellings::{DAEMON, WAIT_FOR_PID};
use synector_core::ipc::InstallMode;
use synector_platform::updater::{health, swap_pending_executable};

/// Stops Synector processes before an update replaces files. Returns true when the GUI was running
/// and should be restored, false for a daemon-only restart. The daemon is the only update
/// initiator: the GUI triggers updates over IPC, so the caller always runs in the daemon.
pub fn shutdown_for_update() -> bool {
    let gui_running = synector_platform::single_instance::is_gui_running();
    set_gui_closed_during_update(!gui_running);
    if gui_running {
        synector_platform::single_instance::close_existing_gui_window();
    }
    // Cleanly and synchronously dismiss all overlays before replacing binaries.
    crate::overlay_manager::hide_all_sync();
    std::thread::sleep(std::time::Duration::from_millis(200));
    gui_running
}

pub use synector_platform::updater::{is_gui_closed_during_update, set_gui_closed_during_update};

/// Replaces the executable in place and starts the new build.
///
/// Windows lets a running image be renamed, so the swap happens here, in the running daemon: the
/// executable becomes `<exe>.old` and the staged file takes its place. The new process is then
/// started directly with `--wait-for-pid <this pid>`, so it stays quiet until this process has
/// exited and the single-instance guard and the named pipe are free. Nothing else is involved:
/// there is no helper executable and no script, and a failed relaunch restores the previous
/// binary instead of leaving the installation without one.
///
/// The previous binary stays on disk as `<exe>.old` and the update marker records `target_version`
/// until the new build has proven it runs; the next start-up clears both.
pub fn apply_update_and_restart(
    exe_path: &Path,
    pending_path: &Path,
    target_version: &str,
) -> Result<(), String> {
    synector_core::logging::info("UPDATER", "Applying update and restarting Synector");

    let mut old_path = exe_path.with_extension("old");
    if old_path.exists() && std::fs::remove_file(&old_path).is_err() {
        old_path = exe_path.with_extension(format!("old.{}", std::process::id()));
    }

    swap_pending_executable(exe_path, pending_path, &old_path)?;
    health::mark_pending(InstallMode::Portable, target_version);

    let mut cmd = Command::new(exe_path);
    if is_gui_closed_during_update() {
        cmd.arg(DAEMON);
    }
    cmd.arg(WAIT_FOR_PID).arg(std::process::id().to_string());
    synector_platform::win_args::apply_no_window(&mut cmd);

    match cmd.spawn() {
        Ok(_) => {
            synector_core::logging::info("UPDATER", "Update applied; the new build takes over");
            std::process::exit(0);
        }
        Err(error) => {
            // The swap already happened: put the previous binary back before reporting, so the
            // installation is never left with a build that cannot start.
            health::clear_pending();
            let restored = std::fs::rename(&old_path, exe_path);
            Err(match restored {
                Ok(()) => format!(
                    "Failed to start the updated executable: {error}; the previous executable was restored"
                ),
                Err(restore_error) => format!(
                    "Failed to start the updated executable: {error}; the previous executable is kept at {} but could not be restored: {restore_error}",
                    old_path.display()
                ),
            })
        }
    }
}

/// Restores `<exe>.old` after an update that never proved it can run, and starts it again.
///
/// The calling process is the one that noticed the failure, so it selects the role to restart.
/// The marker is already gone by the time this runs (the start-up evaluation removes a failed one),
/// which keeps a broken build from being rolled back in a loop.
pub fn rollback_failed_update(restart_as_daemon: bool) -> Result<(), String> {
    let exe_path = std::env::current_exe()
        .map_err(|error| format!("Failed to resolve the running executable: {error}"))?;
    let old_path = exe_path.with_extension("old");
    if !old_path.is_file() {
        return Err(format!(
            "The previous executable is not available at {}",
            old_path.display()
        ));
    }

    let failed_path = exe_path.with_extension("failed");
    let _ = std::fs::remove_file(&failed_path);
    std::fs::rename(&exe_path, &failed_path).map_err(|error| {
        format!("Failed to move the failed executable aside: {error}")
    })?;
    if let Err(error) = std::fs::rename(&old_path, &exe_path) {
        let _ = std::fs::rename(&failed_path, &exe_path);
        return Err(format!(
            "Failed to restore the previous executable: {error}"
        ));
    }

    synector_core::logging::warn("UPDATER", "The updated build did not start; restoring the previous one");
    let mut cmd = Command::new(&exe_path);
    if restart_as_daemon {
        cmd.arg(DAEMON);
    }
    cmd.arg(WAIT_FOR_PID).arg(std::process::id().to_string());
    synector_platform::win_args::apply_no_window(&mut cmd);
    cmd.spawn()
        .map_err(|error| format!("Failed to restart the previous build: {error}"))?;
    std::process::exit(0);
}
