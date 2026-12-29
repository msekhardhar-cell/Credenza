//! `hub-audio` — what Hub makes audible (ADR-0034).
//!
//! An [`Audio`] plays a short sound for each [`Cue`], and music in the background. It belongs
//! to one thread, the one that also reads gamepads, as SDL is behind both; songs are decoded
//! on another. The adapter calls [`Audio::update`] often. The sound device is only open while
//! there is something to hear, and nothing here ever fails for the caller: without a device
//! Hub is just silent, and the log says why.

#![forbid(unsafe_code)]

mod decode;
mod device;
mod music;
mod sound;
mod system;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use hub_traits::Cue;

pub use decode::EXTENSIONS;
use device::{Device, DeviceError, System, Voice};
pub use device::{Speaker, can_be_heard};
use music::Music;
use sound::Sound;
pub use system::{Level, Place, Reach, Source, State, SystemSound};

/// How long nothing is played before the device is closed. Open, it keeps the system busy
/// even in silence.
const CLOSE_AFTER: Duration = Duration::from_secs(10);
/// How long to wait before trying to open the device again when that has failed.
const RETRY_AFTER: Duration = Duration::from_secs(2);
/// The longest that [`Audio::close`] lets a sound go on.
const FINISH_WITHIN: Duration = Duration::from_millis(500);
/// How many seconds of music the device is given in advance, so that music goes on while the
/// thread is busy with something else, such as compiling a theme.
const AHEAD: f32 = 4.0;

/// Everything that Hub plays.
pub struct Audio {
    /// `None` where nothing is to be heard, or nothing can be.
    system: Option<System>,
    output: Option<Output>,
    sounds: BTreeMap<Cue, Sound>,
    /// How loud they are, from 0 to 1.
    sound_gain: f32,
    music: Music,
    /// How loud it is, from 0 to 1.
    music_gain: f32,
    /// When something was played last.
    heard: Instant,
    /// What to play on, unless that is the default device.
    speaker: Option<Speaker>,
    /// When the device could not be opened.
    failed: Option<Instant>,
}

/// The open device, and what it plays.
struct Output {
    device: Device,
    /// For each cue that was played, so that it only cuts itself off.
    cues: BTreeMap<Cue, Voice>,
    music: Option<MusicVoice>,
}

struct MusicVoice {
    voice: Voice,
    /// What is to be played once this is over, as it takes another voice.
    next: Option<Sound>,
}

impl Output {
    fn play(&mut self, cue: Cue, sound: &Sound, gain: f32) -> Result<(), DeviceError> {
        if !self.cues.contains_key(&cue) {
            let voice = self.device.voice(sound.rate, sound.channels)?;
            voice.set_gain(gain);
            self.cues.insert(cue, voice);
        }
        self.cues
            .get(&cue)
            .map_or(Ok(()), |voice| voice.play(sound))
    }

    /// Gives the device more of `music`, as loud as `gain` says.
    fn play_music(&mut self, music: &mut Music, gain: f32) -> Result<(), DeviceError> {
        if let Some(playing) = &self.music {
            playing.voice.set_gain(gain);
        }
        loop {
            let part = match &mut self.music {
                Some(playing) if playing.next.is_some() => {
                    if playing.voice.is_playing() {
                        return Ok(());
                    }
                    playing.next.take()
                }
                Some(playing) if playing.voice.seconds_left() >= AHEAD => return Ok(()),
                _ => music.next(),
            };
            let Some(part) = part else { break };
            match &mut self.music {
                Some(playing) if playing.voice.plays_like(&part) => playing.voice.add(&part)?,
                Some(playing) if playing.voice.is_playing() => {
                    playing.voice.finish()?;
                    playing.next = Some(part);
                }
                _ => {
                    let voice = self.device.voice(part.rate, part.channels)?;
                    voice.set_gain(gain);
                    voice.add(&part)?;
                    self.music = Some(MusicVoice { voice, next: None });
                }
            }
        }
        Ok(())
    }

    fn is_playing(&self) -> bool {
        self.plays_music() || self.cues.values().any(Voice::is_playing)
    }

    fn plays_music(&self) -> bool {
        let music = self.music.as_ref();
        music.is_some_and(|music| music.voice.is_playing())
    }
}

/// How much to scale samples by for a volume in percent. Squared, as loudness is heard: half
/// the volume should seem half as loud.
fn gain(volume: u32) -> f32 {
    (volume.min(100) as f32 / 100.0).powi(2)
}

