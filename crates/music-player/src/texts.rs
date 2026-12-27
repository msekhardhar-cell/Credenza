//! Every text of the interface.

use std::time::Duration;

/// The player itself, to whatever controls music on a desktop.
pub const NAME: &str = "Music Player";

pub const FAVORITE: &str = "Favorite";
pub const VISUAL: &str = "Visual";
pub const BARS: &str = "Bars";
pub const RING: &str = "Ring";
pub const WAVE: &str = "Wave";
pub const FLOW: &str = "Flow";
pub const WARP: &str = "Warp";
pub const ANALYZER: &str = "Analyzer";
pub const MIRROR: &str = "Mirror";
pub const TUNNEL: &str = "Tunnel";
pub const STARS: &str = "Stars";
pub const FIRE: &str = "Fire";
pub const RIDGES: &str = "Ridges";
pub const SPECTROGRAM: &str = "Spectrogram";
pub const CHANGE_VISUAL: &str = "Change visual";
pub const EACH_TRACK: &str = "Each track";
pub const COVER: &str = "Cover";
pub const LYRICS: &str = "Lyrics";
pub const SHUFFLE: &str = "Shuffle";
pub const REPEAT: &str = "Repeat";
pub const REPEAT_ALL: &str = "All";
pub const REPEAT_ONE: &str = "One track";
pub const VOLUME: &str = "Volume";
pub const EQUALIZER: &str = "Equalizer";
pub const BASS: &str = "Bass";
pub const TREBLE: &str = "Treble";
pub const VOCAL: &str = "Vocal";
pub const ROCK: &str = "Rock";
pub const POP: &str = "Pop";
pub const JAZZ: &str = "Jazz";
pub const CLASSICAL: &str = "Classical";
pub const ELECTRONIC: &str = "Electronic";
pub const REPLAY_GAIN: &str = "ReplayGain";
pub const BY_TRACK: &str = "Track";
pub const BY_ALBUM: &str = "Album";
pub const GAPLESS: &str = "Gapless";
pub const SLEEP: &str = "Sleep timer";
pub const END_OF_TRACK: &str = "End of track";
pub const ON: &str = "On";
pub const OFF: &str = "Off";

/// In place of music.
pub const NOTHING_TO_PLAY: &str = "There is nothing to play";

/// In place of a track that cannot be played.
pub fn cannot_play(name: &str) -> String {
    format!("{name} cannot be played")
}

/// Which track of the queue is playing.
pub fn place(track: usize, count: usize) -> String {
    format!("{track} of {count}")
}

pub fn percent(value: u32) -> String {
    format!("{value}%")
}

pub fn minutes(count: u32) -> String {
    format!("{count} min")
}

/// A time in a track.
pub fn time(time: Duration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// How much is left of a track of this `length`, as over a video.
pub fn time_left(position: Duration, length: Duration) -> String {
    // In whole seconds, so that it changes together with the position.
    let left = length.as_secs().saturating_sub(position.as_secs());
    format!("-{}", time(Duration::from_secs(left)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_have_hours_only_where_there_are_any() {
        let written = [5, 65, 3_661].map(|seconds| time(Duration::from_secs(seconds)));
        assert_eq!(written, ["0:05", "1:05", "1:01:01"]);
    }

    #[test]
    fn what_is_left_changes_together_with_the_position() {
        let left = |position, length| {
            time_left(
                Duration::from_millis(position),
                Duration::from_millis(length),
            )
        };
        assert_eq!(left(0, 156_700), "-2:36");
        assert_eq!(left(11_999, 156_700), "-2:25");
        assert_eq!(left(12_000, 156_700), "-2:24");
        assert_eq!(left(60_000, 3_721_000), "-1:01:01");
        assert_eq!(left(157_000, 156_700), "-0:00");
    }
}
