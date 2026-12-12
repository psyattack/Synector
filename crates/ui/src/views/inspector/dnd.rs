//! Index-based drag-and-drop engine pieces shared by the action pipelines.

use super::*;
use crate::components::dnd;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DndDragSession {
    pub(crate) source_idx: usize,
    pub(crate) target_idx: usize,
    pub(crate) card_width: f32,
}

/// Action to render as the floating drag preview.
///
/// `source_idx` was captured in an earlier frame; an undo/redo can replace the draft with a
/// shorter snapshot while the session is still alive, so the index is resolved with `get`.
/// A session that no longer fits is dropped instead of panicking on the stale index.
pub(crate) fn dnd_preview_action<'a>(
    actions: &'a [Action],
    session: &mut Option<DndDragSession>,
) -> Option<&'a Action> {
    let source_idx = session.as_ref()?.source_idx;
    let action = actions.get(source_idx);
    if action.is_none() {
        *session = None;
    }
    action
}

/// Inspector pipeline drop line: 22 px, 0.18 s, rail inset 24/8 and a haloed 12 px bead. The
/// corner follows the metrics, so the line reads as a capsule instead of a rectangle.
fn drop_line_style(t: &Tokens) -> dnd::DropLineStyle {
    dnd::DropLineStyle {
        height: 22.0,
        anim_secs: 0.18,
        corner: t.chip_corner(),
        fill_alpha: 0.08,
        line_width: 1.8,
        line_left: 24.0,
        line_right: 8.0,
        bead: Some(dnd::DropBead {
            left: 12.0,
            radius: 3.5,
            halo_radius: Some(5.5),
        }),
    }
}

