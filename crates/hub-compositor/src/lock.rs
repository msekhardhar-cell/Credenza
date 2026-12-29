//! Games that keep the pointer where it is, or within their window.
//!
//! What the player wants is done with the pointer of the desktop, for as long as nothing else needs
//! that: not while the overlay is open, nor while another window has the keyboard.

use smithay::input::pointer::PointerHandle;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::winit::dpi::PhysicalPosition;
use smithay::reexports::winit::window::CursorGrabMode;
use smithay::utils::{Logical, Point};
use smithay::wayland::compositor::get_parent;
use smithay::wayland::pointer_constraints::{
    PointerConstraint, PointerConstraintsHandler, with_pointer_constraint,
};

use crate::screen::Screen;
use hub_pipe::compositor::Layer;

/// What keeps the pointer.
#[derive(Clone, PartialEq, Debug)]
pub struct Lock {
    /// What of the player wants it.
    surface: WlSurface,
    how: CursorGrabMode,
}

impl Lock {
    /// Whether the pointer cannot move at all.
    pub fn is_total(&self) -> bool {
        self.how == CursorGrabMode::Locked
    }
}

impl Screen {
    /// Keeps the pointer as the player wants it now, or lets it go.
    pub(crate) fn follow_lock(&mut self) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let wanted = self.wanted_lock(&pointer);
        if wanted == self.lock {
            return;
        }
        if let Some(lock) = self.lock.take() {
            self.let_go(&lock, &pointer);
        }
        if let Some(lock) = wanted {
            self.keep(lock, &pointer);
        }
    }

    /// What the window in front wants.
    fn wanted_lock(&self, pointer: &PointerHandle<Self>) -> Option<Lock> {
        let window = self.played()?;
        // Mostly it is what is under the pointer, which may not have come there yet.
        let under = pointer.current_focus();
        let under = under.filter(|surface| root(surface) == *window);
        let surfaces = under.into_iter().chain([window.clone()]);
        let mut wanted = surfaces.filter_map(|surface| {
            let how = with_pointer_constraint(&surface, pointer, |wanted| {
                Some(match &*wanted? {
                    PointerConstraint::Locked(_) => CursorGrabMode::Locked,
                    PointerConstraint::Confined(_) => CursorGrabMode::Confined,
                })
            })?;
            Some(Lock { surface, how })
        });
        wanted.next()
    }

    fn keep(&mut self, lock: Lock, pointer: &PointerHandle<Self>) {
        if pointer.current_focus().as_ref() != Some(&lock.surface) {
            if pointer.is_grabbed() {
                // A button is still held somewhere else.
                return;
            }
            let middle = self.area(Layer::Player);
            let middle = middle.loc.to_f64() + middle.size.to_f64().to_point().downscale(2.0);
            self.put_pointer(middle, self.clock.now().as_millis());
            if pointer.current_focus().as_ref() != Some(&lock.surface) {
                return;
            }
        }
        if let Err(error) = self.backend.window().set_cursor_grab(lock.how) {
            tracing::debug!(%error, "the desktop does not keep the pointer");
        }
        with_pointer_constraint(&lock.surface, pointer, |wanted| {
            if let Some(wanted) = wanted.filter(|wanted| !wanted.is_active()) {
                wanted.activate();
            }
        });
        tracing::debug!(how = ?lock.how, "the player keeps the pointer");
        if lock.is_total() {
            self.pointer.until = None;
            self.show_pointer();
        }
        self.lock = Some(lock);
    }

    fn let_go(&mut self, lock: &Lock, pointer: &PointerHandle<Self>) {
        if lock.surface.is_alive() {
            with_pointer_constraint(&lock.surface, pointer, |wanted| {
                if let Some(wanted) = wanted.filter(|wanted| wanted.is_active()) {
                    wanted.deactivate();
                }
            });
        }
        if let Err(error) = self.backend.window().set_cursor_grab(CursorGrabMode::None) {
            tracing::debug!(%error, "the desktop does not let go of the pointer");
        }
        tracing::debug!("the pointer is free");
    }
}

/// The window that `surface` is a part of.
fn root(surface: &WlSurface) -> WlSurface {
    let mut root = surface.clone();
    while let Some(parent) = get_parent(&root) {
        root = parent;
    }
    root
}

impl PointerConstraintsHandler for Screen {
    // It is looked at after everything that happens.
    fn new_constraint(&mut self, _: &WlSurface, _: &PointerHandle<Self>) {}

    /// Where the player has drawn a pointer of its own. That of the desktop is to come out there.
    fn cursor_position_hint(
        &mut self,
        surface: &WlSurface,
        _: &PointerHandle<Self>,
        location: Point<f64, Logical>,
    ) {
        if self.lock.as_ref().map(|lock| &lock.surface) != Some(surface) {
            return;
        }
        let place = self.pointer.at.on_screen(location);
        let place = PhysicalPosition::new(place.x, place.y);
        if let Err(error) = self.backend.window().set_cursor_position(place) {
            tracing::debug!(%error, "the desktop does not move the pointer");
        }
    }
}

smithay::delegate_pointer_constraints!(Screen);
