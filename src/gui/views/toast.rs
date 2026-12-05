//! The toast stack above the footer: short confirmations and failures from every view.
//!
//! The material is deliberately monochrome and palette-independent — the same black glass with
//! white text reads over any page in both themes, so these are not `Tokens` colour roles. Only
//! the geometry follows the skin: the corner radius is the skin's popup radius, which keeps the
//! classic generation square and gives the modern one its rounded pill.
//!
//! The stack is laid out here, not by egui: a fixed-position `Area` whose card rects are computed
//! from the current messages, with the newest card anchored to the window bottom. That keeps the
//! stack still when a toast leaves (the older cards hang above the newest one, so removing one never
//! moves the rest) and lets the collapsed cards overlap slightly. Hovering the stack spreads it to
//! full spacing.

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{
    Color32, CornerRadius, FontId, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, vec2,
};

use crate::gui::state::GuiState;
use crate::gui::theme::{self, Tokens};

/// How far a toast travels up while it appears.
const TOAST_RISE: f32 = 14.0;
/// Vertical gap between spread toasts.
const TOAST_GAP: f32 = 8.0;
/// How much a collapsed card overlaps the one below it: small enough that every message stays
/// readable at rest, big enough to read as a stack.
const TOAST_OVERLAP: f32 = 8.0;
/// The widest a toast may get: longer messages wrap instead of running past the window edge.
const TOAST_MAX_W: f32 = 560.0;
/// Distance from the window bottom: the footer plus a breathing gap.
const TOAST_BOTTOM_GAP: f32 = 24.0;
/// Horizontal breathing room on each side, so the stack never spans the whole window.
const TOAST_SIDE_MARGIN: f32 = 24.0;
const PAD_X: f32 = 24.0;
const PAD_Y: f32 = 10.0;
/// The toast's monochrome glass, in both themes: the fill, the resting outline, the outline under
/// the pointer and the text.
const FILL_ALPHA: u8 = 240;
const STROKE_ALPHA: u8 = 120;
const STROKE_HOVER_ALPHA: u8 = 200;
const TEXT_ALPHA: u8 = 255;

/// One toast prepared for this frame: its laid-out text, card size and reveal.
struct Card {
    id: u64,
    galley: Arc<egui::Galley>,
    size: Vec2,
    progress: f32,
}

fn hovered_id() -> Id {
    Id::unique("app-toast-hovered")
}

fn spread_id() -> Id {
    Id::unique("app-toast-spread")
}

