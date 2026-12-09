//! The manage dialog: the global rules pause and bulk deletion of rules and library presets.

use egui::vec2;

use crate::components::modal::{render_modal_header, Modal, ModalHeader};
use crate::components::widgets::{self, Kind};
use crate::state::{GuiState, ManageModalState};
use crate::theme::Tokens;
use synector_core::i18n::Strings;

/// What the body asked the dialog to do. The body only borrows the modal state, so the actions run
/// after the modal releases it.
#[derive(Default)]
struct ManageIntent {
    paused: Option<bool>,
    delete: bool,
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
        Modal::new("manage-modal", is_open)
            .width_fraction(0.62)
            .height_fraction(0.76)
            .min_size(vec2(560.0, 460.0))
            .max_size(vec2(800.0, 720.0))
            .header_height(56.0)
            .footer_height(64.0)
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
                            .id_salt("manage-dialog-scroll")
                            .auto_shrink([false, false])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 8.0;
                                render_pause_section(ui, &t, loc, paused, daemon_online, &mut intent);
                                ui.add_space(4.0);
                                widgets::hrule(ui);
                                ui.add_space(4.0);
                                let rule_rows: Vec<(&str, &str)> = modal
                                    .rules
                                    .iter()
                                    .map(|rule| (rule.id.as_str(), rule.name.as_str()))
                                    .collect();
                                widgets::checkbox_list(
                                    ui,
                                    loc.share_scope_rules,
                                    loc.manage_no_rules,
                                    &rule_rows,
                                    &mut modal.selected_rules,
                                    loc.share_library_select_all,
                                    loc.share_library_clear,
                                );
                                ui.add_space(6.0);
                                let preset_rows: Vec<(&str, &str)> = modal
                                    .macro_presets
                                    .iter()
                                    .map(|preset| (preset.id.as_str(), preset.name.as_str()))
                                    .collect();
                                widgets::checkbox_list(
                                    ui,
                                    loc.share_library_presets,
                                    loc.share_library_empty,
                                    &preset_rows,
                                    &mut modal.selected_macros,
                                    loc.share_library_select_all,
                                    loc.share_library_clear,
                                );
                                ui.add_space(6.0);
                                let overlay_rows: Vec<(&str, &str)> = modal
                                    .overlays
                                    .iter()
                                    .map(|overlay| (overlay.id.as_str(), overlay.name.as_str()))
                                    .collect();
                                widgets::checkbox_list(
                                    ui,
                                    loc.share_library_overlays,
                                    loc.share_library_empty,
                                    &overlay_rows,
                                    &mut modal.selected_overlays,
                                    loc.share_library_select_all,
                                    loc.share_library_clear,
                                );
                            });
                    });
                });
                frame.footer(|ui, _close_req| {
                    render_footer(ui, modal, &t, loc, is_open, &mut intent);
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
    if intent.delete {
        state.delete_selected_manage_items();
    }
}

fn render_pause_section(
    ui: &mut egui::Ui,
    t: &Tokens,
    loc: &'static Strings,
    paused: bool,
    daemon_online: bool,
    intent: &mut ManageIntent,
) {
    ui.horizontal(|ui| {
        if daemon_online {
            let mut on = paused;
            if widgets::toggle_switch(ui, &mut on).changed() {
                intent.paused = Some(on);
            }
        } else {
            widgets::hud(ui, loc.settings_daemon_offline, t.warn);
        }
        ui.add_space(10.0);
        widgets::hud(ui, loc.manage_paused_title, t.ink_strong);
    });
    ui.label(
        egui::RichText::new(loc.manage_paused_desc)
            .size(11.0)
            .color(t.muted),
    );
}

fn render_footer(
    ui: &mut egui::Ui,
    modal: &mut ManageModalState,
    t: &Tokens,
    loc: &'static Strings,
    is_open: bool,
    intent: &mut ManageIntent,
) {
    let count = modal.selected_count();
    ui.horizontal_centered(|ui| {
        ui.add_space(20.0);
        if modal.confirm_delete {
            ui.label(
                egui::RichText::new(loc.manage_confirm_delete.replace("{}", &count.to_string()))
                    .size(11.0)
                    .color(t.ink),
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
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(20.0);
            ui.add_enabled_ui(count > 0, |ui| {
                let label = loc.manage_delete_selected.replace("{}", &count.to_string());
                if is_open && widgets::button(ui, &label, Kind::Danger, 0.0).clicked() {
                    modal.confirm_delete = true;
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use synector_core::config::{AppTheme, UiSkin};
    use crate::theme::{apply_theme, install_fonts};
    use synector_core::models::{MacroPreset, OverlayDefinition, Rule};

    fn state_with_manage_items() -> GuiState {
        let mut state = GuiState::new();
        let rule = Rule {
            id: "manage_rule".into(),
            name: "Manage rule".into(),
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

    #[test]
    fn the_manage_dialog_renders_pause_and_delete_sections() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        apply_theme(&ctx, AppTheme::Dark, UiSkin::Modern, None);
        let mut state = state_with_manage_items();
        state.language = synector_core::i18n::Language::English;
        state.open_manage_modal();
        let loc = synector_core::i18n::get(synector_core::i18n::Language::English);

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
                |ctx| render_manage_modal(ctx, &mut state),
            );
            output.textures_delta.clear();
            texts.clear();
            for clipped in &output.shapes {
                collect_text(&clipped.shape, &mut texts);
            }
        }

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
            texts
                .iter()
                .any(|text| text.contains(&loc.manage_delete_selected.replace("{}", "0"))),
            "the bulk-delete action is rendered: {texts:?}"
        );
    }
}
