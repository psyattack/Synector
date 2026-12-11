//! Updater glue: the worker event pump, the client-side advertisement grace that keeps a fresh
//! check from being erased by an in-flight daemon snapshot, and the throttled check the About
//! dialog runs when it opens.

use std::time::Instant;

use synector_core::ipc::{IpcRequest, IpcResponse};

use super::ipc::{IpcJobKind, MutationFailure};
use super::GuiState;

/// How long a locally advertised release is protected from a daemon snapshot produced before
/// the client's `SetAvailableUpdate` notification reached the daemon.
const UPDATE_ADVERTISE_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

/// Minimum gap between two automatic update checks started by opening the About dialog. GitHub
/// answers at most sixty unauthenticated REST requests per hour from one address, so a dialog that
/// is opened repeatedly must not turn into a request per open.
const ABOUT_UPDATE_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Whether opening About may start an update check.
///
/// Cheap, side-effect-free decision kept apart from the request itself: the check is skipped while
/// automatic update checks are disabled, while a check or a download is already running, while a
/// release is already known, and until [`ABOUT_UPDATE_CHECK_INTERVAL`] has elapsed since the last
/// automatic check.
fn about_update_check_due(
    automatic_checks_enabled: bool,
    busy: bool,
    known_release: bool,
    last_check: Option<Instant>,
    now: Instant,
) -> bool {
    automatic_checks_enabled
        && !busy
        && !known_release
        && last_check.is_none_or(|at| now.duration_since(at) >= ABOUT_UPDATE_CHECK_INTERVAL)
}

/// Updater worker channel and the client-side release advertisement bookkeeping.
pub(super) struct Updates {
    tx: std::sync::mpsc::Sender<synector_platform::updater::UpdateEvent>,
    rx: std::sync::mpsc::Receiver<synector_platform::updater::UpdateEvent>,
    /// When the client last changed the advertisement itself (a check, a cleared release).
    advertised_at: Option<Instant>,
}

impl Updates {
    pub(super) fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self {
            tx,
            rx,
            advertised_at: None,
        }
    }

    /// Records a local change to the advertised release.
    fn advertise(&mut self) {
        self.advertised_at = Some(Instant::now());
    }

    /// The daemon is the authority, but an in-flight snapshot may predate our notification:
    /// only let it drop the local advertisement after that notification had time to arrive.
    pub(super) fn daemon_may_clear(&self) -> bool {
        self.advertised_at
            .is_none_or(|at| at.elapsed() >= UPDATE_ADVERTISE_GRACE)
    }
}

impl GuiState {
    /// Drops a release the daemon no longer advertises (nothing found by the last check, the
    /// daemon restarted, the update was applied) so the header indicator and changelog stop
    /// offering it.
    pub(super) fn clear_available_update(&mut self) {
        self.updates.advertise();
        if self.available_update.take().is_some() {
            self.show_changelog_modal = false;
        }
    }

    /// Whether the automatic update check is enabled: the daemon snapshot owns the preference
    /// while it is reachable, and the settings file answers it while the daemon is offline (the
    /// About dialog keeps working without a daemon).
    fn automatic_update_checks_enabled(&self) -> bool {
        self.daemon_state
            .as_ref()
            .map(|daemon| daemon.config.check_updates_on_startup)
            .unwrap_or_else(|| synector_core::config::Settings::read().check_updates_on_startup)
    }

    /// Runs the silent GitHub check that the settings page used to offer as a button, once per
    /// [`ABOUT_UPDATE_CHECK_INTERVAL`] and only under the conditions in
    /// [`about_update_check_due`]. The result reaches the About version line and the header update
    /// indicator through `available_update`; nothing is toasted because the version line is the
    /// feedback.
    pub(super) fn check_updates_when_about_opens(&mut self) {
        let now = Instant::now();
        let due = about_update_check_due(
            self.automatic_update_checks_enabled(),
            self.is_checking_update || self.is_downloading_update,
            self.available_update.is_some(),
            self.last_about_update_check,
            now,
        );
        if !due {
            return;
        }
        self.last_about_update_check = Some(now);
        self.check_for_updates();
    }

