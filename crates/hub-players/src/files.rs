//! The `file-explorer` — what to start to look after files (ADR-0074).
//!
//! It plays nothing, but is started like a player. Its command line is described in
//! `docs/FILE_EXPLORER.md`.

use std::path::{Path, PathBuf};

use hub_traits::LaunchPlan;

/// The file name of the explorer, without what the platform adds to it.
pub const PROGRAM: &str = "file-explorer";

/// Has `program`, a file-explorer, offer the folders `places` to begin at. `gamepad_mappings` say
/// where the buttons of gamepads are, as SDL writes it.
pub fn launch_plan(
    program: &Path,
    places: impl IntoIterator<Item = PathBuf>,
    gamepad_mappings: &[String],
) -> LaunchPlan {
    let plan = LaunchPlan::new(program)
        .arg("--stdio")
        .piped(hub_pipe::quit());
    let plan = places
        .into_iter()
        .fold(plan, |plan, place| plan.arg("--place").arg(place));
    gamepad_mappings.iter().fold(plan, |plan, mapping| {
        plan.arg("--gamepad-mapping").arg(mapping)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_told_of_places_and_gamepads() {
        let places = ["/games", "/my videos"].map(PathBuf::from);
        let plan = launch_plan(Path::new("fe"), places, &["0300,Pad,a:b0".into()]);
        assert_eq!(plan.program(), Path::new("fe"));
        let expected = [
            "--stdio",
            "--place",
            "/games",
            "--place",
            "/my videos",
            "--gamepad-mapping",
            "0300,Pad,a:b0",
        ];
        assert_eq!(plan.args_slice(), expected);
        assert_eq!(plan.pipe(), Some(&*hub_pipe::quit()));
    }
}
