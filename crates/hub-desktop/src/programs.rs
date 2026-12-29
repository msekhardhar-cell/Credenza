//! The programs that come with Hub.

use std::path::{Path, PathBuf};

use hub_display::theme::ui;
use hub_library::about;

/// The program called `name`, without what the platform adds to that: the one beside Hub, or
/// else the one that the system finds by its name.
pub fn own_program(name: &str) -> PathBuf {
    let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let hub = std::env::current_exe().ok();
    let beside = hub.and_then(|hub| Some(hub.parent()?.join(&name)));
    let beside = beside.filter(|program| program.is_file());
    beside.unwrap_or_else(|| name.into())
}

/// The directory of the shell and the built-in surfaces: `$HUB_DESKTOP_UI`, or else the
/// folder `ui` that comes with a packaged Hub, or else that of the source, so that `cargo run`
/// works from anywhere.
pub fn ui_folder() -> PathBuf {
    std::env::var_os("HUB_DESKTOP_UI")
        .map(PathBuf::from)
        .or_else(|| Some(own_folder("ui")).filter(|ui| ui.is_dir()))
        .unwrap_or_else(ui::source)
}

/// The directory of what Hub has to say about consoles: the folder `consoles` that comes with a
/// packaged Hub, or else that of the source.
pub fn consoles_folder() -> PathBuf {
    let own = own_folder("consoles");
    if own.is_dir() { own } else { about::source() }
}

/// The folder called `name` that comes with Hub: beside Hub, or in the folder above, where
/// `vendor/retroarch/build.sh` puts RetroArch (ADR-0041) for a Hub that Cargo has built. One
/// that is not there is said to be beside Hub.
pub fn own_folder(name: &str) -> PathBuf {
    let hub = std::env::current_exe().ok();
    let folder = hub.as_deref().and_then(Path::parent);
    let places = folder
        .into_iter()
        .flat_map(|folder| folder.ancestors().take(2));
    let mut places = places.map(|folder| folder.join(name));
    let found = places.clone().find(|folder| folder.is_dir());
    found.or_else(|| places.next()).unwrap_or_default()
}
