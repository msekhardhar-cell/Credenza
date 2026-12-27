//! The items the user does not want to see (ADR-0031).

use std::collections::HashMap;

use crate::library::{ContentKind, ItemId, KeptItem};

/// The hidden items, whether or not they are in the library.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Hidden(HashMap<ItemId, KeptItem>);

impl Hidden {
    /// Those in `items`.
    pub fn new(items: Vec<KeptItem>) -> Self {
        Self(items.into_iter().map(|item| (item.id, item)).collect())
    }

    /// Hides `item`.
    pub fn hide(&mut self, item: KeptItem) {
        self.0.insert(item.id, item);
    }

    /// Shows the item with this id again.
    pub fn show(&mut self, id: ItemId) {
        self.0.remove(&id);
    }

    /// Whether the item with this id is hidden.
    pub(crate) fn contains(&self, id: ItemId) -> bool {
        self.0.contains_key(&id)
    }

    /// Those of a type, by title.
    pub(crate) fn of(&self, kind: ContentKind) -> Vec<&KeptItem> {
        let mut items: Vec<_> = self.0.values().filter(|item| item.kind == kind).collect();
        items.sort_by(|a, b| {
            let title = |item: &KeptItem| item.title.to_lowercase();
            (title(a), &a.path).cmp(&(title(b), &b.path))
        });
        items
    }
}
