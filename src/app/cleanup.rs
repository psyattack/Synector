//! Update-file cleanup, with its two gates spelled out instead of implied by call order.

use synector_core::ipc::IpcClient;

/// Removes staged update downloads, but only while the daemon is offline: a running daemon may be
/// streaming a download into one of those files.
fn remove_temp_update_files_when_offline() {
    if !IpcClient::is_daemon_running() {
        synector_platform::updater::clean_temp_update_files();
    }
}

/// Runs both cleanup gates in dispatch order: the stale executable is unconditional (the updater
/// owns it), temporary update files are removed only while the daemon is offline.
pub(crate) fn run_update_cleanup() {
    // <exe>.old is the rollback point of an update that has not been confirmed yet; it is
    // retired when the daemon confirms the new build, and removed here only when nothing is
    // pending.
    if synector_platform::updater::health::has_pending_for(env!("CARGO_PKG_VERSION")) {
        synector_core::logging::debug(
            "UPDATER",
            "Keeping the previous executable until the update is confirmed",
        );
    } else {
        synector_platform::updater::remove_old_executable();
    }
    remove_temp_update_files_when_offline();
}