impl Audio {
    /// Gets ready to play, on the thread this is called on.
    pub fn open() -> Self {
        let mut audio = Self::silent();
        if !can_be_heard() {
            tracing::warn!("SDL was built without a driver for sound devices");
        }
        audio.system = System::start()
            .inspect_err(|error| tracing::warn!(%error, "no audio"))
            .ok();
        audio
    }

    /// Never plays anything.
    pub fn silent() -> Self {
        let now = Instant::now();
        Self {
            system: None,
            speaker: None,
            output: None,
            sounds: Cue::ALL.map(|cue| (cue, sound::built_in(cue))).into(),
            sound_gain: 1.0,
            music: Music::new(now),
            music_gain: 1.0,
            heard: now,
            failed: None,
        }
    }

    /// Makes the sounds and the music as loud as this, in percent.
    pub fn set_volumes(&mut self, sounds: u32, music: u32) {
        self.sound_gain = gain(sounds);
        self.music_gain = gain(music);
        let voices = self.output.iter().flat_map(|output| output.cues.values());
        voices.for_each(|voice| voice.set_gain(self.sound_gain));
    }

    /// Plays on this device from now on, and without one on the default device.
    pub fn set_speaker(&mut self, speaker: Option<Speaker>) {
        if self.speaker != speaker {
            self.speaker = speaker;
            // Another one is opened when there is something to play.
            self.output = None;
            self.failed = None;
        }
    }

    /// Plays the sound for `cue`, unless sounds are turned down to nothing.
    pub fn play(&mut self, cue: Cue, now: Instant) {
        if self.sound_gain == 0.0 {
            return;
        }
        self.open_device(now);
        let (Some(output), Some(sound)) = (&mut self.output, self.sounds.get(&cue)) else {
            return;
        };
        self.heard = now;
        if let Err(error) = output.play(cue, sound, self.sound_gain) {
            tracing::warn!(?cue, %error, "cannot play a sound");
            self.lose_device(now);
        }
    }

    /// Plays `source` in the background from now on: a file over and over, or the songs in a
    /// folder in random order. What was playing fades first, unless it is the same. To be
    /// called as often as is convenient.
    pub fn set_music(&mut self, source: Option<&Path>, now: Instant) {
        // At no volume there is nothing to decode either.
        let source = source.filter(|_| self.music_gain > 0.0 && self.system.is_some());
        self.music.want(source, now);
    }

    /// Goes on with what is playing. To be called many times a second.
    pub fn update(&mut self, now: Instant) {
        let is_heard = self.output.as_ref().is_some_and(Output::plays_music);
        if self.music.update(is_heard, now)
            && let Some(output) = &mut self.output
        {
            output.music = None;
        }
        if self.music.goes_on() {
            self.open_device(now);
        }
        let Some(output) = &mut self.output else {
            return;
        };
        let gain = self.music_gain * self.music.level();
        if let Err(error) = output.play_music(&mut self.music, gain) {
            tracing::warn!(%error, "cannot play music");
            self.lose_device(now);
        } else if output.is_playing() {
            self.heard = now;
        } else if now.saturating_duration_since(self.heard) >= CLOSE_AFTER {
            tracing::debug!("sound device closed");
            self.output = None;
        }
    }

    /// Whether the sound device is in use, even if nothing is playing.
    pub fn has_device(&self) -> bool {
        self.output.is_some()
    }

    /// Lets go of the sound device, once the sound that is playing is over. That takes half a
    /// second at the most.
    pub fn close(mut self) {
        let since = Instant::now();
        let Some(output) = &mut self.output else {
            return;
        };
        output.music = None;
        while output.is_playing() && since.elapsed() < FINISH_WITHIN {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Opens the device if it is not, unless that has just failed.
    fn open_device(&mut self, now: Instant) {
        let waits = |failed| now.saturating_duration_since(failed) < RETRY_AFTER;
        if self.output.is_some() || self.failed.is_some_and(waits) {
            return;
        }
        let Some(system) = &self.system else { return };
        match system.open(self.speaker.as_ref()) {
            Ok(device) => {
                self.failed = None;
                self.heard = now;
                self.output = Some(Output {
                    device,
                    cues: BTreeMap::new(),
                    music: None,
                });
            }
            Err(error) => {
                // Not each time: there may be no device for as long as Hub runs.
                if self.failed.is_none() {
                    tracing::warn!(%error, "no sound device");
                }
                self.failed = Some(now);
            }
        }
    }

    /// Closes a device that does not work, to open another one later.
    fn lose_device(&mut self, now: Instant) {
        self.output = None;
        self.failed = Some(now);
    }
}
