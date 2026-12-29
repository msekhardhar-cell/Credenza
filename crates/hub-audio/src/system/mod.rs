//! What the system has for sound, and having it play somewhere else (ADR-0094).
//!
//! The server is PipeWire, spoken to as PulseAudio, which is all that a Flatpak may do. What there is
//! comes as a [`State`]; what follows from it is worked out here without the server.

#[cfg(not(target_os = "linux"))]
#[path = "nobody.rs"]
mod server;
#[cfg(target_os = "linux")]
mod server;
#[cfg(test)]
mod tests;

pub use server::{Reach, SystemSound};

/// Everything the server said, as of now.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct State {
    pub(crate) cards: Vec<Card>,
    /// What plays, and what records.
    pub(crate) sinks: Vec<Device>,
    pub(crate) sources: Vec<Device>,
    /// Programs that play, and those that record.
    pub(crate) playing: Vec<Stream>,
    pub(crate) recording: Vec<Stream>,
    /// The names of the usual ones.
    pub(crate) default_sink: Option<String>,
    pub(crate) default_source: Option<String>,
}

/// Something with sockets for sound, or that has them somewhere else, like headphones.
#[derive(Clone, Default, PartialEq, Debug)]
pub(crate) struct Card {
    pub index: u32,
    pub name: String,
    /// What it is called for people, here and below.
    pub description: String,
    pub is_bluetooth: bool,
    /// How it is set up. It only has the devices of that.
    pub profile: Option<String>,
    pub profiles: Vec<Profile>,
    /// Those that sound comes out of.
    pub ports: Vec<Port>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub(crate) struct Profile {
    pub name: String,
    pub priority: u32,
    pub is_there: bool,
}

/// Where something is plugged in, or a speaker that is built in.
#[derive(Clone, Default, PartialEq, Debug)]
pub(crate) struct Port {
    pub name: String,
    pub description: String,
    /// What the thing says that is plugged in, such as a television.
    pub product: Option<String>,
    /// Whether something is plugged in, as far as that is known.
    pub is_there: bool,
    /// The profiles in which it can be used.
    pub profiles: Vec<String>,
}

/// Something that can be played on, or recorded from.
#[derive(Clone, Default, PartialEq, Debug)]
pub(crate) struct Device {
    pub index: u32,
    pub name: String,
    pub description: String,
    pub card: Option<u32>,
    pub ports: Vec<String>,
    /// The one in use.
    pub port: Option<String>,
    /// In percent. Others can make it louder than 100.
    pub volume: u32,
    pub is_muted: bool,
    /// Whether nothing is plugged in there.
    pub is_empty: bool,
}

/// What a program plays or records.
#[derive(Clone, Default, PartialEq, Debug)]
pub(crate) struct Stream {
    pub index: u32,
    /// The device it does that with.
    pub device: u32,
    pub process: Option<u32>,
}

/// The device that PipeWire has when there is none.
const NO_SINK: &str = "auto_null";

/// Somewhere sound can come out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    /// What it is called for people.
    pub name: String,
    /// What the server calls the device, while there is one: a card only has those of its profile.
    pub node: Option<String>,
    /// The name of the card, and of the port on it. Not everything has those.
    pub port: Option<(String, String)>,
}

/// What there is to say about a device.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Level {
    /// In percent, up to 100.
    pub volume: u32,
    pub is_muted: bool,
}

/// A microphone, or whatever else is there to record from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Source {
    pub name: String,
    pub node: String,
}

/// What brings sound to a place, one after the other.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    /// To set up this card with this profile.
    Profile(String, String),
    /// To have this device use this port.
    Port(String, String),
    /// To make this device the usual one.
    Default(String),
    /// The server is about to have the device.
    Wait,
    /// It comes out there, from this device.
    Done(String),
    /// There is no such place now.
    Gone,
}

impl State {
    /// Everywhere that sound can come out, also where another profile is needed for it.
    pub fn places(&self) -> Vec<Place> {
        let ports = self.cards.iter().flat_map(|card| {
            let ports = card.ports.iter().filter(|port| card.can_use(port));
            ports.map(|port| Place {
                name: card.name_of(port),
                node: self.sink_at(card, &port.name).map(|sink| sink.name.clone()),
                port: Some((card.name.clone(), port.name.clone())),
            })
        });
        let has_ports = |sink: &Device| {
            let mut cards = self.cards.iter();
            let card = cards.find(|card| Some(card.index) == sink.card);
            card.is_some_and(|card| !card.ports.is_empty())
        };
        let others = self.sinks.iter();
        let others = others.filter(|sink| sink.name != NO_SINK && !has_ports(sink));
        ports.chain(others.map(Device::as_place)).collect()
    }

