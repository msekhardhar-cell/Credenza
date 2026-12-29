//! Starting the computer again, and turning it off (ADR-0097). logind does it, and only where there is
//! no desktop: that has buttons of its own for it.

use std::time::Duration;

use hub_core::Ending;

use crate::own_screen;

/// How long logind has to answer.
const ANSWERS_WITHIN: Duration = Duration::from_secs(5);
/// What it says if this user may do so, without a password: nobody is there to ask for one. Another
/// program can be against it for now, which that says when it comes to it.
const ALLOWED: [&str; 3] = ["yes", "inhibited", "inhibitor-blocked"];

/// Finds out whether both can be done from here, and says so to `then` on another thread if they can.
pub fn look(then: impl FnOnce() + Send + 'static) {
    if !own_screen::is_all_there_is() {
        return;
    }
    let thread = std::thread::Builder::new().name("power".into());
    let looked = thread.spawn(move || match system::can() {
        Ok(true) => then(),
        Ok(false) => tracing::info!("this user may not turn the computer off"),
        Err(error) => tracing::info!(%error, "nobody is there to turn the computer off"),
    });
    if let Err(error) = looked {
        tracing::warn!(%error, "it is not known whether the computer can be turned off");
    }
}

/// Has the computer do so once Hub has ended, which has to come right after this. Returns why not, if
/// it does not, and then nothing has changed.
pub fn end(ending: Ending) -> Result<(), String> {
    system::end(ending)
}

#[cfg(target_os = "linux")]
mod system {
    use hub_core::Ending;
    use zbus::blocking::{Proxy, connection};
    use zbus::zvariant::OwnedFd;

    use super::{ALLOWED, ANSWERS_WITHIN};

    fn logind() -> zbus::Result<Proxy<'static>> {
        let system = connection::Builder::system()?;
        let system = system.method_timeout(ANSWERS_WITHIN).build()?;
        Proxy::new_owned(
            system,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )
    }

    pub fn can() -> zbus::Result<bool> {
        let logind = logind()?;
        for ask in ["CanPowerOff", "CanReboot"] {
            let answer: String = logind.call(ask, &())?;
            if !ALLOWED.contains(&&*answer) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn end(ending: Ending) -> Result<(), String> {
        let ask = || -> zbus::Result<OwnedFd> {
            let logind = logind()?;
            // It waits for whoever has such a lock, for some seconds, so that Hub can end what is played
            // and keep everything first.
            let why = ("shutdown", "Credenza", "Keeping what you did", "delay");
            let lock = logind.call("Inhibit", &why)?;
            let method = match ending {
                Ending::Restart => "Reboot",
                Ending::TurnOff => "PowerOff",
            };
            let asks_for_password = false;
            logind.call::<_, _, ()>(method, &(asks_for_password,))?;
            Ok(lock)
        };
        match ask() {
            Ok(lock) => {
                tracing::info!(?ending, "the computer waits for Hub to end");
                // The lock is gone when this program is, and not before.
                std::mem::forget(lock);
                Ok(())
            }
            Err(error) => {
                tracing::warn!(%error, ?ending, "the computer stays on");
                Err(match error {
                    zbus::Error::MethodError(_, Some(why), _) => why,
                    error => error.to_string(),
                })
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod system {
    use hub_core::Ending;

    pub fn can() -> Result<bool, String> {
        Ok(false)
    }

    pub fn end(_: Ending) -> Result<(), String> {
        Err("there is no logind here".into())
    }
}
