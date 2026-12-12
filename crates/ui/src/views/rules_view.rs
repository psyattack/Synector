//! Rules view in the craft-launcher aesthetic:
//! precision segmented cells, hairline cards, numbered section eyebrows,
//! uppercase mono badges, and inverted action buttons.

use std::collections::BTreeSet;

use egui::Ui;
use crate::components::modal::{render_modal_header, Modal, ModalHeader};
use crate::components::widgets::{self, Kind};
use crate::state::rule_matches_visible_filters;
use crate::state::{GuiState, RuleSortMode};
use crate::theme::Tokens;
use synector_core::i18n::Strings;
use synector_core::models::Rule;

mod dnd;
mod pipeline;
mod row;
mod summary;
mod tags;

use self::summary::trigger_sort_key;
pub(crate) use self::summary::{action_icon_glyph, format_single_condition_brief, format_single_trigger_display};
// Compatibility re-export: the row and drag-preview modules keep the historical
// `rules_view::default_icon_glyph` path.
pub(crate) use crate::views::rule_summary::default_icon_glyph;

/// State mutation requested by one rule row this frame. Rows render from a shared borrow of the
/// daemon snapshot plus the icon cache, so mutations are queued and applied once the list is done
/// (U04-011); the rule clone happens only when the user actually clicks.
enum RuleRowIntent {
    Edit(Rule),
    Toggle { id: String, enabled: bool },
    Delete(String),
    Shortcut(Rule),
    Clone(Rule),
    TestRun(String),
    StopRun(String),
}

/// Rule indices shown by the view, in display order: filter first, then the active sort mode.
/// The list itself keeps indices so the row loop never clones rule payloads (U04-011).
fn visible_rule_order(
    rules: &[Rule],
    tag_filters: &BTreeSet<String>,
    search_query: &str,
    sort_mode: RuleSortMode,
) -> Vec<usize> {
    let needle = search_query.trim().to_lowercase();
    let mut order: Vec<usize> = rules
        .iter()
        .enumerate()
        .filter(|(_, rule)| rule_matches_visible_filters(rule, tag_filters, &needle))
        .map(|(idx, _)| idx)
        .collect();

    match sort_mode {
        RuleSortMode::Default => {
            // Keep manual user drag & drop ordering
        }
        RuleSortMode::NameAsc => {
            order.sort_by_key(|&idx| rules[idx].name.to_lowercase());
        }
        RuleSortMode::NameDesc => {
            order.sort_by_key(|&idx| std::cmp::Reverse(rules[idx].name.to_lowercase()));
        }
        RuleSortMode::TriggerType => {
            order.sort_by_key(|&idx| trigger_sort_key(&rules[idx].triggers));
        }
        RuleSortMode::ActionCount => {
            order.sort_by_key(|&idx| std::cmp::Reverse(rules[idx].actions.len()));
        }
        RuleSortMode::Status => {
            order.sort_by_key(|&idx| (!rules[idx].is_enabled, rules[idx].name.to_lowercase()));
        }
    }

    order
}

/// Drops selected tags that no longer exist. A tag disappears together with the last rule that
/// carried it (or while a rule is edited), and a stale name would keep the filter hiding every
/// rule while the list could not show which tag caused it.
fn prune_missing_tags(
    tag_filters: &mut BTreeSet<String>,
    all_tags: &[synector_core::models::RuleTag],
) {
    tag_filters.retain(|name| all_tags.iter().any(|tag| tag.name == *name));
}

/// Label of the closed tag filter: no selection, the single selected tag, or the count. The combo
/// lists tags as selectable rows, so several picked tags have no one name to show.
fn tag_filter_label(tag_filters: &BTreeSet<String>, loc: &Strings) -> String {
    let Some(first) = tag_filters.iter().next() else {
        return loc.rules_tag_filter_all.to_string();
    };
    if tag_filters.len() == 1 {
        return first.clone();
    }
    loc.rules_tag_filter_count
        .replacen("{}", &tag_filters.len().to_string(), 1)
}

