//! What is connected by Bluetooth, by BlueZ.
//!
//! A device is paired once, which can take an answer of the user, and connects by itself from then
//! on. BlueZ keeps what is paired, for all users.

mod agent;
mod seen;

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use hub_core::{Bluetooth, BluetoothRequest, BluetoothTrouble};
use zbus::Message;
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::message;
use zbus::zvariant::{ObjectPath, OwnedObjectPath};

use crate::bus::{self, Objects, get, why};
use crate::switch;
use crate::{News, Tell};

use agent::{Agent, Call};

const SERVICE: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";

/// Changes come in swarms, of which only the end is shown.
const SWARM: Duration = Duration::from_millis(200);
/// Pairing takes as long as the user does.
const ANSWER_WITHIN: Duration = Duration::from_secs(90);
/// How long a device can take to answer. Without an end, BlueZ waits for some that are switched off.
const DEVICE_WITHIN: Duration = Duration::from_secs(30);
/// How long BlueZ can take to see that its radio may be used again.
const ON_WITHIN: Duration = Duration::from_secs(3);

/// What the thread hears of.
pub(crate) enum Event {
    Changed,
    /// BlueZ came or went. Another one knows nothing of what was asked of it.
    Another,
    /// BlueZ asks something before a device can be used.
    Asked(Box<Message>),
    Ask(BluetoothRequest),
    /// Whether to look for devices.
    Look(bool),
    /// What was begun with the device with this path is over.
    Over(OwnedObjectPath, Option<BluetoothTrouble>),
}

/// Starts the thread. Nothing if there is no way to talk to any service.
pub(crate) fn open(tell: Tell) -> Option<Sender<Event>> {
    let (sender, events) = channel();
    let to_itself = sender.clone();
    let run = move || match Worker::new(to_itself, tell) {
        Ok(mut worker) => worker.run(&events),
        Err(error) => tracing::info!(%error, "nobody can be asked about Bluetooth"),
    };
    let thread = std::thread::Builder::new().name("bluetooth".into());
    let started = thread.spawn(run);
    started
        .inspect_err(|error| tracing::error!(%error, "cannot ask about Bluetooth"))
        .ok()?;
    Some(sender)
}

struct Worker {
    connection: Connection,
    sender: Sender<Event>,
    tell: Tell,
    objects: Objects,
    /// The devices that something was begun with, and until when it may take. After a question it
    /// takes as long as the user does.
    busy: HashMap<OwnedObjectPath, Option<Instant>>,
    agent: Agent,
    /// The one that the user did not want after all.
    refused: Option<OwnedObjectPath>,
    /// Whether to look for devices, and whether BlueZ does.
    looks: bool,
    is_searching: bool,
    /// What was told last.
    told: Option<Bluetooth>,
}

impl Worker {
    fn new(sender: Sender<Event>, tell: Tell) -> zbus::Result<Self> {
        let connection = bus::connect(ANSWER_WITHIN)?;
        bus::listen(&connection, SERVICE, &sender, |signal| match signal {
            Some(_) => Event::Changed,
            None => Event::Another,
        })?;
        hear_questions(&connection, &sender)?;
        Ok(Self {
            agent: Agent::new(connection.clone()),
            connection,
            sender,
            tell,
            objects: Objects::new(),
            busy: HashMap::new(),
            refused: None,
            looks: false,
            is_searching: false,
            told: None,
        })
    }

