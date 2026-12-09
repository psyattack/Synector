//! The share dialog: export rules or the library as a code or JSON, and import from a code, a
//! package JSON or a raw rules JSON. Files and the clipboard share one format detector.
//!
//! The page is two-panel: the selection fills the left column while the output options — format,
//! target and the icon switch — sit in a rail on the right, so the primary action can stay pinned
//! in the modal footer. The import page pairs two source tiles with a preview card that reports
//! the detected format, the item counts and any warnings before the import is confirmed.

use egui::{pos2, vec2, FontId, RichText, Sense, Stroke, Ui};

use crate::components::icons::ProcessIconCache;
use crate::components::modal::{render_modal_header, Modal, ModalHeader};
use crate::components::selection::{selection_card, SelectRow, SelectionCard};
use crate::components::text::fill;
use crate::components::widgets::{self, Cell, Kind};
use crate::state::{
    GuiState, ShareExportScope, ShareExportTarget, ShareModalState, ShareTab, StagedShareImport,
};
use crate::theme::{self, Tokens};
use crate::views::selection_rows;
use synector_core::i18n::Strings;
use synector_core::sharing::ShareFileFormat;

/// Height of the modal footer strip: one control row plus its insets.
const FOOTER_H: f32 = 64.0;
/// Gap between the selection column and the output rail.
const COLUMN_GAP: f32 = 14.0;
/// The output rail keeps a stable width between these bounds; the selection takes the rest.
const RAIL_MIN_W: f32 = 236.0;
const RAIL_MAX_W: f32 = 304.0;
const RAIL_FRACTION: f32 = 0.37;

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
        let icons = &mut state.icon_cache;
        Modal::new("share-modal", is_open)
            .width_fraction(0.68)
            .height_fraction(0.76)
            .min_size(vec2(640.0, 500.0))
            .max_size(vec2(880.0, 780.0))
            .header_height(56.0)
            .footer_height(FOOTER_H)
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
                            ui.add_space(18.0);
                            // The page switch and the export scope sit in the header's leading
                            // cluster, so the body below is the content only.
                            let tab_options = [
                                (ShareTab::Export, Cell::new(loc.share_tab_export, "")),
                                (ShareTab::Import, Cell::new(loc.share_tab_import, "")),
                            ];
                            let _ = widgets::cells(ui, &mut modal.tab, &tab_options);
                            if modal.tab == ShareTab::Export {
                                ui.add_space(10.0);
                                let scope_options = [
                                    (
                                        ShareExportScope::Rules,
                                        Cell::new(loc.share_scope_rules, ""),
                                    ),
                                    (
                                        ShareExportScope::Library,
                                        Cell::new(loc.share_scope_library, ""),
                                    ),
                                ];
                                let _ = widgets::cells(ui, &mut modal.scope, &scope_options);
                            }
                        },
                        |_ui| {},
                    );
                });
                frame.body(|ui| {
                    let rect = ui.max_rect().shrink2(vec2(20.0, 16.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                        ui.set_width(rect.width());
                        ui.set_height(rect.height());
                        render_share_body(ui, modal, icons, &t, loc, &mut intent);
                    });
                });
                frame.footer(|ui, _close_req| {
                    render_footer(ui, modal, &t, loc, is_open, &mut intent);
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
    ui: &mut Ui,
    modal: &mut ShareModalState,
    icons: &mut ProcessIconCache,
    t: &Tokens,
    loc: &'static Strings,
    intent: &mut ShareIntent,
) {
    match modal.tab {
        ShareTab::Export => {
            render_export_tab(ui, modal, icons, t, loc);
        }
        ShareTab::Import => {
            egui::ScrollArea::vertical()
                .id_salt("share-import-page")
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    render_import_tab(ui, modal, t, loc, intent);
                });
        }
    }
}

