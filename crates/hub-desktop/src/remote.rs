//! What others ask of a running Hub over D-Bus (ADR-0069): another start of Hub with a command,
//! or whatever knows how to ask. The name on the bus also says that there is a Hub, one for each
//! data folder. Only programs of the same user can ask.

use std::sync::mpsc::Receiver;

use anyhow::Result;

use crate::cli::Command;

/// What came of asking a running Hub.
pub enum Asked {
    /// There is none.
    Nobody,
    /// It did it, and this is to be printed, or could not, for this reason.
    Answer(Result<String>),
}

/// Something that was asked, and whoever waits for what comes of it.
pub struct Request {
    pub command: Command,
    pub answer: Answer,
}

/// Who waits for an answer. Dropping it says that Hub has ended.
pub struct Answer(async_channel::Sender<Result<String, String>>);

impl Answer {
    pub fn give(self, answer: Result<String, String>) {
        // There is room for one, and nobody may wait any more.
        let _ = self.0.try_send(answer);
    }
}

/// Hears what is asked, for as long as it is there.
pub struct Remote {
    requests: Receiver<Request>,
    #[cfg(target_os = "linux")]
    connection: zbus::blocking::Connection,
}

impl Remote {
    /// What was asked since the last time.
    pub fn take(&self) -> Vec<Request> {
        self.requests.try_iter().collect()
    }

    /// Ends it once those who still wait know that. What was taken has to be dropped before.
    pub fn close(self) {
        drop(self.requests);
        #[cfg(target_os = "linux")]
        self.connection.graceful_shutdown();
    }
}

#[cfg(target_os = "linux")]
pub use bus::{ask, hear};

#[cfg(target_os = "linux")]
mod bus {
    use std::sync::mpsc::{Sender, channel};

    use anyhow::{Context, Result, anyhow};
    use zbus::blocking::fdo::DBusProxy;
    use zbus::blocking::{Connection, Proxy, connection};
    use zbus::{fdo, interface};

    use super::{Answer, Asked, Remote, Request};
    use crate::APP_ID;
    use crate::cli::Command;

    const PATH: &str = "/io/github/magiskboy/Credenza";

    struct Hub(Sender<Request>);

    #[interface(name = "io.github.magiskboy.Credenza")]
    impl Hub {
        /// Does the command in the JSON `command`, and says what there is to print once it is
        /// done.
        async fn run(&self, command: &str) -> fdo::Result<String> {
            let command = serde_json::from_str(command)
                .map_err(|_| fdo::Error::InvalidArgs("this Credenza does not know that".into()))?;
            let (sender, answer) = async_channel::bounded(1);
            let request = Request {
                command,
                answer: Answer(sender),
            };
            let ended = || fdo::Error::Failed("Credenza has ended".into());
            self.0.send(request).map_err(|_| ended())?;
            let answer = answer.recv().await.map_err(|_| ended())?;
            answer.map_err(fdo::Error::Failed)
        }
    }

    /// Hears what is asked of the Hub that is called `name` from now on. Without a bus, or if
    /// there is another, it goes on without.
    pub fn hear(name: &str) -> Option<Remote> {
        let (sender, requests) = channel();
        let connection = || -> zbus::Result<Connection> {
            connection::Builder::session()?
                .replace_existing_names(false)
                .allow_name_replacements(false)
                .serve_at(PATH, Hub(sender))?
                .name(name.to_string())?
                .build()
        };
        let connection = connection()
            .inspect_err(|error| {
                tracing::warn!("no other program can ask Credenza for anything: {error}")
            })
            .ok()?;
        Some(Remote {
            requests,
            connection,
        })
    }

    /// Asks the Hub that is called `name`, and waits until it is done.
    pub fn ask(name: &str, command: &Command) -> Result<Asked> {
        // Without a bus there is nobody to be found on it.
        let Ok(connection) = Connection::session() else {
            return Ok(Asked::Nobody);
        };
        let is_there = DBusProxy::new(&connection)?.name_has_owner(name.try_into()?)?;
        if !is_there {
            return Ok(Asked::Nobody);
        }
        let command = serde_json::to_string(command).context("asking Credenza")?;
        let hub = Proxy::new(&connection, name.to_string(), PATH, APP_ID)?;
        let answer = hub.call::<_, _, String>("Run", &command);
        Ok(Asked::Answer(answer.map_err(|error| match error {
            zbus::Error::MethodError(_, Some(why), _) => anyhow!(why),
            error => anyhow!("Credenza does not answer: {error}"),
        })))
    }
}

#[cfg(not(target_os = "linux"))]
pub fn hear(_name: &str) -> Option<Remote> {
    None
}

#[cfg(not(target_os = "linux"))]
pub fn ask(_name: &str, _command: &Command) -> Result<Asked> {
    Ok(Asked::Nobody)
}
