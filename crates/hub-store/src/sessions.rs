//! What was played, from when to when.

use hub_core::{ItemId, KeptItem};

use crate::Store;
use crate::items::{keep_item, number};

impl Store {
    /// Stores that `item` is being played since `started`, in seconds since the Unix epoch.
    pub fn begin_session(&self, item: KeptItem, started: i64) {
        self.change(move |transaction| {
            keep_item(transaction, &item)?;
            transaction.execute(
                "INSERT INTO session (item, started) VALUES (?1, ?2)",
                (number(item.id), started),
            )?;
            Ok(())
        });
    }

    /// Stores that `item` is not played any more since `ended`.
    pub fn end_session(&self, item: ItemId, ended: i64) {
        self.change(move |transaction| {
            transaction.execute(
                "UPDATE session SET ended = ?1 WHERE ended IS NULL
                 AND id = (SELECT max(id) FROM session WHERE item = ?2)",
                (ended, number(item)),
            )?;
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use hub_core::ContentKind;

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
        store.begin_session(item(1, "a"), 100);
        store.end_session(ItemId::new(1), 160);
        // Hub was gone before this one ended.
        store.begin_session(item(1, "a"), 200);
        store.begin_session(item(u64::MAX, "b"), 300);
        store.begin_session(item(1, "a"), 400);
        store.end_session(ItemId::new(1), 500);
        store.end_session(ItemId::new(1), 600);
        type Times = Vec<(i64, Option<i64>)>;
        let times: Times = store
            .read(|connection| {
                let mut rows =
                    connection.prepare("SELECT started, ended FROM session ORDER BY id")?;
                let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
                rows.collect()
            })
            .unwrap();
        let expected = [(100, Some(160)), (200, None), (300, None), (400, Some(500))];
        assert_eq!(times, expected);
    }
}
