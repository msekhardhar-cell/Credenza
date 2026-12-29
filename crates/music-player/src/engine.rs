//! Plays tracks through GStreamer, one after the other without a gap.
//!
//! One pipeline does it all: `playbin3` finds what decodes a file, and asks for the next one
//! shortly before the current ends. GStreamer has threads of its own for that. What happens
//! is reported from one more, which waits for its messages.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use gstreamer as gst;
use gstreamer::prelude::*;

use crate::equalizer::Bands;
use crate::tap::Tap;
use crate::track::ReplayGain;

/// What goes on between decoding and the volume. `gain` is set for each track. Not with
/// `rgvolume`, which goes on with the loudness of the track before for one that says nothing.
const FILTER: &str = "audioconvert ! audio/x-raw,format=F32LE,layout=interleaved \
    ! volume name=gain ! equalizer-10bands name=equalizer ! identity name=tap";
/// What to play through instead of the device, for trying it without being heard.
const SINK: &str = "MUSIC_PLAYER_SINK";
/// The message that ends the thread.
const QUIT: &str = "quit";

/// A file to play.
#[derive(Clone, PartialEq, Debug)]
pub struct Source {
    /// What it is called in an [`Event`].
    pub id: u64,
    pub path: PathBuf,
    /// How loud it is, from 0 to 1 for as loud as the others.
    pub gain: f64,
    pub replay_gain: ReplayGain,
}

/// What has happened.
#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    /// This one can be heard now.
    Started(u64),
    /// This one cannot be played. Whatever else was playing goes on.
    Failed(u64, String),
    /// Everything there was has been played.
    Ended,
}

#[derive(Default)]
struct State {
    /// What is heard.
    current: Option<Source>,
    /// What to go on with after the track with this number, until the pipeline asks.
    next: Option<(u64, Source)>,
    /// What the pipeline has taken, but is not heard yet.
    coming: Option<Source>,
    /// The track the filter is at, which is ahead of what is heard.
    filtered: Option<Filtered>,
    plays: bool,
    /// Set until the track that was started last is heard.
    starting: bool,
    /// Whether it was told that the current track is heard. Going on with it is no news.
    told: bool,
    /// Where to start, once that is possible.
    seek: Option<Duration>,
    /// Where it is going. Until it is there, the pipeline does not know where it is.
    going: Option<Duration>,
    /// Where it is while the device is not in use.
    parked: Option<Duration>,
}

/// How loud a track is to be made.
struct Filtered {
    /// What GStreamer calls it.
    stream: String,
    gain: f64,
    replay_gain: ReplayGain,
    loudness: Loudness,
}

/// What a file says about how loud it is.
#[derive(Clone, Copy, Default)]
struct Loudness {
    /// How much louder to make the track and the album, in decibels.
    track: Option<f64>,
    album: Option<f64>,
    /// The loudest sample of either, where 1 is the most there can be.
    track_peak: Option<f64>,
    album_peak: Option<f64>,
}

impl Loudness {
    /// Takes in more of what the file says.
    fn read(&mut self, tags: &gst::TagListRef) {
        use gst::tags::{AlbumGain, AlbumPeak, TrackGain, TrackPeak};
        let Self {
            track,
            album,
            track_peak,
            album_peak,
        } = self;
        *track = tags.get::<TrackGain>().map(|tag| tag.get()).or(*track);
        *album = tags.get::<AlbumGain>().map(|tag| tag.get()).or(*album);
        *track_peak = tags.get::<TrackPeak>().map(|tag| tag.get()).or(*track_peak);
        *album_peak = tags.get::<AlbumPeak>().map(|tag| tag.get()).or(*album_peak);
    }

    /// What to multiply samples by. Where a file only says one of the two, that is used. It is
    /// never made so loud that it would be distorted.
    fn factor(&self, mode: ReplayGain) -> f64 {
        let track = self.track.map(|gain| (gain, self.track_peak));
        let album = self.album.map(|gain| (gain, self.album_peak));
        let chosen = match mode {
            ReplayGain::Off => None,
            ReplayGain::Track => track.or(album),
            ReplayGain::Album => album.or(track),
        };
        let Some((gain, peak)) = chosen else {
            return 1.0;
        };
        let factor = 10_f64.powf(gain / 20.0);
        match peak {
            Some(peak) if factor > 1.0 && peak > 0.0 => factor.min((1.0 / peak).max(1.0)),
            _ => factor,
        }
    }
}

