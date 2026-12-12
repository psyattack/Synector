//! Top header bar: the brand wordmark, the rules search with its dialog glyphs centered as one
//! block, and the window caption buttons.
//!
//! The header owns the only rules search field. It is deliberately background-free and shorter
//! than a control row: it reads as a title-bar element, not as a form. The analytics, settings and
//! about dialogs are quiet glyph buttons beside it, and an extra update indicator appears only
//! while a release is waiting or downloading. The search and that glyph cluster are centered on
//! the window together, so the block as a whole reads as the middle of the header. The window
//! caption buttons stay at the far right.

use egui::{Rect, Ui, pos2, vec2};
use crate::components::widgets::{self, Glyph};
use crate::state::GuiState;
use crate::theme::Tokens;

/// Width the centered search asks for. It narrows only when the window is too small for the
/// glyph cluster and the caption buttons to keep their distance.
const SEARCH_W: f32 = 380.0;
/// Minimum width of the header search on a narrow window: below this the field stops being a
/// usable search and the layout would collide with the brand block.
const SEARCH_MIN_W: f32 = 240.0;
/// Width reserved for the brand wordmark on the left.
const BRAND_W: f32 = 240.0;
/// Width reserved for the window caption buttons on the right.
const CAPTION_W: f32 = 140.0;
/// Side of one header glyph button, the icon inside it and the gap between the buttons and the
/// search field. The size is the shared header control height, so the glyphs and the search field
/// match by construction.
const GLYPH: f32 = widgets::HEADER_SEARCH_H;
const GLYPH_ICON: f32 = 18.0;
/// Gap between header glyphs. The three permanent dialog glyphs and the optional update
/// indicator have to fit beside the search even at the 880 px minimum window width, so the gap
/// stays tighter than the standard control spacing.
const GLYPH_GAP: f32 = 5.0;
/// Permanent dialog glyphs: analytics, settings and about.
const HEADER_GLYPHS: f32 = 3.0;
/// Breathing room between the glyph cluster and the caption buttons.
const CAPTION_GAP: f32 = 12.0;

/// Width of the dialog-glyph cluster beside the search.
fn glyph_cluster_width(update_visible: bool) -> f32 {
    let slots = HEADER_GLYPHS + if update_visible { 1.0 } else { 0.0 };
    (GLYPH + GLYPH_GAP) * slots - GLYPH_GAP
}

/// Horizontal centre of the search field. The field and the glyph cluster to its right are
/// centered on the window as one block, so the field sits half a cluster left of the middle.
fn search_center(full: Rect, update_visible: bool) -> f32 {
    full.center().x - (glyph_cluster_width(update_visible) + GLYPH_GAP) * 0.5
}

/// Width of the centered search for this window size. The search-plus-glyphs block is centered on
/// the window, so both the distance to the brand block and the distance to the caption buttons
/// bound the field.
fn search_width(full: Rect, update_visible: bool, search_center: f32) -> f32 {
    let glyphs_w = glyph_cluster_width(update_visible);
    let left_room = (search_center - (full.left() + BRAND_W)).max(0.0) * 2.0;
    let right_room = (full.right()
        - CAPTION_W
        - CAPTION_GAP
        - search_center
        - glyphs_w
        - GLYPH_GAP)
        .max(0.0)
        * 2.0;
    SEARCH_W
        .min(left_room)
        .min(right_room)
        .max(SEARCH_MIN_W.min(full.width() * 0.5))
}

