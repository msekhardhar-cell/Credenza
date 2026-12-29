//! The server that has the sound of the system, on a thread of its own.
//!
//! Whatever changes there, everything is asked for again: it is little, and nothing can be missed.
//! That a device is to be used takes several [`Step`]s, of which each is taken once the server says
//! what came of the one before.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::introspect::{
    CardInfo, CardPortInfo, Introspector, SinkInfo, SourceInfo,
};
use libpulse_binding::context::subscribe::InterestMaskSet;
use libpulse_binding::context::{Context, FlagSet, State as Link};
use libpulse_binding::def::PortAvailable;
use libpulse_binding::direction;
use libpulse_binding::mainloop::api::Mainloop as _;
use libpulse_binding::mainloop::events::io::FlagSet as Io;
use libpulse_binding::mainloop::standard::{IterateResult, Mainloop};
use libpulse_binding::proplist::properties;
use libpulse_binding::volume::{ChannelVolumes, Volume};

use super::{Card, Device, Place, Port, Profile, State, Step, Stream, named};

/// What Hub is called there.
const NAME: &str = "Credenza";
/// How long to wait before looking for a server that is gone or not there yet.
const RETRY_AFTER: Duration = Duration::from_secs(2);
/// What to call the usual device so that there is none, and the server takes the best there is.
const NOBODY: &str = "@NONE@";

/// How far Hub may go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reach {
    /// Only to look, as from within a Flatpak.
    Look,
    /// To change devices, and where its own programs play. Which device is the usual one is up to the
    /// desktop.
    Own,
    /// Everything, as there is nobody else.
    Everything,
}

enum Ask {
    /// To play there from now on, or on what the system takes. `now` if the user just said so.
    Play {
        place: Option<Place>,
        now: bool,
    },
    Volume(Option<String>, u32),
    Mute(Option<String>, bool),
    Record(String),
    RecordVolume(u32),
}

type Shared = Arc<Mutex<Option<State>>>;

/// The sound of the system: what there is, and what can be changed. Nothing waits for the server.
pub struct SystemSound {
    asks: Sender<Ask>,
    /// Has the thread look what was asked, and that this is gone.
    wake: UnixStream,
    state: Shared,
    thread: JoinHandle<()>,
}

impl SystemSound {
    /// Begins to follow it. `changed` is called on another thread each time there is something new to
    /// show. `is_ours` says whether the process with this number is one of Hub, which has its sound
    /// moved along.
    pub fn open(
        reach: Reach,
        is_ours: fn(u32) -> bool,
        changed: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        let (asks, asked) = channel();
        let (wake, woken) = UnixStream::pair()?;
        wake.set_nonblocking(true)?;
        woken.set_nonblocking(true)?;
        let state = Shared::default();
        let mut thread = Thread {
            reach,
            is_ours,
            changed: Box::new(changed),
            asked,
            woken,
            state: state.clone(),
            chosen: None,
            wish: None,
        };
        let name = std::thread::Builder::new().name("system sound".into());
        let thread = name.spawn(move || thread.run())?;
        Ok(Self {
            asks,
            wake,
            state,
            thread,
        })
    }

    /// Lets go of it once all that was asked is done.
    pub fn finish(self) {
        let Self {
            asks, wake, thread, ..
        } = self;
        drop((asks, wake));
        if thread.join().is_err() {
            tracing::warn!("the sound of the system was left in a hurry");
        }
    }

    /// What there is. Nothing without a server.
    pub fn state(&self) -> Option<State> {
        lock(&self.state).clone()
    }

    /// Says what was chosen earlier. That is brought about, now and whenever it is plugged in again.
    pub fn keep(&self, place: Option<Place>) {
        self.ask(Ask::Play { place, now: false });
    }

    /// Has everything of Hub come out at `place` from now on, or where the system takes it.
    pub fn play_at(&self, place: Option<Place>) {
        self.ask(Ask::Play { place, now: true });
    }