/// Floating preview chrome: an elevated card with a 1.5 px accent stroke.
fn preview_style(t: &Tokens) -> dnd::FloatingPreviewStyle {
    dnd::FloatingPreviewStyle {
        corner: t.inset_corner(),
        stroke_width: 1.5,
        shadow: true,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_drop_slot(
    ui: &mut Ui,
    _loc: &synector_core::i18n::Strings,
    slot_idx: usize,
    active_dst: Option<usize>,
    active_src: Option<usize>,
    pipeline_id: &str,
    prefix: &str,
    t: &Tokens,
) {
    let is_targeted = if let (Some(dst), Some(src)) = (active_dst, active_src) {
        dst == slot_idx && slot_idx != src && slot_idx != src + 1
    } else {
        false
    };

    let anim_id = ui.scope_id().with(("slot_anim", pipeline_id, slot_idx));
    let Some((rect, anim)) = dnd::drop_line(ui, anim_id, is_targeted, &drop_line_style(t), t) else {
        return;
    };

    // Step number label at the right of the drop line
    let step_num = if let Some(src) = active_src {
        if slot_idx > src {
            slot_idx
        } else {
            slot_idx + 1
        }
    } else {
        slot_idx + 1
    };
    let label = format!("{} {:02}", prefix, step_num);
    let text_color = t.accent_ink.gamma_multiply(anim);
    let galley = widgets::caps(ui, &label, 9.0, theme::mono_bold(), 1.0, text_color);
    let text_pos = pos2(rect.right() - galley.size().x - 12.0, rect.center().y - galley.size().y * 0.5);
    ui.painter().galley_with_override_text_color(text_pos, galley, text_color);
}

/// Unlabelled drop line of the trigger and pre-condition lists: those cards carry no visible index
/// of their own, so the slot paints only the animated line and bead.
pub(crate) fn render_plain_drop_slot(
    ui: &mut Ui,
    list_id: &str,
    slot_idx: usize,
    active_dst: Option<usize>,
    active_src: Option<usize>,
    t: &Tokens,
) {
    let is_targeted = if let (Some(dst), Some(src)) = (active_dst, active_src) {
        dst == slot_idx && slot_idx != src && slot_idx != src + 1
    } else {
        false
    };

    let anim_id = ui.scope_id().with(("slot_anim", list_id, slot_idx));
    dnd::drop_line(ui, anim_id, is_targeted, &drop_line_style(t), t);
}

/// One card painted inside a reorderable list: where it landed this frame and whether its grip
/// started a drag.
pub(crate) struct DragCardOutcome {
    pub(crate) card_rect: Rect,
    pub(crate) drag_started: bool,
}

/// Content of the floating preview card of a reorderable list.
pub(crate) struct DragPreviewText {
    pub(crate) glyph: &'static str,
    pub(crate) ink: Color32,
    pub(crate) title: String,
    pub(crate) detail: String,
}

/// Renders one vertically reorderable card list with the pipeline's drag gesture: an animated drop
/// slot before every card plus one after the last, wheel and edge auto-scrolling while a card is
/// held, the floating preview and the reorder committed when the pointer is released.
///
/// `render_between` runs above every card after the first (the pre-condition operator row),
/// `render_preview` describes the dragged card and the return value is the committed
/// `(source, drop slot)` pair. The caller applies it — and takes its undo snapshot — after the
/// closure borrows have ended, so the list itself never reorders behind the caller's back.
pub(crate) fn render_drag_card_list<T>(
    ui: &mut Ui,
    items: &mut [T],
    list_id: &str,
    t: &Tokens,
    mut render_between: impl FnMut(&mut Ui, &mut T),
    mut render_card: impl FnMut(&mut Ui, &mut T, usize, bool) -> DragCardOutcome,
    mut render_preview: impl FnMut(&T) -> DragPreviewText,
) -> Option<(usize, usize)> {
    let dnd_id = ui.scope_id().with(("drag_card_list", list_id));
    let mut session: Option<DndDragSession> = ui.data_mut(|d| d.get_temp(dnd_id));

    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        session = None;
        ui.data_mut(|d| d.remove_temp::<DndDragSession>(dnd_id));
    }

    let pointer_released = ui.input(|i| i.pointer.any_released());
    let pointer_pos = ui.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));

    if session.is_some() {
        dnd::wheel_scroll(ui);
        if let Some(pointer) = pointer_pos {
            let viewport = ui.clip_rect();
            if pointer.x >= viewport.left() - 60.0 && pointer.x <= viewport.right() + 60.0 {
                dnd::edge_autoscroll(ui, pointer, 90.0);
            }
        }
    }

    let active_src = session.as_ref().map(|s| s.source_idx);
    let active_dst = session.as_ref().map(|s| s.target_idx);
    let total = items.len();
    let mut centers = Vec::with_capacity(total);
    let mut drag_started_idx = None;
    let mut committed = None;

    for (index, item) in items.iter_mut().enumerate() {
        if index > 0 {
            render_between(ui, item);
        }
        render_plain_drop_slot(ui, list_id, index, active_dst, active_src, t);

        let outcome = render_card(ui, item, index, active_src == Some(index));
        centers.push(outcome.card_rect.center().y);
        if outcome.drag_started {
            drag_started_idx = Some(index);
        }
    }

    if total > 0 {
        render_plain_drop_slot(ui, list_id, total, active_dst, active_src, t);
    }

    // Resolve the target slot from this frame's card centres; the slot painted above was the one
    // resolved on the previous frame, exactly like the action pipeline.
    if let (Some(session), Some(pointer)) = (&mut session, pointer_pos) {
        if !centers.is_empty() {
            session.target_idx = dnd::slot_from_pointer(&centers, pointer.y);
        }
    }

    if pointer_released {
        if let Some(session) = session.take() {
            let src = session.source_idx;
            let dst = session.target_idx;
            // The reorder itself is applied by the caller; report a real move only.
            if src < total && dst <= total && (dst < src || dst > src + 1) {
                committed = Some((src, dst));
            }
            ui.data_mut(|d| d.remove_temp::<DndDragSession>(dnd_id));
        }
    }

    if let Some(src) = drag_started_idx {
        session = Some(DndDragSession {
            source_idx: src,
            target_idx: src,
            card_width: ui.available_width(),
        });
    }

    if let Some(session) = session {
        ui.data_mut(|d| d.insert_temp(dnd_id, session));
        ui.ctx().request_repaint();
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);

        if let (Some(pointer), Some(source)) = (pointer_pos, items.get(session.source_idx)) {
            render_card_drag_preview(
                ui,
                list_id,
                pointer,
                session.card_width,
                render_preview(source),
                t,
            );
        }
    } else {
        ui.data_mut(|d| d.remove_temp::<DndDragSession>(dnd_id));
    }

    committed
}

