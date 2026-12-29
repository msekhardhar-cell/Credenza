//! What is drawn on, and where the keyboard and the mouse come from: a window of the desktop. Nothing
//! else in here knows that.

use smithay::backend::renderer::damage::{Error as DamageError, OutputDamageTracker};
use smithay::backend::renderer::element::{RenderElement, RenderElementStates};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::winit::WinitGraphicsBackend;
use smithay::input::pointer::CursorIcon;
use smithay::reexports::winit::dpi::PhysicalPosition;
use smithay::reexports::winit::window::{CursorGrabMode, Fullscreen};
use smithay::utils::{Logical, Physical, Point, Size, Transform};

const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

pub enum Backend {
    Window(Box<WinitGraphicsBackend<GlesRenderer>>),
}

/// How the pointer is kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Keep {
    /// Where it is.
    Still,
    /// Within the window.
    Inside,
}

impl Backend {
    pub fn renderer(&mut self) -> &mut GlesRenderer {
        match self {
            Self::Window(window) => window.renderer(),
        }
    }

    pub fn size(&self) -> Size<i32, Physical> {
        match self {
            Self::Window(window) => window.window_size(),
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
        }
    }

    /// What finds out which parts have to be drawn, for the size it has now.
    pub fn damage(&self) -> OutputDamageTracker {
        let turned = match self {
            // OpenGL counts from the bottom.
            Self::Window(_) => Transform::Flipped180,
        };
        OutputDamageTracker::new(self.size(), 1.0, turned)
    }

    /// Draws the `elements`, all of them each time: a game changes with every frame, and the
    /// desktop, which says when to go on, does so only after something new.
    pub fn show<E: RenderElement<GlesRenderer>>(
        &mut self,
        damage: &mut OutputDamageTracker,
        elements: &[E],
    ) -> Result<RenderElementStates, String> {
        let Self::Window(window) = self;
        let states = {
            let (renderer, mut buffer) = window.bind().map_err(|error| error.to_string())?;
            let drawn = damage.render_output(renderer, &mut buffer, 0, elements, BLACK);
            drawn
                .map_err(|error: DamageError<_>| error.to_string())?
                .states
        };
        window.submit(None).map_err(|error| error.to_string())?;
        window.window().request_redraw();
        Ok(states)
    }

    /// Fills the screen of the desktop, or not.
    pub fn set_fullscreen(&self, on: bool) {
        let Self::Window(window) = self;
        window.window().set_fullscreen(fill(on));
    }

    /// How much larger the desktop counts pixels.
    pub fn scale(&self) -> f64 {
        match self {
            Self::Window(window) => window.scale_factor(),
        }
    }

    /// Has the pointer of the desktop look like this, or not show.
    pub fn set_pointer(&self, icon: Option<CursorIcon>) {
        let Self::Window(window) = self;
        let window = window.window();
        if let Some(icon) = icon {
            window.set_cursor(icon);
        }
        window.set_cursor_visible(icon.is_some());
    }

    /// Has the desktop keep its pointer, or let it go.
    pub fn keep_pointer(&self, how: Option<Keep>) {
        let Self::Window(window) = self;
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
        let Self::Window(window) = self;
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