pub fn render_rules_view(ui: &mut Ui, state: &mut GuiState) {
    let t = Tokens::get(ui.ctx());
    let loc = state.loc();

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 12.0;

        let total = state.daemon_state.as_ref().map_or(0, |s| s.config.rules.len());

        // 1. Top Bar: Tag Filter ComboBox + Sort ComboBox + Import/Export/New Rule. The rules
        // search lives in the window header, not on this page.
        ui.horizontal(|ui| {
            // Tag Filter dropdown (clean text without leading glyph). It is a multi-select: every
            // selected tag must be on a rule for it to stay visible.
            let all_tags = state.all_distinct_tags();
            prune_missing_tags(&mut state.selected_tag_filters, &all_tags);

            let current_tag_label = tag_filter_label(&state.selected_tag_filters, loc);

            egui::ComboBox::from_id_salt("rules_tag_filter_combo")
                .selected_text(&current_tag_label)
                // Picking a tag must not dismiss the popup, or every further tag would need
                // another click on the closed combo.
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(state.selected_tag_filters.is_empty(), loc.rules_tag_filter_all)
                        .clicked()
                    {
                        state.selected_tag_filters.clear();
                    }
                    if !all_tags.is_empty() {
                        ui.separator();
                        // Plain rows, not checkboxes: a row lights up on hover and a selected tag
                        // keeps the selection tint, so the list reads like every other menu.
                        for tag in &all_tags {
                            let is_selected = state.selected_tag_filters.contains(&tag.name);
                            if ui.selectable_label(is_selected, &tag.name).clicked() {
                                if is_selected {
                                    state.selected_tag_filters.remove(&tag.name);
                                } else {
                                    state.selected_tag_filters.insert(tag.name.clone());
                                }
                            }
                        }
                    }
                })
                .response
                .widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::ComboBox, true, loc.rules_tag_filter_accessible)
                });

            ui.add_space(6.0);

            // Sort dropdown (clean text without leading glyph)
            let current_sort_label = match state.rule_sort_mode {
                RuleSortMode::Default => loc.rules_sort_default,
                RuleSortMode::NameAsc => loc.rules_sort_name_asc,
                RuleSortMode::NameDesc => loc.rules_sort_name_desc,
                RuleSortMode::TriggerType => loc.rules_sort_trigger,
                RuleSortMode::ActionCount => loc.rules_sort_actions,
                RuleSortMode::Status => loc.rules_sort_status,
            };

            egui::ComboBox::from_id_salt("rules_sort_mode_combo")
                .selected_text(current_sort_label)
                .show_ui(ui, |ui| {
                    let sort_options = [
                        (RuleSortMode::Default, loc.rules_sort_default),
                        (RuleSortMode::NameAsc, loc.rules_sort_name_asc),
                        (RuleSortMode::NameDesc, loc.rules_sort_name_desc),
                        (RuleSortMode::TriggerType, loc.rules_sort_trigger),
                        (RuleSortMode::ActionCount, loc.rules_sort_actions),
                        (RuleSortMode::Status, loc.rules_sort_status),
                    ];
                    for (mode, label) in sort_options {
                        if ui.selectable_label(state.rule_sort_mode == mode, label).clicked() {
                            state.rule_sort_mode = mode;
                        }
                    }
                })
                .response
                .widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::ComboBox, true, loc.rules_sort_accessible)
                });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Primary "+ NEW RULE" Button
                if widgets::button(ui, loc.rules_btn_new, Kind::Primary, 0.0).clicked() {
                    state.start_new_rule();
                }

                ui.add_space(4.0);

                // Share dialog: file/clipboard export and import of rules and the library.
                if widgets::button_with_glyph(
                    ui,
                    egui_phosphor::regular::SHARE_NETWORK,
                    loc.rules_btn_share,
                    Kind::Secondary,
                    0.0,
                )
                .clicked()
                {
                    state.open_share_modal();
                }

                ui.add_space(4.0);

                // Manage dialog: global pause and bulk deletion of rules and presets.
                if widgets::button_with_glyph(
                    ui,
                    egui_phosphor::regular::SLIDERS,
                    loc.rules_btn_manage,
                    Kind::Secondary,
                    0.0,
                )
                .clicked()
                {
                    state.open_manage_modal();
                }
            });
        });

        // 2. Filter and sort rules. Only indices are kept: the snapshot is borrowed in place.
        let order = {
            let rules: &[Rule] = state
                .daemon_state
                .as_ref()
                .map(|s| s.config.rules.as_slice())
                .unwrap_or(&[]);
            visible_rule_order(
                rules,
                &state.selected_tag_filters,
                &state.search_query,
                state.rule_sort_mode,
            )
        };

        if order.is_empty() {
            ui.add_space(48.0);
            ui.vertical_centered(|ui| {
                if total == 0 {
                    widgets::hud(ui, loc.rules_empty_title, t.muted);
                    ui.add_space(12.0);
                    if widgets::button(ui, loc.rules_btn_create_first, Kind::Secondary, 0.0).clicked() {
                        state.start_new_rule();
                    }
                } else {
                    widgets::hud(ui, loc.rules_no_filtered_matches, t.muted);
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(loc.rules_no_filtered_matches_tip).color(t.faint));
                }
            });
            return;
        }

        // 3. Streamlined Track-List with Drag & Drop Reordering & Horizontal Wheel Routing
        let (pending_reorder, intents) = dnd::render_rule_list(ui, state, &order, loc, &t);

        if let Some((source_id, target_id, insert_after)) = pending_reorder {
            state.reorder_rule_by_id(&source_id, target_id.as_deref(), insert_after);
        }

        for intent in intents {
            match intent {
                RuleRowIntent::Edit(rule) => state.edit_rule(rule),
                RuleRowIntent::Toggle { id, enabled } => state.toggle_rule(&id, enabled),
                RuleRowIntent::Delete(id) => state.request_rule_delete(&id),
                RuleRowIntent::Shortcut(rule) => state.create_shortcut_dialog(&rule),
                RuleRowIntent::Clone(rule) => state.clone_rule(&rule),
                RuleRowIntent::TestRun(id) => state.test_run_rule(&id),
                RuleRowIntent::StopRun(id) => state.stop_rule_execution(&id),
            }
        }
    });
    render_delete_confirm(ui.ctx(), state);
}

