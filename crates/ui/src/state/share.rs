//! Share codes: one-at-a-time background export queueing, clipboard copy/import and the
//! localized error/warning text tables that stay state-owned.

use synector_core::config::write_text_atomic;
use synector_core::ipc::{IpcRequest, IpcResponse};
use synector_core::models::{MacroPreset, OverlayDefinition, Rule};
use synector_core::sharing::{ShareFileFormat, SharePayload, ShareWarning};

use super::ipc::IpcJobKind;
use super::GuiState;

type ShareExportOutcome = (
    Result<String, synector_core::sharing::ShareError>,
    usize,
    Vec<synector_core::sharing::ShareWarning>,
    ShareExit,
);

/// Where a finished share code goes.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ShareExit {
    Clipboard,
    File(std::path::PathBuf),
}

/// One share-code compression job waiting behind the running one.
struct ShareExportJob {
    payload: SharePayload,
    warnings: Vec<ShareWarning>,
    destination: ShareExit,
}

/// Share-code export bookkeeping: one compression runs at a time and further copies queue
/// instead of overwriting the running receiver (which used to lose the earlier result).
#[derive(Default)]
pub(super) struct ShareExports {
    rx: Option<std::sync::mpsc::Receiver<ShareExportOutcome>>,
    queued: std::collections::VecDeque<ShareExportJob>,
}

impl GuiState {
    /// Queues a code export behind the running one and keeps the destination with it.
    fn queue_share_code(
        &mut self,
        payload: SharePayload,
        warnings: Vec<ShareWarning>,
        destination: ShareExit,
    ) {
        if self.share.rx.is_some() {
            // A second Copy must not drop the running export's receiver: the earlier code would
            // have swallowed its result and only the second code reached the clipboard.
            let rule_count = payload.rules.len();
            self.share.queued.push_back(ShareExportJob {
                payload,
                warnings,
                destination,
            });
            synector_core::logging::info(
                "SHARE",
                &format!("Queued share code for {rule_count} rule(s) behind the running export"),
            );
            return;
        }
        self.spawn_share_export(payload, warnings, destination);
    }