/// Draws the toast stack and feeds the hover, the click and the countdown back into [`GuiState`].
pub(crate) fn render_toasts(ctx: &egui::Context, state: &mut GuiState, t: &Tokens) {
    let now = Instant::now();
    // The reveal and the exit both use the skin's duration, collapsed to zero when Windows asks
    // for no animations: then a toast appears and leaves instantly.
    let motion = theme::motion::duration(t.metrics().motion.toast);
    state.toasts.remove_finished(now, Duration::from_secs_f32(motion));
    if state.toasts.is_empty() {
        ctx.data_mut(|data| data.insert_temp(hovered_id(), false));
        return;
    }
    // The stack owns a countdown and a transition, so every frame it is visible needs a repaint.
    ctx.request_repaint();

    let loc = state.loc();
    let content = ctx.content_rect();
    let max_w = TOAST_MAX_W.min((content.width() - 2.0 * TOAST_SIDE_MARGIN).max(160.0));
    let max_text_w = (max_w - 2.0 * PAD_X).max(60.0);

    // The hover target comes from the previous frame, so the spread never chases a rectangle that
    // is moving under the pointer; the stack only grows upward, which keeps the pointer inside.
    let was_hovered = ctx.data(|data| data.get_temp::<bool>(hovered_id()).unwrap_or(false));
    let spread = theme::motion::animate_bool(ctx, spread_id(), was_hovered, t.metrics().motion.base);

    let cards: Vec<Card> = state
        .toasts
        .visible()
        .iter()
        .map(|toast| {
            let galley = toast_galley(ctx, toast.message(), max_text_w);
            Card {
                id: toast.id(),
                size: vec2(galley.size().x + 2.0 * PAD_X, galley.size().y + 2.0 * PAD_Y),
                progress: toast_progress(
                    toast.elapsed(now).as_secs_f32(),
                    toast.hide_elapsed(now).map(|elapsed| elapsed.as_secs_f32()),
                    motion,
                ),
                galley,
            }
        })
        .collect();

    let sizes: Vec<Vec2> = cards.iter().map(|card| card.size).collect();
    let bottom = content.bottom() - t.metrics().footer_h - TOAST_BOTTOM_GAP;
    let rects = stack_rects(&sizes, content.center().x, bottom, spread);
    let stack_rect = rects
        .iter()
        .copied()
        .fold(Rect::NOTHING, |union, rect| union.union(rect));

    let mut clicked = None;
    let mut card_hovered = false;
    egui::Area::new(Id::unique("app-toasts"))
        .order(Order::Tooltip)
        .fixed_pos(stack_rect.min)
        // The reveal below is the toast's own animation; the area's generic fade would double it.
        .fade_in(false)
        .show(ctx, |ui| {
            // Reserve the stack's own rectangle so the area has a body; the cards are painted and
            // hit-tested at their computed screen rects.
            let _ = ui.allocate_exact_size(stack_rect.size(), Sense::hover());
            for (index, card) in cards.iter().enumerate() {
                let visual = rects[index].translate(vec2(
                    0.0,
                    (1.0 - card.progress.clamp(0.0, 1.0)) * TOAST_RISE,
                ));
                let response = ui
                    .interact(visual, Id::unique(("app-toast", card.id)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, loc.toast_dismiss)
                });
                let hovered = response.hovered();
                paint_card(ui, t, visual, &card.galley, card.progress, hovered);
                card_hovered |= hovered;
                if response.clicked() {
                    clicked = Some(card.id);
                }
            }
        });

    // The pointer on the stack holds it open: the gaps between spread cards count as the stack,
    // and a card counts too while it is still rising out of its final slot.
    let hovering =
        card_hovered || ctx.pointer_hover_pos().is_some_and(|pos| stack_rect.contains(pos));
    ctx.data_mut(|data| data.insert_temp(hovered_id(), hovering));

    if hovering {
        let dt = ctx.input(|input| input.stable_dt).min(0.1);
        state.toasts.pause(Duration::from_secs_f32(dt));
    }
    if let Some(id) = clicked {
        // A click and the auto-hide play the same exit, so a dismissed toast never blinks out.
        state.toasts.begin_hide(id, now);
    }
    state.toasts.expire(now, hovering || clicked.is_some());
}

/// Vertical layout of the stack, in its own order (oldest first): the newest toast sits on
/// `bottom` and every older one hangs above it, lifted by `height - TOAST_OVERLAP` while the stack
/// is collapsed and by `height + TOAST_GAP` once it is fully spread.
fn stack_rects(sizes: &[Vec2], center_x: f32, bottom: f32, spread: f32) -> Vec<Rect> {
    if sizes.is_empty() {
        return Vec::new();
    }
    let spread = spread.clamp(0.0, 1.0);
    let mut rects = vec![Rect::NOTHING; sizes.len()];
    let last = sizes.len() - 1;
    let mut top = bottom - sizes[last].y;
    rects[last] = centered_rect(top, center_x, sizes[last]);
    for index in (0..last).rev() {
        // Collapsed the older card's bottom hides behind the newer one; spread it keeps a gap.
        let step = sizes[index].y - TOAST_OVERLAP + (TOAST_OVERLAP + TOAST_GAP) * spread;
        top -= step;
        rects[index] = centered_rect(top, center_x, sizes[index]);
    }
    rects
}

fn centered_rect(top: f32, center_x: f32, size: Vec2) -> Rect {
    Rect::from_min_size(Pos2::new(center_x - size.x / 2.0, top), size)
}

/// Reveal of one toast, from 0 to 1 and back: the entrance and the exit share one curve, so a
/// toast dismissed mid-rise does not jump.
fn toast_progress(elapsed: f32, hide_elapsed: Option<f32>, duration: f32) -> f32 {
    let duration = duration.max(0.0);
    let shown = if duration <= 0.0 {
        1.0
    } else {
        egui::emath::easing::cubic_out((elapsed / duration).clamp(0.0, 1.0))
    };
    match hide_elapsed {
        Some(hidden) if duration > 0.0 => {
            shown * (1.0 - egui::emath::easing::cubic_out((hidden / duration).clamp(0.0, 1.0)))
        }
        Some(_) => 0.0,
        None => shown,
    }
}

