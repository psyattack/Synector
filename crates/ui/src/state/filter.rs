//! Rules-list filtering: the distinct-tag aggregation and the visibility predicate shared by
//! `rules_view::visible_rule_order` and the global search.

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
/// and the global search use to decide which rules are visible.
pub(crate) fn rule_matches_visible_filters(rule: &Rule, tag_filter: Option<&str>, needle_lower: &str) -> bool {
    if let Some(tag_name) = tag_filter {
        if !rule.tags.iter().any(|t| t.name.eq_ignore_ascii_case(tag_name)) {
            return false;
        }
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

    #[test]
    fn test_the_visibility_predicate_matches_tags_and_search() {
        let work = tagged_rule("work_rule", "Work Profile", &["Work"]);
        let game = tagged_rule("game_rule", "Game Boost", &["Gaming"]);
        let misc = tagged_rule("misc_rule", "Misc Workflow", &[]);

        assert!(rule_matches_visible_filters(&work, None, ""));
        assert!(rule_matches_visible_filters(&work, Some("Work"), ""));
        assert!(!rule_matches_visible_filters(&game, Some("Work"), ""));

        // The query matches the name and the tags alike.
        assert!(rule_matches_visible_filters(&work, None, "work"));
        assert!(rule_matches_visible_filters(&misc, None, "work"));
        assert!(rule_matches_visible_filters(&game, None, "gaming"));
        assert!(!rule_matches_visible_filters(&game, None, "nothing-matches"));
    }
}
