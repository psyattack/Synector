//! Trigger section: one card per entry, an OR separator between cards, the shared add button and
//! every per-variant field.

use super::*;

/// What a card asked for. The list cannot be mutated while a card borrows it, so the section
/// applies the request after the loop.
enum TriggerCardAction {
    Remove(usize),
    Clone(usize),
    Change(usize),
}

#[derive(Default)]
struct TriggerCardOutcome {
    remove_clicked: bool,
    clone_clicked: bool,
    change_clicked: bool,
    run_clicked: bool,
    switch_to_hunter: bool,
}

/// The trigger section of the rule editor: one card per entry. An empty list is the on-demand
/// rule — it carries no card and runs only when the user starts it.
pub(crate) fn render_trigger_section(ui: &mut Ui, state: &mut GuiState, rule: &mut Rule, t: &Tokens) {
    let loc = state.loc();

    widgets::section_heading(ui, loc.inspector_eyebrow_trigger);

    let is_running = state.get_rule_execution_state(rule).is_some();
    let is_test_running = state.active_test_runs.contains_key(&rule.id);
    let is_stoppable = if rule.triggers.is_empty() {
        is_running
    } else {
        is_test_running
    };

    let mut deferred: Option<TriggerCardAction> = None;
    let mut switch_trigger_to_hunter: Option<usize> = None;
    let mut run_clicked = false;

    for index in 0..rule.triggers.len() {
        if index > 0 {
            render_trigger_or_connector(ui, loc, t);
        }

        let outcome = render_trigger_card(
            ui,
            state,
            &mut rule.triggers[index],
            &rule.id,
            is_stoppable,
            loc,
            t,
        );

        if outcome.remove_clicked {
            deferred = Some(TriggerCardAction::Remove(index));
        }
        if outcome.clone_clicked {
            deferred = Some(TriggerCardAction::Clone(index));
        }
        if outcome.change_clicked {
            deferred = Some(TriggerCardAction::Change(index));
        }
        if outcome.run_clicked {
            run_clicked = true;
        }
        if outcome.switch_to_hunter {
            switch_trigger_to_hunter = Some(index);
        }
    }

    if render_full_width_action_button(ui, loc.inspector_triggers_btn_add, "", t) {
        state.open_trigger_catalog(None);
    }

    if run_clicked {
        if is_stoppable {
            state.stop_rule_execution(&rule.id);
        } else {
            state.test_run_rule(&rule.id);
        }
    }
    match deferred {
        Some(TriggerCardAction::Remove(index)) => {
            if index < rule.triggers.len() {
                rule.triggers.remove(index);
            }
        }
        Some(TriggerCardAction::Clone(index)) => {
            if let Some(trigger) = rule.triggers.get(index).cloned() {
                rule.triggers.insert(index + 1, trigger);
            }
        }
        Some(TriggerCardAction::Change(index)) => state.open_trigger_catalog(Some(index)),
        None => {}
    }
    if let Some(index) = switch_trigger_to_hunter {
        state.open_process_picker(crate::state::ProcessPickerTarget::Trigger(index));
    }
}

/// One trigger card. The header row matches a pipeline step exactly — title, then the controls
/// trailing in one row: Test Run / Stop, Edit, Clone, Close.
fn render_trigger_card(
    ui: &mut Ui,
    state: &mut GuiState,
    trigger: &mut Trigger,
    rule_id: &str,
    is_stoppable: bool,
    loc: &'static synector_core::i18n::Strings,
    t: &Tokens,
) -> TriggerCardOutcome {
    let mut outcome = TriggerCardOutcome::default();
    let (glyph, title, glyph_color) = trigger_meta(trigger, loc, t);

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
                    ui.label(
                        egui::RichText::new(glyph)
                            .family(theme::phosphor())
                            .size(16.0)
                            .color(glyph_color),
                    );
                    ui.add_space(4.0);
                    // The trigger name wears the same HUD voice as the STEP / CONDITION labels.
                    widgets::hud(ui, title, t.accent_ink);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::glyph_button(ui, Glyph::Close, loc.inspector_tip_remove_step).clicked() {
                            outcome.remove_clicked = true;
                        }
                        if widgets::glyph_button(ui, Glyph::Clone, loc.inspector_tip_clone_step).clicked() {
                            outcome.clone_clicked = true;
                        }
                        if widgets::glyph_button(ui, Glyph::Edit, loc.inspector_tip_change_trigger).clicked() {
                            outcome.change_clicked = true;
                        }
                        let run_glyph = if is_stoppable { Glyph::Stop } else { Glyph::Play };
                        let run_tip = if is_stoppable { loc.rules_btn_stop } else { loc.rules_btn_test_run };
                        if widgets::glyph_button(ui, run_glyph, run_tip).clicked() {
                            outcome.run_clicked = true;
                        }
                    });
                });

                widgets::hrule(ui);

                outcome.switch_to_hunter = render_trigger_body(ui, state, trigger, rule_id, loc, t);
            });
        });

    outcome
}