/// Paints one toast card at `rect`: the glass, its elevation and the message.
fn paint_card(
    ui: &Ui,
    t: &Tokens,
    rect: Rect,
    galley: &Arc<egui::Galley>,
    progress: f32,
    hovered: bool,
) {
    let alpha = progress.clamp(0.0, 1.0);
    let outline = if hovered {
        STROKE_HOVER_ALPHA
    } else {
        STROKE_ALPHA
    };
    let corner = CornerRadius::same(t.metrics().popup_radius);
    let fill = Color32::from_black_alpha(scale_alpha(alpha, FILL_ALPHA));
    let stroke = Stroke::new(1.0, Color32::from_white_alpha(scale_alpha(alpha, outline)));
    let text_color = Color32::from_white_alpha(scale_alpha(alpha, TEXT_ALPHA));

    let mut shadow = theme::shadow(t);
    shadow.color = shadow.color.gamma_multiply(alpha);
    let painter = ui.painter();
    painter.add(shadow.as_shape(rect, corner));
    painter.rect(rect, corner, fill, stroke, StrokeKind::Inside);
    painter.galley_with_override_text_color(
        rect.center() - galley.size() / 2.0,
        galley.clone(),
        text_color,
    );
}

/// The toast's text: the precision mono caps the rest of the chrome uses, wrapped at the card's
/// width so a long error never leaves the window. Breaking inside a word is allowed because a
/// path or an URL with no spaces must wrap too.
fn toast_galley(ctx: &egui::Context, message: &str, max_text_w: f32) -> Arc<egui::Galley> {
    let format = egui::TextFormat {
        font_id: FontId::new(theme::HUD_SIZE, theme::mono_bold()),
        color: Color32::WHITE,
        extra_letter_spacing: theme::HUD_SPACING,
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::single_section(message.to_uppercase(), format);
    job.wrap.max_width = max_text_w;
    job.wrap.break_anywhere = true;
    ctx.fonts_mut(|fonts| fonts.layout_job(job))
}

fn scale_alpha(alpha: f32, base: u8) -> u8 {
    (alpha.clamp(0.0, 1.0) * f32::from(base)).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppTheme, UiSkin};
    use crate::gui::theme::{apply_theme, install_fonts};

    #[test]
    fn the_reveal_rises_and_falls_with_one_curve() {
        let duration = 0.2;
        assert_eq!(toast_progress(0.0, None, duration), 0.0);
        let half = toast_progress(0.1, None, duration);
        assert!(half > 0.0 && half < 1.0, "the rise is in progress: {half}");
        assert_eq!(toast_progress(0.2, None, duration), 1.0);
        assert_eq!(
            toast_progress(1.0, None, duration),
            1.0,
            "a toast past its entrance stays fully shown"
        );

        let leaving = toast_progress(1.0, Some(0.1), duration);
        assert!(
            leaving > 0.0 && leaving < 1.0,
            "the exit is in progress: {leaving}"
        );
        assert_eq!(toast_progress(1.0, Some(0.2), duration), 0.0);
    }

    #[test]
    fn a_disabled_motion_shows_and_hides_at_once() {
        assert_eq!(toast_progress(0.0, None, 0.0), 1.0);
        assert_eq!(toast_progress(0.0, Some(0.0), 0.0), 0.0);
    }

    /// Collapsed cards overlap by the stack overlap; a hovered stack keeps the full gap instead.
    #[test]
    fn the_stack_overlaps_and_spreads_on_hover() {
        let sizes = [vec2(200.0, 34.0), vec2(240.0, 34.0)];
        let collapsed = stack_rects(&sizes, 500.0, 600.0, 0.0);
        let spread = stack_rects(&sizes, 500.0, 600.0, 1.0);

        assert_eq!(
            collapsed[1].bottom(),
            600.0,
            "the newest toast sits on the stack's bottom"
        );
        assert!(
            (collapsed[1].top() - collapsed[0].top() - (34.0 - TOAST_OVERLAP)).abs() < 0.01,
            "collapsed cards overlap instead of leaving a gap"
        );
        assert!(
            (spread[1].top() - spread[0].top() - (34.0 + TOAST_GAP)).abs() < 0.01,
            "a hovered stack keeps the full gap between its cards"
        );
        for rect in &collapsed {
            assert_eq!(rect.center().x, 500.0, "every card is centred on the stack");
        }
    }

    /// The jank fix: the newest toast hangs off the bottom, so an older one leaving never moves
    /// it — the layout is computed from the current messages instead of a shrinking container.
    #[test]
    fn the_newest_toast_keeps_its_slot_when_an_older_one_leaves() {
        let sizes = [vec2(200.0, 34.0), vec2(240.0, 34.0)];
        let with_older = stack_rects(&sizes, 500.0, 600.0, 0.0);
        let alone = stack_rects(&sizes[1..], 500.0, 600.0, 0.0);
        assert_eq!(
            alone[0], with_older[1],
            "removing an older toast must not move the newest one"
        );
    }

    /// The card's corner radius comes from the skin: the modern generation gets its rounded pill
    /// and the classic one keeps the square edge, with no branch in the view.
    #[test]
    fn the_card_uses_the_skin_popup_radius() {
        for (skin, radius) in [(UiSkin::Modern, 12), (UiSkin::Classic, 0)] {
            let cards = painted_cards(skin, "Configuration saved");
            assert_eq!(cards.len(), 1, "{skin:?}: one toast is painted: {cards:?}");
            let (rect, corner) = cards[0];
            assert_eq!(
                corner,
                CornerRadius::same(radius),
                "{skin:?}: the toast takes the skin's popup radius"
            );
            assert!(rect.width() > 0.0);
            // The toast floats above the footer: even at the start of its rise it must not cover
            // the footer strip.
            let footer_top = 700.0 - Tokens::of(AppTheme::Dark, skin).metrics().footer_h;
            assert!(
                rect.bottom() <= footer_top + 0.5,
                "{skin:?}: the toast covers the footer ({} vs {footer_top})",
                rect.bottom()
            );
        }
    }

    /// A long message wraps inside the card instead of running past the window edge.
    #[test]
    fn a_long_message_wraps_inside_the_max_width() {
        let long =
            "Failed to save settings: ".to_string() + &"the daemon refused the write ".repeat(12);
        let cards = painted_cards(UiSkin::Modern, &long);
        let (rect, _) = cards[0];
        assert!(
            rect.width() <= TOAST_MAX_W + 0.5,
            "the toast is {} px wide, above the {TOAST_MAX_W} px cap",
            rect.width()
        );
        assert!(
            rect.height() > 2.0 * PAD_Y + 12.0,
            "the message wraps onto several lines instead of stretching"
        );
    }

    /// The newest toast is the one closest to the footer; older ones stack above it.
    #[test]
    fn the_newest_toast_sits_closest_to_the_footer() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        apply_theme(&ctx, AppTheme::Dark, UiSkin::Modern, None);
        let t = Tokens::of(AppTheme::Dark, UiSkin::Modern);
        let mut state = GuiState::new();
        state.set_toast("older message");
        state.set_toast("newer message");

        let mut texts = Vec::new();
        for time in [0.0, 0.1, 0.2] {
            let output = frame(&ctx, time, &mut state, &t);
            texts.clear();
            for clipped in &output.shapes {
                collect_texts(&clipped.shape, &mut texts);
            }
        }

        let older = text_top(&texts, "OLDER MESSAGE").expect("the older toast is painted");
        let newer = text_top(&texts, "NEWER MESSAGE").expect("the newer toast is painted");
        assert!(
            newer > older,
            "the newest toast must sit below the older one ({newer} vs {older})"
        );

        let mut cards = Vec::new();
        let output = frame(&ctx, 0.3, &mut state, &t);
        for clipped in &output.shapes {
            collect_cards(&clipped.shape, &mut cards);
        }
        assert_eq!(cards.len(), 2, "both toasts paint a card: {cards:?}");
        for (rect, _) in &cards {
            assert!(
                (rect.center().x - 500.0).abs() < 1.0,
                "every toast is centred on the window: {rect:?}"
            );
        }
    }

    /// Hovering the stack spreads the cards to the full gap and holds the countdowns.
    #[test]
    fn hovering_the_stack_spreads_it() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        apply_theme(&ctx, AppTheme::Dark, UiSkin::Modern, None);
        let t = Tokens::of(AppTheme::Dark, UiSkin::Modern);
        let mut state = GuiState::new();
        state.set_toast("older message");
        state.set_toast("newer message");
        for time in [0.0, 0.1, 0.2, 0.3] {
            frame(&ctx, time, &mut state, &t);
        }

        let mut cards = Vec::new();
        let output = frame(&ctx, 0.4, &mut state, &t);
        for clipped in &output.shapes {
            collect_cards(&clipped.shape, &mut cards);
        }
        cards.sort_by(|a, b| a.0.top().partial_cmp(&b.0.top()).unwrap());
        assert_eq!(cards.len(), 2);
        let older_height = cards[0].0.height();
        let collapsed_step = cards[1].0.top() - cards[0].0.top();
        assert!(
            (collapsed_step - (older_height - TOAST_OVERLAP)).abs() < 1.0,
            "the cards overlap at rest: {collapsed_step} vs {}",
            older_height - TOAST_OVERLAP
        );

        // The pointer goes to the newest card, which stays put while the others spread upward.
        let pointer = cards[1].0.center();
        frame_with_events(
            &ctx,
            0.5,
            &mut state,
            &t,
            vec![egui::Event::PointerMoved(pointer)],
        );
        for step in 1..=12 {
            frame(&ctx, 0.5 + f64::from(step) * 0.05, &mut state, &t);
        }

        let mut spread = Vec::new();
        let output = frame(&ctx, 1.2, &mut state, &t);
        for clipped in &output.shapes {
            collect_cards(&clipped.shape, &mut spread);
        }
        spread.sort_by(|a, b| a.0.top().partial_cmp(&b.0.top()).unwrap());
        assert_eq!(spread.len(), 2);
        let expanded_step = spread[1].0.top() - spread[0].0.top();
        assert!(
            (expanded_step - (spread[0].0.height() + TOAST_GAP)).abs() < 1.0,
            "the hovered stack spreads to the full gap: {expanded_step} vs {}",
            spread[0].0.height() + TOAST_GAP
        );
    }

    /// A click anywhere on the card dismisses it: the same exit as the auto-hide is played, so
    /// the card must still be there, already leaving, on the frame the click lands.
    #[test]
    fn clicking_a_toast_starts_its_exit() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        apply_theme(&ctx, AppTheme::Dark, UiSkin::Modern, None);
        let t = Tokens::of(AppTheme::Dark, UiSkin::Modern);
        let mut state = GuiState::new();
        state.set_toast("Configuration saved");

        // Two frames settle the area before its card rect is known.
        for time in [0.0, 0.1] {
            frame(&ctx, time, &mut state, &t);
        }
        let mut cards = Vec::new();
        {
            let output = frame(&ctx, 0.2, &mut state, &t);
            for clipped in &output.shapes {
                collect_cards(&clipped.shape, &mut cards);
            }
        }
        let center = cards.first().expect("the toast card is painted").0.center();

        let pointer = |pressed| egui::Event::PointerButton {
            pos: center,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame_with_events(
            &ctx,
            0.3,
            &mut state,
            &t,
            vec![egui::Event::PointerMoved(center), pointer(true)],
        );
        frame_with_events(&ctx, 0.4, &mut state, &t, vec![pointer(false)]);

        let toast = state
            .toasts
            .visible()
            .first()
            .expect("the toast plays its exit");
        assert!(
            toast.hide_elapsed(Instant::now()).is_some(),
            "the click must start the toast's exit"
        );
    }

    fn frame(
        ctx: &egui::Context,
        time: f64,
        state: &mut GuiState,
        t: &Tokens,
    ) -> egui::FullOutput {
        frame_with_events(ctx, time, state, t, Vec::new())
    }

    fn frame_with_events(
        ctx: &egui::Context,
        time: f64,
        state: &mut GuiState,
        t: &Tokens,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1000.0, 700.0),
                )),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| render_toasts(ctx, state, t),
        );
        output.textures_delta.clear();
        output
    }

    fn text_top(texts: &[(String, f32)], needle: &str) -> Option<f32> {
        texts
            .iter()
            .find(|(text, _)| text == needle)
            .map(|(_, top)| *top)
    }

    fn collect_texts(shape: &egui::Shape, out: &mut Vec<(String, f32)>) {
        match shape {
            egui::Shape::Text(text) => out.push((text.galley.text().to_string(), text.pos.y)),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_texts(shape, out);
                }
            }
            _ => {}
        }
    }

    /// Paints one toast with the given skin and returns the card rects (a shadow paints a
    /// rounded rect too, so only the card's outlined rect is kept).
    fn painted_cards(skin: UiSkin, message: &str) -> Vec<(egui::Rect, CornerRadius)> {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        apply_theme(&ctx, AppTheme::Dark, skin, None);
        let t = Tokens::of(AppTheme::Dark, skin);
        let mut state = GuiState::new();
        state.set_toast(message);

        let mut cards = Vec::new();
        // The area settles on its second pass; the following frame is the one inspected.
        for time in [0.0, 0.1] {
            let output = frame(&ctx, time, &mut state, &t);
            cards.clear();
            for clipped in &output.shapes {
                collect_cards(&clipped.shape, &mut cards);
            }
        }
        cards
    }

    fn collect_cards(shape: &egui::Shape, out: &mut Vec<(egui::Rect, CornerRadius)>) {
        match shape {
            egui::Shape::Rect(rect) => {
                if rect.blur_width <= 0.0 && rect.stroke.width > 0.0 {
                    out.push((rect.rect, rect.corner_radius));
                }
            }
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_cards(shape, out);
                }
            }
            _ => {}
        }
    }
}
