//! What is drawn on, and where the keyboard and the mouse come from: a window of the desktop, or the
//! screen itself where there is no desktop (ADR-0092). Nothing else in here knows which it is.

use std::ffi::CStr;
use std::time::Duration;

use smithay::backend::renderer::damage::{Error as DamageError, OutputDamageTracker};
use smithay::backend::renderer::element::{RenderElement, RenderElementStates};
use smithay::backend::renderer::gles::{GlesRenderer, ffi};
use smithay::backend::winit::WinitGraphicsBackend;
use smithay::input::pointer::CursorIcon;
use smithay::reexports::winit::dpi::PhysicalPosition;
use smithay::reexports::winit::window::{CursorGrabMode, Fullscreen};
use smithay::utils::{Logical, Physical, Point, Size, Transform};

use crate::direct::Direct;

/// What Mesa calls itself where it draws by the processor.
const PROCESSORS: [&str; 2] = ["llvmpipe", "softpipe"];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

pub enum Backend {
    Window(Box<WinitGraphicsBackend<GlesRenderer>>),
    Direct(Box<Direct>),
}

/// What became of a frame.
pub enum Shown {
    /// It is on its way, and somebody says when the next one is wanted.
    Yes(RenderElementStates),
    /// There is no screen now. The next one is wanted after this time.
    Nowhere(Duration),
}

/// How the pointer is kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Keep {
    /// Where it is.
    Still,
    /// Within the window.
    Inside,
}

/// How a mouse or a touchpad is, where there is no desktop to see to that.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MouseStyle {
    /// From -1 to 1.
    pub speed: f64,
    /// Whether the pointer goes further when it is moved faster.
    pub accelerates: bool,
    /// Whether the content moves the way that the wheel is turned.
    pub natural: bool,
    pub left_handed: bool,
}

impl Backend {
    /// Has each mouse be so, if they are not up to the desktop.
    pub fn set_mouse(&mut self, style: MouseStyle) {
        if let Self::Direct(direct) = self {
            direct.set_mouse(style);
        }
    }

    pub fn renderer(&mut self) -> &mut GlesRenderer {
        match self {
            Self::Window(window) => window.renderer(),
            Self::Direct(direct) => direct.renderer(),
        }
    }

    /// Whether there is no graphics card that draws, so that the processor has to.
    pub fn draws_by_processor(&mut self) -> bool {
        // SAFETY: what OpenGL returns is a text that ends with a zero and stays, or nothing.
        #[allow(unsafe_code, reason = "OpenGL is only there in C")]
        let name = self.renderer().with_context(|gl| unsafe {
            let name = gl.GetString(ffi::RENDERER);
            (!name.is_null()).then(|| CStr::from_ptr(name.cast()).to_string_lossy().into_owned())
        });
        let name = name.ok().flatten().unwrap_or_default();
        tracing::info!(name, "what draws");
        PROCESSORS.iter().any(|processor| name.contains(processor))
    }

    pub fn size(&self) -> Size<i32, Physical> {
        match self {
            Self::Window(window) => window.window_size(),
            Self::Direct(direct) => direct.size(),
        }
    }

    /// How often it shows something new, in thousandths of a hertz.
    pub fn refresh(&self) -> Option<i32> {
        match self {
            Self::Window(window) => {
                let window = window.window();
                // It is on none before it shows.
                let monitor = window.current_monitor();
                let monitor = monitor.or_else(|| window.available_monitors().next());
                let refresh = monitor.and_then(|monitor| monitor.refresh_rate_millihertz());
                refresh.and_then(|refresh| i32::try_from(refresh).ok())
            }
            Self::Direct(direct) => direct.refresh(),
        }
    }

    /// What finds out which parts have to be drawn, for the size it has now.
    pub fn damage(&self) -> OutputDamageTracker {
        let turned = match self {
            // OpenGL counts from the bottom.
            Self::Window(_) => Transform::Flipped180,
            Self::Direct(_) => Transform::Normal,
        };
        OutputDamageTracker::new(self.size(), 1.0, turned)
    }

    /// Draws the `elements`, all of them each time: a game changes with every frame, and the
    /// desktop, which says when to go on, does so only after something new.
    pub fn show<E: RenderElement<GlesRenderer>>(
        &mut self,
        damage: &mut OutputDamageTracker,
        elements: &[E],
    ) -> Result<Shown, String> {
        let window = match self {
            Self::Window(window) => window,
            Self::Direct(direct) => return Ok(direct.show(damage, elements)),
        };
        let states = {
            let (renderer, mut buffer) = window.bind().map_err(|error| error.to_string())?;
            let drawn = damage.render_output(renderer, &mut buffer, 0, elements, BLACK);
            drawn
                .map_err(|error: DamageError<_>| error.to_string())?
                .states
        };
        window.submit(None).map_err(|error| error.to_string())?;
        window.window().request_redraw();
        Ok(Shown::Yes(states))
    }

    /// Fills the screen of the desktop, or not. Without one it always does.
    pub fn set_fullscreen(&self, on: bool) {
        if let Self::Window(window) = self {
            window.window().set_fullscreen(fill(on));
        }
    }

    /// How much larger the desktop counts pixels.
    pub fn scale(&self) -> f64 {
        match self {
            Self::Window(window) => window.scale_factor(),
            Self::Direct(_) => 1.0,
        }
    }

    pub fn is_window(&self) -> bool {
        matches!(self, Self::Window(_))
    }

    /// Whether somebody else draws the pointers that have only a name.
    pub fn draws_pointer(&self) -> bool {
        self.is_window()
    }

    /// Has the pointer of the desktop look like this, or not show.
    pub fn set_pointer(&self, icon: Option<CursorIcon>) {
        let Self::Window(window) = self else { return };
        let window = window.window();
        if let Some(icon) = icon {
            window.set_cursor(icon);
        }
        window.set_cursor_visible(icon.is_some());
    }

    /// Has the desktop keep its pointer, or let it go. Without one there is nobody to ask.
    pub fn keep_pointer(&self, how: Option<Keep>) {
        let Self::Window(window) = self else { return };
        let grab = match how {
            Some(Keep::Still) => CursorGrabMode::Locked,
            Some(Keep::Inside) => CursorGrabMode::Confined,
            None => CursorGrabMode::None,
        };
        if let Err(error) = window.window().set_cursor_grab(grab) {
            tracing::debug!(%error, ?how, "the desktop does not do that with the pointer");
        }
    }

    /// Has the pointer of the desktop come out at this `place`.
    pub fn put_pointer(&self, place: Point<f64, Logical>) {
        let Self::Window(window) = self else { return };
        let place = PhysicalPosition::new(place.x, place.y);
        if let Err(error) = window.window().set_cursor_position(place) {
            tracing::debug!(%error, "the desktop does not move the pointer");
        }
    }
}

/// How a window fills the screen, if it is to.
pub fn fill(on: bool) -> Option<Fullscreen> {
    on.then_some(Fullscreen::Borderless(None))
}
