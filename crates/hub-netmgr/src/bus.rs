//! What talking to a service of the system takes, whichever it is.

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::Duration;

use zbus::blocking::{Connection, MessageIterator, Proxy, connection};
use zbus::proxy::MethodFlags;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{MatchRule, Message, message};

/// What something is like, by the names of the service.
pub(crate) type Properties = HashMap<String, OwnedValue>;
/// Everything a service knows, by path and interface.
pub(crate) type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

/// Talks to all services of the system, which have to answer `within` that time.
pub(crate) fn connect(within: Duration) -> zbus::Result<Connection> {
    let system = connection::Builder::system()?;
    system.method_timeout(within).build()
}

/// Everything the `service` knows, from `root` on. It is not started for that.
pub(crate) fn objects(
    connection: &Connection,
    service: &'static str,
    root: &'static str,
) -> zbus::Result<Objects> {
    let manager = Proxy::new(
        connection,
        service,
        root,
        "org.freedesktop.DBus.ObjectManager",
    )?;
    let objects =
        manager.call_with_flags("GetManagedObjects", MethodFlags::NoAutoStart.into(), &())?;
    objects.ok_or_else(|| zbus::Error::Failure("no answer".into()))
}

/// Has `event` say what each signal of the `service` means, and that it came or went, for as long
/// as anybody listens.
pub(crate) fn listen<E: Send + 'static>(
    connection: &Connection,
    service: &'static str,
    sender: &Sender<E>,
    event: impl Fn(Option<&Message>) -> E + Clone + Send + 'static,
) -> zbus::Result<()> {
    let signal = || MatchRule::builder().msg_type(message::Type::Signal);
    let of_it = signal().sender(service)?.build();
    let comes = signal()
        .sender("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, service)?
        .build();
    for (rule, is_of_it) in [(of_it, true), (comes, false)] {
        let signals = MessageIterator::for_match_rule(rule, connection, None)?;
        let (sender, event) = (sender.clone(), event.clone());
        let forward = move || {
            for signal in signals.flatten() {
                let signal = is_of_it.then_some(&signal);
                if sender.send(event(signal)).is_err() {
                    return;
                }
            }
        };
        let thread = std::thread::Builder::new().name("system-signals".into());
        thread
            .spawn(forward)
            .map_err(|error| zbus::Error::Failure(error.to_string()))?;
    }
    Ok(())
}

/// What went wrong, in the words of the service.
pub(crate) fn why(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(_, Some(detail), _) => detail.clone(),
        error => error.to_string(),
    }
}

/// The property `name`, if it is there and of that type.
pub(crate) fn get<'a, T>(properties: &'a Properties, name: &str) -> Option<T>
where
    T: TryFrom<&'a Value<'a>>,
    T::Error: Into<zbus::zvariant::Error>,
{
    let value: &Value<'a> = properties.get(name)?;
    value.downcast_ref().ok()
}

/// The same for lists and the like, which are copied.
pub(crate) fn all<T: TryFrom<OwnedValue>>(properties: &Properties, name: &str) -> Option<T> {
    let value = properties.get(name)?.try_clone().ok()?;
    T::try_from(value).ok()
}

/// The object that `name` leads to, if any.
pub(crate) fn path<'a>(properties: &'a Properties, name: &str) -> Option<ObjectPath<'a>> {
    let path: &ObjectPath<'a> = get(properties, name)?;
    (path.as_str() != "/").then(|| path.clone())
}

/// Any value, as it is sent.
pub(crate) fn value<'a>(value: impl Into<Value<'a>>) -> Option<OwnedValue> {
    let value: Value<'a> = value.into();
    value.try_into_owned().ok()
}
