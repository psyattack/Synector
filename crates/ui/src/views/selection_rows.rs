//! Row builders shared by the share and manage dialogs.
//!
//! `components::selection` owns how a selectable row looks; this module owns what the two
//! dialogs put in one: the rule icon fallback and inline texture, the trigger/action counts and
//! the disabled state for rules, and the element/event counts for library entries.

use crate::components::icons::ProcessIconCache;
use crate::components::selection::SelectRow;
use crate::components::text::fill;
use crate::views::rule_summary::default_icon_glyph;
use synector_core::i18n::Strings;
use synector_core::models::{MacroPreset, OverlayDefinition, Rule};

/// A rule row: the custom icon when it has one, the trigger/action counts and the disabled badge.
pub(crate) fn rule_row<'a>(
    ctx: &egui::Context,
    icons: &mut ProcessIconCache,
    rule: &'a Rule,
    loc: &'static Strings,
) -> SelectRow<'a> {
    let icon = rule.custom_icon.as_ref().and_then(|icon| {
        icons
            .get_rule_icon(ctx, icon)
            .map(|texture| (texture.id(), texture.resolution_vec2()))
    });
    // A manual rule (no triggers) runs on demand, so its enabled flag does not gate it: the
    // rules list shows such a rule as live, and the picker must not contradict it.
    let dormant = !rule.is_enabled && !rule.triggers.is_empty();
    SelectRow {
        id: &rule.id,
        name: &rule.name,
        detail: fill(
            loc.selection_rule_meta,
            &[
                &rule.triggers.len().to_string(),
                &rule.actions.len().to_string(),
            ],
        ),
        glyph: default_icon_glyph(rule),
        icon,
        dormant,
        badge: dormant.then_some(loc.selection_disabled),
    }
}

/// An overlay preset row: the element count under the name.
pub(crate) fn overlay_row<'a>(
    overlay: &'a OverlayDefinition,
    loc: &'static Strings,
) -> SelectRow<'a> {
    SelectRow {
        id: &overlay.id,
        name: &overlay.name,
        detail: fill(
            loc.selection_overlay_meta,
            &[&overlay.elements.len().to_string()],
        ),
        glyph: egui_phosphor::regular::MONITOR,
        icon: None,
        dormant: false,
        badge: None,
    }
}

/// A macro preset row: the recorded event count under the name.
pub(crate) fn preset_row<'a>(
    preset: &'a MacroPreset,
    loc: &'static Strings,
) -> SelectRow<'a> {
    SelectRow {
        id: &preset.id,
        name: &preset.name,
        detail: fill(loc.selection_preset_meta, &[&preset.events.len().to_string()]),
        glyph: egui_phosphor::regular::KEYBOARD,
        icon: None,
        dormant: false,
        badge: None,
    }
}
