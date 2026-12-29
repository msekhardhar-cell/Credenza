//! Games and videos that have a part of the screen, with what is around them (ADR-0090), and going from that to
//! the whole screen and back.

use std::path::PathBuf;
use std::time::Duration;

use hub_core::decor::{self, Area};
use hub_core::{Buttons, ContentKind, ItemId, Mode, System};
use hub_display::window::decor::Shown;
use hub_players::compositor::Part;
use hub_players::{comic, compositor};
use hub_traits::Control;

use super::Handoff;
use super::around::Framed;
use crate::when;

/// How often to look at what is pressed: about each frame.
const LOOK_AT_BUTTONS_EVERY: Duration = Duration::from_millis(16);

/// What there is to show something around.
pub enum Played {
    Game(PlayedGame),
    Video(PlayedVideo),
}

/// A video, and where it is then. What there is to say about it changes while it plays.
pub struct PlayedVideo {
    pub id: ItemId,
    pub area: Area,
}

/// A game.
pub struct PlayedGame {
    pub id: ItemId,
    pub title: String,
    pub system: System,
    pub cover: Option<PathBuf>,
    /// Where it is then.
    pub area: Area,
    /// What the user presses for the buttons of the console.
    pub buttons: Buttons,
}

impl Played {
    /// Which part of the screen it has.
    pub(super) fn part(&self, mode: Mode) -> Option<Part> {
        let part = match self {
            Self::Game(game) => Part {
                area: game.area,
                glow: false,
            },
            Self::Video(video) => Part {
                area: video.area,
                glow: true,
            },
        };
        (mode == Mode::Decorated).then_some(part)
    }
}

impl PlayedGame {
    /// The buttons of the console that are pressed where the user has these `held`.
    fn pressed(&self, held: &[Control]) -> Vec<usize> {
        let pressed = decor::pressed(&self.buttons, held);
        let place = |control| Control::ALL.iter().position(|other| *other == control);
        pressed.into_iter().filter_map(place).collect()
    }
}

impl Handoff {
    /// Has what is around the game show what is so now.
    pub(super) fn decorate(&self, framed: &Framed) {
        let around = self.over.around.borrow();
        let (Some(around), Some(played)) = (&*around, &framed.played) else {
            return;
        };
        if framed.mode == Mode::Fullscreen {
            return around.decorate(Shown::default());
        }
        let game = match played {
            Played::Game(game) => game,
            Played::Video(video) => {
                let (id, reached) = match &*self.viewing.borrow() {
                    Some(viewed) => (viewed.shown, viewed.reached),
                    None => (video.id, None),
                };
                let video = Some(self.session.beside_video(id, reached));
                return around.decorate(Shown {
                    video,
                    ..Shown::default()
                });
            }
        };
        let texts = self.storage.texts();
        let time = self.storage.settings.borrow().time();
        let played = framed.since.map_or(0, |since| since.elapsed().as_secs());
        let played = u32::try_from(played).unwrap_or(u32::MAX);
        // With the overlay open, what is pressed is not for the game.
        let held = match self.has_overlay() {
            true => Vec::new(),
            false => self.input.held_by_player(),
        };
        self.watch_buttons();
        around.decorate(Shown {
            system: Some(game.system.label().into()),
            title: game.title.clone(),
            cover: game.cover.clone(),
            played: match played {
                0..60 => String::new(),
                _ => (texts.watched.duration)(played),
            },
            clock: time.bar_time(&when::now(time.zone), texts),
            pressed: game.pressed(&held),
            video: None,
        });
    }

    /// Has what is pressed seen soon, while it is shown.
    fn watch_buttons(&self) {
        if self.buttons_timer.running() {
            return;
        }
        let this = self.this.clone();
        let look = move || {
            if let Some(handoff) = this.upgrade() {
                handoff.show_buttons();
            }
        };
        let every = LOOK_AT_BUTTONS_EVERY;
        self.buttons_timer
            .start(slint::TimerMode::Repeated, every, look);
    }

    fn show_buttons(&self) {
        let playing = self.playing.borrow();
        let framed = playing.as_ref().and_then(|it| it.framed.as_ref());
        let is_game = |framed: &&Framed| {
            framed.mode == Mode::Decorated && matches!(framed.played, Some(Played::Game(_)))
        };
        match framed.filter(is_game) {
            Some(framed) => self.decorate(framed),
            None => self.buttons_timer.stop(),
        }
    }

    /// The mode that what is played can have instead of the one it has.
    pub(super) fn other_mode(&self) -> Option<Mode> {
        let playing = self.playing.borrow();
        let now = match playing.as_ref() {
            None => Some(self.music.mode()),
            Some(playing) => match &playing.framed {
                Some(framed) => framed.played.as_ref().map(|_| framed.mode),
                None => playing.own_mode,
            },
        };
        Some(match now? {
            Mode::Fullscreen => Mode::Decorated,
            Mode::Decorated => Mode::Fullscreen,
        })
    }

    /// Has what is played go on in this `mode`, now and the next time.
    pub(super) fn change_mode(&self, mode: Mode) {
        tracing::info!(?mode, "changing the mode");
        let mut current = self.playing.borrow_mut();
        let Some(playing) = &mut *current else {
            drop(current);
            if let Some(item) = &self.listening.borrow().0 {
                self.session.set_mode((item.kind, item.id), mode);
            }
            self.music.set_mode(mode);
            return self.frontend.refresh();
        };
        let kind = playing.item.as_ref().map(|item| item.kind);
        if let (Some(ContentKind::Comic), Some(own), Some(comic)) =
            (kind, &mut playing.own_mode, playing.shown)
        {
            *own = mode;
            self.session.set_mode((ContentKind::Comic, comic), mode);
            if let Some(line) = comic::decorated(mode == Mode::Decorated) {
                playing.running.say(line);
            }
            drop(current);
            return self.frontend.refresh();
        }
        let Some(framed) = &mut playing.framed else {
            let video = self.viewing.borrow();
            let Some(viewed) = &*video else { return };
            // The desktop shows it all over the screen, and the compositor will have another.
            let Some(left) = viewed.viewing.left() else {
                return;
            };
            self.session
                .set_mode((ContentKind::Video, viewed.shown), mode);
            playing.left = Some(left);
            return playing.running.stop();
        };
        let id = match &framed.played {
            Some(Played::Game(game)) => (ContentKind::Game, game.id),
            Some(Played::Video(video)) => {
                let viewing = self.viewing.borrow();
                let shown = viewing.as_ref().map_or(video.id, |viewed| viewed.shown);
                (ContentKind::Video, shown)
            }
            None => return,
        };
        self.session.set_mode(id, mode);
        let part = framed.played.as_ref().and_then(|played| played.part(mode));
        let line = compositor::region(part);
        framed.mode = mode;
        // Before there is room for it.
        self.decorate(framed);
        if let Some(line) = line {
            framed.compositor(&*playing.running).say(line);
        }
        drop(current);
        // The menus say it too.
        self.frontend.refresh();
    }
}
