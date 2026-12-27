//! Reading sound files.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;
use thiserror::Error;

use crate::sound::Sound;

/// How the names of files end that can be played.
pub const EXTENSIONS: &[&str] = &["mp3", "flac", "ogg", "oga", "m4a", "wav"];

/// The rates and channels that SDL can play.
const RATES: std::ops::RangeInclusive<u32> = 4_000..=384_000;
const CHANNELS: std::ops::RangeInclusive<usize> = 1..=8;

/// Why a file cannot be played.
#[derive(Debug, Error)]
pub enum DecodeError {
    /// It cannot be read at all.
    #[error(transparent)]
    Unreadable(#[from] std::io::Error),
    /// It is not of a known kind, or damaged.
    #[error(transparent)]
    Undecodable(#[from] Error),
    /// It has no sound, or in a way that no device plays.
    #[error("there is nothing in it to play")]
    Nothing,
}

/// Whether the name of `path` is that of a file that can be played.
pub(crate) fn is_playable(path: &Path) -> bool {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    EXTENSIONS.contains(&&*extension.to_lowercase())
}

/// A sound file that is being read.
pub(crate) struct Decoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
}

impl Decoder {
    pub(crate) fn open(path: &Path) -> Result<Self, DecodeError> {
        let source = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
            hint.with_extension(extension);
        }
        let probe = symphonia::default::get_probe();
        let format = probe.probe(&hint, source, Default::default(), Default::default())?;
        let track = format.default_track(TrackType::Audio);
        let track = track.ok_or(DecodeError::Nothing)?;
        let codec = track.codec_params.as_ref().and_then(|codec| codec.audio());
        let codec = codec.ok_or(DecodeError::Nothing)?;
        let codecs = symphonia::default::get_codecs();
        Ok(Self {
            decoder: codecs.make_audio_decoder(codec, &AudioDecoderOptions::default())?,
            track: track.id,
            format,
        })
    }

    /// The next part of it, or `None` at its end. What is damaged is left out.
    pub(crate) fn next(&mut self) -> Result<Option<Sound>, DecodeError> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                // The latter is another song in the same file, which is as good as the end.
                Ok(None) | Err(Error::ResetRequired) => return Ok(None),
                Err(error) => return Err(error.into()),
            };
            if packet.track_id != self.track {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                Err(Error::DecodeError(_) | Error::IoError(_)) => continue,
                Err(error) => return Err(error.into()),
            };
            let (rate, channels) = (decoded.spec().rate(), decoded.spec().channels().count());
            if !RATES.contains(&rate) || !CHANNELS.contains(&channels) {
                return Err(DecodeError::Nothing);
            }
            let mut samples = Vec::new();
            decoded.copy_to_vec_interleaved(&mut samples);
            if !samples.is_empty() {
                return Ok(Some(Sound {
                    samples,
                    rate: rate as i32,
                    channels: channels as i32,
                }));
            }
        }
    }
}
