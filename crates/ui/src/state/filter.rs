//! Rules-list filtering: the distinct-tag aggregation and the visibility predicate shared by
//! `rules_view::visible_rule_order` and the global search.

use std::collections::BTreeSet;

use synector_core::models::Rule;

use super::GuiState;

impl GuiState {
    pub fn all_distinct_tags(&self) -> Vec<synector_core::models::RuleTag> {
        let mut map: std::collections::BTreeMap<String, synector_core::models::RuleTag> = std::collections::BTreeMap::new();
        if let Some(ds) = &self.daemon_state {
            for r in &ds.config.rules {
                for t in &r.tags {
                    map.entry(t.name.clone()).or_insert_with(|| t.clone());
                }
            }
        }
        if let Some(r) = &self.editing_rule {
            for t in &r.tags {
                map.entry(t.name.clone()).or_insert_with(|| t.clone());
            }
        }
        if let Some(r) = &self.builder_draft {
            for t in &r.tags {
                map.entry(t.name.clone()).or_insert_with(|| t.clone());
            }
        }
        map.into_values().collect()
    }
}

/// True when a rule matches the tag filter and search query — the same predicate the rules list
/// and the global search use to decide which rules are visible. A rule must carry *every* selected
/// tag; an empty set is no tag filter.
pub(crate) fn rule_matches_visible_filters(rule: &Rule, tag_filters: &BTreeSet<String>, needle_lower: &str) -> bool {
    let carries_every_tag = tag_filters
        .iter()
        .all(|tag_name| rule.tags.iter().any(|t| t.name.eq_ignore_ascii_case(tag_name)));
    if !carries_every_tag {
        return false;
    }
    if needle_lower.is_empty() {
        return true;
    }
    rule.name.to_lowercase().contains(needle_lower)
        || rule.tags.iter().any(|t| t.name.to_lowercase().contains(needle_lower))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tagged_rule(id: &str, name: &str, tags: &[&str]) -> Rule {
        Rule {
            id: id.to_string(),
            name: name.to_string(),
            tags: tags
                .iter()
                .map(|tag| synector_core::models::RuleTag {
                    name: (*tag).to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn tag_set(tags: &[&str]) -> BTreeSet<String> {
        tags.iter().map(|tag| (*tag).to_string()).collect()
    }

    #[test]
    fn test_the_visibility_predicate_matches_tags_and_search() {
        let work = tagged_rule("work_rule", "Work Profile", &["Work"]);
        let game = tagged_rule("game_rule", "Game Boost", &["Gaming"]);
        let misc = tagged_rule("misc_rule", "Misc Workflow", &[]);
        let none = tag_set(&[]);

        assert!(rule_matches_visible_filters(&work, &none, ""));
        assert!(rule_matches_visible_filters(&work, &tag_set(&["Work"]), ""));
        assert!(!rule_matches_visible_filters(&game, &tag_set(&["Work"]), ""));
        assert!(
            rule_matches_visible_filters(&work, &tag_set(&["work"]), ""),
            "a tag matches regardless of its case"
        );

        // The query matches the name and the tags alike.
        assert!(rule_matches_visible_filters(&work, &none, "work"));
        assert!(rule_matches_visible_filters(&misc, &none, "work"));
        assert!(rule_matches_visible_filters(&game, &none, "gaming"));
        assert!(!rule_matches_visible_filters(&game, &none, "nothing-matches"));
    }

    /// Several selected tags mean "all of them": a rule carrying only some of them stays hidden.
    #[test]
    fn test_several_selected_tags_must_all_be_on_the_rule() {
        let both = tagged_rule("both", "Both", &["Work", "Dev"]);
        let work_only = tagged_rule("work_only", "Work Only", &["Work"]);
        let dev_only = tagged_rule("dev_only", "Dev Only", &["Dev"]);

        let filter = tag_set(&["Work", "Dev"]);
        assert!(rule_matches_visible_filters(&both, &filter, ""));
        assert!(!rule_matches_visible_filters(&work_only, &filter, ""));
        assert!(!rule_matches_visible_filters(&dev_only, &filter, ""));

        // The search still narrows the multi-tag result.
        assert!(rule_matches_visible_filters(&both, &filter, "bot"));
        assert!(!rule_matches_visible_filters(&both, &filter, "work only"));
    }
}
