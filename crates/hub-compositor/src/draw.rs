//! Drawing what shows, whenever that changed and the desktop wants a new frame.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use calloop::timer::{TimeoutAction, Timer};
use smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
use smithay::backend::renderer::element::render_elements;
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::element::utils::RescaleRenderElement;
use smithay::backend::renderer::element::{Kind, RenderElementStates};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::gles::element::TextureShaderElement;
use smithay::desktop::PopupManager;
use smithay::desktop::utils::{
    OutputPresentationFeedback, send_frames_surface_tree,
    surface_presentation_feedback_flags_from_states, take_presentation_feedback_surface_tree,
    with_surfaces_surface_tree,
};
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::Rectangle;
use smithay::wayland::compositor::CompositorHandler;
use smithay::wayland::fifo::FifoBarrierCachedState;
use smithay::wayland::presentation::Refresh;

use hub_pipe::compositor::Layer;

use crate::backend::Shown;
use crate::glow::Glow;
use crate::region::Fitted;
use crate::screen::{Screen, frame_of};

type Window = RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>;

render_elements! {
    Element<=GlesRenderer>;
    Window=Window,
    Glow=TextureShaderElement,
    Arrow=MemoryRenderBufferRenderElement<GlesRenderer>,
}

/// What there is to draw of a `surface`, which is `at` this place.
fn elements_of(
    renderer: &mut GlesRenderer,
    surface: &WlSurface,
    at: Fitted,
    kind: Kind,
) -> Vec<Window> {
    // A pixel is a pixel, but for the scale.
    let place = at.origin.to_i32_round().to_physical(1);
    let elements: Vec<WaylandSurfaceRenderElement<_>> =
        render_elements_from_surface_tree(renderer, surface, place, 1.0, 1.0, kind);
    let scaled = |element| Window::from_element(element, place, at.scale);
    elements.into_iter().map(scaled).collect()
}

impl Screen {
    /// Takes in that the desktop wants another frame. Only now programs go on with theirs, so that
    /// these do not come just after one was drawn, and then wait for the next.
    pub fn wanted(&mut self) {
        self.is_wanted = true;
        if self.catch_up.is_due(self.pace.waits()) {
            tracing::debug!("the player is to catch up");
            // It is answered with the next.
            return;
        }
        if let Some(states) = self.drawn.take() {
            self.answer(&states);
        }
        // Now that the programs go on, and what was drawn is ready to be read.
        let now = Duration::from(self.clock.now());
        self.captures.showed(self.backend.renderer(), now);
    }

    /// Draws what is there, if that changed and is wanted.
    pub fn draw(&mut self) {
        if !(self.is_due && self.is_wanted) {
            return;
        }
        self.is_due = false;
        self.goes_along = false;
        let surfaces = self.surfaces();
        if surfaces.is_empty() || self.is_between() {
            // What was there stays. The window opens with the first frame of Hub.
            return;
        }
        let glows = self.glows();
        if glows {
            self.shine();
        }
        let size = self.backend.size();
        let draws_pointer = self.backend.draws_pointer();
        let renderer = self.backend.renderer();
        let elements = surfaces.iter().flat_map(|(surface, at, kind)| {
            let elements = elements_of(renderer, surface, *at, *kind);
            elements.into_iter().map(Element::Window)
        });
        let mut elements: Vec<Element> = elements.collect();
        if let Some(Some(glow)) = self.glow.as_ref().filter(|_| glows) {
            elements.push(Element::Glow(glow.element(renderer, size)));
        }
        if let Some(at) = self.pointer.arrow_at().filter(|_| !draws_pointer) {
            match self.arrow.element(renderer, at, size.h) {
                Ok(arrow) => elements.insert(0, Element::Arrow(arrow)),
                Err(error) => tracing::warn!(%error, "the pointer cannot be drawn"),
            }
        }
        let shown = match self.backend.show(&mut self.damage, &elements) {
            Ok(shown) => shown,
            Err(error) => return tracing::error!(error, "a frame is lost"),
        };
        self.is_wanted = false;
        let states = match shown {
            Shown::Yes(states) => states,
            Shown::Nowhere(time) => {
                self.drawn = Some(RenderElementStates::default());
                return self.want_after(time);
            }
        };
        self.pace.drew(Instant::now());
        if self.captures.is_wanted() {
            self.captures.take(self.backend.renderer(), size, &elements);
        }
        self.drawn = Some(states);
    }

