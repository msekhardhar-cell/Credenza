//! The window on screen, which changes when a theme is reloaded.

use std::cell::RefCell;

use slint_interpreter::ComponentInstance;

/// Whichever window is current.
///
/// Holds it weakly: the window owns the callbacks that own everything that
/// draws to it, so a strong reference would be a cycle.
#[derive(Default)]
pub struct Screen(RefCell<slint::Weak<ComponentInstance>>);

impl Screen {
    /// Makes `window` the current one.
    pub fn set(&self, window: slint::Weak<ComponentInstance>) {
        self.0.replace(window);
    }

    /// The current window, or `None` when it is gone, as during shutdown.
    pub fn window(&self) -> Option<ComponentInstance> {
        self.0.borrow().upgrade()
    }
}
