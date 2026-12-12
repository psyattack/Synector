//! Session-only state of the rule editor shell: which sections are collapsed and the section a
//! footer-rail click asked to reveal.
//!
//! The state is deliberately outside the rule draft and the configuration: collapsing a section is
//! a working preference of this session, remembered per rule but never saved with it.

use std::collections::HashMap;

/// One collapsible section of the rule editor, in document order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InspectorSection {
    Details,
    Triggers,
    Conditions,
    Pipeline,
}

impl InspectorSection {
    pub(crate) const COUNT: usize = 4;

    /// Sections in the order the editor renders them. The footer rail and the scroll-spy index
    /// their state by [`Self::index`].
    pub(crate) const ALL: [Self; Self::COUNT] = [
        Self::Details,
        Self::Triggers,
        Self::Conditions,
        Self::Pipeline,
    ];

    pub(crate) fn index(self) -> usize {
        match self {
            Self::Details => 0,
            Self::Triggers => 1,
            Self::Conditions => 2,
            Self::Pipeline => 3,
        }
    }
}

/// Collapsed sections of the current rule, the section a rail click asked to scroll to and the
/// station chosen while the whole editor fits on screen (where the scroll-spy has no viewport
/// boundary to follow). Each rule's collapsed set is remembered for the session.
#[derive(Clone, Debug, Default)]
pub(crate) struct InspectorSectionsState {
    collapsed: [bool; InspectorSection::COUNT],
    pending_scroll: Option<InspectorSection>,
    selected: Option<InspectorSection>,
    rule_id: Option<String>,
    /// Collapsed sets of the rules opened in this session, saved when the editor switches away.
    remembered: HashMap<String, [bool; InspectorSection::COUNT]>,
}

impl InspectorSectionsState {
    /// Starts the editor for a rule: remembers the collapsed set of the previous draft and loads
    /// the new one's (all expanded for a rule opened for the first time this session). The
    /// navigation highlight and pending jump belong to one draft and never carry over.
    pub(crate) fn begin_rule(&mut self, rule_id: &str) {
        if self.rule_id.as_deref() == Some(rule_id) {
            return;
        }
        if let Some(previous) = self.rule_id.take() {
            self.remembered.insert(previous, self.collapsed);
        }
        self.collapsed = self
            .remembered
            .get(rule_id)
            .copied()
            .unwrap_or_default();
        self.rule_id = Some(rule_id.to_string());
        self.selected = None;
        self.pending_scroll = None;
    }

    pub(crate) fn is_collapsed(&self, section: InspectorSection) -> bool {
        self.collapsed[section.index()]
    }

    pub(crate) fn toggle(&mut self, section: InspectorSection) {
        let collapsed = &mut self.collapsed[section.index()];
        *collapsed = !*collapsed;
        self.selected = Some(section);
    }

    pub(crate) fn expand(&mut self, section: InspectorSection) {
        self.collapsed[section.index()] = false;
    }

    /// Expands the section and queues one jump to it. The next rendered body consumes the request.
    pub(crate) fn request_scroll(&mut self, section: InspectorSection) {
        self.collapsed[section.index()] = false;
        self.pending_scroll = Some(section);
        self.selected = Some(section);
    }

    pub(crate) fn pending_scroll(&self) -> Option<InspectorSection> {
        self.pending_scroll
    }

    pub(crate) fn clear_scroll_request(&mut self) {
        self.pending_scroll = None;
    }

    /// The station chosen by the last heading or rail click; the rail falls back to it when the
    /// editor content fits the viewport and the scroll-spy cannot pick a section.
    pub(crate) fn selected(&self) -> Option<InspectorSection> {
        self.selected
    }

    /// A manual scroll takes the highlight back from the last chosen station.
    pub(crate) fn clear_selected(&mut self) {
        self.selected = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sections_index_in_document_order() {
        assert_eq!(InspectorSection::ALL.len(), InspectorSection::COUNT);
        for (expected, section) in InspectorSection::ALL.iter().enumerate() {
            assert_eq!(section.index(), expected, "{section:?} is out of document order");
        }
    }

    #[test]
    fn test_default_editor_is_fully_expanded() {
        let state = InspectorSectionsState::default();
        for section in InspectorSection::ALL {
            assert!(!state.is_collapsed(section), "{section:?} starts collapsed");
        }
        assert_eq!(state.pending_scroll(), None);
        assert_eq!(state.selected(), None);
    }

    #[test]
    fn test_toggle_and_rail_request_follow_the_section() {
        let mut state = InspectorSectionsState::default();
        state.toggle(InspectorSection::Triggers);
        assert!(state.is_collapsed(InspectorSection::Triggers));
        assert!(!state.is_collapsed(InspectorSection::Conditions));
        assert_eq!(state.selected(), Some(InspectorSection::Triggers));

        // A rail click always reveals its section, even when it was collapsed.
        state.request_scroll(InspectorSection::Triggers);
        assert!(!state.is_collapsed(InspectorSection::Triggers));
        assert_eq!(state.pending_scroll(), Some(InspectorSection::Triggers));
        assert_eq!(state.selected(), Some(InspectorSection::Triggers));

        state.clear_scroll_request();
        assert_eq!(state.pending_scroll(), None);
    }

    #[test]
    fn test_switching_rules_remembers_each_collapsed_set() {
        let mut state = InspectorSectionsState::default();
        state.begin_rule("rule_a");
        state.request_scroll(InspectorSection::Pipeline);
        state.toggle(InspectorSection::Triggers);

        // The same rule keeps its state.
        state.begin_rule("rule_a");
        assert_eq!(state.selected(), Some(InspectorSection::Triggers));
        assert!(state.is_collapsed(InspectorSection::Triggers));

        // A first-time draft starts fully expanded; its navigation never carries over.
        state.begin_rule("rule_b");
        assert_eq!(state.selected(), None);
        assert_eq!(state.pending_scroll(), None);
        assert!(!state.is_collapsed(InspectorSection::Triggers));

        state.toggle(InspectorSection::Pipeline);

        // Going back restores each rule's own collapsed set.
        state.begin_rule("rule_a");
        assert!(state.is_collapsed(InspectorSection::Triggers));
        assert!(!state.is_collapsed(InspectorSection::Pipeline));

        state.begin_rule("rule_b");
        assert!(!state.is_collapsed(InspectorSection::Triggers));
        assert!(state.is_collapsed(InspectorSection::Pipeline));
    }
}
