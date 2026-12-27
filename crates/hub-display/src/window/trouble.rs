//! The window that says why Hub cannot start, and offers what there is to do about it
//! (ADR-0029).
//!
//! It is `trouble.slint`, as small and independent as the boot screen, and works with a
//! gamepad alone.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use anyhow::{Context, Result, anyhow};
use hub_core::DEFAULT_SIZE;
use hub_traits::{NavInput, Target};
use slint_interpreter::{ComponentHandle, ComponentInstance, Value};

use crate::window::boot;
use crate::window::render::{model, shared};
use crate::window::zoom;

/// The ways there are, and the one in focus.
struct Question {
    ways: usize,
    focused: Cell<usize>,
    chosen: Cell<bool>,
}

impl Question {
    fn new(ways: usize) -> Self {
        Self {
            ways,
            focused: Cell::new(0),
            chosen: Cell::new(false),
        }
    }

    /// Takes input, and returns whether that was the last.
    fn press(&self, nav: NavInput) -> bool {
        let focused = self.focused.get();
        match nav {
            NavInput::Up => self.focused.set(focused.saturating_sub(1)),
            NavInput::Down => {
                let last = self.ways.saturating_sub(1);
                self.focused.set((focused + 1).min(last));
            }
            NavInput::Confirm => self.chosen.set(true),
            NavInput::Pick(Target::Answer(way)) if way < self.ways => {
                self.focused.set(way);
                self.chosen.set(true);
            }
            NavInput::Back => return true,
            _ => {}
        }
        self.chosen.get()
    }

    /// Which way was decided on; none if the window was only closed.
    fn answer(&self) -> Option<usize> {
        self.chosen.get().then(|| self.focused.get())
    }
}

/// The window, and what is asked in it.
pub struct Trouble {
    window: ComponentInstance,
    question: Rc<Question>,
}

impl Trouble {
    /// Makes the window from the `ui` directory. It has a `message`, and `ways` to choose from.
    pub fn new(ui: &Path, message: &str, ways: &[String]) -> Result<Self> {
        let window = boot::compile(ui, "trouble.slint", "TroubleWindow")?;
        let set = |name: &str, value| {
            let set = window.set_property(name, value);
            set.map_err(|error| anyhow!("trouble.slint has no {name:?}: {error:?}"))
        };
        set("ways", model(ways.iter().map(|way| shared(way))))?;
        set("message", shared(message))?;
        zoom::on_resized(&window, |window| {
            zoom::fit(window, DEFAULT_SIZE);
        })?;
        let question = Rc::new(Question::new(ways.len()));
        Ok(Self { window, question })
    }

    pub fn window(&self) -> &ComponentInstance {
        &self.window
    }

    /// What takes input. The last one ends the event loop.
    pub fn press(&self) -> impl Fn(NavInput) + Clone + 'static {
        let (question, weak) = (self.question.clone(), self.window.as_weak());
        move |nav| {
            if question.press(nav) {
                let _ = slint::quit_event_loop();
            }
            if let Some(window) = weak.upgrade() {
                let focused = Value::Number(question.focused.get() as f64);
                let _ = window.set_property("focused", focused);
            }
        }
    }

    /// Has `picked` told which way is clicked on.
    pub fn on_picked(&self, picked: impl Fn(usize) + 'static) -> Result<()> {
        let picked = move |args: &[Value]| {
            if let Some(Value::Number(way)) = args.first() {
                picked(*way as usize);
            }
            Value::Void
        };
        let set = self.window.set_callback("picked", picked);
        set.map_err(|error| anyhow!("trouble.slint has no 'picked': {error:?}"))
    }

    /// Shows the window, on the whole screen unless `windowed`, until there is an answer: the
    /// place of the way that was decided on, or nothing if the window was closed.
    pub fn ask(&self, windowed: bool) -> Result<Option<usize>> {
        self.window.window().set_fullscreen(!windowed);
        self.window.show().context("showing the window")?;
        zoom::when_open(&self.window, |window| {
            zoom::fit(window, DEFAULT_SIZE);
        });
        slint::run_event_loop().context("running the Slint event loop")?;
        self.window.hide().context("closing the window")?;
        Ok(self.question.answer())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_is_chosen_with_up_down_and_confirm() {
        let asked = Question::new(3);
        for nav in [NavInput::Up, NavInput::Down, NavInput::Left] {
            assert!(!asked.press(nav));
        }
        assert!(asked.press(NavInput::Confirm));
        assert_eq!(asked.answer(), Some(1));
    }

    #[test]
    fn a_way_is_chosen_with_a_click() {
        let asked = Question::new(3);
        assert!(!asked.press(NavInput::Pick(Target::Answer(3))));
        assert!(asked.press(NavInput::Pick(Target::Answer(1))));
        assert_eq!(asked.answer(), Some(1));
    }

    #[test]
    fn leaving_changes_nothing() {
        let asked = Question::new(3);
        assert_eq!(asked.answer(), None, "the window was closed");
        assert!(asked.press(NavInput::Back));
        assert_eq!(asked.answer(), None);
    }
}
