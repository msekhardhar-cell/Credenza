//! Networks, by NetworkManager.
//!
//! Hub keeps networks only for the user it runs for, which NetworkManager allows without the
//! password of an administrator. One is written down once it let this machine in.

mod attempt;
mod change;
mod seen;

use std::collections::HashMap;
use std::env;
use std::net::Ipv4Addr;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use hub_core::{Network, NetworkRequest, NetworkTrouble, Secret, WifiId, WifiSecurity};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::bus::{self, Objects, get, why};
use crate::{News, Tell};

use attempt::{Attempt, answers, failure};
use seen::{CONNECTED, FAILED, Profile, Rights, Settings};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const MANAGER: &str = SERVICE;
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";

/// Changes come in swarms, of which only the end is shown.
const SWARM: Duration = Duration::from_millis(200);
/// How long to wait for an answer.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);
/// How often to look for networks while they are on the screen.
const SEARCH_EVERY: Duration = Duration::from_secs(15);
/// Has a change written down for good.
const TO_DISK: u32 = 0x1;

/// What the thread hears of.
pub(crate) enum Event {
    Changed,
    /// NetworkManager came or went. Another one counts anew and knows nothing of what was begun.
    Another,
    /// What the user may do is other than before.
    Rights,
    /// How far a device is, and why.
    State {
        device: String,
        state: u32,
        reason: u32,
    },
    Ask(NetworkRequest),
    /// Whether to look for networks.
    Look(bool),
    /// Whether anybody answers with the address that is tried.
    Reached(bool),
}

/// Starts the thread. Nothing if there is no way to talk to any service.
pub(crate) fn open(tell: Tell) -> Option<Sender<Event>> {
    let (sender, events) = channel();
    let to_itself = sender.clone();
    let run = move || {
        let worker = Worker::new(to_itself, tell);
        match worker {
            Ok(mut worker) => worker.run(&events),
            Err(error) => tracing::info!(%error, "nobody can be asked about networks"),
        }
    };
    let thread = std::thread::Builder::new().name("networks".into());
    let started = thread.spawn(run);
    started
        .inspect_err(|error| tracing::error!(%error, "cannot ask about networks"))
        .ok()?;
    Some(sender)
}

struct Worker {
    connection: Connection,
    sender: Sender<Event>,
    tell: Tell,
    /// Who Hub runs for.
    user: Option<String>,
    rights: Option<Rights>,
    objects: Objects,
    profiles: Vec<Profile>,
    /// What each of them was the last time, with the number that NetworkManager gave to it.
    settings: HashMap<OwnedObjectPath, (u64, Settings)>,
    attempt: Option<Attempt>,
    /// What was told last.
    told: Option<Network>,
    /// When to look for networks again.
    search: Option<Instant>,
}

impl Worker {
    fn new(sender: Sender<Event>, tell: Tell) -> zbus::Result<Self> {
        let connection = bus::connect(ANSWER_WITHIN)?;
        bus::listen(&connection, SERVICE, &sender, event)?;
        let user = ["USER", "LOGNAME"]
            .into_iter()
            .find_map(|name| env::var(name).ok());
        Ok(Self {
            connection,
            sender,
            tell,
            user,
            rights: None,
            objects: Objects::new(),
            profiles: Vec::new(),
            settings: HashMap::new(),
            attempt: None,
            told: None,
            search: None,
        })
    }

