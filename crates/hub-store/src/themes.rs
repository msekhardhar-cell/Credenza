//! What the user changed about themes.

use hub_core::ContentKind;

use crate::stored::{kind_key, kind_of};
use crate::{Store, StoreError};

/// A value the user has instead of the one of a theme.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeptField {
    /// The content type the theme is used for.
    pub kind: ContentKind,
    /// The theme, by what it is chosen by.
    pub theme: String,
    /// The name of the field.
    pub name: String,
    /// The value.
    pub value: String,
}

impl Store {
    /// Everything that is changed about any theme.
    pub fn theme_fields(&self) -> Result<Vec<KeptField>, StoreError> {
        self.read(|connection| {
            let query = "SELECT kind, theme, name, value FROM theme_field";
            let mut rows = connection.prepare(query)?;
            let rows = rows.query_map([], |row| {
                let kind: String = row.get(0)?;
                let kept = |kind| {
                    Ok(KeptField {
                        kind,
                        theme: row.get(1)?,
                        name: row.get(2)?,
                        value: row.get(3)?,
                    })
                };
                kind_of(&kind).map(kept).transpose()
            })?;
            rows.filter_map(Result::transpose).collect()
        })
    }

    /// Stores the value of the field called `name`, or forgets it.
    pub fn set_theme_field(&self, kind: ContentKind, theme: &str, name: &str, value: Option<&str>) {
        let key = (kind_key(kind), theme.to_string(), name.to_string());
        let value = value.map(String::from);
        self.change(move |transaction| {
            let (kind, theme, name) = key;
            match value {
                Some(value) => transaction.execute(
                    "INSERT OR REPLACE INTO theme_field (kind, theme, name, value)
                        VALUES (?1, ?2, ?3, ?4)",
                    (kind, theme, name, value),
                )?,
                None => transaction.execute(
                    "DELETE FROM theme_field WHERE kind = ?1 AND theme = ?2 AND name = ?3",
                    (kind, theme, name),
                )?,
            };
            Ok(())
        });
    }

    /// Forgets everything that was changed about a theme.
    pub fn reset_theme(&self, kind: ContentKind, theme: &str) {
        let key = (kind_key(kind), theme.to_string());
        self.change(move |transaction| {
            let query = "DELETE FROM theme_field WHERE kind = ?1 AND theme = ?2";
            transaction.execute(query, key)?;
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_has_values_for_each_type() {
        let store = Store::in_memory().unwrap();
        let (games, music) = (ContentKind::Game, ContentKind::Music);
        store.set_theme_field(games, "light", "gap", Some("8"));
        store.set_theme_field(games, "light", "gap", Some("9"));
        store.set_theme_field(music, "light", "gap", Some("1"));
        store.set_theme_field(music, "light", "accent", Some("#ffffff"));
        store.set_theme_field(music, "light", "accent", None);
        store.set_theme_field(games, "dark", "gap", Some("3"));
        let kept = || {
            let kept = store.theme_fields().unwrap().into_iter();
            let kept = kept.map(|kept| (kept.kind, kept.theme, kept.name, kept.value));
            let mut kept: Vec<_> = kept.collect();
            kept.sort();
            kept
        };
        let one = |kind, theme: &str, value: &str| {
            (
                kind,
                theme.to_string(),
                "gap".to_string(),
                value.to_string(),
            )
        };
        let all = [
            one(games, "dark", "3"),
            one(games, "light", "9"),
            one(music, "light", "1"),
        ];
        assert_eq!(kept(), all);
        store.reset_theme(games, "light");
        assert_eq!(kept(), [all[0].clone(), all[2].clone()]);
    }
}
