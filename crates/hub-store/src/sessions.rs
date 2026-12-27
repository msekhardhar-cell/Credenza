//! What was played, from when to when.

use hub_core::KeptItem;

use crate::items::{keep_item, kept, number};
use crate::{Store, StoreError};

/// An item that was being played when Hub was last heard of.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RunningSession {
    pub item: KeptItem,
    /// What its player can be found by, as the crate that started it writes it.
    pub ticket: String,
}

impl Store {
    /// Stores that `item` is being played since `started`, in seconds since the Unix epoch,
    /// by the player with this `ticket`.
    pub fn begin_session(&self, item: KeptItem, started: i64, ticket: &str) {
        let ticket = ticket.to_string();
        self.change(move |transaction| {
            keep_item(transaction, &item)?;
            transaction.execute(
                "INSERT INTO session (item, started, ticket) VALUES (?1, ?2, ?3)",
                (number(item.id), started, ticket),
            )?;
            Ok(())
        });
    }

    /// Stores that the player with this `ticket` is gone, and since when, if that is known.
    pub fn end_session(&self, ticket: &str, ended: Option<i64>) {
        let ticket = ticket.to_string();
        self.change(move |transaction| {
            transaction.execute(
                "UPDATE session SET ended = ?1, ticket = NULL WHERE ticket = ?2",
                (ended, ticket),
            )?;
            Ok(())
        });
    }

    /// The sessions whose end was not stored, the latest first.
    pub fn running_sessions(&self) -> Result<Vec<RunningSession>, StoreError> {
        self.read(|connection| {
            let mut rows = connection.prepare(
                "SELECT item.id, kind, path, title, ticket
                 FROM session JOIN item ON item = item.id
                 WHERE ticket IS NOT NULL ORDER BY session.id DESC",
            )?;
            let sessions = rows.query_map([], |row| {
                Ok(RunningSession {
                    item: kept(row)?,
                    ticket: row.get(4)?,
                })
            })?;
            sessions.collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use hub_core::{ContentKind, ItemId};

    use super::*;

    #[test]
    fn sessions_run_until_their_end_is_stored() {
        let item = |id, title: &str| KeptItem {
            id: ItemId::new(id),
            kind: ContentKind::Game,
            path: format!("/{title}").into(),
            title: title.into(),
        };
        let store = Store::in_memory().unwrap();
        assert_eq!(store.running_sessions().unwrap(), []);
        store.begin_session(item(1, "a"), 100, "first");
        store.end_session("first", Some(160));
        store.begin_session(item(u64::MAX, "b"), 200, "second");
        store.begin_session(item(1, "a"), 300, "third");
        let running = |id, title, ticket: &str| RunningSession {
            item: item(id, title),
            ticket: ticket.into(),
        };
        assert_eq!(
            store.running_sessions().unwrap(),
            [running(1, "a", "third"), running(u64::MAX, "b", "second")]
        );
        // One that ended while nobody looked.
        store.end_session("second", None);
        store.end_session("third", Some(400));
        assert_eq!(store.running_sessions().unwrap(), []);
        type Times = Vec<(i64, Option<i64>)>;
        let times: Times = store
            .read(|connection| {
                let mut rows =
                    connection.prepare("SELECT started, ended FROM session ORDER BY id")?;
                let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
                rows.collect()
            })
            .unwrap();
        assert_eq!(times, [(100, Some(160)), (200, None), (300, Some(400))]);
    }
}
