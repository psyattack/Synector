//! The manage dialog: the global rules pause and bulk deletion of rules and library presets.
//!
//! The page is three selection cards — rules, then the two library lists — that share the
//! composition of the share dialog. The modal footer owns the global pause switch, the SWITCH
//! action for the selected rules and the bulk deletion with its second, confirming click.

use egui::{vec2, RichText, Ui};

use crate::components::icons::ProcessIconCache;
use crate::components::modal::{render_modal_header, Modal, ModalHeader};
use crate::components::selection::{card_height, selection_card, SelectRow, SelectionCard};
use crate::components::widgets::{self, Kind};
use crate::state::{GuiState, ManageModalState};
use crate::theme::Tokens;
use crate::views::selection_rows;
use synector_core::i18n::Strings;

/// Height of the modal footer strip: one control row plus its insets.
const FOOTER_H: f32 = 64.0;

/// What the body asked the dialog to do. The body only borrows the modal state, so the actions run
/// after the modal releases it.
#[derive(Default)]
struct ManageIntent {
    paused: Option<bool>,
    enable_selected: Option<bool>,
    delete: bool,
}

/// The daemon-side pause the footer switch mirrors.
#[derive(Clone, Copy)]
struct PauseState {
    paused: bool,
    daemon_online: bool,
}

pub fn render_manage_modal(ctx: &egui::Context, state: &mut GuiState) {
    if state.manage_modal.is_none() {
        return;
    }
    let loc = state.loc();
    let t = Tokens::get(ctx);
    let is_open = state.manage_modal_open;
    let paused = state
        .daemon_state
        .as_ref()
        .map(|daemon| daemon.rules_paused)
        .unwrap_or(false);
    let daemon_online = state.daemon_state.is_some();
    let mut intent = ManageIntent::default();

    let response = {
        let Some(modal) = state.manage_modal.as_mut() else {
            return;
        };
        let icons = &mut state.icon_cache;
        Modal::new("manage-modal", is_open)
            .width_fraction(0.68)
            .height_fraction(0.86)
            .min_size(vec2(640.0, 500.0))
            .max_size(vec2(880.0, 880.0))
            .header_height(56.0)
            .footer_height(FOOTER_H)
            .show(ctx, &t, |frame| {
                frame.header(|ui, close_req| {
                    render_modal_header(
                        ui,
                        close_req,
                        &t,
                        ModalHeader {
                            glyph: Some(egui_phosphor::regular::SLIDERS),
                            glyph_size: 16.0,
                            close_tip: loc.modal_tip_close,
                            left_pad: 20.0,
                            glyph_pad: 10.0,
                            right_pad: 20.0,
                            item_spacing_x: Some(10.0),
                        },
                        |ui| {
                            widgets::hud(ui, loc.manage_modal_title, t.ink_strong);
                        },
                        |_ui| {},
                    );
                });
                frame.body(|ui| {
                    let rect = ui.max_rect().shrink2(vec2(20.0, 16.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                        ui.set_width(rect.width());
                        ui.set_height(rect.height());
                        egui::ScrollArea::vertical()
                            .id_salt("manage-dialog-page")
                            .auto_shrink([false, false])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 12.0;
                                render_lists(ui, modal, icons, loc);
                            });
                    });
                });
                frame.footer(|ui, _close_req| {
                    render_footer(
                        ui,
                        modal,
                        &t,
                        loc,
                        is_open,
                        PauseState {
                            paused,
                            daemon_online,
                        },
                        &mut intent,
                    );
                });
            })
    };

    let Some(response) = response else {
        state.finish_manage_modal();
        return;
    };
    if response.close_requested {
        state.close_manage_modal();
        return;
    }
    if let Some(paused) = intent.paused {
        state.set_rules_paused(paused);
    }
    if let Some(enabled) = intent.enable_selected {
        state.set_selected_manage_rules_enabled(enabled);
    }
    if intent.delete {
        state.delete_selected_manage_items();
    }
}


