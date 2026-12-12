//! Top-level and nested action cards.

use super::*;

/// One status badge of a card's top strip.
#[derive(Clone, Copy)]
pub(crate) struct CardStatusBadge {
    pub(crate) text: &'static str,
    pub(crate) color: Color32,
    pub(crate) tip: Option<&'static str>,
}

/// Presentation of one card's top strip: the type glyph, its name and an optional status badge.
pub(crate) struct CardHeaderMeta {
    pub(crate) glyph: &'static str,
    pub(crate) title: &'static str,
    pub(crate) ink: Color32,
    pub(crate) drag_tip: &'static str,
    pub(crate) status: Option<CardStatusBadge>,
}

/// Top strip shared by trigger, pre-condition and action cards: the drag grip, then the type glyph
/// and the name in the trigger card's voice, an optional status badge, a draggable stretch and the
/// caller's trailing controls. Returns whether the grip started a drag.
pub(crate) fn render_card_top_strip(
    ui: &mut Ui,
    meta: CardHeaderMeta,
    trailing: impl FnOnce(&mut Ui),
) -> bool {
    let mut drag_started = false;
    ui.horizontal(|ui| {
        ui.set_width(ui.available_width());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            trailing(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let grip = widgets::drag_handle(ui, meta.drag_tip);
                if grip.drag_started() {
                    drag_started = true;
                }
                ui.label(
                    egui::RichText::new(meta.glyph)
                        .family(theme::phosphor())
                        .size(16.0)
                        .color(meta.ink),
                );
                ui.add_space(4.0);
                widgets::hud(ui, meta.title, meta.ink);
                if let Some(status) = meta.status {
                    let badge = widgets::badge(ui, status.text, status.color);
                    if let Some(tip) = status.tip {
                        badge.on_hover_text(tip);
                    }
                }
                let empty_w = (ui.available_width() - 4.0).max(0.0);
                if empty_w > 0.0 {
                    let (_, strip) = ui.allocate_exact_size(
                        vec2(empty_w, theme::control_height(ui)),
                        Sense::click_and_drag(),
                    );
                    if strip.drag_started() {
                        drag_started = true;
                    }
                    if strip.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                }
            });
        });
    });
    drag_started
}

/// One running manual step test. The daemon-side `test_id` is what the stop button aborts; the
/// egui id it is stored under belongs to the card it runs on.
#[derive(Clone, Copy, Default)]
pub(crate) struct PendingStepTest {
    pub(crate) test_id: u64,
}

/// Temp-data id of a top-level step test's running focus.
pub(crate) fn step_test_result_id(idx: usize) -> Id {
    Id::unique(("test_step_res", idx))
}

/// Same id for one nested If/Else branch step. The salt is the ASCII branch key, so the id does
/// not change with the UI language.
pub(crate) fn sub_step_test_result_id(
    ui: &Ui,
    parent_idx: usize,
    branch_salt: &str,
    sub_idx: usize,
) -> Id {
    ui.scope_id()
        .with(("sub_test_res", parent_idx, branch_salt, sub_idx))
}

/// The running step test of this card, if any. Its presence drives both the execution focus and
/// the Play/Stop swap.
fn running_step_test(ui: &Ui, id: Id) -> Option<PendingStepTest> {
    ui.data(|data| data.get_temp::<PendingStepTest>(id))
}

