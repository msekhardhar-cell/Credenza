//! The comic-reader as it is on this machine (ADR-0036).

use std::path::{Path, PathBuf};

use hub_core::{ComicSettings, LibraryItem, ReadingDirection};
use hub_traits::LaunchPlan;

use super::launch::{covers_plan, launch_plan, positions_plan};

/// What reads comics.
pub struct ComicReader {
    program: PathBuf,
}

impl ComicReader {
    /// The one that is `program`.
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }

    /// How to show `comic` by these `settings`, and the direction it has if it does not say
    /// its own. If `anew`, it does not go on where it was left. `gamepad_mappings` say where the buttons of gamepads are, as SDL writes it.
    pub fn launch_plan(
        &self,
        (comic, anew): (&LibraryItem, bool),
        settings: (ComicSettings, Option<ReadingDirection>),
        gamepad_mappings: &[String],
    ) -> LaunchPlan {
        let (settings, usual) = settings;
        launch_plan(
            &self.program,
            (&comic.source, anew),
            (&settings, usual),
            gamepad_mappings,
        )
    }

    /// How to make `covers`, each a comic and the file for it, listed in the file `list`.
    pub fn covers_plan<'a>(
        &self,
        covers: impl IntoIterator<Item = (&'a Path, &'a Path)>,
        list: &Path,
    ) -> LaunchPlan {
        covers_plan(&self.program, covers, list)
    }

    /// How to have it say how far each comic was read, also without Hub.
    pub fn positions_plan(&self) -> LaunchPlan {
        positions_plan(&self.program)
    }
}
