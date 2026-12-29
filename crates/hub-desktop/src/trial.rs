//! Trying Hub out without a person at it.

use std::rc::Rc;
use std::time::{Duration, Instant};

use hub_display::window::screen::Screen;
use hub_input::{Capture, Combo};
use hub_traits::NavInput;
use slint_interpreter::{ComponentHandle, ComponentInstance};

use crate::input::{SharedInput, ShownCombo};
use crate::session::Session;

/// How fast `HUB_DESKTOP_NAV` is played.
pub const STEP_EVERY: Duration = Duration::from_millis(100);

/// Runs the hooks that let a screen be inspected without a person at it, as
/// AGENT.md's "verify before reporting" asks. All are off unless set:
///
/// - `HUB_DESKTOP_NAV` — comma-separated intents (`down,confirm`) to play once
///   the library is scanned, to reach the screen in question. `type:text` types
///   the text and Enter, `keys:text` the text alone. `device:gamepad` acts as
///   if a gamepad was connected; real ones are only read from `device:real` on. `mouse:left:X:Y` clicks
///   there, in logical pixels, `mouse:right:X:Y` with the right button, and
///   `mouse:wheel:X:Y:N` turns the wheel up by `N` notches, or down. `wait:N` waits for `N`
///   milliseconds. `capture:picture` takes a picture of the screen, and `capture:video` begins a
///   video or ends it, also while a player has the screen.
/// - `HUB_DESKTOP_SNAPSHOT` — a path to write a frame to, before quitting. The
///   frame is Slint's own framebuffer (use `SLINT_BACKEND=winit-software`).
/// - `HUB_DESKTOP_SNAPSHOT_BOOT` — the same for the boot screen, without quitting.
/// - Both of these for the window that says why Hub cannot start: see `recovery`.
pub fn run(
    session: Rc<Session>,
    input: SharedInput,
    screen: Rc<Screen>,
    combo: Rc<ShownCombo>,
    mappings: Vec<(String, String)>,
) {
    let script = std::env::var("HUB_DESKTOP_NAV").unwrap_or_default();
    let steps = script.split(',').map(str::trim);
    let steps = steps.filter(|step| !step.is_empty()).map(String::from);
    let mut steps = steps.collect::<Vec<_>>().into_iter();
    // One at a time, as a person would, since what one leads to can take a turn
    // of the event loop.
    let timer = Rc::new(slint::Timer::default());
    let this = timer.clone();
    let mut goes_on = Instant::now();
    timer.start(slint::TimerMode::Repeated, STEP_EVERY, move || {
        if Instant::now() < goes_on {
            return;
        }
        let Some(intent) = steps.next() else {
            this.stop();
            take_snapshot(screen.clone());
            return;
        };
        let wait = intent.strip_prefix("wait:");
        if let Some(wait) = wait.and_then(|wait| wait.parse().ok()) {
            goes_on = Instant::now() + Duration::from_millis(wait);
            return;
        }
        let text = intent.strip_prefix("type:").map(|text| (text, true));
        let text = text.or_else(|| Some((intent.strip_prefix("keys:")?, false)));
        if let Some((text, enter)) = text {
            if let Some(window) = screen.window() {
                type_text(&window, text, enter);
            }
            return;
        }
        if let Some(mouse) = intent.strip_prefix("mouse:") {
            let done = screen.window().map(|window| use_mouse(&window, mouse));
            if done == Some(None) {
                tracing::warn!(mouse, "unknown use of the mouse in HUB_DESKTOP_NAV");
            }
            return;
        }
        let capture = match &*intent {
            "capture:picture" => Some(Capture::Picture),
            "capture:video" => Some(Capture::Video),
            _ => None,
        };
        if let Some(capture) = capture {
            input.borrow_mut().push_capture(capture);
            return;
        }
        if intent == "device:real" {
            input.read_devices(None, mappings.clone());
            return;
        }
        if let Some(name) = intent.strip_prefix("device:") {
            match Combo::named(name) {
                Some(named) => {
                    input.borrow_mut().force(named);
                    combo.set(named);
                }
                None => tracing::warn!(name, "unknown device in HUB_DESKTOP_NAV"),
            }
            return;
        }
        match parse_nav(&intent) {
            Some(nav) => {
                input.borrow_mut().push(nav);
                session.tick();
            }
            None => tracing::warn!(intent, "unknown intent in HUB_DESKTOP_NAV"),
        }
    });
}