struct Shared {
    pipeline: gst::Element,
    state: Mutex<State>,
    tap: Mutex<Tap>,
    /// What to play on once there is nothing open, if that is something else.
    device: Mutex<Option<Option<String>>>,
    report: Box<dyn Fn(Event) + Send + Sync>,
}

impl Shared {
    /// Never held while the pipeline changes its state, as that waits for threads that may
    /// want it.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn device(&self) -> MutexGuard<'_, Option<Option<String>>> {
        self.device.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Opens the device called `device` from now on, or the usual one. Not while one is open.
    fn play_on(&self, device: Option<&str>) {
        let sink = device.and_then(|device| {
            let sink = element_of(device);
            if sink.is_none() {
                tracing::warn!(device, "there is no such device; playing on the usual one");
            }
            sink
        });
        self.pipeline.set_property("audio-sink", sink);
    }

    fn tap(&self) -> MutexGuard<'_, Tap> {
        self.tap.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps what goes through `pad`, with the time it is due.
    fn take_samples(&self, pad: &gst::Pad, buffer: &gst::Buffer) -> Option<()> {
        let segment = pad.sticky_event::<gst::event::Segment>(0)?;
        let segment = segment.segment().downcast_ref::<gst::ClockTime>()?;
        let start = segment.to_running_time(buffer.pts()?)?;
        let caps = pad.current_caps()?;
        let format = caps.structure(0)?;
        let channels = format.get::<i32>("channels").ok()?;
        let rate = format.get::<i32>("rate").ok()?;
        let bytes = buffer.map_readable().ok()?;
        let samples = bytes.as_chunks::<4>().0.iter();
        let samples: Vec<_> = samples.map(|bytes| f32::from_ne_bytes(*bytes)).collect();
        let (channels, rate) = (channels.try_into().ok()?, rate.try_into().ok()?);
        self.tap().push(start.into(), &samples, channels, rate);
        Some(())
    }

    fn set_state(&self, state: gst::State) {
        if let Err(error) = self.pipeline.set_state(state) {
            // Why is in a message.
            tracing::debug!(?state, %error, "the pipeline refuses a state");
        }
    }

    /// Plays `source` from `at` on, or gets ready to if it is paused.
    fn start(&self, source: Source, at: Duration) {
        // Also takes messages back that nobody has seen yet.
        self.set_state(gst::State::Null);
        let device = self.device().take();
        if let Some(device) = device {
            self.play_on(device.as_deref());
        }
        let uri = uri(&source.path);
        let plays = {
            let mut state = self.state();
            state.coming = None;
            state.filtered = None;
            state.parked = None;
            state.starting = true;
            state.going = None;
            state.seek = (!at.is_zero()).then_some(at);
            state.current = Some(source.clone());
            state.plays && state.seek.is_none()
        };
        match uri {
            Ok(uri) => {
                self.pipeline.set_property("uri", uri);
                let state = if plays {
                    gst::State::Playing
                } else {
                    gst::State::Paused
                };
                self.set_state(state);
            }
            Err(error) => (self.report)(Event::Failed(source.id, error.to_string())),
        }
    }

    /// Where the track is.
    fn position(&self) -> Duration {
        {
            let state = self.state();
            if let Some(at) = state.parked.or(state.seek).or(state.going) {
                return at;
            }
            if state.starting {
                return Duration::ZERO;
            }
        }
        let position = self.pipeline.query_position::<gst::ClockTime>();
        position.map_or(Duration::ZERO, Duration::from)
    }

    /// Gives the pipeline the next track.
    fn go_on(&self) {
        let mut state = self.state();
        // A short one may be over before anybody heard of it. What was to follow the one before
        // is itself then.
        let last = state.coming.as_ref().or(state.current.as_ref());
        let last = last.map(|source| source.id);
        let next = state.next.take();
        let Some((_, next)) = next.filter(|(after, _)| Some(*after) == last) else {
            return;
        };
        match uri(&next.path) {
            Ok(uri) => {
                state.coming = Some(next);
                drop(state);
                self.pipeline.set_property("uri", uri);
            }
            Err(error) => {
                drop(state);
                (self.report)(Event::Failed(next.id, error.to_string()));
            }
        }
    }

