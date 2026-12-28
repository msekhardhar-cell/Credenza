//! Shift+Tab for the overlay (ADR-0084), which only the desktop can hear while a player has the
//! keyboard. It asks the user once, when that is turned on in the settings.

use std::time::Duration;

use hub_core::language::Texts;
use hub_input::{Shortcut, ShortcutHeard};

use crate::APP_ID;

/// How long the user has to answer...
const WITH_USER: Duration = Duration::from_secs(120);
/// ...and how long a question stays that comes over a player, as it was allowed before.
const WITHOUT_USER: Duration = Duration::from_secs(3);

/// The key, which is heard for as long as this is here, and does nothing else meanwhile.
pub struct OverlayKey(Shortcut);

impl OverlayKey {
    /// Has the desktop ask the user.
    pub fn ask(texts: &Texts) -> Self {
        Self::open(texts, WITH_USER)
    }

    /// Hears it while something is played.
    pub fn while_playing(texts: &Texts) -> Self {
        Self::open(texts, WITHOUT_USER)
    }

    fn open(texts: &Texts, wait: Duration) -> Self {
        Self(Shortcut::open(APP_ID, texts.overlay.key_purpose, wait))
    }

    /// Whether it may be heard, once that is known.
    pub fn answer(&self) -> Option<bool> {
        self.0.take().into_iter().find_map(|heard| match heard {
            ShortcutHeard::Allowed => Some(true),
            ShortcutHeard::Refused(why) => {
                tracing::warn!(why, "the desktop does not hear Shift+Tab");
                Some(false)
            }
            ShortcutHeard::Pressed => None,
        })
    }

    /// Whether it was pressed since the last time.
    pub fn was_pressed(&self) -> bool {
        let mut pressed = false;
        for heard in self.0.take() {
            match heard {
                ShortcutHeard::Allowed => tracing::debug!("the desktop hears Shift+Tab"),
                ShortcutHeard::Refused(why) => {
                    tracing::warn!(why, "the desktop does not hear Shift+Tab");
                }
                ShortcutHeard::Pressed => pressed = true,
            }
        }
        pressed
    }
}