    fn spawn_share_export(
        &mut self,
        payload: SharePayload,
        warnings: Vec<ShareWarning>,
        destination: ShareExit,
    ) {
        let rule_count = payload.rules.len();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = synector_core::sharing::compress_and_encode(&payload);
            let _ = tx.send((result, rule_count, warnings, destination));
        });
        self.share.rx = Some(rx);
        // Keep a frame coming so the result reaches its destination without waiting for input.
        if let Some(ctx) = &self.ipc.frame_ctx {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        synector_core::logging::info(
            "SHARE",
            &format!("Building share code for {rule_count} rule(s) in the background"),
        );
    }

    fn start_next_queued_export(&mut self) {
        if self.share.rx.is_none() {
            if let Some(next) = self.share.queued.pop_front() {
                self.spawn_share_export(next.payload, next.warnings, next.destination);
            }
        }
    }

    /// Drains the background export channel; called once per frame from the app loop.
    pub fn poll_share_events(&mut self, ctx: &egui::Context) {
        self.ipc.attach_frame_ctx(ctx);
        enum Polled {
            Outcome(ShareExportOutcome),
            Empty,
            Closed,
        }
        let polled = match self.share.rx.as_ref().map(|rx| rx.try_recv()) {
            None => {
                self.start_next_queued_export();
                return;
            }
            Some(Ok(outcome)) => Polled::Outcome(outcome),
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => Polled::Empty,
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => Polled::Closed,
        };
        match polled {
            Polled::Outcome((Ok(code), count, warnings, destination)) => {
                self.share.rx = None;
                match destination {
                    ShareExit::Clipboard => {
                        synector_platform::clipboard::copy_text_to_clipboard(ctx, &code);
                        let mut message =
                            self.loc().toast_share_copied.replace("{}", &count.to_string());
                        if !warnings.is_empty() {
                            let notices = self
                                .loc()
                                .toast_share_warnings
                                .replace("{}", &warnings.len().to_string());
                            message = format!("{message} · {notices}");
                        }
                        self.set_share_notice(message.clone());
                        self.set_toast(message);
                        synector_core::logging::info(
                            "SHARE",
                            &format!(
                                "Share code copied: {count} rule(s), {} byte(s), {} notice(s)",
                                code.len(),
                                warnings.len()
                            ),
                        );
                    }
                    ShareExit::File(path) => {
                        let written = write_text_atomic(&path, &code);
                        match written {
                            Ok(()) => {
                                let message = self
                                    .loc()
                                    .toast_share_saved
                                    .replace("{}", &path.display().to_string());
                                self.set_share_notice(message.clone());
                                self.set_toast(message);
                                synector_core::logging::info(
                                    "SHARE",
                                    &format!(
                                        "Share code saved: {count} rule(s), {} byte(s)",
                                        code.len()
                                    ),
                                );
                            }
                            Err(error) => {
                                let message = self
                                    .loc()
                                    .toast_share_save_failed
                                    .replace("{}", &error.to_string());
                                self.set_share_error(message.clone());
                                self.set_toast(message);
                                synector_core::logging::warn(
                                    "SHARE",
                                    &format!("Share code file write failed: {error}"),
                                );
                            }
                        }
                    }
                }
                self.start_next_queued_export();
            }
            Polled::Outcome((Err(error), _, _, _)) => {
                self.share.rx = None;
                let detail = self.share_error_text(&error);
                self.set_toast(self.loc().toast_share_failed.replace("{}", &detail));
                synector_core::logging::warn("SHARE", &format!("Share code export failed: {error}"));
                self.start_next_queued_export();
            }
            Polled::Empty => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Polled::Closed => {
                self.share.rx = None;
                self.start_next_queued_export();
            }
        }
    }

    /// Applies the daemon's answer to a decoded share code. Imported rules are disabled and the
    /// toast summarizes what the daemon actually applied.
    pub(super) fn apply_import_result(&mut self, result: Result<IpcResponse, String>) {
        match result {
            Ok(IpcResponse::ShareImportResult(summary)) => {
                let mut message = if summary.imported == 0 {
                    self.loc().share_import_nothing_new.to_string()
                } else {
                    self.loc()
                        .toast_import_success
                        .replace("{}", &summary.imported.to_string())
                };
                if summary.skipped_duplicates > 0 {
                    message.push_str(" · ");
                    message.push_str(
                        &self
                            .loc()
                            .toast_import_skipped
                            .replace("{}", &summary.skipped_duplicates.to_string()),
                    );
                }
                if summary.imported > 0 {
                    message.push_str(" · ");
                    message.push_str(self.loc().toast_import_disabled);
                }
                self.set_toast(message);
                synector_core::logging::info(
                    "SHARE",
                    &format!(
                        "Import applied: {} rule(s), {} overlay(s), {} preset(s), {} skipped",
                        summary.imported,
                        summary.overlays,
                        summary.macro_presets,
                        summary.skipped_duplicates
                    ),
                );
                self.daemon_sync.force();
            }
            Ok(IpcResponse::Error(error)) => {
                synector_core::logging::warn("SHARE", &format!("Import rejected by daemon: {error}"));
                self.set_toast(self.loc().toast_import_failed.replace("{}", &error));
            }
            Ok(_) => {
                self.set_toast(self.loc().toast_request_failed_unexpected);
            }
            Err(error) => {
                synector_core::logging::warn("SHARE", &format!("Import IPC failed: {error}"));
                self.set_toast(self.loc().toast_import_failed.replace("{}", &error));
            }
        }
    }

    /// Localized explanation of a decoding failure.
    pub fn share_error_text(&self, error: &synector_core::sharing::ShareError) -> String {
        use synector_core::sharing::ShareError as E;
        let loc = self.loc();
        match error {
            E::EmptyInput => loc.share_err_empty.to_string(),
            E::LegacyFormat => loc.share_err_legacy.to_string(),
            E::MissingPrefix => loc.share_err_missing_prefix.to_string(),
            E::CodeTooLong => loc.share_err_code_too_long.to_string(),
            E::InvalidBase64 => loc.share_err_invalid_base64.to_string(),
            E::CorruptedPayload => loc.share_err_corrupted.to_string(),
            E::ChecksumMismatch => loc.share_err_checksum.to_string(),
            E::PayloadTooLarge => loc.share_err_payload_too_large.to_string(),
            E::TooManyRules => loc.share_err_too_many_rules.to_string(),
            E::TooManyLibraryItems => loc.share_err_too_many_library_items.to_string(),
            E::EmptyPayload => loc.share_err_empty_payload.to_string(),
            E::InvalidPayload => loc.share_err_invalid_payload.to_string(),
            E::UnrecognizedFormat => loc.share_err_unrecognized_format.to_string(),
            E::UnsupportedVersion(version) => {
                format!("{} (v{version})", loc.share_err_unsupported_version)
            }
        }
    }

    /// Localized line for a share-code notice.
    pub fn share_warning_text(&self, warning: &synector_core::sharing::ShareWarning) -> String {
        use synector_core::sharing::ShareWarning as W;
        let loc = self.loc();
        match warning {
            W::MissingMacroPreset(id) => loc.share_warn_missing_macro.replace("{}", id),
            W::MissingOverlay(id) => loc.share_warn_missing_overlay.replace("{}", id),
            W::SensitiveScript => loc.share_warn_script.to_string(),
            W::SensitiveAdminProcess => loc.share_warn_admin.to_string(),
            W::SensitiveWebhook => loc.share_warn_webhook.to_string(),
            W::CustomIconDropped => loc.share_warn_icon.to_string(),
            W::OverlayAssetDropped => loc.share_warn_asset.to_string(),
            W::MissingRule(id) => loc.share_warn_missing_rule.replace("{}", id),
        }
    }

    // -----------------------------------------------------------------------
    // Share dialog
    // -----------------------------------------------------------------------

    /// Opens the share dialog with the current rules and library snapshotted and everything
    /// selected.
    pub fn open_share_modal(&mut self) {
        let (rules, overlays, presets) = self.rules_and_library_snapshot();
        self.share_modal = Some(ShareModalState::new(rules, overlays, presets));
        self.share_modal_open = true;
    }

    /// Starts the close transition; the state stays until the modal animation ends.
    pub fn close_share_modal(&mut self) {
        self.share_modal_open = false;
    }

    /// Drops the dialog state once the close animation has finished.
    pub fn finish_share_modal(&mut self) {
        self.share_modal = None;
        self.share_modal_open = false;
    }

    fn set_share_notice(&mut self, message: impl Into<String>) {
        if let Some(modal) = self.share_modal.as_mut() {
            modal.notice = Some(message.into());
            modal.error = None;
        }
    }

    fn set_share_error(&mut self, message: impl Into<String>) {
        if let Some(modal) = self.share_modal.as_mut() {
            modal.error = Some(message.into());
            modal.notice = None;
        }
    }

    fn clear_share_messages(&mut self) {
        if let Some(modal) = self.share_modal.as_mut() {
            modal.error = None;
            modal.notice = None;
        }
    }

    /// The rules and library the dialogs (share and manage) resolve against: the daemon snapshot
    /// when it is reachable, the on-disk sections otherwise.
    pub(super) fn rules_and_library_snapshot(
        &self,
    ) -> (Vec<Rule>, Vec<OverlayDefinition>, Vec<MacroPreset>) {
        match &self.daemon_state {
            Some(state) => (
                state.config.rules.clone(),
                state.config.overlays.clone(),
                state.config.macro_presets.clone(),
            ),
            None => {
                let library = synector_core::config::Library::read();
                let rules = synector_core::config::RulesFile::read_from(&synector_core::config::AppConfig::config_dir());
                (rules.rules, library.overlays, library.macro_presets)
            }
        }
    }

    /// Builds the payload for the dialog's current scope and format.
    fn share_export_payload(
        &self,
        scope: ShareExportScope,
        format: ShareFileFormat,
    ) -> Result<(SharePayload, Vec<ShareWarning>), String> {
        let loc = self.loc();
        if scope == ShareExportScope::Library && !format.carries_library_only() {
            return Err(loc.share_export_select_entries.to_string());
        }
        let Some(modal) = self.share_modal.as_ref() else {
            return Err(loc.share_export_select_entries.to_string());
        };
        match scope {
            ShareExportScope::Rules => {
                let rules: Vec<Rule> = modal
                    .rules
                    .iter()
                    .filter(|rule| modal.selected_rules.contains(&rule.id))
                    .cloned()
                    .collect();
                if rules.is_empty() {
                    return Err(if modal.rules.is_empty() {
                        loc.toast_copy_all_empty.to_string()
                    } else {
                        loc.share_export_select_entries.to_string()
                    });
                }
                Ok(synector_core::sharing::build_payload_with(
                    rules,
                    &modal.library_overlays,
                    &modal.library_presets,
                    synector_core::sharing::ShareExportOptions {
                        include_icons: modal.include_icons,
                    },
                ))
            }
            ShareExportScope::Library => {
                let overlays: Vec<OverlayDefinition> = modal
                    .library_overlays
                    .iter()
                    .filter(|overlay| modal.selected_overlays.contains(&overlay.id))
                    .cloned()
                    .collect();
                let presets: Vec<MacroPreset> = modal
                    .library_presets
                    .iter()
                    .filter(|preset| modal.selected_presets.contains(&preset.id))
                    .cloned()
                    .collect();
                if overlays.is_empty() && presets.is_empty() {
                    return Err(loc.share_export_select_entries.to_string());
                }
                Ok(synector_core::sharing::library_payload(overlays, presets))
            }
        }
    }

    /// Exports the dialog's selection to the clipboard in the chosen format.
    pub fn export_share_to_clipboard(&mut self, ctx: &egui::Context) {
        let Some((scope, format)) = self.share_modal.as_ref().map(|modal| (modal.scope, modal.format))
        else {
            return;
        };
        self.clear_share_messages();
        let (payload, warnings) = match self.share_export_payload(scope, format) {
            Ok(value) => value,
            Err(error) => {
                self.set_share_error(error);
                return;
            }
        };
        match format {
            ShareFileFormat::Code => self.queue_share_code(payload, warnings, ShareExit::Clipboard),
            _ => match synector_core::sharing::render_share_file(&payload, format) {
                Ok(text) => {
                    synector_platform::clipboard::copy_text_to_clipboard(ctx, &text);
                    let count = payload.rules.len();
                    let message = if count > 0 {
                        self.loc().toast_share_copied.replace("{}", &count.to_string())
                    } else {
                        self.loc().toast_share_library_copied.to_string()
                    };
                    self.set_share_notice(message.clone());
                    self.set_toast(message);
                }
                Err(error) => {
                    let message = self.share_error_text(&error);
                    self.set_share_error(message);
                }
            },
        }
    }

    /// Exports the dialog's selection to `path` in the chosen format.
    pub fn export_share_to_file(&mut self, path: &std::path::Path) {
        let Some((scope, format)) = self.share_modal.as_ref().map(|modal| (modal.scope, modal.format))
        else {
            return;
        };
        self.clear_share_messages();
        let (payload, warnings) = match self.share_export_payload(scope, format) {
            Ok(value) => value,
            Err(error) => {
                self.set_share_error(error);
                return;
            }
        };
        if format == ShareFileFormat::Code {
            self.queue_share_code(payload, warnings, ShareExit::File(path.to_path_buf()));
            return;
        }
        match synector_core::sharing::render_share_file(&payload, format) {
            Ok(text) => match write_text_atomic(path, &text) {
                Ok(()) => {
                    let message = self
                        .loc()
                        .toast_share_saved
                        .replace("{}", &path.display().to_string());
                    self.set_share_notice(message.clone());
                    self.set_toast(message);
                }
                Err(error) => {
                    let message = self
                        .loc()
                        .toast_share_save_failed
                        .replace("{}", &error.to_string());
                    self.set_share_error(message.clone());
                    self.set_toast(message);
                    synector_core::logging::warn("SHARE", &format!("Share file write failed: {error}"));
                }
            },
            Err(error) => {
                let message = self.share_error_text(&error);
                self.set_share_error(message);
            }
        }
    }

    /// Reads the clipboard and stages its content as an import preview.
    pub fn stage_share_import_from_clipboard(&mut self) {
        match synector_platform::clipboard::read_text() {
            Ok(text) => self.stage_share_import_text(&text),
            Err(error) => {
                let message = format!("{}: {error}", self.loc().toast_import_clipboard_err);
                self.stage_share_import_error(message);
            }
        }
    }

    /// Reads a file and stages its content as an import preview.
    pub fn stage_share_import_from_file(&mut self, path: &std::path::Path) {
        match std::fs::read_to_string(path) {
            Ok(text) => self.stage_share_import_text(&text),
            Err(error) => {
                let message = self
                    .loc()
                    .share_import_read_failed
                    .replace("{}", &error.to_string());
                self.stage_share_import_error(message);
            }
        }
    }

    fn stage_share_import_error(&mut self, message: String) {
        if let Some(modal) = self.share_modal.as_mut() {
            modal.import_error = Some(message);
            modal.staged_import = None;
        }
    }

    /// Parses exchange text into a preview; nothing is applied until the user confirms.
    pub fn stage_share_import_text(&mut self, text: &str) {
        let (rules, overlays, presets) = self.rules_and_library_snapshot();
        let staged = (|| -> Result<StagedShareImport, String> {
            let parsed = synector_core::sharing::detect_and_parse(text).map_err(|error| {
                format!(
                    "{}: {}",
                    self.loc().toast_import_invalid,
                    self.share_error_text(&error)
                )
            })?;
            let format = parsed.format;
            let payload = parsed.payload;
            let prepared =
                synector_core::sharing::prepare_import(payload.clone(), &rules, &overlays, &presets, false)
                    .map_err(|error| self.share_error_text(&error))?;
            let warnings = prepared
                .warnings
                .iter()
                .map(|warning| self.share_warning_text(warning))
                .collect();
            let validation_errors = synector_core::validation::validate_rules(&prepared.rules);
            Ok(StagedShareImport {
                format,
                payload,
                imported: prepared.rules.len(),
                skipped_duplicates: prepared.skipped_duplicates,
                overlays: prepared.overlays.len(),
                presets: prepared.macro_presets.len(),
                warnings,
                validation_errors,
            })
        })();
        if let Some(modal) = self.share_modal.as_mut() {
            match staged {
                Ok(staged) => {
                    modal.staged_import = Some(staged);
                    modal.import_error = None;
                }
                Err(error) => {
                    modal.staged_import = None;
                    modal.import_error = Some(error);
                }
            }
        }
    }

    /// Applies the staged import; the daemon validates and merges it.
    pub fn apply_share_import(&mut self) {
        let request = {
            let Some(modal) = self.share_modal.as_ref() else {
                return;
            };
            let Some(staged) = modal.staged_import.as_ref() else {
                return;
            };
            if !staged.validation_errors.is_empty() {
                return;
            }
            IpcRequest::ImportShare {
                payload: Box::new(staged.payload.clone()),
                enable: modal.enable_imported,
            }
        };
        self.close_share_modal();
        self.enqueue_ipc(IpcJobKind::ImportShare, request, None);
    }
}

