//! What the user entered about items and collections (ADR-0031).

use std::path::Path;

use hub_core::{Edit, Edits, Field, Group, KeptItem, Target};

use crate::items::{id, keep_item, number};
use crate::stored::StoredGroup;
use crate::{Store, StoreError};

impl Store {
    /// Everything the user entered. The images are in `images`.
    pub fn edits(&self, images: &Path) -> Result<Edits, StoreError> {
        type Row<T> = (T, String, Option<String>);
        let (items, groups) = self.read(|connection| {
            let mut rows = connection.prepare("SELECT item, field, value FROM item_edit")?;
            let rows = rows.query_map([], |row| Ok((id(row, 0)?, row.get(1)?, row.get(2)?)))?;
            let items: Vec<Row<_>> = rows.collect::<Result<_, _>>()?;
            let mut rows =
                connection.prepare("SELECT collection, field, value FROM collection_edit")?;
            let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            let groups: Vec<Row<String>> = rows.collect::<Result<_, _>>()?;
            Ok((items, groups))
        })?;
        let mut edits = Edits::default();
        let mut enter = |target: Target, key: String, value: Option<String>| {
            let Some(field) = field_of(&key) else {
                tracing::warn!(field = key, "something was entered for an unknown field");
                return;
            };
            let edit = match value {
                None => Edit::Empty,
                Some(name) if is_image(field) => Edit::Image(images.join(name)),
                Some(text) => Edit::Text(text),
            };
            edits.set(&target, field, Some(edit));
        };
        for (item, field, value) in items {
            enter(Target::Item(item), field, value);
        }
        for (group, field, value) in groups {
            match StoredGroup::read(&group) {
                Some(group) => enter(Target::Groups(vec![group]), field, value),
                None => tracing::warn!(group, "something was entered for an unknown collection"),
            }
        }
        Ok(edits)
    }

    /// Stores what the user entered for a field of `item`; `None` to forget it. Of an
    /// image it is the name, as the folder can move.
    pub fn set_item_edit(&self, item: &KeptItem, field: Field, edit: Option<&Edit>) {
        let (item, field, edit) = (item.clone(), field_key(field), edit.cloned());
        self.change(move |transaction| {
            let id = number(item.id);
            let Some(edit) = &edit else {
                let forget = "DELETE FROM item_edit WHERE item = ?1 AND field = ?2";
                transaction.execute(forget, (id, field))?;
                return Ok(());
            };
            keep_item(transaction, &item)?;
            transaction.execute(
                "INSERT OR REPLACE INTO item_edit (item, field, value) VALUES (?1, ?2, ?3)",
                (id, field, value_of(edit)),
            )?;
            Ok(())
        });
    }

    /// The same for collections, by the names their items give them.
    pub fn set_group_edit(&self, groups: &[Group], field: Field, edit: Option<&Edit>) {
        let groups: Vec<_> = groups.iter().map(StoredGroup::text).collect();
        let (field, edit) = (field_key(field), edit.cloned());
        self.change(move |transaction| {
            for group in &groups {
                match &edit {
                    None => transaction.execute(
                        "DELETE FROM collection_edit WHERE collection = ?1 AND field = ?2",
                        (group, field),
                    )?,
                    Some(edit) => transaction.execute(
                        "INSERT OR REPLACE INTO collection_edit (collection, field, value)
                         VALUES (?1, ?2, ?3)",
                        (group, field, value_of(edit)),
                    )?,
                };
            }
            Ok(())
        });
    }
}

fn value_of(edit: &Edit) -> Option<String> {
    match edit {
        Edit::Text(text) => Some(text.clone()),
        Edit::Image(path) => {
            let name = path.file_name().unwrap_or_default();
            Some(name.to_string_lossy().into())
        }
        Edit::Empty => None,
    }
}

fn is_image(field: Field) -> bool {
    matches!(field, Field::Cover | Field::Background)
}

/// A field in a column.
fn field_key(field: Field) -> &'static str {
    match field {
        Field::Title => "title",
        Field::SortTitle => "sort-title",
        Field::Region => "region",
        Field::Show => "show",
        Field::Season => "season",
        Field::Episode => "episode",
        Field::Artist => "artist",
        Field::AlbumArtist => "album-artist",
        Field::Album => "album",
        Field::Disc => "disc",
        Field::Track => "track",
        Field::Series => "series",
        Field::Number => "number",
        Field::Year => "year",
        Field::Genre => "genre",
        Field::Developer => "developer",
        Field::Publisher => "publisher",
        Field::Players => "players",
        Field::Description => "description",
        Field::Cover => "cover",
        Field::Background => "background",
    }
}

/// What [`field_key`] writes.
fn field_of(key: &str) -> Option<Field> {
    let mut all = Field::ALL.into_iter();
    all.find(|field| field_key(*field) == key)
}

#[cfg(test)]
mod tests {
    use hub_core::{ContentKind, ItemId};

    use super::*;

    #[test]
    fn what_was_entered_is_read_again() {
        let store = Store::in_memory().unwrap();
        let item = |id: u64, title: &str| KeptItem {
            id: ItemId::new(id),
            kind: ContentKind::Game,
            path: format!("/{id}").into(),
            title: title.into(),
        };
        let images = Path::new("/data/own");
        let mut edits = Edits::default();
        for field in Field::ALL {
            let edit = if is_image(field) {
                Edit::Image(images.join("a.png"))
            } else {
                Edit::Text(format!("{field:?}"))
            };
            store.set_item_edit(&item(1, "a"), field, Some(&edit));
            edits.set(&Target::Item(ItemId::new(1)), field, Some(edit));
        }
        // The item is kept again under another title, with its rows.
        store.set_item_edit(&item(1, "b"), Field::Genre, Some(&Edit::Empty));
        edits.set(
            &Target::Item(ItemId::new(1)),
            Field::Genre,
            Some(Edit::Empty),
        );
        store.set_item_edit(&item(u64::MAX, "c"), Field::Year, Some(&Edit::Empty));
        edits.set(
            &Target::Item(ItemId::new(u64::MAX)),
            Field::Year,
            Some(Edit::Empty),
        );
        assert_eq!(store.edits(images).unwrap(), edits);

        store.set_item_edit(&item(u64::MAX, "c"), Field::Year, None);
        edits.set(&Target::Item(ItemId::new(u64::MAX)), Field::Year, None);
        assert_eq!(store.edits(images).unwrap(), edits);
    }

    #[test]
    fn collections_are_told_apart() {
        let store = Store::in_memory().unwrap();
        let images = Path::new("/data/own");
        let album = |artist: Option<&str>| Group::Album {
            artist: artist.map(String::from),
            album: "Hits".into(),
        };
        let groups = [album(None), album(Some("A")), Group::Show("Hits".into())];
        let mut edits = Edits::default();
        for (index, group) in groups.iter().enumerate() {
            let edit = Some(Edit::Text(index.to_string()));
            store.set_group_edit(std::slice::from_ref(group), Field::Title, edit.as_ref());
            edits.set(&Target::Groups(vec![group.clone()]), Field::Title, edit);
        }
        store.set_group_edit(&groups, Field::Cover, Some(&Edit::Empty));
        edits.set(
            &Target::Groups(groups.to_vec()),
            Field::Cover,
            Some(Edit::Empty),
        );
        assert_eq!(store.edits(images).unwrap(), edits);
        store.set_group_edit(&groups, Field::Title, None);
        edits.set(&Target::Groups(groups.to_vec()), Field::Title, None);
        assert_eq!(store.edits(images).unwrap(), edits);
    }
}
