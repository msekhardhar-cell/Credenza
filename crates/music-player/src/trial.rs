//! Trying the player without a person at it, as with Hub: `MUSIC_PLAYER_NAV` has what to
//! press, `MUSIC_PLAYER_SNAPSHOT` a file to write the screen to at the end,
//! `MUSIC_PLAYER_SIZE` the size of the window with `--windowed`, and `MUSIC_PLAYER_MINUTE` how
//! many milliseconds a minute takes, where one is waited for.

use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, SharedString, Timer, TimerMode};

use crate::app::App;
use crate::press;

const SCRIPT: &str = "MUSIC_PLAYER_NAV";
const SNAPSHOT: &str = "MUSIC_PLAYER_SNAPSHOT";
const SIZE: &str = "MUSIC_PLAYER_SIZE";
const MINUTE: &str = "MUSIC_PLAYER_MINUTE";

/// How fast it is played.
const STEP_EVERY: Duration = Duration::from_millis(50);
/// Whether there is anything to try. Gamepads are not read then.
pub fn is_on() -> bool {
    [SCRIPT, SNAPSHOT]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
}

/// How long a minute takes, for what waits for some.
pub fn minute() -> Duration {
    let millis = std::env::var(MINUTE).ok();
    let millis = millis.and_then(|millis| millis.parse().ok());
    millis.map_or(Duration::from_mins(1), Duration::from_millis)
}

/// The size of the window that is asked for, such as `1920x1080`.
pub fn size() -> Option<(u32, u32)> {
    let size = std::env::var(SIZE).ok()?;
    let (width, height) = size.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

/// Presses one thing after the other. `wait:500` waits for so many milliseconds. `key:Left` or
/// `key:Space` presses that key, and `down:Left` holds it until `up:Left`. `click:X:Y` clicks there,
/// and `wheel:N` turns the wheel up.
pub fn play(app: Rc<App>) {
    let script = std::env::var(SCRIPT).unwrap_or_default();
    let steps = script.split(',').map(str::trim);
    let steps = steps.filter(|step| !step.is_empty()).map(String::from);
    let mut steps = steps.collect::<Vec<_>>().into_iter();
    let timer = Rc::new(Timer::default());
    let this = timer.clone();
    let mut since = Instant::now();
    let mut wait = Duration::from_millis(300);
    timer.start(TimerMode::Repeated, STEP_EVERY, move || {
        if since.elapsed() < wait {
            return;
        }
        since = Instant::now();
        wait = Duration::ZERO;
        let Some(step) = steps.next() else {
            this.stop();
            finish(&app);
            return;
        };
        tracing::debug!(step, "trying");
        if let Some(time) = step.strip_prefix("wait:") {
            wait = Duration::from_millis(time.parse().unwrap_or(0));
        } else if let Some(press) = press::named(&step) {
            app.press(press);
            app.let_go();
        } else {
            // Without a window there is nothing to use.
            app.with_window(|window| {
                if use_device(window.window(), &step).is_none() {
                    tracing::warn!(step, "unknown step in {SCRIPT}");
                }
            });
        }
    });
}

/// Has the window believe that a key or the mouse was used.
fn use_device(window: &slint::Window, step: &str) -> Option<()> {
    let mut parts = step.split(':');
    let what = parts.next()?;
    if matches!(what, "key" | "down" | "up") {
        let text = key(parts.next()?)?;
        if what != "up" {
            window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        }
        if what != "down" {
            window.dispatch_event(WindowEvent::KeyReleased { text });
        }
        return Some(());
    }
    let mut number = || parts.next()?.parse::<f32>().ok();
    match what {
        "click" => {
            let position = LogicalPosition::new(number()?, number()?);
            let button = PointerEventButton::Left;
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed { position, button });
            window.dispatch_event(WindowEvent::PointerReleased { position, button });
        }
        "wheel" => window.dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(100.0, 100.0),
            delta_x: 0.0,
            delta_y: number()? * 60.0,
        }),
        _ => return None,
    }
    Some(())
}

/// What Slint calls a key.
fn key(name: &str) -> Option<SharedString> {
    Some(match name {
        "Left" => Key::LeftArrow.into(),
        "Right" => Key::RightArrow.into(),
        "Up" => Key::UpArrow.into(),
        "Down" => Key::DownArrow.into(),
        "Return" => Key::Return.into(),
        "Escape" => Key::Escape.into(),
        "Space" => Key::Space.into(),
        _ if name.chars().count() == 1 => name.into(),
        _ => return None,
    })
}

/// Writes the screen as Hub does: raw RGBA, and its size in a file beside it. Then, or if
/// that is not asked for, goes on until the user leaves or, with a snapshot, ends.
fn finish(app: &App) {
    let Ok(path) = std::env::var(SNAPSHOT) else {
        return;
    };
    app.with_window(|window| {
        let written = window.window().take_snapshot().map(|buffer| {
            let size = format!("{}x{}", buffer.width(), buffer.height());
            std::fs::write(&path, buffer.as_bytes())
                .and_then(|()| std::fs::write(format!("{path}.dims"), size))
        });
        match written {
            Ok(Ok(())) => tracing::info!(path, "snapshot written"),
            Ok(Err(error)) => tracing::error!(%error, "cannot write the snapshot"),
            Err(error) => tracing::error!(%error, "cannot take a snapshot"),
        }
    });
    app.quit();
}
