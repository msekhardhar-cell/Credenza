//! What is played on: one choice for Hub and for every player (ADR-0046).

/// A device that sound can be played on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Output {
    /// What the system calls it for people, and SDL and GStreamer too.
    pub name: String,
    /// What PipeWire and PulseAudio call it, if one of them knows it.
    pub node: Option<String>,
}
