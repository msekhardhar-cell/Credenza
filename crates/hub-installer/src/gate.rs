//! What keeps programs from being replaced while one of them can be running.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use anyhow::{Result, ensure};

use crate::LOOK_EVERY;
use crate::work::Progress;

/// Closed while something is being played. What replaces a program goes through it, one at a time,
/// and keeps what it got until it is done, so that nothing is ever half replaced for others.
#[derive(Default)]
pub struct Gate {
    is_closed: Mutex<bool>,
    changed: Condvar,
}

impl Gate {
    /// Closes or opens it, after whoever is going through.
    pub fn set_closed(&self, is_closed: bool) {
        *self.enter() = is_closed;
        self.changed.notify_all();
    }

    /// Goes through whether it is closed or not.
    pub fn enter(&self) -> MutexGuard<'_, bool> {
        // Nothing can be half done with a truth value.
        let entered = self.is_closed.lock();
        entered.unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until it is open, unless what `progress` is of is given up.
    pub fn pass(&self, progress: &Progress) -> Result<MutexGuard<'_, bool>> {
        let mut is_closed = self.enter();
        loop {
            // Looked at in here, as whoever gives it up may do so too, before going through.
            ensure!(!progress.is_cancelled(), "it was given up");
            if !*is_closed {
                return Ok(is_closed);
            }
            let waited = self.changed.wait_timeout(is_closed, LOOK_EVERY);
            (is_closed, _) = waited.unwrap_or_else(PoisonError::into_inner);
        }
    }
}
