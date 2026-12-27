//! What tests need: a folder of their own, and something to play.

use std::f64::consts::TAU;
use std::path::{Path, PathBuf};

/// A folder that is gone when this is.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("music-player-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Writes a file, and the folders it is in.
    pub fn write(&self, name: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Samples in a second of a [`tone`].
pub const RATE: u32 = 44_100;

/// A tone in one channel, from the sample `from` to `to`, as a WAV file.
pub fn tone(from: u32, to: u32) -> Vec<u8> {
    let samples = (from..to).map(|at| (sample(at) * 32_767.0) as i16);
    wave(&samples.collect::<Vec<_>>())
}

/// These samples in one channel, as a WAV file.
pub fn wave(samples: &[i16]) -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    let data = samples.len() as u32 * 2;
    bytes.extend((36 + data).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 2).to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data");
    bytes.extend(data.to_le_bytes());
    bytes.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    bytes
}

/// The sample of a [`tone`] at this place.
pub fn sample(at: u32) -> f64 {
    (TAU * 440.0 * f64::from(at) / f64::from(RATE)).sin() * 0.5
}
