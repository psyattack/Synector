use std::path::{Path, PathBuf};
use std::process::Command;

use synector_core::arg_spellings::{DAEMON, WAIT_FOR_PID};
use synector_core::ipc::InstallMode;
use synector_platform::updater::{health, swap_pending_executable, CONSOLE_EXE_FILE};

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

/// Replaces the executables in place and starts the new build.
///
/// Windows lets a running image be renamed, so the swap happens here, in the running daemon: an
/// executable becomes `<exe>.old` and the staged file takes its place. The new process is then
/// started directly with `--wait-for-pid <this pid>`, so it stays quiet until this process has
/// exited and the single-instance guard and the named pipe are free. Nothing else is involved:
/// there is no helper executable and no script, and a failed relaunch restores the previous
/// binaries instead of leaving the installation without one.
///
/// The application and the console CLI are one build: the CLI is swapped first, so a failure there
/// aborts the update before the application is touched. Both previous images stay as `<name>.old`
/// rollback points, and the update marker records `target_version` until the new build has proven
/// it runs; the next start-up clears both.
pub fn apply_update_and_restart(
    exe_path: &Path,
    pending_path: &Path,
    cli_pending: Option<&Path>,
    target_version: &str,
) -> Result<(), String> {
    synector_core::logging::info("UPDATER", "Applying update and restarting Synector");

    // The console CLI must match the application: a newer CLI with an older application (or the
    // reverse) could disagree about the configuration version and the IPC protocol.
    let cli_swap = match cli_pending {
        Some(pending) => swap_console_cli(pending)?,
        None => None,
    };

    let mut old_path = exe_path.with_extension("old");
    if old_path.exists() && std::fs::remove_file(&old_path).is_err() {
        old_path = exe_path.with_extension(format!("old.{}", std::process::id()));
    }

    if let Err(error) = swap_pending_executable(exe_path, pending_path, &old_path) {
        restore_console_cli(cli_swap.as_ref());
        return Err(error);
    }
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
            // The swap already happened: put the previous binaries back before reporting, so the
            // installation is never left with a build that cannot start.
            health::clear_pending();
            let restored = std::fs::rename(&old_path, exe_path);
            restore_console_cli(cli_swap.as_ref());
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

/// The previous console CLI, moved aside for the rollback point of an update.
struct ConsoleCliSwap {
    target: PathBuf,
    old: PathBuf,
}

/// Swaps in the staged console CLI beside the application.
///
/// Returns `None` when the portable copy does not ship the CLI: the optional file is never added
/// behind the user's back. The previous CLI is kept at `<cli>.old` until the new build confirms,
/// and [`restore_console_cli`] puts it back when the application cannot be started.
fn swap_console_cli(pending: &Path) -> Result<Option<ConsoleCliSwap>, String> {
    let target = pending.with_extension("exe");
    if !target.is_file() {
        let _ = std::fs::remove_file(pending);
        return Ok(None);
    }
    let mut old = target.with_extension("old");
    if old.exists() && std::fs::remove_file(&old).is_err() {
        old = target.with_extension(format!("old.{}", std::process::id()));
    }
    std::fs::rename(&target, &old).map_err(|error| {
        format!(
            "Failed to move the console CLI aside ({}): {error}",
            old.display()
        )
    })?;
    if let Err(error) = std::fs::rename(pending, &target) {
        let _ = std::fs::rename(&old, &target);
        return Err(format!(
            "Failed to place the new console CLI ({}): {error}; the previous CLI was restored",
            target.display()
        ));
    }
    Ok(Some(ConsoleCliSwap { target, old }))
}

/// Puts the previous console CLI back after a failed application swap or launch.
///
/// The freshly placed CLI was never started here, so it is removed before the previous one is
/// moved back. A failure is logged and leaves the images to the next start-up's cleanup.
fn restore_console_cli(swap: Option<&ConsoleCliSwap>) {
    let Some(swap) = swap else {
        return;
    };
    if let Err(error) = std::fs::remove_file(&swap.target) {
        synector_core::logging::warn(
            "UPDATER",
            &format!(
                "Failed to remove the new console CLI ({}): {error}",
                swap.target.display()
            ),
        );
        return;
    }
    if let Err(error) = std::fs::rename(&swap.old, &swap.target) {
        synector_core::logging::error(
            "UPDATER",
            &format!(
                "Failed to restore the previous console CLI from {}: {error}",
                swap.old.display()
            ),
        );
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
    // The application is back at the previous build; the CLI that belongs to it must follow.
    restore_console_cli_after_rollback(&exe_path);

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

/// Restores the console CLI that belongs to the previous application build.
///
/// The update swaps the CLI before the application, so a rollback must put the old CLI back or the
/// pair would disagree about the configuration version. Failures are logged, not fatal: the
/// application is the priority, and the next start-up retires stale images.
fn restore_console_cli_after_rollback(exe_path: &Path) {
    let cli = exe_path.with_file_name(CONSOLE_EXE_FILE);
    let old = cli.with_extension("old");
    if !old.is_file() {
        return;
    }
    let failed = cli.with_extension("failed");
    let _ = std::fs::remove_file(&failed);
    if cli.is_file() {
        if let Err(error) = std::fs::rename(&cli, &failed) {
            synector_core::logging::error(
                "UPDATER",
                &format!(
                    "Failed to move the failed console CLI aside ({}): {error}",
                    cli.display()
                ),
            );
            return;
        }
    }
    if let Err(error) = std::fs::rename(&old, &cli) {
        let _ = std::fs::rename(&failed, &cli);
        synector_core::logging::error(
            "UPDATER",
            &format!(
                "Failed to restore the previous console CLI ({}): {error}",
                cli.display()
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn test_directory(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "synector_apply_{name}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create test directory");
        dir
    }

    #[test]
    fn test_console_cli_swap_replaces_the_existing_cli() {
        let dir = test_directory("replace");
        let cli = dir.join("Synector-cli.exe");
        let pending = dir.join("Synector-cli.pending");
        std::fs::write(&cli, b"old").expect("write cli");
        std::fs::write(&pending, b"new").expect("write pending");

        let swap = swap_console_cli(&pending).expect("swap").expect("existing cli");

        assert_eq!(std::fs::read(&cli).expect("read cli"), b"new");
        assert_eq!(std::fs::read(&swap.old).expect("read old"), b"old");
        assert!(!pending.exists(), "the staged copy must be consumed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_console_cli_swap_keeps_an_absent_cli_absent() {
        let dir = test_directory("absent");
        let cli = dir.join("Synector-cli.exe");
        let pending = dir.join("Synector-cli.pending");
        std::fs::write(&pending, b"new").expect("write pending");

        let swap = swap_console_cli(&pending).expect("swap");

        assert!(swap.is_none(), "an absent CLI is not created");
        assert!(!cli.exists(), "the optional CLI must not be created");
        assert!(!pending.exists(), "the staged copy must not be left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_console_cli_restore_puts_the_previous_cli_back() {
        let dir = test_directory("restore");
        let cli = dir.join("Synector-cli.exe");
        let pending = dir.join("Synector-cli.pending");
        std::fs::write(&cli, b"old").expect("write cli");
        std::fs::write(&pending, b"new").expect("write pending");
        let swap = swap_console_cli(&pending).expect("swap").expect("existing cli");

        restore_console_cli(Some(&swap));

        assert_eq!(std::fs::read(&cli).expect("read cli"), b"old");
        assert!(!swap.old.exists(), "the rollback image is consumed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_rollback_restores_the_matching_console_cli() {
        let dir = test_directory("rollback_cli");
        let cli = dir.join("Synector-cli.exe");
        std::fs::write(&cli, b"new").expect("write cli");
        std::fs::write(cli.with_extension("old"), b"old").expect("write old");

        restore_console_cli_after_rollback(&dir.join("Synector.exe"));

        assert_eq!(std::fs::read(&cli).expect("read cli"), b"old");
        assert_eq!(
            std::fs::read(cli.with_extension("failed")).expect("read failed"),
            b"new",
            "the failed CLI waits for the next start-up cleanup"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_rollback_without_a_console_cli_is_a_no_op() {
        let dir = test_directory("rollback_no_cli");
        restore_console_cli_after_rollback(&dir.join("Synector.exe"));
        assert!(!dir.join("Synector-cli.exe").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
