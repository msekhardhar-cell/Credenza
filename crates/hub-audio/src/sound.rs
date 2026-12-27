//! Sounds that are short enough to be kept in memory.

use std::f32::consts::TAU;

use hub_traits::Cue;

/// How many samples a second the sounds that are made here have.
const RATE: i32 = 48_000;
/// How long a note takes to reach its loudest, which is what makes it a knock or a tone.
const ATTACK: f32 = 0.003;
/// How much of the end of a sound is faded, so that it does not click.
const RELEASE: f32 = 0.01;

/// A sound, as interleaved samples from -1 to 1.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Sound {
    pub(crate) samples: Vec<f32>,
    /// Samples per second and channel.
    pub(crate) rate: i32,
    pub(crate) channels: i32,
}

impl Sound {
    /// Whether it has the same rate and channels as `other`.
    pub(crate) fn is_like(&self, other: &Self) -> bool {
        (self.rate, self.channels) == (other.rate, other.channels)
    }

    /// How long it is.
    pub(crate) fn seconds(&self) -> f32 {
        self.samples.len() as f32 / (self.rate * self.channels) as f32
    }
}

/// A note of a sound: a soft tone that fades like that of something struck.
#[derive(Clone, Copy)]
struct Note {
    /// When it begins, in seconds.
    at: f32,
    frequency: f32,
    level: f32,
    /// How long it takes to fade to about a third.
    fade: f32,
}

const fn note(at: f32, frequency: f32, level: f32, fade: f32) -> Note {
    Note {
        at,
        frequency,
        level,
        fade,
    }
}

const C5: f32 = 523.25;
const E5: f32 = 659.26;
const G5: f32 = 783.99;
const C6: f32 = 1046.5;
const E6: f32 = 1318.51;
const G6: f32 = 1567.98;

/// The sound of `cue` where there is no other. All are of one chord, so that any two of them
/// go together, and the more often one is heard, the shorter and softer it is.
pub(crate) fn built_in(cue: Cue) -> Sound {
    match cue {
        Cue::Move => ring(0.05, &[note(0.0, G5, 0.3, 0.012)]),
        Cue::Tab => ring(
            0.09,
            &[note(0.0, C5, 0.35, 0.02), note(0.03, G5, 0.3, 0.02)],
        ),
        Cue::Back => ring(
            0.14,
            &[note(0.0, G5, 0.4, 0.03), note(0.05, C5, 0.4, 0.035)],
        ),
        Cue::Open => ring(0.16, &[note(0.0, C5, 0.4, 0.03), note(0.05, G5, 0.4, 0.04)]),
        Cue::Favorite => ring(0.4, &[note(0.0, E6, 0.35, 0.06), note(0.07, G6, 0.35, 0.1)]),
        Cue::Launch => ring(
            0.7,
            &[
                note(0.0, C5, 0.3, 0.15),
                note(0.07, E5, 0.3, 0.15),
                note(0.14, G5, 0.3, 0.16),
                note(0.21, C6, 0.35, 0.18),
            ],
        ),
        Cue::Picture => ring(
            0.12,
            &[note(0.0, G6, 0.35, 0.015), note(0.05, C6, 0.4, 0.025)],
        ),
        Cue::Recording => ring(0.24, &[note(0.0, C5, 0.4, 0.05), note(0.1, C6, 0.4, 0.05)]),
        Cue::Saved => ring(0.3, &[note(0.0, C6, 0.4, 0.05), note(0.1, C5, 0.4, 0.07)]),
    }
}

/// Plays `notes` together for so many `seconds`.
fn ring(seconds: f32, notes: &[Note]) -> Sound {
    let frames = (RATE as f32 * seconds) as usize;
    let sample = |frame: usize| {
        let time = frame as f32 / RATE as f32;
        let notes = notes.iter().map(|note| {
            let since = time - note.at;
            if since <= 0.0 {
                return 0.0;
            }
            // A little of the octave above, which goes sooner, for some warmth.
            let tone =
                |frequency: f32, fade: f32| (TAU * frequency * since).sin() * (-since / fade).exp();
            let attack = (since / ATTACK).min(1.0);
            let tones =
                tone(note.frequency, note.fade) + 0.2 * tone(note.frequency * 2.0, note.fade / 2.0);
            tones * attack * note.level
        });
        notes.sum::<f32>() * ((seconds - time) / RELEASE).min(1.0)
    };
    Sound {
        samples: (0..frames).map(sample).collect(),
        rate: RATE,
        channels: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cue_has_a_clean_sound_of_its_own() {
        let sounds = Cue::ALL.map(built_in);
        for (index, sound) in sounds.iter().enumerate() {
            let loudest = { sound.samples.iter() }.fold(0.0_f32, |max, s| max.max(s.abs()));
            assert!((0.15..0.8).contains(&loudest), "{index}: {loudest}");
            let steps = sound
                .samples
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).abs());
            assert!(steps.fold(0.0, f32::max) < 0.15, "{index} clicks");
            assert_eq!(sound.samples[0], 0.0);
            assert!(sound.samples.last().unwrap().abs() < 0.001);
            assert!(!sounds[..index].contains(sound));
        }
    }
}