    fn run(&mut self, events: &Receiver<Event>) {
        self.show();
        loop {
            let event = match self.search {
                Some(at) => events.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match event {
                Ok(event) => self.take(event),
                Err(RecvTimeoutError::Timeout) => {
                    self.search();
                    continue;
                }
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

    /// Tells how it is now, if that is new.
    fn show(&mut self) {
        self.read();
        let rights = self.rights.unwrap_or_default();
        let network = seen::network(&self.objects, &self.profiles, rights);
        if network != self.told {
            self.told.clone_from(&network);
            (self.tell)(News::Network(network));
        }
    }

    fn proxy<'a>(&self, path: &'a str, interface: &'static str) -> zbus::Result<Proxy<'a>> {
        Proxy::new(&self.connection, SERVICE, path, interface)
    }

    /// Asks for everything there is to know.
    fn read(&mut self) {
        let objects = bus::objects(&self.connection, SERVICE, "/org/freedesktop");
        self.objects = objects
            .inspect_err(|error| tracing::debug!(%error, "networks cannot be asked for"))
            .unwrap_or_default();
        if self.rights.is_none() && !self.objects.is_empty() {
            self.rights = self.read_rights();
        }
        let rights = self.rights.unwrap_or_default();
        let mut settings = HashMap::new();
        self.profiles.clear();
        for (path, object) in &self.objects {
            let Some(properties) = object.get(PROFILE) else {
                continue;
            };
            let version = get(properties, "VersionId");
            let known = self.settings.remove(path);
            let known = known.filter(|(known, _)| Some(*known) == version);
            // Those of other users cannot be read.
            let read = known.or_else(|| Some((version.unwrap_or(0), self.settings_of(path).ok()?)));
            let Some((known, read)) = read else {
                continue;
            };
            let flags = get(properties, "Flags").unwrap_or(0);
            let user = self.user.as_deref();
            self.profiles
                .extend(seen::profile(path, flags, &read, user, rights));
            settings.insert(path.clone(), (known, read));
        }
        self.settings = settings;
    }

    fn read_rights(&self) -> Option<Rights> {
        let manager = self.proxy(ROOT, MANAGER).ok()?;
        let all: HashMap<String, String> = manager.call("GetPermissions", &()).ok()?;
        let may = |what: &str| {
            all.get(&format!("{SERVICE}.{what}"))
                .is_some_and(|may| may == "yes")
        };
        Some(Rights {
            connects: may("network-control") && may("settings.modify.own"),
            changes_all: may("settings.modify.system"),
        })
    }

    fn settings_of(&self, path: &OwnedObjectPath) -> zbus::Result<Settings> {
        self.proxy(path, PROFILE)?.call("GetSettings", &())
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Changed => {}
            Event::Another => {
                self.rights = None;
                self.settings.clear();
                self.attempt = None;
            }
            Event::Rights => self.rights = None,
            Event::State {
                device,
                state,
                reason,
            } => self.follow(&device, state, reason),
            Event::Ask(request) => {
                tracing::debug!(?request, "asked about networks");
                if let Err(error) = self.answer(request) {
                    tracing::warn!(%error, "the system refused something about networks");
                    self.trouble(NetworkTrouble::Refused(why(&error)));
                }
            }
            Event::Look(looks) => {
                self.search = looks.then(Instant::now);
                let had_to_sign_in = self.told.as_ref().is_some_and(|of| of.sign_in.is_some());
                if looks && had_to_sign_in {
                    self.check();
                }
            }
            Event::Reached(is_reached) => {
                let is_tried = self.attempt.as_ref().is_some_and(Attempt::is_address);
                if is_tried && is_reached {
                    self.attempt = None;
                } else if is_tried {
                    self.fail(None);
                }
            }
        }
    }

    fn trouble(&self, trouble: NetworkTrouble) {
        (self.tell)(News::NetworkTrouble(trouble));
    }

    /// Has NetworkManager look whether everything can be reached now, as the user can come back from
    /// signing in. By itself it takes minutes.
    fn check(&self) {
        let manager = self.proxy(ROOT, MANAGER);
        if let Err(error) = manager.and_then(|of| of.call_noreply("CheckConnectivity", &())) {
            tracing::debug!(%error, "nobody looks what can be reached");
        }
    }

    fn search(&mut self) {
        self.search = Some(Instant::now() + SEARCH_EVERY);
        let is_on = self.told.as_ref().and_then(|network| network.wifi.as_ref());
        let card = seen::card(&self.objects).map(|card| card.path.clone());
        let Some(card) = card.filter(|_| is_on.is_some_and(|wifi| wifi.is_on)) else {
            return;
        };
        let options: HashMap<&str, Value<'_>> = HashMap::new();
        let search = self.proxy(&card, WIRELESS);
        let search = search.and_then(|card| card.call::<_, _, ()>("RequestScan", &options));
        // It is refused right after the last one.
        if let Err(error) = search {
            tracing::debug!(%error, "networks are not looked for now");
        }
    }

    fn answer(&mut self, request: NetworkRequest) -> zbus::Result<()> {
        // It counts for what there is now.
        self.read();
        match request {
            NetworkRequest::Wifi(is_on) => {
                let manager = self.proxy(ROOT, MANAGER)?;
                Ok(manager.set_property("WirelessEnabled", is_on)?)
            }
            NetworkRequest::Join(id, password) => self.join(id, password.as_ref(), false),
            NetworkRequest::JoinHidden(name, password) => {
                let security = match password {
                    Some(_) => WifiSecurity::Password,
                    None => WifiSecurity::Open,
                };
                let id = WifiId {
                    name: name.into(),
                    security,
                };
                self.join(id, password.as_ref(), true)
            }
            NetworkRequest::Leave => {
                self.attempt = None;
                let card = seen::card(&self.objects);
                let active = card.and_then(|card| seen::active(&card));
                match active {
                    Some(active) => {
                        let manager = self.proxy(ROOT, MANAGER)?;
                        manager.call("DeactivateConnection", &active)
                    }
                    None => Ok(()),
                }
            }
            NetworkRequest::Forget(id) => {
                let all = self.profiles.iter();
                let all = all.filter(|profile| profile.id == id && profile.kept.can_change);
                for profile in all {
                    self.proxy(&profile.path, PROFILE)?
                        .call::<_, _, ()>("Delete", &())?;
                }
                Ok(())
            }
            NetworkRequest::JoinItself(id, joins) => match self.best(&id) {
                Some(path) => self.change(&path, |settings| change::joins_itself(settings, joins)),
                None => Ok(()),
            },
            NetworkRequest::Address(id, address) => {
                let Some(path) = self.best(&id) else {
                    return Ok(());
                };
                let before = self.settings_of(&path)?;
                self.change(&path, |settings| {
                    change::address(settings, address.as_ref())
                })?;
                // One that is not in use shows whether it is right the next time.
                if self.used().as_ref() != Some(&path) {
                    return Ok(());
                }
                self.activate(&path)?;
                let gateway = address.and_then(|address| address.gateway);
                self.attempt = Some(Attempt::address(path, &id, before, gateway));
                Ok(())
            }
            // The page is opened by Hub.
            NetworkRequest::SignIn => Ok(()),
        }
    }

    /// Connects to the network `id`, with what is known about it or what the user gave.
    fn join(&mut self, id: WifiId, password: Option<&Secret>, hidden: bool) -> zbus::Result<()> {
        if let Some(path) = self.best(&id) {
            if let Some(password) = password {
                self.change(&path, |settings| change::password(settings, password))?;
            }
            self.activate(&path)?;
            self.attempt = Some(Attempt::known(path, &id));
            return Ok(());
        }
        let Some(card) = seen::card(&self.objects) else {
            return Ok(());
        };
        let is_enhanced = seen::is_enhanced(&self.objects, &id);
        let settings = change::new(&id, password, (hidden, is_enhanced), self.user.as_deref());
        // It is gone again if it is not let in, also if Hub is gone by then.
        let options = HashMap::from([("persist", Value::from("volatile"))]);
        let anything = ObjectPath::from_static_str_unchecked("/");
        let manager = self.proxy(ROOT, MANAGER)?;
        let (path, _, _): (
            OwnedObjectPath,
            OwnedObjectPath,
            HashMap<String, OwnedValue>,
        ) = manager.call(
            "AddAndActivateConnection2",
            &(settings, card.path, anything, options),
        )?;
        self.attempt = Some(Attempt::new(path, &id));
        Ok(())
    }

    fn best(&self, id: &WifiId) -> Option<OwnedObjectPath> {
        let used = self.used();
        let best = seen::best(&self.profiles, id, used.as_ref());
        best.map(|profile| profile.path.clone())
    }

    /// What the card is connected or connecting with.
    fn used(&self) -> Option<OwnedObjectPath> {
        seen::used(&self.objects, &seen::card(&self.objects)?)
    }

    fn activate(&self, profile: &OwnedObjectPath) -> zbus::Result<()> {
        let Some(card) = seen::card(&self.objects) else {
            return Ok(());
        };
        let anything = ObjectPath::from_static_str_unchecked("/");
        let manager = self.proxy(ROOT, MANAGER)?;
        let _: OwnedObjectPath =
            manager.call("ActivateConnection", &(profile, card.path, anything))?;
        Ok(())
    }

    /// Changes the network at `path`. Its password stays, though it is not among what is read.
    fn change(
        &self,
        path: &OwnedObjectPath,
        change: impl FnOnce(&mut Settings),
    ) -> zbus::Result<()> {
        let mut settings = self.settings_of(path)?;
        change(&mut settings);
        self.write(path, &settings)
    }

    fn write(&self, path: &OwnedObjectPath, settings: &Settings) -> zbus::Result<()> {
        let options: HashMap<&str, Value<'_>> = HashMap::new();
        let profile = self.proxy(path, PROFILE)?;
        let _: HashMap<String, OwnedValue> =
            profile.call("Update2", &(settings, TO_DISK, options))?;
        Ok(())
    }

    /// Sees whether what is tried came of it, as a device is in this `state` now.
    fn follow(&mut self, device: &str, state: u32, reason: u32) {
        if self.attempt.is_none() || (state != CONNECTED && state != FAILED) {
            return;
        }
        self.read();
        let is_card = seen::card(&self.objects).is_some_and(|card| card.path.as_str() == device);
        if !is_card {
            return;
        }
        if state == FAILED {
            self.fail(Some(reason));
            return;
        }
        let used = self.used();
        let attempt = self.attempt.take();
        let Some(attempt) = attempt.filter(|attempt| Some(attempt.path()) == used.as_ref()) else {
            return;
        };
        tracing::info!("connected to a network");
        if attempt.is_new()
            && let Err(error) = self.write(attempt.path(), &Settings::new())
        {
            // It is connected all the same, but has to be asked for the next time.
            tracing::warn!(%error, "the network cannot be kept");
        }
        if let Some(gateway) = attempt.gateway() {
            self.ask(gateway);
            self.attempt = Some(attempt);
        }
    }

    /// Asks `gateway` whether it is there, on a thread as that takes a while if not.
    fn ask(&self, gateway: Ipv4Addr) {
        let sender = self.sender.clone();
        let ask = move || {
            let _ = sender.send(Event::Reached(answers(gateway)));
        };
        let thread = std::thread::Builder::new().name("gateway".into());
        if let Err(error) = thread.spawn(ask) {
            tracing::warn!(%error, "nobody asks whether the address is right");
        }
    }

    /// Says that nothing came of what was tried, for this `reason` if NetworkManager gave one, and
    /// puts back what was before.
    fn fail(&mut self, reason: Option<u32>) {
        let Some(attempt) = self.attempt.take() else {
            return;
        };
        tracing::info!(reason, "a network cannot be used that way");
        let Some(before) = attempt.before() else {
            self.trouble(failure(&attempt, reason));
            return;
        };
        let back = self.write(attempt.path(), before);
        match back.and_then(|()| self.activate(attempt.path())) {
            Ok(()) => self.trouble(NetworkTrouble::AddressBack(attempt.title())),
            Err(error) => self.trouble(NetworkTrouble::Refused(why(&error))),
        }
    }
}

/// What a signal of NetworkManager means.
fn event(signal: Option<&zbus::Message>) -> Event {
    let Some(signal) = signal else {
        return Event::Another;
    };
    let header = signal.header();
    let member = header.member().map(|member| member.as_str());
    match (header.interface().map(|of| of.as_str()), member) {
        (Some(MANAGER), Some("CheckPermissions")) => Event::Rights,
        (Some(DEVICE), Some("StateChanged")) => {
            let body = signal.body();
            let Ok((state, _, reason)) = body.deserialize::<(u32, u32, u32)>() else {
                return Event::Changed;
            };
            let device = header.path().map(ToString::to_string).unwrap_or_default();
            Event::State {
                device,
                state,
                reason,
            }
        }
        _ => Event::Changed,
    }
}
