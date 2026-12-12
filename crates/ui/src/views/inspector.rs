//! Inspector Drawer: Slides in from the right edge with cubic easing,
//! dimmed background scrim, and craft-launcher styling for editing rules
//! and process details.

use egui::{
    Color32, CornerRadius, Id, Order, Pos2, Rect, RichText, Sense, Stroke, Ui, pos2, vec2,
};
use crate::components::script_highlighter::{create_script_layouter, ScriptLanguage};
use crate::components::widgets::{self, Cell, Glyph, Kind};
use crate::state::{GuiState, InspectorSection};
use crate::theme::{self, Tokens};
use synector_core::models::{
    Action, ConditionOperator, PowerPlanType, ProcessMatchMode, ProcessPriorityLevel,
    ProcessSnapshotItem, ProcessTriggerEvent, QuotaPeriod, QuotaUnit, Rule, RuleCondition,
    RuleConditionItem, ScheduleType, SystemEventType, SystemPowerType, Trigger, WindowActionType,
};
use chrono::{Datelike, Timelike};
use std::collections::HashMap;

mod actions;
mod cards;
mod conditions;
mod dnd;
mod hotkey;
mod pipeline;
mod process;
mod schedule;
mod sections;
mod summary;
mod tags;
mod trigger;

pub(crate) use actions::*;
pub(crate) use cards::*;
pub(crate) use conditions::*;
pub(crate) use dnd::*;
pub(crate) use hotkey::*;
pub(crate) use pipeline::*;
pub(crate) use process::*;
pub(crate) use schedule::*;
pub(crate) use sections::*;
pub(crate) use summary::*;
pub(crate) use tags::*;
pub(crate) use trigger::*;


/// Height of the fixed editor action strip. The footer row pins [`theme::FOOTER_ROW_H`] and the
/// strip adds the same inset above and below it.
const FOOTER_STRIP_H: f32 = 52.0;

/// Snapshot captured at the start of an edit gesture (a drag, a typing burst or a series of
/// clicks) and committed once the gesture stops changing the draft.
#[derive(Clone, Default)]
struct PendingUndo {
    rule_id: String,
    before: Rule,
}

fn pending_undo_id() -> Id {
    Id::unique("inspector-pending-undo")
}

fn clear_pending_undo(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove_temp::<PendingUndo>(pending_undo_id()));
}

/// Commits a pending gesture snapshot immediately, e.g. before Ctrl+Z so the undo lands on
/// the state the gesture started from.
fn flush_pending_undo(ctx: &egui::Context, state: &mut GuiState) {
    if let Some(pending) = ctx.data(|data| data.get_temp::<PendingUndo>(pending_undo_id())) {
        state.push_undo_snapshot_of(&pending.before);
        clear_pending_undo(ctx);
    }
}

/// Frame-level undo bookkeeping.
///
/// The first changed frame records the pre-change rule; later changed frames keep that
/// snapshot. The first frame without changes (the gesture has stopped) pushes it once, so a
/// drag or a typing burst costs one undo entry instead of one per frame.
fn settle_pending_undo(
    ctx: &egui::Context,
    state: &mut GuiState,
    pre_rule: &Rule,
    rule: &Rule,
    undid_or_redid: bool,
) {
    if undid_or_redid {
        // `flush_pending_undo` already ran before the undo/redo.
        return;
    }

    let changed = rule != pre_rule;
    match ctx.data(|data| data.get_temp::<PendingUndo>(pending_undo_id())) {
        Some(pending) if pending.rule_id != rule.id => {
            // The editor switched rules; the old snapshot belongs to a closed draft.
            clear_pending_undo(ctx);
        }
        Some(pending) => {
            if !changed {
                state.push_undo_snapshot_of(&pending.before);
                clear_pending_undo(ctx);
            }
        }
        None if changed => {
            let pending = PendingUndo {
                rule_id: rule.id.clone(),
                before: pre_rule.clone(),
            };
            ctx.data_mut(|data| data.insert_temp(pending_undo_id(), pending));
        }
        None => {}
    }
}

/// Validation errors from the last failed save, kept per rule so switching drafts cannot
/// show another rule's errors.
#[derive(Clone, Default)]
struct SaveValidationErrors {
    rule_id: String,
    messages: Vec<String>,
}

fn save_errors_id() -> Id {
    Id::unique("inspector-save-errors")
}

fn load_save_errors(ctx: &egui::Context, rule_id: &str) -> Vec<String> {
    ctx.data(|data| data.get_temp::<SaveValidationErrors>(save_errors_id()))
        .filter(|errors| errors.rule_id == rule_id)
        .map(|errors| errors.messages)
        .unwrap_or_default()
}

fn store_save_errors(ctx: &egui::Context, rule_id: &str, messages: Vec<String>) {
    if messages.is_empty() {
        ctx.data_mut(|data| data.remove_temp::<SaveValidationErrors>(save_errors_id()));
    } else {
        ctx.data_mut(|data| {
            data.insert_temp(
                save_errors_id(),
                SaveValidationErrors {
                    rule_id: rule_id.to_string(),
                    messages,
                },
            )
        });
    }
}


