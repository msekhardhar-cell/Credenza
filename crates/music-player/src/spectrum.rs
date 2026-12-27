//! What a sound consists of, as it is to be seen.

use std::sync::Arc;
use std::time::Duration;

use hub_shader::{BANDS, ROWS, WAVE};
use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

/// How many samples are looked at together, up to [`USUAL`] of them in a second.
const WINDOW: usize = 2048;
const USUAL: u32 = 48_000;
/// The lowest and the highest tone, in hertz.
const LOWEST: f32 = 40.0;
const HIGHEST: f32 = 16_000.0;
/// What is as quiet as nothing, and as loud as it gets, in decibels.
const QUIET: f32 = -62.0;
const LOUD: f32 = -12.0;
/// How much weaker music is with each octave. This is made up for.
const SLOPE: f32 = 3.0;
/// How long it takes to follow a sound that comes, and one that goes.
const RISE: f32 = 0.018;
const FALL: f32 = 0.16;
/// How long a peak stays, and how much of all there is it falls in a second after that.
const PEAK_FOR: f32 = 0.35;
const PEAK_FALL: f32 = 0.7;
/// How many moments of the history there are in a second.
const MOMENTS: f32 = 30.0;
/// How many of the lowest bands make the beat.
const BEAT: usize = 10;
/// Below this nothing can be seen.
const NOTHING: f32 = 0.002;

/// Works out what is heard, from one frame to the next.
pub struct Spectrum {
    planner: RealFftPlanner<f32>,
    /// Nothing before the first sound.
    plan: Option<Plan>,
    pub bands: [f32; BANDS],
    pub wave: [f32; WAVE],
    /// The highest each band was lately.
    pub peaks: [f32; BANDS],
    /// How much longer each of them stays.
    stays: [f32; BANDS],
    /// The bands as they were, the latest first.
    pub history: Box<[[f32; BANDS]; ROWS]>,
    /// How many moments were added to it, starting over after [`ROWS`], and how much of the next
    /// is over.
    written: usize,
    part: f32,
}

struct Plan {
    rate: u32,
    transform: Arc<dyn RealToComplex<f32>>,
    /// Makes the ends of the window soft.
    soft: Vec<f32>,
    input: Vec<f32>,
    output: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    /// Where each band is among the results.
    places: [(f32, f32); BANDS],
}

impl Default for Spectrum {
    fn default() -> Self {
        Self {
            planner: RealFftPlanner::new(),
            plan: None,
            bands: [0.0; BANDS],
            wave: [0.0; WAVE],
            peaks: [0.0; BANDS],
            stays: [0.0; BANDS],
            history: Box::new([[0.0; BANDS]; ROWS]),
            written: 0,
            part: 0.0,
        }
    }
}

/// How many samples [`Spectrum::follow`] needs, if there are `rate` in a second.
pub fn window(rate: u32) -> usize {
    WINDOW * rate.div_ceil(USUAL).max(1) as usize
}

impl Spectrum {
    /// Takes in what is heard now, a time of `passed` after the last time. There have to be as
    /// many `samples` as [`window`] says.
    pub fn follow(&mut self, samples: &[f32], rate: u32, passed: Duration) {
        if rate == 0 || samples.len() != window(rate) {
            return;
        }
        if self.plan.as_ref().is_none_or(|plan| plan.rate != rate) {
            self.plan = Some(Plan::new(&mut self.planner, rate));
        }
        let passed = passed.as_secs_f32();
        if let Some(plan) = &mut self.plan {
            let levels = plan.levels(samples);
            for (band, level) in self.bands.iter_mut().zip(levels) {
                let time = if level > *band { RISE } else { FALL };
                *band += (level - *band) * (1.0 - (-passed / time).exp());
            }
        }
        self.follow_wave(samples);
        self.follow_peaks(passed);
        self.remember(passed);
    }

    fn follow_peaks(&mut self, passed: f32) {
        let peaks = self.peaks.iter_mut().zip(&mut self.stays);
        for ((peak, stays), band) in peaks.zip(&self.bands) {
            *stays -= passed;
            if *stays <= 0.0 {
                *peak -= PEAK_FALL * passed;
            }
            if *band >= *peak {
                (*peak, *stays) = (*band, PEAK_FOR);
            }
        }
    }