/// Floating preview of a dragged card from a reorderable list: the accent stripe, the grip dots,
/// the type glyph and name and one summary line of the entry.
fn render_card_drag_preview(
    ui: &Ui,
    list_id: &str,
    pointer: Pos2,
    card_width: f32,
    text: DragPreviewText,
    t: &Tokens,
) {
    let card_w = card_width.clamp(280.0, 520.0);
    let card_h = 56.0;
    let preview_pos = pos2(pointer.x - card_w * 0.5, pointer.y - card_h * 0.5);
    let preview_rect = Rect::from_min_size(preview_pos, vec2(card_w, card_h));
    let text_w = (preview_rect.width() - 38.0).max(0.0);

    dnd::floating_preview(
        ui,
        Id::unique(("card_drag_preview", list_id)),
        preview_rect,
        &preview_style(t),
        t,
        |painter| {
            painter.hline(
                preview_rect.x_range(),
                preview_rect.top() + 1.0,
                Stroke::new(2.0, t.accent_ink),
            );

            let grip_m = pos2(preview_rect.left() + 14.0, preview_rect.center().y);
            for x in [-2.8, 2.8] {
                for y in [-4.0, 0.0, 4.0] {
                    painter.circle_filled(grip_m + vec2(x, y), 1.2, t.accent_ink);
                }
            }

            let mut title_job = egui::text::LayoutJob::default();
            title_job.wrap.max_width = text_w;
            title_job.wrap.max_rows = 1;
            title_job.wrap.break_anywhere = true;
            title_job.append(
                text.glyph,
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::new(14.0, theme::phosphor()),
                    color: text.ink,
                    ..Default::default()
                },
            );
            title_job.append(
                "  ",
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::new(11.0, theme::mono_bold()),
                    color: text.ink,
                    ..Default::default()
                },
            );
            title_job.append(
                &text.title.to_uppercase(),
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::new(11.0, theme::mono_bold()),
                    color: text.ink,
                    extra_letter_spacing: 1.0,
                    ..Default::default()
                },
            );
            let title_galley = ui.painter().layout_job(title_job);
            painter.galley(
                pos2(preview_rect.left() + 26.0, preview_rect.top() + 8.0),
                title_galley,
                text.ink,
            );

            let mut detail_job = egui::text::LayoutJob::default();
            detail_job.wrap.max_width = text_w;
            detail_job.wrap.max_rows = 1;
            detail_job.wrap.break_anywhere = true;
            detail_job.append(
                &text.detail,
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::new(11.0, theme::mono()),
                    color: t.muted,
                    ..Default::default()
                },
            );
            let detail_galley = ui.painter().layout_job(detail_job);
            painter.galley(
                pos2(preview_rect.left() + 26.0, preview_rect.top() + 32.0),
                detail_galley,
                t.muted,
            );
        },
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_floating_drag_preview(
    ui: &Ui,
    loc: &synector_core::i18n::Strings,
    action: &Action,
    session: DndDragSession,
    pointer_pos: Option<Pos2>,
    prefix: &str,
    pipeline_id: &str,
    t: &Tokens,
) {
    let Some(pointer) = pointer_pos else { return };

    let card_w = session.card_width.clamp(280.0, 520.0);
    let card_h = 56.0;
    let preview_pos = pos2(
        pointer.x - card_w * 0.5,
        pointer.y - card_h * 0.5,
    );
    let preview_rect = Rect::from_min_size(preview_pos, vec2(card_w, card_h));

    dnd::floating_preview(
        ui,
        Id::unique(("dnd_float_preview", pipeline_id)),
        preview_rect,
        &preview_style(t),
        t,
        |painter| {
            // Top accent stripe
            painter.hline(preview_rect.x_range(), preview_rect.top() + 1.0, Stroke::new(2.0, t.accent_ink));

            // Grip dots on the left of floating card
            let grip_m = pos2(preview_rect.left() + 14.0, preview_rect.center().y);
            for x in [-2.8, 2.8] {
                for y in [-4.0, 0.0, 4.0] {
                    painter.circle_filled(grip_m + vec2(x, y), 1.2, t.accent_ink);
                }
            }

            // Step indicator: "STEP 01"
            let step_txt = format!("{} {:02}", prefix, session.source_idx + 1);
            let step_galley = widgets::caps(ui, &step_txt, 11.0, theme::mono_bold(), 1.0, t.accent_ink);
            let step_w = step_galley.size().x;
            painter.galley_with_override_text_color(
                pos2(preview_rect.left() + 26.0, preview_rect.top() + 8.0),
                step_galley,
                t.accent_ink,
            );

            // Type badge
            let type_badge = action_type_badge(action, loc);
            let badge_galley = widgets::caps(ui, type_badge, 10.0, theme::mono(), 1.0, t.ink_strong);
            let badge_rect = Rect::from_min_size(
                pos2(preview_rect.left() + 26.0 + step_w + 8.0, preview_rect.top() + 7.0),
                vec2(badge_galley.size().x + 10.0, 18.0),
            );
            painter.rect_filled(badge_rect, CornerRadius::ZERO, t.sunken);
            painter.rect_stroke(badge_rect, CornerRadius::ZERO, t.hairline(), egui::StrokeKind::Inside);
            painter.galley_with_override_text_color(
                badge_rect.center() - badge_galley.size() * 0.5,
                badge_galley,
                t.ink_strong,
            );

            // Live destination indicator on far right: "➜ STEP 02"
            let dest_num = if session.target_idx > session.source_idx {
                session.target_idx
            } else {
                session.target_idx + 1
            };
            let dest_txt = format!("➜ {} {:02}", prefix, dest_num);
            let dest_galley = widgets::caps(ui, &dest_txt, 10.0, theme::mono_bold(), 1.0, t.accent_ink);
            painter.galley_with_override_text_color(
                pos2(preview_rect.right() - dest_galley.size().x - 12.0, preview_rect.top() + 9.0),
                dest_galley,
                t.accent_ink,
            );

            // Action summary line
            let summary = action_summary_preview(action, loc);
            let summary_galley = ui.painter().layout_no_wrap(
                summary,
                egui::FontId::new(11.0, theme::mono()),
                t.muted,
            );
            painter.galley_with_override_text_color(
                pos2(preview_rect.left() + 26.0, preview_rect.top() + 32.0),
                summary_galley,
                t.muted,
            );
        },
    );
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_drag_preview_drops_a_stale_source_index() {
        let actions = vec![
            Action::Notification { title: "a".into(), message: String::new() },
            Action::Notification { title: "b".into(), message: String::new() },
        ];

        // An undo can replace the draft with a shorter snapshot while the drag session is
        // still alive in egui's temporary data. The stale index must drop the session, not
        // index past the end of the vector.
        let mut stale = Some(DndDragSession { source_idx: 5, target_idx: 5, card_width: 300.0 });
        assert!(dnd_preview_action(&actions, &mut stale).is_none());
        assert!(stale.is_none(), "the stale session is dropped");

        let mut valid = Some(DndDragSession { source_idx: 1, target_idx: 0, card_width: 300.0 });
        assert!(dnd_preview_action(&actions, &mut valid).is_some());
        assert!(valid.is_some(), "a fitting session survives");
    }
}