pub fn render_inspector_drawer(ctx: &egui::Context, state: &mut GuiState) {
    let t = Tokens::get(ctx);

    // Step-test completions arrive through the IPC worker on a later frame: the card drops the
    // running focus it showed while the daemon executed the action. Pairing the daemon-side test
    // id keeps a stale completion from clearing a newer run of the same step. The outcome itself
    // is logged by the daemon, not painted as a badge in the editor.
    for (result_id, daemon_test_id) in state.take_finished_step_tests() {
        ctx.data_mut(|data| {
            if data
                .get_temp::<PendingStepTest>(result_id)
                .is_some_and(|pending| pending.test_id == daemon_test_id)
            {
                data.remove::<PendingStepTest>(result_id);
            }
        });
    }

    let is_open = state.editing_rule.is_some() || state.selected_process.is_some();

    // A closed editor must not leave a gesture snapshot or save errors behind for a later rule.
    if state.editing_rule.is_none() {
        clear_pending_undo(ctx);
        ctx.data_mut(|data| data.remove_temp::<SaveValidationErrors>(save_errors_id()));
    }

    // Handle Esc key to close inspector (only if child modals/overlays are NOT open)
    if is_open
        && !state.is_modal_open()
        && ctx.input(|i| i.key_pressed(egui::Key::Escape))
    {
        state.close_editor();
        state.selected_process = None;
    }

    let k = theme::motion::animate_bool(
        ctx,
        Id::unique("inspector-slide"),
        is_open,
        t.metrics().motion.drawer,
    );
    if k <= 0.001 && !is_open {
        return;
    }

    let full = ctx.content_rect();
    let top = (full.top() + t.metrics().header_h).min(full.bottom());
    let area = Rect::from_min_max(pos2(full.left(), top), pos2(full.right(), full.bottom()));

    let width = (area.width() * 0.42).clamp(460.0, 720.0).min(area.width());
    let left = area.right() - width * k;

    // 1. Scrim dimming over background (strictly to the left of the drawer)
    let scrim_w = (left - area.left()).max(0.0);
    if scrim_w > 0.0 {
        egui::Area::new(Id::unique("inspector-scrim"))
            .order(Order::Middle)
            .fixed_pos(area.min)
            .show(ctx, |ui| {
                let scrim_size = vec2(scrim_w, area.height());
                let (rect, resp) = ui.allocate_exact_size(scrim_size, Sense::click());
                ui.painter().rect_filled(rect, CornerRadius::ZERO, theme::scrim(&t, k));
                if resp.on_hover_cursor(egui::CursorIcon::Default).clicked() {
                    state.close_editor();
                    state.selected_process = None;
                }
            });
    }

    // 2. Sliding Drawer Area
    egui::Area::new(Id::unique("inspector-drawer"))
        .order(Order::Middle)
        .fixed_pos(pos2(left, area.top()))
        .constrain(false)
        .interactable(!state.is_modal_open())
        .show(ctx, |ui| {
            let panel = Rect::from_min_size(pos2(left, area.top()), vec2(width, area.height()));
            let p = ui.painter();
            let drawer_corner = t.drawer_corner();
            p.add(theme::shadow(&t).as_shape(panel, drawer_corner));
            p.rect_filled(panel, drawer_corner, t.bg);

            ui.set_min_size(panel.size());
            ui.set_max_size(panel.size());
            ui.set_width(width);
            ui.set_max_width(width);
            ui.set_clip_rect(panel);

            // 1. Top Header Strip (only for selected_process inspection)
            let mut close_process = false;

            let header_resp = if let Some(proc) = &state.selected_process {
                let proc_name = proc.name.clone();
                let proc_pid = proc.pid;
                Some(egui::Frame::new()
                    .fill(t.sunken)
                    .stroke(t.hairline())
                    .corner_radius(t.card_corner())
                    .inner_margin(egui::Margin {
                        left: 20,
                        right: 14,
                        top: 3,
                        bottom: 3,
                    })
                    .show(ui, |ui| {
                        let loc = state.loc();
                        ui.spacing_mut().interact_size.y = 0.0;
                        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                        ui.set_width(ui.available_width());
                        ui.set_max_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().interact_size.y = 0.0;
                            ui.set_width(ui.available_width());
                            ui.vertical(|ui| {
                                ui.spacing_mut().interact_size.y = 0.0;
                                ui.spacing_mut().item_spacing.y = 1.0;
                                widgets::hud(ui, loc.inspector_eyebrow_process_details, t.muted);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().interact_size.y = 0.0;
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&proc_name)
                                                .family(theme::semibold())
                                                .size(14.5)
                                                .color(t.ink_strong),
                                        )
                                        .truncate(),
                                    );
                                    widgets::hud(ui, &format!("#{}", proc_pid), t.muted);
                                });
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if widgets::glyph_button(ui, Glyph::Close, loc.inspector_btn_close_tip).clicked() {
                                    close_process = true;
                                }
                            });
                        });
                    }))
            } else {
                None
            };

            if close_process {
                state.selected_process = None;
            }

            let header_bottom = header_resp.map(|r| r.response.rect.bottom()).unwrap_or(panel.top());
            let is_editing_rule = state.editing_rule.is_some();
            let save_errors = state
                .editing_rule
                .as_ref()
                .map(|rule| load_save_errors(ctx, &rule.id))
                .unwrap_or_default();
            // One footer height: the 52 px strip is centred around a 34 px footer row, so its
            // contents stay the same height as the status bar's.
            let strip_h = FOOTER_STRIP_H;
            let footer_control_h = theme::FOOTER_ROW_H;
            let footer_margin = ((strip_h - footer_control_h) / 2.0).max(0.0).round() as i8;
            let footer_h = if is_editing_rule {
                strip_h
                    + if save_errors.is_empty() {
                        0.0
                    } else {
                        // Generous: the frame must stay inside this guess, or its bottom edge is
                        // clipped by the strip's square corner.
                        24.0 + save_errors.len() as f32 * 20.0
                    }
            } else {
                0.0
            };
            let body_rect = Rect::from_min_max(
                pos2(panel.left(), header_bottom),
                pos2(panel.right(), (panel.bottom() - footer_h).max(header_bottom)),
            );
            let footer_rect = Rect::from_min_max(
                pos2(panel.left(), panel.bottom() - footer_h),
                panel.max,
            );
            // Section heading positions and the scroll viewport of this frame drive the footer
            // rail's scroll-spy; both are filled by the body below.
            let mut section_anchors: [Option<f32>; InspectorSection::COUNT] =
                [None; InspectorSection::COUNT];
            let mut scroll_viewport = body_rect;
            let mut scroll_content_size = vec2(0.0, 0.0);
            let mut scroll_offset = 0.0;

            // 2. Scrollable Body with strictly pinned width and height
            ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
                ui.set_width(body_rect.width());
                ui.set_max_width(body_rect.width());
                ui.set_height(body_rect.height());
                ui.set_max_height(body_rect.height());

                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                let scroll_output = egui::ScrollArea::vertical()
                    .id_salt("inspector_scroll_area")
                    .max_width(body_rect.width())
                    .max_height(body_rect.height())
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_max_width(ui.available_width());

                        // Keyboard shortcuts for Undo (Ctrl+Z) and Redo (Ctrl+Y or Ctrl+Shift+Z).
                        // The expanded script dialog keeps its own text history, so while it is
                        // open it owns these keys: the drawer must leave them unconsumed for the
                        // dialog, which renders after it in the same frame.
                        let (do_undo, do_redo) = if state.expanded_script_editor.is_some() {
                            (false, false)
                        } else {
                            ui.input_mut(|i| {
                                let u = i.consume_key(egui::Modifiers::CTRL, egui::Key::Z)
                                    || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z);
                                let r = i.consume_key(egui::Modifiers::CTRL, egui::Key::Y)
                                    || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
                                    || i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::Z)
                                    || i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z);
                                (u, r)
                            })
                        };

                        let mut undid_or_redid = false;
                        if do_undo {
                            flush_pending_undo(ui.ctx(), state);
                            state.undo();
                            undid_or_redid = true;
                        } else if do_redo {
                            flush_pending_undo(ui.ctx(), state);
                            state.redo();
                            undid_or_redid = true;
                        }

                        if let Some(mut rule) = state.editing_rule.clone() {
                            let pre_rule = rule.clone();
                            render_rule_editor(ui, state, &mut rule, &t, &mut section_anchors);
                            if state.editing_rule.is_some() {
                                settle_pending_undo(ui.ctx(), state, &pre_rule, &rule, undid_or_redid);
                                state.editing_rule = Some(rule);
                            }
                        } else if let Some(proc) = state.selected_process.clone() {
                            render_process_inspector(ui, state, &proc, &t);
                        }
                    });
                scroll_viewport = scroll_output.inner_rect;
                scroll_content_size = scroll_output.content_size;
                scroll_offset = scroll_output.state.clamped_offset().y;
            });

            // 3. Fixed Bottom Action Strip (Save / Cancel / Clone always visible and strictly pinned to drawer bottom)
            if let Some(rule) = state.editing_rule.clone() {
                ui.scope_builder(egui::UiBuilder::new().max_rect(footer_rect), |ui| {
                    // The strip is cut square by the drawer's edge divider: a rounded bottom-left
                    // corner would curl away from that line and leave the corner visibly apart
                    // from the separator.
                    let footer_corner = egui::CornerRadius::ZERO;
                    egui::Frame::new()
                        .fill(t.sunken)
                        // No frame border: the drawer's own edge divider already runs along
                        // the left side, and a full border painted a second, slightly offset
                        // vertical line on top of it. Only the top rule is drawn below.
                        .stroke(Stroke::NONE)
                        .corner_radius(footer_corner)
                        .inner_margin(egui::Margin::symmetric(20, footer_margin))
                        .show(ui, |ui| {
                            let loc = state.loc();
                            // Fill the strip instead of growing from its content, so the frame
                            // ends exactly on the drawer's bottom edge.
                            ui.set_min_height(
                                (footer_rect.height() - f32::from(footer_margin) * 2.0).max(0.0),
                            );
                            ui.set_width(ui.available_width());
                            ui.set_max_width(ui.available_width());
                            if !save_errors.is_empty() {
                                ui.label(
                                    egui::RichText::new(loc.inspector_save_errors_title)
                                        .size(11.0)
                                        .color(t.bad),
                                );
                                for message in &save_errors {
                                    ui.label(
                                        egui::RichText::new(format!("• {message}"))
                                            .size(10.5)
                                            .color(t.bad),
                                    );
                                }
                                ui.add_space(2.0);
                            }
                            // The strip is 52 px and the action row is 34, so the row has to
                            // follow the footer height: the global 38 px interact size made
                            // the row taller than the strip and clipped its bottom inset.
                            ui.spacing_mut().interact_size.y = footer_control_h;
                            ui.horizontal(|ui| {
                                ui.set_width(ui.available_width());
                                render_section_rail(
                                    ui,
                                    state,
                                    &section_anchors,
                                    scroll_viewport,
                                    scroll_content_size,
                                    scroll_offset,
                                    &t,
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;

                                    // A rule with no action can never run: the primary action stays
                                    // disabled until the pipeline holds at least one step.
                                    ui.add_enabled_ui(!rule.actions.is_empty(), |ui| {
                                        // `disable()` fades everything painted in the scope; the button
                                        // paints its own ghost state, so keep its label readable instead
                                        // of dimming it twice.
                                        ui.set_opacity(1.0);
                                        if widgets::button_with_height(ui, loc.inspector_btn_save_rule, Kind::Primary, 0.0, footer_control_h).clicked() {
                                            // Same contract as `--rules-apply`: validate the draft with the
                                            // shared model validator and keep the editor open on errors.
                                            let mut candidate = rule.clone();
                                            if candidate.name.trim().is_empty() {
                                                candidate.name = loc.rules_default_new_name.to_string();
                                            }
                                            let errors = synector_core::validation::validate_rules(std::slice::from_ref(&candidate));
                                            if errors.is_empty() {
                                                store_save_errors(ui.ctx(), &rule.id, Vec::new());
                                                state.save_rule(candidate);
                                            } else {
                                                store_save_errors(ui.ctx(), &rule.id, errors);
                                            }
                                        }
                                    });

                                    if widgets::button_with_height(ui, loc.inspector_btn_reset, Kind::Secondary, 0.0, footer_control_h).clicked() {
                                        state.reset_builder_state();
                                    }

                                    if widgets::button_with_height(ui, loc.inspector_btn_cancel, Kind::Secondary, 0.0, footer_control_h).clicked() {
                                        state.close_editor();
                                    }
                                });
                            });
                        });
                });
            }

            // The only border the action strip needs: its top rule. The drawer's edge divider
            // is the left border and the panel edge is the bottom one. A process inspector has
            // no action strip, so it must not get a stray rule at the drawer's bottom edge.
            if footer_h > 0.0 {
                ui.painter()
                    .with_clip_rect(panel)
                    .hline(footer_rect.x_range(), footer_rect.top() + 0.5, t.hairline());
            }

            // One straight rule down the whole drawer, painted last so no footer surface can dim
            // or break it. The strip's square bottom-left corner is cut by this line instead of
            // curling away from it.
            ui.painter()
                .with_clip_rect(panel)
                .vline(panel.left() + 0.5, panel.top()..=panel.bottom(), t.hairline());
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_undo_gesture_pushes_one_snapshot_per_edit() {
        let ctx = egui::Context::default();
        let mut state = GuiState::new();
        let mut rule = Rule {
            id: "gesture_rule".into(),
            name: "Gesture".into(),
            ..Default::default()
        };
        state.editing_rule = Some(rule.clone());

        // Three changed frames of one drag must not fill the history with clones.
        for value in [1.0, 2.0, 3.0] {
            let pre_rule = rule.clone();
            rule.cooldown_seconds = value;
            settle_pending_undo(&ctx, &mut state, &pre_rule, &rule, false);
        }
        assert!(state.undo_stack.is_empty(), "no snapshot while the gesture is moving");

        // The first frame without a change commits the pre-gesture state once.
        let pre_rule = rule.clone();
        settle_pending_undo(&ctx, &mut state, &pre_rule, &rule, false);
        assert_eq!(state.undo_stack.len(), 1);
        assert_eq!(state.undo_stack[0].cooldown_seconds, 0.0);
        settle_pending_undo(&ctx, &mut state, &pre_rule, &rule, false);
        assert_eq!(state.undo_stack.len(), 1, "no second snapshot after the gesture");
    }

    #[test]
    fn test_undo_flushes_the_pending_gesture_before_undoing() {
        let ctx = egui::Context::default();
        let mut state = GuiState::new();
        let pre_rule = Rule {
            id: "gesture_rule".into(),
            name: "Gesture".into(),
            ..Default::default()
        };
        let mut rule = pre_rule.clone();
        rule.cooldown_seconds = 5.0;
        state.editing_rule = Some(rule.clone());

        settle_pending_undo(&ctx, &mut state, &pre_rule, &rule, false);
        flush_pending_undo(&ctx, &mut state);
        state.undo();

        assert_eq!(
            state.editing_rule.as_ref().map(|r| r.cooldown_seconds),
            Some(0.0),
            "Ctrl+Z mid-gesture returns to the pre-gesture state"
        );
    }

    /// A preset name wider than the whole action card.
    const LONG_PRESET_NAME: &str =
        "Preset with an extremely long descriptive name that cannot fit into the action card";

    /// A rule editor holding one action, with a preset whose name is wider than the card.
    fn preset_drawer_state(action: Action) -> GuiState {
        let config = synector_core::config::AppConfig {
            overlays: vec![synector_core::models::OverlayDefinition {
                id: "overlay_long".into(),
                name: LONG_PRESET_NAME.into(),
                ..Default::default()
            }],
            macro_presets: vec![synector_core::models::MacroPreset::new(
                "macro_long",
                LONG_PRESET_NAME,
                Vec::new(),
            )],
            ..Default::default()
        };

        let mut state = GuiState::new();
        state.language = synector_core::i18n::Language::English;
        state.daemon_state = Some(synector_core::ipc::DaemonState {
            autorun_enabled: true,
            rules_paused: false,
            uptime_secs: 0,
            daemon_memory_bytes: 0,
            active_rules_count: 0,
            total_rules_count: 1,
            config,
            logs: Vec::new(),
            active_rule_executions: Default::default(),
            active_overlay_ids: Default::default(),
            active_test_rule_ids: Default::default(),
            available_update: None,
            update_progress: None,
            update_status: None,
            pending_open_update_modal: false,
            pending_auto_start_update: false,
        });
        state.editing_rule = Some(Rule {
            id: "rule_drawer".into(),
            name: "Drawer".into(),
            actions: vec![action],
            ..Default::default()
        });
        state
    }

    /// Paints the drawer until its open transition has settled and returns the last frame plus the
    /// panel rect the drawer painted. The panel is the largest surface filled with the page bg.
    fn settled_drawer_frame(ctx: &egui::Context, state: &mut GuiState) -> (egui::FullOutput, Rect) {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 900.0));
        let mut output = None;
        for time in [0.0, 0.1, 0.3, 0.6, 0.9] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    render_inspector_drawer(ui.ctx(), state);
                },
            );
            frame.textures_delta.clear();
            output = Some(frame);
        }
        let output = output.expect("the drawer rendered");
        let bg = Tokens::get(ctx).bg;
        let panel = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) if rect.fill == bg => Some(rect.rect),
                _ => None,
            })
            .max_by(|left, right| {
                (left.width() * left.height()).total_cmp(&(right.width() * right.height()))
            })
            .expect("the drawer panel is painted");
        (output, panel)
    }

    /// Trigger, pre-condition and action cards share one header voice: the type glyph plus its
    /// name. The old per-kind labels ("CONDITIONS 01", "STEP 01") and the OR separator between
    /// trigger entries are gone.
    #[test]
    fn card_headers_share_the_icon_and_name_voice() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply_theme(&ctx, synector_core::config::AppTheme::Dark, None);
        let loc = synector_core::i18n::get(synector_core::i18n::Language::English);
        let t = Tokens::get(&ctx);

        let mut state = preset_drawer_state(Action::Notification {
            title: "Tick".into(),
            message: "Body".into(),
        });
        {
            let rule = state.editing_rule.as_mut().expect("the editor is open");
            rule.triggers = ["game.exe", "tool.exe"]
                .into_iter()
                .map(|process_name| Trigger::Process {
                    process_name: process_name.to_string(),
                    match_mode: ProcessMatchMode::Exact,
                    single_instance: false,
                    event: ProcessTriggerEvent::Started,
                })
                .collect();
            rule.conditions = vec![RuleConditionItem::new(RuleCondition::ProcessRunning {
                process_name: "game.exe".into(),
                match_mode: ProcessMatchMode::Exact,
                must_be_running: true,
            })];
        }

        let (output, _panel) = settled_drawer_frame(&ctx, &mut state);
        let texts: Vec<String> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_string()),
                _ => None,
            })
            .collect();

        for (header, label, accent) in [
            ("trigger", loc.inspector_trigger_process, t.good),
            ("condition", loc.inspector_cond_type_process, t.good),
            ("action", loc.inspector_badge_notification, t.accent_ink),
        ] {
            let title = label.to_uppercase();
            assert!(
                texts.contains(&title),
                "the {header} header must paint its name `{title}`"
            );
            let ink = output.shapes.iter().find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == title => {
                    text.override_text_color
                }
                _ => None,
            });
            assert_eq!(
                ink,
                Some(accent),
                "the {header} header must wear the accent of its catalog card"
            );
        }

        let old_condition_label = format!("{} {:02}", loc.inspector_conditions_badge, 1);
        assert!(
            !texts.contains(&old_condition_label),
            "pre-condition cards must not carry the old `{old_condition_label}` header label"
        );
        let old_step_label = format!("{} {:02}", loc.inspector_step_prefix, 1);
        assert!(
            !texts.contains(&old_step_label),
            "action cards must not carry the old `{old_step_label}` header label"
        );
        assert!(
            !texts.iter().any(|text| text == "OR"),
            "trigger entries must render without an OR separator"
        );
    }

    /// Section headings are `<details>`-style disclosures: a click collapses the body and a second
    /// click expands it again.
    #[test]
    fn section_headings_collapse_and_expand() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply_theme(&ctx, synector_core::config::AppTheme::Dark, None);
        let loc = synector_core::i18n::get(synector_core::i18n::Language::English);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 900.0));

        let mut state = preset_drawer_state(Action::Notification {
            title: "Tick".into(),
            message: "Body".into(),
        });
        {
            let rule = state.editing_rule.as_mut().expect("the editor is open");
            rule.triggers = ["game.exe", "tool.exe"]
                .into_iter()
                .map(|process_name| Trigger::Process {
                    process_name: process_name.to_string(),
                    match_mode: ProcessMatchMode::Exact,
                    single_instance: false,
                    event: ProcessTriggerEvent::Started,
                })
                .collect();
            rule.conditions = vec![RuleConditionItem::new(RuleCondition::ProcessRunning {
                process_name: "game.exe".into(),
                match_mode: ProcessMatchMode::Exact,
                must_be_running: true,
            })];
        }
        // Bring the triggers heading near the top of the viewport; the disclosure is tested on
        // that section, while the details section keeps the state machinery exercised.
        state.inspector_sections.toggle(InspectorSection::Details);

        fn text_rect(output: &egui::FullOutput, needle: &str) -> Option<Rect> {
            output.shapes.iter().find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == needle => {
                    Some(Rect::from_min_size(text.pos, text.galley.size()))
                }
                _ => None,
            })
        }
        fn has_text(output: &egui::FullOutput, needle: &str) -> bool {
            text_rect(output, needle).is_some()
        }
        let run = |state: &mut GuiState, time: f64, events: Vec<egui::Event>| {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| render_inspector_drawer(ui.ctx(), state),
            );
            frame.textures_delta.clear();
            frame
        };

        let mut settled = None;
        for time in [0.0, 0.1, 0.3, 0.6, 0.9] {
            settled = Some(run(&mut state, time, Vec::new()));
        }
        let settled = settled.expect("the drawer rendered");
        assert!(
            has_text(&settled, loc.inspector_triggers_btn_add),
            "the trigger body starts expanded"
        );

        let click = text_rect(&settled, loc.inspector_eyebrow_trigger)
            .expect("the triggers heading is painted")
            .center();
        let _ = run(&mut state, 1.0, vec![egui::Event::PointerMoved(click)]);
        let _ = run(
            &mut state,
            1.1,
            vec![egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            }],
        );
        let collapsed = run(
            &mut state,
            1.2,
            vec![egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );

        assert!(
            state.inspector_sections.is_collapsed(InspectorSection::Triggers),
            "clicking the heading collapses its section"
        );
        assert!(
            !has_text(&collapsed, loc.inspector_triggers_btn_add),
            "the collapsed trigger body is gone"
        );

        let click = text_rect(&collapsed, loc.inspector_eyebrow_trigger)
            .expect("the collapsed triggers heading is painted")
            .center();
        let _ = run(&mut state, 1.3, vec![egui::Event::PointerMoved(click)]);
        let _ = run(
            &mut state,
            1.4,
            vec![egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            }],
        );
        let expanded = run(
            &mut state,
            1.5,
            vec![egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );

        assert!(
            !state.inspector_sections.is_collapsed(InspectorSection::Triggers),
            "a second click expands the section"
        );
        assert!(
            has_text(&expanded, loc.inspector_triggers_btn_add),
            "the trigger body returns"
        );
    }

    /// The footer rail paints one station per section and a station click reveals and selects its
    /// section; the active station stays accented afterwards.
    #[test]
    fn footer_rail_jumps_to_a_section() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply_theme(&ctx, synector_core::config::AppTheme::Dark, None);
        let t = Tokens::get(&ctx);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 900.0));
        let mut state = preset_drawer_state(Action::Notification {
            title: "Tick".into(),
            message: "Body".into(),
        });

        let (output, panel) = settled_drawer_frame(&ctx, &mut state);
        let footer_top = panel.bottom() - FOOTER_STRIP_H;
        let mut stations: Vec<Pos2> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Circle(circle)
                    if (2.0..=4.0).contains(&circle.radius) && circle.center.y > footer_top =>
                {
                    Some(circle.center)
                }
                _ => None,
            })
            .collect();
        stations.sort_by(|left, right| left.x.total_cmp(&right.x));
        assert_eq!(
            stations.len(),
            InspectorSection::COUNT,
            "the footer rail paints one station per editor section"
        );

        // A station of a collapsed section must reveal it before the jump lands.
        state.inspector_sections.toggle(InspectorSection::Conditions);
        assert!(state.inspector_sections.is_collapsed(InspectorSection::Conditions));

        let click = stations[InspectorSection::Conditions.index()];
        let run = |state: &mut GuiState, time: f64, events: Vec<egui::Event>| {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| render_inspector_drawer(ui.ctx(), state),
            );
            frame.textures_delta.clear();
            frame
        };
        let _ = run(&mut state, 1.0, vec![egui::Event::PointerMoved(click)]);
        let _ = run(
            &mut state,
            1.1,
            vec![egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            }],
        );
        let pressed = run(
            &mut state,
            1.2,
            vec![egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );
        assert_eq!(
            state.inspector_sections.pending_scroll(),
            Some(InspectorSection::Conditions),
            "a station click queues the jump"
        );
        assert!(
            !state.inspector_sections.is_collapsed(InspectorSection::Conditions),
            "a station click reveals its collapsed section"
        );

        let active_dot = pressed.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Circle(circle)
                if circle.fill == t.accent_ink
                    && (2.0..=4.0).contains(&circle.radius)
                    && circle.center.y > footer_top =>
            {
                Some(circle.center)
            }
            _ => None,
        });
        assert_eq!(
            active_dot,
            Some(click),
            "the clicked station is the accented one"
        );

        let after = run(&mut state, 1.3, Vec::new());
        assert_eq!(
            state.inspector_sections.pending_scroll(),
            None,
            "the body consumes the jump request"
        );
        let active_dot = after.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Circle(circle)
                if circle.fill == t.accent_ink
                    && (2.0..=4.0).contains(&circle.radius)
                    && circle.center.y > footer_top =>
            {
                Some(circle.center)
            }
            _ => None,
        });
        assert_eq!(
            active_dot,
            Some(click),
            "the active station stays on the chosen section"
        );
    }

    /// The footer station rail stays clear of the right-aligned commit cluster at the drawer's
    /// minimum width.
    #[test]
    fn footer_rail_clears_the_commit_actions_at_the_minimum_drawer_width() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply_theme(&ctx, synector_core::config::AppTheme::Dark, None);
        let loc = synector_core::i18n::get(synector_core::i18n::Language::English);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 900.0));
        let mut state = preset_drawer_state(Action::Notification {
            title: "Tick".into(),
            message: "Body".into(),
        });

        let mut output = None;
        for time in [0.0, 0.1, 0.3, 0.6, 0.9] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| render_inspector_drawer(ui.ctx(), &mut state),
            );
            frame.textures_delta.clear();
            output = Some(frame);
        }
        let output = output.expect("the drawer rendered");

        let mut stations: Vec<Pos2> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Circle(circle)
                    if (2.0..=4.0).contains(&circle.radius)
                        && circle.center.y > screen.bottom() - 60.0 =>
                {
                    Some(circle.center)
                }
                _ => None,
            })
            .collect();
        stations.sort_by(|left, right| left.x.total_cmp(&right.x));
        assert_eq!(stations.len(), InspectorSection::COUNT);

        let save_left = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == loc.inspector_btn_save_rule => {
                    Some(text.pos.x)
                }
                _ => None,
            })
            .expect("the save action is painted in the footer");
        assert!(
            stations[InspectorSection::COUNT - 1].x + 11.0 < save_left - 8.0,
            "the station rail must not run into the commit actions at the minimum width"
        );
    }

    /// A preset name is substituted into the selector and the studio banner of an action step.
    /// Neither may resize the step card: egui's `ComboBox::width` is only a minimum, so the
    /// selected text used to extend the row, and the step block was pushed past the drawer's right
    /// inset while the banner title painted over the "open" pill.
    #[test]
    fn long_preset_names_keep_the_action_step_inside_the_drawer() {
        let loc = synector_core::i18n::get(synector_core::i18n::Language::English);
        let cases = [
            (
                loc.inspector_overlay_studio_title,
                loc.inspector_overlay_studio_open,
                Action::Overlay {
                    overlay_id: "overlay_long".into(),
                    custom_overlay: None,
                    operation: synector_core::models::OverlayOperation::Show,
                    override_text: None,
                    duration_ms: None,
                    lifetime: synector_core::models::ResourceLifetime::Detach,
                },
            ),
            (
                loc.inspector_macro_studio_title,
                loc.inspector_macro_studio_open,
                Action::Macro {
                    preset_id: Some("macro_long".into()),
                    operation: synector_core::models::MacroOperation::Run,
                    events: Vec::new(),
                    repeat: 1,
                    speed: 1.0,
                    infinite: false,
                },
            ),
        ];

        for (banner_title, pill_text, action) in cases {
            let ctx = egui::Context::default();
            theme::install_fonts(&ctx);
            let mut state = preset_drawer_state(action);
            let (output, panel) = settled_drawer_frame(&ctx, &mut state);
            let page_right = panel.right() - 20.0;

            let mut offenders: Vec<Rect> = Vec::new();
            let mut title: Option<(f32, bool)> = None;
            let mut pill_left: Option<f32> = None;
            for clipped in &output.shapes {
                // The scrollable editor column is clipped inside the panel; the drawer chrome
                // (surface, shadow, footer strip, scroll bar) is clipped to the panel itself.
                if clipped.clip_rect.right() < panel.right() - 1.0 {
                    let rect = clipped.shape.visual_bounding_rect();
                    if rect.is_positive() && rect.right() > page_right + 0.5 {
                        offenders.push(rect);
                    }
                }
                if let egui::Shape::Text(text) = &clipped.shape {
                    if text.galley.text().starts_with(banner_title) {
                        title = Some((text.pos.x + text.galley.size().x, text.galley.elided));
                    } else if text.galley.text() == pill_text {
                        pill_left = Some(text.pos.x);
                    }
                }
            }

            assert!(
                offenders.is_empty(),
                "{banner_title:?}: {} shapes cross the page's right inset (the page ends at \
                 {page_right}, the panel at {}): {offenders:?}",
                offenders.len(),
                panel.right()
            );
            let (title_right, elided) = title.expect("the studio banner title is painted");
            let pill_left = pill_left.expect("the studio banner pill is painted");
            assert!(
                elided,
                "{banner_title:?}: the long preset name was not truncated in the banner"
            );
            assert!(
                title_right <= pill_left - 8.0,
                "{banner_title:?}: the banner title ends at {title_right} and runs over the pill \
                 that starts at {pill_left}"
            );
        }
    }

    /// A rule's custom icon is cleared from the icon tile itself: hovering it paints a dimming
    /// scrim with a centred reset glyph. The old trailing reset button reserved a 36 px slice of
    /// the name row while the real button was a control-height square, so having a custom icon
    /// pushed the name field past the rule-details card's right padding. The reset affordance must
    /// therefore not exist at rest and must not add any layout width.
    #[test]
    fn custom_icon_reset_is_a_hover_scrim_over_the_icon_tile() {
        let reset_glyph = egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE;
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1275.0, 900.0));
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply_theme(
            &ctx,
            synector_core::config::AppTheme::Dark,
            None,
        );
        let mut state = GuiState::new();
        state.language = synector_core::i18n::Language::English;
        state.editing_rule = Some(Rule {
            id: "rule_custom_icon".into(),
            name: "Custom icon".into(),
            custom_icon: Some(synector_core::models::RuleIcon {
                png: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAADsMAAA7DAcdvqGQAAAANSURBVBhXY0ibeeY/AAX/Ast5DvLLAAAAAElFTkSuQmCC".into(),
                name: "probe.ico".into(),
            }),
            ..Default::default()
        });

        let run = |state: &mut GuiState, time: f64, events: Vec<egui::Event>| {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| render_inspector_drawer(ui.ctx(), state),
            );
            frame.textures_delta.clear();
            frame
        };

        let mut settled = None;
        for time in [0.0, 0.1, 0.3, 0.6, 0.9] {
            settled = Some(run(&mut state, time, Vec::new()));
        }
        let settled = settled.expect("the drawer rendered");

        let glyph_rects = |output: &egui::FullOutput| -> Vec<Rect> {
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.text() == reset_glyph => {
                        Some(Rect::from_min_size(text.pos, text.galley.size()))
                    }
                    _ => None,
                })
                .collect()
        };
        assert!(
            glyph_rects(&settled).is_empty(),
            "the icon reset is painted at rest; it must only appear while the icon tile is hovered"
        );

        let icon_tile = settled
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect)
                    if (rect.rect.width() - 38.0).abs() < 0.5
                        && (rect.rect.height() - 38.0).abs() < 0.5 =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .expect("the icon tile is painted");

        let tile_fills = |output: &egui::FullOutput| -> Vec<egui::Color32> {
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(rect)
                        if (rect.rect.min - icon_tile.min).length() < 0.5
                            && (rect.rect.size() - icon_tile.size()).length() < 0.5
                            && rect.fill.a() > 0 =>
                    {
                        Some(rect.fill)
                    }
                    _ => None,
                })
                .collect()
        };
        let rest_fills = tile_fills(&settled);
        assert_eq!(rest_fills.len(), 1, "the tile paints one opaque surface at rest");
        assert!(rest_fills.iter().all(|fill| fill.a() == 255));

        let _ = run(&mut state, 1.0, vec![egui::Event::PointerMoved(icon_tile.center())]);
        let hovered = run(&mut state, 1.1, Vec::new());
        let badges = glyph_rects(&hovered);
        assert_eq!(
            badges.len(),
            1,
            "hovering the icon tile must paint exactly one reset glyph"
        );
        let badge = badges[0];
        assert!(
            icon_tile.expand(1.5).contains_rect(badge),
            "the reset glyph {badge:?} must sit inside the icon tile {icon_tile:?}"
        );
        assert!(
            (badge.center() - icon_tile.center()).length() <= 1.5,
            "the reset glyph belongs in the tile's centre, got {badge:?} for {icon_tile:?}"
        );

        let hover_fills = tile_fills(&hovered);
        assert_eq!(
            hover_fills.len(),
            rest_fills.len() + 1,
            "hovering must add one dimming layer over the tile"
        );
        assert!(
            hover_fills.iter().any(|fill| fill.a() > 0 && fill.a() < 255),
            "the hovering layer must be a translucent dimming scrim, got {hover_fills:?}"
        );

        // A click on the hovered tile clears the custom icon instead of opening the picker.
        let click_pos = icon_tile.center();
        let _ = run(
            &mut state,
            1.2,
            vec![egui::Event::PointerButton {
                pos: click_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            }],
        );
        let _ = run(
            &mut state,
            1.3,
            vec![egui::Event::PointerButton {
                pos: click_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            }],
        );
        assert!(
            state
                .editing_rule
                .as_ref()
                .is_some_and(|rule| rule.custom_icon.is_none()),
            "clicking the hovered icon tile must reset the custom icon"
        );
    }

    /// The action card's own frame: a card-sized rect with the 1.5 px execution stroke. The
    /// step-test focus reuses that exact shape, so the test can tell it apart from a normal card
    /// (hairline) and from the small status badges (hairline chips).
    fn execution_focus_rect(output: &egui::FullOutput, t: &Tokens) -> Option<Rect> {
        output.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect)
                if rect.stroke.width == 1.5
                    && rect.stroke.color == t.accent_ink
                    && rect.rect.width() > 200.0
                    && rect.rect.height() > 40.0 =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
    }

    /// A manual step test used to show nothing until a PASS/FAIL badge landed. It now shows the
    /// same focus as an executing step for as long as the daemon runs the action, and completion
    /// simply drops that focus again — the editor paints no result badge.
    #[test]
    fn test_a_running_step_test_shows_the_execution_focus_until_it_finishes() {
        let ctx = egui::Context::default();
        let mut state = preset_drawer_state(Action::Notification {
            title: "Test".into(),
            message: "Body".into(),
        });
        let t = Tokens::get(&ctx);

        let (rest, _panel) = settled_drawer_frame(&ctx, &mut state);
        assert!(
            execution_focus_rect(&rest, &t).is_none(),
            "an idle step card must not paint the execution focus"
        );

        let result_id = step_test_result_id(0);
        ctx.data_mut(|data| data.insert_temp(result_id, PendingStepTest { test_id: 7 }));
        let (running, _panel) = settled_drawer_frame(&ctx, &mut state);
        let focus = execution_focus_rect(&running, &t)
            .expect("a running step test must paint the execution focus on its card");
        assert!(focus.width() > 200.0, "the focus belongs on the action card: {focus:?}");

        // A late completion of an earlier test must not clear the focus of a newer run.
        state.finished_step_tests.push((result_id, 6));
        let (stale, _panel) = settled_drawer_frame(&ctx, &mut state);
        assert!(
            execution_focus_rect(&stale, &t).is_some(),
            "a stale completion must not clear a newer test's focus"
        );

        // The daemon finished: the drawer drops the running focus and stores no outcome payload.
        state.finished_step_tests.push((result_id, 7));
        let (settled, _panel) = settled_drawer_frame(&ctx, &mut state);
        assert!(
            execution_focus_rect(&settled, &t).is_none(),
            "the focus must clear once the test finishes"
        );
        assert!(
            ctx.data(|data| data.get_temp::<PendingStepTest>(result_id).is_none()),
            "the pending marker must not outlive the test"
        );
        assert!(
            ctx.data(|data| data.get_temp::<(bool, String, std::time::Instant)>(result_id).is_none()),
            "the editor must not store a PASS/FAIL badge payload"
        );
    }

    #[test]
    fn footer_pads_the_action_row_evenly() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply_theme(&ctx, synector_core::config::AppTheme::Dark, None);
        let mut state = preset_drawer_state(Action::Notification {
            title: "Tick".into(),
            message: "Body".into(),
        });
        let (frame, panel) = settled_drawer_frame(&ctx, &mut state);
        let t = Tokens::get(&ctx);
        let save = frame
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect)
                    if rect.fill == t.ink_strong
                        && rect.rect.bottom() > panel.bottom() - 90.0
                        && rect.rect.height() > 30.0
                        && rect.rect.height() < 40.0 =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .max_by(|left, right| left.bottom().total_cmp(&right.bottom()))
            .expect("the primary footer action is painted");
        let footer_top = panel.bottom() - FOOTER_STRIP_H;
        let top = save.top() - footer_top;
        let bottom = panel.bottom() - save.bottom();
        assert!(
            (top - bottom).abs() < 0.5,
            "the footer action row must sit centred in its strip: {top} px above, {bottom} px below"
        );
    }

    /// The footer keeps its action cluster at the trailing edge, so Cancel, Reset and the
    /// primary Save read left to right.
    #[test]
    fn footer_mirrors_the_action_cluster() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut state = preset_drawer_state(Action::Notification {
            title: "Tick".into(),
            message: "Body".into(),
        });
        let (frame, panel) = settled_drawer_frame(&ctx, &mut state);
        let footer_top = panel.bottom() - 120.0;
        let x_of = |label: &str| -> f32 {
            frame
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text)
                        if text.galley.text() == label && text.pos.y >= footer_top =>
                    {
                        Some(text.pos.x)
                    }
                    _ => None,
                })
                .next()
                .unwrap_or_else(|| panic!("{label} is painted in the footer"))
        };
        let cancel = x_of("CANCEL");
        let reset = x_of("RESET");
        let save = x_of("SAVE");
        assert!(cancel < reset, "Cancel must lead Reset: {cancel} vs {reset}");
        assert!(reset < save, "Reset must lead Save: {reset} vs {save}");
    }

    /// A rule with no action can never run, so the editor's primary action stays disabled until
    /// the pipeline holds one. A disabled control paints as an inert ghost: a hairline frame and
    /// the muted label role, which stays readable instead of fading into the surface.
    #[test]
    fn save_stays_disabled_until_the_pipeline_has_an_action() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let t = Tokens::get(&ctx);
        let mut state = preset_drawer_state(Action::Notification {
            title: "Tick".into(),
            message: "Body".into(),
        });

        // The footer is the lowest "SAVE" label in the drawer; other surfaces never paint one.
        let save_ink = |output: &egui::FullOutput| -> egui::Color32 {
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.text() == "SAVE" => {
                        text.override_text_color.map(|ink| (text.pos.y, ink))
                    }
                    _ => None,
                })
                .max_by(|left, right| left.0.total_cmp(&right.0))
                .map(|(_, ink)| ink)
                .expect("the save button paints its label")
        };

        let (enabled, _) = settled_drawer_frame(&ctx, &mut state);
        let enabled_ink = save_ink(&enabled);

        state
            .editing_rule
            .as_mut()
            .expect("the editor is open")
            .actions
            .clear();
        let (disabled, _) = settled_drawer_frame(&ctx, &mut state);
        let disabled_ink = save_ink(&disabled);

        assert_ne!(
            disabled_ink, enabled_ink,
            "an empty pipeline must paint the save action disabled"
        );
        assert_eq!(
            disabled_ink, t.muted,
            "the disabled label must use the readable muted role, not a faded kind ink"
        );
    }

    /// The literals the conversion pass moved into the catalog must not come back into the
    /// view. Every needle is assembled from fragments so this test cannot match itself.
    #[test]
    fn test_inspector_source_has_no_removed_literals() {
        let source = inspector_module_source();
        let removed = [
            concat!("URL copied to ", "clipboard"),
            concat!("Gained ", "Focus"),
            concat!("Lost ", "Focus"),
            concat!("Step ", "passed"),
            concat!("Unknown ", "result"),
            concat!("Confirm ", "termination"),
            concat!("Rule is not ", "valid:"),
            concat!("WINDOW ", "OPERATION"),
            concat!("HOTKEY ", "COMBINATION"),
            concat!("HIGH ", "PERFORMANCE"),
            concat!("POWER ", "SAVER"),
            concat!("WINDOWS ", "ALERT"),
            concat!("Default Windows notification ", "alert beep"),
            concat!("Application .exe or ", "window title"),
            concat!("Content to write... Tokens like ", "{ProcessName}"),
            concat!("\"REC", "ORD\""),
            concat!("● LISTEN", "ING..."),
            concat!("(0 = ", "infinite)"),
            concat!("\"Monitor", " #\""),
            concat!("\"W:", " \""),
            concat!("\"H:", " \""),
            concat!("Pres", "et: "),
            concat!("\"Pres", "et\""),
            concat!("\"TH", "EN\""),
            concat!("\"EL", "SE\""),
            concat!("EL", "IF {:02}"),
            concat!("\"PA", "SS\""),
            concat!("\"FA", "IL\""),
            concat!("Select Rule ", "Icon"),
            concat!("Image or ", "Exe"),
            concat!("Execu", "tables"),
            concat!("Audio ", "File"),
            concat!("Archive ", "Files"),
            concat!("All ", "Files"),
            concat!("{} ", "Archive"),
            concat!("sub_card_ghost\", parent_idx, ", "branch_label"),
            concat!("sub_test_res\", parent_idx, ", "branch_label"),
        ];
        for literal in removed {
            assert!(!source.contains(literal), "hardcoded UI literal is back: {literal}");
        }
    }

    /// Concatenation of the whole `inspector` module tree. The source guard must scan every
    /// file, and this list must keep matching the `mod` declarations or the guard silently
    /// covers less than the module does.
    fn inspector_module_source() -> String {
        let files = [
            ("inspector.rs", include_str!("inspector.rs")),
            ("inspector/sections.rs", include_str!("inspector/sections.rs")),
            ("inspector/trigger.rs", include_str!("inspector/trigger.rs")),
            ("inspector/conditions.rs", include_str!("inspector/conditions.rs")),
            ("inspector/pipeline.rs", include_str!("inspector/pipeline.rs")),
            ("inspector/cards.rs", include_str!("inspector/cards.rs")),
            ("inspector/dnd.rs", include_str!("inspector/dnd.rs")),
            ("inspector/actions.rs", include_str!("inspector/actions.rs")),
            ("inspector/tags.rs", include_str!("inspector/tags.rs")),
            ("inspector/process.rs", include_str!("inspector/process.rs")),
            ("inspector/hotkey.rs", include_str!("inspector/hotkey.rs")),
            ("inspector/schedule.rs", include_str!("inspector/schedule.rs")),
            ("inspector/summary.rs", include_str!("inspector/summary.rs")),
            ("inspector/actions/process.rs", include_str!("inspector/actions/process.rs")),
            ("inspector/actions/flow.rs", include_str!("inspector/actions/flow.rs")),
            ("inspector/actions/system.rs", include_str!("inspector/actions/system.rs")),
            ("inspector/actions/media.rs", include_str!("inspector/actions/media.rs")),
            ("inspector/actions/network.rs", include_str!("inspector/actions/network.rs")),
            ("inspector/actions/files.rs", include_str!("inspector/actions/files.rs")),
            ("inspector/actions/macro.rs", include_str!("inspector/actions/macro.rs")),
            ("inspector/actions/overlay.rs", include_str!("inspector/actions/overlay.rs")),
        ];

        // Self-check: one entry per `mod` declaration plus this root file, and no empty entry.
        let root_modules = include_str!("inspector.rs")
            .lines()
            .filter(|line| line.starts_with("mod ") && !line.starts_with("mod tests"))
            .count();
        let action_modules = include_str!("inspector/actions.rs")
            .lines()
            .filter(|line| line.starts_with("mod ") && !line.starts_with("mod tests"))
            .count();
        assert_eq!(
            files.len(),
            root_modules + action_modules + 1,
            "the guard file list must match the inspector module tree"
        );
        for (name, source) in &files {
            assert!(!source.is_empty(), "{name} is empty");
        }

        files.iter().map(|(_, source)| *source).collect()
    }
}
