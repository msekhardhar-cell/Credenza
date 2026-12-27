//! The items and collections the user marked as favorites (ADR-0049).

use std::collections::{BTreeSet, HashSet};

use crate::collections::Member;
use crate::library::{ItemId, KeptItem, LibraryItem};
use crate::query::Group;

/// The marks, the latest first.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Favorites(Vec<Member>);

impl Favorites {
    /// Those in `marks`, the latest first. A second mark on the same thing counts for nothing.
    pub fn new(mut marks: Vec<Member>) -> Self {
        let (mut items, mut groups) = (HashSet::new(), BTreeSet::new());
        marks.retain(|mark| match mark {
            Member::Item(item) => items.insert(item.id),
            Member::Collection(group) => groups.insert(group.clone()),
        });
        Self(marks)
    }

    /// The marks, the latest first.
    pub fn as_slice(&self) -> &[Member] {
        &self.0
    }

    /// The marked items.
    pub(crate) fn ids(&self) -> HashSet<ItemId> {
        let ids = self.0.iter().filter_map(|mark| match mark {
            Member::Item(item) => Some(item.id),
            Member::Collection(_) => None,
        });
        ids.collect()
    }

    /// The marked collections.
    pub(crate) fn groups(&self) -> impl Iterator<Item = &Group> {
        self.0.iter().filter_map(|mark| match mark {
            Member::Item(_) => None,
            Member::Collection(group) => Some(group),
        })
    }

    /// Marks `item`, or removes the mark it has.
    pub(crate) fn toggle(&mut self, item: &LibraryItem) {
        let is_it = |mark: &Member| matches!(mark, Member::Item(kept) if kept.id == item.id);
        self.toggle_mark(is_it, || Some(Member::Item(item.kept())));
    }

    /// Marks `item`, or removes the mark it has, as `on` says. Returns whether that is new.
    pub(crate) fn set(&mut self, item: KeptItem, on: bool) -> bool {
        let count = self.0.len();
        let is_it = |mark: &Member| matches!(mark, Member::Item(kept) if kept.id == item.id);
        if on && !self.0.iter().any(is_it) {
            self.0.insert(0, Member::Item(item));
        } else if !on {
            self.0.retain(|mark| !is_it(mark));
        }
        self.0.len() != count
    }

    /// Marks the collection that `groups` are by themselves, or removes the marks they have.
    pub(crate) fn toggle_groups(&mut self, groups: &[Group]) {
        let is_it = |mark: &Member| matches!(mark, Member::Collection(of) if groups.contains(of));
        self.toggle_mark(is_it, || groups.first().cloned().map(Member::Collection));
    }

    fn toggle_mark(
        &mut self,
        is_it: impl Fn(&Member) -> bool,
        new: impl FnOnce() -> Option<Member>,
    ) {
        let count = self.0.len();
        self.0.retain(|mark| !is_it(mark));
        if self.0.len() == count {
            self.0.splice(..0, new());
        }
    }
}