    /// Makes the device `node`, or the usual one if that is not there, as loud as `percent`.
    pub fn set_volume(&self, node: Option<&str>, percent: u32) {
        self.at_once(node, |sink| sink.volume = percent);
        self.ask(Ask::Volume(node.map(String::from), percent));
    }

    /// Has the same device be silent, or not any more.
    pub fn set_muted(&self, node: Option<&str>, on: bool) {
        self.at_once(node, |sink| sink.is_muted = on);
        self.ask(Ask::Mute(node.map(String::from), on));
    }

    /// Records from the device `node` from now on.
    pub fn record_from(&self, node: &str) {
        self.ask(Ask::Record(node.into()));
    }

    /// Makes what is recorded from as loud as `percent`.
    pub fn set_record_volume(&self, percent: u32) {
        if let Some(state) = &mut *lock(&self.state) {
            let usual = state.default_source.clone();
            let mut sources = state.sources.iter_mut();
            if let Some(source) = sources.find(|source| Some(&source.name) == usual.as_ref()) {
                source.volume = percent;
            }
        }
        self.ask(Ask::RecordVolume(percent));
    }

    /// Says it before the server does: a slider that is held asks again before that.
    fn at_once(&self, node: Option<&str>, change: impl FnOnce(&mut Device)) {
        if let Some(state) = &mut *lock(&self.state)
            && let Some(index) = state.sink(node).map(|sink| sink.index)
            && let Some(sink) = state.sinks.iter_mut().find(|sink| sink.index == index)
        {
            change(sink);
        }
    }

    fn ask(&self, ask: Ask) {
        // If the thread is gone, there is no sound to change.
        let _ = self.asks.send(ask);
        // If it is full, the thread will look anyway.
        let _ = (&self.wake).write(&[0]);
    }
}

fn lock(state: &Shared) -> std::sync::MutexGuard<'_, Option<State>> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why there is no server any more.
enum Over {
    /// Hub does not want it.
    Unwanted,
    /// It is gone, or was never there.
    Lost,
}

/// What was chosen to play on.
struct Chosen {
    place: Place,
    /// Whether it was there when the server said something last.
    is_there: bool,
}

/// What is being brought about.
struct Wish {
    place: Place,
    /// What was asked of the server last. It is not asked twice, as it may just take its time.
    last: Option<Step>,
}

struct Thread {
    reach: Reach,
    is_ours: fn(u32) -> bool,
    changed: Box<dyn Fn() + Send>,
    asked: Receiver<Ask>,
    woken: UnixStream,
    state: Shared,
    chosen: Option<Chosen>,
    wish: Option<Wish>,
}

