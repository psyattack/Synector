//! The share dialog: export rules or the library as a code or JSON, and import from a code, a
//! package JSON or a raw rules JSON. Files and the clipboard share one format detector.

use egui::vec2;

use crate::gui::components::modal::{render_modal_header, Modal, ModalHeader};
use crate::gui::components::widgets::{self, Cell, Kind};
use crate::gui::state::{
    GuiState, ShareExportScope, ShareExportTarget, ShareModalState, ShareTab, StagedShareImport,
};
use crate::gui::theme::Tokens;
use crate::i18n::Strings;
use crate::sharing::ShareFileFormat;

/// What the body asked the dialog to do. The body only borrows the modal state, so the actions run
/// after the modal closes its borrow and can touch the whole `GuiState`.
#[derive(Default)]
struct ShareIntent {
    export_clipboard: bool,
    export_file: bool,
    import_clipboard: bool,
    import_file: bool,
    apply_import: bool,
}

pub fn render_share_modal(ctx: &egui::Context, state: &mut GuiState) {
    let loc = state.loc();
    let t = Tokens::get(ctx);
    if state.share_modal.is_none() {
        return;
    }
    let is_open = state.share_modal_open;
    let mut intent = ShareIntent::default();
    let response = {
        let Some(modal) = state.share_modal.as_mut() else {
            return;
        };
        Modal::new("share-modal", is_open)
            .width_fraction(0.62)
            .height_fraction(0.70)
            .min_size(vec2(560.0, 430.0))
            .max_size(vec2(800.0, 660.0))
            .header_height(56.0)
            .show(ctx, &t, |frame| {
                frame.header(|ui, close_req| {
                    render_modal_header(
                        ui,
                        close_req,
                        &t,
                        ModalHeader {
                            glyph: Some(egui_phosphor::regular::SHARE_NETWORK),
                            glyph_size: 16.0,
                            close_tip: loc.modal_tip_close,
                            left_pad: 20.0,
                            glyph_pad: 10.0,
                            right_pad: 20.0,
                            item_spacing_x: Some(10.0),
                        },
                        |ui| {
                            widgets::hud(ui, loc.share_modal_title, t.ink_strong);
                        },
                        |_ui| {},
                    );
                });
                frame.body(|ui| {
                    let rect = ui.max_rect().shrink2(vec2(20.0, 16.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                        ui.set_width(rect.width());
                        ui.set_height(rect.height());
                        render_share_body(ui, modal, &t, loc, &mut intent);
                    });
                });
            })
    };
    let Some(response) = response else {
        // The close animation has finished: drop the state so a reopen starts fresh.
        state.finish_share_modal();
        return;
    };
    if response.close_requested {
        state.close_share_modal();
        return;
    }
    apply_intent(ctx, state, &intent);
}

fn render_share_body(
    ui: &mut egui::Ui,
    modal: &mut ShareModalState,
    t: &Tokens,
    loc: &'static Strings,
    intent: &mut ShareIntent,
) {
    ui.spacing_mut().item_spacing.y = 8.0;

    let tab_options = [
        (ShareTab::Export, Cell::new(loc.share_tab_export, "")),
        (ShareTab::Import, Cell::new(loc.share_tab_import, "")),
    ];
    widgets::cells(ui, &mut modal.tab, &tab_options);
    ui.add_space(4.0);

    // The dialog page itself scrolls: the rule and library lists render in full, while the formats,
    // target and export button below them stay reachable on short windows. Like the other modal
    // pages, the scrollbar itself stays hidden.
    egui::ScrollArea::vertical()
        .id_salt("share-dialog-scroll")
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            match modal.tab {
                ShareTab::Export => render_export_tab(ui, modal, t, loc, intent),
                ShareTab::Import => render_import_tab(ui, modal, t, loc, intent),
            }
        });
}

