//! Navigation and modal state: the payload half of every modal `last_*` closing mirror plus
//! the open/close/commit methods that drive the catalogs, editors and the process picker.

use synector_core::ipc::IpcRequest;

use super::drafts::PendingMacroSave;
use super::ipc::{DirectLibraryChange, DirectWrite, IpcJobKind};
use super::GuiState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcessSortColumn {
    #[default]
    Name,
    Pid,
    WindowTitle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcessCategoryFilter {
    #[default]
    All,
    WindowedOnly,
    BackgroundOnly,
}

#[derive(Debug, Clone)]
pub struct ExpandedScriptEditorState {
    pub step_idx: usize,
    pub language: crate::components::script_highlighter::ScriptLanguage,
    /// Text-undo history of this dialog session, kept the way the studios keep theirs: one entry
    /// per edit gesture and the dialog, not the rule draft, owns Ctrl+Z while it is open.
    pub undo_stack: Vec<String>,
    pub redo_stack: Vec<String>,
    /// Script text as it was before the edit gesture in progress.
    pub(crate) pending_undo: Option<String>,
}

impl ExpandedScriptEditorState {
    pub fn new(
        step_idx: usize,
        language: crate::components::script_highlighter::ScriptLanguage,
    ) -> Self {
        Self {
            step_idx,
            language,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pending_undo: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MacroEditorModalState {
    pub step_idx: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessPickerTarget {
    /// The trigger card at this position; a pick without a target adds one.
    Trigger(usize),
    Action(usize),
    Condition(usize),
    ActionCondition { action_idx: usize, cond_idx: usize },
    ActionElseIfCondition { action_idx: usize, branch_idx: usize, cond_idx: usize },
    IfElseThen { parent_idx: usize, sub_idx: usize },
    IfElseElseIf { parent_idx: usize, branch_idx: usize, sub_idx: usize },
    IfElseElse { parent_idx: usize, sub_idx: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IfElseCatalogTarget {
    Then(usize),
    ElseIf { parent_idx: usize, branch_idx: usize },
    Else(usize),
    /// Change mode: the chosen action replaces the nested step at `change_idx` instead of being
    /// appended to the branch.
    ThenChange { parent_idx: usize, change_idx: usize },
    ElseIfChange { parent_idx: usize, branch_idx: usize, change_idx: usize },
    ElseChange { parent_idx: usize, change_idx: usize },
}

#[derive(Debug, Clone)]
pub struct ActionCatalogModalState {
    pub insert_idx: Option<usize>,
    pub change_idx: Option<usize>,
    pub selected_category: usize,
    pub search_query: String,
    pub ifelse_target: Option<IfElseCatalogTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConditionCatalogTarget {
    RulePrecondition,
    ChangeRulePrecondition(usize),
    ActionIfElse { action_idx: usize },
    ChangeActionIfElse { action_idx: usize, cond_idx: usize },
    ActionElseIf { action_idx: usize, branch_idx: usize },
    ChangeActionElseIf { action_idx: usize, branch_idx: usize, cond_idx: usize },
}

#[derive(Debug, Clone, Default)]
pub struct TriggerCatalogState {
    pub selected_category: usize,
    pub search_query: String,
    /// `Some(index)` replaces the trigger card at that position; `None` adds a new entry.
    pub change_idx: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct ConditionCatalogState {
    pub selected_category: usize,
    pub search_query: String,
    pub target: Option<ConditionCatalogTarget>,
}

#[derive(Debug, Clone, Default)]
pub struct ElementCatalogModalState {
    pub search_query: String,
    pub selected_category: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RuleSortMode {
    #[default]
    Default,
    NameAsc,
    NameDesc,
    TriggerType,
    ActionCount,
    Status,
}

/// Replaces the nested step at `idx` with `action`, handing the action back when the index no
/// longer addresses a step so the caller can keep the pick instead of dropping it.
fn replace_nested_action(
    list: &mut [synector_core::models::Action],
    idx: usize,
    action: synector_core::models::Action,
) -> Option<synector_core::models::Action> {
    match list.get_mut(idx) {
        Some(slot) => {
            *slot = action;
            None
        }
        None => Some(action),
    }
}

impl GuiState {
    pub fn open_script_editor(
        &mut self,
        step_idx: usize,
        language: crate::components::script_highlighter::ScriptLanguage,
    ) {
        // A fresh dialog session starts with an empty text history, like a freshly opened studio.
        let editor = ExpandedScriptEditorState::new(step_idx, language);
        self.expanded_script_editor = Some(editor.clone());
        self.last_script_editor = Some(editor);
    }

    pub fn close_script_editor(&mut self) {
        self.expanded_script_editor = None;
    }

    pub fn open_macro_editor(&mut self, step_idx: usize) {
        if let Some(rule) = &mut self.editing_rule {
            if let Some(synector_core::models::Action::Macro { preset_id: Some(ref pid), events, repeat, speed, infinite, .. }) = rule.actions.get_mut(step_idx) {
                if events.is_empty() {
                    let library = synector_core::config::Library::read();
                    if let Some(preset) = library.find_macro(pid) {
                        *events = preset.events.clone();
                        *repeat = preset.repeat;
                        *speed = preset.speed;
                        *infinite = preset.infinite;
                    }
                }
            }
        }
        let editor = MacroEditorModalState { step_idx };
        self.macro_editor = Some(editor.clone());
        self.last_macro_editor = Some(editor);
        self.macro_preset_save_name = self
            .editing_rule
            .as_ref()
            .map(|r| r.name.clone())
            .unwrap_or_else(|| self.loc().macro_studio_custom_preset_name.to_string());
        crate::macro_recorder::set_studio_active(true);
    }

    pub fn close_macro_editor(&mut self) {
        let rec = crate::macro_recorder::MacroRecorder::global();
        if rec.is_active() {
            rec.stop_recording();
        }
        crate::macro_recorder::stop_macro_test();
        if let Some(edit_info) = self.macro_editor.take() {
            let mut pending_preset = None;
            if let Some(rule) = &mut self.editing_rule {
                if let Some(synector_core::models::Action::Macro { preset_id: Some(ref pid), events, repeat, speed, infinite, .. }) = rule.actions.get_mut(edit_info.step_idx) {
                    let library = synector_core::config::Library::read();
                    let preset_name = library.find_macro(pid).map(|p| p.name.clone()).unwrap_or_else(|| pid.clone());
                    // The recorded events stay in the action until the daemon confirms the preset:
                    // they are the only live copy and the engine hydrates empty events from the
                    // library, so clearing them on a failed save would lose the recording.
                    pending_preset = Some(synector_core::models::MacroPreset {
                        id: pid.clone(),
                        name: preset_name,
                        events: events.clone(),
                        repeat: *repeat,
                        speed: *speed,
                        infinite: *infinite,
                    });
                }
            }
            if let Some(preset) = pending_preset {
                self.pending_macro_saves.push(PendingMacroSave {
                    step_idx: edit_info.step_idx,
                    preset_id: preset.id.clone(),
                });
                let direct = DirectWrite::Library(DirectLibraryChange::UpsertMacroPreset(Box::new(preset.clone())));
                self.enqueue_ipc(
                    IpcJobKind::SaveMacroPreset { preset_id: preset.id.clone() },
                    IpcRequest::SaveMacroPreset(preset),
                    Some(direct),
                );
            }
        }
        crate::macro_recorder::set_studio_active(false);
    }

    pub fn open_action_catalog(&mut self, insert_idx: Option<usize>) {
        let catalog = ActionCatalogModalState {
            insert_idx,
            change_idx: None,
            selected_category: 0,
            search_query: String::new(),
            ifelse_target: None,
        };
        self.action_catalog = Some(catalog.clone());
        self.last_action_catalog = Some(catalog);
    }

    /// Opens the catalog in change mode: the chosen action replaces the step at `change_idx`
    /// instead of being inserted or appended.
    pub fn open_action_catalog_change(&mut self, change_idx: usize) {
        let catalog = ActionCatalogModalState {
            insert_idx: None,
            change_idx: Some(change_idx),
            selected_category: 0,
            search_query: String::new(),
            ifelse_target: None,
        };
        self.action_catalog = Some(catalog.clone());
        self.last_action_catalog = Some(catalog);
    }

    pub fn open_action_catalog_nested(&mut self, target: IfElseCatalogTarget) {
        let catalog = ActionCatalogModalState {
            insert_idx: None,
            change_idx: None,
            selected_category: 0,
            search_query: String::new(),
            ifelse_target: Some(target),
        };
        self.action_catalog = Some(catalog.clone());
        self.last_action_catalog = Some(catalog);
    }

    pub fn close_action_catalog(&mut self) {
        self.action_catalog = None;
    }

    pub fn open_trigger_catalog(&mut self, change_idx: Option<usize>) {
        let catalog = TriggerCatalogState {
            change_idx,
            ..TriggerCatalogState::default()
        };
        self.trigger_catalog = Some(catalog.clone());
        self.last_trigger_catalog = Some(catalog);
    }

    pub fn close_trigger_catalog(&mut self) {
        self.trigger_catalog = None;
    }

    /// Adds one trigger entry, or replaces the card the catalog was opened from.
    pub fn set_trigger_from_catalog(&mut self, trigger: synector_core::models::Trigger) {
        self.push_undo_snapshot();
        let change_idx = self
            .trigger_catalog
            .as_ref()
            .and_then(|catalog| catalog.change_idx);
        if let Some(rule) = &mut self.editing_rule {
            match change_idx.filter(|index| *index < rule.triggers.len()) {
                Some(index) => rule.triggers[index] = trigger,
                None => rule.triggers.push(trigger),
            }
        }
        self.close_trigger_catalog();
    }

    pub fn open_condition_catalog_with_target(&mut self, target: ConditionCatalogTarget) {
        let catalog = ConditionCatalogState {
            target: Some(target),
            ..Default::default()
        };
        self.condition_catalog = Some(catalog.clone());
        self.last_condition_catalog = Some(catalog);
    }

    #[cfg(test)]
    pub fn open_condition_catalog(&mut self) {
        self.open_condition_catalog_with_target(ConditionCatalogTarget::RulePrecondition);
    }

    pub fn close_condition_catalog(&mut self) {
        self.condition_catalog = None;
    }

    pub fn open_element_catalog(&mut self) {
        let catalog = ElementCatalogModalState::default();
        self.element_catalog = Some(catalog.clone());
        self.last_element_catalog = Some(catalog);
    }

    pub fn close_element_catalog(&mut self) {
        self.element_catalog = None;
    }

    pub fn apply_condition_from_catalog(&mut self, condition: synector_core::models::RuleCondition) {
        self.push_undo_snapshot();
        let target = self
            .condition_catalog
            .as_ref()
            .and_then(|c| c.target)
            .unwrap_or(ConditionCatalogTarget::RulePrecondition);

        if let Some(rule) = &mut self.editing_rule {
            match target {
                ConditionCatalogTarget::RulePrecondition => {
                    rule.conditions.push(synector_core::models::RuleConditionItem::new(condition));
                }
                ConditionCatalogTarget::ChangeRulePrecondition(idx) => {
                    if let Some(item) = rule.conditions.get_mut(idx) {
                        item.condition = condition;
                    }
                }
                ConditionCatalogTarget::ActionIfElse { action_idx } => {
                    if let Some(synector_core::models::Action::IfElse { conditions, .. }) = rule.actions.get_mut(action_idx) {
                        conditions.push(synector_core::models::RuleConditionItem::new(condition));
                    }
                }
                ConditionCatalogTarget::ChangeActionIfElse { action_idx, cond_idx } => {
                    if let Some(synector_core::models::Action::IfElse { conditions, .. }) = rule.actions.get_mut(action_idx) {
                        if let Some(item) = conditions.get_mut(cond_idx) {
                            item.condition = condition;
                        }
                    }
                }
                ConditionCatalogTarget::ActionElseIf { action_idx, branch_idx } => {
                    if let Some(synector_core::models::Action::IfElse { else_if_branches, .. }) = rule.actions.get_mut(action_idx) {
                        if let Some(branch) = else_if_branches.get_mut(branch_idx) {
                            branch.conditions.push(synector_core::models::RuleConditionItem::new(condition));
                        }
                    }
                }
                ConditionCatalogTarget::ChangeActionElseIf { action_idx, branch_idx, cond_idx } => {
                    if let Some(synector_core::models::Action::IfElse { else_if_branches, .. }) = rule.actions.get_mut(action_idx) {
                        if let Some(branch) = else_if_branches.get_mut(branch_idx) {
                            if let Some(item) = branch.conditions.get_mut(cond_idx) {
                                item.condition = condition;
                            }
                        }
                    }
                }
            }
        }
        self.close_condition_catalog();
    }

    pub fn add_action_from_catalog(
        &mut self,
        action: synector_core::models::Action,
        insert_idx: Option<usize>,
        change_idx: Option<usize>,
        ifelse_target: Option<IfElseCatalogTarget>,
    ) {
        self.push_undo_snapshot();
        if let Some(rule) = &mut self.editing_rule {
            if let Some(target) = ifelse_target {
                let list = &mut rule.actions;
                match target {
                    IfElseCatalogTarget::Then(parent_idx) => {
                        if let Some(synector_core::models::Action::IfElse { then_actions, .. }) = list.get_mut(parent_idx) {
                            then_actions.push(action);
                        }
                    }
                    IfElseCatalogTarget::ElseIf { parent_idx, branch_idx } => {
                        if let Some(synector_core::models::Action::IfElse { else_if_branches, .. }) = list.get_mut(parent_idx) {
                            if let Some(branch) = else_if_branches.get_mut(branch_idx) {
                                branch.actions.push(action);
                            }
                        }
                    }
                    IfElseCatalogTarget::Else(parent_idx) => {
                        if let Some(synector_core::models::Action::IfElse { else_actions, .. }) = list.get_mut(parent_idx) {
                            else_actions.push(action);
                        }
                    }
                    IfElseCatalogTarget::ThenChange { parent_idx, change_idx } => {
                        let leftover = match list.get_mut(parent_idx) {
                            Some(synector_core::models::Action::IfElse { then_actions, .. }) => {
                                replace_nested_action(then_actions, change_idx, action)
                            }
                            _ => Some(action),
                        };
                        if let Some(action) = leftover {
                            // A stale target must not lose the pick silently.
                            list.push(action);
                        }
                    }
                    IfElseCatalogTarget::ElseIfChange { parent_idx, branch_idx, change_idx } => {
                        let leftover = match list.get_mut(parent_idx) {
                            Some(synector_core::models::Action::IfElse { else_if_branches, .. }) => {
                                match else_if_branches.get_mut(branch_idx) {
                                    Some(branch) => replace_nested_action(&mut branch.actions, change_idx, action),
                                    None => Some(action),
                                }
                            }
                            _ => Some(action),
                        };
                        if let Some(action) = leftover {
                            list.push(action);
                        }
                    }
                    IfElseCatalogTarget::ElseChange { parent_idx, change_idx } => {
                        let leftover = match list.get_mut(parent_idx) {
                            Some(synector_core::models::Action::IfElse { else_actions, .. }) => {
                                replace_nested_action(else_actions, change_idx, action)
                            }
                            _ => Some(action),
                        };
                        if let Some(action) = leftover {
                            list.push(action);
                        }
                    }
                }
            } else {
                let list = &mut rule.actions;
                if let Some(idx) = change_idx {
                    // Change mode replaces the step in place; a stale index falls back to append
                    // so the pick cannot be lost silently.
                    if let Some(slot) = list.get_mut(idx) {
                        *slot = action;
                    } else {
                        list.push(action);
                    }
                } else if let Some(idx) = insert_idx {
                    let clamped = idx.min(list.len());
                    list.insert(clamped, action);
                } else {
                    list.push(action);
                }
            }
        }
        self.close_action_catalog();
    }

    /// Whether any modal dialog is currently open. The header search stays inert while this is
    /// true: its scrim owns the pointer and the keyboard focus is surrendered on open.
    pub fn is_modal_open(&self) -> bool {
        self.expanded_script_editor.is_some()
            || self.action_catalog.is_some()
            || self.trigger_catalog.is_some()
            || self.condition_catalog.is_some()
            || self.element_catalog.is_some()
            || self.picker_target.is_some()
            || (self.show_changelog_modal && self.available_update.is_some())
            || self.show_about_modal
            || self.show_analytics_modal
            || self.show_settings_modal
            || self.share_modal_open
            || self.manage_modal_open
            || self.delete_confirm_open
            || self.macro_editor.is_some()
            || self.overlay_studio.is_some()
    }

    /// Opens the About dialog. It renders no daemon state, so it also works while the daemon is
    /// offline; the dialog owns the documentation, source and release links, the configuration
    /// folder and the automatic update check instead of an in-app manual. Opening it is what
    /// starts that check, so it runs here rather than on every render.
    pub fn open_about_modal(&mut self) {
        self.show_analytics_modal = false;
        self.show_settings_modal = false;
        self.search_overlay_open = false;
        self.show_about_modal = true;
        self.check_updates_when_about_opens();
    }

    /// Opens the analytics dialog. The header dialogs are mutually exclusive: the scrim already
    /// blocks the header, and this keeps a programmatic open deterministic.
    pub fn open_analytics_modal(&mut self) {
        self.show_about_modal = false;
        self.show_settings_modal = false;
        self.show_analytics_modal = true;
        self.search_overlay_open = false;
        self.schedule_analytics_poll();
    }

    pub fn close_analytics_modal(&mut self) {
        self.show_analytics_modal = false;
    }

    /// Opens the settings dialog; see [`Self::open_analytics_modal`].
    pub fn open_settings_modal(&mut self) {
        self.show_about_modal = false;
        self.show_analytics_modal = false;
        self.show_settings_modal = true;
        self.search_overlay_open = false;
    }

    pub fn close_settings_modal(&mut self) {
        self.show_settings_modal = false;
    }

    /// Opens a rule-builder catalog from the global search. A draft is created only when no rule
    /// is being edited, so a global search never discards unsaved builder work.
    pub fn ensure_rule_draft(&mut self) {
        if self.editing_rule.is_none() {
            self.start_new_rule();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use synector_core::models::{Action, ProcessMatchMode, Rule, RuleCondition, RuleConditionItem, SystemEventType};

    #[test]
    fn test_is_modal_open() {
        let mut state = GuiState::new();
        assert!(!state.is_modal_open());

        // Process picker
        state.open_process_picker(ProcessPickerTarget::Trigger(0));
        assert!(state.is_modal_open());
        state.close_process_picker();
        assert!(!state.is_modal_open());

        // Action catalog
        state.action_catalog = Some(ActionCatalogModalState {
            insert_idx: None,
            change_idx: None,
            search_query: String::new(),
            selected_category: 0,
            ifelse_target: None,
        });
        assert!(state.is_modal_open());
        state.action_catalog = None;
        assert!(!state.is_modal_open());

        // Script editor
        state.expanded_script_editor = Some(ExpandedScriptEditorState::new(
            0,
            crate::components::script_highlighter::ScriptLanguage::PowerShell,
        ));
        assert!(state.is_modal_open());
        state.expanded_script_editor = None;
        assert!(!state.is_modal_open());

        // Changelog modal (requires show_changelog_modal && available_update.is_some())
        state.show_changelog_modal = true;
        assert!(!state.is_modal_open());
        state.available_update = Some(synector_core::ipc::ReleaseInfo {
            version: "1.4.0".into(),
            tag_name: "v1.4.0".into(),
            name: "v1.4.0".into(),
            body: "Notes".into(),
            html_url: "http://example.com".into(),
            portable: Some(synector_core::ipc::UpdateAsset {
                name: "Synector-v1.4.0-Windows-x64.zip".into(),
                url: "http://example.com/asset.zip".into(),
                size: 1024,
                sha256: None,
            }),
            installer: None,
        });
        assert!(state.is_modal_open());
        state.show_changelog_modal = false;
        assert!(!state.is_modal_open());

        // About modal
        state.show_about_modal = true;
        assert!(state.is_modal_open());
        state.show_about_modal = false;
        assert!(!state.is_modal_open());

        // Macro editor
        state.open_macro_editor(0);
        assert!(state.is_modal_open());
        state.close_macro_editor();
        assert!(!state.is_modal_open());

        // Overlay studio
        state.open_overlay_studio("overlay_crosshair");
        assert!(state.is_modal_open());
        state.close_overlay_studio();
        assert!(!state.is_modal_open());

        // Header dialogs: analytics and settings count as modals, and opening one closes the other.
        state.open_analytics_modal();
        assert!(state.is_modal_open());
        assert!(state.show_analytics_modal);
        state.open_settings_modal();
        assert!(state.show_settings_modal);
        assert!(!state.show_analytics_modal, "the header dialogs are mutually exclusive");
        state.close_settings_modal();
        assert!(!state.is_modal_open());
    }

    #[test]
    fn test_condition_catalog_targets_application() {
        let mut state = GuiState::new();
        let mut rule = Rule::default();
        rule.actions.push(Action::IfElse {
            conditions: vec![RuleConditionItem::new(RuleCondition::default_process())],
            then_actions: vec![],
            else_if_branches: vec![synector_core::models::ElseIfBranch {
                conditions: vec![RuleConditionItem::new(RuleCondition::default_process())],
                actions: vec![],
            }],
            else_actions: vec![],
        });
        state.editing_rule = Some(rule);

        // 1. Add rule precondition
        state.open_condition_catalog_with_target(ConditionCatalogTarget::RulePrecondition);
        state.apply_condition_from_catalog(RuleCondition::TimeRange {
            start_time: "08:00".into(),
            end_time: "17:00".into(),
            days_of_week: vec![],
        });
        assert_eq!(state.editing_rule.as_ref().unwrap().conditions.len(), 1);
        assert!(matches!(state.editing_rule.as_ref().unwrap().conditions[0].condition, RuleCondition::TimeRange { .. }));

        // 2. Change rule precondition
        state.open_condition_catalog_with_target(ConditionCatalogTarget::ChangeRulePrecondition(0));
        state.apply_condition_from_catalog(RuleCondition::FileWatcher {
            path: "C:\\test.txt".into(),
            filter_extension: None,
            must_exist: true,
        });
        assert_eq!(state.editing_rule.as_ref().unwrap().conditions.len(), 1);
        assert!(matches!(state.editing_rule.as_ref().unwrap().conditions[0].condition, RuleCondition::FileWatcher { .. }));

        // 3. Change primary IfElse condition (card 0)
        state.open_condition_catalog_with_target(ConditionCatalogTarget::ChangeActionIfElse {
            action_idx: 0,
            cond_idx: 0,
        });
        state.apply_condition_from_catalog(RuleCondition::WindowFocused {
            process_name: "code.exe".into(),
            match_mode: ProcessMatchMode::Exact,
            must_be_focused: true,
        });
        if let Some(Action::IfElse { conditions, .. }) = state.editing_rule.as_ref().unwrap().actions.first() {
            assert!(matches!(conditions[0].condition, RuleCondition::WindowFocused { .. }));
        } else {
            panic!("Expected IfElse action");
        }

        // 4. Add condition to primary IfElse
        state.open_condition_catalog_with_target(ConditionCatalogTarget::ActionIfElse {
            action_idx: 0,
        });
        state.apply_condition_from_catalog(RuleCondition::TimeRange {
            start_time: "10:00".into(),
            end_time: "12:00".into(),
            days_of_week: vec![],
        });
        if let Some(Action::IfElse { conditions, .. }) = state.editing_rule.as_ref().unwrap().actions.first() {
            assert_eq!(conditions.len(), 2);
            assert!(matches!(conditions[1].condition, RuleCondition::TimeRange { .. }));
        } else {
            panic!("Expected IfElse action");
        }

        // 5. Change condition in else_if_branches
        state.open_condition_catalog_with_target(ConditionCatalogTarget::ChangeActionElseIf {
            action_idx: 0,
            branch_idx: 0,
            cond_idx: 0,
        });
        state.apply_condition_from_catalog(RuleCondition::Event {
            event_type: SystemEventType::PowerSourceBattery,
            idle_duration_sec: 0,
        });
        if let Some(Action::IfElse { else_if_branches, .. }) = state.editing_rule.as_ref().unwrap().actions.first() {
            assert!(matches!(else_if_branches[0].conditions[0].condition, RuleCondition::Event { .. }));
        } else {
            panic!("Expected IfElse action");
        }

        // 6. Add condition to else_if_branches
        state.open_condition_catalog_with_target(ConditionCatalogTarget::ActionElseIf {
            action_idx: 0,
            branch_idx: 0,
        });
        state.apply_condition_from_catalog(RuleCondition::TimeRange {
            start_time: "13:00".into(),
            end_time: "14:00".into(),
            days_of_week: vec![],
        });
        if let Some(Action::IfElse { else_if_branches, .. }) = state.editing_rule.as_ref().unwrap().actions.first() {
            assert_eq!(else_if_branches[0].conditions.len(), 2);
            assert!(matches!(else_if_branches[0].conditions[1].condition, RuleCondition::TimeRange { .. }));
        } else {
            panic!("Expected IfElse action");
        }
    }

    /// The catalog's commit adapter inserts at the requested top-level index, appends to the exit
    /// pipeline, and routes a nested pick into Then / ElseIf / Else instead of the top level.
    #[test]
    fn test_action_catalog_commit_targets_pipeline() {
        let notification = |title: &str| Action::Notification {
            title: title.to_string(),
            message: title.to_string(),
        };
        let kill = |name: &str| Action::KillProcess {
            process_name: name.to_string(),
            kill_tree: false,
            force: false,
        };

        let mut rule = Rule {
            name: "Catalog commit".to_string(),
            ..Rule::default()
        };
        rule.actions.push(notification("a"));
        rule.actions.push(notification("b"));
        rule.actions.push(Action::IfElse {
            conditions: vec![RuleConditionItem::new(RuleCondition::default_process())],
            then_actions: vec![],
            else_if_branches: vec![synector_core::models::ElseIfBranch {
                conditions: vec![RuleConditionItem::new(RuleCondition::default_process())],
                actions: vec![],
            }],
            else_actions: vec![],
        });

        let mut state = GuiState::new();
        state.editing_rule = Some(rule);

        // 1. Insert at the requested index; the modal closes on commit.
        state.open_action_catalog(Some(1));
        state.add_action_from_catalog(kill("new.exe"), Some(1), None, None);
        assert!(state.action_catalog.is_none(), "a commit closes the catalog");
        {
            let actions = &state.editing_rule.as_ref().unwrap().actions;
            assert_eq!(actions.len(), 4);
            assert!(matches!(&actions[1], Action::KillProcess { process_name, .. } if process_name == "new.exe"));
        }

        // 1b. Change mode replaces the step in place instead of inserting a new one.
        state.open_action_catalog_change(2);
        state.add_action_from_catalog(notification("replaced"), None, Some(2), None);
        {
            let actions = &state.editing_rule.as_ref().unwrap().actions;
            assert_eq!(actions.len(), 4, "a change never grows the pipeline");
            assert!(matches!(&actions[2], Action::Notification { title, .. } if title == "replaced"));
        }

        // 2. An out-of-range index is clamped to the end.
        state.open_action_catalog(Some(99));
        state.add_action_from_catalog(notification("tail"), Some(99), None, None);
        assert!(matches!(
            state.editing_rule.as_ref().unwrap().actions.last(),
            Some(Action::Notification { title, .. }) if title == "tail"
        ));

        // 3. Nested targets append inside the If/Else instead of the top level.
        let ifelse = 3;
        state.open_action_catalog_nested(IfElseCatalogTarget::Then(ifelse));
        state.add_action_from_catalog(
            notification("then"),
            None,
            None,
            Some(IfElseCatalogTarget::Then(ifelse)),
        );
        state.open_action_catalog_nested(IfElseCatalogTarget::Else(ifelse));
        state.add_action_from_catalog(
            notification("else"),
            None,
            None,
            Some(IfElseCatalogTarget::Else(ifelse)),
        );
        state.open_action_catalog_nested(IfElseCatalogTarget::ElseIf {
            parent_idx: ifelse,
            branch_idx: 0,
        });
        state.add_action_from_catalog(
            notification("elseif"),
            None,
            None,
            Some(IfElseCatalogTarget::ElseIf {
                parent_idx: ifelse,
                branch_idx: 0,
            }),
        );

        // 4. Change mode replaces a nested step in place; it never appends or grows the branch.
        state.open_action_catalog_nested(IfElseCatalogTarget::ThenChange {
            parent_idx: ifelse,
            change_idx: 0,
        });
        state.add_action_from_catalog(
            notification("then-changed"),
            None,
            None,
            Some(IfElseCatalogTarget::ThenChange {
                parent_idx: ifelse,
                change_idx: 0,
            }),
        );

        let actions = &state.editing_rule.as_ref().unwrap().actions;
        assert_eq!(actions.len(), 5, "nested commits never touch the top level");
        if let Some(Action::IfElse {
            then_actions,
            else_if_branches,
            else_actions,
            ..
        }) = actions.get(ifelse)
        {
            assert!(matches!(then_actions.as_slice(), [Action::Notification { title, .. }] if title == "then-changed"));
            assert!(matches!(else_actions.as_slice(), [Action::Notification { title, .. }] if title == "else"));
            assert!(matches!(
                else_if_branches[0].actions.as_slice(),
                [Action::Notification { title, .. }] if title == "elseif"
            ));
        } else {
            panic!("expected the IfElse action at index {ifelse}");
        }

        // Every commit pushed exactly one undo snapshot (insert, change, append and the four
        // nested picks).
        assert_eq!(state.undo_stack.len(), 7);
    }

    /// Choosing a trigger appends an entry, or replaces the card the catalog was opened from.
    #[test]
    fn test_trigger_catalog_commit_appends_and_replaces() {
        let rule = Rule {
            name: "Trigger commit".to_string(),
            ..Rule::default()
        };
        let mut state = GuiState::new();
        state.editing_rule = Some(rule);

        state.open_trigger_catalog(None);
        state.set_trigger_from_catalog(synector_core::models::Trigger::Process {
            process_name: "target.exe".to_string(),
            match_mode: ProcessMatchMode::Exact,
            single_instance: false,
            event: synector_core::models::ProcessTriggerEvent::Exited,
        });
        let triggers = &state.editing_rule.as_ref().unwrap().triggers;
        assert_eq!(triggers.len(), 1);
        assert!(matches!(
            &triggers[0],
            synector_core::models::Trigger::Process { process_name, .. } if process_name == "target.exe"
        ));
        assert!(state.trigger_catalog.is_none(), "a commit closes the catalog");

        // A second add appends instead of replacing the first entry.
        state.open_trigger_catalog(None);
        state.set_trigger_from_catalog(synector_core::models::Trigger::GlobalHotkey {
            key_combination: "Ctrl+Shift+H".to_string(),
            hold_mode: false,
            repeat_while_held: false,
        });
        assert_eq!(state.editing_rule.as_ref().unwrap().triggers.len(), 2);

        // A change commit replaces the card it was opened from.
        state.open_trigger_catalog(Some(0));
        state.set_trigger_from_catalog(synector_core::models::Trigger::Webhook {
            endpoint_path: "hook".to_string(),
        });
        let triggers = &state.editing_rule.as_ref().unwrap().triggers;
        assert_eq!(triggers.len(), 2, "a change commit does not grow the list");
        assert!(matches!(
            &triggers[0],
            synector_core::models::Trigger::Webhook { endpoint_path } if endpoint_path == "hook"
        ));

        assert_eq!(state.undo_stack.len(), 3, "each commit is one undo step");
    }

    #[test]
    fn test_macro_preset_default_name_is_localized() {
        let mut state = GuiState::new();
        state.language = synector_core::i18n::Language::English;
        state.open_macro_editor(0);
        assert_eq!(
            state.macro_preset_save_name,
            synector_core::i18n::get(synector_core::i18n::Language::English).macro_studio_custom_preset_name
        );

        state.language = synector_core::i18n::Language::Russian;
        state.open_macro_editor(0);
        assert_eq!(
            state.macro_preset_save_name,
            synector_core::i18n::get(synector_core::i18n::Language::Russian).macro_studio_custom_preset_name
        );
        assert_ne!(
            synector_core::i18n::get(synector_core::i18n::Language::English).macro_studio_custom_preset_name,
            synector_core::i18n::get(synector_core::i18n::Language::Russian).macro_studio_custom_preset_name,
            "the default preset name is translated, not an English literal"
        );
    }
}
