//! What the desktop can see and do over D-Bus: MPRIS, for media keys and whatever else controls
//! music there. Hub does not use it (ADR-0076).
//!
//! The name on the bus also makes sure that there is one player: another start hands over what
//! it was to play, but one by Hub takes the place of the player there is. Where there is no
//! D-Bus, every start is a player of its own.

use crate::playback::Opening;
use crate::status::Latest;

/// What came of looking for another player.
pub enum Found {
    /// There is none, so this one can be found from now on.
    Nobody(Remote),
    /// It does what this one was started for.
    Another,
}

pub use bus::{Remote, find, replace};

#[cfg(target_os = "linux")]
mod bus {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
    use std::time::Duration;

    use anyhow::{Context, Result};
    use gstreamer::glib;
    use zbus::blocking::{Connection, Proxy, connection};
    use zbus::zvariant::{ObjectPath, OwnedValue, Value};
    use zbus::{fdo, interface};

    use super::{Found, Latest, Opening};
    use crate::app::{App, later};
    use crate::playback::Action;
    use crate::queue::Repeat;
    use crate::status::{Heard, State};
    use crate::track::tracks_of;

    const NAME: &str = "org.mpris.MediaPlayer2.music_player";
    const PATH: &str = "/org/mpris/MediaPlayer2";
    const ROOT: &str = "org.mpris.MediaPlayer2";
    const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
    const OWN: &str = "Credenza.MusicPlayer";
    /// What the numbers of tracks come after.
    const TRACKS: &str = "/Credenza/MusicPlayer/Track/";
    /// How often, and how many times, to ask another player that is only just starting.
    const ASK_EVERY: Duration = Duration::from_millis(100);
    const ASK_TIMES: u32 = 30;
    /// How long one that is to end may take to say that it does.
    const ANSWER_WITHIN: Duration = Duration::from_secs(1);