    fn check_for_updates(&mut self) {
        if self.is_checking_update || self.is_downloading_update {
            return;
        }
        self.is_checking_update = true;
        let tx = self.updates.tx.clone();
        let current_ver = env!("CARGO_PKG_VERSION").to_string();

        std::thread::spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = tx.send(synector_platform::updater::UpdateEvent::CheckComplete {
                        result: Box::new(Err(format!("Runtime error: {e}"))),
                    });
                    return;
                }
            };

            let result = rt.block_on(async {
                synector_platform::updater::check_github_release(synector_platform::updater::GITHUB_REPO, &current_ver).await
            });

            let _ = tx.send(synector_platform::updater::UpdateEvent::CheckComplete {
                result: Box::new(result),
            });
        });
    }

    pub fn start_update(&mut self, info: synector_core::ipc::ReleaseInfo) {
        if self.is_downloading_update {
            return;
        }
        self.is_downloading_update = true;
        self.gui_closed_during_update = false;
        synector_platform::updater::set_gui_closed_during_update(false);
        self.update_download_progress = 0.0;
        self.set_toast(self.loc().toast_update_downloading.replace("{}", &info.version));

        self.enqueue_ipc(IpcJobKind::StartUpdate, IpcRequest::StartUpdate, None);
    }

    /// The optimistic "downloading" flag is rolled back when the daemon never accepted the
    /// request, so the header stops claiming progress that will never happen.
    pub(super) fn apply_start_update_result(&mut self, result: Result<IpcResponse, String>) {
        if let Some(failure) = Self::mutation_failure(result) {
            self.is_downloading_update = false;
            self.update_download_progress = 0.0;
            synector_core::logging::warn(
                "GUI",
                &format!("StartUpdate was not applied: {}", failure.diagnostic()),
            );
            self.set_toast(match &failure {
                MutationFailure::UnexpectedResponse(_) => {
                    self.loc().toast_update_failed_unexpected.to_string()
                }
                MutationFailure::Detail(_) => {
                    self.loc().toast_update_failed.replace("{}", failure.diagnostic())
                }
            });
        }
        self.daemon_sync.force();
    }

    pub fn poll_update_events(&mut self) {
        while let Ok(event) = self.updates.rx.try_recv() {
            match event {
                synector_platform::updater::UpdateEvent::CheckStarted => {
                    self.is_checking_update = true;
                }
                synector_platform::updater::UpdateEvent::CheckComplete { result } => {
                    self.is_checking_update = false;
                    match *result {
                        Ok(Some(info)) => {
                            self.available_update = Some(info.clone());
                            self.updates.advertise();
                            self.enqueue_ipc(
                                IpcJobKind::Background,
                                IpcRequest::SetAvailableUpdate(Some(info)),
                                None,
                            );
                        }
                        Ok(None) => {
                            self.enqueue_ipc(
                                IpcJobKind::Background,
                                IpcRequest::SetAvailableUpdate(None),
                                None,
                            );
                            // The check found nothing: stop offering the release the client
                            // remembered from an older daemon session.
                            self.clear_available_update();
                        }
                        // The platform updater already logged why the request failed; the About
                        // version line simply keeps showing the current release.
                        Err(_) => {}
                    }
                }
                synector_platform::updater::UpdateEvent::DownloadProgress(pct) => {
                    self.update_download_progress = pct;
                }
                synector_platform::updater::UpdateEvent::DownloadComplete(result) => {
                    self.is_downloading_update = false;
                    match result {
                        Ok(()) => {
                            // The binary was swapped and PowerShell restart helper spawned.
                            // Exit GUI cleanly so PowerShell continues immediately.
                            std::process::exit(0);
                        }
                        Err(err) => {
                            self.set_toast(self.loc().toast_update_failed.replace("{}", &err));
                            if self.gui_closed_during_update {
                                std::process::exit(1);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use synector_core::ipc::DaemonState;

    fn release_info() -> synector_core::ipc::ReleaseInfo {
        synector_core::ipc::ReleaseInfo {
            version: "9.9.9".into(),
            tag_name: "v9.9.9".into(),
            name: "v9.9.9".into(),
            body: "Notes".into(),
            html_url: "http://example.com".into(),
            portable: None,
            installer: None,
        }
    }

    fn daemon_state_json(value: serde_json::Value) -> DaemonState {
        serde_json::from_value(value).expect("daemon state deserializes")
    }

    /// I18N-GAP: the update path reports an unexpected response with its own localized line
    /// instead of embedding the English protocol detail in `toast_update_failed`.
    #[test]
    fn test_update_unexpected_response_toast_is_localized() {
        let en = synector_core::i18n::get(synector_core::i18n::Language::English);
        let ru = synector_core::i18n::get(synector_core::i18n::Language::Russian);

        let mut state = GuiState::new();
        state.language = synector_core::i18n::Language::English;
        state.apply_start_update_result(Ok(IpcResponse::Pong));
        let toast = state.toasts.last_message().expect("failure is reported").to_string();
        assert_eq!(toast, en.toast_update_failed_unexpected);
        assert!(!toast.contains("Pong"), "the response name stays in the log only: {toast}");
        assert!(!toast.contains("{}"), "the generic update toast must not keep a placeholder: {toast}");

        state.language = synector_core::i18n::Language::Russian;
        state.apply_start_update_result(Ok(IpcResponse::Pong));
        assert_eq!(
            state.toasts.last_message().expect("failure is reported"),
            ru.toast_update_failed_unexpected
        );

        // A daemon rejection still carries its (already safe) detail through the generic line.
        state.language = synector_core::i18n::Language::English;
        state.apply_start_update_result(Ok(IpcResponse::Error("startup refused".into())));
        assert_eq!(
            state.toasts.last_message().expect("failure is reported"),
            en.toast_update_failed.replace("{}", "startup refused")
        );
    }

    #[test]
    fn test_check_without_update_clears_the_stale_release() {
        let mut state = GuiState::new();
        state.available_update = Some(release_info());
        state.show_changelog_modal = true;

        state
            .updates
            .tx
            .send(synector_platform::updater::UpdateEvent::CheckComplete {
                result: Box::new(Ok(None)),
            })
            .expect("send check result");
        state.poll_update_events();

        assert!(state.available_update.is_none(), "the check found nothing");
        assert!(!state.show_changelog_modal, "the changelog must stop offering the release");
        assert!(
            state.toasts.is_empty(),
            "an automatic check reports through the About version line, not a toast"
        );
    }

    #[test]
    fn test_daemon_state_without_update_clears_the_stale_release() {
        let mut state = GuiState::new();
        state.available_update = Some(release_info());
        state.show_changelog_modal = true;

        state.apply_daemon_state(daemon_state_json(serde_json::json!({
            "autorun_enabled": false,
            "uptime_secs": 0,
            "daemon_memory_bytes": 0,
            "daemon_cpu_usage": 0.0,
            "active_rules_count": 0,
            "total_rules_count": 0,
            "config": { "rules": [] },
            "logs": []
        })));

        assert!(state.available_update.is_none(), "the daemon is the authority on updates");
        assert!(!state.show_changelog_modal);
    }

    #[test]
    fn test_fresh_check_result_survives_a_snapshot_taken_before_the_notification() {
        let mut state = GuiState::new();
        // The check just advertised a release; its notification is still in flight.
        state.available_update = Some(release_info());
        state.updates.advertise();

        state.apply_daemon_state(daemon_state_json(serde_json::json!({
            "autorun_enabled": false,
            "uptime_secs": 0,
            "daemon_memory_bytes": 0,
            "daemon_cpu_usage": 0.0,
            "active_rules_count": 0,
            "total_rules_count": 0,
            "config": { "rules": [] },
            "logs": []
        })));

        assert!(
            state.available_update.is_some(),
            "a stale snapshot must not erase the release the client just found"
        );
    }

    /// The on-open check is throttled and skipped when checks are disabled, something is already
    /// running, or a release is already known.
    #[test]
    fn test_about_update_check_is_throttled_and_guarded() {
        let now = Instant::now();
        assert!(about_update_check_due(true, false, false, None, now));
        assert!(
            !about_update_check_due(false, false, false, None, now),
            "automatic update checks are disabled"
        );
        assert!(
            !about_update_check_due(true, true, false, None, now),
            "a check or a download is already running"
        );
        assert!(
            !about_update_check_due(true, false, true, None, now),
            "the release is already known"
        );
        assert!(
            !about_update_check_due(
                true,
                false,
                false,
                Some(now - std::time::Duration::from_secs(60)),
                now
            ),
            "the check interval has not elapsed"
        );
        assert!(about_update_check_due(
            true,
            false,
            false,
            Some(now - ABOUT_UPDATE_CHECK_INTERVAL),
            now
        ));
    }

    /// Opening About must not take the network path when the preference is off, a release is
    /// already advertised, a download runs, or the previous check is recent.
    #[test]
    fn test_about_open_skips_the_check_when_it_is_not_due() {
        let mut state = GuiState::new();
        state.last_about_update_check = Some(Instant::now());
        state.check_updates_when_about_opens();
        assert!(!state.is_checking_update, "a recent check is throttled");

        let mut state = GuiState::new();
        state.available_update = Some(release_info());
        state.check_updates_when_about_opens();
        assert!(!state.is_checking_update, "a known release needs no check");

        let mut state = GuiState::new();
        state.is_downloading_update = true;
        state.check_updates_when_about_opens();
        assert!(!state.is_checking_update, "a download in flight skips the check");

        let mut state = GuiState::new();
        state.daemon_state = Some(daemon_state_json(serde_json::json!({
            "autorun_enabled": false,
            "uptime_secs": 0,
            "daemon_memory_bytes": 0,
            "daemon_cpu_usage": 0.0,
            "active_rules_count": 0,
            "total_rules_count": 0,
            "config": { "rules": [], "check_updates_on_startup": false },
            "logs": []
        })));
        state.check_updates_when_about_opens();
        assert!(!state.is_checking_update, "the preference is off");
        assert!(
            state.last_about_update_check.is_none(),
            "a skipped check must not consume the interval"
        );
    }
}
