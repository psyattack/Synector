//! Glyph helpers shared by the rules list and the inspector: the rule-card fallback icon and the
//! condition-row icon. Presentation lives in the GUI, not in the model.

use crate::views::rules_view::action_icon_glyph;
use crate::theme::Tokens;
use synector_core::models::{Rule, RuleCondition, SystemEventType, Trigger};

/// Icon shown for one condition row. Presentation lives in the GUI, not in the model.
pub(crate) fn condition_icon_glyph(condition: &RuleCondition) -> &'static str {
    match condition {
        RuleCondition::ProcessRunning { .. } => egui_phosphor::regular::CPU,
        RuleCondition::WindowFocused { .. } => egui_phosphor::regular::APP_WINDOW,
        RuleCondition::TimeRange { .. } => egui_phosphor::regular::CLOCK,
        RuleCondition::Event { .. } => egui_phosphor::regular::BELL,
        RuleCondition::ResourceThreshold { .. } => egui_phosphor::regular::CHART_LINE,
        RuleCondition::FileWatcher { .. } => egui_phosphor::regular::FILE,
        RuleCondition::RuleRunning { .. } => egui_phosphor::regular::PLAY,
    }
}

/// Accent of a system event's catalog card. The paired events share one card, so both halves of a
/// pair read in the same tint.
pub(crate) fn system_event_tint(event_type: SystemEventType, t: &Tokens) -> egui::Color32 {
    match event_type {
        SystemEventType::SessionLock | SystemEventType::SessionUnlock => t.accent_ink,
        SystemEventType::SystemSleep | SystemEventType::SystemResume => t.accent_ink,
        SystemEventType::PowerSourceAc | SystemEventType::PowerSourceBattery => t.good,
        SystemEventType::UserIdle | SystemEventType::UserActive => t.muted,
        SystemEventType::DeviceConnected | SystemEventType::DeviceDisconnected => t.good,
        SystemEventType::MonitorOn | SystemEventType::MonitorOff => t.good,
        SystemEventType::NetworkConnected | SystemEventType::NetworkDisconnected => t.good,
    }
}

/// Icon shown for a rule card: the first action decides, then the trigger, then a gear.
/// This is the single action-to-glyph table; `models` deliberately carries no presentation.
pub(crate) fn default_icon_glyph(rule: &Rule) -> &'static str {
    if let Some(action) = rule.actions.first() {
        return action_icon_glyph(action);
    }
    // A rule without triggers runs on demand, so it keeps the manual play glyph.
    let Some(trigger) = rule.triggers.first() else {
        return egui_phosphor::regular::PLAY;
    };
    match trigger {
        Trigger::Process { .. } => egui_phosphor::regular::CPU,
        Trigger::WindowFocus { .. } => egui_phosphor::regular::EYE,
        Trigger::ResourceThreshold { .. } => egui_phosphor::regular::CHART_LINE,
        Trigger::GlobalHotkey { .. } => egui_phosphor::regular::COMMAND,
        Trigger::SystemEvent { .. } => egui_phosphor::regular::LIGHTNING,
        Trigger::Schedule { .. } => egui_phosphor::regular::CALENDAR,
        Trigger::FileWatcher { .. } => egui_phosphor::regular::FOLDER_NOTCH_OPEN,
        Trigger::Webhook { .. } => egui_phosphor::regular::GLOBE_HEMISPHERE_WEST,
    }
}
