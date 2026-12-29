//! The names the user gave collections (ADR-0031).
//!
//! What is kept for a collection, such as its layout, a shelf or a filter, is kept
//! under the name its items give it, and translated where it is used. So a new name needs
//! no change to any of that, and two collections that were given the same name can be
//! taken apart again.

use std::collections::BTreeMap;

use crate::language::Texts;
use crate::layout::{Layout, Section, Selector, Which};
use crate::query::{Group, Query};

/// How the collections with a new name are called, and what they were called before.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub(crate) struct Names {
    shown: BTreeMap<Group, Group>,
    /// All that have such a name now, where it is a new one for any.
    origins: BTreeMap<Group, Vec<Group>>,
    /// What those are called on the screen that stay the group they are: consoles and movies.
    titles: BTreeMap<Group, String>,
}

impl Names {
    /// The names in `shown`, by what the items say. `exists` tells whether any item is in
    /// a group by itself.
    pub(crate) fn new(shown: BTreeMap<Group, Group>, exists: impl Fn(&Group) -> bool) -> Self {
        let mut origins: BTreeMap<Group, Vec<Group>> = BTreeMap::new();
        for (origin, name) in &shown {
            let same = origins.entry(name.clone()).or_insert_with(|| {
                let keeps_it = !shown.contains_key(name) && exists(name);
                keeps_it.then(|| name.clone()).into_iter().collect()
            });
            same.push(origin.clone());
        }
        Self {
            shown,
            origins,
            titles: BTreeMap::new(),
        }
    }

    /// The same, with these on the screen in place of the names of some groups.
    pub(crate) fn with_titles(self, titles: BTreeMap<Group, String>) -> Self {
        Self { titles, ..self }
    }

    /// Whether any group has one in place of its name.
    pub(crate) fn has_titles(&self) -> bool {
        !self.titles.is_empty()
    }

    /// The name on the screen of `group`, which is one that is shown.
    pub(crate) fn title(&self, group: &Group, texts: &Texts) -> String {
        let title = self.titles.get(group).cloned();
        title.unwrap_or_else(|| group.title(texts))
    }

    /// The same without the artist of an album.
    pub(crate) fn name(&self, group: &Group, texts: &Texts) -> String {
        match group {
            Group::Album { album, .. } => album.clone(),
            group => self.title(group, texts),
        }
    }

    /// What the collection of `origin` is called.
    pub(crate) fn shown(&self, origin: &Group) -> Group {
        self.shown.get(origin).unwrap_or(origin).clone()
    }

    /// What the collection called `shown` is by itself: one, or several with that name.
    pub(crate) fn origins(&self, shown: &Group) -> Vec<Group> {
        let origins = self.origins.get(shown);
        origins.cloned().unwrap_or_else(|| vec![shown.clone()])
    }

    /// `query`, as it is kept, for what is shown.
    pub(crate) fn query(&self, query: &Query) -> Query {
        query.clone().map_group(|group| self.shown(&group))
    }

    /// `query`, which is for what is shown, as it is kept.
    pub(crate) fn origin(&self, query: &Query) -> Query {
        query.clone().map_group(|group| {
            let mut origins = self.origins(&group);
            origins.swap_remove(0)
        })
    }

    pub(crate) fn section(&self, section: &Section) -> Section {
        match section {
            Section::Groups(Selector::One(group)) => {
                Section::Groups(Selector::One(self.shown(group)))
            }
            other => other.clone(),
        }
    }

    /// `layout`, as it is kept, for what is shown. Every shelf keeps its place.
    pub(crate) fn layout(&self, layout: &Layout) -> Layout {
        let mut layout = layout.clone();
        for shelf in &mut layout.home {
            shelf.section = self.section(&shelf.section);
        }
        for (of, _) in &mut layout.collections {
            if let Selector::One(group) = of {
                *group = self.shown(group);
            }
        }
        for (of, _) in &mut layout.places {
            if let Which::One(group) = of {
                *group = self.shown(group);
            }
        }
        layout
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collections_with_the_same_name_are_told_apart() {
        let show = |name: &str| Group::Show(name.into());
        let shown = [("a", "x"), ("b", "x"), ("c", "d"), ("d", "e")];
        let shown = shown.map(|(origin, name)| (show(origin), show(name)));
        let names = Names::new(shown.into(), |_| true);
        assert_eq!(names.shown(&show("b")), show("x"));
        assert_eq!(names.shown(&show("z")), show("z"));
        assert_eq!(names.origins(&show("x")), ["x", "a", "b"].map(show));
        assert_eq!(names.origins(&show("d")), [show("c")], "it is e now");
        assert_eq!(names.origins(&show("z")), [show("z")]);
        let none = Names::new([(show("a"), show("x"))].into(), |_| false);
        assert_eq!(none.origins(&show("x")), [show("a")]);
    }
}
