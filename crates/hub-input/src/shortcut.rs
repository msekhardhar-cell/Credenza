//! A key that the desktop hears for Hub, whichever window has the keyboard. Only the desktop can do
//! that, and it asks the user once:
//! <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html>

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{MatchRule, message};

use crate::ShortcutHeard;

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
const REQUEST: &str = "org.freedesktop.portal.Request";
/// The names that go with what is asked, and that of the key.
const SESSION_TOKEN: &str = "hub";
const NAME: &str = "overlay";
/// The key, as the portal writes it. The user can choose another in the settings of the desktop.
const KEY: &str = "SHIFT+Tab";

/// Has the desktop hear a key, for as long as this is here: nothing else gets it meanwhile.
pub struct Shortcut {
    heard: Receiver<ShortcutHeard>,
    connection: Option<Connection>,
}

impl Shortcut {
    /// Asks for it, for the program that desktops know as `app`. The user reads `purpose` and has
    /// the time `wait` to answer, if they were not asked before.
    pub fn open(app: &str, purpose: &str, wait: Duration) -> Self {
        let (sender, heard) = channel();
        let connection = Connection::session();
        let connection = match connection {
            Ok(connection) => connection,
            Err(error) => {
                let _ = sender.send(ShortcutHeard::Refused(error.to_string()));
                return Self {
                    heard,
                    connection: None,
                };
            }
        };
        let (own, app, purpose) = (connection.clone(), app.to_string(), purpose.to_string());
        let listen = move || {
            if let Err(error) = listen(&own, &app, &purpose, wait, &sender) {
                let _ = sender.send(ShortcutHeard::Refused(error.to_string()));
            }
        };
        let thread = std::thread::Builder::new().name("shortcut".into());
        if let Err(error) = thread.spawn(listen) {
            tracing::error!(%error, "no key is heard");
        }
        Self {
            heard,
            connection: Some(connection),
        }
    }

    /// What came since the last time.
    pub fn take(&self) -> Vec<ShortcutHeard> {
        self.heard.try_iter().collect()
    }
}

impl Drop for Shortcut {
    fn drop(&mut self) {
        // The desktop gives the key back with that, and the thread ends.
        if let Some(connection) = self.connection.take()
            && let Err(error) = connection.close()
        {
            tracing::warn!(%error, "the desktop may still hear the key");
        }
    }
}

type Options = HashMap<&'static str, Value<'static>>;

/// Tells `sender` what comes of it, until the connection is closed.
fn listen(
    connection: &Connection,
    app: &str,
    purpose: &str,
    wait: Duration,
    sender: &Sender<ShortcutHeard>,
) -> zbus::Result<()> {
    // It knows a Flatpak by itself, and refuses this from one.
    let registry = Proxy::new(
        connection,
        SERVICE,
        PATH,
        "org.freedesktop.host.portal.Registry",
    )?;
    if let Err(error) = registry.call::<_, _, ()>("Register", &(app, Options::new())) {
        tracing::debug!(%error, "the desktop is not told which program this is");
    }
    let shortcuts = Proxy::new(connection, SERVICE, PATH, SHORTCUTS)?;
    let rule = MatchRule::builder()
        .msg_type(message::Type::Signal)
        .sender(SERVICE)?
        .build();
    let signals = MessageIterator::for_match_rule(rule, connection, None)?;
    let options = Options::from([
        ("handle_token", Value::from("hub1")),
        ("session_handle_token", Value::from(SESSION_TOKEN)),
    ]);
    let mut request: OwnedObjectPath = shortcuts.call("CreateSession", &(options,))?;
    let mut session = None;
    for signal in signals {
        let signal = signal?;
        let header = signal.header();
        let member = header.member().map(|member| member.to_string());
        let path = header.path().map(ToString::to_string);
        match member.as_deref() {
            Some("Response") if path.as_deref() == Some(request.as_str()) => {
                let body = signal.body();
                let (code, results): (u32, HashMap<String, OwnedValue>) = body.deserialize()?;
                if code != 0 {
                    let _ = sender.send(ShortcutHeard::Refused("it was not allowed".into()));
                    return Ok(());
                }
                if session.is_some() {
                    let _ = sender.send(ShortcutHeard::Allowed);
                    continue;
                }
                let handle = results.get("session_handle");
                let handle = handle.and_then(|handle| handle.downcast_ref::<&str>().ok());
                let handle = handle.unwrap_or_default().to_string();
                request = bind(&shortcuts, &handle, purpose)?;
                close_after(connection, &request, wait);
                session = Some(handle);
            }
            Some("Activated") => {
                let body = signal.body();
                let (of, name, _, _): (OwnedObjectPath, String, u64, HashMap<String, OwnedValue>) =
                    body.deserialize()?;
                if session.as_deref() == Some(of.as_str()) && name == NAME {
                    let _ = sender.send(ShortcutHeard::Pressed);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Asks for the key in this `session`. Returns the request, which is answered later.
fn bind(shortcuts: &Proxy<'_>, session: &str, purpose: &str) -> zbus::Result<OwnedObjectPath> {
    let about = Options::from([
        ("description", Value::from(purpose.to_string())),
        ("preferred_trigger", Value::from(KEY)),
    ]);
    let options = Options::from([("handle_token", Value::from("hub2"))]);
    let session = ObjectPath::try_from(session)?;
    shortcuts.call(
        "BindShortcuts",
        &(session, vec![(NAME, about)], "", options),
    )
}

/// Takes the question back after the time `wait`, if it is still there: it can be over a game, with
/// nobody to answer. Once answered, there is nothing to close.
fn close_after(connection: &Connection, request: &OwnedObjectPath, wait: Duration) {
    let (connection, request) = (connection.clone(), request.clone());
    let close = move || {
        std::thread::sleep(wait);
        if let Ok(request) = Proxy::new(&connection, SERVICE, request, REQUEST) {
            let _ = request.call::<_, _, ()>("Close", &());
        }
    };
    let thread = std::thread::Builder::new().name("shortcut-wait".into());
    if let Err(error) = thread.spawn(close) {
        tracing::warn!(%error, "the question for the key may stay");
    }
}