/// OR separator between two trigger cards. It reuses the pre-condition connector geometry, but the
/// operator is fixed text: every entry starts the same pipeline, so there is nothing to choose.
fn render_trigger_or_connector(ui: &mut Ui, loc: &'static synector_core::i18n::Strings, t: &Tokens) {
    ui.add_space(2.0);
    let avail_w = ui.available_width();
    let galley = widgets::caps(ui, loc.inspector_trigger_or, theme::HUD_SIZE, theme::mono_bold(), theme::BUTTON_SPACING, t.ink);
    let cells_w = (galley.size().x + 24.0).max(theme::control_height(ui));
    let side_w = ((avail_w - cells_w - 12.0) * 0.5).max(12.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;

        let (rect_left, _) = ui.allocate_exact_size(vec2(side_w, theme::control_height(ui)), Sense::hover());
        ui.painter().line_segment(
            [pos2(rect_left.left(), rect_left.center().y), pos2(rect_left.right(), rect_left.center().y)],
            Stroke::new(1.0, t.muted.gamma_multiply(0.25)),
        );

        let (label_rect, label_resp) =
            ui.allocate_exact_size(galley.size(), Sense::hover());
        widgets::paint_centred(ui, label_rect, galley, t.muted);
        label_resp.on_hover_text(loc.inspector_trigger_or_tip);

        let rem_w = (ui.available_width() - 2.0).max(0.0);
        if rem_w > 0.0 {
            let (rect_right, _) = ui.allocate_exact_size(vec2(rem_w, theme::control_height(ui)), Sense::hover());
            ui.painter().line_segment(
                [pos2(rect_right.left(), rect_right.center().y), pos2(rect_right.right(), rect_right.center().y)],
                Stroke::new(1.0, t.muted.gamma_multiply(0.25)),
            );
        }
    });
    ui.add_space(2.0);
}

/// Glyph, short label and tint of one entry for the card header.
fn trigger_meta(
    trigger: &Trigger,
    loc: &'static synector_core::i18n::Strings,
    t: &Tokens,
) -> (&'static str, &'static str, Color32) {
    match trigger {
        Trigger::Process { .. } => (egui_phosphor::regular::CPU, loc.inspector_trigger_process, t.good),
        Trigger::WindowFocus { .. } => (egui_phosphor::regular::APP_WINDOW, loc.inspector_trigger_window, t.accent_ink),
        Trigger::Schedule { schedule_type, .. } => match schedule_type {
            ScheduleType::AppStartup => (egui_phosphor::regular::ROCKET_LAUNCH, loc.inspector_schedule_app_start, t.good),
            ScheduleType::AppShutdown => (egui_phosphor::regular::POWER, loc.inspector_schedule_app_close, t.warn),
            ScheduleType::Interval => (egui_phosphor::regular::TIMER, loc.inspector_sched_tab_interval, t.accent_ink),
            ScheduleType::Daily => (egui_phosphor::regular::CALENDAR, loc.inspector_sched_tab_daily, t.good),
            ScheduleType::OneShot => (egui_phosphor::regular::CALENDAR_CHECK, loc.inspector_sched_tab_specific, t.muted),
            ScheduleType::Monthly => (egui_phosphor::regular::CALENDAR_BLANK, loc.inspector_sched_tab_monthly, t.accent_ink),
        },
        Trigger::SystemEvent { event_type, .. } => {
            let meta = system_event_meta(*event_type, loc, t);
            (meta.glyph, meta.label, meta.tint)
        }
        Trigger::ResourceThreshold { .. } => (egui_phosphor::regular::CHART_LINE, loc.inspector_trigger_resource, t.warn),
        Trigger::GlobalHotkey { .. } => (egui_phosphor::regular::KEYBOARD, loc.inspector_trigger_hotkey, t.accent_ink),
        Trigger::FileWatcher { .. } => (egui_phosphor::regular::FILE, loc.inspector_trigger_file, t.accent_ink),
        Trigger::Webhook { .. } => (egui_phosphor::regular::GLOBE, loc.inspector_trigger_webhook, t.good),
    }
}