pub(crate) fn render_infinite_macro_warning(ui: &mut Ui, state: &GuiState, t: &Tokens) {
    let loc = state.loc();
    ui.add_space(2.0);
    egui::Frame::new()
        .fill(t.warn.gamma_multiply(0.12))
        .stroke(Stroke::new(1.0, t.warn.gamma_multiply(0.4)))
        .corner_radius(t.card_corner())
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(egui_phosphor::regular::WARNING)
                        .font(egui::FontId::new(13.0, theme::phosphor()))
                        .color(t.warn),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(loc.inspector_infinite_macro_warning)
                        .family(theme::mono())
                        .size(11.0)
                        .color(t.warn),
                );
            });
        });
    ui.add_space(2.0);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_action_card(
    ui: &mut Ui,
    state: &GuiState,
    action: &mut Action,
    idx: usize,
    t: &Tokens,
    is_being_dragged: bool,
    is_executing: bool,
    is_dimmed: bool,
) -> PipelineCardOutcome {
    let loc = state.loc();
    // A running manual step test uses the same focus as the step the daemon is executing.
    let result_id = step_test_result_id(idx);
    let running_test = running_step_test(ui, result_id);
    let is_active = is_executing || running_test.is_some();
    let mut remove_clicked = false;
    let mut clone_clicked = false;
    let mut change_clicked = false;
    let mut drag_started = false;
    let mut step_tested_overlays = Vec::new();
    let mut fields_resp = ActionFieldsResponse::default();

    let ghost_id = ui.scope_id().with(("card_ghost", idx));
    let ghost_anim = theme::motion::animate_bool(ui.ctx(), ghost_id, is_being_dragged, t.metrics().motion.fast);

    let (fill, stroke) = if is_dimmed {
        (t.sunken.gamma_multiply(0.4), Stroke::new(1.0, t.muted.gamma_multiply(0.2)))
    } else if is_active {
        (t.sunken, Stroke::new(1.5, t.accent_ink))
    } else if ghost_anim > 0.001 {
        (
            t.sunken,
            Stroke::new(1.0, t.accent_ink.gamma_multiply(0.45 * ghost_anim)),
        )
    } else {
        (t.sunken, t.hairline())
    };

    let card_response = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(t.card_corner())
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_max_width(ui.available_width());
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.set_max_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.0;

                // 1. CARD TOP STRIP: drag grip, action glyph and name; controls on the far right.
                let status = if is_dimmed {
                    Some(CardStatusBadge {
                        text: loc.inspector_badge_unreachable,
                        color: t.warn.gamma_multiply(0.8),
                        tip: Some(loc.inspector_badge_unreachable_tip),
                    })
                } else if is_active {
                    Some(CardStatusBadge {
                        text: loc.inspector_badge_executing_now,
                        color: t.accent_ink,
                        tip: None,
                    })
                } else if is_being_dragged {
                    Some(CardStatusBadge {
                        text: loc.inspector_badge_moving_step,
                        color: t.accent_ink,
                        tip: None,
                    })
                } else {
                    None
                };
                drag_started = render_card_top_strip(
                    ui,
                    CardHeaderMeta {
                        glyph: crate::views::rules_view::action_icon_glyph(action),
                        title: action_type_badge(action, loc),
                        ink: if is_dimmed {
                            t.muted
                        } else {
                            crate::views::catalogs::action::action_tint(action, t)
                        },
                        drag_tip: loc.inspector_tip_drag_step,
                        status,
                    },
                    |ui| {
                        if widgets::glyph_button(ui, Glyph::Close, loc.inspector_tip_remove_step).clicked() {
                            remove_clicked = true;
                        }

                        if widgets::glyph_button(ui, Glyph::Clone, loc.inspector_tip_clone_step).clicked() {
                            clone_clicked = true;
                        }

                        if widgets::glyph_button(ui, Glyph::Edit, loc.inspector_tip_change_step).clicked() {
                            change_clicked = true;
                        }

                        let (test_glyph, test_tip) = if running_test.is_some() {
                            (Glyph::Stop, loc.rules_btn_stop)
                        } else {
                            (Glyph::Play, loc.inspector_btn_test_step)
                        };
                        if widgets::glyph_button(ui, test_glyph, test_tip).clicked() {
                            if let Some(pending) = running_test {
                                // Stop works like a Test Run stop: the daemon aborts the action
                                // and the card drops its focus without waiting for the round-trip.
                                state.stop_step_test(pending.test_id);
                                ui.data_mut(|d| d.remove::<PendingStepTest>(result_id));
                            } else {
                                if let Action::Overlay { overlay_id, custom_overlay, .. } = action {
                                    step_tested_overlays.push(overlay_id.clone());
                                    if let Some(cust) = custom_overlay {
                                        step_tested_overlays.push(cust.id.clone());
                                    }
                                }
                                if let Action::Macro { events, speed, .. } = action {
                                    // A macro test replays locally in the GUI; the replay is the
                                    // feedback, so it paints no result badge.
                                    crate::macro_recorder::run_macro_test_safe(events.clone(), *speed);
                                } else {
                                    // The round-trip runs on the IPC worker; the card keeps the
                                    // execution focus until the completion reaches the next frame.
                                    let mut ctx = HashMap::new();
                                    ctx.insert("ProcessName".to_string(), "test.exe".to_string());
                                    ctx.insert("Timestamp".to_string(), chrono::Local::now().to_rfc3339());
                                    if let Some(daemon_test_id) = state.test_step(action, ctx, result_id) {
                                        ui.data_mut(|d| {
                                            d.insert_temp(result_id, PendingStepTest { test_id: daemon_test_id })
                                        });
                                    }
                                }
                            }
                        }
                    },
                );

                widgets::hrule(ui);

                let default_picker = crate::state::ProcessPickerTarget::Action(idx);

                // 2. CARD BODY: Full-width stacked parameter fields
                fields_resp = ui.add_enabled_ui(!is_being_dragged && !is_dimmed, |ui| {
                    render_action_parameter_fields(
                        ui,
                        state,
                        action,
                        idx,
                        default_picker,
                        t,
                        0,
                    )
                }).inner;
            });
        });

    let mut tested_overlay_ids = fields_resp.tested_overlay_ids;
    tested_overlay_ids.extend(step_tested_overlays);

    PipelineCardOutcome {
        remove_clicked,
        clone_clicked,
        change_clicked,
        expand_script: fields_resp.expand_script,
        expand_macro: fields_resp.expand_macro,
        expand_overlay: fields_resp.expand_overlay,
        expand_overlay_action: fields_resp.expand_overlay_action,
        drag_started,
        switch_to_hunter: fields_resp.switch_to_hunter,
        open_catalog_nested: fields_resp.open_catalog_nested,
        open_condition_catalog: fields_resp.open_condition_catalog,
        pick_target: fields_resp.pick_target,
        card_rect: card_response.response.rect,
        tested_overlay_ids,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_subaction_card(
    ui: &mut Ui,
    state: &GuiState,
    sub_act: &mut Action,
    parent_idx: usize,
    sub_idx: usize,
    branch_salt: &str,
    default_picker: crate::state::ProcessPickerTarget,
    is_being_dragged: bool,
    is_dimmed: bool,
    can_remove: bool,
    t: &Tokens,
    depth: usize,
) -> PipelineCardOutcome {
    let loc = state.loc();
    let result_id = sub_step_test_result_id(ui, parent_idx, branch_salt, sub_idx);
    let mut remove_clicked = false;
    let mut clone_clicked = false;
    let mut change_clicked = false;
    let mut drag_started = false;
    let mut step_tested_overlays = Vec::new();
    let type_badge = action_type_badge(sub_act, loc);

    let mut fields_resp = ActionFieldsResponse::default();

    let ghost_id = ui.scope_id().with(("sub_card_ghost", parent_idx, branch_salt, sub_idx));
    let ghost_anim = theme::motion::animate_bool(ui.ctx(), ghost_id, is_being_dragged, t.metrics().motion.fast);

    let is_overlay_active = match sub_act {
        Action::Overlay { overlay_id, custom_overlay, .. } => {
            let ov_id = custom_overlay.as_ref().map(|o| o.id.as_str()).unwrap_or(overlay_id.as_str());
            state.daemon_state.as_ref().is_some_and(|d| d.active_overlay_ids.contains(ov_id))
                || state.active_test_overlays.contains(ov_id)
        }
        _ => false,
    };
    // A running manual step test uses the same focus as an executing nested step.
    let running_test = running_step_test(ui, result_id);
    let is_active = is_overlay_active || running_test.is_some();

    let (fill, stroke) = if is_dimmed {
        (t.sunken.gamma_multiply(0.4), Stroke::new(1.0, t.muted.gamma_multiply(0.2)))
    } else if is_active {
        (t.bg, Stroke::new(1.5, t.accent_ink))
    } else if ghost_anim > 0.001 {
        (
            t.bg,
            Stroke::new(1.0, t.accent_ink.gamma_multiply(0.45 * ghost_anim)),
        )
    } else if depth > 0 {
        (t.bg, Stroke::new(1.0, t.line_strong.gamma_multiply(0.45)))
    } else {
        (t.sunken, t.hairline())
    };

    let card_response = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(t.card_corner())
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;

                // Sub-action top bar: drag grip, action glyph and name; controls on the far right.
                let status = if is_dimmed {
                    Some(CardStatusBadge {
                        text: loc.inspector_badge_unreachable,
                        color: t.warn.gamma_multiply(0.8),
                        tip: Some(loc.inspector_badge_unreachable_tip),
                    })
                } else if is_being_dragged {
                    Some(CardStatusBadge {
                        text: loc.inspector_badge_moving_step,
                        color: t.accent_ink,
                        tip: None,
                    })
                } else if is_active {
                    Some(CardStatusBadge {
                        text: loc.inspector_badge_executing_now,
                        color: t.accent_ink,
                        tip: None,
                    })
                } else {
                    None
                };
                drag_started = render_card_top_strip(
                    ui,
                    CardHeaderMeta {
                        glyph: crate::views::rules_view::action_icon_glyph(sub_act),
                        title: type_badge,
                        ink: if is_dimmed {
                            t.muted
                        } else {
                            crate::views::catalogs::action::action_tint(sub_act, t)
                        },
                        drag_tip: loc.inspector_tip_drag_step,
                        status,
                    },
                    |ui| {
                        if can_remove && widgets::glyph_button(ui, Glyph::Close, loc.inspector_tip_remove_step).clicked() {
                            remove_clicked = true;
                        }
                        if widgets::glyph_button(ui, Glyph::Clone, loc.inspector_tip_clone_step).clicked() {
                            clone_clicked = true;
                        }
                        if widgets::glyph_button(ui, Glyph::Edit, loc.inspector_tip_change_step).clicked() {
                            change_clicked = true;
                        }
                        let (test_glyph, test_tip) = if running_test.is_some() {
                            (Glyph::Stop, loc.rules_btn_stop)
                        } else {
                            (Glyph::Play, loc.inspector_btn_test_step)
                        };
                        if widgets::glyph_button(ui, test_glyph, test_tip).clicked() {
                            if let Some(pending) = running_test {
                                // Stop works like a Test Run stop: the daemon aborts the action
                                // and the card drops its focus without waiting for the round-trip.
                                state.stop_step_test(pending.test_id);
                                ui.data_mut(|d| d.remove::<PendingStepTest>(result_id));
                            } else {
                                if let Action::Overlay { overlay_id, custom_overlay, .. } = sub_act {
                                    step_tested_overlays.push(overlay_id.clone());
                                    if let Some(cust) = custom_overlay {
                                        step_tested_overlays.push(cust.id.clone());
                                    }
                                }
                                if let Action::Macro { events, speed, .. } = sub_act {
                                    // A macro test replays locally in the GUI; the replay is the
                                    // feedback, so it paints no result badge.
                                    crate::macro_recorder::run_macro_test_safe(events.clone(), *speed);
                                } else {
                                    // The round-trip runs on the IPC worker; the card keeps the
                                    // execution focus until the completion reaches the next frame.
                                    let mut ctx = std::collections::HashMap::new();
                                    ctx.insert("ProcessName".to_string(), "test.exe".to_string());
                                    ctx.insert("Timestamp".to_string(), chrono::Local::now().to_rfc3339());
                                    if let Some(daemon_test_id) = state.test_step(sub_act, ctx, result_id) {
                                        ui.data_mut(|d| {
                                            d.insert_temp(result_id, PendingStepTest { test_id: daemon_test_id })
                                        });
                                    }
                                }
                            }
                        }
                    },
                );

                widgets::hrule(ui);

                // Sub-action full parameter fields!
                fields_resp = ui.add_enabled_ui(!is_being_dragged && !is_dimmed, |ui| {
                    render_action_parameter_fields(
                        ui,
                        state,
                        sub_act,
                        parent_idx * 100 + sub_idx + 500,
                        default_picker,
                        t,
                        depth,
                    )
                }).inner;
            });
        });

    let mut tested_overlay_ids = fields_resp.tested_overlay_ids;
    tested_overlay_ids.extend(step_tested_overlays);

    PipelineCardOutcome {
        remove_clicked,
        clone_clicked,
        change_clicked,
        expand_script: fields_resp.expand_script,
        expand_macro: fields_resp.expand_macro,
        expand_overlay: fields_resp.expand_overlay,
        pick_target: fields_resp.pick_target,
        drag_started,
        card_rect: card_response.response.rect,
        tested_overlay_ids,
        ..Default::default()
    }
}