    fn take_message(&self, message: &gst::Message) {
        use gst::MessageView;
        match message.view() {
            MessageView::StreamStart(_) => {
                let mut state = self.state();
                // The one after a short track can be on its way before this is heard of.
                let first = std::mem::replace(&mut state.starting, false);
                let coming = if first { None } else { state.coming.take() };
                if let Some(coming) = coming {
                    state.current = Some(coming);
                    state.told = false;
                }
                let news = !std::mem::replace(&mut state.told, true);
                let id = state.current.as_ref().filter(|_| news);
                let id = id.map(|source| source.id);
                drop(state);
                if let Some(id) = id {
                    (self.report)(Event::Started(id));
                }
            }
            MessageView::AsyncDone(_) => {
                let mut state = self.state();
                let seek = state.seek.take();
                state.going = None;
                let plays = state.plays;
                drop(state);
                if let Some(at) = seek {
                    self.seek(at);
                    if plays {
                        self.set_state(gst::State::Playing);
                    }
                }
            }
            MessageView::Eos(_) => {
                let state = self.state();
                // There was nothing in it to be heard.
                let empty = state.starting;
                let id = state.current.as_ref().map(|source| source.id);
                drop(state);
                match id {
                    Some(id) if empty => {
                        (self.report)(Event::Failed(id, "there is nothing to hear".into()));
                    }
                    _ => (self.report)(Event::Ended),
                }
            }
            MessageView::Error(error) => {
                tracing::debug!(details = ?error.debug(), "GStreamer: {}", error.error());
                self.fail(error.error().to_string());
            }
            _ => {}
        }
    }

    /// Something is wrong with what is playing, or already with the one after it.
    fn fail(&self, reason: String) {
        let at = self.position();
        let mut state = self.state();
        let coming = state.coming.take();
        let current = state.current.clone();
        state.starting = false;
        drop(state);
        match (coming, current) {
            (Some(coming), Some(current)) => {
                // The rest of this one can still be heard.
                self.start(current, at);
                (self.report)(Event::Failed(coming.id, reason));
            }
            (_, Some(current)) => {
                self.set_state(gst::State::Null);
                (self.report)(Event::Failed(current.id, reason));
            }
            _ => {}
        }
    }

    fn seek(&self, at: Duration) {
        self.state().going = Some(at);
        let at = gst::ClockTime::try_from(at).unwrap_or(gst::ClockTime::ZERO);
        if let Err(error) = self.pipeline.seek_simple(gst::SeekFlags::FLUSH, at) {
            tracing::warn!(%error, "cannot go to another place");
            self.state().going = None;
        }
    }

    /// Sets how loud a track is made, when the first part of it gets to the filter.
    fn enter_filter(&self, filter: &gst::Element, stream: &str) {
        let mut state = self.state();
        let before = state.filtered.as_ref();
        // It is told again after going to another place in it.
        if before.is_some_and(|before| before.stream == stream) {
            return;
        }
        let coming = state.coming.as_ref().filter(|_| before.is_some());
        let Some(source) = coming.or(state.current.as_ref()) else {
            return;
        };
        let gain = source.gain;
        state.filtered = Some(Filtered {
            stream: stream.into(),
            gain,
            replay_gain: source.replay_gain,
            loudness: Loudness::default(),
        });
        drop(state);
        filter.set_property("volume", gain);
    }

    /// The same, when what the file says about itself gets there.
    fn take_tags(&self, filter: &gst::Element, tags: &gst::TagListRef) {
        let mut state = self.state();
        let Some(filtered) = &mut state.filtered else {
            return;
        };
        filtered.loudness.read(tags);
        let factor = filtered.loudness.factor(filtered.replay_gain);
        // As much as the element can do.
        let gain = (filtered.gain * factor).clamp(0.0, 10.0);
        drop(state);
        filter.set_property("volume", gain);
    }
}

fn uri(path: &Path) -> Result<gst::glib::GString> {
    if !path.is_file() {
        return Err(anyhow!("the file is gone"));
    }
    Ok(gst::glib::filename_to_uri(path, None)?)
}

/// Plays one track after the other. Dropping it is the end of that.
pub struct Engine {
    shared: Arc<Shared>,
    equalizer: gst::Element,
    /// Not when trying it without being heard.
    has_device: bool,
}

impl Engine {
    /// Gets ready to play through the device called `device`, or else the usual one. `report`
    /// is told what happens, on another thread.
    pub fn new(
        device: Option<&str>,
        report: impl Fn(Event) + Send + Sync + 'static,
    ) -> Result<Self> {
        let sink = std::env::var(SINK).ok();
        Self::through(sink.as_deref(), device, report)
    }

