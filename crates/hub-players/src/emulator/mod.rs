//! Emulators besides the RetroArch that comes with Hub (ADR-0041): what to start for a game, and
//! which Hub can install.
//!
//! What Hub installs keeps everything in a folder of its own, and has nothing to do with the same
//! emulator elsewhere on the system.

mod controls;
mod files;
mod keys;
mod known;
mod picture;

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use hub_core::{Emulator, GameSettings, Keys, Offer, RETROARCH, System, Upkeep};
use hub_traits::{LaunchPlan, Scripts};

use crate::bios::{self, Given, Needs};
use crate::download::Download;

use files::Files;
use known::Known;

/// Where SDL takes from what the buttons of gamepads are. Most emulators use it.
const GAMEPADS_VARIABLE: &str = "SDL_GAMECONTROLLERCONFIG";
/// What scripts find the file of the game in.
const GAME_VARIABLE: &str = "CREDENZA_GAME";

/// The variable for more places that libraries are looked for in.
const LIBRARIES_VARIABLE: &str = "LD_LIBRARY_PATH";

/// The folder in that of an emulator that its program is in, as it was unpacked.
pub const PROGRAM: &str = "program";
/// The folders there that it can do without: installing it again brings them back.
pub const REPLACEABLE: [&str; 2] = [PROGRAM, "cache"];
/// What is started of a build that was unpacked.
pub const STARTED: &str = "squashfs-root/AppRun";
/// The folders in that of an emulator for what it keeps, each by the variable that says so.
const KEPT: [(&str, &str); 3] = [
    ("XDG_CONFIG_HOME", "config"),
    ("XDG_DATA_HOME", "data"),
    ("XDG_CACHE_HOME", "cache"),
];

/// A build of an emulator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Build {
    /// Which it is. This is stored with what is installed.
    pub version: &'static str,
    /// The file, which unpacks itself.
    pub file: Download<'static>,
}

/// A game to play.
#[derive(Clone, Copy, Debug)]
pub struct Game<'a> {
    /// What it is for.
    pub system: System,
    /// The file.
    pub file: &'a Path,
    /// What it is started with itself, if it is a program.
    pub arguments: &'a str,
    /// How wide and high the screen is, in pixels.
    pub screen: (u32, u32),
}

/// The gamepads that are connected.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Gamepads {
    /// Their names, in order.
    pub names: Vec<String>,
    /// Where the buttons of these and others are, as SDL writes it.
    pub mappings: Vec<String>,
}

/// The emulators of this Hub, besides its RetroArch.
#[derive(Clone)]
pub struct Emulators {
    folder: PathBuf,
    bios: PathBuf,
}

