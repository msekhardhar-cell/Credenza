//! The sound device, through SDL. Nothing else in Hub plays anything.

use std::time::Instant;

use sdl3::AudioSubsystem;
use sdl3::audio::{AudioDevice, AudioFormat, AudioSpec, AudioStreamOwner};
use thiserror::Error;

use crate::sound::Sound;

/// What to call Hub where the system lists what is playing.
const NAME: &str = "Credenza";

/// How many samples per channel the device takes at once, which is half of what SDL would ask
/// for. A key is heard twice as soon, and closing the device, for which SDL waits until two
/// such buffers are played, holds the interface up for 25 ms instead of 50 ms.
const BUFFER: &str = "512";

/// Drivers of SDL that no one can hear.
const SILENT_DRIVERS: [&str; 2] = ["dummy", "disk"];

/// What SDL takes for the default device with ALSA, whenever it opens that.
const ALSA_DEFAULT: &str = "SDL_AUDIO_ALSA_DEFAULT_PLAYBACK_DEVICE";

/// A device to play on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Speaker {
    /// What the system calls it for people.
    pub name: String,
    /// What PipeWire calls it, if that knows it.
    pub node: Option<String>,
}

impl Speaker {
    /// What it is for ALSA, through which PipeWire is reached where SDL was built without it.
    fn in_alsa(&self) -> Option<String> {
        let node = self.node.as_ref()?;
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "._-:".contains(c);
        // Anything else could mean something in there.
        let is_plain = !node.is_empty() && node.chars().all(is_plain);
        is_plain.then(|| format!("pipewire:NODE={node}"))
    }
}

/// Why nothing can be played.
#[derive(Debug, Error)]
#[error("SDL: {0}")]
pub(crate) struct DeviceError(String);

fn failed(error: impl std::fmt::Display) -> DeviceError {
    DeviceError(error.to_string())
}

/// Whether SDL was built with a driver for real devices. On Linux it silently is not when
/// the headers of ALSA, PulseAudio and PipeWire are all missing.
pub fn can_be_heard() -> bool {
    sdl3::audio::drivers().any(|driver| !SILENT_DRIVERS.contains(&driver))
}

/// SDL's audio, without a device yet. On the thread that also has its gamepads.
pub(crate) struct System(AudioSubsystem);

impl System {
    pub(crate) fn start() -> Result<Self, DeviceError> {
        let started = Instant::now();
        // As for gamepads: Ctrl-C is for Hub.
        sdl3::hint::set("SDL_NO_SIGNAL_HANDLERS", "1");
        sdl3::hint::set("SDL_APP_NAME", NAME);
        sdl3::hint::set("SDL_AUDIO_DEVICE_STREAM_NAME", NAME);
        sdl3::hint::set("SDL_AUDIO_DEVICE_SAMPLE_FRAMES", BUFFER);
        let audio = sdl3::init().and_then(|sdl| sdl.audio()).map_err(failed)?;
        let driver = audio.current_audio_driver();
        tracing::info!(driver, elapsed = ?started.elapsed(), "audio ready");
        Ok(Self(audio))
    }

    /// Opens the device that is `chosen`. Without one, or if it is not there, that is the default
    /// device, which follows what the user makes the default meanwhile.
    pub(crate) fn open(&self, chosen: Option<&Speaker>) -> Result<Device, DeviceError> {
        let started = Instant::now();
        let spec = spec(48_000, 2);
        let there = chosen.and_then(|chosen| {
            let devices = self.0.audio_playback_device_ids().unwrap_or_default();
            let mut devices = devices.into_iter();
            devices.find(|device| device.name().is_ok_and(|name| name == chosen.name))
        });
        let open = || AudioDevice::open_playback(&self.0, there.as_ref(), &spec);
        // With ALSA it has other names for the devices, but can be told what the default one is.
        let is_alsa = there.is_none() && self.0.current_audio_driver() == "alsa";
        let device = match chosen.and_then(Speaker::in_alsa).filter(|_| is_alsa) {
            Some(name) => {
                sdl3::hint::set(ALSA_DEFAULT, &name);
                let device = open();
                sdl3::hint::set(ALSA_DEFAULT, "default");
                device.or_else(|_| open())
            }
            None => open(),
        };
        let device = device.map_err(failed)?;
        tracing::debug!(elapsed = ?started.elapsed(), "sound device open");
        Ok(Device {
            device,
            audio: self.0.clone(),
        })
    }
}

/// An open device, which plays all its [`Voice`]s at once. It is closed when dropped.
pub(crate) struct Device {
    device: AudioDevice,
    audio: AudioSubsystem,
}

impl Device {
    /// A voice for sounds with so many samples a second in so many channels.
    pub(crate) fn voice(&self, rate: i32, channels: i32) -> Result<Voice, DeviceError> {
        let stream = self.audio.new_playback_stream(&spec(rate, channels), None);
        let stream = stream.map_err(failed)?;
        self.device.bind_stream(&stream).map_err(failed)?;
        Ok(Voice {
            stream,
            rate,
            channels,
        })
    }
}

fn spec(rate: i32, channels: i32) -> AudioSpec {
    let format = AudioFormat::f32_sys();
    AudioSpec::new(Some(rate), Some(channels), Some(format))
}

/// One of the things a device plays.
pub(crate) struct Voice {
    stream: AudioStreamOwner,
    rate: i32,
    channels: i32,
}

impl Voice {
    /// Plays `sound` from its start, instead of what is left of the one before.
    pub(crate) fn play(&self, sound: &Sound) -> Result<(), DeviceError> {
        self.stream.clear().map_err(failed)?;
        self.add(sound)?;
        self.finish()
    }

    /// Plays `sound` after what there is.
    pub(crate) fn add(&self, sound: &Sound) -> Result<(), DeviceError> {
        self.stream.put_data_f32(&sound.samples).map_err(failed)
    }

    /// Plays what there is to its end. Until then SDL keeps the last samples back, for
    /// resampling them with the next ones.
    pub(crate) fn finish(&self) -> Result<(), DeviceError> {
        self.stream.flush().map_err(failed)
    }

    /// How loud it is, from 0 to 1.
    pub(crate) fn set_gain(&self, gain: f32) {
        if let Err(error) = self.stream.set_gain(gain) {
            tracing::warn!(%error, "cannot change how loud something is");
        }
    }

    /// Whether there is something left to play.
    pub(crate) fn is_playing(&self) -> bool {
        self.seconds_left() > 0.0
    }

    /// How long it goes on without anything new.
    pub(crate) fn seconds_left(&self) -> f32 {
        let bytes = self.rate * self.channels * size_of::<f32>() as i32;
        self.stream.queued_bytes().unwrap_or(0) as f32 / bytes as f32
    }

    /// Whether it is for the rate and channels of `sound`.
    pub(crate) fn plays_like(&self, sound: &Sound) -> bool {
        (self.rate, self.channels) == (sound.rate, sound.channels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_is_named_to_alsa_only_if_nothing_in_it_has_a_meaning() {
        let named = |node: &str| {
            let node = Some(node.into());
            let name = String::new();
            Speaker { name, node }.in_alsa()
        };
        let usual = named("alsa_output.pci-0000_00_1f.3.analog-stereo");
        let expected = "pipewire:NODE=alsa_output.pci-0000_00_1f.3.analog-stereo";
        assert_eq!(usual.as_deref(), Some(expected));
        assert_eq!(named("a,SERVER=b"), None);
        assert_eq!(named(""), None);
    }
}