/// Export page: the selection column and the output rail share one fixed-height row, and each
/// column scrolls on its own so a long list never pushes the options out of view.
fn render_export_tab(
    ui: &mut Ui,
    modal: &mut ShareModalState,
    icons: &mut ProcessIconCache,
    t: &Tokens,
    loc: &'static Strings,
) {
    let height = ui.available_height();
    let width = ui.available_width();
    let rail_w = (width * RAIL_FRACTION)
        .clamp(RAIL_MIN_W, RAIL_MAX_W)
        .min((width - 240.0).max(RAIL_MIN_W));
    let list_w = (width - rail_w - COLUMN_GAP).max(220.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = COLUMN_GAP;
        ui.allocate_ui_with_layout(
            vec2(list_w, height),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("share-selection-column")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        // The gap between stacked cards is the column gap, so the library page
                        // keeps one distance vertically and horizontally.
                        ui.spacing_mut().item_spacing.y = COLUMN_GAP;
                        render_selection(ui, modal, icons, loc, height);
                    });
            },
        );
        ui.allocate_ui_with_layout(
            vec2(rail_w, height),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("share-output-rail")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        render_output_rail(ui, modal, t, loc, height);
                    });
            },
        );
    });
}

fn render_selection(
    ui: &mut Ui,
    modal: &mut ShareModalState,
    icons: &mut ProcessIconCache,
    loc: &'static Strings,
    height: f32,
) {
    match modal.scope {
        ShareExportScope::Rules => {
            let rows: Vec<SelectRow<'_>> = modal
                .rules
                .iter()
                .map(|rule| selection_rows::rule_row(ui.ctx(), icons, rule, loc))
                .collect();
            let card = SelectionCard {
                glyph: egui_phosphor::regular::LIST_CHECKS,
                heading: loc.share_scope_rules,
                empty: loc.manage_no_rules,
                rows: &rows,
                select_all: loc.share_library_select_all,
                clear: loc.share_library_clear,
                min_height: Some(height - 2.0),
            };
            selection_card(ui, &card, &mut modal.selected_rules);
        }
        ShareExportScope::Library => {
            if modal.library_overlays.is_empty() && modal.library_presets.is_empty() {
                let card = SelectionCard {
                    glyph: egui_phosphor::regular::STACK,
                    heading: loc.share_scope_library,
                    empty: loc.share_library_empty,
                    rows: &[],
                    select_all: loc.share_library_select_all,
                    clear: loc.share_library_clear,
                    min_height: None,
                };
                selection_card(ui, &card, &mut modal.selected_overlays);
                return;
            }
            let overlay_rows: Vec<SelectRow<'_>> = modal
                .library_overlays
                .iter()
                .map(|overlay| selection_rows::overlay_row(overlay, loc))
                .collect();
            let card = SelectionCard {
                glyph: egui_phosphor::regular::MONITOR,
                heading: loc.share_library_overlays,
                empty: loc.share_library_empty,
                rows: &overlay_rows,
                select_all: loc.share_library_select_all,
                clear: loc.share_library_clear,
                min_height: None,
            };
            selection_card(ui, &card, &mut modal.selected_overlays);
            let preset_rows: Vec<SelectRow<'_>> = modal
                .library_presets
                .iter()
                .map(|preset| selection_rows::preset_row(preset, loc))
                .collect();
            let card = SelectionCard {
                glyph: egui_phosphor::regular::KEYBOARD,
                heading: loc.share_library_presets,
                empty: loc.share_library_empty,
                rows: &preset_rows,
                select_all: loc.share_library_select_all,
                clear: loc.share_library_clear,
                min_height: None,
            };
            selection_card(ui, &card, &mut modal.selected_presets);
        }
    }
}

