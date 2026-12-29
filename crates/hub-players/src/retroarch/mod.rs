//! RetroArch — what to start for a game.
//!
//! Games are played by the **external RetroArch** that comes with Hub (ADR-0041). What to launch,
//! which libretro core with which content, config and flags, is a pure function of its inputs,
//! so it can be asserted in a unit test without a RetroArch or any I/O. Two concerns are kept
//! apart:
//!
//! - [`System`](hub_core::System) → the **libretro core** to run (a stable base name like
//!   `snes9x`), a product decision of `hub-core`.
//! - [`CorePlatform`] → the on-disk **filename** of that core (`snes9x_libretro.so` / `.dll`),
//!   the one platform-shaped detail.
//!
//! An [`Install`] is the RetroArch in a folder, with the cores and shaders that are there. That
//! folder and the one for what is kept are supplied by the caller, and never discovered here.

mod config;
mod controls;
mod install;
mod launch;
mod platform;

pub use config::CoreInfo;
pub use install::{Install, Unplayable};
pub use launch::{Gamepads, RetroArch};
pub use platform::CorePlatform;
