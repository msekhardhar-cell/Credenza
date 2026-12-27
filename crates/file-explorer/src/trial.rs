//! Trying the explorer without a person at it, as with Hub: `FILE_EXPLORER_NAV` has what to
//! press, `FILE_EXPLORER_SNAPSHOT` a file to write the screen to at the end, and
//! `FILE_EXPLORER_SIZE` the size of the window with `--windowed`.

use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, SharedString, Timer, TimerMode};

use crate::app::App;
use crate::press;

const SCRIPT: &str = "FILE_EXPLORER_NAV";
const SNAPSHOT: &str = "FILE_EXPLORER_SNAPSHOT";
const SIZE: &str = "FILE_EXPLORER_SIZE";

/// How fast it is played.
const STEP_EVERY: Duration = Duration::from_millis(50);
/// How long looking into a folder may take.
const PATIENCE: Duration = Duration::from_secs(10);

/// Whether there is anything to try. Gamepads are not read then.
pub fn is_on() -> bool {
    [SCRIPT, SNAPSHOT]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
}

/// The size of the window that is asked for, such as `1920x1080`.
pub fn size() -> Option<(u32, u32)> {
    let size = std::env::var(SIZE).ok()?;
    let (width, height) = size.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

/// Presses one thing after the other, each once the folder that was gone into is there. `wait:500`
/// waits for so many milliseconds. `key:Left` or `key:m` presses that key, `click:X:Y` clicks
/// there, `wheel:N` turns the wheel up, and `shot:FILE` writes the screen to that file.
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
        let waited = since.elapsed();
        if waited < wait || (!app.is_settled() && waited < PATIENCE) {
            return;
        }
        if !app.is_settled() {
            tracing::error!("still busy");
        }
        since = Instant::now();
        wait = Duration::ZERO;
        let Some(step) = steps.next() else {
            this.stop();
            finish(&app);
            return;
        };
        tracing::debug!(step, waited = ?waited, "trying");
        if let Some(time) = step.strip_prefix("wait:") {
            wait = Duration::from_millis(time.parse().unwrap_or(0));
        } else if let Some(path) = step.strip_prefix("shot:") {
            take(&app, path);
        } else if let Some(press) = press::named(&step) {
            app.press(press);
        } else if use_device(&app, &step).is_none() {
            tracing::warn!(step, "unknown step in {SCRIPT}");
        }
    });
}

/// Has the window believe that a key or the mouse was used.
fn use_device(app: &App, step: &str) -> Option<()> {
    let window = app.window.window();
    let mut parts = step.split(':');
    let what = parts.next()?;
    if what == "key" {
        let text = key(parts.next()?)?;
        window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        window.dispatch_event(WindowEvent::KeyReleased { text });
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
        "Home" => Key::Home.into(),
        "End" => Key::End.into(),
        "PageUp" => Key::PageUp.into(),
        "PageDown" => Key::PageDown.into(),
        _ if name.chars().count() == 1 => name.into(),
        _ => return None,
    })
}

/// Writes the screen to the file that is asked for, and ends. Without one, goes on until the user
/// leaves.
fn finish(app: &App) {
    if let Ok(path) = std::env::var(SNAPSHOT) {
        take(app, &path);
        app.quit();
    }
}

/// Writes the screen to the file at `path` as Hub does: raw RGBA, and its size in a file beside
/// it.
fn take(app: &App, path: &str) {
    let written = app.window.window().take_snapshot().map(|buffer| {
        let size = format!("{}x{}", buffer.width(), buffer.height());
        std::fs::write(path, buffer.as_bytes())
            .and_then(|()| std::fs::write(format!("{path}.dims"), size))
    });
    match written {
        Ok(Ok(())) => tracing::info!(path, "snapshot written"),
        Ok(Err(error)) => tracing::error!(%error, "cannot write the snapshot"),
        Err(error) => tracing::error!(%error, "cannot take a snapshot"),
    }
}