/// Confirmation for the row's destructive action. The dialog keeps its content during the close
/// animation, and the state is dropped once the animation ends.
fn render_delete_confirm(ctx: &egui::Context, state: &mut GuiState) {
    let Some(pending) = state.pending_rule_delete.as_ref() else {
        return;
    };
    let loc = state.loc();
    let t = Tokens::get(ctx);
    let is_open = state.delete_confirm_open;
    let rule_name = pending.name.clone();
    let mut confirm = false;
    let mut cancel = false;
    let response = Modal::new("delete-rule-modal", is_open)
        .width_fraction(0.36)
        .height_fraction(0.30)
        .min_size(egui::vec2(420.0, 210.0))
        .max_size(egui::vec2(560.0, 300.0))
        .header_height(56.0)
        .footer_height(64.0)
        .show(ctx, &t, |frame| {
            frame.header(|ui, close_req| {
                render_modal_header(
                    ui,
                    close_req,
                    &t,
                    ModalHeader {
                        glyph: Some(egui_phosphor::regular::TRASH),
                        glyph_size: 16.0,
                        // No close glyph: a confirmation dismisses only through its actions.
                        close_tip: "",
                        left_pad: 20.0,
                        glyph_pad: 10.0,
                        right_pad: 20.0,
                        item_spacing_x: Some(10.0),
                    },
                    |ui| {
                        widgets::hud(ui, loc.delete_rule_title, t.ink_strong);
                    },
                    |_ui| {},
                );
            });
            frame.body(|ui| {
                let rect = ui.max_rect().shrink2(egui::vec2(20.0, 16.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    ui.set_width(rect.width());
                    ui.set_height(rect.height());
                    ui.label(
                        egui::RichText::new(loc.delete_rule_text.replace("{}", &rule_name))
                            .size(12.0)
                            .color(t.ink),
                    );
                });
            });
            frame.footer(|ui, _close_req| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(20.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(20.0);
                        if is_open
                            && widgets::button(ui, loc.rules_btn_delete, Kind::Danger, 0.0).clicked()
                        {
                            confirm = true;
                        }
                        if is_open
                            && widgets::button(ui, loc.inspector_btn_cancel, Kind::Secondary, 0.0)
                                .clicked()
                        {
                            cancel = true;
                        }
                    });
                });
            });
        });
    let Some(response) = response else {
        state.finish_rule_delete();
        return;
    };
    if confirm {
        state.confirm_rule_delete();
    } else if cancel || response.close_requested {
        state.cancel_rule_delete();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use synector_core::models::{Action, Trigger};

    fn collect_text(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_string()),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_text(shape, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn test_delete_confirmation_renders_the_rule_name() {
        let rule = Rule {
            id: "r1".into(),
            name: "Saved rule".into(),
            ..Default::default()
        };
        let mut state = state_with_rules(vec![rule]);
        state.language = synector_core::i18n::Language::English;
        state.request_rule_delete("r1");
        let loc = synector_core::i18n::get(synector_core::i18n::Language::English);

        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::apply_theme(
            &ctx,
            synector_core::config::AppTheme::Dark,
            None,
        );
        let mut texts = Vec::new();
        for time in [0.0, 0.1] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1180.0, 800.0),
                    )),
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| render_delete_confirm(ctx, &mut state),
            );
            output.textures_delta.clear();
            texts.clear();
            for clipped in &output.shapes {
                collect_text(&clipped.shape, &mut texts);
            }
        }
        assert!(texts.iter().any(|text| text == loc.delete_rule_title));
        assert!(
            texts
                .iter()
                .any(|text| text.contains("Saved rule")),
            "the confirmation names the rule: {texts:?}"
        );
        assert!(
            texts.iter().any(|text| text.contains(loc.rules_btn_delete)),
            "the confirm button reuses the delete label"
        );
    }

    fn state_with_rules(rules: Vec<Rule>) -> GuiState {
        let mut state = GuiState::new();
        state.daemon_state = Some(synector_core::ipc::DaemonState {
            autorun_enabled: false,
            rules_paused: false,
            uptime_secs: 0,
            daemon_memory_bytes: 0,
            active_rules_count: 0,
            total_rules_count: 0,
            config: synector_core::config::AppConfig {
                rules,
                ..Default::default()
            },
            logs: vec![],
            active_rule_executions: std::collections::HashMap::new(),
            active_overlay_ids: std::collections::HashSet::new(),
            active_test_rule_ids: std::collections::HashSet::new(),
            available_update: None,
            update_progress: None,
            update_status: None,
            pending_open_update_modal: false,
            pending_auto_start_update: false,
        });
        state
    }

    pub(super) fn wait_action() -> Action {
        Action::Wait {
            mode: synector_core::models::WaitMode::Timer,
            seconds: 1.0,
            condition: None,
            timeout_sec: 30.0,
            timeout_policy: synector_core::models::WaitTimeoutPolicy::Abort,
        }
    }

    fn sample_rules() -> Vec<Rule> {
        use synector_core::models::RuleTag;

        let tag_work = RuleTag::new("Work").with_color("#3B82F6");
        let tag_dev = RuleTag::new("Dev").with_color("#10B981");

        let r1 = Rule {
            id: "r1".into(),
            name: "Beta Work".into(),
            is_enabled: true,
            tags: vec![tag_work.clone()],
            triggers: vec![Trigger::Process {
                process_name: "notepad.exe".into(),
                match_mode: synector_core::models::ProcessMatchMode::Exact,
                single_instance: false,
                event: synector_core::models::ProcessTriggerEvent::Started,
            }],
            actions: vec![wait_action()],
            ..Default::default()
        };

        let r2 = Rule {
            id: "r2".into(),
            name: "Alpha Dev".into(),
            is_enabled: false,
            tags: vec![tag_dev.clone()],
            actions: vec![wait_action(), wait_action()],
            ..Default::default()
        };

        let r3 = Rule {
            id: "r3".into(),
            name: "Gamma Work & Dev".into(),
            is_enabled: true,
            tags: vec![tag_work, tag_dev],
            triggers: Vec::new(),
            ..Default::default()
        };

        vec![r1, r2, r3]
    }

    fn ids_of<'a>(rules: &'a [Rule], order: &[usize]) -> Vec<&'a str> {
        order.iter().map(|&idx| rules[idx].id.as_str()).collect()
    }

    fn tag_set(tags: &[&str]) -> BTreeSet<String> {
        tags.iter().map(|tag| (*tag).to_string()).collect()
    }

    #[test]
    fn test_visible_rule_order_filters_and_sorts() {
        let rules = sample_rules();
        let no_tags = tag_set(&[]);

        // Tag filter
        let work = visible_rule_order(&rules, &tag_set(&["Work"]), "", RuleSortMode::Default);
        assert_eq!(ids_of(&rules, &work), ["r1", "r3"]);
        let dev = visible_rule_order(&rules, &tag_set(&["Dev"]), "", RuleSortMode::Default);
        assert_eq!(ids_of(&rules, &dev), ["r2", "r3"]);

        // Every selected tag must be on the rule, so the pair keeps only the rule carrying both.
        let work_and_dev = visible_rule_order(&rules, &tag_set(&["Work", "Dev"]), "", RuleSortMode::Default);
        assert_eq!(ids_of(&rules, &work_and_dev), ["r3"]);
        let missing = visible_rule_order(&rules, &tag_set(&["Work", "Gaming"]), "", RuleSortMode::Default);
        assert!(missing.is_empty());

        // Search (rule name or tag name, case-insensitive)
        let alpha = visible_rule_order(&rules, &no_tags, "ALPHA", RuleSortMode::Default);
        assert_eq!(ids_of(&rules, &alpha), ["r2"]);
        let search_work = visible_rule_order(&rules, &no_tags, " work ", RuleSortMode::Default);
        assert_eq!(ids_of(&rules, &search_work), ["r1", "r3"]);

        // Sort by name
        let name_asc = visible_rule_order(&rules, &no_tags, "", RuleSortMode::NameAsc);
        assert_eq!(ids_of(&rules, &name_asc), ["r2", "r1", "r3"]);
        let name_desc = visible_rule_order(&rules, &no_tags, "", RuleSortMode::NameDesc);
        assert_eq!(ids_of(&rules, &name_desc), ["r3", "r1", "r2"]);

        // Sort by trigger type (process first, manual/unknown last)
        let by_trigger = visible_rule_order(&rules, &no_tags, "", RuleSortMode::TriggerType);
        assert_eq!(ids_of(&rules, &by_trigger), ["r1", "r2", "r3"]);

        // Sort by action count (most actions first)
        let by_actions = visible_rule_order(&rules, &no_tags, "", RuleSortMode::ActionCount);
        assert_eq!(ids_of(&rules, &by_actions), ["r2", "r1", "r3"]);

        // Sort by status (enabled first, then by name)
        let by_status = visible_rule_order(&rules, &no_tags, "", RuleSortMode::Status);
        assert_eq!(ids_of(&rules, &by_status), ["r1", "r3", "r2"]);
    }

    /// The closed combo shows the single tag's name or the count, and falls back to "All Tags".
    #[test]
    fn test_tag_filter_label_names_one_tag_and_counts_several() {
        let en = synector_core::i18n::get(synector_core::i18n::Language::English);
        let ru = synector_core::i18n::get(synector_core::i18n::Language::Russian);

        assert_eq!(tag_filter_label(&tag_set(&[]), en), "All Tags");
        assert_eq!(tag_filter_label(&tag_set(&["Work"]), en), "Work");
        assert_eq!(tag_filter_label(&tag_set(&["Dev", "Work"]), en), "Tags: 2");
        assert_eq!(tag_filter_label(&tag_set(&[]), ru), "Все теги");
        assert_eq!(tag_filter_label(&tag_set(&["Gaming"]), ru), "Gaming");
        assert_eq!(tag_filter_label(&tag_set(&["Dev", "Work"]), ru), "Тегов: 2");
    }

    /// A selected tag whose rules are gone is dropped, so the filter cannot hide everything while
    /// the list has no entry for it, and the remaining selection keeps its meaning.
    #[test]
    fn test_missing_tags_are_pruned_from_the_selection() {
        use synector_core::models::RuleTag;

        let all_tags = [RuleTag::new("Work"), RuleTag::new("Dev")];
        let mut filters = tag_set(&["Work", "Gaming"]);
        prune_missing_tags(&mut filters, &all_tags);
        assert_eq!(filters, tag_set(&["Work"]));

        filters.insert("Dev".into());
        prune_missing_tags(&mut filters, &[]);
        assert!(filters.is_empty(), "no live tag keeps the selection empty");
    }

    #[test]
    fn test_view_order_matches_the_visible_rules_filter() {
        let rules = sample_rules();
        let mut state = state_with_rules(rules.clone());

        for (tags, query) in [
            (vec![], ""),
            (vec!["Work"], ""),
            (vec!["Dev"], ""),
            (vec!["Work", "Dev"], ""),
            (vec!["Work", "Gaming"], ""),
            (vec![], "alpha"),
            (vec![], "work"),
            (vec!["Work"], "gamma"),
            (vec!["Dev"], "nomatch"),
        ] {
            state.selected_tag_filters = tag_set(&tags);
            state.search_query = query.to_string();

            let order = {
                let rules: &[Rule] = state.daemon_state.as_ref().unwrap().config.rules.as_slice();
                visible_rule_order(
                    rules,
                    &state.selected_tag_filters,
                    &state.search_query,
                    RuleSortMode::Default,
                )
            };
            let view_ids: Vec<String> = order
                .iter()
                .map(|&idx| state.daemon_state.as_ref().unwrap().config.rules[idx].id.clone())
                .collect();
            let needle = state.search_query.trim().to_lowercase();
            let filtered_ids: Vec<String> = rules
                .iter()
                .filter(|rule| {
                    rule_matches_visible_filters(
                        rule,
                        &state.selected_tag_filters,
                        &needle,
                    )
                })
                .map(|rule| rule.id.clone())
                .collect();

            assert_eq!(
                view_ids, filtered_ids,
                "the rules view and the shared filter must agree (tags={tags:?}, query={query:?})"
            );
        }
    }

    /// Concatenation of the whole `rules_view` module tree plus the shared `rule_summary` module.
    /// The source guard must scan every production file, and this list must keep matching the
    /// `mod` declarations or the guard silently covers less than the module does.
    fn rules_view_module_source() -> String {
        let files = [
            ("rules_view.rs", include_str!("rules_view.rs")),
            ("rules_view/dnd.rs", include_str!("rules_view/dnd.rs")),
            ("rules_view/pipeline.rs", include_str!("rules_view/pipeline.rs")),
            ("rules_view/row.rs", include_str!("rules_view/row.rs")),
            ("rules_view/summary.rs", include_str!("rules_view/summary.rs")),
            ("rules_view/tags.rs", include_str!("rules_view/tags.rs")),
            ("rule_summary.rs", include_str!("rule_summary.rs")),
        ];

        // Self-check: one entry per `mod` declaration plus this root file and the shared module.
        let root_modules = include_str!("rules_view.rs")
            .lines()
            .filter(|line| line.starts_with("mod ") && !line.starts_with("mod tests"))
            .count();
        assert_eq!(
            files.len(),
            root_modules + 2,
            "the guard file list must match the rules_view module tree and its shared rule_summary module"
        );
        for (name, source) in &files {
            assert!(!source.is_empty(), "{name} is empty");
        }

        files.iter().map(|(_, source)| *source).collect()
    }

    /// The literals localized by I18N-GAP must not return to the view. Needles are assembled from
    /// fragments so the scan cannot match its own source.
    #[test]
    fn test_rules_view_source_has_no_removed_literals() {
        let source = rules_view_module_source();
        let removed = [
            concat!("Clear the tag filter and ", "search to reorder"),
            concat!("PROC ", "{}{}"),
            concat!("WINDOW ", "{} {}"),
            concat!("\"FOC", "US/BLUR\""),
            concat!("\"FOC", "US\""),
            concat!("\"BL", "UR\""),
            concat!("\" [HO", "LD LOOP]\""),
            concat!("\" [HO", "LD]\""),
            concat!("FOLDER ", "{}"),
            concat!("CPU > ", "{}%"),
            concat!("RAM > ", "{}MB"),
            concat!("\"RU", "N:{}\""),
            concat!("\"!RU", "N:{}\""),
            concat!("\"FOC", "US:{}\""),
            concat!("\"!FOC", "US:{}\""),
            concat!("\"FI", "LE:{}\""),
            concat!("\"!FI", "LE:{}\""),
            concat!("\"RE", "S:{}\""),
            concat!("\"RE", "S:{}({})\""),
            concat!("\"RU", "LE:{}\""),
            concat!("\"!RU", "LE:{}\""),
            concat!("CPU>", "{:.0}%"),
            concat!("RAM>", "{}MB"),
            concat!("\"PR", "OC\""),
            concat!("\"WIN", "DOW\""),
            concat!("\"FI", "LE\""),
            concat!("\"RE", "S\""),
            concat!("\"RU", "LE\""),
        ];
        for literal in removed {
            assert!(!source.contains(literal), "hardcoded UI literal is back: {literal}");
        }
    }
}
