//! The music-player as it is on this machine.

use std::path::PathBuf;

use hub_core::{MusicSettings, Output};
use hub_pipe::music::Track;
use hub_traits::LaunchPlan;

use super::launch::{Listening, devices_plan, launch_plan, opening};

/// What plays music.
pub struct MusicPlayer {
    program: PathBuf,
}

impl MusicPlayer {
    /// The one that is `program`.
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }

    /// How to play the `tracks` from the one at the place `start` on, on the device `output`,
    /// with what is set for `all`. `gamepad_mappings` say where the buttons of gamepads are, as
    /// SDL writes it.
    pub fn listening(
        &self,
        tracks: Vec<Track>,
        start: usize,
        (all, output): (&MusicSettings, Option<&Output>),
        gamepad_mappings: &[String],
    ) -> Listening {
        Listening {
            plan: launch_plan(&self.program, gamepad_mappings),
            opening: opening(tracks, start, (all, output)),
        }
    }

    /// How to have it say what it can play on; see [`outputs`](super::outputs).
    pub fn devices_plan(&self) -> LaunchPlan {
        devices_plan(&self.program)
    }
}
