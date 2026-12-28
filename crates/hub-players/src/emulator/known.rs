//! The popular emulators that Hub can install: where the official build of each is, how it is
//! started, and what it plays. Tried on Linux in December 2026.

use std::path::{Path, PathBuf};

use hub_core::{Graphics, System};

use crate::bios::{self, Console};
use crate::release::Releases;

/// A popular emulator.
pub(super) struct Known {
    /// What it is chosen by, and the folder it is in.
    pub id: &'static str,
    /// Its name.
    pub name: &'static str,
    /// Where its makers release it.
    pub releases: Releases,
    /// What it plays.
    pub systems: &'static [System],
    /// How it can draw 3D. [`picture`](super::picture) tells it.
    pub graphics: Graphics,
    /// What it is started with.
    pub arguments: &'static str,
    /// The consoles whose BIOS it takes.
    pub bios: &'static [Console],
    /// The first configuration: where it is among its own files, and what is in it, for the folder
    /// with BIOS files.
    pub configuration: Option<(&'static str, Configuration)>,
}

/// Where some keep their settings, among their own files.
pub(super) const DUCKSTATION: &str = "config/duckstation/settings.ini";
pub(super) const PCSX2: &str = "config/PCSX2/inis/PCSX2.ini";
pub(super) const RPCS3: &str = "config/rpcs3/config.yml";
pub(super) const XEMU: &str = "data/xemu/xemu/xemu.toml";

/// What a file has in it, for the folder with BIOS files.
type Configuration = fn(&Path) -> String;

/// Of one that can draw 3D larger, and nothing else.
const LARGER: Graphics = Graphics {
    most_scale: 8,
    ..Graphics::PLAIN
};

/// Whether there are builds for this machine.
const HAS_BUILDS: bool = cfg!(all(target_os = "linux", target_arch = "x86_64"));

/// Those there are for this machine, by name.
pub(super) fn all() -> &'static [Known] {
    if HAS_BUILDS { KNOWN } else { &[] }
}

pub(super) const KNOWN: &[Known] = &[
    Known {
        graphics: Graphics {
            antialiasing: true,
            widescreen: true,
            steady: true,
            ..LARGER
        },
        bios: &[bios::PLAYSTATION],
        configuration: Some((DUCKSTATION, |bios| {
            let settings = ini(&[
                ("Main", "SettingsVersion", "3".into()),
                ("Main", "SetupWizardIncomplete", "false".into()),
                ("BIOS", "SearchDirectory", bios.display().to_string()),
                ("AutoUpdater", "CheckAtStartup", "false".into()),
            ]);
            settings + &sony_pads("AnalogController", ["Y", "B", "A", "X"])
        })),
        ..plain(
            ("duckstation", "DuckStation"),
            "stenzek/duckstation",
            ("DuckStation-x64", ".AppImage"),
            &[System::PlayStation],
            "-batch -fullscreen -- \"{game}\"",
        )
    },
    Known {
        graphics: Graphics {
            widescreen: true,
            ..LARGER
        },
        ..plain(
            ("flycast", "Flycast"),
            "flyinghead/flycast",
            ("flycast-x86_64", ".AppImage"),
            &[System::Dreamcast],
            "-config window:fullscreen=yes \"{game}\"",
        )
    },
    Known {
        graphics: Graphics {
            widescreen: true,
            ..LARGER
        },
        bios: &[bios::PLAYSTATION_2],
        configuration: Some((PCSX2, |bios| {
            let folder = |name| bios.join("pcsx2").join(name).display().to_string();
            let settings = ini(&[
                ("UI", "SettingsVersion", "1".into()),
                ("UI", "SetupWizardIncomplete", "false".into()),
                ("Folders", "Bios", folder("bios")),
                // Those of the core, so that a game finds what it saved with either.
                ("Folders", "MemoryCards", folder("memcards")),
                ("AutoUpdater", "CheckAtStartup", "false".into()),
            ]);
            let shapes = ["FaceNorth", "FaceEast", "FaceSouth", "FaceWest"];
            settings + &sony_pads("DualShock2", shapes)
        })),
        ..plain(
            ("pcsx2", "PCSX2"),
            "PCSX2/pcsx2",
            ("pcsx2-", "-linux-appimage-x64-Qt.AppImage"),
            &[System::PlayStation2],
            // Its main window would show before the game does.
            "-nogui -fullscreen -- \"{game}\"",
        )
    },
    Known {
        graphics: Graphics {
            antialiasing: true,
            ..LARGER
        },
        ..plain(
            ("ppsspp", "PPSSPP"),
            "hrydgard/ppsspp",
            ("PPSSPP-", "-x86_64.AppImage"),
            &[System::PlayStationPortable],
            "--fullscreen \"{game}\"",
        )
    },
    Known {
        // Games are 720 lines high already.
        graphics: Graphics {
            most_scale: 4,
            ..LARGER
        },
        bios: &[bios::PLAYSTATION_3],
        // For telling Discord what is played it would write into the user's home.
        configuration: Some(("config/rpcs3/GuiConfigs/CurrentSettings.ini", |_| {
            ini(&[("Meta", "useRichPresence", "false".into())])
        })),
        ..plain(
            ("rpcs3", "RPCS3"),
            "RPCS3/rpcs3-binaries-linux",
            ("rpcs3-", "_linux64.AppImage"),
            &[System::PlayStation3],
            "--no-gui --fullscreen \"{game}\"",
        )
    },
    Known {
        bios: &[bios::XBOX],
        configuration: Some((XEMU, |bios| {
            let file = |name: &str| {
                let path = bios.join("xbox").join(name).display().to_string();
                // As a text of TOML, which JSON's are too.
                serde_json::Value::from(path).to_string()
            };
            format!(
                "[general]\nshow_welcome = false\n\n\
                 [general.updates]\ncheck = false\n\n\
                 [sys.files]\nbootrom_path = {}\nflashrom_path = {}\nhdd_path = {}\n",
                file("mcpx_1.0.bin"),
                file("bios.bin"),
                file("xbox_hdd.qcow2"),
            )
        })),
        ..plain(
            ("xemu", "xemu"),
            "xemu-project/xemu",
            ("xemu-", "-x86_64.AppImage"),
            &[System::Xbox],
            "-full-screen -dvd_path \"{game}\"",
        )
    },
    // Its makers release no builds, so this one is by others (ADR-0079). It fills the screen with
    // any window, and tells the game that the screen is as large as it says.
    Known {
        graphics: Graphics::PLAIN,
        ..plain(
            ("gamescope", "gamescope"),
            "pkgforge-dev/gamescope-AppImage",
            ("gamescope-", "-anylinux-x86_64.AppImage"),
            &[System::Pc],
            "-f -W {width} -H {height} -- \"{game}\"",
        )
    },
];