    fn run(&mut self, events: &Receiver<Event>) {
        self.show();
        loop {
            match self.next(events) {
                Ok(event) => self.take(event),
                Err(RecvTimeoutError::Timeout) => self.give_up(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let until = Instant::now() + SWARM;
            while let Ok(event) =
                events.recv_timeout(until.saturating_duration_since(Instant::now()))
            {
                self.take(event);
            }
            self.show();
        }
    }

    /// Waits for what happens, or until something that was begun takes too long.
    fn next(&self, events: &Receiver<Event>) -> Result<Event, RecvTimeoutError> {
        match self.busy.values().flatten().min() {
            Some(until) => events.recv_timeout(until.saturating_duration_since(Instant::now())),
            None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
        }
    }

    /// Stops what takes too long. Whoever began it hears that from BlueZ.
    fn give_up(&mut self) {
        let now = Instant::now();
        let mut late = Vec::new();
        for (device, until) in &mut self.busy {
            if until.take_if(|until| *until <= now).is_some() {
                late.push(device.clone());
            }
        }
        for path in late {
            tracing::info!(device = %path, "no answer");
            // One of them is there to be stopped.
            for method in ["CancelPairing", "Disconnect"] {
                let device = self.proxy(&path, DEVICE);
                let stop = device.and_then(|device| device.call::<_, _, ()>(method, &()));
                if let Err(error) = stop {
                    tracing::debug!(%error, method, "nothing to stop");
                }
            }
        }
    }

    /// Tells how it is now, if that is new.
    fn show(&mut self) {
        self.read();
        self.search();
        let question = self.agent.question(&self.objects);
        let is_locked = switch::is_locked();
        let is_busy = |device: &OwnedObjectPath| self.busy.contains_key(device);
        let bluetooth = seen::bluetooth(&self.objects, is_busy, is_locked, question);
        if bluetooth != self.told {
            self.told.clone_from(&bluetooth);
            (self.tell)(News::Bluetooth(bluetooth));
        }
    }

    fn read(&mut self) {
        let objects = bus::objects(&self.connection, SERVICE, "/");
        self.objects = objects
            .inspect_err(|error| tracing::debug!(%error, "Bluetooth cannot be asked for"))
            .unwrap_or_default();
    }

    fn proxy<'a>(&self, path: &'a ObjectPath<'_>, of: &'static str) -> zbus::Result<Proxy<'a>> {
        Proxy::new(&self.connection, SERVICE, path.as_str(), of)
    }

    fn adapter(&self) -> Option<OwnedObjectPath> {
        seen::adapter(&self.objects).map(|(path, _)| path.clone())
    }