/// Which messages an export covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShareExportScope {
    Rules,
    Library,
}

/// Where an export goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShareExportTarget {
    Clipboard,
    File,
}

/// The tab the dialog shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShareTab {
    Export,
    Import,
}

/// A parsed import waiting for the user's confirmation.
pub(crate) struct StagedShareImport {
    pub(crate) format: ShareFileFormat,
    pub(crate) payload: SharePayload,
    pub(crate) imported: usize,
    pub(crate) skipped_duplicates: usize,
    pub(crate) overlays: usize,
    pub(crate) presets: usize,
    pub(crate) warnings: Vec<String>,
    pub(crate) validation_errors: Vec<String>,
}

/// The share dialog's state. The rules and the library are snapshotted on open, so the lists and
/// the export do not re-read the sections every frame the dialog is visible.
pub(crate) struct ShareModalState {
    pub(crate) tab: ShareTab,
    pub(crate) scope: ShareExportScope,
    pub(crate) format: ShareFileFormat,
    pub(crate) target: ShareExportTarget,
    pub(crate) rules: Vec<Rule>,
    pub(crate) library_overlays: Vec<OverlayDefinition>,
    pub(crate) library_presets: Vec<MacroPreset>,
    pub(crate) selected_rules: std::collections::BTreeSet<String>,
    pub(crate) selected_overlays: std::collections::BTreeSet<String>,
    pub(crate) selected_presets: std::collections::BTreeSet<String>,
    pub(crate) staged_import: Option<StagedShareImport>,
    pub(crate) import_error: Option<String>,
    pub(crate) enable_imported: bool,
    /// Carry each exported rule's inline icon. Off by default: icons multiply the code size.
    pub(crate) include_icons: bool,
    pub(crate) error: Option<String>,
    pub(crate) notice: Option<String>,
}

