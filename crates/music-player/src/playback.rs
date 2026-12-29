//! What is playing, and everything that can be done about it. The window and other programs
//! only ask for an [`Action`].

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::engine::{Engine, Event, Source};
use crate::equalizer::Equalizer;
use crate::listened::Listened;
use crate::queue::{Entry, Queue, Repeat};
use crate::rotation::{Change, Rotation};
use crate::settings::{Choices, Layers, Visual};
use crate::sleep::{Sleep, SleepTimer};
use crate::store::{Playing, Store};
use crate::texts;
use crate::track::{ReplayGain, Track};

/// How long a pause is before the device is let go of.
const PARK_AFTER: Duration = Duration::from_secs(5);
/// How often to write down where a track is.
const STORE_EVERY: Duration = Duration::from_secs(10);
/// Up to here, going back goes to the track before, and not to the start of this one.
const JUST_BEGUN: Duration = Duration::from_secs(3);
/// So close to its end a long recording was heard, and begins anew.
const NEARLY_OVER: Duration = Duration::from_secs(10);

/// Something to do.
#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    /// Plays these instead of what there is, from the one at this place on.
    Open(Box<Opening>),
    Toggle,
    Play,
    Pause,
    /// Also goes back to the start of the track.
    Stop,
    Next,
    Previous,
    /// Goes ahead by so many seconds, or back.
    SeekBy(i64),
    SeekTo(Duration),
    /// In percent.
    Volume(u32),
    VolumeBy(i32),
    Shuffle(bool),
    Repeat(Repeat),
    /// The tracks by their places in the queue.
    GoTo(usize),
    Remove(usize),
    /// Exchanges it with the one after it.
    Swap(usize),
    Change(Choices),
    /// Stops by itself some time.
    Sleep(Sleep),
    /// Adds these after the current track, or last.
    Add {
        tracks: Vec<Track>,
        next: bool,
    },
    /// Takes in which files are favorites, or that nobody knows any more.
    Favorites(Option<HashSet<PathBuf>>),
    /// Makes the current track a favorite, or no longer.
    Favorite,
    /// Whether there is something around what is playing (ADR-0090).
    Decorate(bool),
    /// Plays through this one from the next time on that it opens one, or through the usual one.
    Device(Option<String>),
}

/// Something that whoever keeps the library wants to know.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum News {
    /// The file was made a favorite, or is none any more.
    Marked(PathBuf, bool),
    /// So much of the file was heard that it counts.
    Heard(PathBuf),
}

/// How music is played.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Mode {
    pub shuffled: bool,
    pub repeat: Repeat,
    /// In percent.
    pub volume: u32,
    pub replay_gain: ReplayGain,
    pub gapless: bool,
    pub equalizer: Equalizer,
    /// The one that is shown.
    pub visual: Visual,
    pub change_visual: Change,
    /// Whether the cover is shown, where there is room for it.
    pub cover: bool,
    /// Whether lyrics are shown, where there are any.
    pub lyrics: bool,
    /// Whether the track is a favorite, if anybody knows.
    pub favorite: Option<bool>,
    /// When it stops by itself.
    pub sleep: Sleep,
    /// In how many minutes, if it goes by those.
    pub sleeps_in: Option<u32>,
    /// Whether there is something around it, which has no room for what moves.
    pub decorated: bool,
}

/// A new queue, and how to play it.
#[derive(Clone, PartialEq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case", default)]
pub struct Opening {
    pub tracks: Vec<Track>,
    /// The place of the first one to play.
    pub start: usize,
    pub shuffle: Option<bool>,
    pub choices: Choices,
    /// What to play on; nothing for the usual device.
    pub device: Option<String>,
    /// Whether the music goes on when the window is left.
    pub background: bool,
    /// Whether there is something around it (ADR-0090).
    pub decorated: bool,
}

impl From<hub_pipe::music::Opening> for Opening {
    fn from(opening: hub_pipe::music::Opening) -> Self {
        let hub_pipe::music::Opening {
            tracks,
            start,
            replay_gain,
            gapless,
            device,
            decorated,
        } = opening;
        Self {
            tracks: tracks.into_iter().map(Into::into).collect(),
            start,
            shuffle: None,
            choices: Choices {
                replay_gain: replay_gain.map(Into::into),
                gapless,
                ..Choices::default()
            },
            device,
            // It does so as long as Hub is there.
            background: false,
            decorated,
        }
    }
}

