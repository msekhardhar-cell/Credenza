//! What is played on: one choice for Hub and for every player (ADR-0046), and what else of the sound of
//! the system can be changed (ADR-0094).

/// Somewhere sound can come out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Output {
    /// What it is called for people.
    pub name: String,
    /// What PipeWire and PulseAudio call the device, if one of them knows it. It may only have one once
    /// something is played there.
    pub node: Option<String>,
    /// The card, and where on it something is plugged in, by the names the system has for them.
    pub port: Option<(String, String)>,
}

impl Output {
    /// Whether both are the same, as far as is known of them. Names of devices can change.
    pub fn is(&self, other: &Self) -> bool {
        match (&self.port, &other.port) {
            (Some(one), Some(other)) => one == other,
            _ if self.node.is_some() && other.node.is_some() => self.node == other.node,
            _ => self.name == other.name,
        }
    }
}

/// What of the sound of the system can be changed here, which can be nothing.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct SystemSound {
    /// How loud what is played on is.
    pub level: Option<Level>,
    pub microphone: Option<Microphone>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Level {
    /// In percent.
    pub volume: u32,
    pub is_muted: bool,
}

/// What is recorded from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Microphone {
    /// Each with what it is called for people, and for the system.
    pub all: Vec<(String, String)>,
    /// The one in use, by the second of these.
    pub chosen: String,
    /// In percent.
    pub volume: u32,
}