/// Output rail: format, target and the rule-icon switch, followed by the last export result.
fn render_output_rail(
    ui: &mut Ui,
    modal: &mut ShareModalState,
    t: &Tokens,
    loc: &'static Strings,
    height: f32,
) {
    if !modal.available_formats().contains(&modal.format) {
        modal.format = ShareFileFormat::PackageJson;
    }
    theme::well(t)
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The rail is a fixed pane: it fills the column to the bottom edge in both scopes,
            // like the rules page, instead of ending at its last control.
            ui.set_min_height((height - 30.0).max(0.0));
            ui.spacing_mut().item_spacing.y = 0.0;
            widgets::hud(ui, loc.share_output_title, t.ink);
            ui.add_space(14.0);
            widgets::hud(ui, loc.share_output_format, t.muted);
            ui.add_space(7.0);

            let formats = modal.available_formats();
            let format_options: Vec<(ShareFileFormat, &str, &str)> = formats
                .iter()
                .map(|format| {
                    (
                        *format,
                        format_label(loc, *format),
                        format_detail(loc, *format),
                    )
                })
                .collect();
            radio_options(ui, &mut modal.format, &format_options);

            ui.add_space(12.0);
            widgets::hrule(ui);
            ui.add_space(12.0);
            widgets::hud(ui, loc.share_output_target, t.muted);
            ui.add_space(8.0);
            let target_options = [
                (
                    ShareExportTarget::Clipboard,
                    Cell::new(loc.share_target_clipboard, ""),
                ),
                (ShareExportTarget::File, Cell::new(loc.share_target_file, "")),
            ];
            widgets::cells(ui, &mut modal.target, &target_options);

            if modal.scope == ShareExportScope::Rules {
                ui.add_space(12.0);
                widgets::hrule(ui);
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    widgets::hud(ui, loc.share_export_include_icons, t.ink);
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            widgets::toggle_switch(ui, &mut modal.include_icons)
                                .on_hover_text(loc.share_export_include_icons_tip);
                        },
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(loc.share_export_include_icons_tip)
                        .size(9.5)
                        .color(t.faint),
                );
            }

            if let Some(error) = &modal.error {
                ui.add_space(12.0);
                status_line(ui, egui_phosphor::regular::X_CIRCLE, error, t.bad);
            } else if let Some(notice) = &modal.notice {
                ui.add_space(12.0);
                status_line(ui, egui_phosphor::regular::CHECK_CIRCLE, notice, t.good);
            }
        });
}

/// Import page: the two sources on top, then the preview that owns the staged details.
fn render_import_tab(
    ui: &mut Ui,
    modal: &mut ShareModalState,
    t: &Tokens,
    loc: &'static Strings,
    intent: &mut ShareIntent,
) {
    ui.spacing_mut().item_spacing.y = 12.0;
    let width = ui.available_width();
    let tile_w = ((width - 12.0) * 0.5).floor();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let clipboard = source_tile(
            ui,
            vec2(tile_w, 64.0),
            egui_phosphor::regular::CLIPBOARD,
            loc.share_import_from_clipboard,
            loc.share_source_clipboard_desc,
            t,
        );
        if clipboard.clicked() {
            intent.import_clipboard = true;
        }
        let file = source_tile(
            ui,
            vec2(tile_w, 64.0),
            egui_phosphor::regular::FOLDER_OPEN,
            loc.share_import_from_file,
            loc.share_source_file_desc,
            t,
        );
        if file.clicked() {
            intent.import_file = true;
        }
    });

    theme::well(t)
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let card_h = (ui.available_height() - 30.0).max(120.0);
            ui.set_min_height(card_h);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.horizontal(|ui| {
                widgets::hud(ui, loc.share_import_preview, t.muted);
                if let Some(staged) = modal.staged_import.as_ref() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        widgets::badge(ui, format_label(loc, staged.format), t.accent_ink);
                    });
                }
            });
            ui.add_space(10.0);
            widgets::hrule(ui);
            ui.add_space(12.0);
            let enable = &mut modal.enable_imported;
            match modal.staged_import.as_ref() {
                Some(staged) => render_import_preview(ui, staged, enable, t, loc),
                None => render_import_empty(
                    ui,
                    modal.import_error.as_deref(),
                    (card_h - 60.0).max(80.0),
                    t,
                    loc,
                ),
            }
        });
}

fn render_import_empty(
    ui: &mut Ui,
    error: Option<&str>,
    height: f32,
    t: &Tokens,
    loc: &'static Strings,
) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), height),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            ui.add_space(((height - 62.0) * 0.5).max(8.0));
            ui.label(
                RichText::new(egui_phosphor::regular::SHARE_NETWORK)
                    .font(FontId::new(26.0, theme::phosphor()))
                    .color(t.faint),
            );
            ui.add_space(8.0);
            match error {
                Some(error) => status_line(ui, egui_phosphor::regular::X_CIRCLE, error, t.bad),
                None => {
                    ui.label(
                        RichText::new(loc.share_import_hint)
                            .size(10.5)
                            .color(t.faint),
                    );
                }
            }
        },
    );
}

