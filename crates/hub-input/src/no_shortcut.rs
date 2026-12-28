//! The key that the desktop hears, where there is no portal to ask for it.

use std::time::Duration;

use crate::ShortcutHeard;

/// Hears nothing.
pub struct Shortcut;

impl Shortcut {
    /// As on Linux, but it is always refused.
    pub fn open(_: &str, _: &str, _: Duration) -> Self {
        Self
    }

    /// What came since the last time.
    pub fn take(&self) -> Vec<ShortcutHeard> {
        vec![ShortcutHeard::Refused("this system has no portal".into())]
    }
}
