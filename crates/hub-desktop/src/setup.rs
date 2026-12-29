//! What the user's settings come down to.

use hub_core::{
    ACCENTS, DEFAULT_SIZE, DisplayChoice, FolderUse, Folders, GamepadStyle, KeyboardStyle,
    Language, MouseStyle, MusicPlace, Output, PcGame, SIZES, Service, Soundtrack, TimeStyle,
    Volumes,
};
use hub_display::window::zoom::Display;
use hub_library::Roots;
use hub_metadata::Settings as Lookups;
use hub_store::Settings;

/// What the user's settings come down to, with defaults for what is not set.
pub struct Setup {
    /// The directories to scan.
    pub roots: Roots,
    /// The same, as the settings tab shows them.
    pub folders: Vec<Folders>,
    /// The games for the PC.
    pub pc_games: Vec<PcGame>,
    /// Whether and how to go online.
    pub lookups: Lookups,
    /// The language of the interface.
    pub language: Language,
    /// How Hub uses the screen.
    pub display: Display,
    /// What Hub shows on.
    pub displays: DisplayChoice,
    /// The color of what is on or chosen.
    pub accent: [u8; 3],
    /// How dates and times are shown.
    pub time: TimeStyle,
    /// How loud it is.
    pub volumes: Volumes,
    /// What everything is played on, unless that is up to the system.
    pub output: Option<Output>,
    /// How the keyboard is set up.
    pub keyboard: KeyboardStyle,
    /// How the mouse is set up, where that is up to Hub.
    pub mouse: MouseStyle,
    /// How gamepads are set up, apart from their buttons.
    pub gamepads: GamepadStyle,
    /// The background music that is chosen.
    pub music: Soundtrack,
}

impl Setup {
    /// Goes by `settings`, and scans `usual` where no folders are chosen.
    pub fn new(settings: &Settings, usual: &Roots) -> Self {
        let mut roots = usual.clone();
        let folders = FolderUse::ALL.map(|of| {
            let chosen = settings.folders(of);
            let default = chosen.is_none();
            let paths = roots.of(of);
            if let Some(chosen) = chosen {
                *paths = chosen;
            }
            Folders {
                of,
                paths: paths.clone(),
                default,
            }
        });
        let pc_games = settings.pc_games();
        roots.pc_games = pc_games.iter().map(|game| game.program.clone()).collect();
        let usual = Volumes::default();
        let mut music = Soundtrack::default();
        for place in MusicPlace::ALL {
            music.set(place, settings.music(place).unwrap_or_default());
        }
        let key = |service| settings.key(service).map(String::from);
        // Another version of Hub can have others.
        let accent = settings.accent().filter(|accent| ACCENTS.contains(accent));
        Self {
            accent: accent.unwrap_or(ACCENTS[0]),
            time: settings.time(),
            roots,
            pc_games,
            folders: folders.into(),
            lookups: Lookups {
                online: settings.online().unwrap_or(false),
                tmdb_key: key(Service::Tmdb),
                comicvine_key: key(Service::ComicVine),
                rawg_key: key(Service::Rawg),
            },
            language: settings.language().unwrap_or_default(),
            display: Display {
                fullscreen: settings.fullscreen().unwrap_or(true),
                size: nearest_size(settings.size().unwrap_or(DEFAULT_SIZE)),
            },
            displays: settings.displays(),
            music,
            output: settings.output(),
            keyboard: settings.keyboard(),
            mouse: settings.mouse(),
            gamepads: settings.gamepads(),
            volumes: Volumes {
                sounds: settings.sound_volume().unwrap_or(usual.sounds).min(100),
                music: settings.music_volume().unwrap_or(usual.music).min(100),
            },
        }
    }
}

/// The size there is that is closest to `size`: another version of Hub can have others.
fn nearest_size(size: u32) -> u32 {
    let nearest = SIZES.into_iter().min_by_key(|other| other.abs_diff(size));
    nearest.unwrap_or(DEFAULT_SIZE)
}

#[cfg(test)]
mod tests {
    use hub_core::ContentKind;

    use super::*;
    use crate::storage::Storage;

    #[test]
    fn a_size_there_is_not_becomes_one_there_is() {
        let sizes = [0, 100, 113, 4_000].map(nearest_size);
        assert_eq!(sizes, [80, 100, 110, 110]);
    }

    #[test]
    fn chosen_folders_replace_the_usual_ones_of_their_use_only() {
        let storage = Storage::in_memory().unwrap();
        let usual = Roots {
            games: vec!["/roms".into()],
            music: vec!["/music".into()],
            ..Roots::default()
        };
        let mut settings = storage.settings.borrow_mut();
        let games = FolderUse::Content(ContentKind::Game);
        settings.set_folders(games, Some(&[])).unwrap();
        let setup = Setup::new(&settings, &usual);
        assert!(setup.roots.games.is_empty());
        assert_eq!(setup.roots.music, usual.music);
        let default = setup.folders.iter().filter(|folders| folders.default);
        assert_eq!(default.count(), FolderUse::ALL.len() - 1);
    }
}
