//! Startup evidence for an applied update.
//!
//! Applying an update proves only that the files were replaced. The build that starts afterwards
//! has to prove that it runs: the updater leaves a marker naming the version it installed, the
//! daemon clears it once it has been up for [`CONFIRM_AFTER_SECS`], and a start that finds a
//! marker from an earlier attempt reports the update as failed. The portable build then restores
//! `<exe>.old`; an installed build cannot replace its own files, so it reports the failure and
//! leaves the decision to the user.
//!
//! The marker lives in the configuration directory, next to the sections, because both the
//! updater (daemon) and the check (process entry) reach it without knowing where the package
//! lives.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use synector_core::ipc::InstallMode;

/// Marker that records an applied update until the new build proves it can run.
const PENDING_FILE: &str = "update.pending.json";
/// One-shot notice that a failed update must be reported to the user by the next GUI start.
const FAILURE_FILE: &str = "update.failed.json";

/// A build that takes longer than this to start its daemon is not a slow start any more.
pub const STALE_AFTER_SECS: u64 = 300;
/// A start this long after the update means the previous attempt never confirmed itself.
pub const REPEAT_START_SECS: u64 = 20;
/// Daemon uptime that counts as "the new build works".
pub const CONFIRM_AFTER_SECS: u64 = 20;

/// How a failed update ended, as far as the user is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// The previous executable was restored and is running again.
    RolledBack,
    /// The files were replaced but cannot be restored in place (an installed copy).
    Failed,
}

/// What the process start-up learned from the update marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupState {
    /// No update is pending, or the marker belongs to another build.
    None,
    /// The freshly installed build is starting; the daemon confirms it in a moment.
    InProgress,
    /// An earlier attempt never confirmed itself.
    Failed(InstallMode),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PendingUpdate {
    version: String,
    mode: String,
    /// Unix seconds when the update was applied; never refreshed, so the attempt has a real age.
    applied_at: u64,
    /// Daemon starts that saw this marker, so a crash loop is detected on the second one.
    starts: u32,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

fn mode_label(mode: InstallMode) -> &'static str {
    mode.label()
}

fn mode_from_label(label: &str) -> InstallMode {
    if label.eq_ignore_ascii_case("installed") {
        InstallMode::Installed
    } else {
        InstallMode::Portable
    }
}

/// Marker path inside the configuration directory.
pub fn pending_path() -> PathBuf {
    synector_core::config::AppConfig::config_dir().join(PENDING_FILE)
}

/// Notice path inside the configuration directory.
pub fn failure_path() -> PathBuf {
    synector_core::config::AppConfig::config_dir().join(FAILURE_FILE)
}

fn read_pending(path: &Path) -> Option<PendingUpdate> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_pending(path: &Path, pending: &PendingUpdate) -> Result<(), String> {
    let Ok(text) = serde_json::to_string(pending) else {
        return Err("Failed to encode the update marker".to_string());
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(path, text).map_err(|error| format!("Failed to write the update marker: {error}"))
}

/// Records that `version` was installed in this install mode.
///
/// A failure to write the marker is logged and ignored: an update must not be abandoned because
/// its bookkeeping could not be written.
pub fn mark_pending(mode: InstallMode, version: &str) {
    let pending = PendingUpdate {
        version: version.to_string(),
        mode: mode_label(mode).to_string(),
        applied_at: now_unix(),
        starts: 0,
    };
    if let Err(error) = write_pending(&pending_path(), &pending) {
        synector_core::logging::warn("UPDATER", &error);
    }
}

/// Removes the marker once the running build has proven itself.
///
/// Called by the daemon after [`CONFIRM_AFTER_SECS`] of uptime; a marker that names another
/// version (a second update in the meantime) is left alone.
pub fn confirm_startup(current_version: &str) {
    confirm(&pending_path(), current_version);
}

fn confirm(path: &Path, current_version: &str) {
    let Some(pending) = read_pending(path) else {
        return;
    };
    if pending.version != current_version {
        return;
    }
    if std::fs::remove_file(path).is_ok() {
        // The previous build is only retired once the new one has proven itself: until then
        // <exe>.old is the rollback point. With process masking the running image is the cache
        // copy, so the real executable is resolved the same way the updater resolved it.
        retire_previous_builds();
        synector_core::logging::debug(
            "UPDATER",
            &format!("Update to v{current_version} confirmed: the build is running"),
        );
    }
}

/// Deletes <exe>.old and <exe>.failed next to the images an update may have touched.
fn retire_previous_builds() {
    let mut images = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        images.push(exe);
    }
    if let Ok(target) = super::portable::resolve_portable_update_target() {
        images.push(target);
    }
    for image in images {
        crate::updater::remove_old_executable_beside(&image);
    }
}

/// True when an update of this very version is still waiting to be confirmed.
///
/// The update cleanup uses it to keep <exe>.old: deleting it before the new build has proven
/// itself would remove the only rollback point.
pub fn has_pending_for(current_version: &str) -> bool {
    read_pending(&pending_path()).is_some_and(|pending| pending.version == current_version)
}

/// Removes the marker unconditionally: used when the launch that was supposed to need it failed.
pub fn clear_pending() {
    let _ = std::fs::remove_file(pending_path());
}