    /// The same, through the element that `sink` describes.
    pub fn through(
        sink: Option<&str>,
        device: Option<&str>,
        report: impl Fn(Event) + Send + Sync + 'static,
    ) -> Result<Self> {
        gst::init().context("GStreamer does not start")?;
        let pipeline = gst::ElementFactory::make("playbin3").build();
        let pipeline = pipeline.context("GStreamer lacks its basic plugins")?;
        // No pictures in it, and no videos.
        pipeline.set_property_from_str("flags", "audio+soft-volume");
        // The first equalizers of a process must not be made at once: GStreamer registers a type
        // for them without a lock, and crashes. Only tests have several.
        static ONE_BY_ONE: Mutex<()> = Mutex::new(());
        let one = ONE_BY_ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let filter = gst::parse::bin_from_description(FILTER, true);
        drop(one);
        let filter = filter.context("GStreamer lacks its good plugins")?;
        pipeline.set_property("audio-filter", &filter);
        if let Some(sink) = sink {
            let sink = gst::parse::bin_from_description(sink, true);
            pipeline.set_property("audio-sink", sink.with_context(|| format!("in {SINK}"))?);
        }
        let shared = Arc::new(Shared {
            pipeline,
            state: Mutex::default(),
            tap: Mutex::default(),
            device: Mutex::default(),
            report: Box::new(report),
        });
        connect(&shared, &filter)?;
        let equalizer = filter.by_name("equalizer");
        let engine = Self {
            shared,
            equalizer: equalizer.context("the filter has no equalizer")?,
            has_device: sink.is_none(),
        };
        if device.is_some() {
            engine.set_device(device);
        }
        Ok(engine)
    }

    /// Plays `source` from `at` on, or gets ready to if it is paused. `next` is forgotten.
    pub fn play(&self, source: Source, at: Duration) {
        let mut state = self.shared.state();
        state.next = None;
        state.told = false;
        drop(state);
        self.shared.start(source, at);
    }

    /// Stops, and plays through the device called `device` from the next track on, or the usual
    /// one.
    pub fn set_device(&self, device: Option<&str>) {
        if !self.has_device {
            return;
        }
        self.stop();
        self.shared.device().take();
        self.shared.play_on(device);
    }

    /// Plays through `device` from the next time on that it opens one. What plays goes on.
    pub fn go_on_with(&self, device: Option<String>) {
        if self.has_device {
            self.shared.device().replace(device);
        }
    }

    /// What to go on with without a gap after the track `after`. Nothing if the queue is to
    /// end, or to be asked.
    pub fn set_next(&self, after: u64, next: Option<Source>) {
        self.shared.state().next = next.map(|next| (after, next));
    }

    pub fn resume(&self) {
        let mut state = self.shared.state();
        state.plays = true;
        let parked = state.parked.take();
        let current = state.current.clone();
        // It goes on by itself once it is where it should be.
        let waits = state.seek.is_some();
        drop(state);
        match (parked, current) {
            (Some(at), Some(current)) => self.shared.start(current, at),
            _ if waits => {}
            _ => self.shared.set_state(gst::State::Playing),
        }
    }

    pub fn pause(&self) {
        self.shared.state().plays = false;
        self.shared.set_state(gst::State::Paused);
    }

    /// Lets go of the device, but not of the place in the track. For when it is paused.
    pub fn park(&self) {
        let at = self.shared.position();
        let mut state = self.shared.state();
        if state.plays || state.parked.is_some() || state.current.is_none() {
            return;
        }
        state.parked = Some(at);
        // Whatever was ahead is lost with it.
        let coming = state.coming.take();
        let after = state.current.as_ref().map(|source| source.id);
        if let Some(coming) = after.zip(coming) {
            state.next = Some(coming);
        }
        drop(state);
        self.shared.set_state(gst::State::Null);
    }

    /// Stops, and forgets what there was.
    pub fn stop(&self) {
        *self.shared.state() = State::default();
        self.shared.set_state(gst::State::Null);
    }

    pub fn position(&self) -> Duration {
        self.shared.position()
    }

    /// How long the track is, once that is known.
    pub fn length(&self) -> Option<Duration> {
        let length = self.shared.pipeline.query_duration::<gst::ClockTime>();
        length.map(Duration::from)
    }

    /// Goes to another place in the track.
    pub fn seek(&self, at: Duration) {
        let mut state = self.shared.state();
        if let Some(parked) = &mut state.parked {
            *parked = at;
            return;
        }
        if state.starting || state.seek.is_some() {
            state.seek = Some(at);
            return;
        }
        // The pipeline is already done with this one.
        let coming = state.coming.take();
        let current = state.current.clone();
        if let (Some(coming), Some(current)) = (coming, current) {
            state.next = Some((current.id, coming));
            drop(state);
            return self.shared.start(current, at);
        }
        drop(state);
        self.shared.seek(at);
    }