/// The per-variant fields of one card. Returns whether the process picker must open for this
/// entry.
fn render_trigger_body(
    ui: &mut Ui,
    state: &mut GuiState,
    trigger: &mut Trigger,
    rule_id: &str,
    loc: &'static synector_core::i18n::Strings,
    t: &Tokens,
) -> bool {
    let mut switch_trigger_to_hunter = false;

    match trigger {
        Trigger::Process { process_name, match_mode, single_instance, event } => {
            widgets::hud(ui, loc.inspector_field_target_process, t.muted);
            if render_process_name_row(ui, loc, process_name, loc.inspector_field_target_process_hint) {
                switch_trigger_to_hunter = true;
            }

            ui.add_space(6.0);
            widgets::hud(ui, loc.inspector_process_event, t.muted);
            let event_options = [
                (ProcessTriggerEvent::Started, Cell::new(loc.inspector_process_event_start, "")),
                (ProcessTriggerEvent::Exited, Cell::new(loc.inspector_process_event_exit, "")),
            ];
            widgets::cells(ui, event, &event_options);

            ui.add_space(6.0);
            widgets::hud(ui, loc.inspector_field_match_mode, t.muted);
            let match_options = [
                (ProcessMatchMode::Exact, Cell::new(loc.inspector_match_tab_exact, "")),
                (ProcessMatchMode::Wildcard, Cell::new(loc.inspector_match_tab_wildcard, "")),
                (ProcessMatchMode::Regex, Cell::new(loc.inspector_match_tab_regex, "")),
            ];
            widgets::cells(ui, match_mode, &match_options);

            ui.add_space(6.0);
            widgets::checkbox(ui, single_instance, loc.inspector_checkbox_single_instance);
        }

        Trigger::WindowFocus { process_name, on_focus_gained, on_focus_lost } => {
            widgets::hud(ui, loc.inspector_field_target_process, t.muted);
            if render_process_name_row(ui, loc, process_name, loc.inspector_field_target_process_hint) {
                switch_trigger_to_hunter = true;
            }

            ui.add_space(4.0);
            widgets::hud(ui, loc.inspector_field_sys_event_type, t.muted);
            widgets::checkbox_group(ui, |ui| {
                widgets::checkbox_row(ui, |ui| {
                    if ui.checkbox(on_focus_gained, loc.inspector_focus_gained).changed()
                        && !*on_focus_gained && !*on_focus_lost
                    {
                        *on_focus_lost = true;
                    }
                    if ui.checkbox(on_focus_lost, loc.inspector_focus_lost).changed()
                        && !*on_focus_lost && !*on_focus_gained
                    {
                        *on_focus_gained = true;
                    }
                });
            });
        }

        Trigger::Schedule { schedule_type, interval_sec, daily_time, days_of_week, day_of_month, target_datetime, exact_time } => {
            match schedule_type {
                ScheduleType::AppStartup | ScheduleType::AppShutdown => {
                    let mut is_startup = *schedule_type == ScheduleType::AppStartup;
                    let options = [
                        (true, Cell::new(loc.inspector_schedule_app_start, "")),
                        (false, Cell::new(loc.inspector_schedule_app_close, "")),
                    ];
                    if widgets::cells(ui, &mut is_startup, &options) {
                        *schedule_type = if is_startup { ScheduleType::AppStartup } else { ScheduleType::AppShutdown };
                    }
                    ui.add_space(4.0);

                    if *schedule_type == ScheduleType::AppStartup {
                        render_trigger_info_frame(
                            ui,
                            egui_phosphor::regular::ROCKET_LAUNCH,
                            loc.inspector_schedule_app_start_desc,
                            t.good,
                            t,
                        );
                    } else {
                        render_trigger_info_frame(
                            ui,
                            egui_phosphor::regular::POWER,
                            loc.inspector_schedule_app_close_desc,
                            t.warn,
                            t,
                        );
                    }
                }
                _ => {
                    render_schedule_trigger(
                        ui,
                        loc,
                        *schedule_type,
                        interval_sec,
                        daily_time,
                        days_of_week,
                        day_of_month,
                        target_datetime,
                        exact_time,
                        t,
                    );
                }
            }
        }

        Trigger::SystemEvent { event_type, .. } => {
            render_system_event_pair_toggle(ui, event_type, loc, t);
            let meta = system_event_meta(*event_type, loc, t);
            render_trigger_info_frame(ui, meta.glyph, meta.description, meta.tint, t);
        }
        Trigger::ResourceThreshold { process_name, cpu_percent, ram_mb, duration_sec } => {
            widgets::hud(ui, loc.inspector_field_target_process, t.muted);
            if render_process_name_row(ui, loc, process_name, loc.inspector_hint_process_executable) {
                switch_trigger_to_hunter = true;
            }

            ui.add_space(6.0);
            widgets::checkbox_row(ui, |ui| {
                let mut has_cpu = cpu_percent.is_some();
                if ui.checkbox(&mut has_cpu, loc.inspector_cond_res_cpu).changed() {
                    *cpu_percent = if has_cpu { Some(80.0) } else { None };
                }
                if let Some(cpu) = cpu_percent {
                    ui.add(egui::DragValue::new(cpu).range(1.0..=100.0).suffix("%"));
                }

                ui.add_space(10.0);
                let mut has_mem = ram_mb.is_some();
                if ui.checkbox(&mut has_mem, loc.inspector_cond_res_ram).changed() {
                    *ram_mb = if has_mem { Some(1024) } else { None };
                }
                if let Some(mem) = ram_mb {
                    ui.add(egui::DragValue::new(mem).range(10..=65536).suffix(" MB"));
                }
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                widgets::hud(ui, loc.inspector_cond_res_duration, t.muted);
                widgets::duration_secs_u64(ui, loc, "trigger_res_duration", duration_sec, 1.0..=3600.0);
            });
        }

        Trigger::GlobalHotkey { key_combination, hold_mode, repeat_while_held } => {
            render_hotkey_trigger_fields(ui, key_combination, hold_mode, repeat_while_held, loc, t);
        }
        Trigger::FileWatcher { folder_path, filter_extension, on_created, on_modified, on_deleted } => {
            widgets::hud(ui, loc.inspector_field_watch_path, t.muted);
            ui.horizontal(|ui| {
                ui.set_width(ui.available_width());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::button(ui, loc.inspector_btn_choose_file, Kind::Secondary, 0.0).clicked() {
                        if let Some(f) = rfd::FileDialog::new().pick_file() {
                            *folder_path = f.to_string_lossy().to_string();
                        }
                    }
                    if widgets::button(ui, loc.inspector_btn_choose_folder, Kind::Secondary, 0.0).clicked() {
                        if let Some(f) = rfd::FileDialog::new().pick_folder() {
                            *folder_path = f.to_string_lossy().to_string();
                        }
                    }
                    ui.add(
                        egui::TextEdit::singleline(folder_path)
                            .hint_text(loc.inspector_hint_watch_path)
                            .desired_width(ui.available_width())
                            .min_size(vec2(0.0, theme::control_height(ui)))
                            .align(egui::Align2::LEFT_CENTER)
                            .margin(vec2(10.0, 8.0)),
                    );
                });
            });

            ui.add_space(4.0);
            widgets::hud(ui, loc.inspector_field_filter_ext, t.muted);
            let mut ext = filter_extension.clone().unwrap_or_default();
            let max_w = ui.available_width().min(240.0);
            if ui.add(
                egui::TextEdit::singleline(&mut ext)
                    .hint_text(loc.inspector_hint_filter_ext)
                    .desired_width(max_w)
                    .min_size(vec2(0.0, theme::control_height(ui)))
                    .align(egui::Align2::LEFT_CENTER)
                    .margin(vec2(10.0, 8.0)),
            ).changed() {
                *filter_extension = if ext.trim().is_empty() { None } else { Some(ext.trim().to_string()) };
            }

            ui.add_space(4.0);
            widgets::checkbox_group(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(on_created, loc.inspector_file_event_created);
                    ui.checkbox(on_modified, loc.inspector_file_event_modified);
                    ui.checkbox(on_deleted, loc.inspector_file_event_deleted);
                });
            });
        }

        Trigger::Webhook { endpoint_path } => {
            widgets::hud(ui, loc.inspector_field_webhook_endpoint, t.muted);
            ui.add(
                egui::TextEdit::singleline(endpoint_path)
                    .hint_text(loc.inspector_hint_webhook_endpoint)
                    .desired_width(ui.available_width())
                    .min_size(vec2(0.0, theme::control_height(ui)))
                    .align(egui::Align2::LEFT_CENTER)
                    .margin(vec2(10.0, 8.0)),
            );

            let endpoint_display = if endpoint_path.trim().is_empty() {
                rule_id
            } else {
                endpoint_path.as_str()
            };
            let full_url = format!("http://127.0.0.1:48123/api/v1/trigger/{}", endpoint_display.trim_start_matches('/'));

            ui.add_space(6.0);
            let url_label = egui::RichText::new(&full_url)
                .font(egui::FontId::new(12.0, theme::mono()))
                .color(t.accent_ink)
                .underline();
            let resp = ui.add(egui::Label::new(url_label).sense(egui::Sense::click()))
                .on_hover_text(loc.inspector_webhook_copy_url)
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                synector_platform::clipboard::copy_text_to_clipboard(ui.ctx(), &full_url);
                state.set_toast(loc.toast_url_copied);
            }
        }
    }

    switch_trigger_to_hunter
}

