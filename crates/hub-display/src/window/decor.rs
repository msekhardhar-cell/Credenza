//! The window under a game, with what is around that while it has a part of the screen (ADR-0090).

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use hub_core::decor::{Area, Decor};
use hub_core::{Drawing, System};
use hub_traits::Control;
use serde::{Deserialize, Serialize};
use slint::{Color, Image};
use slint_interpreter::{ComponentHandle, ComponentInstance, Struct, Value};

use crate::window::boot;
use crate::window::render::{model, shared};

/// What is shown.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
pub struct Shown {
    /// The console, by its label. Nothing around the game without one.
    pub system: Option<String>,
    pub title: String,
    pub cover: Option<PathBuf>,
    /// How long it is being played.
    pub played: String,
    pub clock: String,
    /// What is pressed on the gamepad of the console, by the places in [`Control::ALL`].
    pub pressed: Vec<usize>,
    /// The video that it is around, if it is no game.
    pub video: Option<Video>,
}

/// What there is to say beside a video.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
pub struct Video {
    /// Whether it is one of several episodes, with room for the next beside it.
    pub is_episode: bool,
    /// The show, or the movie.
    pub title: String,
    /// Which episode it is.
    pub line: String,
    /// How much is still to come.
    pub left: String,
    /// How much of it was seen.
    pub percent: u8,
    /// The episodes after it, each with a picture.
    pub next: Vec<(String, Option<PathBuf>)>,
}

/// The window.
pub struct DecorWindow {
    window: ComponentInstance,
    shown: RefCell<Shown>,
}

impl DecorWindow {
    /// Opens it from the `ui` directory, with nothing in it. It has the size that whoever shows it
    /// says.
    pub fn open(ui: &Path) -> Result<Self> {
        let window = boot::compile(ui, "decor.slint", "DecorWindow")?;
        window.show().context("showing what is around the game")?;
        Ok(Self {
            window,
            shown: RefCell::default(),
        })
    }

    pub fn window(&self) -> &ComponentInstance {
        &self.window
    }

    /// Shows this. Only what is other than before is set, so that little is drawn.
    pub fn show(&self, shown: Shown) -> Result<()> {
        let before = self.shown.replace(shown);
        let shown = self.shown.borrow();
        let system = shown.system.as_deref().and_then(System::from_label);
        let drawing = system.map(|system| match Decor::of(system) {
            Decor::Handheld(handheld) => &handheld.drawing,
            _ => Drawing::of(system),
        });
        if shown.video != before.video {
            self.show_video(shown.video.as_ref(), before.video.as_ref())?;
        }
        if shown.cover != before.cover {
            let cover = shown.cover.as_deref().and_then(load).unwrap_or_default();
            self.set("ground", Value::Brush(ground_of(&cover).into()))?;
            self.set("cover", Value::Image(cover))?;
        }
        if shown.system != before.system {
            let gamepad = drawing.map(Drawing::gamepad);
            let gamepad = gamepad.and_then(|svg| Image::load_from_svg_data(svg.as_bytes()).ok());
            self.set("gamepad", Value::Image(gamepad.unwrap_or_default()))?;
            self.set("console", shared(shown.system.as_deref().unwrap_or("")))?;
            let kind = match system.map(Decor::of) {
                None => "",
                Some(Decor::Console) => "console",
                Some(Decor::Handheld(handheld)) => {
                    let Area {
                        x,
                        y,
                        width,
                        height,
                    } = handheld.title;
                    for (name, part) in [("x", x), ("y", y), ("width", width), ("height", height)] {
                        self.set(&format!("title-{name}"), Value::Number(part.into()))?;
                    }
                    self.set("is-light", Value::Bool(handheld.is_light))?;
                    "handheld"
                }
                Some(Decor::Pc) => "pc",
            };
            self.set("kind", shared(kind))?;
        }
        if (&shown.system, &shown.pressed) != (&before.system, &before.pressed) {
            let places = shown.pressed.iter();
            let places = places.filter_map(|place| Control::ALL.get(*place));
            let outline = |place: &Control| drawing?.outline(*place);
            let outlines = places.filter_map(outline).map(|path| shared(&path));
            self.set("pressed", model(outlines.collect::<Vec<_>>().into_iter()))?;
        }
        for (name, text, before) in [
            ("title-of-game", &shown.title, &before.title),
            ("played", &shown.played, &before.played),
            ("clock", &shown.clock, &before.clock),
        ] {
            if text != before {
                self.set(name, shared(text))?;
            }
        }
        Ok(())
    }

    fn show_video(&self, video: Option<&Video>, before: Option<&Video>) -> Result<()> {
        let kind = video.map_or("", |_| "video");
        self.set("kind", shared(kind))?;
        let Some(video) = video else { return Ok(()) };
        self.set("title-of-video", shared(&video.title))?;
        self.set("is-episode", Value::Bool(video.is_episode))?;
        self.set("line", shared(&video.line))?;
        self.set("left", shared(&video.left))?;
        self.set("percent", Value::Number(video.percent.into()))?;
        if before.map(|before| &before.next) != Some(&video.next) {
            let next = video.next.iter().map(|(name, picture)| {
                let picture = picture.as_deref().and_then(load).unwrap_or_default();
                let fields = [
                    ("name".to_owned(), shared(name)),
                    ("picture".to_owned(), Value::Image(picture)),
                ];
                Value::Struct(Struct::from_iter(fields))
            });
            self.set("next", model(next.collect::<Vec<_>>().into_iter()))?;
        }
        Ok(())
    }

    fn set(&self, name: &str, value: Value) -> Result<()> {
        let set = self.window.set_property(name, value);
        set.map_err(|error| anyhow!("decor.slint has no {name:?}: {error:?}"))
    }
}

fn load(path: &Path) -> Option<Image> {
    let picture = Image::load_from_path(path);
    picture
        .inspect_err(|error| tracing::warn!(path = %path.display(), %error, "no cover"))
        .ok()
}

/// What is around what has this `cover`.
fn ground_of(cover: &Image) -> Color {
    let pixels = cover.to_rgba8();
    let bytes = pixels.as_ref().map_or(&[][..], |pixels| pixels.as_bytes());
    let [red, green, blue] = hub_colors::of_picture(bytes).ground();
    Color::from_rgb_f32(red, green, blue)
}

#[cfg(test)]
mod tests {
    use hub_core::Handheld;
    use slint_interpreter::Compiler;

    use super::*;
    use crate::theme::ui;

    #[test]
    fn the_window_compiles() {
        let mut compiler = Compiler::default();
        compiler.set_edition((1, 19));
        let file = ui::source().join("decor.slint");
        let compiled = spin_on::spin_on(compiler.build_from_path(file));
        let errors: Vec<_> = compiled.diagnostics().map(|e| e.to_string()).collect();
        assert_eq!(errors, [""; 0]);
        assert!(compiled.component("DecorWindow").is_some());
    }

    #[test]
    fn every_gamepad_can_be_drawn() {
        for system in System::ALL {
            let handheld = Handheld::of(system).map(|handheld| &handheld.drawing);
            for drawing in [Some(Drawing::of(system)), handheld].into_iter().flatten() {
                let svg = drawing.gamepad();
                let image = Image::load_from_svg_data(svg.as_bytes());
                assert!(image.is_ok(), "{system:?}");
            }
        }
    }
}
