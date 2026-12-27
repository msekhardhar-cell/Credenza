//! `hub-display` — everything that is seen of Hub (ADR-0044).
//!
//! - [`theme`]: which themes there are, and compiling the window with one for each content type.
//! - [`window`]: the windows, and the core's [`Renderer`](hub_traits::Renderer) onto the main one.
//! - [`images`]: covers and backdrops.
//!
//! The shell and the themes that come with Hub are `.slint` files in `ui/`, read when Hub runs.
//! This knows nothing of what is kept on disk, of gamepads or of players: the host tells it what
//! was chosen, and connects the windows with everything else.

pub mod images;
pub mod theme;
pub mod window;
