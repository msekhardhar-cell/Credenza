//! Draws what moves with the music, below what Slint draws.

use std::rc::Weak;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use hub_colors::{Color, Colors};
use hub_shader::{Scene, Shape, Sound, Visualizer};
use slint::{ComponentHandle, GraphicsAPI, RenderingState};

use crate::PlayerWindow;
use crate::app::App;
use crate::spectrum::{self, Spectrum};

/// What is drawn on, everywhere in the player. The same as in `player.slint`.
const BACKGROUND: Color = [0.063, 0.063, 0.078];
/// The longest time between two frames that counts. After more the picture was not shown.
const LONGEST: Duration = Duration::from_millis(100);
/// How long the colors of another cover take.
const COLORS_IN: f32 = 0.5;
/// How fast things flow while there is music, and how much faster with the beat.
const FLOW: f32 = 0.4;
const FLOW_BEAT: f32 = 2.2;

/// What moves, from one frame to the next.
struct Motion {
    spectrum: Spectrum,
    samples: Vec<f32>,
    colors: Colors,
    phase: f32,
    /// How long after the frame before the current one is, in seconds.
    passed: f32,
    last: Instant,
}

impl Motion {
    fn new(colors: Colors) -> Self {
        Self {
            spectrum: Spectrum::default(),
            samples: Vec::new(),
            colors,
            phase: 0.0,
            passed: 0.0,
            last: Instant::now(),
        }
    }

    /// Goes on to what `app` plays now. Returns whether there is more to come.
    fn go_on(&mut self, app: &App) -> bool {
        let now = Instant::now();
        let passed = now.saturating_duration_since(self.last).min(LONGEST);
        self.last = now;
        let plays = app.with_playback(|playback| {
            let rate = playback.rate();
            self.samples.resize(spectrum::window(rate), 0.0);
            playback.listen(&mut self.samples);
            self.spectrum.follow(&self.samples, rate, passed);
            playback.plays()
        });
        let seconds = passed.as_secs_f32();
        self.passed = seconds;
        let speed = if plays { FLOW } else { 0.0 } + FLOW_BEAT * self.spectrum.beat();
        self.phase += seconds * speed;
        let share = 1.0 - (-seconds / COLORS_IN).exp();
        let to = app.colors();
        let parts = self.colors.low.iter_mut().chain(&mut self.colors.high);
        let mut fades = false;
        for (color, to) in parts.zip(to.low.iter().chain(&to.high)) {
            *color += (to - *color) * share;
            fades |= (to - *color).abs() > 0.004;
        }
        plays || fades || !self.spectrum.is_still()
    }
}

/// Draws in `window` what `app` plays, from its first frame on.
pub fn attach(window: &PlayerWindow, app: Weak<App>) {
    let weak = window.as_weak();
    let mut stage: Option<(Visualizer, Motion)> = None;
    let mut goes_on = false;
    let window = window.window();
    let attached = window.set_rendering_notifier(move |state, api| {
        let (Some(window), Some(app)) = (weak.upgrade(), app.upgrade()) else {
            // Nothing can be drawn any more, but freed.
            if let (RenderingState::RenderingTeardown, Some((visualizer, _))) =
                (state, stage.take())
            {
                visualizer.release();
            }
            return;
        };
        match state {
            RenderingState::RenderingSetup => match open(api) {
                Ok(visualizer) => stage = Some((visualizer, Motion::new(app.colors()))),
                Err(error) => tracing::warn!("nothing moves with the music: {error:#}"),
            },
            RenderingState::BeforeRendering => {
                goes_on = false;
                if let (Some((visualizer, motion)), Some(visual)) = (&mut stage, app.visual()) {
                    goes_on = motion.go_on(&app);
                    let sound = Sound {
                        spectrum: &motion.spectrum.bands,
                        wave: &motion.spectrum.wave,
                        peaks: &motion.spectrum.peaks,
                        history: &motion.spectrum.history,
                        written: motion.spectrum.written(),
                    };
                    match visualizer.draw(visual, sound, &scene(&window, motion)) {
                        Ok(()) => tracing::trace!("frame drawn"),
                        Err(error) => {
                            tracing::error!(?visual, "nothing moves with the music: {error}");
                            goes_on = false;
                        }
                    }
                }
            }
            // As fast as the screen is.
            RenderingState::AfterRendering if goes_on => window.window().request_redraw(),
            RenderingState::RenderingTeardown => {
                if let Some((visualizer, _)) = stage.take() {
                    visualizer.release();
                }
            }
            _ => {}
        }
    });
    if let Err(error) = attached {
        // As with the software renderer.
        tracing::info!("nothing moves with the music: {error}");
    }
}

#[allow(unsafe_code, reason = "the shaders need the OpenGL of the window")]
fn open(api: &GraphicsAPI) -> Result<Visualizer> {
    let GraphicsAPI::NativeOpenGL { get_proc_address } = api else {
        bail!("Slint does not draw with OpenGL");
    };
    // SAFETY: Slint calls this with its context current and gives the functions of it, and the
    // visualizer is only used while Slint says the same again.
    Ok(unsafe { Visualizer::new(|name| get_proc_address(name))? })
}

fn scene(window: &PlayerWindow, motion: &Motion) -> Scene {
    let size = window.window().size();
    Scene {
        pixels: (size.width, size.height),
        scale: window.window().scale_factor(),
        background: BACKGROUND,
        low: motion.colors.low,
        high: motion.colors.high,
        cover: Shape {
            x: window.get_cover_left(),
            y: window.get_cover_top(),
            width: window.get_cover_size(),
            height: window.get_cover_size(),
        },
        shown: window.get_cover_shown(),
        phase: motion.phase,
        beat: motion.spectrum.beat(),
        passed: motion.passed,
    }
}
