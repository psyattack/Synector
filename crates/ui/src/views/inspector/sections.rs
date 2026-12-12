//! Ordered shell of the rule editor and the basic-info block.

use super::*;

pub(crate) fn quota_period_label(period: Option<QuotaPeriod>, loc: &synector_core::i18n::Strings) -> String {
    match period {
        None => loc.inspector_quota_period_total.to_string(),
        Some(QuotaPeriod::Minute) => loc.inspector_quota_period_minute.to_string(),
        Some(QuotaPeriod::Hour) => loc.inspector_quota_period_hour.to_string(),
        Some(QuotaPeriod::Day) => loc.inspector_quota_period_day.to_string(),
        Some(QuotaPeriod::Week) => loc.inspector_quota_period_week.to_string(),
        Some(QuotaPeriod::Month) => loc.inspector_quota_period_month.to_string(),
        Some(QuotaPeriod::Custom { .. }) => loc.inspector_quota_period_custom.to_string(),
    }
}

pub(crate) fn quota_unit_label(unit: QuotaUnit, loc: &synector_core::i18n::Strings) -> &'static str {
    match unit {
        QuotaUnit::Minutes => loc.inspector_quota_unit_minutes,
        QuotaUnit::Hours => loc.inspector_quota_unit_hours,
        QuotaUnit::Days => loc.inspector_quota_unit_days,
        QuotaUnit::Weeks => loc.inspector_quota_unit_weeks,
        QuotaUnit::Months => loc.inspector_quota_unit_months,
    }
}

/// Left-hand form label centred against a standard-height control row.
pub(crate) fn quota_form_label(ui: &mut Ui, text: &str, t: &Tokens) -> egui::Response {
    let row_h = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(
        vec2(58.0, row_h),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| widgets::hud(ui, text, t.muted),
    )
    .inner
}

impl InspectorSection {
    /// Heading of the section in the editor.
    pub(crate) fn label(self, loc: &synector_core::i18n::Strings) -> &'static str {
        match self {
            Self::Details => loc.inspector_eyebrow_rule_details,
            Self::Triggers => loc.inspector_eyebrow_trigger,
            Self::Conditions => loc.inspector_eyebrow_conditions,
            Self::Pipeline => loc.inspector_eyebrow_actions_pipeline,
        }
    }
}

/// One collapsible section heading: the chevron and the title. The whole row toggles the section.
fn render_section_disclosure(
    ui: &mut Ui,
    section: InspectorSection,
    collapsed: bool,
    loc: &synector_core::i18n::Strings,
    t: &Tokens,
) -> egui::Response {
    let row_h = 24.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
    let hovered = resp.hovered();
    let title_ink = if hovered { t.accent_ink } else { t.ink_strong };
    let chevron_ink = if hovered { t.accent_ink } else { t.muted };
    let chevron = if collapsed {
        egui_phosphor::regular::CARET_RIGHT
    } else {
        egui_phosphor::regular::CARET_DOWN
    };

    let p = ui.painter();
    p.text(
        pos2(rect.left() + 6.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        chevron,
        egui::FontId::new(11.0, theme::phosphor()),
        chevron_ink,
    );

    let title = p.layout_no_wrap(
        section.label(loc).to_string(),
        egui::FontId::new(15.5, theme::display()),
        title_ink,
    );
    let title_pos = pos2(rect.left() + 18.0, rect.center().y - title.size().y * 0.5);
    p.galley(title_pos, title, title_ink);

    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, section.label(loc)));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if collapsed {
            loc.inspector_tip_expand_section
        } else {
            loc.inspector_tip_collapse_section
        })
}

