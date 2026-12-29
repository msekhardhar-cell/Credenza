//! What Hub shows around players on its own [screen](crate::own_screen) (ADR-0088): what is beside
//! one, in a window under it (ADR-0090), and the overlay over it.
//!
//! These windows have to be in another layer than that of Hub itself, and a program can only have
//! windows in one of them. So Hub starts itself once more, and has that program show what it
//! is told. It knows nothing of the library, and Hub does what is chosen there.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use anyhow::{Context, Result};
use hub_display::window::decor::{self, DecorWindow};
use hub_display::window::overlay::{Choice, Overlay, Shown, scale_on};
use hub_display::window::{front, zoom};
use hub_pipe::{Heard, Pipe};
use hub_players::compositor;
use hub_traits::{LaunchPlan, NavInput};
use serde::{Deserialize, Serialize};
use slint_interpreter::ComponentHandle;

use crate::input::SharedInput;
use crate::programs;

/// How often to look whether the overlay has the focus.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// How long after the screen got another size what is around is drawn once more.
const DRAWN_WITHIN: Duration = Duration::from_millis(100);

/// What Hub says to it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Asked {
    /// Have this around the game.
    Decorate(decor::Shown),
    /// Show the overlay with this, whether it is open or not.
    Show(Shown),
    /// Close it.
    Hide,
    /// This was pressed on a gamepad, while the overlay is open.
    Press(Press),
}

/// What it says to Hub.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Said {
    /// This was chosen in the overlay.
    Chosen { choice: Choice },
    /// The overlay got the focus, or lost it.
    Focus { on: bool },
}

/// What means something in the overlay.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Press {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
}

impl Press {
    /// What `nav` is, if it means something there.
    pub fn of(nav: NavInput) -> Option<Self> {
        Some(match nav {
            NavInput::Up => Self::Up,
            NavInput::Down => Self::Down,
            NavInput::Left => Self::Left,
            NavInput::Right => Self::Right,
            NavInput::Confirm => Self::Confirm,
            NavInput::Back => Self::Back,
            _ => return None,
        })
    }

    fn nav(self) -> NavInput {
        match self {
            Self::Up => NavInput::Up,
            Self::Down => NavInput::Down,
            Self::Left => NavInput::Left,
            Self::Right => NavInput::Right,
            Self::Confirm => NavInput::Confirm,
            Self::Back => NavInput::Back,
        }
    }
}

/// How to start it for the layer that listens at `socket`, on a screen of this `height`.
pub fn plan(socket: &Path, height: u32) -> Result<LaunchPlan> {
    let hub = std::env::current_exe().context("finding out where Credenza is")?;
    Ok(compositor::come(LaunchPlan::new(hub), socket)
        .arg("surround")
        // The compositor knows only pixels.
        .env("SLINT_SCALE_FACTOR", scale_on(height).to_string())
        .piped(hub_pipe::quit()))
}

/// Shows it, until Hub or the compositor ends it.
pub fn run() -> Result<()> {
    let mut pipe = Pipe::open().context("speaking to Hub")?;
    let ui = programs::ui_folder();
    // The first window is the one under the game.
    let decor = DecorWindow::open(&ui)?;
    let overlay = Rc::new(Overlay::new(&ui)?);
    zoom::on_resized(decor.window(), {
        let overlay = overlay.clone();
        move |decor| {
            if let Err(error) = overlay.cover_own(decor.window().size()) {
                tracing::warn!("{error:#}");
            }
            // Where the processor draws, Mesa takes in the size of one of several windows only
            // after the next frame of it.
            let windows = [decor.as_weak(), overlay.window().as_weak()];
            slint::Timer::single_shot(DRAWN_WITHIN, move || {
                for window in windows.iter().filter_map(|window| window.upgrade()) {
                    window.window().request_redraw();
                }
            });
        }
    })?;
    let (sender, heard) = async_channel::unbounded();
    pipe.listen(move |heard| {
        // Nobody is left to tell at the end.
        let _ = sender.send_blocking(heard);
    })?;
    let pipe = Rc::new(pipe);

    let press = {
        let (overlay, pipe) = (Rc::downgrade(&overlay), pipe.clone());
        move |nav| {
            let choice = overlay.upgrade().and_then(|overlay| overlay.press(nav));
            if let Some(choice) = choice {
                pipe.say(&Said::Chosen { choice });
            }
        }
    };
    SharedInput::take_keys_beside_gamepad(overlay.window(), press.clone())?;
    let beside = press.clone();
    overlay.on_beside(move || beside(NavInput::Back))?;
    let picked = press.clone();
    overlay.on_picked(move || picked(NavInput::Confirm), Rc::downgrade(&overlay))?;

    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, LOOK_EVERY, {
        let overlay = overlay.clone();
        let had_focus = Cell::new(false);
        move || {
            let on = overlay.is_open() && front::has_focus(overlay.window());
            if had_focus.replace(on) != on {
                pipe.say(&Said::Focus { on });
            }
        }
    });
    let listen = async move {
        while let Ok(heard) = heard.recv().await {
            match heard {
                Heard::Asked(Asked::Decorate(shown)) => {
                    if let Err(error) = decor.show(shown) {
                        tracing::error!("{error:#}");
                    }
                }
                Heard::Asked(Asked::Show(shown)) => {
                    let size = decor.window().window().size();
                    let shown = overlay.cover_own(size).and_then(|()| overlay.show(shown));
                    if let Err(error) = shown {
                        tracing::error!("{error:#}");
                    }
                }
                Heard::Asked(Asked::Hide) => overlay.hide(),
                Heard::Asked(Asked::Press(pressed)) => press(pressed.nav()),
                // What is around it stays, which goes on.
                Heard::Gone => overlay.hide(),
                Heard::Quit => {
                    let _ = slint::quit_event_loop();
                }
            }
        }
    };
    slint::spawn_local(listen).context("listening to Hub")?;
    if let Err(error) = slint::run_event_loop_until_quit() {
        // Which is how it ends when the compositor is gone first.
        tracing::info!(%error, "there is no screen any more");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_shown_comes_over_as_it_is() {
        let shown = Shown {
            title: "Zelda \"3\"".into(),
            choices: vec![(Choice::Continue, "Go on".into())],
            music: Some(hub_display::window::overlay::Track::default()),
            ..Shown::default()
        };
        let around = decor::Shown {
            system: Some("Game Boy".into()),
            pressed: vec![3],
            ..decor::Shown::default()
        };
        for asked in [
            Asked::Show(shown),
            Asked::Hide,
            Asked::Press(Press::Left),
            Asked::Decorate(around),
        ] {
            let line = hub_pipe::line(&asked).unwrap();
            assert_eq!(hub_pipe::read(&line), Some(asked));
        }
        for nav in [NavInput::Up, NavInput::Confirm, NavInput::Back] {
            assert_eq!(Press::of(nav).map(Press::nav), Some(nav));
        }
        assert_eq!(Press::of(NavInput::Menu), None);
    }
}
