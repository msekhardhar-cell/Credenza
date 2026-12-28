//! The emulators the user added.

use std::path::PathBuf;

use hub_core::Emulator;
use hub_traits::Scripts;

use crate::settings::NotText;
use crate::{Store, StoreError};

impl Store {
    /// The emulators besides the RetroArch that comes with Hub, by name.
    pub fn emulators(&self) -> Result<Vec<Emulator>, StoreError> {
        self.read(|connection| {
            let query = "SELECT id, name, program, arguments, before, started, ended, version
                FROM emulator ORDER BY name COLLATE NOCASE, id";
            let mut rows = connection.prepare(query)?;
            let rows = rows.query_map([], |row| {
                Ok(Emulator {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    program: PathBuf::from(row.get::<_, String>(2)?),
                    arguments: row.get(3)?,
                    scripts: Scripts {
                        before: row.get(4)?,
                        started: row.get(5)?,
                        ended: row.get(6)?,
                    },
                    version: row.get(7)?,
                })
            })?;
            rows.collect()
        })
    }

    /// Stores `emulator` in place of the one with its id.
    pub fn set_emulator(&self, emulator: &Emulator) -> Result<(), NotText> {
        let program = emulator.program.to_str();
        let program = program.ok_or_else(|| NotText(emulator.program.clone()))?;
        let (program, emulator) = (program.to_string(), emulator.clone());
        self.change(move |transaction| {
            let Scripts {
                before,
                started,
                ended,
            } = emulator.scripts;
            transaction.execute(
                "INSERT OR REPLACE INTO emulator
                    (id, name, program, arguments, before, started, ended, version)
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                (
                    emulator.id,
                    emulator.name,
                    program,
                    emulator.arguments,
                    before,
                    started,
                    ended,
                    emulator.version,
                ),
            )?;
            Ok(())
        });
        Ok(())
    }

    /// Forgets the emulator with this id, and that it plays anything.
    pub fn remove_emulator(&self, id: &str) {
        let id = id.to_string();
        self.change(move |transaction| {
            transaction.execute("DELETE FROM emulator WHERE id = ?1", [&id])?;
            let query = "DELETE FROM player_setting WHERE name = 'emulator' AND value = ?1";
            transaction.execute(query, [&id])?;
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use hub_core::{GameSettings, Group, Scope};
    use rusqlite::Connection;

    use crate::schema;

    use super::*;

    #[test]
    fn pcsx2_starts_without_its_window_unless_the_user_changed_it() {
        let started_with = |id: &str, arguments: &str| {
            let mut connection = Connection::open_in_memory().unwrap();
            schema::update_to(&mut connection, 21);
            let query =
                "INSERT INTO emulator (id, name, program, arguments) VALUES (?1, 'a', 'a', ?2)";
            connection.execute(query, (id, arguments)).unwrap();
            let store = Store::start(connection, Box::new(|error| panic!("{error}"))).unwrap();
            store.emulators().unwrap().swap_remove(0).arguments
        };
        let was = r#"-batch -fullscreen -- "{game}""#;
        let now = r#"-nogui -fullscreen -- "{game}""#;
        assert_eq!(started_with("pcsx2", was), now);
        for (id, own) in [("pcsx2", "-batch {game}"), ("duckstation", was), ("1", was)] {
            assert_eq!(started_with(id, own), own);
        }
    }

    #[test]
    fn nothing_is_played_by_duckstation_any_more() {
        let mut connection = Connection::open_in_memory().unwrap();
        schema::update_to(&mut connection, 22);
        let rows = [
            ("PlayStation", "emulator", "duckstation"),
            ("PlayStation", "steady", "true"),
            ("PlayStation", "scale", "4"),
            ("PlayStation 2", "emulator", "pcsx2"),
        ];
        for (console, name, value) in rows {
            let scope = format!(r#"{{"group":{{"by":"system","name":"{console}"}}}}"#);
            let query = "INSERT INTO player_setting (scope, name, value) VALUES (?1, ?2, ?3)";
            connection.execute(query, (scope, name, value)).unwrap();
        }
        let query = "INSERT INTO emulator (id, name, program, arguments, version)
            VALUES ('duckstation', 'DuckStation', '/a', '', '2026-12-20')";
        connection.execute(query, ()).unwrap();
        let store = Store::start(connection, Box::new(|error| panic!("{error}"))).unwrap();
        let players = store.players().unwrap();
        let games = |console: &str| players.games(&Scope::Group(Group::System(console.into())));
        let kept = GameSettings {
            scale: Some(4),
            ..GameSettings::default()
        };
        assert_eq!(games("PlayStation"), kept);
        assert_eq!(games("PlayStation 2").emulator.as_deref(), Some("pcsx2"));
        // It is still there to be removed, with what it saved.
        assert_eq!(store.emulators().unwrap().len(), 1);
    }

    #[test]
    fn an_emulator_goes_with_what_it_plays() {
        let store = Store::in_memory().unwrap();
        let mut first = Emulator {
            id: "1".into(),
            name: "xemu".into(),
            program: "/opt/ü/xemu".into(),
            arguments: "-dvd_path {game}".into(),
            scripts: Scripts {
                before: Some("true".into()),
                ..Scripts::default()
            },
            version: Some("0.8".into()),
        };
        store.set_emulator(&first).unwrap();
        let second = Emulator {
            id: "2".into(),
            name: "Azahar".into(),
            scripts: Scripts::default(),
            version: None,
            ..first.clone()
        };
        store.set_emulator(&second).unwrap();
        first.scripts.ended = Some("sync".into());
        store.set_emulator(&first).unwrap();
        assert_eq!(store.emulators().unwrap(), [second.clone(), first.clone()]);

        let mut players = store.players().unwrap();
        for (system, emulator) in [("Xbox", &first), ("SNES", &second)] {
            let scope = Scope::Group(Group::System(system.into()));
            let settings = GameSettings {
                emulator: Some(emulator.id.clone()),
                ..GameSettings::default()
            };
            store.set_games(&scope, None, &settings).unwrap();
            players.set_games(scope, settings);
        }
        assert_eq!(store.players().unwrap(), players);
        store.remove_emulator(&first.id);
        players.forget_emulator(&first.id);
        assert_eq!(store.emulators().unwrap(), [second]);
        assert_eq!(store.players().unwrap(), players);
    }
}
