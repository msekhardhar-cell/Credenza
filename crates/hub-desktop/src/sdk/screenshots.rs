//! `theme preview --screenshots`: pictures of a theme, for whoever cannot see the window,
//! such as an AI agent.
//!
//! Hub runs as it always does, but on a Slint platform of its own: the window is only in
//! memory, so none is needed on a screen, and time passes only here, so that animations
//! need not be waited for.

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, ensure};
use hub_audio::Audio;
use hub_core::{ContentKind, DEFAULT_SIZE, Layout, ViewType};
use hub_display::theme::making::{check, kinds};
use hub_display::theme::ui;
use hub_display::window::render::{set, shared};
use hub_display::window::zoom;
use hub_traits::NavInput;
use image::RgbaImage;
use slint::PhysicalSize;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint_interpreter::ComponentHandle;

use super::Preview;
use crate::input::SharedInput;
use crate::programs;

/// How far time goes between two looks at the window.
const STEP: Duration = Duration::from_millis(100);
/// How long nothing must change for the screen to count as finished. Longer than Hub waits
/// before it changes the backdrop.
const CALM_STEPS: usize = 4;
/// When to take the picture of something that never stops moving.
const MAX_STEPS: usize = 40;
/// How long images can take to load, in real time.
const MAX_LOADING: Duration = Duration::from_secs(20);

/// Writes pictures of every page with the theme in `dir` to `screenshots` in there.
pub fn write(dir: &Path, (width, height): (u32, u32)) -> Result<()> {
    ensure!(dir.is_dir(), "{} is not a directory", dir.display());
    // Hub would show the default theme in place of one that does not work.
    let manifest = check(dir, &programs::ui_folder())?;
    let target = dir.join("screenshots");
    clear(&target)?;

    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let clock = Rc::new(Cell::new(Duration::ZERO));
    let offscreen = Offscreen {
        window: window.clone(),
        clock: clock.clone(),
    };
    slint::platform::set_platform(Box::new(offscreen))
        .map_err(|error| anyhow!("cannot draw off the screen: {error}"))?;
    window.set_size(PhysicalSize::new(width, height));
    // Neither the time nor a gamepad lying around may change the pictures.
    let input = SharedInput::new();
    let mut camera = Camera {
        preview: Preview::open(dir, input, Audio::silent)?,
        window,
        clock,
        target,
        tab: 0,
    };
    let screen = camera.preview.app.frontend.appearance().window();
    zoom::scale(&screen, DEFAULT_SIZE);
    let factor = screen.window().scale_factor();
    camera.preview.app.artwork.set_scale(factor);
    camera
        .preview
        .app
        .timers
        .iter()
        .for_each(|timer| timer.stop());
    // The library is there only after a turn of the timers.
    camera.settle()?;
    let usual = manifest.fields.views().items.usual;
    for kind in kinds(&manifest) {
        camera.tour(kind, usual)?;
    }
    Ok(())
}

/// Makes `target` a directory without pictures of an earlier run.
fn clear(target: &Path) -> Result<()> {
    fs::create_dir_all(target).with_context(|| format!("creating {}", target.display()))?;
    for entry in fs::read_dir(target)? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "png") {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

struct Offscreen {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
}

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }
}

/// Goes through Hub and takes pictures.
struct Camera {
    preview: Preview,
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
    target: PathBuf,
    /// The tab Hub is on.
    tab: usize,
}

impl Camera {
    /// Shows `kind` in every way a user can choose, and what is hard to draw. `usual`
    /// is how the theme shows items.
    fn tour(&mut self, kind: ContentKind, usual: ViewType) -> Result<()> {
        let slot = ui::slot(kind);
        // After the home tab.
        self.go_to(1 + kind as usize);
        for view in ViewType::ALL {
            let name = match view {
                ViewType::Grid => "grid",
                ViewType::List => "list",
                ViewType::Shelf => "shelf",
                ViewType::Carousel => "carousel",
            };
            self.arrange(Layout {
                tabs: vec![(kind, view)],
                everything: Some(view),
                ..Layout::standard()
            });
            self.shoot(&format!("{slot}-collections-{name}"))?;
            self.press(&[NavInput::Confirm]);
            self.shoot(&format!("{slot}-items-{name}"))?;
            self.press(&[NavInput::Back]);
        }
        self.arrange(Layout {
            everything: Some(usual),
            ..Layout::standard()
        });
        let next = match usual {
            ViewType::List => NavInput::Down,
            _ => NavInput::Right,
        };
        self.press(&[NavInput::Confirm, next, NavInput::Favorite]);
        self.shoot(&format!("{slot}-awkward"))?;
        self.press(&[NavInput::Filter]);
        self.shoot(&format!("{slot}-filter"))?;
        self.press(&[NavInput::Back, NavInput::Back]);
        let screen = self.preview.app.frontend.appearance().window();
        set(&screen, "notice", shared("Something the user must know."));
        self.shoot(&format!("{slot}-notice"))?;
        set(&screen, "notice", shared(""));
        Ok(())
    }

    fn arrange(&self, layout: Layout) {
        self.preview.app.session.rearrange(layout);
    }

    /// Changes to the tab at `tab`.
    fn go_to(&mut self, tab: usize) {
        while self.tab != tab {
            let (step, now) = if self.tab < tab {
                (NavInput::NextTab, self.tab + 1)
            } else {
                (NavInput::PrevTab, self.tab - 1)
            };
            self.press(&[step]);
            self.tab = now;
        }
    }

    fn press(&self, inputs: &[NavInput]) {
        let app = &self.preview.app;
        for nav in inputs {
            app.input.borrow_mut().push(*nav);
        }
        app.session.tick();
    }

    /// Lets time pass until nothing changes any more, and returns what is on the screen.
    fn settle(&self) -> Result<RgbaImage> {
        let started = Instant::now();
        let (mut last, mut calm, mut steps) = (Vec::new(), 0, 0);
        loop {
            self.clock.set(self.clock.get() + STEP);
            slint::platform::update_timers_and_animations();
            // Drawing is also what makes the window ask for covers.
            let frame = self.window.take_snapshot().context("drawing the window")?;
            if self.preview.app.artwork.is_loading() {
                ensure!(started.elapsed() < MAX_LOADING, "the images do not load");
                std::thread::sleep(Duration::from_millis(5));
                calm = 0;
                continue;
            }
            steps += 1;
            let same = frame.as_bytes() == last;
            calm = if same { calm + 1 } else { 0 };
            if calm == CALM_STEPS || steps == MAX_STEPS {
                let (width, height) = (frame.width(), frame.height());
                let image = RgbaImage::from_raw(width, height, frame.as_bytes().to_vec());
                return image.context("the picture has the wrong size");
            }
            last = frame.as_bytes().to_vec();
        }
    }

    fn shoot(&self, name: &str) -> Result<()> {
        let path = self.target.join(format!("{name}.png"));
        let saved = self.settle()?.save(&path);
        saved.with_context(|| format!("writing {}", path.display()))?;
        println!("{}", path.display());
        Ok(())
    }
}
