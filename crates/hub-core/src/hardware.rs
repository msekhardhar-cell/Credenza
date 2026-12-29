//! What the machine is made of, and whether Hub can use it (ADR-0102).

/// Something that takes a driver.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part {
    pub kind: PartKind,
    /// How it is sold, as far as that is known.
    pub name: String,
    pub state: PartState,
}

/// In the order to list them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum PartKind {
    Graphics,
    Sound,
    Cable,
    Wifi,
    Bluetooth,
    /// It is plugged in, and nobody knows what it is.
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PartState {
    Works,
    /// The processor has to draw in its place.
    Replaced,
    NoDriver,
}
