//! How the mouse moves, also where its pointer cannot. Games in which it turns the view lock the
//! pointer in its place, and follow only this.
//!
//! winit hears it from the desktop, but smithay does not pass that on. So this asks the desktop as
//! well, over the connection that the window has.

use std::mem::ManuallyDrop;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use calloop::{EventSource, Poll, PostAction, Readiness, Token, TokenFactory};
use smithay::reexports::winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use smithay::reexports::winit::window::Window;
use smithay::utils::{Logical, Point};
use wayland_backend::client::Backend;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, Capability, WlSeat};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::relative_pointer::zv1::client::zwp_relative_pointer_manager_v1::{
    self, ZwpRelativePointerManagerV1,
};
use wayland_protocols::wp::relative_pointer::zv1::client::zwp_relative_pointer_v1::{
    self, ZwpRelativePointerV1,
};

/// By how much the mouse moved.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Moved {
    /// As the pointer would have.
    pub by: Point<f64, Logical>,
    /// The same before the desktop made quick movements longer.
    pub plain: Point<f64, Logical>,
    pub time: Duration,
}

/// Says how the mouse moves over the window. Only to be heard after what else comes for that.
pub struct Mouse {
    /// Never dropped: that would say so to a connection that the window may have closed by then.
    asked: ManuallyDrop<(EventQueue<Heard>, Heard)>,
    token: Option<Token>,
}

struct Heard {
    manager: ZwpRelativePointerManagerV1,
    pointer: Option<(WlPointer, ZwpRelativePointerV1)>,
    moves: Vec<Moved>,
}

impl Mouse {
    /// The one that is over `window`.
    pub fn of(window: &Window) -> Result<Self> {
        let RawDisplayHandle::Wayland(display) = window.display_handle()?.as_raw() else {
            bail!("the desktop does not speak Wayland");
        };
        // SAFETY: the window has this connection for as long as the program runs.
        #[allow(
            unsafe_code,
            reason = "there is no other way to the connection of the window"
        )]
        let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, mut queue) = registry_queue_init::<Heard>(&connection)?;
        let handle = queue.handle();
        let manager = globals.bind(&handle, 1..=1, ());
        let mut heard = Heard {
            manager: manager.context("the desktop does not say it")?,
            pointer: None,
            moves: Vec::new(),
        };
        let _: WlSeat = globals.bind(&handle, 1..=5, ())?;
        // To hear whether there is a mouse.
        queue.roundtrip(&mut heard)?;
        connection.flush()?;
        Ok(Self {
            asked: ManuallyDrop::new((queue, heard)),
            token: None,
        })
    }

    /// Takes in what came. The window reads all that comes for either.
    fn hear(&mut self) {
        let (queue, heard) = &mut *self.asked;
        if let Err(error) = queue.dispatch_pending(heard) {
            tracing::debug!(%error, "the mouse is not heard any more");
        }
    }
}

impl EventSource for Mouse {
    type Event = Moved;
    type Metadata = ();
    type Ret = ();
    type Error = std::io::Error;

    const NEEDS_EXTRA_LIFECYCLE_EVENTS: bool = true;

    fn before_sleep(&mut self) -> calloop::Result<Option<(Readiness, Token)>> {
        self.hear();
        let has_moved = !self.asked.1.moves.is_empty();
        Ok(self
            .token
            .filter(|_| has_moved)
            .map(|token| (Readiness::EMPTY, token)))
    }

    fn process_events<F>(
        &mut self,
        _: Readiness,
        _: Token,
        mut callback: F,
    ) -> std::io::Result<PostAction>
    where
        F: FnMut(Moved, &mut ()),
    {
        for moved in self.asked.1.moves.drain(..) {
            callback(moved, &mut ());
        }
        Ok(PostAction::Continue)
    }

    fn register(&mut self, _: &mut Poll, tokens: &mut TokenFactory) -> calloop::Result<()> {
        self.token = Some(tokens.token());
        Ok(())
    }

    fn reregister(&mut self, poll: &mut Poll, tokens: &mut TokenFactory) -> calloop::Result<()> {
        self.register(poll, tokens)
    }

    fn unregister(&mut self, _: &mut Poll) -> calloop::Result<()> {
        self.token = None;
        Ok(())
    }
}

impl Dispatch<WlSeat, ()> for Heard {
    fn event(
        heard: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        else {
            return;
        };
        if !has.contains(Capability::Pointer) {
            if let Some((pointer, relative)) = heard.pointer.take() {
                relative.destroy();
                if pointer.version() >= wl_pointer::REQ_RELEASE_SINCE {
                    pointer.release();
                }
            }
        } else if heard.pointer.is_none() {
            let pointer = seat.get_pointer(queue, ());
            let relative = heard.manager.get_relative_pointer(&pointer, queue, ());
            heard.pointer = Some((pointer, relative));
        }
    }
}

impl Dispatch<ZwpRelativePointerV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ZwpRelativePointerV1,
        event: zwp_relative_pointer_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_relative_pointer_v1::Event::RelativeMotion {
            utime_hi,
            utime_lo,
            dx,
            dy,
            dx_unaccel,
            dy_unaccel,
        } = event
        {
            let time = (u64::from(utime_hi) << 32) | u64::from(utime_lo);
            heard.moves.push(Moved {
                by: (dx, dy).into(),
                plain: (dx_unaccel, dy_unaccel).into(),
                time: Duration::from_micros(time),
            });
        }
    }
}

// The rest is heard by the window.

impl Dispatch<WlPointer, ()> for Heard {
    fn event(
        _: &mut Self,
        _: &WlPointer,
        _: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpRelativePointerManagerV1, ()> for Heard {
    fn event(
        _: &mut Self,
        _: &ZwpRelativePointerManagerV1,
        _: zwp_relative_pointer_manager_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Heard {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