fn render_import_preview(
    ui: &mut Ui,
    staged: &StagedShareImport,
    enable: &mut bool,
    t: &Tokens,
    loc: &'static Strings,
) {
    render_import_stats(ui, staged, t, loc);

    if !staged.warnings.is_empty() {
        ui.add_space(10.0);
        for warning in &staged.warnings {
            status_line(ui, egui_phosphor::regular::WARNING, warning, t.warn);
        }
    }
    if !staged.validation_errors.is_empty() {
        ui.add_space(10.0);
        widgets::hud(ui, loc.share_import_errors_title, t.bad);
        ui.add_space(3.0);
        for error in &staged.validation_errors {
            status_line(ui, egui_phosphor::regular::X_CIRCLE, error, t.bad);
        }
    } else {
        ui.add_space(10.0);
        ui.label(
            RichText::new(loc.share_import_duplicates_note)
                .size(10.0)
                .color(t.faint),
        );
    }

    ui.add_space(12.0);
    widgets::hrule(ui);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        widgets::hud(ui, loc.share_import_enable, t.ink);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::toggle_switch(ui, enable);
        });
    });
}

fn render_import_stats(
    ui: &mut Ui,
    staged: &StagedShareImport,
    t: &Tokens,
    loc: &'static Strings,
) {
    let gap = 8.0;
    let width = ((ui.available_width() - gap * 3.0) / 4.0).floor();
    let cells = [
        (loc.share_scope_rules, staged.imported.to_string(), t.accent_ink),
        (
            loc.share_library_overlays,
            staged.overlays.to_string(),
            t.ink_strong,
        ),
        (
            loc.share_library_presets,
            staged.presets.to_string(),
            t.ink_strong,
        ),
        (
            loc.share_stat_duplicates,
            staged.skipped_duplicates.to_string(),
            t.muted,
        ),
    ];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (label, value, color) in cells {
            stat_cell(ui, vec2(width, 54.0), label, &value, color, t);
        }
    });
}

/// A compact statistic tile inside the preview card.
fn stat_cell(
    ui: &mut Ui,
    size: egui::Vec2,
    label: &str,
    value: &str,
    color: egui::Color32,
    t: &Tokens,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect(
        rect,
        t.inset_corner(),
        t.bg,
        t.hairline(),
        egui::StrokeKind::Inside,
    );
    p.text(
        pos2(rect.left() + 10.0, rect.top() + 8.0),
        egui::Align2::LEFT_TOP,
        label,
        FontId::new(8.5, theme::mono()),
        t.faint,
    );
    p.text(
        pos2(rect.left() + 10.0, rect.bottom() - 8.0),
        egui::Align2::LEFT_BOTTOM,
        value,
        FontId::new(18.0, theme::mono_bold()),
        color,
    );
}