/// Paints one disclosure heading, applies a heading or footer-rail interaction and records the
/// heading top for the footer scroll-spy. Returns whether the section body must render this frame.
fn section_body_visible(
    ui: &mut Ui,
    state: &mut GuiState,
    section: InspectorSection,
    loc: &synector_core::i18n::Strings,
    t: &Tokens,
    anchors: &mut [Option<f32>; InspectorSection::COUNT],
) -> bool {
    let pending = state.inspector_sections.pending_scroll() == Some(section);
    let collapsed = state.inspector_sections.is_collapsed(section);
    let resp = render_section_disclosure(ui, section, collapsed, loc, t);
    anchors[section.index()] = Some(resp.rect.top());

    if resp.clicked() {
        state.inspector_sections.toggle(section);
    }
    if pending {
        state.inspector_sections.clear_scroll_request();
        state.inspector_sections.expand(section);
        // A rail click glides to the heading; the platform's motion permission collapses the
        // animation, and the chosen station stays highlighted while it travels.
        let seconds = theme::motion::duration(t.metrics().motion.base);
        let animation = if seconds > 0.0 {
            egui::style::ScrollAnimation::duration(seconds)
        } else {
            egui::style::ScrollAnimation::none()
        };
        ui.scroll_to_rect_animation(
            resp.rect,
            Some(egui::Align::Min),
            animation,
        );
    }

    !state.inspector_sections.is_collapsed(section)
}

/// Section at the top of the scroll viewport: the last heading above the viewport edge.
fn active_section(
    anchors: &[Option<f32>; InspectorSection::COUNT],
    viewport_top: f32,
) -> InspectorSection {
    let mut active = InspectorSection::Details;
    for section in InspectorSection::ALL {
        if anchors[section.index()].is_some_and(|top| top <= viewport_top + 1.0) {
            active = section;
        }
    }
    active
}

/// Footer rail of the rule editor: a map glyph and one station per section, connected like a metro
/// line. A station click reveals its section and queues a jump; the last chosen station stays
/// active until a manual scroll, which hands the highlight back to the section at the top of the
/// scroll (the last section once the scroll reaches the bottom).
pub(crate) fn render_section_rail(
    ui: &mut Ui,
    state: &mut GuiState,
    anchors: &[Option<f32>; InspectorSection::COUNT],
    scroll_viewport: Rect,
    content_size: egui::Vec2,
    scroll_offset: f32,
    t: &Tokens,
) {
    let loc = state.loc();
    let station = 22.0;
    ui.spacing_mut().item_spacing.x = 0.0;

    let (glyph_rect, glyph_resp) = ui.allocate_exact_size(vec2(18.0, station), Sense::hover());
    ui.painter().text(
        glyph_rect.center(),
        egui::Align2::CENTER_CENTER,
        egui_phosphor::regular::MAP_TRIFOLD,
        egui::FontId::new(13.0, theme::phosphor()),
        t.muted.gamma_multiply(0.8),
    );
    glyph_resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Label, true, loc.inspector_tip_sections)
    });
    glyph_resp.on_hover_text(loc.inspector_tip_sections);
    ui.add_space(8.0);

    let mut nodes: Vec<(InspectorSection, Rect, egui::Response)> =
        Vec::with_capacity(InspectorSection::COUNT);
    for section in InspectorSection::ALL {
        let (rect, resp) = ui.allocate_exact_size(vec2(station, station), Sense::click());
        nodes.push((section, rect, resp));
        ui.add_space(6.0);
    }

    if let Some(section) = nodes
        .iter()
        .find(|(_, _, resp)| resp.clicked())
        .map(|(section, _, _)| *section)
    {
        state.inspector_sections.request_scroll(section);
    }

    // A wheel or scrollbar scroll takes the highlight back from the last chosen station.
    let manual_scroll = ui.input(|i| {
        i.smooth_scroll_delta.y != 0.0
            || i.key_pressed(egui::Key::PageUp)
            || i.key_pressed(egui::Key::PageDown)
            || i.key_pressed(egui::Key::Home)
            || i.key_pressed(egui::Key::End)
            || (i.pointer.any_down()
                && i.pointer.hover_pos().is_some_and(|p| {
                    p.x > scroll_viewport.right() - 1.0
                        && p.x <= scroll_viewport.right() + 24.0
                        && scroll_viewport.y_range().contains(p.y)
                }))
    });
    if manual_scroll {
        state.inspector_sections.clear_selected();
    }

    let content_fits = content_size.y <= scroll_viewport.height() + 0.5;
    let at_bottom = !content_fits
        && scroll_offset >= (content_size.y - scroll_viewport.height()).max(0.0) - 1.0;
    let spy = if at_bottom {
        *InspectorSection::ALL.last().unwrap_or(&InspectorSection::Details)
    } else {
        active_section(anchors, scroll_viewport.top())
    };
    let active = state
        .inspector_sections
        .pending_scroll()
        .or_else(|| state.inspector_sections.selected())
        .unwrap_or(spy);

    if let (Some((_, first, _)), Some((_, last, _))) = (nodes.first(), nodes.last()) {
        ui.painter().hline(
            first.center().x..=last.center().x,
            first.center().y,
            Stroke::new(1.0, t.muted.gamma_multiply(0.3)),
        );
    }

    for (section, rect, resp) in &nodes {
        let is_active = *section == active;
        let is_hovered = resp.hovered();
        let (dot, ink) = if is_active {
            (3.4, t.accent_ink)
        } else if is_hovered {
            (3.0, t.ink)
        } else {
            (2.4, t.muted.gamma_multiply(0.8))
        };
        if is_active {
            ui.painter().circle_stroke(
                rect.center(),
                7.0,
                Stroke::new(1.0, t.accent_ink.gamma_multiply(0.45)),
            );
        } else if is_hovered {
            ui.painter().circle_stroke(
                rect.center(),
                6.0,
                Stroke::new(1.0, t.ink.gamma_multiply(0.3)),
            );
        }
        ui.painter().circle_filled(rect.center(), dot, ink);
        resp.clone()
            .on_hover_text(section.label(loc))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, section.label(loc)));
    }
}