pub struct Playback {
    engine: Engine,
    /// Nothing if there is no place for it.
    store: Option<Store>,
    queue: Queue,
    layers: Layers,
    decorated: bool,
    rotation: Rotation,
    volume: u32,
    sleep: SleepTimer,
    /// What it is played on, if not the usual device.
    device: Option<String>,
    plays: bool,
    stopped: bool,
    /// Where the track is to go on, if the engine does not have it.
    waits: Option<Duration>,
    /// The tracks that cannot be played.
    broken: HashSet<u64>,
    problem: Option<String>,
    /// Since when it is paused.
    paused: Option<Instant>,
    /// How long the track with this number is. The engine only knows while it has it.
    measured: Option<(u64, Duration)>,
    listened: Listened,
    /// Whether the engine was given a track that it has not begun yet.
    begins: bool,
    /// The files that are favorites, if anybody keeps them.
    favorites: Option<HashSet<PathBuf>>,
    news: Vec<News>,
    /// What was stored last, and when.
    stored: (Playing, Choices),
    stored_at: Instant,
}

impl Playback {
    /// Goes on with what `store` has, once that is asked for.
    pub fn new(engine: Engine, store: Option<Store>) -> Self {
        let settings = store.as_ref().map(Store::settings).unwrap_or_default();
        let playing = store.as_ref().map(Store::playing).unwrap_or_default();
        let tracks = store.as_ref().map(Store::queue).unwrap_or_default();
        let mut queue = Queue::default();
        queue.repeat = playing.repeat;
        queue.replace(tracks, playing.at);
        queue.shuffle(playing.shuffled);
        let layers = Layers::of(settings.clone());
        engine.set_volume(playing.volume.into());
        engine.set_equalizer(layers.equalizer().bands());
        Self {
            engine,
            store,
            queue,
            layers,
            decorated: false,
            rotation: Rotation::default(),
            volume: playing.volume,
            sleep: SleepTimer::default(),
            device: None,
            plays: false,
            stopped: true,
            waits: Some(Duration::from_secs(playing.seconds)),
            broken: HashSet::new(),
            problem: None,
            paused: None,
            measured: None,
            listened: Listened::default(),
            begins: false,
            favorites: None,
            news: Vec::new(),
            stored: (playing, settings),
            stored_at: Instant::now(),
        }
    }

    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    /// How it is played.
    pub fn mode(&self) -> Mode {
        Mode {
            shuffled: self.queue.is_shuffled(),
            repeat: self.queue.repeat,
            volume: self.volume,
            replay_gain: self.layers.replay_gain(self.track()),
            gapless: self.layers.gapless(self.track()),
            equalizer: self.layers.equalizer(),
            visual: self.rotation.shown(self.layers.visual()),
            change_visual: self.layers.change_visual(),
            cover: self.layers.cover(),
            lyrics: self.layers.lyrics(),
            favorite: self.favorite(),
            sleep: self.sleep.choice(),
            sleeps_in: self.sleep.minutes_left(Instant::now()),
            decorated: self.decorated,
        }
    }

    /// Takes in what became known about some tracks, by their numbers.
    pub fn learn(&mut self, known: Vec<(u64, Track)>) {
        for (id, track) in known {
            self.queue.learn(id, track);
        }
        self.store_queue();
    }

    pub fn plays(&self) -> bool {
        self.plays
    }

