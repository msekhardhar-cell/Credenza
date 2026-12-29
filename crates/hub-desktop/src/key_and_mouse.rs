//! The keyboard and the mouse on the screen of Hub: what the `hub-compositor` is told of them
//! (ADR-0093).

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::mpsc::{TryRecvError, channel};

use hub_core::{KeyLayout, KeyboardStyle, LayoutChoice, MouseStyle};
use hub_players::compositor;

use crate::own_screen::{self, OwnScreen};
use crate::{LOOK_EVERY, key_layouts};

/// Tells the `screen` how they are set up.
pub struct KeysAndMouse {
    screen: Option<Rc<OwnScreen>>,
    layouts: RefCell<Arc<[LayoutChoice]>>,
    /// The layout of the system. Nothing until that said it.
    of_system: RefCell<Option<KeyLayout>>,
    /// What was asked for last.
    keyboard: RefCell<KeyboardStyle>,
    /// What the screen was told last.
    told: RefCell<[Option<String>; 2]>,
    /// While the system is asked.
    timer: slint::Timer,
    is_asked: Cell<bool>,
    this: Weak<Self>,
}

impl KeysAndMouse {
    pub fn new(screen: Option<Rc<OwnScreen>>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            screen,
            layouts: RefCell::default(),
            of_system: RefCell::default(),
            keyboard: RefCell::default(),
            told: RefCell::default(),
            timer: slint::Timer::default(),
            is_asked: Cell::default(),
            this: this.clone(),
        })
    }

    /// The layouts there are, once that is known.
    pub fn layouts(&self) -> Arc<[LayoutChoice]> {
        self.layouts.borrow().clone()
    }

    /// Finds out which layouts there are, and the one of the system, and does `then` after that. Only
    /// the first time.
    pub fn look(&self, then: impl Fn() + 'static) {
        if self.screen.is_none() || self.is_asked.replace(true) {
            return;
        }
        let (sender, found) = channel();
        let thread = std::thread::Builder::new().name("key layouts".into());
        let asked = thread.spawn(move || {
            // Hub may be gone by then.
            let _ = sender.send((key_layouts::all(), key_layouts::of_system()));
        });
        if let Err(error) = asked {
            tracing::warn!(%error, "the layouts of keyboards are not known");
        }
        let this = self.this.clone();
        let poll = move || {
            let Some(this) = this.upgrade() else { return };
            match found.try_recv() {
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => this.timer.stop(),
                Ok((layouts, of_system)) => {
                    this.timer.stop();
                    this.layouts.replace(layouts.into());
                    this.of_system.replace(Some(of_system));
                    this.tell_keyboard();
                    then();
                }
            }
        };
        self.timer
            .start(slint::TimerMode::Repeated, LOOK_EVERY, poll);
    }

    /// Has both be as these say, if they are not yet.
    pub fn follow(&self, keyboard: KeyboardStyle, mouse: &MouseStyle) {
        self.keyboard.replace(keyboard);
        self.tell_keyboard();
        // The desktop sees to it if there is one.
        if own_screen::is_all_there_is() {
            self.tell(1, compositor::mouse(mouse));
        }
    }

    fn tell_keyboard(&self) {
        let keyboard = self.keyboard.borrow();
        let of_system = self.of_system.borrow();
        // Until that is known it has the usual one.
        if let Some(layout) = keyboard.layout.as_ref().or(of_system.as_ref()) {
            self.tell(
                0,
                compositor::keyboard(layout, keyboard.delay, keyboard.rate),
            );
        }
    }

    fn tell(&self, about: usize, line: Option<String>) {
        let Some(screen) = &self.screen else { return };
        let mut told = self.told.borrow_mut();
        if told[about] != line {
            screen.say(line.clone());
            told[about] = line;
        }
    }
}
