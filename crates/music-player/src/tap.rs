//! Keeps the last seconds of what is played, to see what can be heard right now.
//!
//! What is decoded is up to a second ahead of what comes out of the speakers. So each sample
//! is kept with the time it is due, and is looked up by the time it is.

use std::collections::VecDeque;
use std::time::Duration;

/// How much is kept. More than it can be ahead.
const KEPT: Duration = Duration::from_secs(4);
/// From how much on something missing is a break, and not only the rounding of times.
const BREAK: Duration = Duration::from_millis(10);

/// Samples of one channel, and when they are due.
#[derive(Default)]
pub struct Tap {
    samples: VecDeque<f32>,
    /// How many there are in a second.
    rate: u32,
    /// When the last one is over.
    end: Duration,
}

impl Tap {
    /// Takes in what is due at `start`: samples of all `channels` by turns.
    pub fn push(&mut self, start: Duration, samples: &[f32], channels: usize, rate: u32) {
        if channels == 0 || rate == 0 {
            return;
        }
        if rate != self.rate || start.abs_diff(self.end) > BREAK {
            self.samples.clear();
            self.rate = rate;
        }
        let frames = samples.chunks_exact(channels);
        let length = Duration::from_secs_f64(frames.len() as f64 / f64::from(rate));
        let share = 1.0 / channels as f32;
        let mixed = frames.map(|frame| frame.iter().sum::<f32>() * share);
        self.samples.extend(mixed);
        self.end = start + length;
        let kept = (KEPT.as_secs_f64() * f64::from(rate)) as usize;
        let old = self.samples.len().saturating_sub(kept);
        self.samples.drain(..old);
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Fills `heard` with the samples up to the time `now`. What is not there is silent.
    pub fn read(&self, now: Duration, heard: &mut [f32]) {
        heard.fill(0.0);
        let behind = self.end.checked_sub(now);
        let behind = behind.map(|behind| (behind.as_secs_f64() * f64::from(self.rate)) as usize);
        // It is over, or not there yet.
        let to = behind.and_then(|behind| self.samples.len().checked_sub(behind));
        let Some(to) = to else { return };
        let count = to.min(heard.len());
        let start = heard.len() - count;
        let samples = self.samples.range(to - count..to);
        for (heard, sample) in heard[start..].iter_mut().zip(samples) {
            *heard = *sample;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(tap: &Tap, millis: u64) -> [f32; 3] {
        let mut heard = [9.0; 3];
        tap.read(Duration::from_millis(millis), &mut heard);
        heard
    }

    #[test]
    fn samples_are_found_by_their_time() {
        let mut tap = Tap::default();
        let at = Duration::from_millis;
        // Two channels, and a sample each millisecond.
        tap.push(at(100), &[1.0, 3.0, 2.0, 4.0, 3.0, 5.0, 4.0, 6.0], 2, 1000);
        tap.push(at(104), &[6.0, 6.0], 2, 1000);
        assert_eq!(heard(&tap, 105), [4.0, 5.0, 6.0]);
        assert_eq!(heard(&tap, 103), [2.0, 3.0, 4.0]);
        assert_eq!(heard(&tap, 101), [0.0, 0.0, 2.0]);
        assert_eq!(heard(&tap, 50), [0.0; 3]);
        assert_eq!(heard(&tap, 106), [0.0; 3]);
    }

    #[test]
    fn a_jump_begins_anew_and_a_join_goes_on() {
        let mut tap = Tap::default();
        tap.push(Duration::from_secs(1), &[1.0; 100], 1, 1000);
        // As where one track follows another.
        tap.push(Duration::from_millis(1097), &[2.0; 100], 1, 1000);
        assert_eq!(heard(&tap, 1098), [1.0, 1.0, 2.0]);
        tap.push(Duration::ZERO, &[3.0; 2], 1, 1000);
        assert_eq!(heard(&tap, 2), [0.0, 3.0, 3.0]);
        for second in 0..9 {
            tap.push(Duration::from_secs(second), &[0.5; 1000], 1, 1000);
        }
        assert_eq!(tap.samples.len(), 4000);
    }
}