    /// Only what can be played on without changing anything.
    pub fn devices(&self) -> Vec<Place> {
        let sinks = self.sinks.iter().filter(|sink| sink.name != NO_SINK);
        sinks.map(Device::as_place).collect()
    }

    /// What there is to record from.
    pub fn microphones(&self) -> Vec<Source> {
        let sources = self.sources.iter().filter(|source| !source.is_empty);
        let sources = sources.map(|source| Source {
            name: source.description.clone(),
            node: source.name.clone(),
        });
        sources.collect()
    }

    /// The one that is recorded from.
    pub fn microphone(&self) -> Option<(Source, Level)> {
        let source = named(&self.sources, self.default_source.as_deref()?)?;
        let found = Source {
            name: source.description.clone(),
            node: source.name.clone(),
        };
        Some((found, source.level()))
    }

    /// How loud the device `node` is, or the usual one if that is not there.
    pub fn level(&self, node: Option<&str>) -> Option<Level> {
        self.sink(node).map(Device::level)
    }

    /// The device `node`, or the usual one if that is not there.
    pub fn device(&self, node: Option<&str>) -> Option<Place> {
        self.sink(node).map(Device::as_place)
    }

    /// The device `node`, or the usual one if that is not there.
    pub(crate) fn sink(&self, node: Option<&str>) -> Option<&Device> {
        let chosen = node.and_then(|node| named(&self.sinks, node));
        let usual = || named(&self.sinks, self.default_sink.as_deref()?);
        chosen.or_else(usual).filter(|sink| sink.name != NO_SINK)
    }

    /// What is next for sound to come out at `place`, as the usual device if it `is_usual`.
    pub(crate) fn step(&self, place: &Place, is_usual: bool) -> Step {
        let sink = match &place.port {
            None => {
                let sink = place.node.as_deref();
                sink.and_then(|node| named(&self.sinks, node))
            }
            Some((card, port)) => {
                let card = self.cards.iter().find(|one| one.name == *card);
                let port = card.and_then(|card| {
                    let port = card.ports.iter().find(|one| one.name == *port)?;
                    card.can_use(port).then_some((card, port))
                });
                let Some((card, port)) = port else {
                    return Step::Gone;
                };
                let is_set_up = |profile: &String| port.profiles.contains(profile);
                if !card.profile.as_ref().is_some_and(is_set_up) {
                    return match card.best_for(port) {
                        Some(profile) => Step::Profile(card.name.clone(), profile.name.clone()),
                        None => Step::Gone,
                    };
                }
                let Some(sink) = self.sink_at(card, &port.name) else {
                    return Step::Wait;
                };
                if sink.port.as_ref() != Some(&port.name) {
                    return Step::Port(sink.name.clone(), port.name.clone());
                }
                Some(sink)
            }
        };
        match sink {
            None => Step::Gone,
            Some(sink) if is_usual && self.default_sink.as_ref() != Some(&sink.name) => {
                Step::Default(sink.name.clone())
            }
            Some(sink) => Step::Done(sink.name.clone()),
        }
    }

    /// The device of `card` that can use this port.
    fn sink_at(&self, card: &Card, port: &str) -> Option<&Device> {
        let mut sinks = self.sinks.iter();
        sinks.find(|sink| sink.card == Some(card.index) && sink.ports.iter().any(|one| one == port))
    }
}

impl Card {
    /// Whether something can be heard at `port`.
    fn can_use(&self, port: &Port) -> bool {
        port.is_there && self.best_for(port).is_some()
    }

    /// The best way to set it up for `port`. Those with a microphone come first, so that is not lost.
    fn best_for(&self, port: &Port) -> Option<&Profile> {
        let profiles = self.profiles.iter();
        profiles
            .filter(|profile| profile.is_there && port.profiles.contains(&profile.name))
            .max_by_key(|profile| profile.priority)
    }

    fn name_of(&self, port: &Port) -> String {
        match &port.product {
            Some(product) => product.clone(),
            // The headphones are what the user knows, and not what is on them.
            None if self.is_bluetooth => self.description.clone(),
            None => format!("{} – {}", port.description, self.description),
        }
    }
}

impl Device {
    fn as_place(&self) -> Place {
        Place {
            name: self.description.clone(),
            node: Some(self.name.clone()),
            port: None,
        }
    }

    fn level(&self) -> Level {
        Level {
            volume: self.volume.min(100),
            is_muted: self.is_muted,
        }
    }
}

pub(crate) fn named<'a>(devices: &'a [Device], name: &str) -> Option<&'a Device> {
    devices.iter().find(|device| device.name == name)
}
