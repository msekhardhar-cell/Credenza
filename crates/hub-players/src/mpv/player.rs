//! mpv as it is on this machine, and what to have it play (ADR-0039).

use std::path::PathBuf;

use hub_core::language::Texts;
use hub_core::{
    ItemDetails, LibraryItem, Reached, Status, VideoSettings, language_names, subtitle_delays,
    subtitle_sizes,
};
use hub_traits::LaunchPlan;

use super::launch::{ControlTexts, Files, LaunchOptions, Steps, Video, launch_plan};
use super::left::Left;
use super::viewing::Viewing;

/// How a video is to begin.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub enum Begin {
    /// Where it was left, if that is known and wanted.
    #[default]
    WhereLeft,
    Anew,
    /// As if it had not stopped.
    At(Left),
}

/// What plays videos.
pub struct VideoPlayer {
    /// The file with what Hub adds to mpv.
    script: PathBuf,
    /// The file with what that is told about the videos.
    about: PathBuf,
    /// Where mpv is talked to, if there can be such a place.
    socket: Option<PathBuf>,
}

impl VideoPlayer {
    /// One with the files `script` and `about`, both written at every start, that listens at
    /// `socket` if there can be such a place.
    pub fn new(script: PathBuf, about: PathBuf, socket: Option<PathBuf>) -> Self {
        Self {
            script,
            about,
            socket,
        }
    }

    /// How to play the `videos` from the one at the place `start` on. Each has what is set for
    /// it by more than `all`, which is what goes for all videos, and how far it was watched. That
    /// one begins like `begin` says. The controls are in the words of `texts`. `gamepad_mappings`
    /// say where the buttons of gamepads are, as SDL writes it.
    pub fn launch_plan<'a>(
        &self,
        videos: impl Iterator<Item = (&'a LibraryItem, VideoSettings, Option<Reached>)>,
        (start, begin): (usize, &Begin),
        (all, texts): (&VideoSettings, &Texts),
        gamepad_mappings: Vec<String>,
    ) -> LaunchPlan {
        let mut videos: Vec<_> = videos
            .map(|(item, own, reached)| video(item, own, reached, texts))
            .collect();
        if let Some(video) = videos.get_mut(start) {
            match begin {
                Begin::WhereLeft => {}
                Begin::Anew => video.from = Some(0),
                Begin::At(left) => {
                    video.from = Some(left.position);
                    left.chosen.apply(&mut video.settings);
                }
            }
        }
        let options = LaunchOptions {
            all: all.clone(),
            texts: ControlTexts {
                video: texts.watching.video,
                subtitles: texts.watching.subtitles,
                audio: texts.watching.audio,
                episodes: texts.watching.episodes,
                subtitle_size: texts.watching.subtitle_size,
                subtitle_delay: texts.watching.subtitle_delay,
                off: texts.watching.off,
            },
            steps: steps(texts),
            languages: language_names(&texts.watching),
            gamepad_mappings,
        };
        let files = Files {
            script: &self.script,
            about: &self.about,
            socket: self.socket.as_deref(),
        };
        launch_plan(&videos, start, &options, files)
    }

    /// Follows the mpv that was just started, or that is still there.
    pub fn follow(&self) -> Option<Viewing> {
        Viewing::start(self.socket.as_deref()?)
    }
}

/// The steps that the settings in Hub have, and what they are called there.
fn steps(texts: &Texts) -> Steps {
    let sizes = subtitle_sizes().into_iter();
    let size = |percent: u16| (f64::from(percent) / 100.0, format!("{percent}%"));
    let delays = subtitle_delays().into_iter();
    let delay = |late: i32| (f64::from(late) / 1000.0, (texts.watching.delay)(late));
    Steps {
        subtitle_size: sizes.map(size).collect(),
        subtitle_delay: delays.map(delay).collect(),
    }
}

/// What the core knows about `item` and what is set for it.
fn video(item: &LibraryItem, own: VideoSettings, reached: Option<Reached>, texts: &Texts) -> Video {
    let (season, number) = match item.details {
        ItemDetails::Video {
            season, episode, ..
        } => (season, episode),
        _ => (None, None),
    };
    Video {
        path: item.source.clone(),
        title: item.title.clone(),
        line: item.subtitle(texts),
        number,
        season: season.map(texts.season),
        seen: reached.map_or(0.0, |reached| reached.part()),
        // mpv may still remember where one was that the user is through with, or says so.
        from: reached
            .is_some_and(|reached| reached.status() != Status::Begun)
            .then_some(0),
        settings: own,
    }
}
