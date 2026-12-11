//! The manage dialog: the global rules pause, the bulk rule switch and bulk deletion of rules and
//! library presets.

use std::collections::BTreeSet;

use synector_core::models::{MacroPreset, OverlayDefinition, Rule};

use super::GuiState;

/// A snapshot of the deletable lists plus the current checkbox selection. The lists are taken when
/// the dialog opens and drop deleted entries immediately; a reopen refreshes them.
pub(crate) struct ManageModalState {
    pub(crate) rules: Vec<Rule>,
    pub(crate) macro_presets: Vec<MacroPreset>,
    pub(crate) overlays: Vec<OverlayDefinition>,
    pub(crate) selected_rules: BTreeSet<String>,
    pub(crate) selected_macros: BTreeSet<String>,
    pub(crate) selected_overlays: BTreeSet<String>,
    /// True after the first click on Delete: the footer asks for the second, confirming one.
    pub(crate) confirm_delete: bool,
}

impl ManageModalState {
    fn new(
        rules: Vec<Rule>,
        macro_presets: Vec<MacroPreset>,
        overlays: Vec<OverlayDefinition>,
    ) -> Self {
        // Bulk deletion starts with nothing selected: a stray click must not arm a mass delete.
        Self {
            rules,
            macro_presets,
            overlays,
            selected_rules: BTreeSet::new(),
            selected_macros: BTreeSet::new(),
            selected_overlays: BTreeSet::new(),
            confirm_delete: false,
        }
    }

    pub(crate) fn selected_count(&self) -> usize {
        self.selected_rules.len() + self.selected_macros.len() + self.selected_overlays.len()
    }
}

impl GuiState {
    pub fn open_manage_modal(&mut self) {
        let (rules, overlays, presets) = self.rules_and_library_snapshot();
        self.manage_modal = Some(ManageModalState::new(rules, presets, overlays));
        self.manage_modal_open = true;
    }

    /// Starts the close transition; the state stays until the modal animation ends.
    pub fn close_manage_modal(&mut self) {
        self.manage_modal_open = false;
    }

    /// Drops the dialog state once the close animation has finished.
    pub fn finish_manage_modal(&mut self) {
        self.manage_modal = None;
        self.manage_modal_open = false;
    }

    /// Enables or disables every selected rule through the same per-rule request as the row
    /// switch. Manual rules have no trigger to pause and keep their flag. The snapshot the dialog
    /// renders is updated in place, so the footer switch and the row badges follow the new state
    /// before the daemon's next poll.
    pub fn set_selected_manage_rules_enabled(&mut self, enabled: bool) {
        let ids: Vec<String> = {
            let Some(modal) = self.manage_modal.as_ref() else {
                return;
            };
            modal
                .rules
                .iter()
                .filter(|rule| {
                    modal.selected_rules.contains(&rule.id)
                        && !rule.triggers.is_empty()
                        && rule.is_enabled != enabled
                })
                .map(|rule| rule.id.clone())
                .collect()
        };
        if ids.is_empty() {
            return;
        }
        for id in &ids {
            self.toggle_rule(id, enabled);
        }
        if let Some(modal) = self.manage_modal.as_mut() {
            for rule in &mut modal.rules {
                if ids.contains(&rule.id) {
                    rule.is_enabled = enabled;
                }
            }
        }
    }

