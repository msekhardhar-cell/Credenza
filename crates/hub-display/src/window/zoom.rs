//! Making the interface fit the screen (ADR-0028).
//!
//! Everything is laid out for a screen of [`DESIGN`] size and drawn larger or smaller as a
//! whole, through Slint's scale factor. So themes have to work at one size only, and text
//! takes the same share of any screen.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use raw_window_handle::HasWindowHandle;
use slint::platform::WindowEvent;
use slint::{PhysicalSize, Window};
use slint_interpreter::{ComponentHandle, ComponentInstance, Value};

use crate::images::artwork::Artwork;

/// How Hub uses the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Display {
    /// Whether it fills it.
    pub fullscreen: bool,
    /// How large the interface is, as one of [`SIZES`](hub_core::SIZES).
    pub size: u32,
}

/// The size of the screen the interface is made for. One of another shape has more room in
/// one direction.
const DESIGN: (f32, f32) = (1280.0, 720.0);

/// How often to look whether a window is open.
const CHECK_OPEN_EVERY: Duration = Duration::from_millis(4);

/// Keeps windows at the size the user has chosen.
pub struct Zoom {
    percent: Cell<u32>,
    artwork: Rc<Artwork>,
}

impl Zoom {
    /// For an interface of `percent` of the usual size.
    pub fn new(percent: u32, artwork: Rc<Artwork>) -> Self {
        Self {
            percent: Cell::new(percent),
            artwork,
        }
    }

    pub fn percent(&self) -> u32 {
        self.percent.get()
    }

    /// Changes the size; [`fit`](Self::fit) then applies it.
    pub fn set_percent(&self, percent: u32) {
        self.percent.set(percent);
    }

    /// Makes the interface fit `window`, and has covers loaded sharp enough for it.
    pub fn fit(&self, window: &ComponentInstance) {
        if fit(window, self.percent()) {
            self.artwork.set_scale(window.window().scale_factor());
        }
    }
}

/// Calls `then` whenever `window`, which has a callback `resized`, changes its size.
pub fn on_resized(
    window: &ComponentInstance,
    then: impl Fn(&ComponentInstance) + 'static,
) -> anyhow::Result<()> {
    let weak = window.as_weak();
    let called = window.set_callback("resized", move |_| {
        if let Some(window) = weak.upgrade() {
            then(&window);
        }
        Value::Void
    });
    called.map_err(|error| anyhow::anyhow!("failed to set the 'resized' callback: {error:?}"))
}

/// Does `then` once the system has opened `window`, which can be some time after Slint was
/// told to show it. Nothing happens if it is gone before that.
pub fn when_open(window: &ComponentInstance, then: impl Fn(&ComponentInstance) + 'static) {
    let weak = window.as_weak();
    let timer = Rc::new(slint::Timer::default());
    let this = timer.clone();
    timer.start(slint::TimerMode::Repeated, CHECK_OPEN_EVERY, move || {
        let window = weak.upgrade();
        if window.as_ref().is_none_or(is_open) {
            this.stop();
        }
        if let Some(window) = window.filter(is_open) {
            then(&window);
        }
    });
}

/// Whether there is a window on the system yet.
fn is_open(window: &ComponentInstance) -> bool {
    window.window().window_handle().window_handle().is_ok()
}

/// Makes the interface in `window` fit it, at `percent` of the usual size, and returns
/// whether it could: not before the window is open. The system's scale factor is set then,
/// and Slint would take a size that was right for ours for a wish and enlarge the window.
pub fn fit(window: &ComponentInstance, percent: u32) -> bool {
    let open = is_open(window);
    if open {
        scale(window, percent);
    }
    open
}

/// Does what [`fit`] does, whether or not the window is open: for one that never is on a
/// screen. This takes the place of the system's scale factor, which knows nothing of how
/// far away people sit.
pub fn scale(window: &ComponentInstance, percent: u32) {
    let window = window.window();
    let size = window.size();
    if size.width == 0 || size.height == 0 {
        return;
    }
    draw_at(window, factor(size, percent));
}

/// Has a unit in `window` take `factor` pixels.
pub(crate) fn draw_at(window: &Window, factor: f32) {
    if (window.scale_factor() - factor).abs() < 0.001 {
        return;
    }
    let size = window.size().to_logical(factor);
    window.dispatch_event(WindowEvent::ScaleFactorChanged {
        scale_factor: factor,
    });
    window.dispatch_event(WindowEvent::Resized { size });
}

/// How many pixels of a screen of `size` a unit of the design takes.
fn factor(size: PhysicalSize, percent: u32) -> f32 {
    let (width, height) = (size.width as f32, size.height as f32);
    (width / DESIGN.0).min(height / DESIGN.1) * percent as f32 / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interface_takes_the_same_share_of_any_screen() {
        let factor = |width, height, percent| factor(PhysicalSize::new(width, height), percent);
        assert_eq!(factor(1280, 800, 100), 1.0);
        assert_eq!(factor(1920, 1080, 100), 1.5);
        assert_eq!(factor(3840, 2160, 100), 3.0);
        assert_eq!(factor(3440, 1440, 100), 2.0, "the shorter side decides");
        assert_eq!(factor(3840, 2160, 80), 2.4);
    }
}
