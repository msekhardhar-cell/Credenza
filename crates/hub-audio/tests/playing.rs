//! What comes out of SDL, which writes it to a file here instead of playing it.
//!
//! One test, as SDL is for one thread of a process at a time.

use std::path::Path;
use std::time::{Duration, Instant};

use hub_audio::Audio;
use hub_traits::Cue;

/// Lets `audio` play in real time.
fn listen(audio: &mut Audio, seconds: f32) {
    let until = Instant::now() + Duration::from_secs_f32(seconds);
    while Instant::now() < until {
        audio.update(Instant::now());
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// What was written to `file`, of the left and the right in turn.
fn samples(file: &Path) -> Vec<f32> {
    let bytes = std::fs::read(file).unwrap_or_default();
    let (samples, _) = bytes.as_chunks::<4>();
    { samples.iter() }
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect()
}

/// How loud each tenth of a second is that was written to `file`.
fn heard(file: &Path) -> Vec<f32> {
    let loudest = |part: &[f32]| part.iter().fold(0.0_f32, |max, s| max.max(s.abs()));
    samples(file).chunks(48_000 * 2 / 10).map(loudest).collect()
}

#[test]
fn sounds_and_music_are_played_and_the_device_is_let_go_of() {
    let file = std::env::temp_dir().join(format!("hub-audio-{}", std::process::id()));
    sdl3::hint::set("SDL_AUDIO_DRIVER", "disk");
    sdl3::hint::set("SDL_AUDIO_DISK_OUTPUT_FILE", &file.to_string_lossy());
    let mut audio = Audio::open();
    assert!(!audio.has_device(), "nothing is playing yet");

    audio.play(Cue::Move, Instant::now());
    assert!(audio.has_device());
    listen(&mut audio, 0.4);
    let levels = heard(&file);
    assert!(levels.iter().any(|level| *level > 0.2), "{levels:?}");
    assert_eq!(levels.last(), Some(&0.0), "it ends: {levels:?}");

    // Holding a key plays the sound over and over, never several times at once.
    for _ in 0..20 {
        audio.play(Cue::Move, Instant::now());
        listen(&mut audio, 0.01);
    }
    let levels = heard(&file);
    assert!(levels.iter().all(|level| *level < 0.35), "{levels:?}");

    // Half the volume is a quarter of the samples.
    audio.set_volumes(50, 100);
    listen(&mut audio, 0.3);
    // With the tenth that is being written.
    let before = heard(&file).len() - 1;
    audio.play(Cue::Move, Instant::now());
    listen(&mut audio, 0.3);
    let levels = heard(&file).split_off(before);
    let loudest = levels.iter().copied().fold(0.0, f32::max);
    assert!((0.04..0.09).contains(&loudest), "{levels:?}");

    audio.update(Instant::now() + Duration::from_secs(9));
    assert!(audio.has_device());
    audio.update(Instant::now() + Duration::from_secs(20));
    assert!(!audio.has_device(), "after a while of silence");
    audio.set_volumes(0, 100);
    audio.play(Cue::Open, Instant::now());
    assert!(!audio.has_device(), "for nothing to be heard");
    audio.set_volumes(50, 100);
    audio.play(Cue::Open, Instant::now());
    assert!(audio.has_device(), "opened again");
    listen(&mut audio, 0.4);

    // Half a second that is repeated without a gap, once it has faded in.
    let (low, high) = (
        file.with_extension("low.wav"),
        file.with_extension("high.wav"),
    );
    std::fs::write(&low, tone(400, 44_100, 2)).unwrap();
    std::fs::write(&high, tone(1_000, 8_000, 1)).unwrap();
    let before = heard(&file).len();
    audio.set_music(Some(&low), Instant::now());
    listen(&mut audio, 2.5);
    let levels = heard(&file).split_off(before);
    assert!(
        levels[3] < 0.05 && levels[7] < 0.4,
        "not at once: {levels:?}"
    );
    let steady = &levels[14..levels.len() - 1];
    assert!(steady.iter().all(|level| *level > 0.45), "{levels:?}");
    assert_eq!(pitch(&file), 400);

    // The other takes its place, though it has another rate, and then nothing does.
    audio.set_music(Some(&high), Instant::now());
    listen(&mut audio, 2.5);
    assert_eq!(pitch(&file), 1_000);
    audio.set_music(None, Instant::now());
    listen(&mut audio, 1.6);
    assert_eq!(heard(&file).last(), Some(&0.0));

    audio.set_music(Some(&low), Instant::now());
    listen(&mut audio, 1.0);
    let since = Instant::now();
    audio.close();
    assert!(
        since.elapsed() < Duration::from_millis(200),
        "no wait for music"
    );
    for file in [&file, &low, &high] {
        let _ = std::fs::remove_file(file);
    }
}

/// A WAV file with half a second of a tone.
fn tone(frequency: u32, rate: u32, channels: u16) -> Vec<u8> {
    let samples = (0..rate / 2).flat_map(|at| {
        let phase = std::f32::consts::TAU * (at * frequency) as f32 / rate as f32;
        vec![(phase.sin() * 16_000.0) as i16; channels.into()]
    });
    let samples: Vec<u8> = samples.flat_map(i16::to_le_bytes).collect();
    let block = channels * 2;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + samples.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    wav.extend(channels.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * u32::from(block)).to_le_bytes());
    wav.extend(block.to_le_bytes());
    wav.extend(b"\x10\0data");
    wav.extend((samples.len() as u32).to_le_bytes());
    wav.extend(samples);
    wav
}

/// The frequency of the last half second in `file`, to the next hundred.
fn pitch(file: &Path) -> usize {
    let left: Vec<_> = samples(file).into_iter().step_by(2).collect();
    let last = &left[left.len() - 24_000..];
    let rises = last.windows(2).filter(|two| two[0] < 0.0 && two[1] >= 0.0);
    (rises.count() * 2 + 50) / 100 * 100
}

/// Otherwise Hub would be silent, though it builds.
#[test]
fn sdl_has_a_driver_for_real_devices() {
    assert!(
        hub_audio::can_be_heard(),
        "install the headers of ALSA, PulseAudio or PipeWire, and build sdl3-sys again"
    );
}