impl Thread {
    fn run(&mut self) {
        loop {
            match self.follow() {
                Over::Unwanted => return,
                Over::Lost => {}
            }
            if lock(&self.state).take().is_some() {
                tracing::warn!("the sound of the system is gone");
                (self.changed)();
            }
            // What is chosen meanwhile counts once there is a server.
            match self.asked.recv_timeout(RETRY_AFTER) {
                Ok(ask) => self.remember(&ask),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Talks to the server until one of both is gone.
    fn follow(&mut self) -> Over {
        let Some(mut link) = Server::open(&self.woken) else {
            return Over::Lost;
        };
        if let Some(chosen) = &mut self.chosen {
            chosen.is_there = false;
        }
        loop {
            if !link.wait() {
                return Over::Lost;
            }
            loop {
                match self.asked.try_recv() {
                    Ok(ask) => {
                        self.remember(&ask);
                        self.answer(ask, &mut link);
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        link.settle();
                        return Over::Unwanted;
                    }
                }
            }
            if let Some(state) = link.news() {
                self.take(state, &mut link);
            }
        }
    }

    /// Takes in what `ask` changes for later.
    fn remember(&mut self, ask: &Ask) {
        let Ask::Play { place, now } = ask else {
            return;
        };
        // More can be known of the same one than before, which is no reason to begin anew.
        let known = self.chosen.take().filter(|_| !*now);
        let known = known.map(|known| (known.place.port, known.is_there));
        self.chosen = place.clone().map(|place| Chosen {
            is_there: place.port.is_some() && known == Some((place.port.clone(), true)),
            place,
        });
        self.wish = place
            .clone()
            .filter(|_| *now)
            .map(|place| Wish { place, last: None });
    }

    fn answer(&mut self, ask: Ask, link: &mut Server) {
        if self.reach == Reach::Look {
            return;
        }
        let state = lock(&self.state).clone().unwrap_or_default();
        match ask {
            Ask::Play { place: None, now } => {
                if self.reach == Reach::Everything {
                    link.set_default(NOBODY);
                } else if let Some(usual) = state.default_sink.as_ref().filter(|_| now) {
                    self.bring(&state, usual, link);
                }
            }
            // The way there begins with what the server says next, or said already.
            Ask::Play { .. } => self.take(state, link),
            Ask::Volume(node, percent) => {
                if let Some(sink) = state.sink(node.as_deref()) {
                    link.set_volume(&sink.name, percent);
                }
            }
            Ask::Mute(node, on) => {
                if let Some(sink) = state.sink(node.as_deref()) {
                    link.mute(&sink.name, on);
                }
            }
            Ask::Record(node) => link.record_from(&node),
            Ask::RecordVolume(percent) => {
                if let Some(source) = &state.default_source {
                    link.set_record_volume(source, percent);
                }
            }
        }
    }

    /// Goes on with what is wanted, now that this is the `state` of things.
    fn take(&mut self, state: State, link: &mut Server) {
        self.want_again(&state);
        self.go_on(&state, link);
        let shown = |state: &State| State {
            playing: Vec::new(),
            recording: Vec::new(),
            ..state.clone()
        };
        let is_new = {
            let mut known = lock(&self.state);
            let is_new = known.as_ref().map(shown) != Some(shown(&state));
            *known = Some(state);
            is_new
        };
        if is_new {
            (self.changed)();
        }
    }

    /// Wants what was chosen if it was just plugged in. While it is there it is left alone, so that
    /// headphones which are plugged in later are heard. How cards are set up on a desktop is not changed
    /// for it.
    fn want_again(&mut self, state: &State) {
        let Some(chosen) = &mut self.chosen else {
            return;
        };
        let is_there = match state.step(&chosen.place, false) {
            Step::Gone => false,
            Step::Done(_) => true,
            _ => self.reach == Reach::Everything,
        };
        let is_back = is_there && !chosen.is_there;
        chosen.is_there = is_there;
        if is_back && self.wish.is_none() {
            self.wish = Some(Wish {
                place: chosen.place.clone(),
                last: None,
            });
        }
    }

    fn go_on(&mut self, state: &State, link: &mut Server) {
        let Some(wish) = self.wish.as_mut().filter(|_| self.reach != Reach::Look) else {
            return;
        };
        // It can also be about what was wanted before.
        if link.refused.take() && wish.last.is_some() {
            tracing::warn!(place = wish.place.name, step = ?wish.last, "this was not to be had");
            self.wish = None;
            return;
        }
        let step = state.step(&wish.place, self.reach == Reach::Everything);
        if wish.last.as_ref() == Some(&step) {
            return;
        }
        tracing::debug!(
            place = wish.place.name,
            ?step,
            "on the way to another device"
        );
        match &step {
            Step::Profile(card, profile) => link.set_profile(card, profile),
            Step::Port(sink, port) => link.set_port(sink, port),
            Step::Default(sink) => link.set_default(sink),
            Step::Wait => {}
            Step::Done(sink) => {
                // The server can have made it the usual one just for now, as a device that is new.
                let is_said = wish.last == Some(Step::Default(sink.clone()));
                if self.reach == Reach::Everything && !is_said {
                    link.set_default(sink);
                }
                tracing::info!(place = wish.place.name, sink, "playing there");
                self.wish = None;
                self.bring(state, sink, link);
                return;
            }
            Step::Gone => {
                self.wish = None;
                return;
            }
        }
        wish.last = Some(step);
    }

    /// Has everything of Hub that plays or records what is played go on with the device `sink`. Where
    /// that is the usual one, the server does so by itself.
    fn bring(&self, state: &State, sink: &str, link: &mut Server) {
        if self.reach != Reach::Own {
            return;
        }
        let Some(to) = named(&state.sinks, sink).map(|sink| sink.index) else {
            return;
        };
        let is_ours = |stream: &&Stream| stream.process.is_some_and(self.is_ours);
        let playing = state.playing.iter().filter(is_ours);
        for stream in playing.filter(|stream| stream.device != to) {
            link.move_player(stream.index, sink);
        }
        let is_microphone = |index| state.sources.iter().any(|source| source.index == index);
        let recording = state.recording.iter().filter(is_ours);
        for stream in recording.filter(|stream| !is_microphone(stream.device)) {
            link.move_recorder(stream.index, &format!("{sink}.monitor"));
        }
    }
}

/// What the server says, until that is everything.
#[derive(Default)]
struct Hearing {
    state: State,
    volumes: Volumes,
    /// The process of each program, as not every stream says it.
    processes: HashMap<u32, u32>,
    /// How many answers are still to come.
    left: u32,
}

impl Hearing {
    fn stream(&self, (index, device): (u32, u32), client: Option<u32>) -> Stream {
        let process = client.and_then(|client| self.processes.get(&client));
        Stream {
            index,
            device,
            process: process.copied(),
        }
    }
}

/// How loud each channel is, for the balance between them to stay.
type Volumes = HashMap<String, ChannelVolumes>;

struct Server {
    // They go in this order: the first two are of no use without the loop.
    _wake: Box<dyn std::any::Any>,
    context: Context,
    mainloop: Mainloop,
    /// Whether something changed since it was asked for.
    is_stale: Rc<Cell<bool>>,
    hearing: Option<Rc<RefCell<Hearing>>>,
    volumes: Volumes,
    /// Whether it did not do what it was asked.
    refused: Rc<Cell<bool>>,
}

impl Server {
    /// Finds it, or nothing if there is none.
    fn open(woken: &UnixStream) -> Option<Self> {
        let mut mainloop = Mainloop::new()?;
        let mut bytes = woken.try_clone().ok()?;
        let empty = move |_, _, _| while matches!(bytes.read(&mut [0; 64]), Ok(1..)) {};
        let wake = mainloop.new_io_event(woken.as_raw_fd(), Io::INPUT, Box::new(empty))?;
        let mut context = Context::new(&mainloop, NAME)?;
        let connected = context.connect(None, FlagSet::NOAUTOSPAWN, None);
        connected
            .inspect_err(|error| tracing::debug!(%error, "no sound of the system"))
            .ok()?;
        let mut server = Self {
            _wake: Box::new(wake),
            context,
            mainloop,
            is_stale: Rc::new(Cell::new(true)),
            hearing: None,
            volumes: HashMap::new(),
            refused: Rc::default(),
        };
        while server.context.get_state() != Link::Ready {
            if !server.wait() {
                return None;
            }
        }
        let is_stale = server.is_stale.clone();
        let changed = move |_, _, _| is_stale.set(true);
        server
            .context
            .set_subscribe_callback(Some(Box::new(changed)));
        let about = InterestMaskSet::SINK
            | InterestMaskSet::SOURCE
            | InterestMaskSet::SINK_INPUT
            | InterestMaskSet::SOURCE_OUTPUT
            | InterestMaskSet::SERVER
            | InterestMaskSet::CARD;
        server.context.subscribe(about, |_| {});
        server.ask_everything();
        Some(server)
    }

    /// Waits until something happens. Returns whether the server is still there.
    fn wait(&mut self) -> bool {
        let is_good = matches!(self.mainloop.iterate(true), IterateResult::Success(_));
        is_good && !matches!(self.context.get_state(), Link::Failed | Link::Terminated)
    }

    /// Everything there is, if it said that since the last time.
    fn news(&mut self) -> Option<State> {
        let is_complete = |hearing: &Rc<RefCell<Hearing>>| hearing.borrow().left == 0;
        let heard = self.hearing.take_if(|hearing| is_complete(hearing));
        let heard = heard.map(|heard| heard.take());
        if self.hearing.is_none() && self.is_stale.get() {
            self.ask_everything();
        }
        let Hearing { state, volumes, .. } = heard?;
        self.volumes = volumes;
        Some(state)
    }

    /// Waits until all that was asked is done, as it answers in order.
    fn settle(&mut self) {
        let is_done = Rc::new(Cell::new(false));
        let done = is_done.clone();
        let server = self.context.introspect();
        server.get_server_info(move |_| done.set(true));
        while !is_done.get() && self.wait() {}
    }

    fn ask_everything(&mut self) {
        self.is_stale.set(false);
        let server = self.context.introspect();
        let hearing = Rc::new(RefCell::new(Hearing {
            left: 7,
            ..Hearing::default()
        }));
        let to = hearing.clone();
        server.get_server_info(move |info| {
            let mut to = to.borrow_mut();
            let name =
                |name: &Option<std::borrow::Cow<str>>| name.as_ref().map(|name| name.to_string());
            to.state.default_sink = name(&info.default_sink_name);
            to.state.default_source = name(&info.default_source_name);
            to.left -= 1;
        });
        // They answer in this order, so the programs are known before what they play.
        let to = hearing.clone();
        server.get_client_info_list(move |result| {
            take_in(&to, result, |to, info| {
                let process = info.proplist.get_str(properties::APPLICATION_PROCESS_ID);
                let process = process.and_then(|process| process.parse().ok());
                if let Some(process) = process {
                    to.processes.insert(info.index, process);
                }
            });
        });
        let to = hearing.clone();
        server.get_card_info_list(move |result| {
            take_in(&to, result, |to, info| to.state.cards.push(card(info)));
        });
        let to = hearing.clone();
        server.get_sink_info_list(move |result| {
            take_in(&to, result, |to, info| {
                let sink = sink(info);
                to.volumes.insert(sink.name.clone(), info.volume);
                to.state.sinks.push(sink);
            });
        });
        let to = hearing.clone();
        server.get_source_info_list(move |result| {
            take_in(&to, result, |to, info| {
                // What is played can be recorded too, which is no microphone.
                if info.monitor_of_sink.is_none() {
                    let source = source(info);
                    to.volumes.insert(source.name.clone(), info.volume);
                    to.state.sources.push(source);
                }
            });
        });
        let to = hearing.clone();
        server.get_sink_input_info_list(move |result| {
            take_in(&to, result, |to, info| {
                let stream = to.stream((info.index, info.sink), info.client);
                to.state.playing.push(stream);
            });
        });
        let to = hearing.clone();
        server.get_source_output_info_list(move |result| {
            take_in(&to, result, |to, info| {
                let stream = to.stream((info.index, info.source), info.client);
                to.state.recording.push(stream);
            });
        });
        self.hearing = Some(hearing);
    }

    /// Hears whether it did what was asked.
    fn result(&self) -> Option<Box<dyn FnMut(bool)>> {
        let refused = self.refused.clone();
        Some(Box::new(move |done| {
            if !done {
                refused.set(true);
            }
        }))
    }

    fn introspect(&self) -> Introspector {
        self.context.introspect()
    }

    fn set_profile(&mut self, card: &str, profile: &str) {
        let result = self.result();
        self.introspect()
            .set_card_profile_by_name(card, profile, result);
    }

    fn set_port(&mut self, sink: &str, port: &str) {
        let result = self.result();
        self.introspect().set_sink_port_by_name(sink, port, result);
    }

    fn set_default(&mut self, sink: &str) {
        let refused = self.refused.clone();
        self.context.set_default_sink(sink, move |done| {
            if !done {
                refused.set(true);
            }
        });
    }

    fn record_from(&mut self, source: &str) {
        self.context.set_default_source(source, |_| {});
    }

    fn mute(&mut self, sink: &str, on: bool) {
        self.introspect().set_sink_mute_by_name(sink, on, None);
    }

    fn set_volume(&mut self, sink: &str, percent: u32) {
        if let Some(volumes) = self.scaled(sink, percent) {
            self.introspect()
                .set_sink_volume_by_name(sink, &volumes, None);
        }
    }

    fn set_record_volume(&mut self, source: &str, percent: u32) {
        if let Some(volumes) = self.scaled(source, percent) {
            self.introspect()
                .set_source_volume_by_name(source, &volumes, None);
        }
    }

    /// The volumes of this device if the loudest of them is `percent`.
    fn scaled(&self, device: &str, percent: u32) -> Option<ChannelVolumes> {
        let mut volumes = *self.volumes.get(device)?;
        let whole = Volume::NORMAL.0;
        volumes.scale(Volume((percent.min(100) * whole + 50) / 100))?;
        Some(volumes)
    }

    fn move_player(&mut self, stream: u32, sink: &str) {
        self.introspect()
            .move_sink_input_by_name(stream, sink, None);
    }

    fn move_recorder(&mut self, stream: u32, source: &str) {
        self.introspect()
            .move_source_output_by_name(stream, source, None);
    }
}

/// Takes in each one of a list.
fn take_in<T>(
    hearing: &RefCell<Hearing>,
    result: ListResult<&T>,
    take: impl FnOnce(&mut Hearing, &T),
) {
    let mut hearing = hearing.borrow_mut();
    match result {
        ListResult::Item(item) => take(&mut hearing, item),
        ListResult::End | ListResult::Error => hearing.left -= 1,
    }
}

fn text(text: &Option<std::borrow::Cow<str>>) -> String {
    text.as_deref().unwrap_or_default().into()
}

fn percent(volumes: &ChannelVolumes) -> u32 {
    let whole = u64::from(Volume::NORMAL.0);
    let loudest = u64::from(volumes.max().0);
    u32::try_from((loudest * 100 + whole / 2) / whole).unwrap_or(u32::MAX)
}

fn card(info: &CardInfo) -> Card {
    let about = |key| info.proplist.get_str(key);
    let is_bluetooth = about(properties::DEVICE_BUS).as_deref() == Some("bluetooth");
    let ports = info.ports.iter();
    let ports = ports.filter(|port| port.direction.contains(direction::FlagSet::OUTPUT));
    Card {
        index: info.index,
        name: text(&info.name),
        description: about(properties::DEVICE_DESCRIPTION).unwrap_or_else(|| text(&info.name)),
        is_bluetooth,
        profile: info.active_profile.as_ref().map(|one| text(&one.name)),
        profiles: info
            .profiles
            .iter()
            .map(|profile| Profile {
                name: text(&profile.name),
                priority: profile.priority,
                is_there: profile.available,
            })
            .collect(),
        ports: ports.map(port).collect(),
    }
}

fn port(info: &CardPortInfo) -> Port {
    let product = info.proplist.get_str("device.product.name");
    Port {
        name: text(&info.name),
        description: text(&info.description),
        product: product.filter(|product| !product.trim().is_empty()),
        is_there: info.available != PortAvailable::No,
        profiles: info.profiles.iter().map(|one| text(&one.name)).collect(),
    }
}

fn sink(info: &SinkInfo) -> Device {
    let port = info.active_port.as_ref();
    Device {
        index: info.index,
        name: text(&info.name),
        description: text(&info.description),
        card: info.card,
        ports: info.ports.iter().map(|port| text(&port.name)).collect(),
        port: port.map(|port| text(&port.name)),
        volume: percent(&info.volume),
        is_muted: info.mute,
        is_empty: port.is_some_and(|port| port.available == PortAvailable::No),
    }
}

fn source(info: &SourceInfo) -> Device {
    let port = info.active_port.as_ref();
    Device {
        index: info.index,
        name: text(&info.name),
        description: text(&info.description),
        card: info.card,
        ports: info.ports.iter().map(|port| text(&port.name)).collect(),
        port: port.map(|port| text(&port.name)),
        volume: percent(&info.volume),
        is_muted: info.mute,
        is_empty: port.is_some_and(|port| port.available == PortAvailable::No),
    }
}