/// One import source: a large outlined action with a glyph, its label and a one-line description.
fn source_tile(
    ui: &mut Ui,
    size: egui::Vec2,
    glyph: &str,
    title: &str,
    detail: &str,
    t: &Tokens,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    p.rect(
        rect,
        t.inset_corner(),
        if hovered { t.raised() } else { t.sunken },
        if hovered {
            Stroke::new(t.metrics().hairline_w, t.line_strong)
        } else {
            t.hairline()
        },
        egui::StrokeKind::Inside,
    );
    p.text(
        pos2(rect.left() + 16.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        glyph,
        FontId::new(18.0, theme::phosphor()),
        if hovered { t.accent_ink } else { t.muted },
    );
    p.text(
        pos2(rect.left() + 44.0, rect.top() + 18.0),
        egui::Align2::LEFT_TOP,
        title,
        FontId::new(10.0, theme::mono_bold()),
        if hovered { t.ink_strong } else { t.ink },
    );
    p.text(
        pos2(rect.left() + 44.0, rect.bottom() - 16.0),
        egui::Align2::LEFT_BOTTOM,
        detail,
        FontId::new(9.5, theme::mono()),
        t.faint,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One radio row of the output rail: a marked option with its title and explanation.
fn radio_options<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &str, &str)],
) {
    let t = Tokens::get(ui.ctx());
    for (option, title, detail) in options {
        let on = *value == *option;
        let width = ui.available_width();
        let text_w = (width - 40.0).max(40.0);
        let title_galley = widgets::caps(ui, title, 10.0, theme::mono_bold(), 0.8, t.ink_strong);
        let detail_galley = ui.painter().layout(
            (*detail).to_owned(),
            FontId::new(9.5, egui::FontFamily::Proportional),
            t.faint,
            text_w,
        );
        let row_h = (title_galley.size().y + detail_galley.size().y + 10.0).max(38.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(width, row_h), Sense::click());
        let hovered = resp.hovered();
        let p = ui.painter();
        if hovered && !on {
            p.rect_filled(rect, t.inset_corner(), t.hover_fill());
        }
        let mark = pos2(rect.left() + 7.0, rect.center().y);
        p.circle_stroke(
            mark,
            6.0,
            Stroke::new(t.metrics().hairline_w, if on { t.accent } else { t.line_strong }),
        );
        if on {
            p.circle_filled(mark, 3.0, t.accent);
        }
        let title_y = rect.top() + 6.0;
        p.galley(
            pos2(rect.left() + 22.0, title_y),
            title_galley,
            if on { t.ink_strong } else { t.ink },
        );
        p.galley(
            pos2(rect.left() + 22.0, title_y + 14.0),
            detail_galley,
            t.faint,
        );

        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, on, true, title));
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() && !on {
            *value = *option;
        }
    }
}

/// One wrapped status line: a status glyph followed by the text in its semantic colour.
fn status_line(ui: &mut Ui, glyph: &str, text: &str, color: egui::Color32) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(glyph)
                .font(FontId::new(11.0, theme::phosphor()))
                .color(color),
        );
        ui.add(egui::Label::new(RichText::new(text).size(10.0).color(color)).wrap());
    });
}

fn render_footer(
    ui: &mut Ui,
    modal: &mut ShareModalState,
    t: &Tokens,
    loc: &'static Strings,
    is_open: bool,
    intent: &mut ShareIntent,
) {
    ui.horizontal_centered(|ui| {
        ui.add_space(20.0);
        match modal.tab {
            ShareTab::Export => {
                let count = match modal.scope {
                    ShareExportScope::Rules => modal.selected_rules.len(),
                    ShareExportScope::Library => {
                        modal.selected_overlays.len() + modal.selected_presets.len()
                    }
                };
                if count == 0 {
                    widgets::hud(ui, loc.share_export_select_entries, t.faint);
                } else {
                    let summary = fill(
                        loc.share_export_summary,
                        &[
                            &count.to_string(),
                            format_label(loc, modal.format),
                            target_label(loc, modal.target),
                        ],
                    );
                    widgets::hud(ui, &summary, t.muted);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(20.0);
                    let can_export = modal.can_export();
                    ui.add_enabled_ui(can_export, |ui| {
                        if is_open
                            && widgets::button(ui, loc.share_btn_export, Kind::Primary, 0.0)
                                .clicked()
                        {
                            match modal.target {
                                ShareExportTarget::Clipboard => intent.export_clipboard = true,
                                ShareExportTarget::File => intent.export_file = true,
                            }
                        }
                    });
                });
            }
            ShareTab::Import => {
                if let Some(staged) = modal.staged_import.as_ref() {
                    let summary = fill(
                        loc.share_import_summary,
                        &[
                            &staged.imported.to_string(),
                            &staged.overlays.to_string(),
                            &staged.presets.to_string(),
                        ],
                    );
                    widgets::hud(ui, &summary, t.muted);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(20.0);
                    let can_import = modal.staged_import.as_ref().is_some_and(|staged| {
                        staged.validation_errors.is_empty()
                    });
                    ui.add_enabled_ui(can_import, |ui| {
                        if is_open
                            && widgets::button(ui, loc.share_btn_import, Kind::Primary, 0.0)
                                .clicked()
                        {
                            intent.apply_import = true;
                        }
                    });
                });
            }
        }
    });
}