    /// Applies the confirmed bulk deletion. Every item goes through the same path as the single
    /// delete buttons, so the daemon validates each one and the usual result toasts follow.
    pub fn delete_selected_manage_items(&mut self) {
        let Some(modal) = self.manage_modal.as_mut() else {
            return;
        };
        if !modal.confirm_delete {
            return;
        }
        let rules: Vec<String> = modal
            .rules
            .iter()
            .filter(|rule| modal.selected_rules.contains(&rule.id))
            .map(|rule| rule.id.clone())
            .collect();
        let macros: Vec<String> = modal
            .macro_presets
            .iter()
            .filter(|preset| modal.selected_macros.contains(&preset.id))
            .map(|preset| preset.id.clone())
            .collect();
        let overlays: Vec<String> = modal
            .overlays
            .iter()
            .filter(|overlay| modal.selected_overlays.contains(&overlay.id))
            .map(|overlay| overlay.id.clone())
            .collect();
        modal.confirm_delete = false;
        if rules.is_empty() && macros.is_empty() && overlays.is_empty() {
            return;
        }

        for id in &rules {
            self.delete_rule(id);
        }
        for id in &macros {
            self.request_delete_macro_preset(id);
        }
        for id in &overlays {
            self.request_delete_overlay_preset(id);
        }

        // The dialog keeps its snapshot: drop the entries it just asked the daemon to delete so the
        // lists do not show stale rows while the requests are in flight.
        if let Some(modal) = self.manage_modal.as_mut() {
            modal.rules.retain(|rule| !rules.contains(&rule.id));
            modal.macro_presets.retain(|preset| !macros.contains(&preset.id));
            modal.overlays.retain(|overlay| !overlays.contains(&overlay.id));
            modal.selected_rules.clear();
            modal.selected_macros.clear();
            modal.selected_overlays.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with_manage_items() -> GuiState {
        let mut state = GuiState::new();
        let rule = Rule {
            id: "manage_rule".into(),
            name: "Manage rule".into(),
            ..Default::default()
        };
        let preset = MacroPreset {
            id: "manage_macro".into(),
            name: "Manage macro".into(),
            events: vec![],
            repeat: 1,
            speed: 1.0,
            infinite: false,
        };
        let mut overlay = OverlayDefinition::default_new_overlay();
        overlay.id = "manage_overlay".into();
        overlay.name = "Manage overlay".into();

        let config = synector_core::config::AppConfig {
            rules: vec![rule],
            macro_presets: vec![preset],
            overlays: vec![overlay],
            ..Default::default()
        };
        let json = serde_json::json!({
            "autorun_enabled": false,
            "rules_paused": false,
            "uptime_secs": 0,
            "daemon_memory_bytes": 0,
            "active_rules_count": 0,
            "total_rules_count": 0,
            "config": config,
            "logs": []
        });
        state.daemon_state = Some(serde_json::from_value(json).expect("daemon state"));
        state
    }

    #[test]
    fn test_manage_dialog_toggles_only_the_selected_rules() {
        let mut state = state_with_manage_items();
        state.open_manage_modal();
        if let Some(modal) = state.manage_modal.as_mut() {
            modal.rules[0].triggers = vec![synector_core::models::Trigger::GlobalHotkey {
                key_combination: "CTRL+ALT+M".into(),
                hold_mode: false,
                repeat_while_held: false,
            }];
            modal.rules[0].is_enabled = false;
            let mut other = modal.rules[0].clone();
            other.id = "other_rule".into();
            other.name = "Other rule".into();
            other.is_enabled = false;
            modal.rules.push(other);
            let mut manual = modal.rules[0].clone();
            manual.id = "manual_rule".into();
            manual.name = "Manual rule".into();
            manual.triggers.clear();
            manual.is_enabled = false;
            modal.rules.push(manual);
            modal.selected_rules.insert("manage_rule".into());
            modal.selected_rules.insert("manual_rule".into());
        }

        state.set_selected_manage_rules_enabled(true);
        let modal = state.manage_modal.as_ref().expect("the dialog is open");
        assert!(
            modal.rules.iter().find(|rule| rule.id == "manage_rule").is_some_and(|rule| rule.is_enabled),
            "the selected rule is enabled in the dialog snapshot"
        );
        assert!(
            !modal.rules.iter().find(|rule| rule.id == "other_rule").is_some_and(|rule| rule.is_enabled),
            "an unselected rule keeps its state"
        );
        assert!(
            !modal.rules.iter().find(|rule| rule.id == "manual_rule").is_some_and(|rule| rule.is_enabled),
            "a manual rule has no trigger to pause and keeps its flag"
        );

        state.set_selected_manage_rules_enabled(false);
        let modal = state.manage_modal.as_ref().expect("the dialog is open");
        assert!(
            !modal.rules.iter().find(|rule| rule.id == "manage_rule").is_some_and(|rule| rule.is_enabled),
            "the same bulk switch disables the selection"
        );
    }

    #[test]
    fn test_manage_dialog_snapshots_lists_and_starts_empty() {
        let mut state = state_with_manage_items();
        state.open_manage_modal();
        assert!(state.manage_modal_open);
        assert!(state.is_modal_open(), "the manage dialog blocks other surfaces");
        let modal = state.manage_modal.as_ref().expect("the dialog is open");
        assert_eq!(modal.rules.len(), 1);
        assert_eq!(modal.macro_presets.len(), 1);
        assert_eq!(modal.overlays.len(), 1);
        assert_eq!(
            modal.selected_count(),
            0,
            "bulk deletion starts with nothing selected"
        );

        if let Some(modal) = state.manage_modal.as_mut() {
            modal.selected_rules.insert("manage_rule".into());
            modal.selected_macros.insert("manage_macro".into());
            modal.selected_overlays.insert("manage_overlay".into());
        }
        assert_eq!(
            state.manage_modal.as_ref().unwrap().selected_count(),
            3
        );

        state.close_manage_modal();
        assert!(!state.manage_modal_open);
        assert!(
            state.manage_modal.is_some(),
            "the state survives the close animation"
        );
        state.finish_manage_modal();
        assert!(state.manage_modal.is_none());
    }
}
