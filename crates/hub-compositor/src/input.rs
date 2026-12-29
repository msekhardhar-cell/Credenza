//! The keyboard and the mouse, passed on to what is in front.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use calloop::timer::{TimeoutAction, Timer};
use hub_pipe::compositor::Said;
use smithay::backend::input::{
    AbsolutePositionEvent, Axis, Event, InputBackend, InputEvent, KeyState, KeyboardKeyEvent,
    PointerAxisEvent, PointerButtonEvent,
};
use smithay::desktop::utils::under_from_surface_tree;
use smithay::desktop::{PopupManager, WindowSurfaceType};
use smithay::input::Seat;
use smithay::input::keyboard::{FilterResult, Keycode, Keysym, KeysymHandle, ModifiersState};
use smithay::input::pointer::{
    AxisFrame, ButtonEvent, CursorImageAttributes, CursorImageStatus, MotionEvent,
};
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER};
use smithay::wayland::compositor::with_states;

use crate::screen::Screen;

/// How long the pointer shows after it was moved last.
const POINTER_FOR: Duration = Duration::from_secs(2);
/// What a wheel scrolls by with each click, in pixels.
const CLICK: f64 = 15.0;

/// How the pointer looks.
pub struct Pointer {
    /// What the player wants it to be.
    pub image: CursorImageStatus,
    /// Until when it shows, if it does.
    until: Option<Instant>,
}

impl Default for Pointer {
    fn default() -> Self {
        Self {
            image: CursorImageStatus::default_named(),
            until: None,
        }
    }
}

impl Pointer {
    /// What is to be drawn for it and where, if that is not up to the desktop.
    pub fn drawn(&self, seat: &Seat<Screen>) -> Option<(WlSurface, Point<i32, Logical>)> {
        let (Some(_), CursorImageStatus::Surface(surface)) = (self.until, &self.image) else {
            return None;
        };
        let place = seat.get_pointer()?.current_location().to_i32_round();
        let hotspot = with_states(surface, |states| {
            let attributes = states.data_map.get::<Mutex<CursorImageAttributes>>()?;
            Some(attributes.lock().ok()?.hotspot)
        });
        let is_there = surface.is_alive();
        is_there.then(|| (surface.clone(), place - hotspot.unwrap_or_default()))
    }
}

impl Screen {
    /// Passes on what the desktop says of the keyboard and the mouse.
    pub fn input<I: InputBackend>(&mut self, event: InputEvent<I>) {
        match event {
            InputEvent::Keyboard { event } => {
                self.press(event.key_code(), event.state(), event.time_msec());
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let size = self.backend.window_size();
                let place = event.position_transformed((size.w, size.h).into());
                self.move_pointer(place, event.time_msec());
            }
            InputEvent::PointerButton { event } => {
                if let Some(pointer) = self.seat.get_pointer() {
                    let event = ButtonEvent {
                        button: event.button_code(),
                        state: event.state(),
                        serial: SERIAL_COUNTER.next_serial(),
                        time: event.time_msec(),
                    };
                    pointer.button(self, &event);
                    pointer.frame(self);
                }
            }
            InputEvent::PointerAxis { event } => {
                let mut frame = AxisFrame::new(event.time_msec()).source(event.source());
                for axis in [Axis::Horizontal, Axis::Vertical] {
                    let clicks = event.amount_v120(axis);
                    let by_clicks = || clicks.map(|clicks| clicks * CLICK / 120.0);
                    let amount = event.amount(axis).or_else(by_clicks).unwrap_or(0.0);
                    if amount != 0.0 {
                        frame = frame.value(axis, amount);
                        if let Some(clicks) = clicks {
                            frame = frame.v120(axis, clicks as i32);
                        }
                    }
                }
                if let Some(pointer) = self.seat.get_pointer() {
                    pointer.axis(self, frame);
                    pointer.frame(self);
                }
            }
            _ => {}
        }
    }

    /// Passes on a key, but for Shift+Tab, which is for Hub.
    fn press(&mut self, code: Keycode, state: KeyState, time: u32) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let has_hub = self.has_overlay_key && self.pipe.is_some();
        let serial = SERIAL_COUNTER.next_serial();
        let filter = |screen: &mut Self, held: &ModifiersState, key: KeysymHandle<'_>| {
            let only_shift = held.shift && !(held.ctrl || held.alt || held.logo);
            let is_it = matches!(key.modified_sym(), Keysym::Tab | Keysym::ISO_Left_Tab);
            match state {
                KeyState::Pressed if has_hub && only_shift && is_it => {
                    screen.taken_key = Some(code);
                    FilterResult::Intercept(true)
                }
                // The player has not heard that it was pressed either.
                KeyState::Released if screen.taken_key == Some(code) => {
                    screen.taken_key = None;
                    FilterResult::Intercept(false)
                }
                _ => FilterResult::Forward,
            }
        };
        if keyboard.input(self, code, state, serial, time, filter) == Some(true) {
            self.say(&Said::Overlay);
        }
    }

    fn move_pointer(&mut self, place: Point<f64, Logical>, time: u32) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let event = MotionEvent {
            location: place,
            serial: SERIAL_COUNTER.next_serial(),
            time,
        };
        pointer.motion(self, self.under(place), &event);
        pointer.frame(self);
        let was_shown = self.pointer.until.is_some();
        self.pointer.until = Some(Instant::now() + POINTER_FOR);
        if !was_shown {
            self.show_pointer();
            self.hide_pointer_later();
        }
        if matches!(self.pointer.image, CursorImageStatus::Surface(_)) {
            self.is_due = true;
        }
    }

    /// What is at `place`, and where that begins.
    fn under(&self, place: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        let at = |surface: &WlSurface, origin| {
            under_from_surface_tree(surface, place, origin, WindowSurfaceType::ALL)
        };
        let found = self.shown().find_map(|(window, origin)| {
            let mut popups = PopupManager::popups_for_surface(window);
            let popup = popups.find_map(|(popup, offset)| {
                let origin = origin + offset - popup.geometry().loc;
                at(popup.wl_surface(), origin)
            });
            popup.or_else(|| at(window, origin))
        });
        found.map(|(surface, origin)| (surface, origin.to_f64()))
    }

    /// Hides the pointer once it was not moved for a while.
    fn hide_pointer_later(&mut self) {
        let timer = Timer::from_duration(POINTER_FOR);
        let inserted =
            self.events
                .insert_source(timer, |_, (), screen| match screen.pointer.until {
                    Some(until) if until > Instant::now() => TimeoutAction::ToInstant(until),
                    _ => {
                        screen.pointer.until = None;
                        screen.show_pointer();
                        screen.is_due = true;
                        TimeoutAction::Drop
                    }
                });
        if let Err(error) = inserted {
            tracing::warn!(%error, "there is no timer");
        }
    }

    /// Has the pointer of the desktop look as the player wants, if it shows.
    pub(crate) fn show_pointer(&mut self) {
        let window = self.backend.window();
        match (&self.pointer.image, self.pointer.until) {
            (CursorImageStatus::Named(icon), Some(_)) => {
                window.set_cursor(*icon);
                window.set_cursor_visible(true);
            }
            _ => window.set_cursor_visible(false),
        }
    }

    /// Lets go of all keys: nobody says what happens to them while another window has the keyboard.
    pub(crate) fn let_go_of_keys(&mut self) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let time = self.clock.now().as_millis();
        for code in keyboard.pressed_keys() {
            self.press(code, KeyState::Released, time);
        }
    }
}