pub(crate) fn render_rule_editor(
    ui: &mut Ui,
    state: &mut GuiState,
    rule: &mut Rule,
    t: &Tokens,
    section_anchors: &mut [Option<f32>; InspectorSection::COUNT],
) {
    state.inspector_sections.begin_rule(&rule.id);
    state.ensure_processes();

    let scrollbar_w = ui.spacing().scroll.bar_width + ui.spacing().scroll.bar_inner_margin + ui.spacing().scroll.bar_outer_margin;
    let right_m = (20.0 - scrollbar_w).max(0.0).round() as i8;

    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 20,
            right: right_m,
            top: 14,
            bottom: 20,
        })
        .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_max_width(ui.available_width());
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.set_max_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 12.0;

            // 1. Basic Info & Icon Avatar
            let loc = state.loc();
            let is_manual = rule.triggers.is_empty();

            let details_open = section_body_visible(ui, state, InspectorSection::Details, loc, t, section_anchors);
            if details_open {
                egui::Frame::new()
                    .fill(t.sunken)
                    .stroke(t.hairline())
                    .corner_radius(t.card_corner())
                    .inner_margin(egui::Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_max_width(ui.available_width());
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;

                                // Interactive Icon Avatar Box (38x38)
                                let icon_box_size = vec2(38.0, 38.0);
                                let (icon_rect, icon_resp) = ui.allocate_exact_size(icon_box_size, Sense::click());
                                let is_hovered = icon_resp.hovered();
                                let has_custom_icon = rule.custom_icon.is_some();

                                {
                                    let p = ui.painter();
                                    p.rect_filled(icon_rect, t.chip_corner(), if is_hovered { t.sunken } else { t.bg });
                                    // The tile wears the same border as the name field beside it at
                                    // rest, and the accent ink on hover.
                                    let stroke = if is_hovered {
                                        Stroke::new(t.metrics().hairline_w, t.accent_ink)
                                    } else {
                                        t.field_stroke()
                                    };
                                    p.rect_stroke(icon_rect, t.chip_corner(), stroke, egui::StrokeKind::Inside);
                                }

                                let mut rendered = false;
                                if let Some(icon) = &rule.custom_icon {
                                    if let Some(tex) = state.icon_cache.get_rule_icon(ui.ctx(), icon) {
                                        let size = tex.resolution_vec2();
                                        let max_dim = size.x.max(size.y).max(1.0);
                                        let scale = 26.0 / max_dim;
                                        let render_size = vec2((size.x * scale).round().max(1.0), (size.y * scale).round().max(1.0));
                                        let img_rect = Rect::from_center_size(icon_rect.center(), render_size);
                                        ui.painter().image(tex.id(), img_rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
                                        rendered = true;
                                    }
                                }
                                if !rendered {
                                    let glyph = crate::views::rule_summary::default_icon_glyph(rule);
                                    ui.painter().text(icon_rect.center(), egui::Align2::CENTER_CENTER, glyph, egui::FontId::new(18.0, theme::phosphor()), if is_hovered { t.accent_ink } else { t.ink_strong });
                                }

                                let icon_tooltip = match &rule.custom_icon {
                                    Some(icon) if !icon.name.is_empty() => {
                                        format!("{}: {}\n{}", loc.inspector_icon_custom_label, icon.name, loc.inspector_icon_reset_tip)
                                    }
                                    Some(_) => format!("{}\n{}", loc.inspector_icon_custom_label, loc.inspector_icon_reset_tip),
                                    None => format!("{}\n{}", loc.inspector_icon_default_label, loc.inspector_icon_browse_tip),
                                };
                                let icon_resp = icon_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(icon_tooltip);
                                icon_resp.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::Role::Button,
                                        true,
                                        if has_custom_icon {
                                            loc.inspector_icon_reset_tip
                                        } else {
                                            loc.inspector_icon_browse_tip
                                        },
                                    )
                                });

                                // A custom icon is removed by hovering the tile: it dims under a
                                // scrim with a centred reset glyph, and a click clears the icon. The
                                // old trailing reset button reserved a fixed slice of the row while
                                // the real button was wider, so it pushed the name field past the
                                // card's right padding and broke the row for every rule that had a
                                // custom icon.
                                if has_custom_icon && is_hovered {
                                    let p = ui.painter();
                                    p.rect_filled(icon_rect, t.chip_corner(), theme::scrim(t, 0.35));
                                    p.text(
                                        icon_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE,
                                        egui::FontId::new(16.0, theme::phosphor()),
                                        t.ink_strong,
                                    );
                                }

                                if icon_resp.clicked() {
                                    if has_custom_icon {
                                        rule.custom_icon = None;
                                    } else if let Some(picked) = rfd::FileDialog::new()
                                        .set_title(loc.inspector_dialog_icon_title)
                                        .add_filter(loc.inspector_dialog_filter_image_exe, &["exe", "ico", "png", "jpg", "jpeg", "dll"])
                                        .pick_file()
                                    {
                                        match synector_platform::rule_icon::capture_from_path(&picked) {
                                            Ok(icon) => {
                                                rule.custom_icon = Some(icon);
                                                // A manual icon is the user's choice: leaving the
                                                // automatic process icon on would overwrite it on the
                                                // next run.
                                                rule.auto_process_icon = false;
                                            }
                                            Err(_) => state.set_toast(loc.toast_icon_capture_failed),
                                        }
                                    }
                                }
                                if icon_resp.secondary_clicked() && rule.custom_icon.is_some() {
                                    rule.custom_icon = None;
                                }

                                // Name Input taking the remaining width: no trailing control reserves
                                // a slice of the row any more, so the field fills the card's inset.
                                ui.add(
                                    egui::TextEdit::singleline(&mut rule.name)
                                        .hint_text(loc.rules_default_new_name)
                                        .desired_width(ui.available_width())
                                        .min_size(vec2(0.0, 38.0))
                                        .font(egui::FontId::new(14.0, theme::semibold()))
                                        .align(egui::Align2::LEFT_CENTER)
                                        .margin(vec2(10.0, 9.0)),
                                );
                            });

                            // Tag Manager (Replaces removed description field)
                            render_inspector_tag_section(ui, state, rule, loc, t);

                            // Run behaviour: the cooldown and the execution cap share one panel, so the
                            // two rate controls fill the row instead of each trailing an empty stretch
                            // of the card. The run switches share the left column with the cooldown.
                            let mut reset_clicked = false;
                            // The switches and the run limits sit inside "Rule details" already, so the
                            // block keeps the card's own rhythm and gets no outline of its own: a
                            // second border there read as a card nested in a card.
                            egui::Frame::new()
                                .inner_margin(egui::Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    // Every control in the panel uses the same height so the labels and
                                    // the fields line up vertically.
                                    ui.spacing_mut().interact_size.y = theme::framed_control_height(ui);
                                    ui.columns(2, |cols| {
                                        // Left: the rule's switches.
                                        widgets::checkbox_group(&mut cols[0], |ui| {
                                            ui.checkbox(&mut rule.auto_process_icon, loc.inspector_icon_auto_process)
                                                .on_hover_text(loc.inspector_icon_auto_process_tip);
                                            ui.checkbox(&mut rule.stop_on_error, loc.inspector_field_stop_on_error)
                                                .on_hover_text(loc.inspector_field_stop_on_error_tip);
                                            if is_manual {
                                                rule.is_enabled = true;
                                            }
                                            let cb = egui::Checkbox::new(&mut rule.is_enabled, loc.inspector_checkbox_rule_active);
                                            let resp = ui.add_enabled(!is_manual, cb);
                                            if is_manual {
                                                resp.on_disabled_hover_text(loc.inspector_checkbox_rule_active_manual_tip);
                                            }
                                        });

                                        // Right: the run limits, each switched on by its own compact
                                        // checkbox and configured on the rows below. Both toggles borrow
                                        // the run switches' 4 px group rhythm, so the two columns read
                                        // with the same checkbox spacing. A zero cooldown is the
                                        // model's "off", so the checkbox reads the value itself instead
                                        // of storing a second flag.
                                        let mut has_cooldown = rule.cooldown_seconds > 0.0;
                                        let cooldown_changed = widgets::checkbox_group(&mut cols[1], |ui| {
                                            ui.checkbox(&mut has_cooldown, loc.inspector_field_cooldown).changed()
                                        });
                                        if cooldown_changed {
                                            rule.cooldown_seconds = if has_cooldown { 5.0 } else { 0.0 };
                                        }
                                        if rule.cooldown_seconds > 0.0 {
                                            cols[1].horizontal(|ui| {
                                                let cooldown_label = quota_form_label(ui, loc.inspector_field_cooldown, t);
                                                // The model stores any finite non-negative cooldown
                                                // (`validate_rules`), so the field must not impose a
                                                // lower cap than the CLI/daemon accept.
                                                widgets::duration_secs_f64(ui, loc, "rule_cooldown", &mut rule.cooldown_seconds, 0.0..=f64::MAX)
                                                    .labelled_by(cooldown_label.id);
                                            });
                                        }

                                        // Execution quota: the limit and the period its counter resets on.
                                        let mut has_quota = rule.max_executions.is_some();
                                        let quota_changed = widgets::checkbox_group(&mut cols[1], |ui| {
                                            ui.checkbox(&mut has_quota, loc.inspector_field_max_executions).changed()
                                        });
                                        if quota_changed {
                                            if has_quota {
                                                rule.max_executions = Some(10);
                                            } else {
                                                rule.max_executions = None;
                                                rule.quota_period = None;
                                                rule.clear_quota_runtime();
                                            }
                                        }

                                        if rule.max_executions.is_some() {
                                            cols[1].horizontal(|ui| {
                                                let limit_label = quota_form_label(ui, loc.inspector_quota_limit, t);
                                                if let Some(limit) = &mut rule.max_executions {
                                                    ui.add(
                                                        egui::DragValue::new(limit)
                                                            .range(1..=100_000)
                                                            .suffix(" runs"),
                                                    )
                                                    .labelled_by(limit_label.id);
                                                }
                                            });

                                            cols[1].horizontal(|ui| {
                                                let period_label = quota_form_label(ui, loc.inspector_quota_period, t);
                                                let mut period = rule.quota_period;
                                                let period_combo = egui::ComboBox::from_id_salt("inspector_quota_period")
                                                    .selected_text(quota_period_label(period, loc))
                                                    // The combo takes the rest of the half column.
                                                    .width((ui.available_width() - 4.0).max(110.0))
                                                    // Seven full-height rows; the 200 px default would
                                                    // hide the last option below a scrollbar.
                                                    .height(300.0)
                                                    .show_ui(ui, |ui| {
                                                        ui.selectable_value(&mut period, None, loc.inspector_quota_period_total);
                                                        ui.selectable_value(&mut period, Some(QuotaPeriod::Minute), loc.inspector_quota_period_minute);
                                                        ui.selectable_value(&mut period, Some(QuotaPeriod::Hour), loc.inspector_quota_period_hour);
                                                        ui.selectable_value(&mut period, Some(QuotaPeriod::Day), loc.inspector_quota_period_day);
                                                        ui.selectable_value(&mut period, Some(QuotaPeriod::Week), loc.inspector_quota_period_week);
                                                        ui.selectable_value(&mut period, Some(QuotaPeriod::Month), loc.inspector_quota_period_month);
                                                        ui.selectable_value(
                                                            &mut period,
                                                            Some(QuotaPeriod::Custom { value: 1, unit: QuotaUnit::Hours }),
                                                            loc.inspector_quota_period_custom,
                                                        );
                                                    });
                                                period_combo.response.labelled_by(period_label.id);
                                                rule.quota_period = period;
                                            });

                                            if let Some(QuotaPeriod::Custom { value, unit }) = &mut rule.quota_period {
                                                cols[1].horizontal(|ui| {
                                                    let window_label = quota_form_label(ui, loc.inspector_quota_period, t)
                                                        .on_hover_text(loc.inspector_quota_custom_tip);
                                                    ui.add(
                                                        egui::DragValue::new(value)
                                                            .range(1..=100_000)
                                                            .speed(1.0),
                                                    )
                                                    .labelled_by(window_label.id);
                                                    egui::ComboBox::from_id_salt("inspector_quota_unit")
                                                        .selected_text(quota_unit_label(*unit, loc))
                                                        .width(64.0)
                                                        .height(220.0)
                                                        .show_ui(ui, |ui| {
                                                            for option in QuotaUnit::ALL {
                                                                ui.selectable_value(unit, option, quota_unit_label(option, loc));
                                                            }
                                                        })
                                                        .response
                                                        .labelled_by(window_label.id);
                                                });
                                            }
                                        }
                                    });

                                    // Footer across the panel: the remaining budget and the counter
                                    // reset, so a long status never has to fit a half column.
                                    if rule.max_executions.is_some() {
                                        ui.add_space(2.0);
                                        ui.separator();
                                        ui.add_space(2.0);
                                        let now = chrono::Local::now();
                                        let exhausted = rule.quota_exhausted(now);
                                        let limit = rule.max_executions.unwrap_or(0);
                                        let remaining = rule.quota_remaining(now).unwrap_or(0);
                                        let mut status = loc
                                            .inspector_runs_remaining
                                            .replacen("{}", &remaining.to_string(), 1)
                                            .replacen("{}", &limit.to_string(), 1);
                                        if exhausted {
                                            if let Some(reset) = rule.quota_next_reset(now) {
                                                status.push_str(" · ");
                                                status.push_str(
                                                    &loc.inspector_quota_resets_at
                                                        .replacen("{}", &reset.format("%H:%M").to_string(), 1),
                                                );
                                            }
                                        }
                                        ui.allocate_ui_with_layout(
                                            vec2(ui.available_width(), ui.spacing().interact_size.y),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.x = 8.0;
                                                // The counter reset is a bare glyph, not a framed
                                                // button: it only reacts to hover.
                                                let (reset_rect, reset_response) =
                                                    ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
                                                let reset_color = if reset_response.hovered() { t.accent_ink } else { t.faint };
                                                ui.painter().text(
                                                    reset_rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE,
                                                    egui::FontId::new(15.0, theme::phosphor()),
                                                    reset_color,
                                                );
                                                reset_response.widget_info(|| {
                                                    egui::WidgetInfo::labeled(
                                                        egui::Role::Button,
                                                        true,
                                                        loc.inspector_btn_reset,
                                                    )
                                                });
                                                let reset_response = reset_response
                                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                    .on_hover_text(loc.inspector_btn_reset);
                                                if reset_response.clicked() {
                                                    reset_clicked = true;
                                                }
                                                widgets::hud(ui, &status, if exhausted { t.warn } else { t.faint });
                                            },
                                        );
                                    }
                                });
                            if reset_clicked {
                                state.reset_rule_quota(rule);
                            }
                        });
                    });
            }

            ui.add_space(8.0);
            let triggers_open = section_body_visible(
                ui,
                state,
                InspectorSection::Triggers,
                loc,
                t,
                section_anchors,
            );
            if triggers_open {
                super::trigger::render_trigger_section(ui, state, rule, t);
            }

            ui.add_space(8.0);

            // 3. Pre-conditions (Section 03)
            let conditions_open = section_body_visible(
                ui,
                state,
                InspectorSection::Conditions,
                loc,
                t,
                section_anchors,
            );
            if conditions_open {
                render_conditions_section(ui, state, rule, t);
            }

            ui.add_space(8.0);

            // 4. Action Sequence Builder
            let pipeline_open = section_body_visible(
                ui,
                state,
                InspectorSection::Pipeline,
                loc,
                t,
                section_anchors,
            );
            if pipeline_open {
                let exec_opt = state.get_rule_execution_state(rule);
                let step_prefix = loc.inspector_step_prefix;
                let switch_to_hunter = {
                    let mut host = RulePipelineHost {
                        state,
                        t,
                        exec_opt,
                        switch_to_hunter: None,
                    };
                    render_action_pipeline(
                        ui,
                        &mut rule.actions,
                        "main_actions",
                        step_prefix,
                        t,
                        &mut host,
                    );
                    host.switch_to_hunter
                };
                if let Some(idx) = switch_to_hunter {
                    state.open_process_picker(crate::state::ProcessPickerTarget::Action(idx));
                }
            }

        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The scroll-spy picks the last section whose heading has passed the top of the viewport.
    #[test]
    fn test_active_section_follows_the_last_heading_above_the_viewport() {
        let anchors = [Some(100.0), Some(200.0), Some(300.0), Some(400.0)];
        assert_eq!(active_section(&anchors, 0.0), InspectorSection::Details);
        assert_eq!(active_section(&anchors, 198.0), InspectorSection::Details);
        assert_eq!(active_section(&anchors, 200.0), InspectorSection::Triggers);
        assert_eq!(active_section(&anchors, 298.0), InspectorSection::Triggers);
        assert_eq!(active_section(&anchors, 300.0), InspectorSection::Conditions);
        assert_eq!(active_section(&anchors, 400.0), InspectorSection::Pipeline);
        assert_eq!(active_section(&anchors, 900.0), InspectorSection::Pipeline);

        let empty: [Option<f32>; InspectorSection::COUNT] = [None; InspectorSection::COUNT];
        assert_eq!(active_section(&empty, 500.0), InspectorSection::Details);
    }
}