    /// Adds the bands to the history once for each moment that is over.
    fn remember(&mut self, passed: f32) {
        self.part += passed * MOMENTS;
        while self.part >= 1.0 {
            self.part -= 1.0;
            self.history.copy_within(..ROWS - 1, 1);
            self.history[0] = self.bands;
            self.written = (self.written + 1) % ROWS;
        }
    }

    /// How many moments the history has had, with the part of the next that is over.
    pub fn written(&self) -> f32 {
        self.written as f32 + self.part
    }

    /// The wave begins where it goes up through the middle, so that it stands still.
    fn follow_wave(&mut self, samples: &[f32]) {
        let room = samples.len() - samples.len() / 2;
        let start = (1..room)
            .find(|at| samples[at - 1] <= 0.0 && samples[*at] > 0.0)
            .unwrap_or(0);
        let step = (samples.len() / 2) as f32 / WAVE as f32;
        for (point, value) in self.wave.iter_mut().enumerate() {
            let at = start + (point as f32 * step) as usize;
            // Between the last picture and this one, so that it does not flicker.
            *value += (samples[at].clamp(-1.0, 1.0) - *value) * 0.6;
        }
    }

    /// How strong the lowest tones are.
    pub fn beat(&self) -> f32 {
        self.bands[..BEAT].iter().sum::<f32>() / BEAT as f32
    }

    /// Whether there is nothing to be seen.
    pub fn is_still(&self) -> bool {
        let mut all = self.bands.iter().chain(&self.wave).chain(&self.peaks);
        all.all(|value| value.abs() < NOTHING)
    }
}

impl Plan {
    fn new(planner: &mut RealFftPlanner<f32>, rate: u32) -> Self {
        let length = window(rate);
        let transform = planner.plan_fft_forward(length);
        let turn = std::f32::consts::TAU / length as f32;
        let soft = (0..length).map(|at| 0.5 - 0.5 * (turn * at as f32).cos());
        let highest = HIGHEST.min(rate as f32 * 0.45);
        let edge = |band: usize| {
            let share = band as f32 / BANDS as f32;
            LOWEST * (highest / LOWEST).powf(share) * length as f32 / rate as f32
        };
        Self {
            rate,
            soft: soft.collect(),
            input: transform.make_input_vec(),
            output: transform.make_output_vec(),
            scratch: transform.make_scratch_vec(),
            places: std::array::from_fn(|band| (edge(band), edge(band + 1))),
            transform,
        }
    }

