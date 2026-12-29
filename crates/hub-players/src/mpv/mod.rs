//! mpv — what to start for a video, and how far it was watched (ADR-0039).
//!
//! This knows its command line, brings the script that has controls for a gamepad, and
//! understands what it says over its socket.

mod launch;
mod player;
mod viewing;
mod watch;

pub use launch::{CODEC, NO_PICTURE, may_draw_by_processor, with_codec};
pub use player::{Begin, VideoPlayer};
pub use viewing::Viewing;
pub use watch::Watched;
use watch::{Watch, observe};

/// How much of a video was seen when it counts as watched, in percent: the rest is credits.
pub const WATCHED_PERCENT: u32 = 90;
