//! How music is played and shown, and where that is said: by whoever starts the player, or by
//! the user in the menu.

use serde::{Deserialize, Serialize};

use crate::equalizer::Equalizer;
use crate::rotation::Change;
use crate::track::{ReplayGain, Track};

/// How the cover is shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cover {
    Square,
    /// And smaller, with room for what moves around it.
    Round,
    /// What moves needs all of the window.
    Hidden,
}

/// What moves with the music.
#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Visual {
    /// A bar for each part of the spectrum.
    #[default]
    Bars,
    /// The same around the cover.
    Ring,
    /// The wave itself.
    Wave,
    /// Colors that flow.
    Flow,
    /// A new picture made of each one before, as MilkDrop does.
    Warp,
    /// Columns of lights with peaks that fall, as Winamp has them.
    Analyzer,
    /// Bars up and down, on both sides of the cover.
    Mirror,
    /// What was heard, on the walls of a tunnel.
    Tunnel,
    /// Stars that fly by.
    Stars,
    /// Flames as high as the spectrum.
    Fire,
    /// What was heard, as lines one behind the other.
    Ridges,
    /// What was heard, by time and tone.
    Spectrogram,
    /// Nothing.
    Off,
}

impl Visual {
    /// The number keys choose the first ten.
    pub const ALL: [Self; 13] = [
        Self::Bars,
        Self::Ring,
        Self::Wave,
        Self::Flow,
        Self::Warp,
        Self::Analyzer,
        Self::Mirror,
        Self::Tunnel,
        Self::Stars,
        Self::Fire,
        Self::Ridges,
        Self::Spectrogram,
        Self::Off,
    ];

    /// How it is drawn, if at all.
    pub fn drawn(self) -> Option<hub_shader::Visual> {
        Some(match self {
            Self::Bars => hub_shader::Visual::Bars,
            Self::Ring => hub_shader::Visual::Ring,
            Self::Wave => hub_shader::Visual::Wave,
            Self::Flow => hub_shader::Visual::Flow,
            Self::Warp => hub_shader::Visual::Warp,
            Self::Analyzer => hub_shader::Visual::Analyzer,
            Self::Mirror => hub_shader::Visual::Mirror,
            Self::Tunnel => hub_shader::Visual::Tunnel,
            Self::Stars => hub_shader::Visual::Stars,
            Self::Fire => hub_shader::Visual::Fire,
            Self::Ridges => hub_shader::Visual::Ridges,
            Self::Spectrogram => hub_shader::Visual::Spectrogram,
            Self::Off => return None,
        })
    }

    /// How the cover is shown with it.
    pub fn cover(self) -> Cover {
        match self {
            Self::Ring | Self::Tunnel | Self::Stars => Cover::Round,
            Self::Warp | Self::Ridges | Self::Spectrogram => Cover::Hidden,
            _ => Cover::Square,
        }
    }
}

/// What somebody chose. The rest is up to others.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case", default)]
pub struct Choices {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay_gain: Option<ReplayGain>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gapless: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equalizer: Option<Equalizer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visual: Option<Visual>,
    /// When there is another one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change_visual: Option<Change>,
    /// Whether the cover is shown, where there is room for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<bool>,
    /// Whether the lyrics are shown in its place, where there are any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lyrics: Option<bool>,
}

impl Choices {
    /// These, and what is in `others` where these say nothing.
    #[must_use]
    pub fn or(self, others: &Self) -> Self {
        Self {
            replay_gain: self.replay_gain.or(others.replay_gain),
            gapless: self.gapless.or(others.gapless),
            equalizer: self.equalizer.or(others.equalizer),
            visual: self.visual.or(others.visual),
            change_visual: self.change_visual.or(others.change_visual),
            cover: self.cover.or(others.cover),
            lyrics: self.lyrics.or(others.lyrics),
        }
    }