fn render_lists(
    ui: &mut Ui,
    modal: &mut ManageModalState,
    icons: &mut ProcessIconCache,
    loc: &'static Strings,
) {
    let rule_rows: Vec<SelectRow<'_>> = modal
        .rules
        .iter()
        .map(|rule| selection_rows::rule_row(ui.ctx(), icons, rule, loc))
        .collect();
    let card = SelectionCard {
        glyph: egui_phosphor::regular::LIST_CHECKS,
        heading: loc.share_scope_rules,
        empty: loc.manage_no_rules,
        rows: &rule_rows,
        select_all: loc.share_library_select_all,
        clear: loc.share_library_clear,
        min_height: None,
    };
    selection_card(ui, &card, &mut modal.selected_rules);

    // The library lists are short and independent: side by side they keep the overlays reachable
    // without scrolling past the presets, while the rules stay a full-width list above them.
    let gap = 12.0;
    let column_w = ((ui.available_width() - gap) * 0.5).floor();
    let preset_rows: Vec<SelectRow<'_>> = modal
        .macro_presets
        .iter()
        .map(|preset| selection_rows::preset_row(preset, loc))
        .collect();
    let overlay_rows: Vec<SelectRow<'_>> = modal
        .overlays
        .iter()
        .map(|overlay| selection_rows::overlay_row(overlay, loc))
        .collect();
    // Both columns share the taller of the two natural heights, so the pair always ends on one
    // line regardless of how many presets and overlays there are.
    let shared_height = card_height(preset_rows.len()).max(card_height(overlay_rows.len()));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.vertical(|ui| {
            ui.set_width(column_w);
            let card = SelectionCard {
                glyph: egui_phosphor::regular::KEYBOARD,
                heading: loc.share_library_presets,
                empty: loc.share_library_empty,
                rows: &preset_rows,
                select_all: loc.share_library_select_all,
                clear: loc.share_library_clear,
                min_height: Some(shared_height),
            };
            selection_card(ui, &card, &mut modal.selected_macros);
        });
        ui.vertical(|ui| {
            ui.set_width(column_w);
            let card = SelectionCard {
                glyph: egui_phosphor::regular::MONITOR,
                heading: loc.share_library_overlays,
                empty: loc.share_library_empty,
                rows: &overlay_rows,
                select_all: loc.share_library_select_all,
                clear: loc.share_library_clear,
                min_height: Some(shared_height),
            };
            selection_card(ui, &card, &mut modal.selected_overlays);
        });
    });
}

