//! Asking the desktop for the screen, through the portal that all desktops and Flatpak have:
//! <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html>

use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::zvariant::{self, ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{MatchRule, message};

use crate::RecordError;

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SCREEN: &str = "org.freedesktop.portal.ScreenCast";
const REQUEST: &str = "org.freedesktop.portal.Request";
const SESSION: &str = "org.freedesktop.portal.Session";

/// A whole screen, not a window: a game can open several, and one after the other.
const MONITOR: u32 = 1;
const CURSOR_IN_PICTURE: u32 = 2;
/// Until the user takes it back.
const FOR_EVER: u32 = 2;

/// How long an answer takes at most that needs nobody.
const WITHOUT_USER: Duration = Duration::from_secs(3);
/// How long the user has.
const WITH_USER: Duration = Duration::from_secs(120);

/// What the portal answers: whether it did it, and what came of it.
type Answer = (u32, HashMap<String, OwnedValue>);

impl From<zbus::Error> for RecordError {
    fn from(error: zbus::Error) -> Self {
        Self::NoPortal(error.to_string())
    }
}

/// The portal.
pub(crate) struct Portal {
    connection: Connection,
    screen: Proxy<'static>,
    /// Every answer, by the path of its request.
    answers: Receiver<(String, Answer)>,
    requests: u32,
}

/// The screen, for as long as this is here.
pub(crate) struct Screen {
    /// PipeWire, with nothing else to see there.
    pub(crate) pipewire: OwnedFd,
    /// What is recorded there.
    pub(crate) node: u32,
    _session: Session,
}

/// What the desktop opened, to be closed once it is not needed.
struct Session(Proxy<'static>);

impl Drop for Session {
    fn drop(&mut self) {
        // The desktop may have closed it already.
        let _ = self.0.call::<_, _, ()>("Close", &());
    }
}

impl Portal {
    pub(crate) fn open() -> Result<Self, RecordError> {
        let connection = Connection::session()?;
        let screen = Proxy::new(&connection, SERVICE, PATH, SCREEN)?;
        let rule = MatchRule::builder()
            .msg_type(message::Type::Signal)
            .sender(SERVICE)?
            .interface(REQUEST)?
            .member("Response")?
            .build();
        let responses = MessageIterator::for_match_rule(rule, &connection, None)?;
        let (sender, answers) = channel();
        // Ends with the connection.
        let forward = move || {
            for response in responses.flatten() {
                let path = response.header().path().map(ToString::to_string);
                let answer = response.body().deserialize::<Answer>();
                if let (Some(path), Ok(answer)) = (path, answer)
                    && sender.send((path, answer)).is_err()
                {
                    return;
                }
            }
        };
        let thread = std::thread::Builder::new().name("portal".into());
        let spawned = thread.spawn(forward);
        spawned.map_err(|error| RecordError::Failed(error.to_string()))?;
        Ok(Self {
            connection,
            screen,
            answers,
            requests: 0,
        })
    }

    /// Opens the screen. `permission` is what allows it without asking the user, and gives way
    /// to a new one. Without one, or where it does not count any more, the user is asked if that
    /// `may_ask`.
    pub(crate) fn screen(
        &mut self,
        permission: &mut Option<String>,
        may_ask: bool,
    ) -> Result<Screen, RecordError> {
        if permission.is_none() && !may_ask {
            return Err(RecordError::NotAllowed);
        }
        let name = format!("hub{}", self.requests);
        let options = HashMap::from([("session_handle_token", Value::from(name))]);
        let session = self.ask(options, WITHOUT_USER, |screen, options| {
            screen.call("CreateSession", &(options,))
        })?;
        let session = text(&session, "session_handle")
            .ok_or_else(|| RecordError::NoPortal("it opened no session".into()))?;
        let path = ObjectPath::try_from(session).map_err(zbus::Error::from)?;
        // From here on it is closed, whatever happens.
        let session = Session(Proxy::new(
            &self.connection,
            SERVICE,
            path.clone(),
            SESSION,
        )?);

        let mut options = HashMap::from([
            ("types", Value::from(MONITOR)),
            ("multiple", Value::from(false)),
            ("cursor_mode", Value::from(self.cursor())),
            ("persist_mode", Value::from(FOR_EVER)),
        ]);
        if let Some(permission) = &*permission {
            options.insert("restore_token", Value::from(permission.clone()));
        }
        self.ask(options, WITHOUT_USER, |screen, options| {
            screen.call("SelectSources", &(&path, options))
        })?;
        let wait = if may_ask { WITH_USER } else { WITHOUT_USER };
        // It works only once, so without another one the user has to be asked again.
        *permission = None;
        let started = self.ask(HashMap::new(), wait, |screen, options| {
            screen.call("Start", &(&path, "", options))
        })?;
        *permission = text(&started, "restore_token");
        let streams = started.get("streams").and_then(|streams| {
            let streams = streams.try_clone().ok()?;
            Vec::<(u32, HashMap<String, OwnedValue>)>::try_from(streams).ok()
        });
        let node = streams.and_then(|streams| Some(streams.first()?.0));
        let node = node.ok_or_else(|| RecordError::NoPortal("it gave no screen".into()))?;
        let options = HashMap::<&str, Value<'_>>::new();
        let pipewire: zvariant::OwnedFd =
            self.screen.call("OpenPipeWireRemote", &(&path, options))?;
        Ok(Screen {
            pipewire: pipewire.into(),
            node,
            _session: session,
        })
    }

    /// How the pointer is to be shown: in the picture, where the desktop can do that.
    fn cursor(&self) -> u32 {
        let modes = self.screen.get_property::<u32>("AvailableCursorModes");
        let modes = modes.unwrap_or_default();
        if modes & CURSOR_IN_PICTURE != 0 {
            CURSOR_IN_PICTURE
        } else {
            1
        }
    }

    /// Makes a request, with `options` and what every request needs, and waits for its answer.
    fn ask(
        &mut self,
        mut options: HashMap<&'static str, Value<'static>>,
        wait: Duration,
        call: impl FnOnce(
            &Proxy<'static>,
            HashMap<&'static str, Value<'static>>,
        ) -> zbus::Result<OwnedObjectPath>,
    ) -> Result<HashMap<String, OwnedValue>, RecordError> {
        self.requests += 1;
        let name = format!("hub{}", self.requests);
        options.insert("handle_token", Value::from(name));
        let request = call(&self.screen, options)?;
        let until = Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.answers.recv_timeout(left) {
                Ok((path, _)) if path != request.as_str() => {}
                Ok((_, (0, results))) => return Ok(results),
                Ok(_) => return Err(RecordError::NotAllowed),
                Err(RecvTimeoutError::Timeout) => {
                    // The question goes away: it can be over a game, with nobody to answer.
                    let request = Proxy::new(&self.connection, SERVICE, request, REQUEST)?;
                    let _ = request.call::<_, _, ()>("Close", &());
                    return Err(RecordError::NotAllowed);
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(RecordError::NoPortal("it is gone".into()));
                }
            }
        }
    }
}

/// The text called `name` among `results`.
fn text(results: &HashMap<String, OwnedValue>, name: &str) -> Option<String> {
    let value = results.get(name)?;
    value.downcast_ref::<&str>().ok().map(Into::into)
}
