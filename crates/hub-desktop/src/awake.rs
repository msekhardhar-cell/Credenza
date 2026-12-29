//! Keeping the screen on while a game is played in the `hub-compositor`: the desktop hears no keys
//! from somebody with a gamepad, and what a player asks it for ends at the compositor (ADR-0088).

/// Keeps the screen on for as long as this is here.
pub struct Awake {
    #[cfg(target_os = "linux")]
    connection: Option<zbus::blocking::Connection>,
}

#[cfg(target_os = "linux")]
impl Awake {
    /// Asks the desktop for it, which tells the user the `reason` if they want to know.
    pub fn keep(reason: &str) -> Self {
        use zbus::blocking::{Connection, Proxy};
        use zbus::zvariant::{OwnedObjectPath, Value};

        /// Not to be idle, as the portal has it.
        const IDLE: u32 = 8;

        let connection = Connection::session()
            .inspect_err(|error| tracing::warn!(%error, "the screen may go off"))
            .ok();
        let (own, reason) = (connection.clone(), reason.to_string());
        let ask = move |connection: Connection| -> zbus::Result<()> {
            let portal = Proxy::new(
                &connection,
                "org.freedesktop.portal.Desktop",
                "/org/freedesktop/portal/desktop",
                "org.freedesktop.portal.Inhibit",
            )?;
            let options = std::collections::HashMap::from([("reason", Value::from(reason))]);
            portal.call::<_, _, OwnedObjectPath>("Inhibit", &("", IDLE, options))?;
            Ok(())
        };
        // On a thread, as the desktop may take its time.
        let thread = std::thread::Builder::new().name("awake".into());
        let asked = thread.spawn(move || {
            if let Some(Err(error)) = own.map(ask) {
                tracing::warn!(%error, "the screen may go off");
            }
        });
        if let Err(error) = asked {
            tracing::warn!(%error, "the screen may go off");
        }
        Self { connection }
    }
}

#[cfg(not(target_os = "linux"))]
impl Awake {
    /// There is no such compositor here.
    pub fn keep(_: &str) -> Self {
        Self {}
    }
}

#[cfg(all(test, target_os = "linux"))]
impl Awake {
    /// Asks nobody.
    pub fn nothing() -> Self {
        Self { connection: None }
    }
}

#[cfg(target_os = "linux")]
impl Drop for Awake {
    fn drop(&mut self) {
        // It counts for as long as whoever asked is there.
        if let Some(connection) = self.connection.take()
            && let Err(error) = connection.close()
        {
            tracing::warn!(%error, "the screen may stay on");
        }
    }
}
