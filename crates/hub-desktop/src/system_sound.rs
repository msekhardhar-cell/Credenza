//! The sound of the system (ADR-0094): what there is to play on, and what of it can be changed here.

use std::time::{Duration, Instant};

use hub_audio::{Place, Reach, Speaker, State, SystemSound as Server};
use hub_core::{Level, Microphone, Output, SystemSound as Shown};
use hub_supervisor::{is_in_flatpak, is_of_hub};

use crate::own_screen;
use crate::storage::Storage;

/// How long a command waits for the server to say what there is.
const SAID_WITHIN: Duration = Duration::from_secs(2);

/// What players are told to play on. Nothing without a desktop: the device that is chosen is that of the
/// system then, and they follow it.
pub fn told(storage: &Storage) -> Option<Output> {
    let output = || storage.settings.borrow().output();
    (!own_screen::is_all_there_is()).then(output).flatten()
}

fn reach(is_alone: bool) -> Reach {
    // PipeWire only lets a Flatpak look.
    match (is_in_flatpak(), is_alone) {
        (true, _) => Reach::Look,
        (false, true) => Reach::Everything,
        (false, false) => Reach::Own,
    }
}

/// What there is, and what can be done about it.
pub struct SystemSound {
    reach: Reach,
    /// Nothing where nobody can be asked.
    server: Option<Server>,
}

impl SystemSound {
    /// Begins to follow it. `is_alone` if there is no desktop. `changed` is called on another thread.
    pub fn open(is_alone: bool, changed: impl Fn() + Send + 'static) -> Self {
        let reach = reach(is_alone);
        let server = Server::open(reach, is_of_hub, changed);
        let server = server.inspect_err(|error| tracing::warn!(%error, "no sound of the system"));
        Self {
            reach,
            server: server.ok(),
        }
    }

    /// None at all.
    #[cfg(test)]
    pub fn none() -> Self {
        Self {
            reach: Reach::Look,
            server: None,
        }
    }

    /// Lets go of it once all that was asked is done.
    pub fn finish(self) {
        if let Some(server) = self.server {
            server.finish();
        }
    }

    /// Waits for what there is, but not for long.
    pub fn wait(&self) {
        let since = Instant::now();
        while self.server.is_some() && self.state().is_none() && since.elapsed() < SAID_WITHIN {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn state(&self) -> Option<State> {
        self.server.as_ref()?.state()
    }

    /// Everywhere that sound can come out.
    pub fn outputs(&self) -> Vec<Output> {
        let state = self.state().unwrap_or_default();
        let places = match self.reach {
            Reach::Look => state.devices(),
            Reach::Own | Reach::Everything => state.places(),
        };
        let outputs = places.into_iter();
        let outputs = outputs.map(|Place { name, node, port }| Output { name, node, port });
        outputs.collect()
    }

    /// `chosen` as the system knows it now, if there is more to know than before.
    pub fn renewed(&self, chosen: &Output) -> Option<Output> {
        let mut outputs = self.outputs().into_iter();
        // A device that was just plugged in is there before what is known of its card.
        let is_enough = |output: &Output| output.port.is_some() || chosen.port.is_none();
        let found = outputs.find(|output| is_enough(output) && output.is(chosen));
        let found = found.or_else(|| {
            // What another program calls a device: that is how it was chosen before.
            let node = self
                .node_called(&chosen.name)
                .filter(|_| chosen.port.is_none());
            let mut outputs = self.outputs().into_iter();
            outputs.find(|output| node.is_some() && output.node == node)
        })?;
        // It has no device while the card is set up for something else.
        let node = found.node.or_else(|| chosen.node.clone());
        let found = Output { node, ..found };
        (found != *chosen).then_some(found)
    }

    fn node_called(&self, name: &str) -> Option<String> {
        let devices = self.state()?.devices();
        let found = devices.into_iter().find(|device| device.name == name);
        found?.node
    }

    /// What Hub itself plays on, by the name that SDL has for it, if it is told `output`. That is also
    /// said of the usual device: SDL loses it if its card is set up in another way.
    pub fn speaker(&self, output: Option<Output>) -> Option<Speaker> {
        let node = output.as_ref().and_then(|output| output.node.as_deref());
        let there = self.state().and_then(|state| state.device(node));
        let there = there.map(|Place { name, node, .. }| Speaker { name, node });
        there.or_else(|| {
            let Output { name, node, .. } = output?;
            Some(Speaker { name, node })
        })
    }

    /// What can be changed, if `output` is chosen.
    pub fn shown(&self, output: Option<&Output>) -> Shown {
        let state = self.state().filter(|_| self.reach != Reach::Look);
        let Some(state) = state else {
            return Shown::default();
        };
        let level = state.level(self.device(output)).map(|level| Level {
            volume: level.volume,
            is_muted: level.is_muted,
        });
        // A desktop sees to that by itself, and it is not only for Hub.
        let is_ours = self.reach == Reach::Everything;
        let microphone = state.microphone().filter(|_| is_ours);
        let microphone = microphone.map(|(chosen, level)| Microphone {
            all: {
                let all = state.microphones().into_iter();
                all.map(|source| (source.name, source.node)).collect()
            },
            chosen: chosen.node,
            volume: level.volume,
        });
        Shown { level, microphone }
    }

    /// The device of `output`. Where there is no desktop, the usual one is what is chosen, and
    /// counts even if that is another for once.
    fn device<'a>(&self, output: Option<&'a Output>) -> Option<&'a str> {
        let output = output.filter(|_| self.reach != Reach::Everything);
        output.and_then(|output| output.node.as_deref())
    }

    /// Goes by what was chosen earlier.
    pub fn keep(&self, output: Option<Output>) {
        if let Some(server) = &self.server {
            server.keep(output.map(place));
        }
    }

    /// Has everything come out at `output` from now on.
    pub fn play_at(&self, output: Option<Output>) {
        if let Some(server) = &self.server {
            server.play_at(output.map(place));
        }
    }

    pub fn set_volume(&self, output: Option<&Output>, percent: u32) {
        if let Some(server) = &self.server {
            server.set_volume(self.device(output), percent);
        }
    }

    pub fn set_muted(&self, output: Option<&Output>, on: bool) {
        if let Some(server) = &self.server {
            server.set_muted(self.device(output), on);
        }
    }

    pub fn record_from(&self, node: &str) {
        if let Some(server) = &self.server {
            server.record_from(node);
        }
    }

    pub fn set_record_volume(&self, percent: u32) {
        if let Some(server) = &self.server {
            server.set_record_volume(percent);
        }
    }
}

fn place(Output { name, node, port }: Output) -> Place {
    Place { name, node, port }
}