/// Evaluates the marker for this start.
///
/// `count_start` is true only for the daemon: it is the process that confirms the update, so it
/// is also the one that counts attempts. The GUI evaluates the same marker without counting, so a
/// crash loop is still visible to the window the user actually sees.
pub fn evaluate(path: &Path, current_version: &str, now: u64, count_start: bool) -> StartupState {
    let Some(mut pending) = read_pending(path) else {
        return StartupState::None;
    };
    if pending.version != current_version {
        // A marker from another build is stale: the executable was replaced by hand or the update
        // never restarted this process.
        let _ = std::fs::remove_file(path);
        return StartupState::None;
    }

    let age = now.saturating_sub(pending.applied_at);
    let repeated_attempt = pending.starts >= 1 && age > REPEAT_START_SECS;
    if age > STALE_AFTER_SECS || repeated_attempt {
        let _ = std::fs::remove_file(path);
        return StartupState::Failed(mode_from_label(&pending.mode));
    }

    if count_start {
        pending.starts = pending.starts.saturating_add(1);
        let _ = write_pending(path, &pending);
    }
    StartupState::InProgress
}

/// [`evaluate`] against the real marker and the current clock.
pub fn startup_state(current_version: &str, count_start: bool) -> StartupState {
    evaluate(&pending_path(), current_version, now_unix(), count_start)
}

/// Records a failed update so the next GUI start can tell the user.
pub fn write_failure_notice(kind: FailureKind, version: &str) {
    let path = failure_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let notice = serde_json::json!({ "kind": kind, "version": version });
    if let Err(error) = std::fs::write(&path, notice.to_string()) {
        synector_core::logging::warn(
            "UPDATER",
            &format!("Failed to record the update failure notice: {error}"),
        );
    }
}

/// Takes the failure notice, if one is waiting. The notice is removed as it is read.
pub fn take_failure_notice() -> Option<FailureKind> {
    let path = failure_path();
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    #[derive(Deserialize)]
    struct Notice {
        kind: FailureKind,
    }
    serde_json::from_str::<Notice>(&text).ok().map(|notice| notice.kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One marker per test: the helpers run in parallel, so the path has to be unique.
    fn marker(tag: &str, version: &str, applied_at: u64, starts: u32) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "synector_update_health_{}_{tag}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(PENDING_FILE);
        let pending = PendingUpdate {
            version: version.to_string(),
            mode: mode_label(InstallMode::Portable).to_string(),
            applied_at,
            starts,
        };
        std::fs::write(&path, serde_json::to_string(&pending).unwrap()).unwrap();
        path
    }

    #[test]
    fn test_missing_marker_is_not_an_update() {
        let path = std::env::temp_dir().join("synector_update_health_absent.json");
        let _ = std::fs::remove_file(&path);
        assert_eq!(evaluate(&path, "3.4.0", 1_000, true), StartupState::None);
    }

    #[test]
    fn test_stale_version_marker_is_cleared() {
        let path = marker("other_version", "3.3.0", 1_000, 0);
        assert_eq!(evaluate(&path, "3.4.0", 1_001, true), StartupState::None);
        assert!(!path.exists(), "a marker from another build must be removed");
    }

    #[test]
    fn test_first_start_counts_and_the_daemon_confirms() {
        let path = marker("first_start", "3.4.0", 1_000, 0);
        assert_eq!(evaluate(&path, "3.4.0", 1_002, true), StartupState::InProgress);
        let pending = read_pending(&path).expect("the marker stays until confirmation");
        assert_eq!(pending.starts, 1);

        confirm(&path, "3.4.0");
        assert!(!path.exists(), "confirmation clears the marker");
        assert_eq!(evaluate(&path, "3.4.0", 1_005, true), StartupState::None);
    }

    #[test]
    fn test_second_start_after_a_silent_crash_is_a_failure() {
        let path = marker("silent_crash", "3.4.0", 1_000, 1);
        assert_eq!(
            evaluate(&path, "3.4.0", 1_000 + REPEAT_START_SECS + 1, true),
            StartupState::Failed(InstallMode::Portable)
        );
        assert!(!path.exists(), "a failed attempt must not repeat forever");
    }

    #[test]
    fn test_quick_second_start_is_still_in_progress() {
        let path = marker("quick_second", "3.4.0", 1_000, 1);
        assert_eq!(evaluate(&path, "3.4.0", 1_005, true), StartupState::InProgress);
    }

    #[test]
    fn test_ancient_marker_is_a_failure() {
        let path = marker("ancient", "3.4.0", 1_000, 0);
        assert_eq!(
            evaluate(&path, "3.4.0", 1_000 + STALE_AFTER_SECS + 1, false),
            StartupState::Failed(InstallMode::Portable)
        );
    }

    #[test]
    fn test_confirmation_by_another_version_is_ignored() {
        let path = marker("wrong_confirm", "3.4.0", 1_000, 0);
        confirm(&path, "3.3.0");
        assert!(path.exists(), "a different build must not confirm this update");
    }

    #[test]
    fn test_installed_mode_is_reported() {
        let dir = std::env::temp_dir().join(format!(
            "synector_update_health_installed_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(PENDING_FILE);
        let pending = PendingUpdate {
            version: "3.4.0".to_string(),
            mode: "installed".to_string(),
            applied_at: 1_000,
            starts: 1,
        };
        std::fs::write(&path, serde_json::to_string(&pending).unwrap()).unwrap();
        assert_eq!(
            evaluate(&path, "3.4.0", 2_000, true),
            StartupState::Failed(InstallMode::Installed)
        );
    }
}
