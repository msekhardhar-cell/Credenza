//! The popular emulators that Hub can install: the build of each that Hub was tried with, how it is
//! started, and what it plays. How to move on to a newer one is in DEVELOPMENT.md. Tried on Linux
//! in December 2026.

use std::path::{Path, PathBuf};

use hub_core::{Graphics, System};

use crate::bios::{self, Console};
use crate::download::Download;

use super::Build;

/// A popular emulator.
pub(super) struct Known {
    /// What it is chosen by, and the folder it is in.
    pub id: &'static str,
    /// Its name.
    pub name: &'static str,
    /// What is installed of it.
    pub build: Build,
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
            widescreen: true,
            ..LARGER
        },
        ..plain(
            ("flycast", "Flycast"),
            Build {
                version: "2.7",
                file: Download {
                    url: "https://github.com/flyinghead/flycast/releases/download/\
                          v2.7/flycast-x86_64-2.7.AppImage",
                    sha256: "5b9f8a636a6acb8446bc78fe96650d8cb8233ac9f8ce69665dab3f39a1cbaae1",
                    size: 20_396_536,
                },
            },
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
            settings + &sony_pads()
        })),
        ..plain(
            ("pcsx2", "PCSX2"),
            Build {
                version: "2.8.2",
                file: Download {
                    url: "https://github.com/PCSX2/pcsx2/releases/download/\
                          v2.8.2/pcsx2-v2.8.2-linux-appimage-x64-Qt.AppImage",
                    sha256: "0c46bb6a88aa2782b10853a7b07cf3387ba99cbef2b966372cd2315b8571abea",
                    size: 60_119_544,
                },
            },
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
            Build {
                version: "2.0.2",
                file: Download {
                    url: "https://github.com/hrydgard/ppsspp/releases/download/\
                          v2.0.2/PPSSPP-v2.0.2-anylinux-x86_64.AppImage",
                    sha256: "39c8fbfa9f36794d92f674213e02c5c5ba3a3accab1cb72c6c7c1eb4f2887298",
                    size: 61_331_557,
                },
            },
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
            Build {
                version: "0.0.44-20783",
                file: Download {
                    url: "https://github.com/RPCS3/rpcs3-binaries-linux/releases/download/\
                          build-127867be7ace3eb40b2bdc0ac0b2e75bfedce18b/rpcs3-v0.0.44-20783-127867be_linux64.AppImage",
                    sha256: "4f06dfa1f02b917ae09d19a48ac579365557a4ceb43eb1918f6bb71f6b9d8f89",
                    size: 84_066_152,
                },
            },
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
            Build {
                version: "0.8.141",
                file: Download {
                    url: "https://github.com/xemu-project/xemu/releases/download/\
                          v0.8.141/xemu-0.8.141-x86_64.AppImage",
                    sha256: "0e274471558e4a894e7d95e212a92fe33b22ae4bb283798a78b12139b10ba6e3",
                    size: 18_000_376,
                },
            },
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
            Build {
                version: "3.17.3-1@2026-12-22_1797965352",
                file: Download {
                    url: "https://github.com/pkgforge-dev/gamescope-AppImage/releases/download/\
                          3.17.3-1%402026-12-22_1797965352/gamescope-3.17.3-1-anylinux-x86_64.AppImage",
                    sha256: "6fb3e79cb475202bcf830aae63adcc993914012ddeb65e42f2f86f2578dcb06e",
                    size: 43_020_376,
                },
            },
            &[System::Pc],
            "-f -W {width} -H {height} -- \"{game}\"",
        )
    },
];

/// One that needs nothing else.
const fn plain(
    (id, name): (&'static str, &'static str),
    build: Build,
    systems: &'static [System],
    arguments: &'static str,
) -> Known {
    Known {
        id,
        name,
        build,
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

/// What is on the gamepad of a PlayStation 2, and what that is on others, as PCSX2 calls both.
const SONY_CONTROLS: [(&str, &str); 27] = [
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
    ("Triangle", "FaceNorth"),
    ("Circle", "FaceEast"),
    ("Cross", "FaceSouth"),
    ("Square", "FaceWest"),
];

/// The settings of PCSX2 that have two gamepads for the first two that SDL finds. Its first steps
/// would ask for all of this.
fn sony_pads() -> String {
    let mut settings = String::from("[InputSources]\nSDL = true\n");
    for pad in 0..2 {
        settings += &format!("[Pad{}]\nType = DualShock2\n", pad + 1);
        for (control, on) in SONY_CONTROLS {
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
        let known = KNOWN.iter().find(|known| known.id == "pcsx2").unwrap();
        let configuration = known.first_configuration("/own".as_ref(), "/bios".as_ref());
        let (_, contents) = configuration.unwrap();
        let lines: Vec<_> = contents.lines().collect();
        assert!(lines.contains(&"SetupWizardIncomplete = false"));
        // Each section is there once, with the second gamepad for the second player.
        let of_second = lines.iter().position(|line| *line == "[Pad2]").unwrap();
        let (first, second) = lines.split_at(of_second);
        assert!(first.contains(&"Cross = SDL-0/FaceSouth"));
        assert!(second.contains(&"Cross = SDL-1/FaceSouth"));
        assert_eq!(second.len(), 1 + 1 + 27);
    }

    #[test]
    fn every_build_can_be_checked() {
        for Known { id, build, .. } in KNOWN {
            let Download { url, sha256, size } = build.file;
            assert!(url.starts_with("https://github.com/"), "{id}: {url}");
            assert!(
                url.ends_with(".AppImage") && !url.contains(' '),
                "{id}: {url}"
            );
            // One that moves on would not have the checksum for long.
            assert!(!url.contains("/latest/"), "{id}: {url}");
            let is_digit = |c| matches!(c, '0'..='9' | 'a'..='f');
            assert!(sha256.len() == 64 && sha256.chars().all(is_digit), "{id}");
            assert!((1 << 20..1 << 30).contains(&size), "{id}: {size}");
            assert!(
                build.version.starts_with(|c: char| c.is_ascii_digit()),
                "{id}"
            );
        }
    }
}
