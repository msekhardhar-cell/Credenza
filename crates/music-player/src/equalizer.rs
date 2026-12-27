//! How loud parts of the sound are compared to the others (ADR-0058).

use serde::{Deserialize, Serialize};

/// For each part of the sound, from about 30, 60, 120, 240, 470, 950, 1900, 3800, 7500 and
/// 15 000 Hz on, how much louder it is made, in decibels.
pub type Bands = [f64; 10];

/// A choice of bands.
#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Equalizer {
    #[default]
    Off,
    Bass,
    Treble,
    Vocal,
    Rock,
    Pop,
    Jazz,
    Classical,
    Electronic,
}

impl Equalizer {
    pub const ALL: [Self; 9] = [
        Self::Off,
        Self::Bass,
        Self::Treble,
        Self::Vocal,
        Self::Rock,
        Self::Pop,
        Self::Jazz,
        Self::Classical,
        Self::Electronic,
    ];

    /// What it does. Nothing is made louder, as what is as loud as can be would be distorted:
    /// the rest is made quieter instead. Bands reach into each other, so these are not what
    /// comes out: they were fitted to it by measuring.
    pub fn bands(self) -> Bands {
        match self {
            Self::Off => [0.0; 10],
            Self::Bass => [-0.5, 0.0, -0.5, -2.5, -4.0, -5.0, -5.0, -4.5, -5.0, -12.0],
            Self::Treble => [-7.0, -8.0, -4.5, -5.0, -5.0, -4.0, -2.5, -0.5, 0.0, 0.0],
            Self::Vocal => [-9.5, -10.5, -3.5, -2.5, -0.5, 0.0, 0.0, 0.0, -2.0, -11.0],
            Self::Rock => [-0.5, 0.0, -0.5, -2.5, -4.0, -4.5, -2.5, -0.5, 0.0, 0.0],
            Self::Pop => [-5.0, -5.0, 0.0, 0.0, 0.0, -0.5, -2.5, -2.5, -2.5, -4.5],
            Self::Jazz => [0.0, -0.5, -2.5, -2.0, -4.5, -4.0, -3.5, -2.5, -0.5, 0.0],
            Self::Classical => [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.5, -2.0, -3.0, -11.0],
            Self::Electronic => [0.0, -0.5, -3.5, -4.0, -5.0, -2.5, -3.0, -4.0, -0.5, 0.0],
        }
    }
}