impl Emulators {
    /// Those with a folder each in `folder`, if Hub installs them, and BIOS files in `bios`.
    pub fn new(folder: impl Into<PathBuf>, bios: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            bios: bios.into(),
        }
    }

    /// The folder for everything of the one with this id that Hub installs.
    pub fn folder_of(&self, id: &str) -> PathBuf {
        self.folder.join(id)
    }

    /// What Hub can install. `upkeep` says how it is with one, by its id.
    pub fn offers(&self, upkeep: impl Fn(&str) -> Upkeep) -> Vec<Offer> {
        let offers = known::all().iter().map(|known| Offer {
            id: known.id.into(),
            name: known.name.into(),
            systems: known.systems.into(),
            graphics: known.graphics,
            upkeep: upkeep(known.id),
        });
        offers.collect()
    }

    /// The BIOS files that the one with this id needs, which can be the RetroArch that comes with
    /// Hub. Nothing is known about those the user added.
    pub fn needs(&self, id: &str) -> Needs {
        let consoles = match find(id) {
            Some(known) => known.bios,
            None if id == RETROARCH => bios::OF_CORES,
            None => &[],
        };
        Needs::new(consoles, &self.bios, self.folder_of(id))
    }

    /// The one with this id once this `version` of it is installed. What the user changed about
    /// the one there `was` is kept.
    pub fn installed(&self, id: &str, version: String, was: Option<&Emulator>) -> Option<Emulator> {
        let known = find(id)?;
        let arguments = was.map_or(known.arguments, |was| &was.arguments);
        Some(Emulator {
            id: id.into(),
            name: known.name.into(),
            program: self.folder_of(id).join(PROGRAM).join(STARTED),
            arguments: arguments.into(),
            scripts: was.map_or_else(Scripts::default, |was| was.scripts.clone()),
            version: Some(version),
        })
    }

    /// The consoles that the one with this id is to play once it is installed: those that nothing
    /// else here can, and PlayStation 2, which it does far better than a core.
    pub fn turned_on_for(id: &str) -> impl Iterator<Item = System> {
        let systems = find(id).map_or(&[][..], |known| known.systems).iter();
        systems
            .copied()
            .filter(|system| system.default_core().is_none() || *system == System::PlayStation2)
    }

    /// The ids of those that Hub can install and that play games for `system`.
    pub fn players_of(system: System) -> impl Iterator<Item = &'static str> {
        let all = known::all().iter();
        let all = all.filter(move |known| known.systems.contains(&system));
        all.map(|known| known.id)
    }

    /// The first configuration of the one with this id: a file and what is in it. It must not take
    /// the place of one that is there.
    pub fn first_configuration(&self, id: &str) -> Option<(PathBuf, String)> {
        find(id)?.first_configuration(&self.folder_of(id), &self.bios)
    }

    /// How `emulator` plays `game`, with the buttons and keys that `settings` have, and drawn like they say. The keyboard and the picture are Hub's
    /// concern only in those it installs. `read` says what is in a file, as some have that among
    /// other settings.
    pub fn launch_plan(
        &self,
        emulator: &Emulator,
        game: Game<'_>,
        settings: &GameSettings,
        gamepads: &Gamepads,
        read: impl Fn(&Path) -> io::Result<String>,
    ) -> LaunchPlan {
        let mappings = match &settings.buttons {
            Some(buttons) => controls::assigned(&gamepads.mappings, buttons),
            None => gamepads.mappings.clone(),
        };
        let mut plan = self.plan(emulator, &mappings);
        let args = words(&emulator.arguments);
        if emulator.version.is_some() {
            let keys = settings.keys.clone();
            let keys = keys.unwrap_or_else(|| Keys::usual(game.system));
            let own = self.folder_of(&emulator.id);
            let about = (own.as_path(), args.as_slice());
            let mut files = Files::new(&read, self.first_configuration(&emulator.id));
            let names = &gamepads.names;
            plan = plan.args(controls::press(
                &emulator.id,
                about,
                &keys,
                names,
                &mut files,
            ));
            if let Some(known) = find(&emulator.id) {
                let picture = known.graphics.on(game.system).picture(settings);
                plan = plan.args(picture::draw(known.id, &own, picture, &mut files));
            }
            for (path, contents) in files.changed() {
                // One of these can be before it was ever started.
                if let Some(folder) = path.parent() {
                    plan = plan.folder(folder);
                }
                plan = plan.file(path, contents);
            }
        }
        let args = args.iter().map(|word| filled(word, game));
        plan = plan
            .args(args)
            .env(GAME_VARIABLE, game.file.display().to_string())
            .scripts(emulator.scripts.clone());
        if game.system != System::Pc {
            return plan;
        }
        // It is a program itself, and may look for its files where it is started.
        plan = plan.args(words(game.arguments));
        match game.file.parent() {
            Some(folder) => plan.in_folder(folder),
            None => plan,
        }
    }

    /// How it is opened by itself, to set something up in it. The scripts are for games.
    pub fn open_plan(&self, emulator: &Emulator, gamepad_mappings: &[String]) -> LaunchPlan {
        self.plan(emulator, gamepad_mappings)
    }

    /// How the one with this id is given `file`. Its `program` may not be in its place yet.
    pub fn give_plan(&self, id: &str, program: &Path, given: Given, file: &Path) -> LaunchPlan {
        let emulator = self
            .installed(id, String::new(), None)
            .map(|known| Emulator {
                program: program.into(),
                ..known
            });
        let plan = emulator.map_or_else(
            || LaunchPlan::new(program),
            |emulator| self.plan(&emulator, &[]),
        );
        plan.args(given.arguments).arg(file)
    }

    fn plan(&self, emulator: &Emulator, gamepad_mappings: &[String]) -> LaunchPlan {
        let mut plan = LaunchPlan::new(&emulator.program);
        if emulator.version.is_some() && find(&emulator.id).is_some_and(Known::runs_programs) {
            plan = plan.of_system();
        } else if emulator.version.is_some() {
            let own = self.folder_of(&emulator.id);
            for (variable, folder) in KEPT {
                let folder = own.join(folder);
                plan = plan.env(variable, folder.display().to_string());
                plan = plan.folder(folder);
            }
            // It comes with its libraries, and others would take their place.
            plan = plan.env(LIBRARIES_VARIABLE, "");
        } else {
            plan = plan.of_system();
        }
        if gamepad_mappings.is_empty() {
            return plan;
        }
        plan.env(GAMEPADS_VARIABLE, gamepad_mappings.join("\n"))
    }
}

fn find(id: &str) -> Option<&'static Known> {
    known::all().iter().find(|known| known.id == id)
}

/// What is installed of the one with this id.
pub fn build(id: &str) -> Option<Build> {
    Some(find(id)?.build)
}

