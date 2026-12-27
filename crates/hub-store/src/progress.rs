//! How far the user is with each item.

use hub_core::{KeptItem, Progress, Reached};

use crate::items::{id, keep_item, number};
use crate::{Store, StoreError};

impl Store {
    /// How far the user is with each item.
    pub fn progress(&self) -> Result<Progress, StoreError> {
        self.read(|connection| {
            let mut rows =
                connection.prepare("SELECT item, place, length, finished, time FROM progress")?;
            let items = rows.query_map([], |row| {
                let reached = Reached {
                    place: row.get(1)?,
                    length: row.get(2)?,
                    finished: row.get(3)?,
                };
                Ok((id(row, 0)?, reached, row.get(4)?))
            })?;
            Ok(Progress::new(items.collect::<Result<Vec<_>, _>>()?))
        })
    }

    /// Stores how far `item` was gone through at a `time`, in seconds since the Unix epoch.
    pub fn set_progress(&self, item: KeptItem, reached: Reached, time: i64) {
        self.change(move |transaction| {
            keep_item(transaction, &item)?;
            let Reached {
                place,
                length,
                finished,
            } = reached;
            transaction.execute(
                "INSERT OR REPLACE INTO progress (item, place, length, finished, time)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                (number(item.id), place, length, finished, time),
            )?;
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use hub_core::{ContentKind, ItemId};
    use rusqlite::Connection;

    use super::*;
    use crate::schema;

    #[test]
    fn what_was_reached_last_is_kept() {
        let item = |id, kind| KeptItem {
            id: ItemId::new(id),
            kind,
            path: format!("/{id}").into(),
            title: id.to_string(),
        };
        let store = Store::in_memory().unwrap();
        assert_eq!(store.progress().unwrap(), Progress::default());
        let video = item(u64::MAX, ContentKind::Video);
        store.set_progress(video.clone(), Reached::at(300, 7200, false), 100);
        store.set_progress(item(1, ContentKind::Comic), Reached::at(40, 40, true), 200);
        store.set_progress(item(2, ContentKind::Game), Reached::times(3), 200);
        store.set_progress(video, Reached::at(900, 7200, false), 300);
        let expected = [
            (ItemId::new(u64::MAX), Reached::at(900, 7200, false), 300),
            (ItemId::new(1), Reached::at(40, 40, true), 200),
            (ItemId::new(2), Reached::times(3), 200),
        ];
        assert_eq!(store.progress().unwrap(), Progress::new(expected));
        let ids = expected.map(|(id, ..)| id);
        let kept = store.progress().unwrap();
        assert!(kept.iter().map(|(id, _)| id).eq(ids), "the latest first");
    }

    #[test]
    fn what_an_older_hub_kept_for_each_type_is_brought_together() {
        let mut connection = Connection::open_in_memory().unwrap();
        schema::update_to(&mut connection, 20);
        connection
            .execute_batch(
                "INSERT INTO item VALUES (1, 'comic', '/1', '1'), (2, 'video', '/2', '2'),
                    (3, 'music', '/3', '3'), (4, 'game', '/4', '4'), (5, 'game', '/5', '5'),
                    (-1, 'video', '/6', '6');
                 INSERT INTO reading VALUES (1, 7, 40, 0, 100);
                 INSERT INTO watching VALUES (2, 300, 7200, 0, 200), (-1, 7100, 7200, 1, 50);
                 INSERT INTO listening VALUES (3, 5, 300);
                 INSERT INTO session (item, started, ended, ticket) VALUES
                    (4, 10, 20, NULL), (4, 400, NULL, 'a'), (5, 30, 60, NULL),
                    (2, 190, 200, NULL), (1, 90, 100, NULL);",
            )
            .unwrap();
        let store = Store::start(connection, Box::new(|error| panic!("{error}"))).unwrap();
        let expected = [
            (1, Reached::at(7, 40, false), 100),
            (2, Reached::at(300, 7200, false), 200),
            (3, Reached::times(5), 300),
            (4, Reached::times(2), 400),
            (5, Reached::times(1), 30),
            (u64::MAX, Reached::at(7100, 7200, true), 50),
        ];
        let expected = expected.map(|(id, reached, time)| (ItemId::new(id), reached, time));
        assert_eq!(store.progress().unwrap(), Progress::new(expected));
        assert_eq!(store.running_sessions().unwrap().len(), 1, "it goes on");
    }
}
