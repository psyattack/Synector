//! Shared card of selectable rows used by the share and manage dialogs.
//!
//! One section is a sunken card with a header strip — glyph, mono heading, `selected/total`
//! counter and the select-all/clear actions — followed by hairline-separated rows. A row is the
//! whole clickable line: a drawn selection box, a leading glyph tile (or an inline rule icon), a
//! name and a metadata line, with an optional state badge at the end. The two dialogs share this
//! composition so a rule reads the same wherever it is picked for export or deletion.

use std::collections::BTreeSet;

use egui::{
    pos2, vec2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, TextFormat, Ui,
};

use crate::components::widgets::{self, Kind};
use crate::theme::{self, Tokens};

/// Height of one selectable row: a name line, a metadata line and the gap between rows.
const ROW_H: f32 = 44.0;
/// Height of the card's header strip.
const HEADER_H: f32 = 40.0;
/// Inset of the row hover fill from the card edges; the card corners stay clean.
const ROW_INSET: f32 = 6.0;
/// Size of the leading glyph tile.
const TILE: f32 = 26.0;
/// Size of the selection indicator.
const BOX: f32 = 16.0;
/// Height of the hairline under the card header.
const HEADER_RULE: f32 = 1.0;
/// Height of the empty-state row.
const EMPTY_ROW: f32 = 46.0;

/// Height of a card holding `rows` rows. Two cards placed side by side pass the taller value
/// back as [`SelectionCard::min_height`], so their bottom edges always meet.
pub(crate) fn card_height(rows: usize) -> f32 {
    let body = if rows == 0 {
        EMPTY_ROW
    } else {
        rows as f32 * ROW_H + 5.0
    };
    HEADER_H + HEADER_RULE + body
}

/// One row of a [`SelectionCard`].
pub(crate) struct SelectRow<'a> {
    /// Stable id toggled in the selection set.
    pub id: &'a str,
    pub name: &'a str,
    /// Secondary line under the name, already formatted from the catalog counts.
    pub detail: String,
    /// Phosphor glyph of the leading tile; ignored when `icon` is set.
    pub glyph: &'a str,
    /// Inline rule icon: its texture and source size, drawn in place of the glyph.
    pub icon: Option<(egui::TextureId, egui::Vec2)>,
    /// A dormant entry (a disabled rule) reads quieter and carries its state badge.
    pub dormant: bool,
    /// Optional badge at the end of the row, e.g. the localized `DISABLED`.
    pub badge: Option<&'a str>,
}

/// One section of selectable rows.
pub(crate) struct SelectionCard<'a> {
    /// Phosphor glyph in the header.
    pub glyph: &'a str,
    pub heading: &'a str,
    /// Shown instead of the rows when the list is empty.
    pub empty: &'a str,
    pub rows: &'a [SelectRow<'a>],
    pub select_all: &'a str,
    pub clear: &'a str,
    /// Stretches the card to this height when the rows are shorter than it, so two columns can
    /// share one bottom edge; `None` lets the card follow its content.
    pub min_height: Option<f32>,
}

/// Renders the card and applies every click straight to `selected`.
pub(crate) fn selection_card(
    ui: &mut Ui,
    card: &SelectionCard<'_>,
    selected: &mut BTreeSet<String>,
) {
    let t = Tokens::get(ui.ctx());
    let width = ui.available_width();
    theme::well(&t)
        .inner_margin(egui::Margin::same(0))
        .show(ui, |ui| {
            ui.set_width(width);
            if let Some(height) = card.min_height {
                ui.set_min_height(height.max(0.0));
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            render_header(ui, card, selected, &t, width);
            widgets::hrule(ui);
            if card.rows.is_empty() {
                ui.allocate_ui_with_layout(
                    vec2(width, EMPTY_ROW),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.add_space(14.0);
                        widgets::hud(ui, card.empty, t.faint);
                    },
                );
            } else {
                for row in card.rows {
                    render_row(ui, row, selected, &t, width);
                }
                ui.add_space(5.0);
            }
        });
}

fn render_header(
    ui: &mut Ui,
    card: &SelectionCard<'_>,
    selected: &mut BTreeSet<String>,
    t: &Tokens,
    width: f32,
) {
    let total = card.rows.len();
    let chosen = card
        .rows
        .iter()
        .filter(|row| selected.contains(row.id))
        .count();
    ui.allocate_ui_with_layout(
        vec2(width, HEADER_H),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(card.glyph)
                    .font(FontId::new(13.0, theme::phosphor()))
                    .color(if total > 0 { t.accent_ink } else { t.faint }),
            );
            ui.add_space(7.0);
            widgets::hud(ui, card.heading, t.ink);
            // A narrow card (the two library lists side by side) cannot hold the counter and
            // both actions; the actions matter more than the count there.
            if width >= 320.0 {
                ui.add_space(8.0);
                widgets::hud(ui, &format!("{chosen}/{total}"), t.faint);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // The two actions are one control pair: a tighter gap than the header rhythm.
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_space(10.0);
                ui.add_enabled_ui(total > 0, |ui| {
                    if widgets::compact_button(ui, card.clear, Kind::Secondary, 22.0).clicked() {
                        selected.clear();
                    }
                    if widgets::compact_button(ui, card.select_all, Kind::Secondary, 22.0)
                        .clicked()
                    {
                        selected.extend(card.rows.iter().map(|row| row.id.to_string()));
                    }
                });
            });
        },
    );
}

