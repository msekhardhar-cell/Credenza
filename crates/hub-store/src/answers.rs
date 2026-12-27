//! What online services answered.

use hub_traits::{Answers, KeptAnswer, StorageError};
use rusqlite::OptionalExtension;

use crate::{Store, StoreError};

impl Answers for Store {
    fn answers(&self, keys: Vec<String>) -> Vec<Option<KeptAnswer>> {
        let count = keys.len();
        let found = self.read(move |connection| {
            let mut row = connection.prepare("SELECT fetched, text FROM answer WHERE key = ?1")?;
            let kept = keys.iter().map(|key| {
                let kept = row.query_row([key], |row| {
                    Ok(KeptAnswer {
                        fetched: row.get::<_, i64>(0)?.max(0).cast_unsigned(),
                        text: row.get(1)?,
                    })
                });
                kept.optional()
            });
            kept.collect()
        });
        found.unwrap_or_else(|error| {
            tracing::warn!(%error, "cannot read what services answered");
            vec![None; count]
        })
    }

    fn keep_answer(&self, key: &str, answer: KeptAnswer) -> Result<(), StorageError> {
        let key = key.to_string();
        let kept = self.change_now(move |transaction| {
            transaction.execute(
                "INSERT OR REPLACE INTO answer (key, fetched, text) VALUES (?1, ?2, ?3)",
                (key, answer.fetched.cast_signed(), answer.text),
            )?;
            Ok(())
        });
        kept.map_err(|error: StoreError| StorageError::Io(error.to_string()))
    }
}

impl Store {
    /// Deletes what was answered before `time`, in seconds since the Unix epoch.
    pub fn forget_answers(&self, time: u64) {
        self.change(move |transaction| {
            transaction.execute(
                "DELETE FROM answer WHERE fetched < ?1",
                [time.cast_signed()],
            )?;
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_replaced_and_forgotten() {
        let store = Store::in_memory().unwrap();
        let answer = |fetched, text: &str| KeptAnswer {
            fetched,
            text: text.into(),
        };
        let kept = |keys: &[&str]| store.answers(keys.iter().map(|key| key.to_string()).collect());
        assert_eq!(kept(&["a"]), [None]);
        store.keep_answer("a", answer(1, "old")).unwrap();
        store.keep_answer("a", answer(5, "new")).unwrap();
        store.keep_answer("b", answer(4, "b")).unwrap();
        store.forget_answers(5);
        assert_eq!(kept(&["b", "a"]), [None, Some(answer(5, "new"))]);
        store.close();
        assert!(store.keep_answer("a", answer(6, "late")).is_err());
    }
}
