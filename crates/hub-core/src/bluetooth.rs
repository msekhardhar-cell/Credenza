//! What is connected without a cable, but is no network (ADR-0095).

#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Bluetooth {
    pub is_on: bool,
    /// Whether a switch on the machine itself has it off.
    pub is_blocked: bool,
    /// Those that are paired and those that were found, in the order to list them.
    pub devices: Vec<BluetoothDevice>,
    /// What is asked of the user before one can be used.
    pub question: Option<PairingQuestion>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BluetoothDevice {
    /// What the system knows it by.
    pub id: String,
    pub name: String,
    pub kind: BluetoothKind,
    pub is_paired: bool,
    pub link: crate::network::Link,
    /// How full it is, in percent, if it says so.
    pub battery: Option<u8>,
}

/// What something is, as far as it matters for a picture of it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum BluetoothKind {
    Gamepad,
    Keyboard,
    Sound,
    #[default]
    Other,
}

/// A question about the device with this name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PairingQuestion {
    pub device: String,
    pub code: PairingCode,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PairingCode {
    /// Whether it shows the same one.
    Compare(String),
    /// It is to be typed on the device.
    Type(String),
}

/// Something to do about it. Devices go by their [`id`](BluetoothDevice::id).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BluetoothRequest {
    On(bool),
    /// Use it from now on.
    Pair(String),
    Connect(String),
    Disconnect(String),
    Forget(String),
    /// What the user says to the question: whether to go on.
    Answer(bool),
}

/// What did not come of a request about the device with this name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BluetoothTrouble {
    NotPaired(String),
    NotConnected(String),
    /// The system does not do it, for this reason.
    Refused(String),
}
