//! What the user said the buttons of gamepads are.

use crate::{Store, StoreError};

impl Store {
    /// Where the buttons are, as the crate that reads gamepads writes it, each after the id
    /// of the model.
    pub fn gamepad_mappings(&self) -> Result<Vec<(String, String)>, StoreError> {
        self.read(|connection| {
            let mut rows = connection.prepare("SELECT model, mapping FROM gamepad_mapping")?;
            let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect()
        })
    }

    /// Stores that for a model, or forgets it.
    pub fn set_gamepad_mapping(&self, model: &str, mapping: Option<&str>) {
        let (model, mapping) = (model.to_string(), mapping.map(String::from));
        self.change(move |transaction| {
            match mapping {
                Some(mapping) => transaction.execute(
                    "INSERT OR REPLACE INTO gamepad_mapping (model, mapping) VALUES (?1, ?2)",
                    (model, mapping),
                )?,
                None => {
                    transaction.execute("DELETE FROM gamepad_mapping WHERE model = ?1", [model])?
                }
            };
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_has_one_mapping_or_none() {
        let store = Store::in_memory().unwrap();
        store.set_gamepad_mapping("a", Some("old"));
        store.set_gamepad_mapping("a", Some("new"));
        store.set_gamepad_mapping("b", Some("other"));
        store.set_gamepad_mapping("b", None);
        let kept = store.gamepad_mappings().unwrap();
        assert_eq!(kept, [("a".into(), "new".into())]);
    }
}
