//! Emulators besides the RetroArch that comes with Hub (ADR-0041).

use std::path::{Path, PathBuf};

use hub_traits::Scripts;

use crate::player::Graphics;
use crate::system::System;

/// What [`GameSettings::emulator`](crate::GameSettings::emulator) is for the RetroArch that comes
/// with Hub.
pub const RETROARCH: &str = "retroarch";

/// What stands for the file of the game among the arguments of an emulator.
pub const GAME: &str = "{game}";

/// A program that plays games.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Emulator {
    /// What it is chosen by.
    pub id: String,
    /// What the user calls it.
    pub name: String,
    /// The program.
    pub program: PathBuf,
    /// What it is started with, as for a shell: [`GAME`] stands for the file, `{name}` for its name
    /// without what comes after the dot, and `{folder}` for the folder it is in. `{width}` and
    /// `{height}` are how large the screen is.
    pub arguments: String,
    /// What runs around it.
    pub scripts: Scripts,
    /// The version of one that Hub installed. The user added the others.
    pub version: Option<String>,
}

/// A popular emulator that Hub can install.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Offer {
    /// The [`id`](Emulator::id) it has once it is installed.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The consoles it plays.
    pub systems: Vec<System>,
    /// How it can draw 3D.
    pub graphics: Graphics,
    /// How it is with it.
    pub upkeep: Upkeep,
}

/// How it is with an emulator that Hub takes care of.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Upkeep {
    /// Whether there are games it cannot play without BIOS files that are not there.
    pub lacks_bios: bool,
    /// How far installing or updating it is, in percent, while that goes on.
    pub progress: Option<u8>,
}

impl Emulator {
    /// One that the user adds, besides those `there` are.
    pub(crate) fn new(program: &Path, there: &[Self]) -> Self {
        let numbers = there.iter().filter_map(|other| other.id.parse().ok());
        let last: u32 = numbers.max().unwrap_or(0);
        let name = program.file_stem().unwrap_or(program.as_os_str());
        Self {
            id: last.saturating_add(1).to_string(),
            name: name.to_string_lossy().into(),
            program: program.into(),
            arguments: format!("\"{GAME}\""),
            scripts: Scripts::default(),
            version: None,
        }
    }
}
