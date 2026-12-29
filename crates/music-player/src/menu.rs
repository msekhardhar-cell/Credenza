//! The menu: how music is played and shown.

use crate::equalizer::Equalizer;
use crate::playback::{Action, Mode};
use crate::queue::Repeat;
use crate::rotation::Change;
use crate::settings::{Choices, Visual};
use crate::sleep::Sleep;
use crate::texts;
use crate::track::ReplayGain;

/// How much louder or quieter one step is, in percent.
pub const VOLUME_STEP: i32 = 5;

/// A row of the menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Favorite,
    Visual,
    ChangeVisual,
    Cover,
    Lyrics,
    Shuffle,
    Repeat,
    Volume,
    Equalizer,
    ReplayGain,
    Gapless,
    Sleep,
}

impl Row {
    const ALL: [Self; 12] = [
        Self::Favorite,
        Self::Visual,
        Self::ChangeVisual,
        Self::Cover,
        Self::Lyrics,
        Self::Shuffle,
        Self::Repeat,
        Self::Volume,
        Self::Equalizer,
        Self::ReplayGain,
        Self::Gapless,
        Self::Sleep,
    ];

    /// Those there are now. Not everybody keeps favorites.
    pub fn all(mode: &Mode) -> impl Iterator<Item = Self> + use<> {
        let (keeps_favorites, decorated) = (mode.favorite.is_some(), mode.decorated);
        Self::ALL.into_iter().filter(move |row| match row {
            Self::Favorite => keeps_favorites,
            // There is a record in place of them.
            Self::Visual | Self::ChangeVisual | Self::Cover => !decorated,
            _ => true,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Row::Favorite => texts::FAVORITE,
            Row::Visual => texts::VISUAL,
            Row::ChangeVisual => texts::CHANGE_VISUAL,
            Row::Cover => texts::COVER,
            Row::Lyrics => texts::LYRICS,
            Row::Shuffle => texts::SHUFFLE,
            Row::Repeat => texts::REPEAT,
            Row::Volume => texts::VOLUME,
            Row::Equalizer => texts::EQUALIZER,
            Row::ReplayGain => texts::REPLAY_GAIN,
            Row::Gapless => texts::GAPLESS,
            Row::Sleep => texts::SLEEP,
        }
    }

    pub fn value(self, mode: &Mode) -> String {
        let on_off = |on| if on { texts::ON } else { texts::OFF };
        let value = match self {
            Row::Favorite => on_off(mode.favorite == Some(true)),
            Row::Visual => visual_name(mode.visual),
            Row::ChangeVisual => match mode.change_visual.minutes() {
                Some(minutes) => return texts::minutes(minutes),
                None if mode.change_visual == Change::Track => texts::EACH_TRACK,
                None => texts::OFF,
            },
            Row::Cover => on_off(mode.cover),
            Row::Lyrics => on_off(mode.lyrics),
            Row::Shuffle => on_off(mode.shuffled),
            Row::Repeat => match mode.repeat {
                Repeat::Off => texts::OFF,
                Repeat::All => texts::REPEAT_ALL,
                Repeat::One => texts::REPEAT_ONE,
            },
            Row::Volume => return texts::percent(mode.volume),
            Row::Equalizer => equalizer_name(mode.equalizer),
            Row::ReplayGain => match mode.replay_gain {
                ReplayGain::Off => texts::OFF,
                ReplayGain::Track => texts::BY_TRACK,
                ReplayGain::Album => texts::BY_ALBUM,
            },
            Row::Gapless => on_off(mode.gapless),
            Row::Sleep => match mode.sleep {
                Sleep::Off => texts::OFF,
                Sleep::Minutes(minutes) => {
                    return texts::minutes(mode.sleeps_in.unwrap_or(minutes));
                }
                Sleep::EndOfTrack => texts::END_OF_TRACK,
            },
        };
        value.into()
    }

    /// What goes to the choice after the one in `mode`, or before it.
    pub fn step(self, mode: &Mode, ahead: bool) -> Action {
        let none = Choices::default();
        match self {
            Row::Favorite => Action::Favorite,
            Row::Visual => Action::Change(Choices {
                visual: Some(around(&Visual::ALL, mode.visual, ahead)),
                ..none
            }),
            Row::ChangeVisual => Action::Change(Choices {
                change_visual: Some(around(&Change::ALL, mode.change_visual, ahead)),
                ..none
            }),
            Row::Cover => Action::Change(Choices {
                cover: Some(!mode.cover),
                ..none
            }),
            Row::Lyrics => Action::Change(Choices {
                lyrics: Some(!mode.lyrics),
                ..none
            }),
            Row::Shuffle => Action::Shuffle(!mode.shuffled),
            Row::Repeat => Action::Repeat(around(&Repeat::ALL, mode.repeat, ahead)),
            Row::Volume => Action::VolumeBy(if ahead { VOLUME_STEP } else { -VOLUME_STEP }),
            Row::Equalizer => Action::Change(Choices {
                equalizer: Some(around(&Equalizer::ALL, mode.equalizer, ahead)),
                ..none
            }),
            Row::ReplayGain => Action::Change(Choices {
                replay_gain: Some(around(&ReplayGain::ALL, mode.replay_gain, ahead)),
                ..none
            }),
            Row::Gapless => Action::Change(Choices {
                gapless: Some(!mode.gapless),
                ..none
            }),
            Row::Sleep => Action::Sleep(around(&Sleep::ALL, mode.sleep, ahead)),
        }
    }
}

/// What a visual is called.
pub fn visual_name(visual: Visual) -> &'static str {
    match visual {
        Visual::Bars => texts::BARS,
        Visual::Ring => texts::RING,
        Visual::Wave => texts::WAVE,
        Visual::Flow => texts::FLOW,
        Visual::Warp => texts::WARP,
        Visual::Analyzer => texts::ANALYZER,
        Visual::Mirror => texts::MIRROR,
        Visual::Tunnel => texts::TUNNEL,
        Visual::Stars => texts::STARS,
        Visual::Fire => texts::FIRE,
        Visual::Ridges => texts::RIDGES,
        Visual::Spectrogram => texts::SPECTROGRAM,
        Visual::Off => texts::OFF,
    }
}

fn equalizer_name(equalizer: Equalizer) -> &'static str {
    match equalizer {
        Equalizer::Off => texts::OFF,
        Equalizer::Bass => texts::BASS,
        Equalizer::Treble => texts::TREBLE,
        Equalizer::Vocal => texts::VOCAL,
        Equalizer::Rock => texts::ROCK,
        Equalizer::Pop => texts::POP,
        Equalizer::Jazz => texts::JAZZ,
        Equalizer::Classical => texts::CLASSICAL,
        Equalizer::Electronic => texts::ELECTRONIC,
    }
}

/// The one after `current` in `all`, or before it, starting over at the ends.
fn around<T: Copy + PartialEq>(all: &[T], current: T, ahead: bool) -> T {
    let at = all.iter().position(|one| *one == current).unwrap_or(0);
    let step = if ahead { 1 } else { all.len() - 1 };
    all[(at + step) % all.len()]
}