    /// What the threads of the bus read.
    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Latest>>);

    impl Shared {
        fn get(&self) -> MutexGuard<'_, Latest> {
            self.0.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    /// Tells others what is playing.
    pub struct Remote {
        shared: Shared,
        /// Nothing where there is no bus.
        connection: Option<Connection>,
    }

    /// Looks for another player. If there is one it gets `opening`, or is only shown.
    pub fn find(opening: Option<&Opening>) -> Result<Found> {
        let shared = Shared::default();
        match serve(&shared) {
            Err(zbus::Error::NameTaken) => {
                hand_over(opening).context("another player does not answer")?;
                Ok(Found::Another)
            }
            served => Ok(Found::Nobody(Remote::new(shared, served))),
        }
    }

    /// Ends another player if there is one, and can be found in its place.
    pub fn replace() -> Remote {
        let shared = Shared::default();
        let mut served = serve(&shared);
        for asked in 0..ASK_TIMES {
            if !matches!(served, Err(zbus::Error::NameTaken)) {
                break;
            }
            if asked == 0 {
                tracing::info!("another player is to end");
                if let Err(error) = end_other() {
                    tracing::warn!(%error, "the other player does not answer");
                }
            }
            std::thread::sleep(ASK_EVERY);
            served = serve(&shared);
        }
        Remote::new(shared, served)
    }

    fn end_other() -> zbus::Result<()> {
        let connection = connection::Builder::session()?;
        // One that hangs is left alone soon.
        let connection = connection.method_timeout(ANSWER_WITHIN).build()?;
        Proxy::new(&connection, NAME, PATH, ROOT)?.call("Quit", &())
    }

    fn serve(shared: &Shared) -> zbus::Result<Connection> {
        connection::Builder::session()?
            .replace_existing_names(false)
            .allow_name_replacements(false)
            .name(NAME)?
            .serve_at(PATH, Root)?
            .serve_at(PATH, Player(shared.clone()))?
            .serve_at(PATH, Own)?
            .build()
    }

    fn hand_over(opening: Option<&Opening>) -> Result<()> {
        let connection = Connection::session()?;
        let opening = opening.map(serde_json::to_string).transpose()?;
        let ask = || -> zbus::Result<()> {
            match &opening {
                Some(opening) => Proxy::new(&connection, NAME, PATH, OWN)?.call("Open", opening),
                None => Proxy::new(&connection, NAME, PATH, ROOT)?.call("Raise", &()),
            }
        };
        let mut asked = 0;
        loop {
            asked += 1;
            match ask() {
                Err(error) if asked < ASK_TIMES => {
                    tracing::debug!(%error, "asking again");
                    std::thread::sleep(ASK_EVERY);
                }
                answer => return Ok(answer?),
            }
        }
    }

    impl Remote {
        /// Whether others can show the window again once it is gone.
        pub fn is_there(&self) -> bool {
            self.connection.is_some()
        }

        fn new(shared: Shared, served: zbus::Result<Connection>) -> Self {
            let connection = served.inspect_err(|error| {
                tracing::warn!("no other program can control the player: {error}");
            });
            Self {
                shared,
                connection: connection.ok(),
            }
        }

        /// Tells what is other than the last time, now that the `latest` is so. The track
        /// `jumped` if it went on from another place.
        pub fn tell(&self, latest: &Latest, jumped: bool) {
            let Some(connection) = &self.connection else {
                return;
            };
            let (now, place) = (latest.status.clone(), latest.place);
            let before = std::mem::replace(
                &mut *self.shared.get(),
                Latest {
                    status: now.clone(),
                    place,
                },
            );
            let before = before.status;

            let mut changed: HashMap<&str, Value> = HashMap::new();
            if now.state != before.state {
                changed.insert("PlaybackStatus", word(now.state).into());
            }
            if now.shuffled != before.shuffled {
                changed.insert("Shuffle", now.shuffled.into());
            }
            if now.repeat != before.repeat {
                changed.insert("LoopStatus", loops(now.repeat).into());
            }
            if now.volume != before.volume {
                changed.insert("Volume", share(now.volume).into());
            }
            if now.has_next != before.has_next {
                changed.insert("CanGoNext", now.has_next.into());
            }
            if now.has_previous != before.has_previous {
                for name in ["CanGoPrevious", "CanPlay", "CanPause", "CanSeek"] {
                    changed.insert(name, now.has_previous.into());
                }
            }
            if now.track != before.track {
                changed.insert("Metadata", metadata(now.track.as_ref()).into());
            }
            let mut told = tell_changed(connection, changed);
            if jumped {
                let at = micros(place.at);
                let no_one: Option<&str> = None;
                told = told.and(connection.emit_signal(no_one, PATH, PLAYER, "Seeked", &(at,)));
            }
            if let Err(error) = told {
                tracing::warn!(%error, "cannot tell others what is playing");
            }
        }
    }

    fn tell_changed(connection: &Connection, changed: HashMap<&str, Value>) -> zbus::Result<()> {
        if changed.is_empty() {
            return Ok(());
        }
        let no_one: Option<&str> = None;
        let unnamed: [&str; 0] = [];
        connection.emit_signal(
            no_one,
            PATH,
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &(PLAYER, changed, &unnamed[..]),
        )
    }

    fn word(state: State) -> &'static str {
        match state {
            State::Playing => "Playing",
            State::Paused => "Paused",
            State::Stopped => "Stopped",
        }
    }

    fn loops(repeat: Repeat) -> &'static str {
        match repeat {
            Repeat::Off => "None",
            Repeat::All => "Playlist",
            Repeat::One => "Track",
        }
    }

    fn share(percent: u32) -> f64 {
        f64::from(percent) / 100.0
    }

    fn micros(time: Duration) -> i64 {
        i64::try_from(time.as_micros()).unwrap_or(i64::MAX)
    }

    fn track_id(id: u64) -> ObjectPath<'static> {
        ObjectPath::try_from(format!("{TRACKS}{id}")).unwrap_or_default()
    }

    /// What MPRIS says about a track.
    pub(super) fn metadata(heard: Option<&Heard>) -> HashMap<String, Value<'static>> {
        let Some(heard) = heard else {
            return HashMap::new();
        };
        let track = &heard.track;
        let uri = |path| glib::filename_to_uri(path, None).ok().map(String::from);
        let text = |text: &str| (!text.is_empty()).then(|| Value::from(text.to_string()));
        let artist = (!track.artist.is_empty()).then(|| vec![track.artist.clone()]);
        let known = [
            ("mpris:trackid", Some(track_id(heard.id).into())),
            (
                "mpris:length",
                heard.length.map(|length| micros(length).into()),
            ),
            (
                "mpris:artUrl",
                heard.picture.as_ref().and_then(uri).map(Value::from),
            ),
            ("xesam:title", Some(track.name().into())),
            ("xesam:artist", artist.map(Value::from)),
            ("xesam:album", text(&track.album)),
            ("xesam:url", uri(&track.path).map(Value::from)),
        ];
        let known = known.into_iter();
        let known = known.filter_map(|(name, value)| Some((name.to_string(), value?)));
        known.collect()
    }

    /// Has the player do something.
    fn ask(then: impl FnOnce(&App) + Send + 'static) -> fdo::Result<()> {
        if later(then) {
            Ok(())
        } else {
            Err(fdo::Error::Failed(
                "the player is starting or ending".into(),
            ))
        }
    }

    fn act(action: Action) -> fdo::Result<()> {
        ask(move |app| app.act(action))
    }

    struct Root;

    #[interface(name = "org.mpris.MediaPlayer2")]
    impl Root {
        fn raise(&self) -> fdo::Result<()> {
            ask(App::show_or_log)
        }

        fn quit(&self) -> fdo::Result<()> {
            ask(App::quit)
        }

        #[zbus(property)]
        fn can_quit(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_raise(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn has_track_list(&self) -> bool {
            false
        }

        #[zbus(property)]
        fn identity(&self) -> &str {
            crate::texts::NAME
        }

        #[zbus(property)]
        fn supported_uri_schemes(&self) -> Vec<String> {
            vec!["file".into()]
        }

        #[zbus(property)]
        fn supported_mime_types(&self) -> Vec<String> {
            Vec::new()
        }
    }

    struct Player(Shared);

    #[interface(name = "org.mpris.MediaPlayer2.Player")]
    impl Player {
        fn next(&self) -> fdo::Result<()> {
            act(Action::Next)
        }

        fn previous(&self) -> fdo::Result<()> {
            act(Action::Previous)
        }

        fn pause(&self) -> fdo::Result<()> {
            act(Action::Pause)
        }

        fn play_pause(&self) -> fdo::Result<()> {
            act(Action::Toggle)
        }

        fn stop(&self) -> fdo::Result<()> {
            act(Action::Stop)
        }

        fn play(&self) -> fdo::Result<()> {
            act(Action::Play)
        }

        /// Goes ahead by so many microseconds, or back.
        fn seek(&self, offset: i64) -> fdo::Result<()> {
            act(Action::SeekBy(offset / 1_000_000))
        }

        fn set_position(&self, track: ObjectPath<'_>, position: i64) -> fdo::Result<()> {
            let heard = self.0.get().status.track.clone();
            let heard = heard.filter(|heard| track_id(heard.id).as_str() == track.as_str());
            // MPRIS wants what does not fit to be left alone.
            match (heard, u64::try_from(position)) {
                (Some(_), Ok(position)) => act(Action::SeekTo(Duration::from_micros(position))),
                _ => Ok(()),
            }
        }

        fn open_uri(&self, uri: &str) -> fdo::Result<()> {
            let wrong = |error: &dyn std::fmt::Display| fdo::Error::InvalidArgs(error.to_string());
            let (path, _) = glib::filename_from_uri(uri).map_err(|error| wrong(&error))?;
            let tracks = tracks_of(&path).map_err(|error| wrong(&error))?;
            let opening = Opening {
                tracks,
                ..Opening::default()
            };
            ask(|app| app.open(opening))
        }

        #[zbus(property)]
        fn playback_status(&self) -> &str {
            word(self.0.get().status.state)
        }

        #[zbus(property)]
        fn loop_status(&self) -> &str {
            loops(self.0.get().status.repeat)
        }

        // What is set is noted at once, as others are told of it by the bus.
        #[zbus(property)]
        fn set_loop_status(&mut self, status: &str) -> zbus::Result<()> {
            let mut all = Repeat::ALL.into_iter();
            let repeat = all.find(|repeat| loops(*repeat) == status);
            let repeat = repeat.ok_or_else(|| fdo::Error::InvalidArgs(status.into()))?;
            act(Action::Repeat(repeat))?;
            self.0.get().status.repeat = repeat;
            Ok(())
        }

        #[zbus(property)]
        fn rate(&self) -> f64 {
            1.0
        }

        #[zbus(property)]
        fn set_rate(&mut self, _rate: f64) {}

        #[zbus(property)]
        fn minimum_rate(&self) -> f64 {
            1.0
        }

        #[zbus(property)]
        fn maximum_rate(&self) -> f64 {
            1.0
        }

        #[zbus(property)]
        fn shuffle(&self) -> bool {
            self.0.get().status.shuffled
        }

        #[zbus(property)]
        fn set_shuffle(&mut self, on: bool) -> zbus::Result<()> {
            act(Action::Shuffle(on))?;
            self.0.get().status.shuffled = on;
            Ok(())
        }

        #[zbus(property)]
        fn metadata(&self) -> HashMap<String, OwnedValue> {
            let known = metadata(self.0.get().status.track.as_ref()).into_iter();
            // Only what holds a file cannot be passed on, and there is none.
            let known = known.filter_map(|(name, value)| Some((name, value.try_into().ok()?)));
            known.collect()
        }

        #[zbus(property)]
        fn volume(&self) -> f64 {
            share(self.0.get().status.volume)
        }

        #[zbus(property)]
        fn set_volume(&mut self, volume: f64) -> zbus::Result<()> {
            let volume = (volume.clamp(0.0, 1.0) * 100.0).round() as u32;
            act(Action::Volume(volume))?;
            self.0.get().status.volume = volume;
            Ok(())
        }

        #[zbus(property(emits_changed_signal = "false"))]
        fn position(&self) -> i64 {
            let latest = self.0.get();
            micros(latest.place.now(latest.status.state == State::Playing))
        }

        #[zbus(property)]
        fn can_go_next(&self) -> bool {
            self.0.get().status.has_next
        }

        #[zbus(property)]
        fn can_go_previous(&self) -> bool {
            self.0.get().status.has_previous
        }

        #[zbus(property)]
        fn can_play(&self) -> bool {
            self.0.get().status.has_previous
        }

        #[zbus(property)]
        fn can_pause(&self) -> bool {
            self.0.get().status.has_previous
        }

        #[zbus(property)]
        fn can_seek(&self) -> bool {
            self.0.get().status.has_previous
        }

        #[zbus(property(emits_changed_signal = "const"))]
        fn can_control(&self) -> bool {
            true
        }
    }

    struct Own;

    /// What another start of the player uses.
    #[interface(name = "Credenza.MusicPlayer")]
    impl Own {
        /// Plays an [`Opening`], given as JSON, and shows the window.
        fn open(&self, opening: &str) -> fdo::Result<()> {
            let opening: Opening = serde_json::from_str(opening)
                .map_err(|error| fdo::Error::InvalidArgs(error.to_string()))?;
            ask(move |app| {
                app.show_or_log();
                app.open(opening);
            })
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod bus {
    use anyhow::Result;

    use super::{Found, Latest, Opening};

    /// There is nobody to tell.
    pub struct Remote;

    pub fn find(_opening: Option<&Opening>) -> Result<Found> {
        Ok(Found::Nobody(Remote))
    }

    pub fn replace() -> Remote {
        Remote
    }

    impl Remote {
        pub fn is_there(&self) -> bool {
            false
        }

        pub fn tell(&self, _latest: &Latest, _jumped: bool) {}
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::time::Duration;

    use zbus::zvariant::Value;

    use super::*;
    use crate::status::Heard;
    use crate::track::Track;

    #[test]
    fn a_track_is_described_as_mpris_wants_it() {
        let heard = Heard {
            id: 7,
            track: Track {
                path: "/m/Bí ẩn #1.mp3".into(),
                artist: "A".into(),
                ..Track::default()
            },
            picture: None,
            length: Some(Duration::from_secs(2)),
        };
        let known = bus::metadata(Some(&heard));
        let text = |name: &str| match &known[name] {
            Value::Str(text) => text.to_string(),
            other => panic!("{name} is {other:?}"),
        };
        assert_eq!(text("xesam:title"), "Bí ẩn #1");
        let url = "file:///m/B%C3%AD%20%E1%BA%A9n%20%231.mp3";
        assert_eq!(text("xesam:url"), url);
        assert_eq!(known["mpris:length"], Value::I64(2_000_000));
        assert_eq!(known["xesam:artist"], Value::from(vec!["A".to_string()]));
        assert!(!known.contains_key("xesam:album") && !known.contains_key("mpris:artUrl"));
        assert!(bus::metadata(None).is_empty());
    }
}