fn render_row(
    ui: &mut Ui,
    row: &SelectRow<'_>,
    selected: &mut BTreeSet<String>,
    t: &Tokens,
    width: f32,
) {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, ROW_H), Sense::click());
    let hovered = resp.hovered();
    let on = selected.contains(row.id);
    let p = ui.painter();

    if hovered {
        p.rect_filled(rect.shrink2(vec2(ROW_INSET, 2.0)), t.inset_corner(), t.hover_fill());
    }

    let centre_y = rect.center().y;
    let box_rect = Rect::from_center_size(
        pos2(rect.left() + 12.0 + BOX * 0.5, centre_y),
        vec2(BOX, BOX),
    );
    paint_selection_box(p, box_rect, on, hovered, t);

    let tile_rect = Rect::from_center_size(
        pos2(box_rect.right() + 10.0 + TILE * 0.5, centre_y),
        vec2(TILE, TILE),
    );
    p.rect_filled(tile_rect, t.chip_corner(), t.bg);
    p.rect_stroke(tile_rect, t.chip_corner(), t.hairline(), egui::StrokeKind::Inside);
    match row.icon {
        Some((texture, size)) => {
            let max_dim = size.x.max(size.y).max(1.0);
            let scale = 18.0 / max_dim;
            let image_rect = Rect::from_center_size(
                tile_rect.center(),
                vec2((size.x * scale).max(1.0), (size.y * scale).max(1.0)),
            );
            p.image(
                texture,
                image_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            p.text(
                tile_rect.center(),
                egui::Align2::CENTER_CENTER,
                row.glyph,
                FontId::new(13.0, theme::phosphor()),
                if on {
                    t.accent_ink
                } else if row.dormant {
                    t.faint
                } else {
                    t.muted
                },
            );
        }
    }

    let badge = row
        .badge
        .map(|text| widgets::caps(ui, text, 9.0, theme::mono(), 0.9, t.warn));
    let badge_w = badge
        .as_ref()
        .map_or(0.0, |galley| galley.size().x + 12.0);
    let text_left = tile_rect.right() + 10.0;
    let text_right = (rect.right() - 12.0 - badge_w - if badge_w > 0.0 { 8.0 } else { 0.0 })
        .max(text_left + 24.0);
    let text_w = text_right - text_left;

    let title_color = if row.dormant { t.muted } else { t.ink_strong };
    let title = truncated(
        ui,
        row.name,
        FontId::new(12.5, theme::medium()),
        title_color,
        text_w,
    );
    let title_y = centre_y - title.size().y - 0.5;
    p.galley(pos2(text_left, title_y), title.clone(), title_color);

    if !row.detail.is_empty() {
        let detail = truncated(
            ui,
            &row.detail,
            FontId::new(10.0, theme::mono()),
            t.faint,
            text_w,
        );
        p.galley(pos2(text_left, centre_y + 1.5), detail, t.faint);
    }

    if let Some(galley) = badge {
        let badge_rect = Rect::from_center_size(
            pos2(rect.right() - 12.0 - badge_w * 0.5, centre_y),
            vec2(badge_w, 18.0),
        );
        p.rect(
            badge_rect,
            t.chip_corner(),
            t.raised(),
            t.hairline(),
            egui::StrokeKind::Inside,
        );
        widgets::paint_centred(ui, badge_rect, galley, t.warn);
    }

    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, on, true, row.name));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let resp = if title.elided {
        resp.on_hover_text(row.name)
    } else {
        resp
    };
    if resp.clicked() {
        if on {
            selected.remove(row.id);
        } else {
            selected.insert(row.id.to_string());
        }
    }
}

/// The square selection indicator: an outlined box at rest, the accent block with a check when
/// selected. The corner is half the chip radius, a property of this mark rather than chrome.
fn paint_selection_box(
    p: &egui::Painter,
    rect: Rect,
    on: bool,
    hovered: bool,
    t: &Tokens,
) {
    let corner = CornerRadius::same(t.metrics().chip_radius / 2);
    if on {
        p.rect_filled(rect, corner, t.accent);
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            egui_phosphor::regular::CHECK,
            FontId::new(10.0, theme::phosphor()),
            Color32::WHITE,
        );
    } else {
        let stroke = if hovered {
            Stroke::new(t.metrics().hairline_w, t.ink)
        } else {
            Stroke::new(t.metrics().hairline_w, t.line_strong)
        };
        p.rect_stroke(rect, corner, stroke, egui::StrokeKind::Inside);
    }
}

/// One-line galley truncated at `width`; the caller reads `elided` to decide on a tooltip.
fn truncated(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let format = TextFormat {
        font_id: font,
        color,
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), format);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(8.0));
    ui.painter().layout_job(job)
}
