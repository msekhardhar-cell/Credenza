//! Drawing what shows, whenever that changed and the desktop wants a new frame.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use smithay::backend::renderer::damage::Error as DamageError;
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::element::utils::RescaleRenderElement;
use smithay::backend::renderer::element::{Kind, RenderElementStates};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::desktop::PopupManager;
use smithay::desktop::utils::{
    OutputPresentationFeedback, send_frames_surface_tree,
    surface_presentation_feedback_flags_from_states, take_presentation_feedback_surface_tree,
    with_surfaces_surface_tree,
};
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::wayland::compositor::CompositorHandler;
use smithay::wayland::fifo::FifoBarrierCachedState;
use smithay::wayland::presentation::Refresh;

use crate::region::Fitted;
use crate::screen::Screen;

type Element = RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>;

const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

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
    }

    /// Draws what is there, if that changed and is wanted.
    pub fn draw(&mut self) {
        // The window opens with its first frame, which is to be one of the player.
        if !(self.is_due && self.is_wanted && self.is_shown) {
            return;
        }
        self.is_due = false;
        self.goes_along = false;
        let surfaces = self.surfaces();
        if surfaces.is_empty() {
            // Between two windows, or after the last. What was there stays.
            return;
        }
        let renderer = self.backend.renderer();
        let elements = surfaces.iter().flat_map(|(surface, at, kind)| {
            // A pixel is a pixel, but for the scale.
            let place = at.origin.to_i32_round().to_physical(1);
            let elements: Vec<WaylandSurfaceRenderElement<_>> =
                render_elements_from_surface_tree(renderer, surface, place, 1.0, 1.0, *kind);
            let scaled = move |element| Element::from_element(element, place, at.scale);
            elements.into_iter().map(scaled)
        });
        let elements: Vec<Element> = elements.collect();
        let drawn = self.backend.bind().map_err(|error| error.to_string());
        let drawn = drawn.and_then(|(renderer, mut buffer)| {
            // All of it each time: a game changes with every frame, and the desktop, which says when
            // to go on, does so only after something new.
            let result = self
                .damage
                .render_output(renderer, &mut buffer, 0, &elements, BLACK);
            result
                .map(|drawn| drawn.states)
                .map_err(|error: DamageError<_>| error.to_string())
        });
        let submitted = drawn.and_then(|states| {
            let submitted = self.backend.submit(None);
            submitted
                .map(|()| states)
                .map_err(|error| error.to_string())
        });
        let states = match submitted {
            Ok(states) => states,
            Err(error) => return tracing::error!(error, "a frame is lost"),
        };
        self.pace.drew(Instant::now());
        self.drawn = Some(states);
        // Which comes when the desktop has shown this one.
        self.is_wanted = false;
        self.backend.window().request_redraw();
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
        for (surface, ..) in self.surfaces() {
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
