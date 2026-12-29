//! The `hub-compositor`, which shows the player of a game in a part of the screen (ADR-0088).
//!
//! What it says is described in `docs/PIPE.md`.

use std::ffi::OsStr;
use std::path::Path;

use hub_core::decor::Area;
use hub_traits::LaunchPlan;

use hub_pipe::compositor::Asked;
pub use hub_pipe::compositor::Said;

/// The file name of the compositor, without what the platform adds to it.
pub const PROGRAM: &str = "hub-compositor";

/// Tells the player that something of its colors is behind it, where it shows nothing itself.
const GLOW: &str = "HUB_GLOW";

/// What of the screen the player has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    pub area: Area,
    /// Whether what is around it has its colors.
    pub glow: bool,
}

/// Has what `plan` starts shown by the `compositor`, in this `part` of the sheet or else all over
/// the screen. If `overlay_key`, Shift+Tab is
/// heard by that and not by the player.
pub fn show(
    plan: LaunchPlan,
    compositor: &Path,
    part: Option<Part>,
    overlay_key: bool,
) -> LaunchPlan {
    let plan = match part {
        Some(Part { glow: true, .. }) => plan.env(GLOW, "1"),
        _ => plan,
    };
    let args = arguments(part, overlay_key).into_iter();
    let args = args.chain(["--".into()]);
    plan.started_by(compositor, args).piped(hub_pipe::quit())
}

/// Has the `compositor` show in the same way what comes to the `socket`, which is there once it
/// [listens](Said::Listens). For programs that it cannot start, as they are outside of the sandbox
/// that it is in.
pub fn wait(compositor: &Path, part: Option<Part>, overlay_key: bool, socket: &Path) -> LaunchPlan {
    LaunchPlan::new(compositor)
        .args(arguments(part, overlay_key))
        .arg("--socket")
        .arg(socket)
        .piped(hub_pipe::quit())
}

/// Has what `plan` starts come to the `socket`, if it can: some programs only know X11, and then
/// the desktop shows them.
pub fn come(plan: LaunchPlan, socket: &OsStr) -> LaunchPlan {
    let socket = socket.to_string_lossy();
    let plan = plan.env("WAYLAND_DISPLAY", socket);
    let ask = |plan: LaunchPlan, (name, value): &(&str, &str)| plan.env(*name, *value);
    RATHER_WAYLAND.iter().fold(plan, ask)
}

/// What has toolkits take Wayland if they can, where some would rather have X11.
const RATHER_WAYLAND: &[(&str, &str)] = &[
    ("QT_QPA_PLATFORM", "wayland;xcb"),
    ("GDK_BACKEND", "wayland,x11"),
    // SDL 2 and SDL 3.
    ("SDL_VIDEODRIVER", "wayland,x11"),
    ("SDL_VIDEO_DRIVER", "wayland,x11"),
];

fn arguments(part: Option<Part>, overlay_key: bool) -> Vec<String> {
    let mut args = vec!["--stdio".into()];
    if let Some(Part { area, glow }) = part {
        let part = area.fractions().map(|fraction| fraction.to_string());
        args.extend(["--region".into(), part.join(",")]);
        args.extend(glow.then(|| "--glow".into()));
    }
    args.extend(overlay_key.then(|| "--overlay-key".into()));
    args
}

/// The line that has it hold the player where it is, or let that go on.
pub fn hold(on: bool) -> Option<String> {
    hub_pipe::line(&Asked::Hold { on })
}

/// The line that gives the player this `part`, or all of the screen.
pub fn region(part: Option<Part>) -> Option<String> {
    hub_pipe::line(&Asked::Region {
        part: part.map(|part| part.area.fractions()),
        glow: part.is_some_and(|part| part.glow),
    })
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
        let area = Area {
            x: 64,
            y: 90,
            width: 960,
            height: 540,
        };
        let shown = |part, key| show(plan.clone(), "/opt/hub-compositor".as_ref(), part, key);
        let left = shown(Some(Part { area, glow: true }), true);
        assert_eq!(left.program(), Path::new("/opt/hub-compositor"));
        let expected = [
            "--stdio",
            "--region",
            "0.05,0.125,0.75,0.75",
            "--glow",
            "--overlay-key",
            "--",
            "/opt/emulator",
            "-full",
            "a b.iso",
        ];
        assert_eq!(left.args_slice(), expected);
        let env = [("A".into(), "1".into()), (GLOW.into(), "1".into())];
        assert_eq!(left.env_slice(), env);
        assert_eq!(left.files(), plan.files());
        assert!(left.pipe().is_some());
        let whole = shown(None, false);
        assert_eq!(whole.env_slice(), plan.env_slice());
        assert_eq!(whole.args_slice()[..3], ["--stdio", "--", "/opt/emulator"]);
    }

    #[test]
    fn a_program_that_it_does_not_start_is_told_where_to_come() {
        let socket = Path::new("/run/user/1/credenza");
        let wait = wait("hub-compositor".as_ref(), None, true, socket);
        let expected = [
            "--stdio",
            "--overlay-key",
            "--socket",
            "/run/user/1/credenza",
        ];
        assert_eq!(wait.args_slice(), expected);
        assert!(wait.pipe().is_some());
        let game = LaunchPlan::new("/g/ninja").arg("-x").of_system();
        let come = come(game.clone(), socket.as_os_str());
        assert!(come.is_of_system());
        assert_eq!(come.args_slice(), game.args_slice());
        let display = ("WAYLAND_DISPLAY".into(), "/run/user/1/credenza".into());
        assert_eq!(come.env_slice()[0], display);
    }
}