    /// Has BlueZ look for devices as long as it should. Not while something is begun with one, for
    /// which it takes the same radio.
    fn search(&mut self) {
        let adapter = seen::adapter(&self.objects);
        let is_on = adapter.is_some_and(|(_, adapter)| get(adapter, "Powered") == Some(true));
        // It stops by itself when it is turned off.
        self.is_searching &= is_on;
        let should = self.looks && is_on && self.busy.is_empty();
        if should == self.is_searching {
            return;
        }
        let method = if should {
            "StartDiscovery"
        } else {
            "StopDiscovery"
        };
        let Some(adapter) = self.adapter() else {
            return;
        };
        let adapter = self.proxy(&adapter, ADAPTER);
        match adapter.and_then(|adapter| adapter.call::<_, _, ()>(method, &())) {
            Ok(()) => self.is_searching = should,
            Err(error) => {
                tracing::debug!(%error, method, "refused");
                self.is_searching = false;
            }
        }
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Changed => {}
            Event::Another => {
                self.is_searching = false;
                self.agent.forget();
            }
            Event::Asked(message) => {
                let is_ours = |device: &OwnedObjectPath| self.busy.contains_key(device);
                // Nobody sees it where the devices are not shown.
                let is_seen = self.looks;
                self.agent.take(Call::read(*message), is_ours, is_seen);
                if let Some(until) = self.agent.asks_about().and_then(|of| self.busy.get_mut(of)) {
                    *until = None;
                }
            }
            Event::Ask(request) => {
                tracing::debug!(?request, "asked about Bluetooth");
                if let Err(trouble) = self.answer(request) {
                    (self.tell)(News::BluetoothTrouble(trouble));
                }
            }
            Event::Look(looks) => {
                self.looks = looks;
                if !looks {
                    self.refuse();
                }
            }
            Event::Over(device, trouble) => {
                self.busy.remove(&device);
                self.agent.end(&device);
                let was_refused = self.refused.take_if(|refused| *refused == device);
                // The user knows, who said no.
                if let Some(trouble) = trouble.filter(|_| was_refused.is_none()) {
                    (self.tell)(News::BluetoothTrouble(trouble));
                }
            }
        }
    }

    /// Says no to what is asked now.
    fn refuse(&mut self) {
        let Some((path, is_heard)) = self.agent.refuse() else {
            return;
        };
        if !is_heard {
            let device = self.proxy(&path, DEVICE);
            let stop = device.and_then(|device| device.call::<_, _, ()>("CancelPairing", &()));
            if let Err(error) = stop {
                tracing::debug!(%error, "pairing was over already");
            }
        }
        self.refused = Some(path);
    }

    fn answer(&mut self, request: BluetoothRequest) -> Result<(), BluetoothTrouble> {
        self.read();
        let refused = |error: zbus::Error| BluetoothTrouble::Refused(why(&error));
        match request {
            BluetoothRequest::On(is_on) => self.turn(is_on).map_err(refused),
            BluetoothRequest::Pair(id) => {
                self.agent.register().map_err(refused)?;
                self.begin(&id, pair);
                Ok(())
            }
            BluetoothRequest::Connect(id) => {
                self.begin(&id, connect);
                Ok(())
            }
            BluetoothRequest::Disconnect(id) => {
                let device = path(&id).ok_or(BluetoothTrouble::Refused(id))?;
                let device = self.proxy(&device, DEVICE);
                let disconnect = device.and_then(|device| device.call("Disconnect", &()));
                disconnect.map_err(refused)
            }
            BluetoothRequest::Forget(id) => {
                let device = path(&id).ok_or(BluetoothTrouble::Refused(id))?;
                let Some(adapter) = self.adapter() else {
                    return Ok(());
                };
                let adapter = self.proxy(&adapter, ADAPTER);
                let forget = adapter.and_then(|adapter| adapter.call("RemoveDevice", &device));
                forget.map_err(refused)
            }
            BluetoothRequest::Answer(true) => {
                self.agent.accept();
                Ok(())
            }
            BluetoothRequest::Answer(false) => {
                self.refuse();
                Ok(())
            }
        }
    }

    /// Turns it on or off, with the switch of the kernel as the desktop does. So it stays that way
    /// over a restart.
    fn turn(&self, on: bool) -> zbus::Result<()> {
        let Some(adapter) = self.adapter() else {
            return Ok(());
        };
        let adapter = self.proxy(&adapter, ADAPTER)?;
        if !on {
            adapter.set_property("Powered", false)?;
        }
        if let Err(error) = switch::turn(on) {
            tracing::info!(%error, "the switch of the kernel cannot be used");
        }
        if !on {
            return Ok(());
        }
        let until = Instant::now() + ON_WITHIN;
        loop {
            match adapter.set_property("Powered", true) {
                Ok(()) => return Ok(()),
                // It has not heard of the switch yet.
                Err(_) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// Does something with the device with this `id` that takes a while, on a thread.
    fn begin(&mut self, id: &str, what: fn(&Proxy<'_>, String) -> Result<(), BluetoothTrouble>) {
        let Some(device) = path(id).filter(|device| !self.busy.contains_key(device)) else {
            return;
        };
        let name = seen::name(&self.objects, &device);
        // It takes the same radio.
        let until = Instant::now() + DEVICE_WITHIN;
        self.busy.insert(device.clone(), Some(until));
        self.search();
        let (connection, sender) = (self.connection.clone(), self.sender.clone());
        let of = device.clone();
        let run = move || {
            let proxy = Proxy::new(&connection, SERVICE, of.as_str(), DEVICE);
            let done = proxy
                .map_err(|error| BluetoothTrouble::Refused(why(&error)))
                .and_then(|device| what(&device, name));
            let _ = sender.send(Event::Over(of, done.err()));
        };
        let thread = std::thread::Builder::new().name("bluetooth-device".into());
        if let Err(error) = thread.spawn(run) {
            tracing::error!(%error, "nothing can be done with the device");
            self.busy.remove(&device);
        }
    }
}

fn path(id: &str) -> Option<OwnedObjectPath> {
    Some(ObjectPath::try_from(id).ok()?.into())
}

fn pair(device: &Proxy<'_>, name: String) -> Result<(), BluetoothTrouble> {
    if let Err(error) = device.call::<_, _, ()>("Pair", &()) {
        tracing::info!(%error, "not paired");
        return Err(BluetoothTrouble::NotPaired(name));
    }
    // From now on it may connect by itself, without anybody being asked.
    if let Err(error) = device.set_property("Trusted", true) {
        tracing::warn!(%error, "the device will ask each time");
    }
    // Not all have something to connect, such as a phone.
    if let Err(error) = device.call::<_, _, ()>("Connect", &()) {
        tracing::info!(%error, "paired but not connected");
    }
    Ok(())
}

fn connect(device: &Proxy<'_>, name: String) -> Result<(), BluetoothTrouble> {
    device.call("Connect", &()).map_err(|error| {
        tracing::info!(%error, "not connected");
        BluetoothTrouble::NotConnected(name)
    })
}

/// Hears what BlueZ asks, for as long as anybody listens.
fn hear_questions(connection: &Connection, sender: &Sender<Event>) -> zbus::Result<()> {
    let messages = MessageIterator::from(connection);
    let sender = sender.clone();
    let forward = move || {
        for message in messages.flatten() {
            let is_question = message.message_type() == message::Type::MethodCall;
            if is_question && sender.send(Event::Asked(Box::new(message))).is_err() {
                return;
            }
        }
    };
    let thread = std::thread::Builder::new().name("bluetooth-questions".into());
    let started = thread.spawn(forward);
    started.map_err(|error| zbus::Error::Failure(error.to_string()))?;
    Ok(())
}