pub(crate) fn render_trigger_info_frame(ui: &mut Ui, glyph: &'static str, desc: &str, tint: Color32, t: &Tokens) {
    egui::Frame::new()
        .fill(t.bg)
        .stroke(t.hairline())
        .corner_radius(t.card_corner())
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(
                    egui::RichText::new(glyph)
                        .family(theme::phosphor())
                        .size(18.0)
                        .color(tint),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(desc)
                            .size(11.5)
                            .color(t.ink_strong),
                    ).wrap(),
                );
            });
        });
}

/// Glyph, short label, long description and accent tint of one system event.
#[derive(Clone, Copy)]
pub(crate) struct SystemEventMeta {
    pub(crate) glyph: &'static str,
    pub(crate) label: &'static str,
    pub(crate) description: &'static str,
    pub(crate) tint: Color32,
}

/// Single source of truth for the system-event presentation: the trigger header, the
/// trigger info card and the condition card all read this table.
pub(crate) fn system_event_meta(event_type: SystemEventType, loc: &synector_core::i18n::Strings, t: &Tokens) -> SystemEventMeta {
    match event_type {
        SystemEventType::SessionLock => SystemEventMeta {
            glyph: egui_phosphor::regular::LOCK,
            label: loc.inspector_sys_event_lock,
            description: loc.inspector_sys_event_desc_lock,
            tint: t.accent_ink,
        },
        SystemEventType::SessionUnlock => SystemEventMeta {
            glyph: egui_phosphor::regular::LOCK_OPEN,
            label: loc.inspector_sys_event_unlock,
            description: loc.inspector_sys_event_desc_unlock,
            tint: t.accent_ink,
        },
        SystemEventType::SystemSleep => SystemEventMeta {
            glyph: egui_phosphor::regular::MOON,
            label: loc.inspector_sys_event_sleep,
            description: loc.inspector_sys_event_desc_sleep,
            tint: t.accent_ink,
        },
        SystemEventType::SystemResume => SystemEventMeta {
            glyph: egui_phosphor::regular::SUN,
            label: loc.inspector_sys_event_resume,
            description: loc.inspector_sys_event_desc_resume,
            tint: t.good,
        },
        SystemEventType::PowerSourceAc => SystemEventMeta {
            glyph: egui_phosphor::regular::PLUG,
            label: loc.inspector_sys_event_ac,
            description: loc.inspector_sys_event_desc_ac,
            tint: t.good,
        },
        SystemEventType::PowerSourceBattery => SystemEventMeta {
            glyph: egui_phosphor::regular::BATTERY_CHARGING,
            label: loc.inspector_sys_event_battery,
            description: loc.inspector_sys_event_desc_battery,
            tint: t.warn,
        },
        SystemEventType::UserIdle => SystemEventMeta {
            glyph: egui_phosphor::regular::HOURGLASS,
            label: loc.inspector_sys_event_idle,
            description: loc.inspector_sys_event_desc_idle,
            tint: t.muted,
        },
        SystemEventType::UserActive => SystemEventMeta {
            glyph: egui_phosphor::regular::ACTIVITY,
            label: loc.inspector_sys_event_active,
            description: loc.inspector_sys_event_desc_active,
            tint: t.good,
        },
        SystemEventType::DeviceConnected => SystemEventMeta {
            glyph: egui_phosphor::regular::HARD_DRIVES,
            label: loc.inspector_sys_event_dev_connected,
            description: loc.inspector_sys_event_desc_dev_connected,
            tint: t.good,
        },
        SystemEventType::DeviceDisconnected => SystemEventMeta {
            glyph: egui_phosphor::regular::PLUG,
            label: loc.inspector_sys_event_dev_disconnected,
            description: loc.inspector_sys_event_desc_dev_disconnected,
            tint: t.warn,
        },
        SystemEventType::MonitorOn => SystemEventMeta {
            glyph: egui_phosphor::regular::DESKTOP,
            label: loc.inspector_sys_event_mon_on,
            description: loc.inspector_sys_event_desc_mon_on,
            tint: t.good,
        },
        SystemEventType::MonitorOff => SystemEventMeta {
            glyph: egui_phosphor::regular::MOON_STARS,
            label: loc.inspector_sys_event_mon_off,
            description: loc.inspector_sys_event_desc_mon_off,
            tint: t.muted,
        },
        SystemEventType::NetworkConnected => SystemEventMeta {
            glyph: egui_phosphor::regular::WIFI_HIGH,
            label: loc.inspector_sys_event_net_connected,
            description: loc.inspector_sys_event_desc_net_connected,
            tint: t.good,
        },
        SystemEventType::NetworkDisconnected => SystemEventMeta {
            glyph: egui_phosphor::regular::WIFI_SLASH,
            label: loc.inspector_sys_event_net_disconnected,
            description: loc.inspector_sys_event_desc_net_disconnected,
            tint: t.bad,
        },
    }
}