/// One that needs nothing else.
const fn plain(
    (id, name): (&'static str, &'static str),
    repository: &'static str,
    file: (&'static str, &'static str),
    systems: &'static [System],
    arguments: &'static str,
) -> Known {
    Known {
        id,
        name,
        releases: Releases { repository, file },
        systems,
        graphics: LARGER,
        arguments,
        bios: &[],
        configuration: None,
    }
}

/// A file of lines such as `key = value` in sections, of which those that are the same follow each
/// other.
fn ini(values: &[(&str, &str, String)]) -> String {
    let mut file = String::new();
    let mut last = "";
    for (section, key, value) in values {
        if *section != last {
            file += &format!("[{section}]\n");
            last = section;
        }
        file += &format!("{key} = {value}\n");
    }
    file
}

/// What is on a gamepad of a PlayStation besides its four shapes, and what that is on others as
/// SDL calls it. DuckStation and PCSX2 name both alike.
const SONY_CONTROLS: [(&str, &str); 23] = [
    ("Up", "DPadUp"),
    ("Right", "DPadRight"),
    ("Down", "DPadDown"),
    ("Left", "DPadLeft"),
    ("Select", "Back"),
    ("Start", "Start"),
    ("Analog", "Guide"),
    ("L1", "LeftShoulder"),
    ("R1", "RightShoulder"),
    ("L2", "+LeftTrigger"),
    ("R2", "+RightTrigger"),
    ("L3", "LeftStick"),
    ("R3", "RightStick"),
    ("LUp", "-LeftY"),
    ("LRight", "+LeftX"),
    ("LDown", "+LeftY"),
    ("LLeft", "-LeftX"),
    ("RUp", "-RightY"),
    ("RRight", "+RightX"),
    ("RDown", "+RightY"),
    ("RLeft", "-RightX"),
    ("LargeMotor", "LargeMotor"),
    ("SmallMotor", "SmallMotor"),
];

/// The settings of DuckStation and PCSX2 that have two gamepads of this `kind` for the first two
/// that SDL finds. `shapes` are the buttons above, to the right, below and to the left, as the
/// emulator calls them. Their first steps would ask for all of this.
fn sony_pads(kind: &str, shapes: [&str; 4]) -> String {
    let mut settings = String::from("[InputSources]\nSDL = true\n");
    let shapes = ["Triangle", "Circle", "Cross", "Square"]
        .into_iter()
        .zip(shapes);
    let controls: Vec<_> = SONY_CONTROLS.into_iter().chain(shapes).collect();
    for pad in 0..2 {
        settings += &format!("[Pad{}]\nType = {kind}\n", pad + 1);
        for (control, on) in &controls {
            settings += &format!("{control} = SDL-{pad}/{on}\n");
        }
    }
    settings
}

impl Known {
    /// Whether what it plays are programs of the user. They run as they do without Hub: outside of
    /// its sandbox, and with their files where they always are.
    pub(super) fn runs_programs(&self) -> bool {
        self.systems.contains(&System::Pc)
    }

    /// Where the first configuration belongs in the folder `own`, and what is in it.
    pub(super) fn first_configuration(&self, own: &Path, bios: &Path) -> Option<(PathBuf, String)> {
        let (path, contents) = self.configuration?;
        Some((own.join(path), contents(bios)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_configuration_leaves_nothing_to_ask() {
        for (id, cross) in [("duckstation", "A"), ("pcsx2", "FaceSouth")] {
            let known = KNOWN.iter().find(|known| known.id == id).unwrap();
            let configuration = known.first_configuration("/own".as_ref(), "/bios".as_ref());
            let (_, contents) = configuration.unwrap();
            let lines: Vec<_> = contents.lines().collect();
            assert!(lines.contains(&"SetupWizardIncomplete = false"), "{id}");
            // Each section is there once, with the second gamepad for the second player.
            let of_second = lines.iter().position(|line| *line == "[Pad2]").unwrap();
            let (first, second) = lines.split_at(of_second);
            assert!(first.contains(&&*format!("Cross = SDL-0/{cross}")), "{id}");
            assert!(second.contains(&&*format!("Cross = SDL-1/{cross}")), "{id}");
            assert_eq!(second.len(), 1 + 1 + 27, "{id}");
        }
    }
}
