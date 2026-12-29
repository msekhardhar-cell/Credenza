//! The `hub-compositor`, which shows the player of a game in a part of the screen (ADR-0088).
//!
//! What it says is described in `docs/PIPE.md`.

use std::path::Path;

use hub_core::Placement;
use hub_traits::LaunchPlan;

pub use hub_pipe::compositor::Said;

/// The file name of the compositor, without what the platform adds to it.
pub const PROGRAM: &str = "hub-compositor";

/// Has what `plan` starts shown at `place` by the `compositor`. If `overlay_key`, Shift+Tab is
/// heard by that and not by the player.
pub fn show(
    plan: LaunchPlan,
    compositor: &Path,
    place: Placement,
    overlay_key: bool,
) -> LaunchPlan {
    let region = place.region().map(|part| part.to_string()).join(",");
    let key = overlay_key.then_some("--overlay-key");
    let args = ["--stdio", "--region", &region].into_iter();
    let args = args.chain(key).chain(["--"]);
    plan.started_by(compositor, args).piped(hub_pipe::quit())
}

/// The line that has it hold the player where it is, or let that go on.
pub fn hold(on: bool) -> Option<String> {
    hub_pipe::line(&hub_pipe::compositor::Asked::Hold { on })
}

/// What it said with this `line`.
pub fn read(line: &str) -> Option<Said> {
    hub_pipe::read(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_keeps_all_that_its_plan_says() {
        let plan = LaunchPlan::new("/opt/emulator")
            .args(["-full", "a b.iso"])
            .env("A", "1")
            .file("/a", "x");
        let shown = |place, key| show(plan.clone(), "/opt/hub-compositor".as_ref(), place, key);
        let left = shown(Placement::Left, true);
        assert_eq!(left.program(), Path::new("/opt/hub-compositor"));
        let expected = [
            "--stdio",
            "--region",
            "0.03,0.125,0.75,0.75",
            "--overlay-key",
            "--",
            "/opt/emulator",
            "-full",
            "a b.iso",
        ];
        assert_eq!(left.args_slice(), expected);
        assert_eq!(left.env_slice(), plan.env_slice());
        assert_eq!(left.files(), plan.files());
        assert!(left.pipe().is_some());
        let whole = shown(Placement::Whole, false);
        assert_eq!(whole.args_slice()[2..5], ["0,0,1,1", "--", "/opt/emulator"]);
    }
}