fn render_export_tab(
    ui: &mut egui::Ui,
    modal: &mut ShareModalState,
    t: &Tokens,
    loc: &'static Strings,
    intent: &mut ShareIntent,
) {
    let scope_options = [
        (ShareExportScope::Rules, Cell::new(loc.share_scope_rules, "")),
        (
            ShareExportScope::Library,
            Cell::new(loc.share_scope_library, ""),
        ),
    ];
    widgets::cells(ui, &mut modal.scope, &scope_options);
    if !modal.available_formats().contains(&modal.format) {
        modal.format = ShareFileFormat::PackageJson;
    }

    ui.add_space(6.0);
    let format_options: Vec<(ShareFileFormat, Cell<'_>)> = modal
        .available_formats()
        .into_iter()
        .map(|format| (format, Cell::new(format_label(loc, format), "")))
        .collect();
    widgets::cells(ui, &mut modal.format, &format_options);

    ui.add_space(6.0);
    widgets::hrule(ui);
    match modal.scope {
        ShareExportScope::Rules => {
            let rows: Vec<(&str, &str)> = modal
                .rules
                .iter()
                .map(|rule| (rule.id.as_str(), rule.name.as_str()))
                .collect();
            render_selected_list(
                ui,
                loc.share_scope_rules,
                loc.toast_copy_all_empty,
                loc,
                t,
                &rows,
                &mut modal.selected_rules,
            );
        }
        ShareExportScope::Library => {
            if modal.library_overlays.is_empty() && modal.library_presets.is_empty() {
                widgets::hud(ui, loc.share_library_empty, t.muted);
            } else {
                let overlay_rows: Vec<(&str, &str)> = modal
                    .library_overlays
                    .iter()
                    .map(|overlay| (overlay.id.as_str(), overlay.name.as_str()))
                    .collect();
                render_selected_list(
                    ui,
                    loc.share_library_overlays,
                    loc.share_library_empty,
                    loc,
                    t,
                    &overlay_rows,
                    &mut modal.selected_overlays,
                );
                ui.add_space(4.0);
                let preset_rows: Vec<(&str, &str)> = modal
                    .library_presets
                    .iter()
                    .map(|preset| (preset.id.as_str(), preset.name.as_str()))
                    .collect();
                render_selected_list(
                    ui,
                    loc.share_library_presets,
                    loc.share_library_empty,
                    loc,
                    t,
                    &preset_rows,
                    &mut modal.selected_presets,
                );
            }
        }
    }

    ui.add_space(6.0);
    widgets::hrule(ui);
    ui.add_space(6.0);
    let target_options = [
        (
            ShareExportTarget::Clipboard,
            Cell::new(loc.share_target_clipboard, ""),
        ),
        (ShareExportTarget::File, Cell::new(loc.share_target_file, "")),
    ];
    widgets::cells(ui, &mut modal.target, &target_options);

    ui.add_space(6.0);
    let can_export = modal.can_export();
    if widgets::button(ui, loc.share_btn_export, Kind::Primary, 0.0).clicked() && can_export {
        match modal.target {
            ShareExportTarget::Clipboard => intent.export_clipboard = true,
            ShareExportTarget::File => intent.export_file = true,
        }
    }
    if !can_export {
        ui.label(egui::RichText::new(loc.share_export_select_entries).size(11.0).color(t.faint));
    }
    if let Some(error) = &modal.error {
        ui.label(egui::RichText::new(error).size(11.0).color(t.bad));
    }
    if let Some(notice) = &modal.notice {
        ui.label(egui::RichText::new(notice).size(11.0).color(t.good));
    }
}

/// A heading, select-all/clear controls and the full checkbox list: the rule list and the two
/// library lists are the same widget with a different row source. The list has no height limit of
/// its own — the dialog page scrolls.
fn render_selected_list(
    ui: &mut egui::Ui,
    heading: &str,
    empty: &str,
    loc: &'static Strings,
    t: &Tokens,
    rows: &[(&str, &str)],
    selected: &mut std::collections::BTreeSet<String>,
) {
    if rows.is_empty() {
        widgets::hud(ui, heading, t.muted);
        widgets::hud(ui, empty, t.faint);
        return;
    }

    ui.horizontal(|ui| {
        widgets::hud(ui, heading, t.muted);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::compact_button(ui, loc.share_library_clear, Kind::Secondary, 22.0).clicked() {
                selected.clear();
            }
            if widgets::compact_button(ui, loc.share_library_select_all, Kind::Secondary, 22.0)
                .clicked()
            {
                *selected = rows.iter().map(|(id, _)| (*id).to_string()).collect();
            }
        });
    });
    // The compact checkbox keeps each row at the desktop line height instead of the skin's full
    // control height; the row gap is tightened as well.
    let previous_row_gap = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 2.0;
    for (id, name) in rows {
        let mut on = selected.contains(*id);
        if widgets::checkbox(ui, &mut on, *name).changed() {
            if on {
                selected.insert((*id).to_string());
            } else {
                selected.remove(*id);
            }
        }
    }
    ui.spacing_mut().item_spacing.y = previous_row_gap;}

