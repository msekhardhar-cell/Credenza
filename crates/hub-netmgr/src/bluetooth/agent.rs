//! What BlueZ asks while a device is paired, such as whether both show the same code.
//!
//! BlueZ calls methods of an object that it takes for the user, the agent. They are answered here
//! by hand, as the answer to one comes much later, from the settings.

use hub_core::{PairingCode, PairingQuestion};
use zbus::Message;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath};

use crate::bus::Objects;

use super::{SERVICE, seen};

const PATH: &str = "/io/github/magiskboy/Credenza/agent";
const INTERFACE: &str = "org.bluez.Agent1";
/// It can show a code and take a yes or no.
const CAPABILITY: &str = "DisplayYesNo";
const KNOWN: &str = "org.bluez.Error.AlreadyExists";
const REJECTED: &str = "org.bluez.Error.Rejected";

pub(super) struct Agent {
    connection: Connection,
    /// What the user is asked, about the device with this path.
    asked: Option<(OwnedObjectPath, PairingCode)>,
    /// What waits for the answer.
    waiting: Option<Message>,
}

/// What BlueZ wants.
#[derive(Debug)]
pub(super) struct Call {
    message: Message,
    what: What,
}

#[derive(PartialEq, Eq, Debug)]
enum What {
    /// To show a code that is to be typed on the device.
    Show(OwnedObjectPath, String),
    /// To know whether the device shows the same code.
    Compare(OwnedObjectPath, String),
    /// To know whether the device may be used, without a code.
    Allow(OwnedObjectPath),
    /// Not to be answered any more.
    Cancel,
    /// Nothing that can be done.
    Other,
}

impl Call {
    pub(super) fn read(message: Message) -> Self {
        let header = message.header();
        let is_agent = header.path().is_some_and(|path| path.as_str() == PATH)
            && header
                .interface()
                .is_some_and(|of| of.as_str() == INTERFACE);
        let member = header
            .member()
            .map(|member| member.as_str())
            .unwrap_or_default();
        let what = if is_agent {
            What::read(member, &message.body())
        } else {
            What::Other
        };
        Self { message, what }
    }
}

