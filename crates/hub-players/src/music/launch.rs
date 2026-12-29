//! The command line of the music-player, and what it is told to play.

use std::path::Path;

use hub_core::{ItemDetails, LibraryItem, Mode, MusicSettings, Output, ReplayGain};
use hub_pipe::music::{self, Opening, Track};
use hub_traits::LaunchPlan;

/// What it takes to play something.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Listening {
    /// How to start the player, unless there is one.
    pub plan: LaunchPlan,
    /// What it is told then.
    pub opening: Opening,
}

fn gain(gain: ReplayGain) -> music::ReplayGain {
    match gain {
        ReplayGain::Off => music::ReplayGain::Off,
        ReplayGain::Track => music::ReplayGain::Track,
        ReplayGain::Album => music::ReplayGain::Album,
    }
}

/// What the player is told about `item`: what is known about it, and what is set for it.
pub fn track(item: &LibraryItem, settings: &MusicSettings) -> Track {
    let (artist, album) = match &item.details {
        ItemDetails::Music { artist, album, .. } => (artist.clone(), album.clone()),
        _ => (None, None),
    };
    Track {
        path: item.source.clone(),
        title: item.title.clone(),
        artist: artist.unwrap_or_default(),
        album: album.unwrap_or_default(),
        // It is no reason to leave out the track.
        cover: item.metadata.cover.clone().filter(|path| can_be_said(path)),
        volume: settings.volume,
        unshuffled: settings.unshuffled.unwrap_or(false),
        resume: settings.resume.unwrap_or(false),
        gapless: settings.gapless,
        replay_gain: settings.replay_gain.map(gain),
    }
}

/// Whether `path` is text, as what is said has to be.
pub(super) fn can_be_said(path: &Path) -> bool {
    path.to_str().is_some()
}

/// What the player is told of `output`: what the system calls it, if that is known.
pub fn device(output: &Output) -> String {
    let Output { name, node, .. } = output;
    node.as_ref().unwrap_or(name).clone()
}

/// To play the `tracks` from the one at the place `start` on, on the device `output`, with what
/// is set for `all`. Those whose names are not text are left out.
pub fn opening(
    tracks: Vec<Track>,
    start: usize,
    (all, output): (&MusicSettings, Option<&Output>),
) -> Opening {
    let before = tracks.iter().take(start);
    let start = before.filter(|track| can_be_said(&track.path)).count();
    let tracks = tracks.into_iter();
    Opening {
        tracks: tracks.filter(|track| can_be_said(&track.path)).collect(),
        start,
        replay_gain: all.replay_gain.map(gain),
        gapless: all.gapless,
        device: output.map(device),
        decorated: all.mode == Some(Mode::Decorated),
    }
}

/// Has `program`, a music-player, wait for what it is told. `gamepad_mappings` say where the
/// buttons of gamepads are, as SDL writes it.
pub fn launch_plan(program: &Path, gamepad_mappings: &[String]) -> LaunchPlan {
    let mappings = gamepad_mappings.iter();
    LaunchPlan::new(program)
        .arg("--stdio")
        .args(mappings.flat_map(|mapping| ["--gamepad-mapping", mapping]))
        .piped(hub_pipe::quit())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;

    use super::*;

    fn at(path: impl Into<PathBuf>) -> Track {
        Track {
            path: path.into(),
            ..Track::default()
        }
    }

    #[test]
    fn it_waits_for_what_it_is_told() {
        let plan = launch_plan(Path::new("/bin/m"), &["03,Pad,a:b0".into()]);
        let expected = ["--stdio", "--gamepad-mapping", "03,Pad,a:b0"].map(OsString::from);
        assert_eq!(plan.args_slice(), expected);
        assert_eq!(plan.pipe(), Some(&*hub_pipe::quit()));
        let all = MusicSettings {
            replay_gain: Some(ReplayGain::Off),
            gapless: Some(true),
            mode: Some(Mode::Decorated),
            ..MusicSettings::default()
        };
        let output = Output {
            name: "Loa 1".into(),
            node: Some("alsa.1".into()),
            port: None,
        };
        let tracks = vec![at("/m/0.mp3"), at("/m/1.mp3")];
        let expected = Opening {
            tracks: tracks.clone(),
            start: 1,
            replay_gain: Some(music::ReplayGain::Off),
            gapless: Some(true),
            device: Some("alsa.1".into()),
            decorated: true,
        };
        assert_eq!(opening(tracks, 1, (&all, Some(&output))), expected);
    }

    #[cfg(unix)]
    #[test]
    fn a_track_that_cannot_be_said_does_not_shift_the_start() {
        use std::os::unix::ffi::OsStringExt;
        let odd = at(OsString::from_vec(b"/m/\xff.mp3".to_vec()));
        let tracks = vec![odd, at("/m/1.mp3"), at("/m/2.mp3")];
        let opening = opening(tracks, 2, (&MusicSettings::default(), None));
        assert_eq!((opening.start, opening.tracks.len()), (1, 2));
        assert!(hub_pipe::line(&music::Asked::Open(opening)).is_some());
    }

    #[test]
    fn a_track_is_what_hub_shows() {
        let details = ItemDetails::Music {
            artist: Some("A".into()),
            album_artist: Some("X".into()),
            album: None,
            disc: None,
            track: None,
        };
        let item = LibraryItem::new("Một", "/m/1.mp3", None, details);
        let expected = Track {
            path: "/m/1.mp3".into(),
            title: "Một".into(),
            artist: "A".into(),
            volume: Some(80),
            replay_gain: Some(music::ReplayGain::Off),
            ..Track::default()
        };
        let settings = MusicSettings {
            volume: Some(80),
            replay_gain: Some(ReplayGain::Off),
            unshuffled: Some(false),
            ..MusicSettings::default()
        };
        assert_eq!(track(&item, &settings), expected);
    }
}