fn render_import_tab(
    ui: &mut egui::Ui,
    modal: &mut ShareModalState,
    t: &Tokens,
    loc: &'static Strings,
    intent: &mut ShareIntent,
) {
    ui.horizontal(|ui| {
        if widgets::button(ui, loc.share_import_from_clipboard, Kind::Secondary, 0.0).clicked() {
            intent.import_clipboard = true;
        }
        ui.add_space(4.0);
        if widgets::button(ui, loc.share_import_from_file, Kind::Secondary, 0.0).clicked() {
            intent.import_file = true;
        }
    });
    ui.add_space(4.0);

    let Some(staged) = modal.staged_import.as_ref() else {
        match &modal.import_error {
            Some(error) => {
                ui.label(egui::RichText::new(error).size(11.0).color(t.bad));
            }
            None => {
                ui.label(egui::RichText::new(loc.share_import_hint).size(11.0).color(t.muted));
            }
        }
        return;
    };

    // The dialog page scrolls, so a large import simply makes the page taller; the enable switch
    // and the Import button follow the details.
    render_import_details(ui, staged, t, loc);

    ui.add_space(2.0);
    ui.checkbox(&mut modal.enable_imported, loc.share_import_enable);
    ui.add_space(2.0);
    let can_import = staged.validation_errors.is_empty();
    if widgets::button(ui, loc.share_btn_import, Kind::Primary, 0.0).clicked() && can_import {
        intent.apply_import = true;
    }
}

fn render_import_details(
    ui: &mut egui::Ui,
    staged: &StagedShareImport,
    t: &Tokens,
    loc: &'static Strings,
) {
    let detected = loc
        .share_import_detected
        .replace("{}", format_label(loc, staged.format));
    widgets::hud(ui, &detected, t.ink);
    widgets::hud(
        ui,
        &loc.share_import_rules_count
            .replace("{}", &staged.imported.to_string()),
        t.muted,
    );
    if staged.skipped_duplicates > 0 {
        widgets::hud(
            ui,
            &loc.share_import_duplicates
                .replace("{}", &staged.skipped_duplicates.to_string()),
            t.muted,
        );
    }
    if staged.overlays > 0 {
        widgets::hud(
            ui,
            &loc.share_import_overlays_count
                .replace("{}", &staged.overlays.to_string()),
            t.muted,
        );
    }
    if staged.presets > 0 {
        widgets::hud(
            ui,
            &loc.share_import_presets_count
                .replace("{}", &staged.presets.to_string()),
            t.muted,
        );
    }
    for warning in &staged.warnings {
        ui.label(egui::RichText::new(warning).size(11.0).color(t.warn));
    }
    if !staged.validation_errors.is_empty() {
        ui.label(
            egui::RichText::new(loc.share_import_errors_title)
                .size(11.0)
                .color(t.bad),
        );
        for error in &staged.validation_errors {
            ui.label(egui::RichText::new(error).size(11.0).color(t.bad));
        }
    } else {
        ui.label(egui::RichText::new(loc.share_import_duplicates_note).size(11.0).color(t.faint));
    }
}