    /// Only those that `others` say nothing about.
    #[must_use]
    fn without(self, others: &Self) -> Self {
        Self {
            replay_gain: self.replay_gain.filter(|_| others.replay_gain.is_none()),
            gapless: self.gapless.filter(|_| others.gapless.is_none()),
            equalizer: self.equalizer.filter(|_| others.equalizer.is_none()),
            visual: self.visual.filter(|_| others.visual.is_none()),
            change_visual: self
                .change_visual
                .filter(|_| others.change_visual.is_none()),
            cover: self.cover.filter(|_| others.cover.is_none()),
            lyrics: self.lyrics.filter(|_| others.lyrics.is_none()),
        }
    }
}

/// Everybody who has a say.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Layers {
    /// What was changed in the menu since the queue was opened.
    changed: Choices,
    /// What the player was started with.
    given: Choices,
    /// What the user set before, and is kept.
    pub own: Choices,
}

impl Layers {
    /// Nobody but the user has said anything, and that before.
    pub fn of(own: Choices) -> Self {
        Self {
            own,
            ..Self::default()
        }
    }

    /// Takes a change in the menu. It is kept, unless it is about something that was given.
    pub fn change(&mut self, change: Choices) {
        self.own = change.clone().without(&self.given).or(&self.own);
        self.changed = change.or(&self.changed);
    }

    /// Goes by what comes with a new queue.
    pub fn give(&mut self, given: Choices) {
        self.changed = Choices::default();
        self.given = given;
    }

    fn general(&self) -> Choices {
        self.given.clone().or(&self.own)
    }

    pub fn visual(&self) -> Visual {
        let visual = self.changed.visual.or(self.general().visual);
        visual.unwrap_or_default()
    }

    pub fn change_visual(&self) -> Change {
        let change = self.changed.change_visual;
        change.or(self.general().change_visual).unwrap_or_default()
    }

    pub fn cover(&self) -> bool {
        let cover = self.changed.cover.or(self.general().cover);
        cover.unwrap_or(true)
    }

    pub fn lyrics(&self) -> bool {
        let lyrics = self.changed.lyrics.or(self.general().lyrics);
        lyrics.unwrap_or(true)
    }

    pub fn equalizer(&self) -> Equalizer {
        let equalizer = self.changed.equalizer.or(self.general().equalizer);
        equalizer.unwrap_or_default()
    }

    /// For `track`, which may say something itself.
    pub fn replay_gain(&self, track: Option<&Track>) -> ReplayGain {
        let own = track.and_then(|track| track.replay_gain);
        let gain = self.changed.replay_gain.or(own);
        gain.or(self.general().replay_gain).unwrap_or_default()
    }

    /// Whether `track` is followed by the next one without a gap.
    pub fn gapless(&self, track: Option<&Track>) -> bool {
        let own = track.and_then(|track| track.gapless);
        let gapless = self.changed.gapless.or(own);
        gapless.or(self.general().gapless).unwrap_or(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain(replay_gain: ReplayGain) -> Choices {
        Choices {
            replay_gain: Some(replay_gain),
            ..Choices::default()
        }
    }

    #[test]
    fn the_first_that_says_something_counts() {
        let track = Track {
            replay_gain: Some(ReplayGain::Track),
            ..Track::default()
        };
        let mut layers = Layers::default();
        assert_eq!(layers.replay_gain(None), ReplayGain::Album);
        layers.given = gain(ReplayGain::Off);
        assert_eq!(layers.replay_gain(None), ReplayGain::Off);
        assert_eq!(layers.replay_gain(Some(&track)), ReplayGain::Track);
        layers.change(gain(ReplayGain::Album));
        assert_eq!(layers.replay_gain(Some(&track)), ReplayGain::Album);
        assert_eq!(layers.own, Choices::default(), "Hub had a say in it");
        layers.give(Choices::default());
        layers.change(gain(ReplayGain::Off));
        assert_eq!(layers.own, gain(ReplayGain::Off));
        layers.give(gain(ReplayGain::Track));
        assert_eq!(layers.replay_gain(None), ReplayGain::Track);
        assert!(layers.gapless(None));
    }
}