/// `word` with what it says of `game` put in. That need not be UTF-8.
fn filled(word: &str, game: Game<'_>) -> OsString {
    let file = game.file;
    let (width, height) = game.screen;
    let [width, height] = [width, height].map(|size| OsString::from(size.to_string()));
    let mut filled = OsString::new();
    let mut rest = word;
    while let Some(start) = rest.find('{') {
        let (before, from) = rest.split_at(start);
        filled.push(before);
        let known = [
            (hub_core::GAME, Some(file.as_os_str())),
            ("{name}", file.file_stem()),
            ("{folder}", file.parent().map(Path::as_os_str)),
            ("{width}", Some(&*width)),
            ("{height}", Some(&*height)),
        ];
        let known = known.into_iter().find(|(name, _)| from.starts_with(name));
        rest = match known {
            Some((name, value)) => {
                filled.push(value.unwrap_or_default());
                &from[name.len()..]
            }
            None => {
                filled.push("{");
                &from[1..]
            }
        };
    }
    filled.push(rest);
    filled
}

/// The words of `text`, which are apart by spaces unless those are within quotes. A backslash is
/// only itself, as paths of Windows have them.
fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    for c in text.chars() {
        match quote {
            Some(end) if c == end => quote = None,
            None if matches!(c, '"' | '\'') => {
                quote = Some(c);
                // Also for an empty one.
                word.get_or_insert_default();
            }
            None if c.is_whitespace() => words.extend(word.take()),
            _ => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

#[cfg(test)]
mod tests {
    use hub_core::Lack;

    use super::*;

    fn emulators() -> Emulators {
        Emulators::new("/data/emulators", "/data/bios")
    }

    fn emulator(arguments: &str) -> Emulator {
        Emulator {
            id: "1".into(),
            name: "A".into(),
            program: "/opt/a".into(),
            arguments: arguments.into(),
            scripts: Scripts {
                before: Some("mount /games".into()),
                ..Scripts::default()
            },
            version: None,
        }
    }

    fn play(emulators: &Emulators, by: &Emulator, game: &Path, mappings: &[String]) -> LaunchPlan {
        let gamepads = Gamepads {
            names: Vec::new(),
            mappings: mappings.into(),
        };
        let settings = GameSettings::default();
        let game = Game {
            system: System::PlayStation3,
            file: game,
            arguments: "--not-for-this",
            screen: (3840, 2160),
        };
        emulators.launch_plan(by, game, &settings, &gamepads, |_| {
            Err(io::ErrorKind::NotFound.into())
        })
    }

    #[test]
    fn arguments_are_words_with_the_game_in_them() {
        let args = |arguments| {
            let game = Path::new("/my games/Halo {name}.iso");
            let plan = play(&emulators(), &emulator(arguments), game, &[]);
            let args = plan.args_slice().iter();
            args.map(|arg| arg.to_str().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(args("{game}"), ["/my games/Halo {name}.iso"]);
        assert_eq!(
            args("  -fullscreen --dvd=\"{game}\" '' 'a b'\t{x} "),
            [
                "-fullscreen",
                "--dvd=/my games/Halo {name}.iso",
                "",
                "a b",
                "{x}"
            ]
        );
        assert_eq!(
            args(r"-path {folder} {name} C:\a"),
            ["-path", "/my games", "Halo {name}", r"C:\a"]
        );
        assert!(args("").is_empty());
    }

    #[test]
    fn a_game_for_the_pc_is_a_program_with_arguments_of_its_own() {
        let game = Game {
            system: System::Pc,
            file: Path::new("/my games/ninja/ninja"),
            arguments: "--name \"a b\" {game}",
            screen: (3840, 2160),
        };
        let by = emulator("-f -W {width} -H {height} -- \"{game}\"");
        let (settings, pads) = (GameSettings::default(), Gamepads::default());
        let read = |_: &Path| Err(io::ErrorKind::NotFound.into());
        let plan = emulators().launch_plan(&by, game, &settings, &pads, read);
        let expected = [
            "-f",
            "-W",
            "3840",
            "-H",
            "2160",
            "--",
            "/my games/ninja/ninja",
            "--name",
            "a b",
            "{game}",
        ];
        assert_eq!(plan.args_slice(), expected);
        assert_eq!(plan.working_folder(), Some(Path::new("/my games/ninja")));
        let other = play(&emulators(), &by, Path::new("/a/b.iso"), &[]);
        assert_eq!(other.working_folder(), None);
        assert_eq!(other.args_slice().last().unwrap(), "/a/b.iso");
    }

    #[test]
    fn scripts_are_for_games_only() {
        let (emulator, pads) = (emulator("{game}"), ["03,A,a:b0".to_string()]);
        let plan = play(&emulators(), &emulator, Path::new("/a.iso"), &pads);
        assert_eq!(plan.program(), Path::new("/opt/a"));
        assert_eq!(plan.own_scripts(), &emulator.scripts);
        let pads_are_told = ("SDL_GAMECONTROLLERCONFIG".into(), "03,A,a:b0".into());
        let game = ("CREDENZA_GAME".into(), "/a.iso".into());
        assert_eq!(plan.env_slice(), [pads_are_told.clone(), game]);

        let open = emulators().open_plan(&emulator, &pads);
        assert!(open.args_slice().is_empty());
        assert!(plan.is_of_system() && open.is_of_system());
        assert_eq!(open.own_scripts(), &Scripts::default());
        assert_eq!(open.env_slice(), [pads_are_told]);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn what_hub_installs_keeps_to_its_folder() {
        let root = std::env::temp_dir().join(format!("hub-emulators-{}", std::process::id()));
        let emulators = Emulators::new(root.join("emulators"), root.join("bios"));
        let rpcs3 = emulators.installed("rpcs3", "1".into(), None).unwrap();
        let folder = emulators.folder_of("rpcs3");
        assert!(rpcs3.program.starts_with(&folder));
        let plan = play(&emulators, &rpcs3, Path::new("/a.iso"), &[]);
        assert!(!plan.is_of_system());
        let args = plan.args_slice();
        assert_eq!(args[..2], ["--input-config", "hub"]);
        assert_eq!(args[2..], ["--no-gui", "--fullscreen", "/a.iso"]);
        let [(controls, _), (picture, _)] = plan.files() else {
            panic!("expected two files");
        };
        assert!(picture.ends_with("config/rpcs3/config.yml"));
        assert!(controls.starts_with(&folder));
        let config = folder.join("config");
        assert!(plan.folders().contains(&config));
        let variable = ("XDG_CONFIG_HOME".into(), config.display().to_string());
        assert!(plan.env_slice().contains(&variable));

        let (path, contents) = emulators.first_configuration("rpcs3").unwrap();
        assert!(path.starts_with(&config));
        assert_eq!(contents, "[Meta]\nuseRichPresence = false\n");

        // It is given its firmware by the program that is not in its place yet.
        let given = Given {
            arguments: &["--installfw"],
            has: "a",
        };
        let program = Path::new("/new/AppRun");
        let give = emulators.give_plan("rpcs3", program, given, Path::new("/a.pup"));
        assert_eq!(give.program(), program);
        assert_eq!(give.args_slice(), ["--installfw", "/a.pup"]);
        assert!(give.env_slice().contains(&variable));
        let games = [(System::PlayStation3, None)];
        let lacking = |id| emulators.needs(id).lacking(games);
        assert_eq!(lacking("rpcs3"), [Lack::new(System::PlayStation3, None)]);
        assert!(lacking(RETROARCH).is_empty() && lacking("1").is_empty());

        // A newer version is as the user set up the one before.
        let was = Emulator {
            arguments: "--own".into(),
            ..rpcs3
        };
        let new = emulators
            .installed("rpcs3", "2".into(), Some(&was))
            .unwrap();
        assert_eq!(new.arguments, "--own");
        assert_eq!(new.version.as_deref(), Some("2"));
        assert_eq!(emulators.installed("abc", "2".into(), None), None);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn games_for_the_pc_keep_their_files_where_they_are() {
        let ids: Vec<_> = Emulators::players_of(System::Pc).collect();
        let [id] = ids[..] else {
            panic!("expected one");
        };
        let by = emulators().installed(id, "1".into(), None).unwrap();
        let game = Game {
            system: System::Pc,
            file: Path::new("/g/ninja"),
            arguments: "",
            screen: (1920, 1080),
        };
        let (settings, pads) = (GameSettings::default(), Gamepads::default());
        let read = |_: &Path| Err(io::ErrorKind::NotFound.into());
        let plan = emulators().launch_plan(&by, game, &settings, &pads, read);
        let expected = ["-f", "-W", "1920", "-H", "1080", "--", "/g/ninja"];
        assert_eq!(plan.args_slice(), expected);
        assert!(plan.is_of_system());
        assert!(plan.folders().is_empty() && plan.files().is_empty());
        assert_eq!(
            plan.env_slice(),
            [("CREDENZA_GAME".into(), "/g/ninja".into())]
        );
    }

    #[test]
    fn few_consoles_are_turned_on_by_themselves() {
        for known in known::all() {
            let only: Vec<_> = Emulators::turned_on_for(known.id).collect();
            let expected: &[System] = match known.id {
                "pcsx2" => &[System::PlayStation2],
                "rpcs3" => &[System::PlayStation3],
                "xemu" => &[System::Xbox],
                "gamescope" => &[System::Pc],
                _ => &[],
            };
            assert_eq!(only, expected, "{}", known.id);
        }
    }
}
