//! The UI / renderer port: present the core's view on the platform's display.
//!
//! The core owns the application state and computes, each frame, a description
//! of what the screen should show. The adapter turns that description into
//! pixels. On the desktop that adapter is Slint presenting a single window with
//! its standard renderer (ADR-0012 §4.6); "UI is data" means the actual screens
//! and skins are `.slint` loaded at runtime (invariant #4) — a detail wholly on
//! the adapter's side of this port.
//!
//! The frame description is a *domain* type owned by `hub-core`, not by this
//! crate, so the port names it through an associated type. The core binds
//! [`Renderer::Frame`] to its own view model; the adapter implements
//! `Renderer<Frame = …>` for that concrete type. This keeps `hub-traits` free
//! of any view model and free of any dependency on the core.

/// The platform display the core presents frames on.
///
/// This is the rendering half of the UI boundary. The input half is the
/// separate [`InputSource`](crate::input::InputSource) port: the adapter's event
/// loop feeds abstract input in, the core updates its view model, and the core
/// hands the resulting frame back here to be drawn.
pub trait Renderer {
    /// The core's view model — a platform-neutral description of one frame.
    ///
    /// Defined by `hub-core`; opaque to this crate.
    type Frame;

    /// Draws `frame` to the display.
    ///
    /// Called by the core whenever its view model changes (after input, a timer
    /// tick, or a platform redraw request). The renderer reads `frame` and must
    /// not retain a reference to it past the call.
    fn present(&mut self, frame: &Self::Frame);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A trivial view model standing in for `hub-core`'s real one.
    #[derive(Clone, PartialEq, Eq, Debug)]
    struct View {
        focused_index: usize,
    }

    /// A renderer that records the last frame it drew, proving the associated
    /// type binds cleanly to a concrete view model.
    #[derive(Default)]
    struct RecordingRenderer {
        last: Option<View>,
    }

    impl Renderer for RecordingRenderer {
        type Frame = View;

        fn present(&mut self, frame: &View) {
            self.last = Some(frame.clone());
        }
    }

    #[test]
    fn present_draws_the_given_frame() {
        let mut renderer = RecordingRenderer::default();
        renderer.present(&View { focused_index: 3 });
        assert_eq!(renderer.last, Some(View { focused_index: 3 }));
    }
}