/// Types `text`, and Enter if asked to, as a keyboard would.
fn type_text(window: &ComponentInstance, text: &str, enter: bool) {
    let enter = enter.then(|| slint::platform::Key::Return.into());
    let keys = text.chars().map(slint::SharedString::from).chain(enter);
    for text in keys {
        let window = window.window();
        window.dispatch_event(slint::platform::WindowEvent::KeyPressed { text: text.clone() });
        window.dispatch_event(slint::platform::WindowEvent::KeyReleased { text });
    }
}

/// Clicks in `window` or turns the wheel, as `what` says, or returns `None` if that says
/// nothing.
fn use_mouse(window: &ComponentInstance, what: &str) -> Option<()> {
    use slint::platform::{PointerEventButton, WindowEvent};
    let mut parts = what.split(':');
    let kind = parts.next()?;
    let mut number = || parts.next()?.parse::<f32>().ok();
    let position = slint::LogicalPosition::new(number()?, number()?);
    let button = match kind {
        "left" => PointerEventButton::Left,
        "right" => PointerEventButton::Right,
        "wheel" => {
            window
                .window()
                .dispatch_event(WindowEvent::PointerScrolled {
                    position,
                    delta_x: 0.0,
                    delta_y: number()? * 60.0,
                });
            return Some(());
        }
        _ => return None,
    };
    let window = window.window();
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    Some(())
}

/// Writes the frame that `HUB_DESKTOP_SNAPSHOT` asks for, if it does.
fn take_snapshot(screen: Rc<Screen>) {
    let Ok(path) = std::env::var("HUB_DESKTOP_SNAPSHOT") else {
        return;
    };
    slint::Timer::single_shot(Duration::from_millis(1500), move || {
        if let Some(instance) = screen.window() {
            write_snapshot(&instance, &path);
        }
        let _ = slint::quit_event_loop();
    });
}

/// Writes a frame of `window` to `path`.
pub fn write_snapshot(window: &ComponentInstance, path: &str) {
    match window.window().take_snapshot() {
        Ok(buffer) => match save_snapshot(path, &buffer) {
            Ok(()) => tracing::info!(path, "snapshot written"),
            Err(error) => tracing::error!(%error, "failed to write snapshot"),
        },
        Err(error) => tracing::error!(%error, "take_snapshot failed"),
    }
}

/// Writes a snapshot as raw RGBA8 bytes plus a `<path>.dims` sidecar holding
/// `WIDTHxHEIGHT`, so it can be turned into a PNG without pulling in an image
/// encoder (e.g. `magick -size WxH -depth 8 RGBA:<path> out.png`).
fn save_snapshot(
    path: &str,
    buffer: &slint::SharedPixelBuffer<slint::Rgba8Pixel>,
) -> std::io::Result<()> {
    std::fs::write(path, buffer.as_bytes())?;
    std::fs::write(
        format!("{path}.dims"),
        format!("{}x{}", buffer.width(), buffer.height()),
    )?;
    Ok(())
}

/// Maps the `.slint` navigation intent string to an abstract [`NavInput`].
pub fn parse_nav(intent: &str) -> Option<NavInput> {
    Some(match intent {
        "up" => NavInput::Up,
        "down" => NavInput::Down,
        "left" => NavInput::Left,
        "right" => NavInput::Right,
        "confirm" => NavInput::Confirm,
        "back" => NavInput::Back,
        "prev-tab" => NavInput::PrevTab,
        "next-tab" => NavInput::NextTab,
        "filter" => NavInput::Filter,
        "favorite" => NavInput::Favorite,
        "search" => NavInput::Search,
        "prev-section" => NavInput::PrevSection,
        "next-section" => NavInput::NextSection,
        "menu" => NavInput::Menu,
        _ => return None,
    })
}
