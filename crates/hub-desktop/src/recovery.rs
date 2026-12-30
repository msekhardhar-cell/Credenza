//! What there is to do when Hub cannot start, such as when its database is damaged (ADR-0029).
//! It is asked in a [window of its own](hub_display::window::trouble).

use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use anyhow::{Context, Result};
use hub_core::language::TroubleTexts;
use hub_core::{Language, TimeStyle};
use hub_display::window::trouble::Trouble;
use hub_store::{Backup, OpenError};
use hub_traits::{NavInput, Target};
use slint_interpreter::{ComponentHandle, ComponentInstance};

use crate::cli::patiently;
use crate::input::SharedInput;
use crate::storage::Storage;
use crate::trial::{STEP_EVERY, parse_nav, write_snapshot};
use crate::{POLL_EVERY, programs, when};

/// What can be done about a database that cannot be used.
enum Way {
    /// Put this copy in its place.
    GoBack(Backup),
    /// Start without any settings.
    StartEmpty,
    Quit,
}

impl Way {
    fn label(&self, texts: &TroubleTexts) -> String {
        match self {
            Way::GoBack(copy) => (texts.go_back)(&made(copy)),
            Way::StartEmpty => texts.start_empty.into(),
            Way::Quit => texts.quit.into(),
        }
    }
}

/// When a copy was made, as the clock on the wall had it.
fn made(copy: &Backup) -> String {
    let made = when::moment(UNIX_EPOCH + Duration::from_secs(copy.made), None);
    // As with the language: how the user wants it is in the database.
    let (style, texts) = (TimeStyle::default(), Language::default().texts());
    format!("{} {}", style.day(&made, texts), style.time(&made, texts))
}

/// Opens the database at `path`, with the user's images in `images`.
pub fn open(path: &Path, images: &Path) -> Result<Storage, OpenError> {
    // A command may have it for a moment.
    patiently(|| Storage::open(path, images))
}

/// What there is to use, once it was `opened`. If it cannot be used, the user is asked what to do, in a
/// window or, unless `windowed`, on the whole screen. An error means to quit.
pub fn see_to(
    mut opened: Result<Storage, OpenError>,
    (path, images): (&Path, &Path),
    windowed: bool,
) -> Result<Storage> {
    loop {
        let error = match opened {
            Ok(storage) => return Ok(storage),
            Err(error) => error,
        };
        tracing::error!(%error, path = %path.display(), "cannot use the database");
        let texts = &texts();
        let (message, ways) = match &error {
            OpenError::InUse => (texts.in_use.into(), vec![Way::Quit]),
            OpenError::Newer => (texts.newer.into(), vec![Way::Quit]),
            OpenError::Damaged => {
                let copies = hub_store::backups(path).into_iter().map(Way::GoBack);
                let ways = copies.chain([Way::StartEmpty, Way::Quit]).collect();
                (texts.damaged.into(), ways)
            }
            error => ((texts.unusable)(error), vec![Way::Quit]),
        };
        match ask(&message, ways, windowed)? {
            Way::GoBack(copy) => {
                hub_store::go_back(path, &copy).context("going back to a copy")?;
                tracing::info!(copy = %copy.path.display(), "went back to a copy");
            }
            Way::StartEmpty => {
                let aside = hub_store::set_aside(path).context("setting the database aside")?;
                tracing::info!(aside = %aside.display(), "starting anew");
            }
            Way::Quit => {
                return Err(error).with_context(|| format!("cannot use {}", path.display()));
            }
        }
        opened = open(path, images);
    }
}

/// Says that Hub cannot start because of `error`, and returns that. Without a window, whoever
/// starts Hub from a menu would see nothing at all.
pub fn say(error: anyhow::Error, windowed: bool) -> anyhow::Error {
    let message = (texts().unusable)(&error);
    if let Err(error) = ask(&message, vec![Way::Quit], windowed) {
        tracing::error!("cannot say so in a window: {error:#}");
    }
    error
}

/// The chosen language is in the very database that cannot be used.
fn texts() -> TroubleTexts {
    Language::default().texts().trouble
}

/// Asks which of the `ways` to go. Closing the window is quitting.
fn ask(message: &str, mut ways: Vec<Way>, windowed: bool) -> Result<Way> {
    let labels: Vec<_> = ways.iter().map(|way| way.label(&texts())).collect();
    let trouble = Trouble::new(&programs::ui_folder(), message, &labels)?;
    let window = trouble.window();
    let press = trouble.press();
    let input = SharedInput::new();
    input.connect(Vec::new());
    let (keys, pressed) = (input.clone(), press.clone());
    input.take_keys(window, move || keys.take().into_iter().for_each(&pressed))?;
    let (clicks, pressed) = (input.clone(), press.clone());
    trouble.on_picked(move |way| {
        clicks.borrow_mut().click(Target::Answer(way));
        clicks.take().into_iter().for_each(&pressed);
    })?;
    let gamepad = slint::Timer::default();
    let pressed = press.clone();
    gamepad.start(slint::TimerMode::Repeated, POLL_EVERY, move || {
        input.update();
        input.take().into_iter().for_each(&pressed);
    });
    let hooks = run_verification_hooks(window, press);
    let answer = trouble.ask(windowed)?;
    drop((gamepad, hooks));
    let way = answer.filter(|way| *way < ways.len());
    Ok(way.map_or(Way::Quit, |way| ways.swap_remove(way)))
}

/// As on the boot screen: `HUB_DESKTOP_SNAPSHOT_BOOT` is a path to write a frame to, and
/// `HUB_DESKTOP_NAV_BOOT` has intents to play after that.
fn run_verification_hooks(
    window: &ComponentInstance,
    press: impl Fn(NavInput) + 'static,
) -> slint::Timer {
    let script = std::env::var("HUB_DESKTOP_NAV_BOOT").unwrap_or_default();
    let steps: Vec<_> = script.split(',').filter_map(parse_nav).collect();
    let mut steps = steps.into_iter();
    let mut snapshot = std::env::var("HUB_DESKTOP_SNAPSHOT_BOOT").ok();
    let weak = window.as_weak();
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, STEP_EVERY, move || {
        if let (Some(path), Some(window)) = (snapshot.take(), weak.upgrade()) {
            write_snapshot(&window, &path);
        } else if let Some(nav) = steps.next() {
            press(nav);
        }
    });
    timer
}
