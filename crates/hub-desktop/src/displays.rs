//! What the screen of Hub shows on: what the `hub-compositor` says about displays, and what it is
//! told about them (ADR-0096).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use hub_core::DisplayChoice;
use hub_players::compositor::{self, Said};

use crate::own_screen::OwnScreen;

/// How long the display to show on has to be at another graphics card before Hub goes there. Some televisions
/// seem to be pulled out for a moment while they turn on.
const GOES_AFTER: Duration = Duration::from_secs(2);

/// The displays, and what is wanted of them.
pub struct Displays {
    screen: Option<Rc<OwnScreen>>,
    /// Those there are, once that was said, without what is chosen.
    there: RefCell<Option<hub_core::Displays>>,
    /// What the screen goes by, apart from a trial.
    told: RefCell<Option<DisplayChoice>>,
    /// What was tried out last.
    tried: RefCell<DisplayChoice>,
    /// How large the picture was last, while there was one.
    size: Cell<Option<(u32, u32)>>,
    /// Since when the one to show on is at another graphics card, if it is.
    elsewhere: Cell<Option<Instant>>,
}

impl Displays {
    pub fn new(screen: Option<Rc<OwnScreen>>) -> Self {
        Self {
            screen,
            there: RefCell::default(),
            told: RefCell::default(),
            tried: RefCell::default(),
            size: Cell::default(),
            elsewhere: Cell::default(),
        }
    }

    /// Takes in what was `said`, if it is about them. Returns whether the picture has another size
    /// than before now.
    pub fn hear(&self, said: Said) -> bool {
        let Said::Displays {
            all,
            shown,
            trial,
            elsewhere,
        } = said
        else {
            return false;
        };
        let since = self.elsewhere.get().unwrap_or_else(Instant::now);
        self.elsewhere.set(elsewhere.then_some(since));
        if all.is_empty()
            && let Some(there) = &mut *self.there.borrow_mut()
        {
            // Nobody sees anything, and is to find all as it was with the next one.
            there.is_on_trial = trial;
            return false;
        }
        let shown = shown.map(|(id, mode)| (id, compositor::mode(mode)));
        let size = shown.as_ref().map(|(_, mode)| mode.size());
        self.there.replace(Some(hub_core::Displays {
            all: all.into_iter().map(compositor::display).collect(),
            shown,
            is_on_trial: trial,
            choice: DisplayChoice::default(),
        }));
        let was = self.size.get();
        self.size.set(size.or(was));
        size.is_some() && was.is_some() && size != was
    }

    /// Whether the one to show on is at another graphics card, for which Hub has to start anew (ADR-0105).
    pub fn is_elsewhere(&self) -> bool {
        let since = self.elsewhere.get();
        since.is_some_and(|since| since.elapsed() >= GOES_AFTER)
    }

    /// The displays there are, of which this is the `choice`.
    pub fn there(&self, choice: DisplayChoice) -> Option<hub_core::Displays> {
        let there = self.there.borrow().clone()?;
        Some(hub_core::Displays { choice, ..there })
    }

    /// Has the screen go by this `choice`, if it does not yet. That ends a trial.
    pub fn follow(&self, choice: &DisplayChoice) {
        if self.told.borrow().as_ref() != Some(choice) {
            self.told.replace(Some(choice.clone()));
            self.say(choice, false);
        }
    }

    /// Has it try this `choice` out.
    pub fn try_out(&self, choice: DisplayChoice) {
        self.say(&choice, true);
        self.tried.replace(choice);
    }

    /// What was tried out last.
    pub fn tried(&self) -> DisplayChoice {
        self.tried.borrow().clone()
    }

    /// Has it go back to what was before a trial.
    pub fn go_back(&self) {
        if let Some(told) = &*self.told.borrow() {
            self.say(told, false);
        }
    }

    fn say(&self, choice: &DisplayChoice, trial: bool) {
        if let Some(screen) = &self.screen {
            screen.say(compositor::displays(choice, trial));
        }
    }
}