pub fn render_header_bar(ui: &mut Ui, state: &mut GuiState) {
    let t = Tokens::get(ui.ctx());
    let h = t.metrics().header_h;
    let full_rect = ui.max_rect();

    let loc = state.loc();

    // 1. Custom window title bar drag & double-click maximize
    widgets::title_bar_drag(ui);

    // 2. Left: Brand Wordmark
    let left_rect = Rect::from_min_size(full_rect.min, vec2(BRAND_W, h));
    ui.scope_builder(egui::UiBuilder::new().max_rect(left_rect), |ui| {
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add_space(16.0);
            widgets::wordmark(ui, "SYN", "ECTOR", 16.0, h);
        });
    });

    // 3. Right: Window Caption Buttons
    let right_rect = Rect::from_min_size(
        pos2(full_rect.right() - CAPTION_W, full_rect.top()),
        vec2(CAPTION_W, h),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(right_rect), |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::window_buttons(ui, h, loc);
        });
    });

    // 4. Center: the rules search and its dialog glyphs as one centered block, where the tabs
    // used to be.
    let update_visible = state.available_update.is_some() || state.is_downloading_update;
    let field_center = search_center(full_rect, update_visible);
    let search_w = search_width(full_rect, update_visible, field_center);
    let search_rect = Rect::from_center_size(
        pos2(field_center, full_rect.center().y),
        vec2(search_w, h),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(search_rect), |ui| {
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            // A dialog can open without a click in the header (the update-available changelog does
            // it from the state sync), and its scrim owns the keyboard then: the field must not
            // keep collecting the typed query behind the scrim, and Escape belongs to the dialog.
            // The two header glyphs surrender the focus themselves; this covers the rest.
            if state.is_modal_open() {
                ui.ctx()
                    .memory_mut(|m| m.surrender_focus(widgets::header_search_id()));
            } else if state.search_overlay_open {
                // Escape closes the results panel first; the next press clears the field. The key
                // is consumed here so the same press can neither close the inspector nor reach
                // the edit.
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                    state.search_overlay_open = false;
                }
            } else if ui.memory(|m| m.has_focus(widgets::header_search_id()))
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                state.search_query.clear();
            }

            let response = widgets::header_search_box(
                ui,
                &mut state.search_query,
                loc.header_search_placeholder,
                search_w,
            );
            if state.search_query.trim().is_empty() {
                state.search_overlay_open = false;
            } else if response.changed() || response.gained_focus() || response.clicked() {
                state.search_overlay_open = true;
            }
        });
    });

    // 5. Right of the search: the analytics, settings and about dialog buttons, and the update
    // indicator while a release waits or downloads. They use the standard framed icon-button
    // chrome with a larger mark; opening a dialog also drops the search focus so typing cannot
    // land in the field hidden under the modal scrim.
    let glyphs_w = glyph_cluster_width(update_visible);
    let glyphs_rect = Rect::from_min_size(
        pos2(field_center + search_w * 0.5 + GLYPH_GAP, full_rect.top()),
        vec2(glyphs_w, h),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(glyphs_rect), |ui| {
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = GLYPH_GAP;
            let analytics = widgets::glyph_button_outlined(
                ui,
                Glyph::Analytics,
                GLYPH,
                GLYPH_ICON,
                loc.header_analytics_tip,
            );
            let settings = widgets::glyph_button_outlined(
                ui,
                Glyph::Settings,
                GLYPH,
                GLYPH_ICON,
                loc.header_settings_tip,
            );
            let about = widgets::glyph_button_outlined(
                ui,
                Glyph::About,
                GLYPH,
                GLYPH_ICON,
                loc.header_about_tip,
            );
            if analytics.clicked() {
                ui.ctx()
                    .memory_mut(|m| m.surrender_focus(widgets::header_search_id()));
                state.open_analytics_modal();
            }
            if settings.clicked() {
                ui.ctx()
                    .memory_mut(|m| m.surrender_focus(widgets::header_search_id()));
                state.open_settings_modal();
            }
            if about.clicked() {
                ui.ctx()
                    .memory_mut(|m| m.surrender_focus(widgets::header_search_id()));
                state.open_about_modal();
            }
            if update_visible {
                let (progress, tip) = if state.is_downloading_update {
                    let percent = (state.update_download_progress * 100.0).clamp(0.0, 100.0);
                    (
                        Some(state.update_download_progress),
                        loc.header_update_downloading
                            .replace("{}", &format!("{percent:.0}")),
                    )
                } else {
                    let version = state
                        .available_update
                        .as_ref()
                        .map(|info| info.version.as_str())
                        .unwrap_or_default();
                    (None, loc.header_update_available.replace("{}", version))
                };
                let update =
                    widgets::update_glyph_button(ui, GLYPH, GLYPH_ICON, progress, &tip);
                if update.clicked() {
                    ui.ctx()
                        .memory_mut(|m| m.surrender_focus(widgets::header_search_id()));
                    state.show_changelog_modal = true;
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The search field and its glyph cluster are centered on the window as one block, the field
    /// never reaches the brand or caption reservations, and the update slot narrows it before the
    /// cluster can collide.
    #[test]
    fn search_width_respects_the_center_slot() {
        for (window_w, update_visible) in [
            (1180.0, false),
            (1180.0, true),
            (1000.0, false),
            (1000.0, true),
            (880.0, false),
            (880.0, true),
        ] {
            let full = Rect::from_min_size(pos2(0.0, 0.0), vec2(window_w, 48.0));
            let center = search_center(full, update_visible);
            let field = search_width(full, update_visible, center);
            let glyphs = glyph_cluster_width(update_visible);
            let left = center - field * 0.5;
            let right = center + field * 0.5 + GLYPH_GAP + glyphs;

            assert!(
                ((left + right) * 0.5 - full.center().x).abs() < 0.5,
                "the search and its glyphs must be centered at {window_w}px: {left}..{right}"
            );
            assert!(
                left >= full.left() + BRAND_W - 0.5,
                "the field must stay clear of the brand block at {window_w}px: {left}"
            );
            assert!(
                right <= full.right() - CAPTION_W - CAPTION_GAP + 0.5,
                "the cluster must stay clear of the caption buttons at {window_w}px: {right}"
            );
            assert!(
                (SEARCH_MIN_W..=SEARCH_W).contains(&field),
                "the field width at {window_w}px is outside the band: {field}"
            );
        }

        // The full width fits comfortably at the default window size.
        let wide = Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 48.0));
        assert_eq!(
            search_width(wide, false, search_center(wide, false)),
            SEARCH_W
        );

        // A window just wide enough for the full field: the update slot must narrow it.
        let mid = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 48.0));
        let without = search_width(mid, false, search_center(mid, false));
        let with_update = search_width(mid, true, search_center(mid, true));
        assert!(
            with_update < without,
            "the update slot must narrow the field before it collides: {with_update} vs {without}"
        );
    }

    /// Typing into the focused header field opens the global results panel; Escape closes it
    /// first and clears the query only on the next press.
    #[test]
    fn typing_opens_the_results_and_escape_closes_then_clears() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::apply_theme(
            &ctx,
            synector_core::config::AppTheme::Dark,
            None,
        );
        let mut state = GuiState::new();

        let run = |ctx: &egui::Context,
                   state: &mut GuiState,
                   time: f64,
                   events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        pos2(0.0, 0.0),
                        vec2(1180.0, 48.0),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.ctx()
                        .memory_mut(|memory| memory.request_focus(widgets::header_search_id()));
                    ui.set_min_size(vec2(1180.0, 48.0));
                    render_header_bar(ui, state);
                },
            );
            output.textures_delta.clear();
        };

        run(&ctx, &mut state, 0.0, vec![]);
        run(
            &ctx,
            &mut state,
            0.1,
            vec![egui::Event::Text("macro".to_string())],
        );
        assert_eq!(state.search_query, "macro");
        assert!(state.search_overlay_open, "typing must open the results panel");

        run(
            &ctx,
            &mut state,
            0.2,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(!state.search_overlay_open, "Escape closes the results first");
        assert_eq!(state.search_query, "macro", "the query survives the first Escape");

        run(
            &ctx,
            &mut state,
            0.3,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(state.search_query.is_empty(), "the second Escape clears the field");
    }

    #[test]
    fn header_paints_the_rules_search_and_no_tab_labels() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::apply_theme(
            &ctx,
            synector_core::config::AppTheme::Dark,
            None,
        );
        let mut state = GuiState::new();
        let loc = synector_core::i18n::get(synector_core::i18n::Language::English);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 48.0))),
                ..Default::default()
            },
            |ui| {
                ui.set_min_size(vec2(1180.0, 48.0));
                render_header_bar(ui, &mut state);
            },
        );
        output.textures_delta.clear();

        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect_text(&clipped.shape, &mut texts);
        }
        let hint = loc.header_search_placeholder.to_uppercase();
        assert!(
            texts.iter().any(|text| text == &hint),
            "the header must paint the rules search hint: {texts:?}"
        );
        for tab in ["RULES", "ANALYTICS", "SETTINGS"] {
            assert!(
                !texts.iter().any(|text| text == tab),
                "the {tab} tab label must no longer exist: {texts:?}"
            );
        }
    }

    /// While a download runs the update indicator replaces its icon with the percentage, and the
    /// same slot opens the release notes in both states.
    #[test]
    fn the_update_indicator_shows_the_download_percentage() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::apply_theme(&ctx, synector_core::config::AppTheme::Dark, None);
        let mut state = GuiState::new();
        state.available_update = Some(synector_core::ipc::ReleaseInfo {
            version: "1.5.0".into(),
            tag_name: "v1.5.0".into(),
            name: "v1.5.0".into(),
            body: String::new(),
            html_url: String::new(),
            portable: None,
            installer: None,
        });
        state.is_downloading_update = true;
        state.update_download_progress = 0.42;

        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 48.0))),
                ..Default::default()
            },
            |ui| {
                ui.set_min_size(vec2(1180.0, 48.0));
                render_header_bar(ui, &mut state);
            },
        );
        output.textures_delta.clear();

        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect_text(&clipped.shape, &mut texts);
        }
        assert!(
            texts.iter().any(|text| text == "42%"),
            "the indicator must paint the download percentage: {texts:?}"
        );
    }

    fn collect_text(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_string()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect_text(shape, out)),
            _ => {}
        }
    }
}
