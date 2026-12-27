//! The collections of the user.

use hub_core::{Collections, Contents, Member, Own, Query};

use crate::items::{keep_item, kept, number};
use crate::stored::{StoredGroup, StoredQuery};
use crate::{Store, StoreError};

impl Store {
    /// The user's collections, in the order they were made.
    pub fn collections(&self) -> Result<Collections, StoreError> {
        let (all, items, groups) = self.read(|connection| {
            let mut rows = connection.prepare("SELECT id, name, query FROM collection")?;
            let all = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            let all: Vec<(i64, String, Option<String>)> = all.collect::<Result<_, _>>()?;
            let mut rows = connection.prepare(
                "SELECT item.id, kind, path, title, collection, position
                 FROM collection_member JOIN item ON item = item.id",
            )?;
            let items = rows.query_map([], |row| Ok(((row.get(4)?, row.get(5)?), kept(row)?)))?;
            let items: Vec<((i64, i64), _)> = items.collect::<Result<_, _>>()?;
            let mut rows = connection.prepare(
                "SELECT collection, position, member
                 FROM collection_member WHERE member IS NOT NULL",
            )?;
            let groups = rows.query_map([], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))?;
            let groups: Vec<((i64, i64), String)> = groups.collect::<Result<_, _>>()?;
            Ok((all, items, groups))
        })?;
        let items = items.into_iter();
        let items = items.map(|(place, item)| (place, Member::Item(item)));
        let groups = groups.into_iter().filter_map(|(place, text)| {
            let group = StoredGroup::read(&text);
            if group.is_none() {
                tracing::warn!(text, "an unknown collection is in another");
            }
            Some((place, Member::Collection(group?)))
        });
        let mut members: Vec<_> = items.chain(groups).collect();
        members.sort_by_key(|(place, _)| *place);
        let mut members = members.into_iter().peekable();
        let mut collections = Vec::new();
        for (id, name, query) in all {
            let mut picked = Vec::new();
            while let Some((_, member)) = members.next_if(|((of, _), _)| *of == id) {
                picked.push(member);
            }
            let contents = match query {
                None => Contents::Picked(picked),
                Some(text) => match serde_json::from_str::<StoredQuery>(&text) {
                    Ok(query) => Contents::Filter(Query::from(query)),
                    Err(error) => {
                        tracing::warn!(name, %error, "a filter cannot be understood");
                        continue;
                    }
                },
            };
            collections.push(Own { name, contents });
        }
        Ok(Collections::new(collections))
    }

    /// Stores these collections in place of those before.
    pub fn set_collections(&self, collections: &Collections) {
        let collections = collections.as_slice().to_vec();
        self.change(move |transaction| {
            transaction.execute("DELETE FROM collection_member", [])?;
            transaction.execute("DELETE FROM collection", [])?;
            let mut add = transaction
                .prepare("INSERT INTO collection (id, name, query) VALUES (?1, ?2, ?3)")?;
            let mut add_member = transaction.prepare(
                "INSERT INTO collection_member (collection, position, item, member)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (id, own) in (0_i64..).zip(&collections) {
                let (query, members) = match &own.contents {
                    // Of these types, none can fail.
                    Contents::Filter(query) => (
                        serde_json::to_string(&StoredQuery::from(query)).ok(),
                        &[][..],
                    ),
                    Contents::Picked(members) => (None, &members[..]),
                };
                add.execute((id, &own.name, query))?;
                for (position, member) in (0_i64..).zip(members) {
                    let (item, group) = match member {
                        Member::Item(item) => {
                            keep_item(transaction, item)?;
                            (Some(number(item.id)), None)
                        }
                        Member::Collection(group) => (None, Some(StoredGroup::text(group))),
                    };
                    add_member.execute((id, position, item, group))?;
                }
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use hub_core::{Conditions, ContentKind, Genre, Group, ItemId, KeptItem, Sort, Status};
    use rusqlite::Connection;

    use super::*;
    use crate::schema;
    use crate::settings::tests::groups;

    fn item(id: u64) -> KeptItem {
        KeptItem {
            id: ItemId::new(id),
            kind: ContentKind::Music,
            path: format!("/{id}.mp3").into(),
            title: id.to_string(),
        }
    }

    fn own(name: &str, contents: Contents) -> Own {
        Own {
            name: name.into(),
            contents,
        }
    }

    #[test]
    fn collections_are_kept_in_order() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.collections().unwrap(), Collections::default());
        let items = [3, 1, u64::MAX].map(|id| Member::Item(item(id)));
        let mut members: Vec<_> = groups().into_iter().map(Member::Collection).collect();
        members.splice(2..2, items.clone());
        let filters = groups().into_iter().map(Query::group);
        let filters = filters
            .chain([Query::default()])
            .chain(ContentKind::ALL.map(|kind| Query::kind(Some(kind))))
            .zip(Sort::ALL.into_iter().cycle())
            .map(|(query, sort)| query.sorted(sort))
            .chain([Query::default().only_favorites(true).matching("đất \"")])
            .chain([Query::kind(Some(ContentKind::Video))
                .having(Conditions {
                    genre: Genre::new("Science Fiction"),
                    decade: Some(1990),
                    players: Some(2),
                    rating: Some(80),
                    status: Some(Status::Begun),
                })
                .in_works(true)])
            .enumerate();
        let filters =
            filters.map(|(index, query)| own(&index.to_string(), Contents::Filter(query)));
        let picked = [
            own("Z", Contents::Picked(members)),
            own("Đêm", Contents::Picked(items[1..].to_vec())),
        ];
        let all: Vec<_> = picked.into_iter().chain(filters).collect();
        for collections in [all.to_vec(), all[1..].to_vec()] {
            let collections = Collections::new(collections);
            store.set_collections(&collections);
            assert_eq!(store.collections().unwrap(), collections);
        }
    }

    #[test]
    fn playlists_of_an_older_hub_are_kept() {
        let mut connection = Connection::open_in_memory().unwrap();
        schema::update_to(&mut connection, 19);
        connection
            .execute_batch(
                "INSERT INTO item VALUES (1, 'music', '/1.mp3', '1'), (2, 'music', '/2.mp3', '2');
                 INSERT INTO playlist VALUES (0, 'Mix'), (1, 'Đêm');
                 INSERT INTO playlist_item VALUES (0, 0, 2), (0, 1, 1), (1, 0, 1);
                 INSERT INTO favorite_collection VALUES ('{\"by\":\"playlist\",\"name\":\"Mix\"}', 0);",
            )
            .unwrap();
        let store = Store::start(connection, Box::new(|error| panic!("{error}"))).unwrap();
        let picked = |ids: &[u64]| {
            let items = ids.iter().map(|id| Member::Item(item(*id)));
            Contents::Picked(items.collect())
        };
        let expected = [own("Mix", picked(&[2, 1])), own("Đêm", picked(&[1]))];
        let collections = store.collections().unwrap();
        assert_eq!(collections.as_slice(), expected);
        let mix = Member::Collection(Group::Own("Mix".into()));
        assert_eq!(store.favorites().unwrap().as_slice(), [mix]);
    }
}
