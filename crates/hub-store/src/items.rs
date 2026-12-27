//! What is kept for single items.

use hub_core::{ContentKind, Favorites, Hidden, ItemId, KeptItem, Member};
use rusqlite::{Row, Transaction, types::Type};

use crate::stored::{StoredGroup, kind_key, kind_of};
use crate::{Store, StoreError};

impl Store {
    /// The items and collections the user marked, the latest first.
    pub fn favorites(&self) -> Result<Favorites, StoreError> {
        let (items, groups) = self.read(|connection| {
            let mut rows = connection.prepare(
                "SELECT id, kind, path, title, position FROM favorite JOIN item ON item = id",
            )?;
            let items = rows.query_map([], |row| Ok((row.get(4)?, kept(row)?)))?;
            let items: Vec<(i64, KeptItem)> = items.collect::<Result<_, _>>()?;
            let mut rows =
                connection.prepare("SELECT position, collection FROM favorite_collection")?;
            let groups = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            let groups: Vec<(i64, String)> = groups.collect::<Result<_, _>>()?;
            Ok((items, groups))
        })?;
        let items = items.into_iter();
        let items = items.map(|(position, item)| (position, Member::Item(item)));
        let groups = groups.into_iter().filter_map(|(position, text)| {
            let group = StoredGroup::read(&text);
            if group.is_none() {
                tracing::warn!(text, "an unknown collection is a favorite");
            }
            Some((position, Member::Collection(group?)))
        });
        let mut marks: Vec<_> = items.chain(groups).collect();
        marks.sort_by_key(|(position, _)| *position);
        Ok(Favorites::new(
            marks.into_iter().map(|(_, mark)| mark).collect(),
        ))
    }

    /// The items the user does not want to see.
    pub fn hidden(&self) -> Result<Hidden, StoreError> {
        self.read(|connection| {
            let mut rows = connection
                .prepare("SELECT id, kind, path, title FROM hidden JOIN item ON item = id")?;
            let items = rows.query_map([], kept)?;
            Ok(Hidden::new(items.collect::<Result<_, _>>()?))
        })
    }

    /// Stores that the user does not want to see `item`.
    pub fn hide(&self, item: KeptItem) {
        self.change(move |transaction| {
            keep_item(transaction, &item)?;
            let hide = "INSERT OR IGNORE INTO hidden (item) VALUES (?1)";
            transaction.execute(hide, [number(item.id)])?;
            Ok(())
        });
    }

    /// Forgets that.
    pub fn show(&self, id: ItemId) {
        self.change(move |transaction| {
            transaction.execute("DELETE FROM hidden WHERE item = ?1", [number(id)])?;
            Ok(())
        });
    }

    /// Stores the items and collections the user marked in place of those before.
    pub fn set_favorites(&self, favorites: &Favorites) {
        let marks = favorites.as_slice().to_vec();
        self.change(move |transaction| {
            transaction.execute("DELETE FROM favorite", [])?;
            transaction.execute("DELETE FROM favorite_collection", [])?;
            for (position, mark) in marks.iter().enumerate() {
                let position = position as i64;
                match mark {
                    Member::Item(item) => {
                        keep_item(transaction, item)?;
                        let add = "INSERT INTO favorite (item, position) VALUES (?1, ?2)";
                        transaction.execute(add, (number(item.id), position))?;
                    }
                    Member::Collection(group) => {
                        let add = "INSERT INTO favorite_collection (collection, position)
                             VALUES (?1, ?2)";
                        transaction.execute(add, (StoredGroup::text(group), position))?;
                    }
                }
            }
            Ok(())
        });
    }
}

/// Notes which item something is kept for, so that a person reading the database knows,
/// and a file that was moved can be found again.
pub(crate) fn keep_item(transaction: &Transaction<'_>, item: &KeptItem) -> rusqlite::Result<()> {
    transaction.execute(
        "INSERT OR REPLACE INTO item (id, kind, path, title) VALUES (?1, ?2, ?3, ?4)",
        (
            number(item.id),
            kind_key(item.kind),
            // SQLite's text is text, and a path need not be; the id is of the real one.
            item.path.to_string_lossy(),
            &item.title,
        ),
    )?;
    Ok(())
}

/// The item in a row that begins with id, kind, path and title.
pub(crate) fn kept(row: &Row<'_>) -> rusqlite::Result<KeptItem> {
    Ok(KeptItem {
        id: id(row, 0)?,
        kind: kind(row, 1)?,
        path: row.get::<_, String>(2)?.into(),
        title: row.get(3)?,
    })
}

/// An id as SQLite has it: its integers are signed.
pub(crate) fn number(id: ItemId) -> i64 {
    id.get().cast_signed()
}

pub(crate) fn id(row: &Row<'_>, column: usize) -> rusqlite::Result<ItemId> {
    Ok(ItemId::new(row.get::<_, i64>(column)?.cast_unsigned()))
}

fn kind(row: &Row<'_>, column: usize) -> rusqlite::Result<ContentKind> {
    let key: String = row.get(column)?;
    kind_of(&key).ok_or_else(|| {
        let error = format!("no such content type: {key}");
        rusqlite::Error::FromSqlConversionFailure(column, Type::Text, error.into())
    })
}

#[cfg(test)]
mod tests {
    use hub_core::Group;

    use super::*;

    #[test]
    fn favorites_keep_their_order_and_large_ids() {
        let mark = |id, title: &str| KeptItem {
            id: ItemId::new(id),
            kind: ContentKind::Comic,
            path: format!("/{title}").into(),
            title: title.into(),
        };
        let store = Store::in_memory().unwrap();
        assert_eq!(store.favorites().unwrap(), Favorites::default());
        let item = |id, title| Member::Item(mark(id, title));
        let album = Member::Collection(Group::Album {
            artist: Some("Q".into()),
            album: "\"L\"".into(),
        });
        let movies = Member::Collection(Group::Movies);
        let all = Favorites::new(vec![
            item(u64::MAX, "b"),
            album.clone(),
            item(1, "a"),
            movies,
            item(7, "c"),
        ]);
        store.set_favorites(&all);
        assert_eq!(store.favorites().unwrap(), all);
        let fewer = Favorites::new(vec![album, item(7, "c"), item(u64::MAX, "new name")]);
        store.set_favorites(&fewer);
        assert_eq!(store.favorites().unwrap(), fewer);

        // An item can be hidden as well.
        store.hide(mark(7, "c"));
        store.hide(mark(9, "d"));
        store.show(ItemId::new(9));
        let hidden = Hidden::new(vec![mark(7, "c")]);
        assert_eq!(store.hidden().unwrap(), hidden);
        assert_eq!(store.favorites().unwrap(), fewer);
    }
}