    /// Whether it neither plays nor is only paused.
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// What is wrong, if nothing can be played.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    pub fn position(&self) -> Duration {
        self.waits.unwrap_or_else(|| self.engine.position())
    }

    /// How long the track is, once that is known.
    pub fn length(&self) -> Option<Duration> {
        let id = self.queue.current()?.id;
        let now = self.waits.is_none().then(|| self.engine.length()).flatten();
        let before = self.measured.filter(|(measured, _)| *measured == id);
        now.or(before.map(|(_, length)| length))
    }

    /// Fills `heard` with the samples up to what is heard now, of which there are
    /// [`rate`](Self::rate) in a second.
    pub fn listen(&self, heard: &mut [f32]) {
        self.engine.listen(heard);
    }

    pub fn rate(&self) -> u32 {
        self.engine.rate()
    }

    fn track(&self) -> Option<&Track> {
        self.queue.current().map(|entry| &entry.track)
    }

    fn favorite(&self) -> Option<bool> {
        let favorites = self.favorites.as_ref()?;
        Some(favorites.contains(&self.track()?.path))
    }

    /// What there is to tell since the last time.
    pub fn take_news(&mut self) -> Vec<News> {
        std::mem::take(&mut self.news)
    }

    /// Does what is asked for.
    pub fn act(&mut self, action: Action) {
        match action {
            Action::Open(opening) => self.open(*opening),
            Action::Toggle if self.plays => self.pause(),
            Action::Toggle | Action::Play => self.play(),
            Action::Pause => self.pause(),
            Action::Stop => {
                self.plays = false;
                self.keep_position();
                self.stop();
            }
            Action::Next => {
                self.keep_position();
                if self.queue.next() {
                    self.start();
                }
            }
            Action::Previous => {
                self.keep_position();
                if self.position() > JUST_BEGUN || !self.queue.previous() {
                    self.listened = Listened::default();
                    self.seek(Duration::ZERO);
                } else {
                    self.start();
                }
            }
            Action::SeekBy(seconds) => {
                let by = Duration::from_secs(seconds.unsigned_abs());
                let at = self.position();
                self.seek(if seconds < 0 {
                    at.saturating_sub(by)
                } else {
                    at + by
                });
            }
            Action::SeekTo(at) => self.seek(at),
            Action::Volume(volume) => {
                self.volume = volume.min(100);
                self.set_volume(Instant::now());
            }
            Action::VolumeBy(by) => {
                self.act(Action::Volume(self.volume.saturating_add_signed(by)));
            }
            Action::Shuffle(on) => {
                self.queue.shuffle(on);
                self.line_up();
            }
            Action::Repeat(repeat) => {
                self.queue.repeat = repeat;
                self.line_up();
            }
            Action::GoTo(at) => {
                self.keep_position();
                if self.queue.go_to(at) {
                    // Perhaps it is there by now.
                    self.broken
                        .retain(|id| self.queue.current().is_none_or(|entry| entry.id != *id));
                    self.plays = true;
                    self.start();
                }
            }
            Action::Remove(at) => {
                let was_playing = at == self.queue.at();
                self.queue.remove(at);
                self.store_queue();
                match self.queue.is_empty() {
                    true => self.stop(),
                    false if was_playing => self.start(),
                    false => self.line_up(),
                }
            }
            Action::Swap(at) => {
                self.queue.swap(at);
                self.store_queue();
                self.line_up();
            }
            Action::Change(change) => {
                let before = self.layers.replay_gain(self.track());
                if change.visual.is_some() || change.change_visual.is_some() {
                    self.rotation.restart();
                }
                self.layers.change(change);
                self.set_equalizer();
                if self.layers.replay_gain(self.track()) != before && self.waits.is_none() {
                    // It is worked out when a track begins.
                    self.start_at(self.position());
                }
                self.line_up();
            }
            Action::Sleep(sleep) => {
                let now = Instant::now();
                self.sleep = SleepTimer::new(sleep, now);
                self.set_volume(now);
                self.line_up();
            }
            Action::Add { tracks, next } => {
                if tracks.is_empty() {
                    return;
                }
                let at = self.queue.insert(tracks, next);
                self.store_queue();
                if self.stopped {
                    self.act(Action::GoTo(at));
                } else {
                    self.line_up();
                }
            }
            Action::Favorites(favorites) => self.favorites = favorites,
            Action::Decorate(on) => self.decorated = on,
            Action::Device(device) => {
                self.device = device.clone();
                self.engine.go_on_with(device);
            }
            Action::Favorite => {
                let path = self.track().map(|track| track.path.clone());
                if let (Some(path), Some(favorites)) = (path, &mut self.favorites) {
                    let marked = !favorites.remove(&path);
                    if marked {
                        favorites.insert(path.clone());
                    }
                    self.news.push(News::Marked(path, marked));
                }
            }
        }
    }

    fn open(&mut self, opening: Opening) {
        self.keep_position();
        self.layers.give(opening.choices);
        self.decorated = opening.decorated;
        self.set_equalizer();
        if self.device != opening.device {
            self.engine.set_device(opening.device.as_deref());
            self.device = opening.device;
        }
        self.broken.clear();
        self.queue.replace(opening.tracks, opening.start);
        if let Some(shuffle) = opening.shuffle {
            self.queue.shuffle(shuffle);
        }
        self.store_queue();
        self.plays = !self.queue.is_empty();
        if self.plays {
            self.start();
        } else {
            self.stop();
            self.problem = Some(texts::NOTHING_TO_PLAY.into());
        }
    }

    /// As loud as the user wants it, or quieter shortly before it stops by itself.
    fn set_volume(&self, now: Instant) {
        let volume = f64::from(self.volume) * self.sleep.fade(now);
        self.engine.set_volume(volume);
    }

    fn set_equalizer(&self) {
        self.engine.set_equalizer(self.layers.equalizer().bands());
    }

    fn play(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        self.plays = true;
        self.stopped = false;
        self.paused = None;
        match self.waits {
            Some(at) => self.start_at(at),
            None => self.engine.resume(),
        }
    }

    fn pause(&mut self) {
        if self.plays {
            self.plays = false;
            self.paused = Some(Instant::now());
            self.engine.pause();
            self.keep_position();
        }
    }

    /// Stops, with nothing to go on with.
    fn stop(&mut self) {
        self.plays = false;
        self.stopped = true;
        self.paused = None;
        self.waits = Some(Duration::ZERO);
        self.engine.stop();
    }

    fn seek(&mut self, to: Duration) {
        // Beyond the end is the next track.
        if self.length().is_some_and(|length| to >= length) {
            return self.ended();
        }
        self.stopped = false;
        match &mut self.waits {
            Some(at) => *at = to,
            None => self.engine.seek(to),
        }
    }

    /// Plays the current track, from its start or where it was left.
    fn start(&mut self) {
        self.listened = Listened::default();
        let recording = self.track().filter(|track| track.resume);
        let left = recording.zip(self.store.as_ref());
        let at = left.map_or(Duration::ZERO, |(track, store)| store.position(&track.path));
        self.start_at(at);
    }

    fn start_at(&mut self, at: Duration) {
        let Some(source) = self.queue.current().map(|entry| self.source(entry)) else {
            return;
        };
        self.problem = None;
        self.stopped = false;
        if !self.plays {
            // Until it is to be heard, the device is left alone.
            self.engine.stop();
            self.waits = Some(at);
            return;
        }
        self.waits = None;
        self.paused = None;
        self.begins = true;
        self.engine.play(source, at);
        self.engine.resume();
        self.line_up();
    }

    fn source(&self, entry: &Entry) -> Source {
        let track = &entry.track;
        Source {
            id: entry.id,
            path: track.path.clone(),
            // As the engine has it for the volume.
            gain: (f64::from(track.volume.unwrap_or(100)) / 100.0).powi(2),
            replay_gain: self.layers.replay_gain(Some(track)),
        }
    }

    fn upcoming(&self) -> Option<&Entry> {
        let fine = |entry: &Entry| !self.broken.contains(&entry.id);
        self.queue.upcoming(fine)
    }

    /// Tells the engine what to go on with, if that is to be without a gap.
    fn line_up(&self) {
        let next = self.upcoming();
        let next = next.filter(|_| self.layers.gapless(self.track()));
        let next = next.filter(|_| self.sleep.choice() != Sleep::EndOfTrack);
        // That one may not begin at its start.
        let next = next.filter(|entry| !entry.track.resume);
        if let Some(current) = self.queue.current() {
            let next = next.map(|entry| self.source(entry));
            self.engine.set_next(current.id, next);
        }
    }

    /// Goes on after the current track, or is ready to if it was to stop there.
    fn ended(&mut self) {
        if self.sleep.choice() == Sleep::EndOfTrack {
            tracing::info!("stopped at the end of the track");
            self.sleep = SleepTimer::default();
            self.plays = false;
        }
        self.go_on();
    }

    fn go_on(&mut self) {
        self.forget_position();
        let next = self.upcoming().map(|entry| entry.id);
        if next.is_some_and(|id| self.queue.go_to_id(id)) {
            self.start();
        } else {
            self.queue.go_to(0);
            self.stop();
        }
    }

    /// Takes in what the engine reports.
    pub fn take(&mut self, event: Event) {
        match event {
            Event::Started(id) => {
                let current = self.queue.current().map(|entry| entry.id);
                let was_given = std::mem::take(&mut self.begins);
                // It went on by itself, perhaps with the same one again.
                if current != Some(id) || !was_given {
                    self.listened = Listened::default();
                    if self.sleep.choice() == Sleep::EndOfTrack {
                        // The engine had this one already.
                        return self.ended();
                    }
                }
                if current != Some(id) {
                    self.forget_position();
                    if self.upcoming().is_some_and(|entry| entry.id == id) {
                        self.queue.go_to_id(id);
                    } else {
                        // The queue was changed when the engine had this one already.
                        return self.ended();
                    }
                }
                if let Some(track) = self.track() {
                    tracing::info!(track = track.name(), "playing");
                }
                self.line_up();
            }
            Event::Failed(id, reason) => {
                let entry = self.queue.iter().find(|entry| entry.id == id);
                let Some(name) = entry.map(|entry| entry.track.name()) else {
                    return;
                };
                tracing::warn!(track = name, "cannot be played: {reason}");
                self.broken.insert(id);
                if self.queue.current().is_none_or(|entry| entry.id != id) {
                    return self.line_up();
                }
                self.go_on();
                if !self.plays {
                    self.problem = Some(texts::cannot_play(&name));
                }
            }
            Event::Ended => self.ended(),
        }
    }

    /// Does what is due. To be called about once a second.
    pub fn tick(&mut self, now: Instant) {
        let (plays, length) = (self.plays && self.waits.is_none(), self.length());
        let current = self.queue.current().map(|entry| entry.id);
        self.measured = current.zip(length);
        if self.listened.go_on(plays, length, now)
            && let Some(track) = self.track()
        {
            let path = track.path.clone();
            tracing::debug!(path = %path.display(), "heard");
            self.news.push(News::Heard(path));
        }
        if self.sleep.is_over(now) {
            tracing::info!("time to sleep");
            self.pause();
            self.sleep = SleepTimer::default();
            self.set_volume(now);
        } else if self.sleep.fade(now) < 1.0 {
            self.set_volume(now);
        }
        let paused = self.paused;
        if paused.is_some_and(|since| now.saturating_duration_since(since) >= PARK_AFTER) {
            self.paused = None;
            self.engine.park();
        }
        if now.saturating_duration_since(self.stored_at) >= STORE_EVERY {
            self.keep();
        }
    }

    /// Goes to another visual if it is time for that. To be called while one is to be seen.
    pub fn rotate(&mut self, now: Instant) {
        let current = self.queue.current().map(|entry| entry.id);
        let (change, own) = (self.layers.change_visual(), self.layers.visual());
        let before = self.rotation.shown(own);
        let music = (current, self.plays);
        let pick = |count| fastrand::usize(..count);
        self.rotation.go_on(change, own, music, now, pick);
        let shown = self.rotation.shown(own);
        if shown != before {
            tracing::debug!(?shown, "another visual");
        }
    }

    /// Writes down what changed since the last time.
    pub fn keep(&mut self) {
        self.stored_at = Instant::now();
        self.keep_position();
        let Some(store) = &self.store else { return };
        let playing = Playing {
            at: self.queue.place(),
            seconds: self.position().as_secs(),
            shuffled: self.queue.is_shuffled(),
            repeat: self.queue.repeat,
            volume: self.volume,
        };
        if self.stored.0 != playing {
            log(store.save_playing(&playing));
            self.stored.0 = playing;
        }
        if self.stored.1 != self.layers.own {
            log(store.save_settings(&self.layers.own));
            self.stored.1 = self.layers.own.clone();
        }
    }

    fn store_queue(&self) {
        if let Some(store) = &self.store {
            log(store.save_queue(&self.queue.tracks().collect::<Vec<_>>()));
        }
    }

    /// Writes down where a long recording is.
    fn keep_position(&self) {
        let at = self.position();
        // One that has not begun yet was perhaps left somewhere.
        if at.is_zero() {
            return;
        }
        let rest = self.length().map(|length| length.saturating_sub(at));
        let is_over = rest.is_some_and(|rest| rest < NEARLY_OVER);
        self.save_position(if is_over { Duration::ZERO } else { at });
    }

    fn forget_position(&self) {
        self.save_position(Duration::ZERO);
    }

    fn save_position(&self, at: Duration) {
        let recording = self.track().filter(|track| track.resume);
        if let (Some(track), Some(store)) = (recording, &self.store) {
            log(store.save_position(&track.path, at));
        }
    }
}