    /// Fills `heard` with the samples up to what is heard now, mixed to one channel and as
    /// loud as before the volume. There are [`rate`](Self::rate) in a second.
    pub fn listen(&self, heard: &mut [f32]) {
        let now = self.shared.pipeline.current_running_time();
        let now = now.filter(|_| self.shared.state().plays);
        match now {
            Some(now) => self.shared.tap().read(now.into(), heard),
            None => heard.fill(0.0),
        }
    }

    pub fn rate(&self) -> u32 {
        self.shared.tap().rate()
    }

    /// How loud each part of the sound is.
    pub fn set_equalizer(&self, bands: Bands) {
        for (band, gain) in bands.into_iter().enumerate() {
            self.equalizer.set_property(&format!("band{band}"), gain);
        }
    }

    /// How loud it is, from 0 to 1, as [`set_volume`](Self::set_volume) has it.
    #[cfg(test)]
    pub fn volume(&self) -> f64 {
        self.shared.pipeline.property::<f64>("volume").sqrt()
    }

    /// How loud it is, in percent. Squared, as loudness is heard.
    pub fn set_volume(&self, percent: f64) {
        let volume = (percent.clamp(0.0, 100.0) / 100.0).powi(2);
        self.shared.pipeline.set_property("volume", volume);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shared.set_state(gst::State::Null);
        if let Some(bus) = self.shared.pipeline.bus() {
            // The one before has flushed it.
            bus.set_flushing(false);
            let quit = gst::Structure::new_empty(QUIT);
            let _ = bus.post(gst::message::Application::new(quit));
        }
    }
}

/// Has `shared` told what the pipeline does.
fn connect(shared: &Arc<Shared>, filter: &gst::Bin) -> Result<()> {
    let weak = Arc::downgrade(shared);
    shared.pipeline.connect("about-to-finish", false, move |_| {
        if let Some(shared) = weak.upgrade() {
            shared.go_on();
        }
        None
    });

    let entry = filter
        .static_pad("sink")
        .context("the filter has no way in")?;
    let gain = filter.by_name("gain").context("the filter has no volume")?;
    let weak = Arc::downgrade(shared);
    entry.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
        let event = info.event().map(|event| event.view());
        match (weak.upgrade(), event) {
            (Some(shared), Some(gst::EventView::StreamStart(start))) => {
                shared.enter_filter(&gain, start.stream_id());
            }
            (Some(shared), Some(gst::EventView::Tag(tag))) => shared.take_tags(&gain, tag.tag()),
            _ => {}
        }
        gst::PadProbeReturn::Ok
    });

    let tap = filter.by_name("tap").and_then(|tap| tap.static_pad("src"));
    let weak = Arc::downgrade(shared);
    tap.context("the filter has no tap")?
        .add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
            if let (Some(shared), Some(buffer)) = (weak.upgrade(), info.buffer()) {
                // Nothing if it has no time, which only something broken has.
                let _ = shared.take_samples(pad, buffer);
            }
            gst::PadProbeReturn::Ok
        });

    let bus = shared.pipeline.bus().context("the pipeline has no bus")?;
    let weak = Arc::downgrade(shared);
    let thread = std::thread::Builder::new().name("playback".into());
    thread.spawn(move || {
        for message in bus.iter_timed(gst::ClockTime::NONE) {
            let is_quit = matches!(message.view(), gst::MessageView::Application(message)
                if message.structure().is_some_and(|structure| structure.name() == QUIT));
            let Some(shared) = weak.upgrade().filter(|_| !is_quit) else {
                return;
            };
            shared.take_message(&message);
        }
    })?;
    Ok(())
}

/// The devices that can be played on, by the names the system has for them, each with what
/// PipeWire or PulseAudio call it.
pub fn devices() -> Vec<(String, Option<String>)> {
    let devices = found_devices().into_iter();
    let named = devices.map(|(name, device)| {
        let node = node_of(&device);
        (name, node)
    });
    let mut named: Vec<_> = named.collect();
    if named.iter().any(|(_, node)| node.is_some()) {
        // The others are the same hardware, which one of these has.
        named.retain(|(_, node)| node.is_some());
    }
    named
}

fn found_devices() -> Vec<(String, gst::Device)> {
    if gst::init().is_err() {
        return Vec::new();
    }
    let monitor = gst::DeviceMonitor::new();
    monitor.add_filter(Some("Audio/Sink"), None);
    if monitor.start().is_err() {
        return Vec::new();
    }
    let devices = monitor.devices();
    monitor.stop();
    let named = devices
        .into_iter()
        .map(|device| (device.display_name().to_string(), device));
    let mut named: Vec<_> = named.collect();
    named.sort_by(|(one, _), (other, _)| one.cmp(other));
    named.dedup_by(|(one, _), (other, _)| one == other);
    named
}