impl ShareModalState {
    fn new(rules: Vec<Rule>, overlays: Vec<OverlayDefinition>, presets: Vec<MacroPreset>) -> Self {
        let selected_rules = rules.iter().map(|rule| rule.id.clone()).collect();
        let selected_overlays = overlays.iter().map(|overlay| overlay.id.clone()).collect();
        let selected_presets = presets.iter().map(|preset| preset.id.clone()).collect();
        Self {
            tab: ShareTab::Export,
            scope: ShareExportScope::Rules,
            format: ShareFileFormat::PackageJson,
            target: ShareExportTarget::Clipboard,
            rules,
            library_overlays: overlays,
            library_presets: presets,
            selected_rules,
            selected_overlays,
            selected_presets,
            staged_import: None,
            import_error: None,
            enable_imported: false,
            include_icons: false,
            error: None,
            notice: None,
        }
    }

    /// True when the current scope has something to export.
    pub(crate) fn can_export(&self) -> bool {
        match self.scope {
            ShareExportScope::Rules => !self.selected_rules.is_empty(),
            ShareExportScope::Library => {
                !self.selected_overlays.is_empty() || !self.selected_presets.is_empty()
            }
        }
    }

    /// The formats this scope can use; the library has no raw rules to write.
    pub(crate) fn available_formats(&self) -> Vec<ShareFileFormat> {
        match self.scope {
            ShareExportScope::Library => {
                vec![ShareFileFormat::PackageJson, ShareFileFormat::Code]
            }
            ShareExportScope::Rules => vec![
                ShareFileFormat::PackageJson,
                ShareFileFormat::RulesJson,
                ShareFileFormat::Code,
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::ipc::IpcJobResult;

    #[test]
    fn test_share_error_text_is_localized() {
        let mut state = GuiState::new();
        state.language = synector_core::i18n::Language::English;
        assert_eq!(
            state.share_error_text(&synector_core::sharing::ShareError::LegacyFormat),
            synector_core::i18n::get(synector_core::i18n::Language::English).share_err_legacy
        );
        state.language = synector_core::i18n::Language::Russian;
        assert_eq!(
            state.share_error_text(&synector_core::sharing::ShareError::ChecksumMismatch),
            synector_core::i18n::get(synector_core::i18n::Language::Russian).share_err_checksum
        );
        let version = state.share_error_text(&synector_core::sharing::ShareError::UnsupportedVersion(9));
        assert!(version.contains('9'));
    }

    #[test]
    fn test_import_unexpected_response_toast_is_localized() {
        let mut state = GuiState::new();
        state.language = synector_core::i18n::Language::Russian;
        state.apply_ipc_result(IpcJobResult {
            kind: IpcJobKind::ImportShare,
            result: Ok(IpcResponse::Pong),
        });
        assert_eq!(
            state.toasts.last_message().expect("failure is reported"),
            synector_core::i18n::get(synector_core::i18n::Language::Russian).toast_request_failed_unexpected
        );
    }

    #[test]
    fn test_second_share_copy_queues_instead_of_dropping_the_running_export() {
        let mut state = GuiState::new();
        let (tx, rx) = std::sync::mpsc::channel();
        state.share.rx = Some(rx);

        let (payload, warnings) = synector_core::sharing::build_payload(vec![], &[], &[]);
        state.queue_share_code(payload, warnings, ShareExit::Clipboard);
        assert_eq!(state.share.queued.len(), 1, "the second copy is queued");
        assert!(state.share.rx.is_some(), "the running receiver is kept");

        // The first export ends without a result; the queued one takes over.
        drop(tx);
        state.poll_share_events(&egui::Context::default());
        assert!(state.share.queued.is_empty());
        assert!(state.share.rx.is_some(), "the queued export starts after the running one");
    }

    /// SHARE-FILES: the dialog stages every supported input format for the preview, and garbage
    /// stays an error instead of staging something half-valid.
    #[test]
    fn test_share_dialog_stages_each_supported_format() {
        let rule = synector_core::models::Rule {
            id: "share_dialog_format_rule".into(),
            name: "Share dialog format".into(),
            triggers: Vec::new(),
            actions: vec![synector_core::models::Action::Notification {
                title: "Share dialog format".into(),
                message: "tick".into(),
            }],
            ..Default::default()
        };
        let (payload, _) = synector_core::sharing::build_payload(vec![rule], &[], &[]);

        for (format, text) in [
            (
                ShareFileFormat::RulesJson,
                synector_core::sharing::render_share_file(&payload, ShareFileFormat::RulesJson)
                    .expect("rules json"),
            ),
            (
                ShareFileFormat::PackageJson,
                synector_core::sharing::render_share_file(&payload, ShareFileFormat::PackageJson)
                    .expect("package json"),
            ),
            (
                ShareFileFormat::Code,
                synector_core::sharing::compress_and_encode(&payload).expect("code"),
            ),
        ] {
            let mut state = GuiState::new();
            state.open_share_modal();
            state.stage_share_import_text(&text);

            let modal = state.share_modal.as_ref().expect("the dialog is open");
            assert!(modal.import_error.is_none(), "{format:?}: {:?}", modal.import_error);
            let staged = modal.staged_import.as_ref().expect("a staged import");
            assert_eq!(staged.format, format);
            assert_eq!(staged.imported, 1, "{format:?}");
            assert!(
                staged.validation_errors.is_empty(),
                "{format:?}: {:?}",
                staged.validation_errors
            );
        }
    }

    #[test]
    fn test_share_dialog_reports_unrecognized_input() {
        let mut state = GuiState::new();
        state.open_share_modal();
        state.stage_share_import_text("definitely not a share file");

        let modal = state.share_modal.as_ref().expect("the dialog is open");
        assert!(modal.staged_import.is_none());
        assert!(
            modal
                .import_error
                .as_deref()
                .is_some_and(|error| !error.is_empty()),
            "an unrecognized input must be reported"
        );
    }

    #[test]
    fn test_share_dialog_icons_are_opt_in() {
        let icon = synector_core::models::RuleIcon {
            png: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAADsMAAA7DAcdvqGQAAAANSURBVBhXY0ibeeY/AAX/Ast5DvLLAAAAAElFTkSuQmCC".into(),
            name: "probe.ico".into(),
        };
        let rule = synector_core::models::Rule {
            id: "icon_rule".into(),
            name: "Icon rule".into(),
            triggers: Vec::new(),
            actions: vec![synector_core::models::Action::Notification {
                title: "Icon rule".into(),
                message: "tick".into(),
            }],
            custom_icon: Some(icon.clone()),
            ..Default::default()
        };
        let mut state = GuiState::new();
        state.open_share_modal();
        {
            let modal = state.share_modal.as_mut().expect("the dialog is open");
            modal.rules = vec![rule];
            modal.selected_rules = ["icon_rule".to_string()].into_iter().collect();
            modal.scope = ShareExportScope::Rules;
            modal.format = ShareFileFormat::PackageJson;
            assert!(!modal.include_icons, "icons are off by default");
        }

        let (without, warnings) = state
            .share_export_payload(ShareExportScope::Rules, ShareFileFormat::PackageJson)
            .expect("a rules payload");
        assert!(without.rules[0].custom_icon.is_none());
        assert!(warnings.contains(&synector_core::sharing::ShareWarning::CustomIconDropped));

        state
            .share_modal
            .as_mut()
            .expect("the dialog is open")
            .include_icons = true;
        let (with, warnings) = state
            .share_export_payload(ShareExportScope::Rules, ShareFileFormat::PackageJson)
            .expect("a rules payload");
        assert_eq!(with.rules[0].custom_icon.as_ref(), Some(&icon));
        assert!(!warnings.contains(&synector_core::sharing::ShareWarning::CustomIconDropped));
    }

    #[test]
    fn test_share_dialog_exports_only_the_selected_rules() {
        let mut state = GuiState::new();
        state.open_share_modal();
        let rule = |id: &str| synector_core::models::Rule {
            id: id.to_string(),
            name: id.to_string(),
            ..Default::default()
        };
        let modal = state.share_modal.as_mut().expect("the dialog is open");
        modal.rules = vec![rule("keep_rule"), rule("drop_rule")];
        modal.selected_rules = ["keep_rule".to_string()].into_iter().collect();
        modal.scope = ShareExportScope::Rules;
        modal.format = ShareFileFormat::PackageJson;

        let (payload, _) = state
            .share_export_payload(ShareExportScope::Rules, ShareFileFormat::PackageJson)
            .expect("a rules payload");
        assert_eq!(payload.rules.len(), 1);
        assert_eq!(payload.rules[0].id, "keep_rule");
    }

    #[test]
    fn test_share_dialog_exports_only_the_selected_library_entries() {
        let mut state = GuiState::new();
        state.open_share_modal();
        let modal = state.share_modal.as_mut().expect("the dialog is open");
        modal.scope = ShareExportScope::Library;
        modal.format = ShareFileFormat::PackageJson;
        let keep = modal
            .library_overlays
            .first()
            .map(|overlay| overlay.id.clone());
        modal.selected_overlays.clear();
        modal.selected_presets.clear();
        if let Some(keep) = keep.clone() {
            modal.selected_overlays.insert(keep.clone());
        }
        assert_eq!(modal.can_export(), keep.is_some());

        let (payload, _) = state
            .share_export_payload(ShareExportScope::Library, ShareFileFormat::PackageJson)
            .expect("a library payload");
        assert!(payload.rules.is_empty());
        assert_eq!(payload.overlays.len(), usize::from(keep.is_some()));
    }
}