fn format_label(loc: &'static Strings, format: ShareFileFormat) -> &'static str {
    match format {
        ShareFileFormat::RulesJson => loc.share_format_rules,
        ShareFileFormat::PackageJson => loc.share_format_package,
        ShareFileFormat::Code => loc.share_format_code,
    }
}

fn apply_intent(ctx: &egui::Context, state: &mut GuiState, intent: &ShareIntent) {
    let Some((scope, format)) = state
        .share_modal
        .as_ref()
        .map(|modal| (modal.scope, modal.format))
    else {
        return;
    };
    if intent.export_clipboard {
        state.export_share_to_clipboard(ctx);
    }
    if intent.export_file {
        let loc = state.loc();
        let name = default_share_file_name(scope, format);
        let filter_name = format_label(loc, format);
        if let Some(path) = rfd::FileDialog::new()
            .set_title(loc.share_dialog_save_title)
            .add_filter(filter_name, format.extensions())
            .set_file_name(&name)
            .save_file()
        {
            state.export_share_to_file(&path);
        }
    }
    if intent.import_clipboard {
        state.stage_share_import_from_clipboard();
    }
    if intent.import_file {
        let loc = state.loc();
        if let Some(path) = rfd::FileDialog::new()
            .set_title(loc.share_dialog_open_title)
            .add_filter(loc.share_dialog_filter, &["json", "txt"])
            .pick_file()
        {
            state.stage_share_import_from_file(&path);
        }
    }
    if intent.apply_import {
        state.apply_share_import();
    }
}

/// `synector-rules|share|library-YYYYMMDD-HHMM.<ext>`, so a save dialog starts with a useful name.
fn default_share_file_name(scope: ShareExportScope, format: ShareFileFormat) -> String {
    let stem = match scope {
        ShareExportScope::Library => "synector-library",
        ShareExportScope::Rules => {
            if format == ShareFileFormat::RulesJson {
                "synector-rules"
            } else {
                "synector-share"
            }
        }
    };
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M");
    format!("{stem}-{stamp}.{}", format.extension())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppTheme, UiSkin};
    use crate::gui::theme::{apply_theme, install_fonts};

    /// Renders the open dialog twice (the modal settles on the second pass) and returns the texts.
    fn rendered_texts(state: &mut GuiState) -> Vec<String> {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        apply_theme(&ctx, AppTheme::Dark, UiSkin::Modern, None);
        state.language = crate::i18n::Language::English;
        let mut texts = Vec::new();
        for time in [0.0, 0.1] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1180.0, 800.0),
                    )),
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| render_share_modal(ctx, state),
            );
            output.textures_delta.clear();
            texts.clear();
            for clipped in &output.shapes {
                collect_text(&clipped.shape, &mut texts);
            }
        }
        texts
    }

    fn collect_text(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_string()),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_text(shape, out);
                }
            }
            _ => {}
        }
    }

    /// The dialog takes the shared Modal transition: closing keeps the state until the close
    /// animation finishes, then the state is dropped so a reopen starts fresh.
    #[test]
    fn the_share_dialog_animates_closed() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        apply_theme(&ctx, AppTheme::Dark, UiSkin::Modern, None);
        let mut state = GuiState::new();
        state.language = crate::i18n::Language::English;
        state.open_share_modal();

        for time in [0.0, 0.1, 0.2] {
            render_frame(&ctx, time, &mut state);
        }
        assert!(state.share_modal.is_some());
        assert!(state.is_modal_open());

        state.close_share_modal();
        assert!(
            !state.is_modal_open(),
            "the dialog stops claiming the modal state as soon as it closes"
        );
        for step in 0..12 {
            render_frame(&ctx, 0.3 + f64::from(step) * 0.1, &mut state);
        }
        assert!(
            state.share_modal.is_none(),
            "the state is dropped once the close animation has finished"
        );
    }

    fn render_frame(ctx: &egui::Context, time: f64, state: &mut GuiState) {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1180.0, 800.0),
                )),
                time: Some(time),
                ..Default::default()
            },
            |ctx| render_share_modal(ctx, state),
        );
        output.textures_delta.clear();
    }

    #[test]
    fn the_share_dialog_renders_export_and_import_tabs() {
        let loc = crate::i18n::get(crate::i18n::Language::English);
        let mut state = GuiState::new();
        state.open_share_modal();

        let texts = rendered_texts(&mut state);
        assert!(texts.iter().any(|text| text == loc.share_modal_title));
        assert!(texts.iter().any(|text| text == loc.share_tab_export));
        assert!(texts.iter().any(|text| text == loc.share_scope_rules));
        assert!(texts.iter().any(|text| text == loc.share_btn_export));

        // The library scope renders the preset pickers instead of the raw-rules format.
        if let Some(modal) = state.share_modal.as_mut() {
            modal.scope = ShareExportScope::Library;
        }
        let texts = rendered_texts(&mut state);
        assert!(
            texts.iter().any(|text| text == loc.share_library_presets
                || text == loc.share_library_empty)
        );
        assert!(
            !texts.iter().any(|text| text == loc.share_format_rules),
            "the library has no raw rules format"
        );

        // The import tab offers the clipboard and file sources until something is staged.
        if let Some(modal) = state.share_modal.as_mut() {
            modal.tab = ShareTab::Import;
        }
        let texts = rendered_texts(&mut state);
        assert!(texts.iter().any(|text| text == loc.share_import_from_clipboard));
        assert!(texts.iter().any(|text| text == loc.share_import_from_file));
        assert!(texts.iter().any(|text| text == loc.share_import_hint));
    }
}