fn node_of(device: &gst::Device) -> Option<String> {
    device.properties()?.get("node.name").ok()
}

/// What plays on `device`, which is either of its names.
fn element_of(device: &str) -> Option<gst::Element> {
    let mut devices = found_devices().into_iter();
    let (_, device) = devices
        .find(|(name, found)| name == device || node_of(found).as_deref() == Some(device))?;
    let element = device.create_element(None);
    element
        .inspect_err(|error| tracing::warn!(%error, "cannot use a device"))
        .ok()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::*;
    use std::f64::consts::TAU;

    use crate::equalizer::Equalizer;
    use crate::testing::{RATE, TempDir, sample, tone, wave};

    const PATIENCE: Duration = Duration::from_secs(10);

    fn source(id: u64, path: PathBuf) -> Source {
        Source {
            id,
            path,
            gain: 1.0,
            replay_gain: ReplayGain::Album,
        }
    }

    /// An engine that writes what it plays to `file`.
    fn engine(file: &Path) -> (Engine, Receiver<Event>) {
        let sink = format!(
            "audioconvert ! audio/x-raw,format=F32LE,channels=1 ! filesink location={}",
            file.display()
        );
        through(&sink)
    }

    fn through(sink: &str) -> (Engine, Receiver<Event>) {
        let (sender, events) = channel();
        let sender = Mutex::new(sender);
        let report = move |event| {
            let _ = sender.lock().unwrap().send(event);
        };
        (Engine::through(Some(sink), None, report).unwrap(), events)
    }

    fn samples(file: &Path) -> Vec<f64> {
        let bytes = std::fs::read(file).unwrap();
        let samples = bytes.as_chunks::<4>().0.iter();
        samples
            .map(|bytes| f64::from(f32::from_le_bytes(*bytes)))
            .collect()
    }

    #[test]
    fn tracks_follow_each_other_without_a_gap() {
        let dir = TempDir::new("gapless");
        let first = dir.write("a b#1.wav", tone(0, 30_000));
        let second = dir.write("2.wav", tone(30_000, 50_000));
        let out = dir.path().join("out");
        let (engine, events) = engine(&out);
        engine.set_volume(100.0);
        engine.play(source(1, first), Duration::ZERO);
        engine.set_next(
            1,
            Some(Source {
                gain: 0.5,
                ..source(2, second)
            }),
        );
        engine.resume();
        for expected in [Event::Started(1), Event::Started(2), Event::Ended] {
            assert_eq!(events.recv_timeout(PATIENCE), Ok(expected));
        }
        drop(engine);
        let heard = samples(&out);
        assert_eq!(heard.len(), 50_000);
        for (at, heard) in heard.into_iter().enumerate() {
            let gain = if at < 30_000 { 1.0 } else { 0.5 };
            let expected = sample(at as u32) * gain;
            assert!((heard - expected).abs() < 0.001, "{at}: {heard} {expected}");
        }
    }

    #[test]
    fn what_cannot_be_played_is_told_and_the_rest_is_heard() {
        let dir = TempDir::new("broken");
        let good = dir.write("1.wav", tone(0, 20_000));
        let broken = dir.write("2.mp3", "this is no music");
        let (engine, events) = engine(&dir.path().join("out"));
        engine.resume();
        let failed = |event| matches!(event, Ok(Event::Failed(2, _)));
        for path in [broken.clone(), dir.path().join("gone.mp3")] {
            engine.play(source(2, path), Duration::ZERO);
            assert!(failed(events.recv_timeout(PATIENCE)));
        }
        engine.play(source(1, good), Duration::ZERO);
        engine.set_next(1, Some(source(2, broken)));
        let events: Vec<_> = std::iter::from_fn(|| {
            let event = events.recv_timeout(PATIENCE).unwrap();
            (event != Event::Ended).then_some(event)
        })
        .collect();
        assert!(events.contains(&Event::Started(1)), "{events:?}");
        assert!(
            events.iter().any(|event| failed(Ok(event.clone()))),
            "{events:?}"
        );
        assert!(!events.contains(&Event::Started(2)), "{events:?}");
    }

    #[test]
    fn it_can_be_paused_and_go_on_from_another_place() {
        let dir = TempDir::new("places");
        let track = dir.write("1.wav", tone(0, 10 * RATE));
        let (engine, events) = through("fakesink sync=true");
        let second = Duration::from_secs(1);
        engine.play(source(1, track), 4 * second);
        assert_eq!(engine.position(), 4 * second);
        assert_eq!(events.recv_timeout(PATIENCE), Ok(Event::Started(1)));
        engine.park();
        let near = |to: Duration| {
            let at = engine.position();
            assert!(at.abs_diff(to) < second / 2, "{at:?} is not {to:?}");
        };
        near(4 * second);
        engine.seek(6 * second);
        near(6 * second);
        engine.resume();
        while engine.length().is_none() {
            std::thread::sleep(second / 100);
        }
        std::thread::sleep(second / 4);
        near(6 * second + second / 4);
        assert_eq!(engine.length(), Some(10 * second));
        engine.seek(2 * second);
        assert_eq!(engine.position(), 2 * second, "it is on its way");
        engine.pause();
        std::thread::sleep(second / 4);
        near(2 * second);
        engine.stop();
        assert_eq!(engine.position(), Duration::ZERO);
        assert!(events.try_recv().is_err(), "it is no news that it goes on");
    }

    #[test]
    fn what_is_heard_now_can_be_listened_to() {
        let dir = TempDir::new("listen");
        // Loud in the third second only, and decoded long before.
        let mut wave = tone(0, 5 * RATE);
        for (at, byte) in wave[44..].iter_mut().enumerate() {
            if at as u32 / 2 / RATE != 2 {
                *byte = 0;
            }
        }
        let track = dir.write("1.wav", wave);
        let (engine, events) = through("fakesink sync=true");
        engine.set_volume(10.0);
        engine.play(source(1, track), Duration::from_millis(1500));
        engine.resume();
        assert_eq!(events.recv_timeout(PATIENCE), Ok(Event::Started(1)));
        let mut heard = [0.0; 1024];
        let mut loudest = |engine: &Engine| {
            engine.listen(&mut heard);
            heard.iter().fold(0.0, |peak: f32, one| one.abs().max(peak))
        };
        let mut checked = [0, 0];
        while engine.position() < Duration::from_millis(3300) {
            let (before, peak) = (engine.position(), loudest(&engine));
            // Not too close to where it changes.
            match before.as_millis() {
                1550..1950 | 3050.. => {
                    assert!(peak < 0.01, "{before:?}: {peak}");
                    checked[0] += 1;
                }
                2050..2950 => {
                    assert!((0.45..0.55).contains(&peak), "{before:?}: {peak}");
                    checked[1] += 1;
                }
                _ => {}
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(checked.iter().all(|count| *count > 5), "{checked:?}");
        assert_eq!(engine.rate(), RATE);
        engine.seek(Duration::from_millis(2100));
        std::thread::sleep(Duration::from_millis(300));
        assert!(loudest(&engine) > 0.45);
        engine.pause();
        assert!(loudest(&engine) < 0.01);
    }

    /// How loud each of `tones` still is behind the equalizer, once that has settled, in decibels
    /// compared to before. All are in one file, as beginning one can take forever (ADR-0056).
    fn behind(equalizer: Equalizer, tones: &[Vec<i16>]) -> Vec<f64> {
        let dir = TempDir::new("equalizer");
        let all = tones.concat();
        let track = dir.write("1.wav", wave(&all));
        let out = dir.path().join("out");
        let (engine, events) = engine(&out);
        engine.set_volume(100.0);
        engine.set_equalizer(equalizer.bands());
        engine.play(source(1, track), Duration::ZERO);
        engine.resume();
        for expected in [Event::Started(1), Event::Ended] {
            assert_eq!(events.recv_timeout(PATIENCE), Ok(expected));
        }
        drop(engine);
        let heard = samples(&out);
        assert_eq!(heard.len(), all.len());
        let before = all.iter().map(|one| f64::from(*one) / 32_768.0);
        let before: Vec<_> = before.collect();
        if equalizer == Equalizer::Off {
            assert!(before == heard, "not a sample changes");
        }
        let power = |samples: &[f64]| -> f64 {
            let settled = &samples[samples.len() / 2..];
            settled.iter().map(|one| one * one).sum()
        };
        let mut from = 0;
        let decibels = tones.iter().map(|tone| {
            let part = from..from + tone.len();
            from = part.end;
            10.0 * (power(&heard[part.clone()]) / power(&before[part])).log10()
        });
        decibels.collect()
    }

    #[test]
    fn an_equalizer_only_makes_parts_quieter() {
        let tone = |hertz: f64| {
            let wave = |at: u32| (TAU * hertz * f64::from(at) / f64::from(RATE)).sin();
            let wave = (0..RATE / 2).map(|at| (wave(at) * 32_000.0) as i16);
            wave.collect::<Vec<_>>()
        };
        let tones = [60.0, 120.0, 470.0, 950.0, 3800.0, 12_500.0].map(tone);
        for equalizer in Equalizer::ALL {
            let decibels = behind(equalizer, &tones);
            let [deep, _, _, middle, _, high] = decibels[..] else {
                panic!("a tone is missing");
            };
            let least = decibels.iter().copied().fold(f64::MIN, f64::max);
            assert!((-1.0..0.1).contains(&least), "{equalizer:?} {decibels:.1?}");
            let is_so = match equalizer {
                Equalizer::Off => decibels.iter().all(|one| *one == 0.0),
                Equalizer::Bass => deep > middle + 4.0 && deep > high + 4.0,
                Equalizer::Treble => high > middle + 4.0 && high > deep + 4.0,
                Equalizer::Vocal => middle > deep + 4.0 && middle > high + 3.0,
                Equalizer::Pop => middle > deep + 1.0 && middle > high + 1.0,
                Equalizer::Classical => deep > high + 3.0,
                _ => deep > middle + 2.0 && high > middle + 2.0,
            };
            assert!(is_so, "{equalizer:?} {decibels:.1?}");
        }
    }

    #[test]
    fn nothing_is_made_so_loud_that_it_is_distorted() {
        let quiet = |peak| Loudness {
            track: Some(6.0206),
            track_peak: peak,
            ..Loudness::default()
        };
        let near = |one: f64, other: f64| (one - other).abs() < 0.001;
        assert!(near(quiet(None).factor(ReplayGain::Album), 2.0));
        assert!(near(quiet(Some(0.8)).factor(ReplayGain::Track), 1.25));
        assert!(near(quiet(Some(1.2)).factor(ReplayGain::Track), 1.0));
        assert!(near(quiet(None).factor(ReplayGain::Off), 1.0));
    }

    /// WAV has no field for it, so this goes by FLAC, whose encoder may be missing.
    #[test]
    fn replay_gain_is_that_of_each_track() {
        let dir = TempDir::new("replaygain");
        gst::init().unwrap();
        let flac = |name: &str, tags: &str| {
            let path = dir.path().join(name);
            let encode = format!(
                "audiotestsrc num-buffers=20 volume=0.5 ! audio/x-raw,rate=44100,channels=1 \
                 ! taginject tags=\"{tags}\" ! flacenc ! filesink location={}",
                path.display()
            );
            let pipeline = gst::parse::launch(&encode).ok()?;
            pipeline.set_state(gst::State::Playing).ok()?;
            let end = [gst::MessageType::Eos, gst::MessageType::Error];
            let bus = pipeline.bus()?;
            let end = bus.timed_pop_filtered(gst::ClockTime::from_seconds(10), &end)?;
            pipeline.set_state(gst::State::Null).ok()?;
            (end.type_() == gst::MessageType::Eos).then_some(path)
        };
        let tags = "title=a,replaygain-track-gain=(double)-6.0206,\
            replaygain-album-gain=(double)-12.0412";
        let (Some(quiet), Some(plain)) = (flac("1.flac", tags), flac("2.flac", "title=b")) else {
            eprintln!("skipped: GStreamer cannot write FLAC here");
            return;
        };
        let peak = |samples: &[f64]| samples.iter().fold(0.0, |peak, one| one.abs().max(peak));
        for (mode, expected) in [
            (ReplayGain::Track, 0.25),
            (ReplayGain::Album, 0.125),
            (ReplayGain::Off, 0.5),
        ] {
            let out = dir.path().join("out");
            let (engine, events) = engine(&out);
            engine.set_volume(100.0);
            let of = |id, path: &PathBuf| Source {
                replay_gain: mode,
                ..source(id, path.clone())
            };
            engine.play(of(1, &quiet), Duration::ZERO);
            engine.set_next(1, Some(of(2, &plain)));
            engine.resume();
            while events.recv_timeout(PATIENCE).unwrap() != Event::Ended {}
            drop(engine);
            let heard = samples(&out);
            let (first, second) = heard.split_at(heard.len() / 2);
            let (first, second) = (peak(&first[..first.len() - 100]), peak(&second[100..]));
            assert!((first - expected).abs() < 0.01, "{mode:?}: {first}");
            assert!(
                (second - 0.5).abs() < 0.01,
                "{mode:?}, without tags: {second}"
            );
        }
    }
}