fn log(result: Result<()>) {
    if let Err(error) = result {
        tracing::error!("{error:#}");
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::mpsc::{Receiver, channel};

    use super::*;
    use crate::testing::{RATE, TempDir, tone};

    const PATIENCE: Duration = Duration::from_secs(10);

    struct Player {
        dir: TempDir,
        playback: Playback,
        events: Receiver<Event>,
    }

    impl Player {
        fn new(name: &str) -> Self {
            Self::with(TempDir::new(name), "fakesink")
        }

        fn with(dir: TempDir, sink: &str) -> Self {
            let (sender, events) = channel();
            let sender = Mutex::new(sender);
            let report = move |event| {
                let _ = sender.lock().unwrap().send(event);
            };
            let engine = Engine::through(Some(sink), None, report).unwrap();
            let store = Store::at(&dir.path().join("data"));
            Self {
                playback: Playback::new(engine, Some(store)),
                dir,
                events,
            }
        }

        fn file(&self, name: &str, seconds: u32) -> PathBuf {
            self.dir.write(name, tone(0, seconds * RATE))
        }

        fn open(&mut self, tracks: Vec<Track>) {
            self.playback.act(Action::Open(Box::new(Opening {
                tracks,
                ..Opening::default()
            })));
        }

        /// Takes in events until it stops, and returns the tracks that were heard.
        fn listen(&mut self) -> String {
            let mut heard = String::new();
            while self.playback.plays() {
                let event = self.events.recv_timeout(PATIENCE).expect("it goes on");
                let started = matches!(event, Event::Started(_));
                self.playback.take(event);
                if started {
                    heard += &self.playback.track().unwrap().name();
                }
            }
            heard
        }
    }

    #[test]
    fn a_queue_is_played_to_its_end_without_what_is_broken() {
        let mut player = Player::new("whole");
        let mut tracks: Vec<_> = ["a.wav", "b.wav", "c.wav"]
            .map(|name| Track::of(player.file(name, 1)))
            .into();
        tracks.insert(1, Track::of(player.dir.write("x.mp3", "nonsense")));
        tracks.insert(3, Track::of("/gone/y.mp3".into()));
        // Without gaps, and with.
        for gapless in [true, false] {
            player.open(tracks.clone());
            player.playback.act(Action::Change(Choices {
                gapless: Some(gapless),
                ..Choices::default()
            }));
            assert_eq!(player.listen(), "abc", "{gapless}");
            assert_eq!(player.playback.problem(), None);
            assert_eq!(player.playback.queue().at(), 0);
        }
        // Nothing but broken ones comes to a stop, even if it is to be repeated.
        player.playback.act(Action::Repeat(Repeat::All));
        player.open(vec![tracks[1].clone(), tracks[3].clone()]);
        player.listen();
        assert!(player.playback.problem().is_some());
        player.open(Vec::new());
        assert!(!player.playback.plays() && player.playback.problem().is_some());
    }

    #[test]
    fn it_goes_on_where_it_was_left() {
        let mut player = Player::with(TempDir::new("again"), "fakesink sync=true");
        let recording = Track {
            resume: true,
            ..Track::of(player.file("talk.wav", 60))
        };
        let tracks = vec![Track::of(player.file("a.wav", 60)), recording.clone()];
        player.open(tracks.clone());
        let playback = &mut player.playback;
        playback.act(Action::GoTo(1));
        playback.act(Action::SeekTo(Duration::from_secs(30)));
        playback.act(Action::Volume(55));
        playback.act(Action::Toggle);
        playback.keep();

        let mut again = Player::with(player.dir, "fakesink sync=true");
        let playback = &mut again.playback;
        assert!(!playback.plays());
        assert_eq!(
            (playback.track(), playback.mode().volume),
            (Some(&recording), 55)
        );
        assert_eq!(playback.position().as_secs(), 30);
        // The recording does so in any queue, the other track does not.
        playback.act(Action::GoTo(0));
        assert_eq!(playback.position().as_secs(), 0);
        again.open(vec![recording]);
        assert_eq!(again.playback.position().as_secs(), 30);
        again.playback.act(Action::Previous);
        assert_eq!(again.playback.position().as_secs(), 0);
    }

    #[test]
    fn it_can_be_controlled_while_it_is_paused() {
        let mut player = Player::with(TempDir::new("paused"), "fakesink sync=true");
        let tracks = ["a.wav", "b.wav"].map(|name| Track::of(player.file(name, 20)));
        player.open(tracks.to_vec());
        let playback = &mut player.playback;
        assert!(matches!(
            player.events.recv_timeout(PATIENCE),
            Ok(Event::Started(_))
        ));
        playback.act(Action::Toggle);
        playback.tick(Instant::now() + PARK_AFTER);
        assert_eq!(playback.length().map(|length| length.as_secs()), Some(20));
        playback.act(Action::SeekBy(8));
        assert_eq!(playback.position().as_secs(), 8);
        playback.act(Action::SeekBy(-3));
        assert_eq!(playback.position().as_secs(), 5);
        playback.act(Action::Next);
        assert_eq!((playback.queue().at(), playback.length()), (1, None));
        assert!(!playback.plays());
        playback.act(Action::SeekBy(4));
        assert!(!playback.is_stopped());
        playback.act(Action::Stop);
        assert_eq!(playback.position().as_secs(), 0);
        playback.act(Action::VolumeBy(-120));
        assert_eq!(playback.mode().volume, 0);
        playback.act(Action::Remove(1));
        assert_eq!((playback.queue().len(), playback.queue().at()), (1, 0));
        playback.act(Action::Remove(0));
        playback.act(Action::Play);
        assert!(!playback.plays());
    }

    #[test]
    fn tracks_are_added_while_others_play_and_begin_where_none_does() {
        let mut player = Player::with(TempDir::new("added"), "fakesink sync=true");
        let track = |name: &str| Track::of(player.file(name, 20));
        let [a, b, c, d] = ["a.wav", "b.wav", "c.wav", "d.wav"].map(track);
        player.open(vec![a, b]);
        let playback = &mut player.playback;
        let add = |track, next| Action::Add {
            tracks: vec![track],
            next,
        };
        playback.act(add(c, true));
        let names = |playback: &Playback| {
            let tracks = playback.queue().iter().map(|entry| entry.track.name());
            tracks.collect::<String>()
        };
        assert_eq!((&*names(playback), playback.queue().at()), ("acb", 0));
        assert_eq!(playback.upcoming().unwrap().track.name(), "c");
        playback.act(Action::Pause);
        playback.act(add(d.clone(), false));
        assert_eq!(names(playback), "acbd");
        assert!(!playback.plays());
        playback.act(Action::Stop);
        playback.act(add(d, false));
        assert_eq!((playback.plays(), playback.queue().at()), (true, 4));
    }

    #[test]
    fn it_stops_by_itself_after_some_time() {
        let mut player = Player::with(TempDir::new("sleep"), "fakesink sync=true");
        let track = Track::of(player.file("a.wav", 60));
        player.open(vec![track]);
        let playback = &mut player.playback;
        playback.act(Action::Volume(50));
        let (now, minutes) = (Instant::now(), |minutes| Duration::from_mins(minutes));
        let volume = |playback: &Playback| (playback.engine.volume() * 100.0).round();
        let sleep = |playback: &Playback| (playback.mode().sleep, playback.mode().sleeps_in);
        playback.act(Action::Sleep(Sleep::Minutes(15)));
        assert_eq!(sleep(playback), (Sleep::Minutes(15), Some(15)));
        playback.tick(now + minutes(14));
        assert_eq!((playback.plays(), volume(playback)), (true, 50.0));
        playback.tick(now + minutes(15) - Duration::from_secs(10));
        assert_eq!((playback.plays(), volume(playback)), (true, 25.0));
        assert_eq!(playback.mode().volume, 50, "what the user set");
        // Changing one's mind makes it as loud as before.
        playback.act(Action::Sleep(Sleep::Off));
        assert_eq!(
            (volume(playback), sleep(playback)),
            (50.0, (Sleep::Off, None))
        );
        playback.tick(now + minutes(90));
        assert!(playback.plays());

        playback.act(Action::Sleep(Sleep::Minutes(30)));
        playback.tick(now + minutes(31));
        assert!(!playback.plays() && !playback.is_stopped(), "it is paused");
        assert_eq!(
            (volume(playback), sleep(playback)),
            (50.0, (Sleep::Off, None))
        );
        // Nor does it end twice, or play what was paused.
        playback.act(Action::Sleep(Sleep::Minutes(15)));
        playback.tick(now + minutes(16));
        assert!(!playback.plays());
        playback.act(Action::Play);
        playback.tick(now + minutes(17));
        assert!(playback.plays());
    }

    #[test]
    fn it_stops_by_itself_at_the_end_of_a_track() {
        let mut player = Player::new("sleep-end");
        let tracks = ["a.wav", "x.wav", "b.wav"].map(|name| Track::of(player.file(name, 1)));
        std::fs::remove_file(&tracks[1].path).unwrap();
        player.open(tracks.to_vec());
        player.playback.act(Action::Sleep(Sleep::EndOfTrack));
        assert_eq!(player.listen(), "a");
        let playback = &mut player.playback;
        assert!(!playback.is_stopped(), "it is ready to go on");
        assert_eq!(playback.mode().sleep, Sleep::Off);
        playback.act(Action::Play);
        assert_eq!(player.listen(), "b", "what is broken is no end");

        // The same goes for one that is repeated.
        player.playback.act(Action::Repeat(Repeat::One));
        player.playback.act(Action::GoTo(2));
        player.playback.act(Action::Sleep(Sleep::EndOfTrack));
        assert_eq!(player.listen(), "b");
        assert_eq!(player.playback.queue().at(), 2);
    }

    #[test]
    fn a_track_can_be_a_favorite_where_somebody_keeps_them() {
        let mut player = Player::new("favorite");
        let tracks = ["a.wav", "b.wav"].map(|name| Track::of(player.file(name, 1)));
        let [a, b] = [&tracks[0], &tracks[1]].map(|track| track.path.clone());
        player.open(tracks.to_vec());
        let playback = &mut player.playback;
        playback.act(Action::Favorite);
        assert_eq!(
            (playback.mode().favorite, playback.take_news()),
            (None, vec![])
        );
        playback.act(Action::Favorites(Some(HashSet::from([b]))));
        assert_eq!(playback.mode().favorite, Some(false));
        playback.act(Action::Favorite);
        assert_eq!(playback.mode().favorite, Some(true));
        playback.act(Action::Favorite);
        let news = [News::Marked(a.clone(), true), News::Marked(a, false)];
        assert_eq!(playback.take_news(), news);
        assert_eq!(playback.take_news(), []);
    }

    #[test]
    fn each_time_a_track_is_heard_counts() {
        let mut player = Player::with(TempDir::new("heard"), "fakesink sync=true");
        let track = Track::of(player.file("a.wav", 1));
        let path = track.path.clone();
        player.open(vec![track]);
        player.playback.act(Action::Repeat(Repeat::One));
        let mut heard = |time: Duration| {
            let start = Instant::now();
            while start.elapsed() < time {
                while let Ok(event) = player.events.try_recv() {
                    player.playback.take(event);
                }
                player.playback.tick(Instant::now());
                std::thread::sleep(Duration::from_millis(20));
            }
            player.playback.take_news()
        };
        let news = heard(Duration::from_millis(2800));
        assert_eq!(news, vec![News::Heard(path); 3]);
    }
}
