//! The `music-player` — what to start for music and what to say to it (ADR-0014, ADR-0038,
//! ADR-0076).
//!
//! Its command line is described in `wiki/Music.md`, and what is said in `crates/hub-pipe/README.md`.

mod background;
mod launch;
mod player;
mod said;

pub use background::{Music, Over, Turn, Update};
pub use hub_pipe::music::{Asked as Ask, Track};
pub use launch::{Listening, track};
pub use player::MusicPlayer;

/// The file name of the player, without what the platform adds to it.
pub const PROGRAM: &str = "music-player";