impl What {
    fn read(member: &str, body: &zbus::message::Body) -> Self {
        let code = |code: u32| format!("{code:06}");
        let read = match member {
            "DisplayPinCode" => body
                .deserialize::<(ObjectPath<'_>, String)>()
                .map(|(device, pin)| Self::Show(device.into(), pin)),
            "DisplayPasskey" => body
                .deserialize::<(ObjectPath<'_>, u32, u16)>()
                .map(|(device, key, _)| Self::Show(device.into(), code(key))),
            "RequestConfirmation" => body
                .deserialize::<(ObjectPath<'_>, u32)>()
                .map(|(device, key)| Self::Compare(device.into(), code(key))),
            "RequestAuthorization" => body
                .deserialize::<ObjectPath<'_>>()
                .map(|device| Self::Allow(device.into())),
            "AuthorizeService" => body
                .deserialize::<(ObjectPath<'_>, String)>()
                .map(|(device, _)| Self::Allow(device.into())),
            "Cancel" | "Release" => Ok(Self::Cancel),
            _ => Ok(Self::Other),
        };
        read.unwrap_or(Self::Other)
    }
}

impl Agent {
    pub(super) fn new(connection: Connection) -> Self {
        Self {
            connection,
            asked: None,
            waiting: None,
        }
    }

    /// Has BlueZ ask here about what is paired from here. What the desktop pairs is not touched.
    ///
    /// It is said before each time, as a BlueZ that has not heard it asks nobody and pairs without
    /// comparing codes.
    pub(super) fn register(&self) -> zbus::Result<()> {
        let manager = "org.bluez.AgentManager1";
        let manager = Proxy::new(&self.connection, SERVICE, "/org/bluez", manager)?;
        let path = ObjectPath::from_static_str_unchecked(PATH);
        match manager.call::<_, _, ()>("RegisterAgent", &(path, CAPABILITY)) {
            Err(zbus::Error::MethodError(name, ..)) if name.as_str() == KNOWN => Ok(()),
            registered => registered,
        }
    }

    /// BlueZ is gone, with all it asked.
    pub(super) fn forget(&mut self) {
        self.asked = None;
        self.waiting = None;
    }

    /// Takes what BlueZ wants, about a device that is being paired from here if `is_ours` says so.
    /// Without anybody to see a question, the answer is no.
    pub(super) fn take(
        &mut self,
        call: Call,
        is_ours: impl Fn(&OwnedObjectPath) -> bool,
        is_seen: bool,
    ) {
        let Call { message, what } = call;
        match what {
            What::Show(device, code) if is_ours(&device) && is_seen => {
                self.asked = Some((device, PairingCode::Type(code)));
                self.reply(&message, true);
            }
            What::Compare(device, code) if is_ours(&device) && is_seen => {
                if let Some(earlier) = self.waiting.replace(message) {
                    self.reply(&earlier, false);
                }
                self.asked = Some((device, PairingCode::Compare(code)));
            }
            What::Allow(device) => self.reply(&message, is_ours(&device)),
            What::Cancel => {
                self.asked = None;
                self.waiting = None;
                self.reply(&message, true);
            }
            What::Show(..) | What::Compare(..) | What::Other => self.reply(&message, false),
        }
    }

    fn reply(&self, to: &Message, yes: bool) {
        let header = to.header();
        let replied = match yes {
            true => self.connection.reply(&header, &()),
            false => {
                let why = "The user did not allow it";
                self.connection.reply_error(&header, REJECTED, &why)
            }
        };
        if let Err(error) = replied {
            tracing::warn!(%error, "BlueZ hears no answer");
        }
    }

    /// Says yes to what is asked.
    pub(super) fn accept(&mut self) {
        if let Some(message) = self.waiting.take() {
            self.asked = None;
            self.reply(&message, true);
        }
    }

    /// Says no to it. Returns the device that is not to be paired, and whether BlueZ heard that. It
    /// does not if it waits for the device.
    pub(super) fn refuse(&mut self) -> Option<(OwnedObjectPath, bool)> {
        let (device, _) = self.asked.take()?;
        let waiting = self.waiting.take();
        if let Some(message) = &waiting {
            self.reply(message, false);
        }
        Some((device, waiting.is_some()))
    }

    /// Nothing is asked about `device` any more.
    pub(super) fn end(&mut self, device: &OwnedObjectPath) {
        if self.asked.as_ref().is_some_and(|(of, _)| of == device) {
            self.asked = None;
            self.waiting = None;
        }
    }

    /// The device that the question is about.
    pub(super) fn asks_about(&self) -> Option<&OwnedObjectPath> {
        self.asked.as_ref().map(|(device, _)| device)
    }

    pub(super) fn question(&self, objects: &Objects) -> Option<PairingQuestion> {
        let (device, code) = self.asked.as_ref()?;
        Some(PairingQuestion {
            device: seen::name(objects, device),
            code: code.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(member: &str) -> zbus::message::Builder<'_> {
        let message = Message::method_call(PATH, member).unwrap();
        message.interface(INTERFACE).unwrap()
    }

    fn read(message: zbus::Result<Message>) -> What {
        Call::read(message.unwrap()).what
    }

    #[test]
    fn what_bluez_wants_is_understood() {
        let path = ObjectPath::from_static_str_unchecked("/org/bluez/hci0/dev_1");
        let device = || OwnedObjectPath::from(path.clone());
        let compare = read(call("RequestConfirmation").build(&(&path, 1234u32)));
        assert_eq!(compare, What::Compare(device(), "001234".into()));
        let shown = read(call("DisplayPasskey").build(&(&path, 42u32, 3u16)));
        assert_eq!(shown, What::Show(device(), "000042".into()));
        let pin = read(call("DisplayPinCode").build(&(&path, "0815")));
        assert_eq!(pin, What::Show(device(), "0815".into()));
        let allow = read(call("RequestAuthorization").build(&path));
        assert_eq!(allow, What::Allow(device()));
        assert_eq!(read(call("Cancel").build(&())), What::Cancel);
        // A code that the device shows and that would have to be typed here.
        assert_eq!(read(call("RequestPasskey").build(&path)), What::Other);
        assert_eq!(
            read(call("RequestConfirmation").build(&"nonsense")),
            What::Other
        );
        let elsewhere = Message::method_call("/other", "Cancel").unwrap();
        let elsewhere = elsewhere.interface(INTERFACE).unwrap().build(&());
        assert_eq!(read(elsewhere), What::Other);
    }
}