    /// How strong each band is, from 0 to 1.
    fn levels(&mut self, samples: &[f32]) -> [f32; BANDS] {
        let soft = self.soft.iter().zip(samples);
        for (input, (soft, sample)) in self.input.iter_mut().zip(soft) {
            *input = soft * sample;
        }
        let done = self.transform.process_with_scratch(
            &mut self.input,
            &mut self.output,
            &mut self.scratch,
        );
        if let Err(error) = done {
            tracing::error!(%error, "cannot work out the spectrum");
            return [0.0; BANDS];
        }
        let length = self.soft.len() as f32;
        // A tone that is as loud as possible has 1 there.
        let strength = |at: usize| {
            let value = self.output.get(at).map_or(0.0, |value| value.norm());
            value * 4.0 / length
        };
        let between = |at: f32| {
            let (low, part) = (at.floor(), at.fract());
            strength(low as usize) * (1.0 - part) + strength(low as usize + 1) * part
        };
        self.places.map(|(from, to)| {
            let middle = (from * to).sqrt();
            // Low bands are narrower than the results are apart.
            let inside = (from.ceil() as usize..to.ceil() as usize).map(strength);
            let level = inside.fold(between(middle), f32::max);
            let hertz = middle * self.rate as f32 / length;
            let decibels = 20.0 * level.max(1e-6).log10() + SLOPE * (hertz / 1000.0).log2();
            ((decibels - QUIET) / (LOUD - QUIET)).clamp(0.0, 1.0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_millis(16);

    fn tone(hertz: f32, rate: u32) -> Vec<f32> {
        let turn = std::f32::consts::TAU * hertz / rate as f32;
        let samples = 0..window(rate);
        samples.map(|at| (turn * at as f32).sin() * 0.5).collect()
    }

    #[test]
    fn a_tone_is_in_its_band_at_any_rate() {
        for rate in [22_050, 44_100, 48_000, 96_000, 192_000] {
            for hertz in [60.0, 1_000.0, 8_000.0_f32] {
                let mut spectrum = Spectrum::default();
                for _ in 0..10 {
                    spectrum.follow(&tone(hertz, rate), rate, FRAME);
                }
                let highest = HIGHEST.min(rate as f32 * 0.45);
                let share = (hertz / LOWEST).ln() / (highest / LOWEST).ln();
                let expected = (share * BANDS as f32) as usize;
                let strongest = spectrum.bands.iter().copied().fold(0.0, f32::max);
                let of = |band: usize| spectrum.bands[band];
                assert!(strongest > 0.7, "{rate} {hertz}: {strongest}");
                assert!(of(expected) > strongest * 0.95, "{rate} {hertz}");
                let far = (0..BANDS).filter(|band| band.abs_diff(expected) > 16);
                assert!(far.map(of).all(|level| level < 0.2), "{rate} {hertz}");
            }
        }
    }

    #[test]
    fn it_rises_fast_falls_slowly_and_comes_to_rest() {
        let mut spectrum = Spectrum::default();
        let (loud, silence) = (tone(60.0, 48_000), vec![0.0; WINDOW]);
        assert!(spectrum.is_still());
        spectrum.follow(&loud, 48_000, 3 * FRAME);
        let peak = spectrum.beat();
        assert!(peak > 0.3, "{peak}");
        spectrum.follow(&silence, 48_000, 3 * FRAME);
        assert!(spectrum.beat() > peak * 0.6);
        let frames = (0..200).take_while(|_| {
            spectrum.follow(&silence, 48_000, FRAME);
            !spectrum.is_still()
        });
        assert!((10..160).contains(&frames.count()));
    }

    #[test]
    fn peaks_stay_for_a_moment_and_then_fall() {
        let mut spectrum = Spectrum::default();
        let silence = vec![0.0; WINDOW];
        for _ in 0..10 {
            spectrum.follow(&tone(1_000.0, 48_000), 48_000, FRAME);
        }
        let strongest = |values: &[f32]| values.iter().copied().fold(0.0, f32::max);
        let peak = strongest(&spectrum.peaks);
        assert!((peak - strongest(&spectrum.bands)).abs() < 0.001);
        let mut follow = |frames| {
            (0..frames).for_each(|_| spectrum.follow(&silence, 48_000, FRAME));
            (strongest(&spectrum.bands), strongest(&spectrum.peaks))
        };
        let (band, stayed) = follow(15);
        assert!(band < peak * 0.5 && (stayed - peak).abs() < 0.001);
        let (_, fallen) = follow(30);
        assert!((0.1..peak * 0.9).contains(&fallen), "{fallen}");
    }

    #[test]
    fn the_history_goes_by_time_and_not_by_frames() {
        let after = |frames: u32, frame: Duration| {
            let mut spectrum = Spectrum::default();
            let loud = tone(1_000.0, 48_000);
            (0..frames).for_each(|_| spectrum.follow(&loud, 48_000, frame));
            let rows = spectrum.history.iter();
            let rows = rows.take_while(|row| row.iter().any(|band| *band > 0.0));
            (rows.count(), spectrum.written())
        };
        // Half a second, and a little so that rounding does not matter.
        for (frames, millis) in [(51, 10), (17, 30)] {
            let (rows, written) = after(frames, Duration::from_millis(millis));
            assert_eq!(rows, 15);
            assert!((written - 15.3).abs() < 0.01, "{written}");
        }
        assert!(after(3_000, Duration::from_millis(10)).1 < ROWS as f32);
    }

    #[test]
    fn the_wave_of_a_tone_stands_still() {
        let mut spectrum = Spectrum::default();
        let samples = tone(200.0, 48_000);
        for _ in 0..20 {
            spectrum.follow(&samples, 48_000, FRAME);
        }
        let before = spectrum.wave;
        // Seen a little later.
        let turn = std::f32::consts::TAU * 200.0 / 48_000.0;
        let later: Vec<_> = (0..WINDOW)
            .map(|at| (turn * (at + 77) as f32).sin() * 0.5)
            .collect();
        for _ in 0..20 {
            spectrum.follow(&later, 48_000, FRAME);
        }
        let mut both = before.iter().zip(&spectrum.wave);
        assert!(both.all(|(one, other)| (one - other).abs() < 0.03));
    }
}
