//! Background-daemon start-up: the serialized spawn guard and the pipe wait that proves the daemon
//! is ready before the GUI connects.
//!
//! The child argument list is written here — `--daemon --spawned-by-gui [--no-elevate]` — and is
//! checked against the shared runtime vocabulary by the tests.

use std::env;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use synector_core::ipc::IpcClient;

/// How long a freshly spawned daemon gets to start serving the named pipe.
const DAEMON_START_TIMEOUT: Duration = Duration::from_secs(2);
/// Interval between daemon pipe probes while a start-up is in flight.
const DAEMON_START_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Starts the background daemon when it is not already reachable.
///
/// `no_elevate` is the user's `--no-elevate` opt-out, computed once by the launch context: it
/// must cover the whole process tree, not just the GUI, so the child inherits it.
///
/// Check and spawn are serialized behind a short-lived named mutex, so two concurrent launches
/// (double-click, or a second start racing start-up) cannot both spawn a daemon. The child is
/// inspected while the pipe is awaited, so a failed or immediately exited daemon is reported
/// instead of silently opening a disconnected GUI.
pub(crate) fn ensure_daemon_running(no_elevate: bool) -> Result<(), String> {
    if IpcClient::is_daemon_running() {
        synector_core::logging::debug("DAEMON", "Background daemon is already running");
        return Ok(());
    }

    let Some(_spawn_guard) = synector_platform::single_instance::SingleInstanceGuard::acquire_daemon_spawn()
    else {
        // Another process is preparing or spawning the daemon: wait for its pipe instead.
        return wait_for_daemon_pipe(DAEMON_START_TIMEOUT).ok_or_else(|| {
            "Another Synector instance is starting the background daemon, but it did not become ready"
                .to_string()
        });
    };

    // The other starter may have finished between the first probe and taking the guard.
    if IpcClient::is_daemon_running() {
        return Ok(());
    }

    let exe_path = env::current_exe().unwrap_or_default();

    if !exe_path.exists() {
        synector_core::logging::error(
            "DAEMON",
            &format!(
                "Daemon executable path does not exist: {}",
                exe_path.display()
            ),
        );
        return Err(format!(
            "Daemon executable path does not exist: {}",
            exe_path.display()
        ));
    }

    let mut cmd = Command::new(&exe_path);
    cmd.args(daemon_spawn_arguments(no_elevate));
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::null());
    cmd.stderr(std::process::Stdio::null());

    #[cfg(windows)]
    {
        synector_platform::win_args::apply_no_window(&mut cmd);
    }

    let mut child = cmd.spawn().map_err(|err| {
        synector_core::logging::error(
            "DAEMON",
            &format!("Failed to spawn background daemon: {err}"),
        );
        format!("Failed to spawn the background daemon: {err}")
    })?;
    synector_core::logging::info(
        "DAEMON",
        &format!("Spawned background daemon: {}", exe_path.display()),
    );

    // Wait for the pipe to become available, but notice a child that already exited (lost
    // single-instance race, configuration failure) instead of waiting out the whole timeout.
    let deadline = Instant::now() + DAEMON_START_TIMEOUT;
    while Instant::now() < deadline {
        if IpcClient::is_daemon_running() {
            return Ok(());
        }
        if let Ok(Some(status)) = child.try_wait() {
            if IpcClient::is_daemon_running() {
                return Ok(());
            }
            let message = format!("The background daemon exited during start-up ({status})");
            synector_core::logging::error("DAEMON", &message);
            return Err(message);
        }
        thread::sleep(DAEMON_START_POLL_INTERVAL);
    }

    if IpcClient::is_daemon_running() {
        Ok(())
    } else {
        let message = "The background daemon did not become ready in time".to_string();
        synector_core::logging::warn("DAEMON", &message);
        Err(message)
    }
}

/// Arguments for the background daemon child.
fn daemon_spawn_arguments(no_elevate: bool) -> Vec<std::ffi::OsString> {
    let mut arguments: Vec<std::ffi::OsString> = vec![
        synector_core::arg_spellings::DAEMON.into(),
        synector_core::arg_spellings::SPAWNED_BY_GUI.into(),
    ];
    // The user's --no-elevate opt-out must cover the whole process tree, not just the GUI.
    if no_elevate {
        arguments.push(synector_core::arg_spellings::NO_ELEVATE.into());
    }
    arguments
}

fn wait_for_daemon_pipe(timeout: Duration) -> Option<()> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if IpcClient::is_daemon_running() {
            return Some(());
        }
        thread::sleep(DAEMON_START_POLL_INTERVAL);
    }
    IpcClient::is_daemon_running().then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::args::{validate_runtime_arguments, LaunchContext};

    fn daemon_child_launch(no_elevate: bool) -> LaunchContext {
        let mut process_argv = vec!["Synector.exe".to_string()];
        process_argv.extend(
            daemon_spawn_arguments(no_elevate)
                .iter()
                .map(|argument| argument.to_string_lossy().into_owned()),
        );
        LaunchContext::from_process_args(process_argv)
    }

    #[test]
    fn test_daemon_spawn_arguments_pass_runtime_argument_validation() {
        // The daemon child must never be rejected by the runtime check: it is spawned with
        // --daemon --spawned-by-gui [--no-elevate].
        for no_elevate in [false, true] {
            let launch = daemon_child_launch(no_elevate);
            assert_eq!(validate_runtime_arguments(launch.argv()), Ok(()));
            // The child lands on the daemon path with the opt-out propagated.
            assert!(launch.is_daemon());
            assert_eq!(launch.no_elevate(), no_elevate);
        }
        assert_eq!(
            daemon_spawn_arguments(false),
            vec![
                std::ffi::OsString::from("--daemon"),
                std::ffi::OsString::from("--spawned-by-gui"),
            ]
        );
    }
}