fn render_footer(
    ui: &mut Ui,
    modal: &mut ManageModalState,
    t: &Tokens,
    loc: &'static Strings,
    is_open: bool,
    pause: PauseState,
    intent: &mut ManageIntent,
) {
    let count = modal.selected_count();
    ui.horizontal_centered(|ui| {
        ui.add_space(20.0);
        if modal.confirm_delete {
            let text_w = (ui.available_width() - 260.0).max(150.0);
            ui.allocate_ui_with_layout(
                vec2(text_w, 34.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                loc.manage_confirm_delete.replace("{}", &count.to_string()),
                            )
                            .size(11.0)
                            .color(t.ink),
                        )
                        .wrap(),
                    );
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(20.0);
                if is_open
                    && widgets::button(ui, loc.rules_btn_delete, Kind::Danger, 0.0).clicked()
                {
                    intent.delete = true;
                }
                if is_open
                    && widgets::button(ui, loc.inspector_btn_cancel, Kind::Secondary, 0.0).clicked()
                {
                    modal.confirm_delete = false;
                }
            });
            return;
        }

        // The global pause is a plain footer switch, and the switch leads the label: the outlined
        // group it wore in the header would read as chrome around a control that belongs to the
        // dialog's action strip.
        if pause.daemon_online {
            let mut on = pause.paused;
            let resp = widgets::toggle_switch(ui, &mut on);
            if resp.changed() {
                intent.paused = Some(on);
            }
            resp.on_hover_text(loc.manage_paused_desc);
            widgets::hud(ui, loc.manage_paused_title, t.muted)
                .on_hover_text(loc.manage_paused_desc);
        } else {
            widgets::hud(ui, loc.manage_paused_title, t.muted)
                .on_hover_text(loc.manage_paused_desc);
            widgets::hud(ui, loc.manage_state_offline, t.bad)
                .on_hover_text(loc.manage_paused_desc);
        }

        // The selected rules share one enable/disable action, placed right beside the delete
        // button that removes them. It offers the state the selection is not already in: a mixed
        // selection reads as not enabled and one click turns the whole selection on. Manual rules
        // have no trigger to pause and stay out of it, exactly like the row switch they mirror.
        let rule_states: Vec<bool> = modal
            .rules
            .iter()
            .filter(|rule| modal.selected_rules.contains(&rule.id) && !rule.triggers.is_empty())
            .map(|rule| rule.is_enabled)
            .collect();
        let selected_rule_count = rule_states.len();
        let rules_enabled = selected_rule_count > 0 && rule_states.iter().all(|enabled| *enabled);
        let rules_target = !rules_enabled;
        // Each bulk action counts what it will act on; a selection of zero drops the "(0)" and
        // leaves the plain action name, so an empty dialog does not advertise a meaningless count.
        let switch_label = if selected_rule_count == 0 {
            loc.manage_switch_rules_empty.to_string()
        } else {
            loc.manage_switch_rules
                .replace("{}", &selected_rule_count.to_string())
        };
        let delete_label = if count == 0 {
            loc.manage_delete_selected_empty.to_string()
        } else {
            loc.manage_delete_selected.replace("{}", &count.to_string())
        };

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(20.0);
            ui.add_enabled_ui(count > 0, |ui| {
                if is_open && widgets::button(ui, &delete_label, Kind::Danger, 0.0).clicked() {
                    modal.confirm_delete = true;
                }
            });
            ui.add_space(8.0);
            ui.add_enabled_ui(selected_rule_count > 0, |ui| {
                let resp = widgets::button(ui, &switch_label, Kind::Secondary, 0.0);
                if is_open && resp.clicked() {
                    intent.enable_selected = Some(rules_target);
                }
                if selected_rule_count > 0 {
                    resp.on_hover_text(loc.manage_selected_rules_desc);
                } else {
                    resp.on_disabled_hover_text(loc.manage_selected_rules_desc);
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::text::fill;
    use crate::theme::{apply_theme, install_fonts};
    use synector_core::config::AppTheme;
    use synector_core::models::{MacroPreset, OverlayDefinition, Rule, Trigger};

    fn state_with_manage_items() -> GuiState {
        let mut state = GuiState::new();
        let rule = Rule {
            id: "manage_rule".into(),
            name: "Manage rule".into(),
            is_enabled: false,
            triggers: vec![Trigger::GlobalHotkey {
                key_combination: "CTRL+ALT+M".into(),
                hold_mode: false,
                repeat_while_held: false,
            }],
            ..Default::default()
        };
        let preset = MacroPreset {
            id: "manage_macro".into(),
            name: "Manage macro".into(),
            events: vec![],
            repeat: 1,
            speed: 1.0,
            infinite: false,
        };
        let mut overlay = OverlayDefinition::default_new_overlay();
        overlay.id = "manage_overlay".into();
        overlay.name = "Manage overlay".into();

        let config = synector_core::config::AppConfig {
            rules: vec![rule],
            macro_presets: vec![preset],
            overlays: vec![overlay],
            ..Default::default()
        };
        let json = serde_json::json!({
            "autorun_enabled": false,
            "rules_paused": false,
            "uptime_secs": 0,
            "daemon_memory_bytes": 0,
            "active_rules_count": 0,
            "total_rules_count": 0,
            "config": config,
            "logs": []
        });
        state.daemon_state = Some(serde_json::from_value(json).expect("daemon state"));
        state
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

    fn rendered_texts(state: &mut GuiState) -> Vec<String> {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        apply_theme(&ctx, AppTheme::Dark, None);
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
                |ctx| render_manage_modal(ctx, state),
            );
            output.textures_delta.clear();
            texts.clear();
            for clipped in &output.shapes {
                collect_text(&clipped.shape, &mut texts);
            }
        }
        texts
    }

    #[test]
    fn the_manage_dialog_renders_pause_and_delete_sections() {
        let mut state = state_with_manage_items();
        state.language = synector_core::i18n::Language::English;
        state.open_manage_modal();
        let loc = synector_core::i18n::get(synector_core::i18n::Language::English);

        let texts = rendered_texts(&mut state);

        assert!(texts.iter().any(|text| text == loc.manage_modal_title));
        assert!(texts.iter().any(|text| text == loc.manage_paused_title));
        assert!(texts.iter().any(|text| text == loc.share_scope_rules));
        assert!(texts.iter().any(|text| text == loc.share_library_presets));
        assert!(texts.iter().any(|text| text == loc.share_library_overlays));
        assert!(
            texts.iter().any(|text| text == "Manage rule"),
            "the rule list is rendered: {texts:?}"
        );
        assert!(
            texts.iter().any(|text| text == loc.manage_switch_rules_empty),
            "the footer offers the switch action while nothing is selected: {texts:?}"
        );
        assert!(
            !texts
                .iter()
                .any(|text| text == &loc.manage_switch_rules.replace("{}", "0")),
            "an empty selection must not carry a zero counter: {texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|text| text == loc.manage_delete_selected_empty),
            "the delete action drops its zero counter: {texts:?}"
        );
        assert!(
            !texts
                .iter()
                .any(|text| text == &loc.manage_delete_selected.replace("{}", "0")),
            "the empty delete action must not read (0): {texts:?}"
        );

        // A real selection carries both counters.
        state
            .manage_modal
            .as_mut()
            .expect("the dialog is open")
            .selected_rules
            .insert("manage_rule".into());
        let texts = rendered_texts(&mut state);
        assert!(
            texts
                .iter()
                .any(|text| text == &loc.manage_switch_rules.replace("{}", "1")),
            "the switch action counts the selected rules: {texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|text| text == &loc.manage_delete_selected.replace("{}", "1")),
            "the delete action counts the selected items: {texts:?}"
        );
    }

    /// A disabled rule is shown as a dormant row with its state badge, and the counts of the
    /// row metadata are rendered: the list must say what each entry actually contains.
    #[test]
    fn the_manage_dialog_reports_rule_state_and_metadata() {
        let mut state = state_with_manage_items();
        state.language = synector_core::i18n::Language::English;
        state.open_manage_modal();
        let loc = synector_core::i18n::get(synector_core::i18n::Language::English);

        let texts = rendered_texts(&mut state);
        assert!(
            texts.iter().any(|text| text == loc.selection_disabled),
            "a disabled rule carries its badge: {texts:?}"
        );
        let meta = fill(loc.selection_rule_meta, &["1", "0"]);
        assert!(
            texts.iter().any(|text| text == &meta),
            "the rule row reports its trigger and action counts: {texts:?}"
        );
    }

    /// The paused state is carried by the switch alone; it adds no extra label next to the pause
    /// control.
    #[test]
    fn the_paused_state_adds_no_extra_label() {
        let mut state = state_with_manage_items();
        if let Some(daemon) = state.daemon_state.as_mut() {
            daemon.rules_paused = true;
        }
        state.language = synector_core::i18n::Language::English;
        state.open_manage_modal();

        let texts = rendered_texts(&mut state);
        assert!(
            !texts.iter().any(|text| text == "PAUSED"),
            "the pause group must not grow an extra state label: {texts:?}"
        );
        assert!(
            !texts.iter().any(|text| text == "RUNNING"),
            "the running state is carried by the switch, not a badge: {texts:?}"
        );
    }

    /// The two library cards share one bottom edge whatever their row counts are.
    #[test]
    fn the_two_library_cards_have_the_same_height() {
        let mut state = state_with_manage_items();
        state.language = synector_core::i18n::Language::English;
        state.open_manage_modal();

        let heights = rendered_library_card_heights(&mut state);
        assert_eq!(
            heights.len(),
            2,
            "both library columns are painted as one card: {heights:?}"
        );
        assert!(
            (heights[0] - heights[1]).abs() < 0.01,
            "the library cards must end on one line: {heights:?}"
        );
    }

    /// Heights of the two side-by-side library cards, read from the settled frame: they are the
    /// sunken card surfaces narrower than the full-width rules card.
    fn rendered_library_card_heights(state: &mut GuiState) -> Vec<f32> {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        apply_theme(&ctx, AppTheme::Dark, None);
        let mut output = None;
        for time in [0.0, 0.1, 0.6] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1180.0, 800.0),
                    )),
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| render_manage_modal(ctx, state),
            );
            frame.textures_delta.clear();
            output = Some(frame);
        }
        let mut rects = Vec::new();
        for clipped in &output.expect("a rendered frame").shapes {
            collect_filled_rects(&clipped.shape, Tokens::DARK.sunken, &mut rects);
        }
        rects
            .into_iter()
            .filter(|rect| rect.width() > 250.0 && rect.width() < 400.0)
            .map(|rect| rect.height())
            .collect()
    }

    fn collect_filled_rects(shape: &egui::Shape, fill: egui::Color32, out: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(rect) if rect.fill == fill => out.push(rect.rect),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_filled_rects(shape, fill, out);
                }
            }
            _ => {}
        }
    }
}