/// Mutually exclusive system-event pairs offered as one two-cell toggle.
pub(crate) const SYSTEM_EVENT_PAIRS: [(SystemEventType, SystemEventType); 7] = [
    (SystemEventType::SessionLock, SystemEventType::SessionUnlock),
    (SystemEventType::SystemSleep, SystemEventType::SystemResume),
    (SystemEventType::PowerSourceAc, SystemEventType::PowerSourceBattery),
    (SystemEventType::UserIdle, SystemEventType::UserActive),
    (SystemEventType::DeviceConnected, SystemEventType::DeviceDisconnected),
    (SystemEventType::MonitorOn, SystemEventType::MonitorOff),
    (SystemEventType::NetworkConnected, SystemEventType::NetworkDisconnected),
];

/// Two-cell toggle for the pair an event belongs to. Unpaired events render nothing.
pub(crate) fn render_system_event_pair_toggle(
    ui: &mut Ui,
    event_type: &mut SystemEventType,
    loc: &synector_core::i18n::Strings,
    t: &Tokens,
) -> bool {
    let Some((first, second)) = SYSTEM_EVENT_PAIRS
        .iter()
        .copied()
        .find(|(first, second)| *event_type == *first || *event_type == *second)
    else {
        return false;
    };

    let mut is_first = *event_type == first;
    let options = [
        (true, Cell::new(system_event_meta(first, loc, t).label, "")),
        (false, Cell::new(system_event_meta(second, loc, t).label, "")),
    ];
    let changed = widgets::cells(ui, &mut is_first, &options);
    if changed {
        *event_type = if is_first { first } else { second };
    }
    ui.add_space(4.0);
    changed
}