fn format_label(loc: &'static Strings, format: ShareFileFormat) -> &'static str {
    match format {
        ShareFileFormat::RulesJson => loc.share_format_rules,
        ShareFileFormat::PackageJson => loc.share_format_package,
        ShareFileFormat::Code => loc.share_format_code,
    }
}

fn format_detail(loc: &'static Strings, format: ShareFileFormat) -> &'static str {
    match format {
        ShareFileFormat::RulesJson => loc.share_format_rules_desc,
        ShareFileFormat::PackageJson => loc.share_format_package_desc,
        ShareFileFormat::Code => loc.share_format_code_desc,
    }
}

fn target_label(loc: &'static Strings, target: ShareExportTarget) -> &'static str {
    match target {
        ShareExportTarget::Clipboard => loc.share_target_clipboard,
        ShareExportTarget::File => loc.share_target_file,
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
    use crate::theme::{apply_theme, install_fonts};
    use synector_core::config::AppTheme;

    /// Renders the open dialog twice (the modal settles on the second pass) and returns the texts.
    fn rendered_texts(state: &mut GuiState) -> Vec<String> {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        apply_theme(&ctx, AppTheme::Dark, None);
        state.language = synector_core::i18n::Language::English;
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
        apply_theme(&ctx, AppTheme::Dark, None);
        let mut state = GuiState::new();
        state.language = synector_core::i18n::Language::English;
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
        let loc = synector_core::i18n::get(synector_core::i18n::Language::English);
        let mut state = GuiState::new();
        state.open_share_modal();

        let texts = rendered_texts(&mut state);
        assert!(texts.iter().any(|text| text == loc.share_modal_title));
        assert!(texts.iter().any(|text| text == loc.share_tab_export));
        assert!(texts.iter().any(|text| text == loc.share_scope_rules));
        assert!(texts.iter().any(|text| text == loc.share_btn_export));
        assert!(
            texts
                .iter()
                .any(|text| text == &loc.share_export_select_entries.to_uppercase()),
            "the footer asks for a selection while nothing is picked: {texts:?}"
        );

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

    /// The export rail explains every format it offers, and the import preview labels its counts:
    /// the dialog must not fall back to bare segmented cells and a column of numbers.
    #[test]
    fn the_share_dialog_explains_formats_and_counts() {
        let loc = synector_core::i18n::get(synector_core::i18n::Language::English);
        let mut state = GuiState::new();
        state.open_share_modal();

        let texts = rendered_texts(&mut state);
        for text in [
            loc.share_output_title,
            loc.share_output_format,
            loc.share_output_target,
            loc.share_format_package_desc,
            loc.share_format_rules_desc,
            loc.share_format_code_desc,
            loc.share_export_include_icons,
        ] {
            let upper = text.to_uppercase();
            assert!(
                texts
                    .iter()
                    .any(|rendered| rendered == text || rendered == &upper),
                "the output rail must show {text:?}: {texts:?}"
            );
        }

        let staged = StagedShareImport {
            format: ShareFileFormat::Code,
            payload: synector_core::sharing::build_payload(vec![], &[], &[]).0,
            imported: 3,
            skipped_duplicates: 1,
            overlays: 2,
            presets: 4,
            warnings: vec!["Contains scripts".to_string()],
            validation_errors: Vec::new(),
        };
        if let Some(modal) = state.share_modal.as_mut() {
            modal.tab = ShareTab::Import;
            modal.staged_import = Some(staged);
        }
        let texts = rendered_texts(&mut state);
        let summary = fill(loc.share_import_summary, &["3", "2", "4"]).to_uppercase();
        let enable = loc.share_import_enable.to_uppercase();
        for text in [
            loc.share_import_preview,
            loc.share_stat_duplicates,
            loc.share_library_overlays,
            loc.share_library_presets,
            enable.as_str(),
            loc.share_import_duplicates_note,
        ] {
            assert!(
                texts
                    .iter()
                    .any(|rendered| rendered == text || rendered.contains(text)),
                "the import preview must show {text:?}: {texts:?}"
            );
        }
        assert!(
            texts.iter().any(|rendered| rendered == &summary),
            "the footer summarizes the staged import: {texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|rendered| rendered.contains(loc.share_format_code)),
            "the detected format is shown as a badge: {texts:?}"
        );
    }
}