    /// Has programs go on after this `time`, as nobody else says when to.
    fn want_after(&mut self, time: Duration) {
        let timer = Timer::from_duration(time);
        let wanted = |_, (): &mut (), screen: &mut Self| {
            screen.wanted();
            // Something is to be drawn as soon as that can be seen.
            screen.is_due = true;
            TimeoutAction::Drop
        };
        if let Err(error) = self.events.insert_source(timer, wanted) {
            tracing::warn!(%error, "there is no timer");
        }
    }

    /// Has the glow take in what the player shows now.
    fn shine(&mut self) {
        let Some(window) = self.played_window().cloned() else {
            return;
        };
        let Some(frame) = frame_of(&window) else {
            return;
        };
        let renderer = self.backend.renderer();
        let glow = self.glow.get_or_insert_with(|| {
            let glow = Glow::new(renderer);
            glow.inspect_err(|error| tracing::warn!("nothing glows: {error:#}"))
                .ok()
        });
        let Some(glow) = glow else { return };
        let size = Glow::size();
        let whole = Rectangle::from_size((size.w, size.h).into());
        let at = Fitted::new(frame, whole, false);
        let elements = elements_of(renderer, &window, at, Kind::Unspecified);
        if let Err(error) = glow.take(renderer, &elements) {
            tracing::warn!("nothing glows: {error:#}");
        }
    }

    /// All that shows, from the front to the back, and where.
    fn surfaces(&self) -> Vec<(WlSurface, Fitted, Kind)> {
        let mut surfaces = Vec::new();
        if let Some((surface, at)) = self.pointer.drawn() {
            surfaces.push((surface, at, Kind::Cursor));
        }
        for (window, at) in self.shown() {
            for (popup, offset) in PopupManager::popups_for_surface(window) {
                let place = (offset - popup.geometry().loc).to_f64();
                let origin = at.on_screen(place);
                let at = Fitted { origin, ..at };
                surfaces.push((popup.wl_surface().clone(), at, Kind::Unspecified));
            }
            surfaces.push((window.clone(), at, Kind::Unspecified));
        }
        surfaces
    }

    /// Lets programs go on with their next frames, after one was drawn with these `states`.
    fn answer(&mut self, states: &RenderElementStates) {
        let now = self.clock.now();
        let output = self.output.clone();
        let mut feedback = OutputPresentationFeedback::new(&output);
        let mut waiting = HashMap::new();
        let mut surfaces: Vec<_> = self.surfaces().into_iter().map(|(it, ..)| it).collect();
        // It is told what to show before that is seen.
        for window in self.of(Layer::Around) {
            if !surfaces.contains(window.wl_surface()) {
                surfaces.push(window.wl_surface().clone());
            }
        }
        for surface in surfaces {
            let on_it = |_: &WlSurface, _: &_| Some(output.clone());
            // All of them, whether they were seen or not: some do nothing until they are answered.
            send_frames_surface_tree(&surface, &output, now, Some(Duration::ZERO), on_it);
            with_surfaces_surface_tree(&surface, |surface, data| {
                let mut state = data.cached_state.get::<FifoBarrierCachedState>();
                if let Some(barrier) = state.current().barrier.take() {
                    barrier.signal();
                    waiting.extend(surface.client().map(|client| (client.id(), client)));
                }
            });
            take_presentation_feedback_surface_tree(
                &surface,
                &mut feedback,
                on_it,
                |surface, _| surface_presentation_feedback_flags_from_states(surface, states),
            );
        }
        let refresh = Refresh::fixed(self.frame_time());
        feedback.presented(now, refresh, 0, wp_presentation_feedback::Kind::empty());
        let display = self.display();
        for client in waiting.into_values() {
            self.client_compositor_state(&client)
                .blocker_cleared(self, &display);
        }
    }
}
