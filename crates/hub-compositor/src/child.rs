//! The player: a group of processes of its own, so that it can be held while the window goes on.

use std::ffi::{OsStr, OsString};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, ExitStatus};

use anyhow::{Context, Result};
use calloop::channel::Sender;
use nix::sys::prctl::set_pdeathsig;
use nix::sys::signal::{SigSet, Signal, killpg};
use nix::unistd::Pid;

/// What has toolkits use Wayland, where they would rather take something else or are not sure.
/// There is no X11 to fall back to: a window there would be beside this one.
const ON_WAYLAND: &[(&str, &str)] = &[
    ("XDG_SESSION_TYPE", "wayland"),
    ("QT_QPA_PLATFORM", "wayland"),
    ("GDK_BACKEND", "wayland"),
    // SDL 2 and SDL 3.
    ("SDL_VIDEODRIVER", "wayland"),
    ("SDL_VIDEO_DRIVER", "wayland"),
];

pub struct Player {
    group: Pid,
}

impl Player {
    /// Starts `program` with its windows on `socket`. How it ended goes to `ended`.
    ///
    /// To be called on the main thread: the player is asked to end when the one that started it does.
    pub fn start(
        (program, arguments): (&OsStr, &[OsString]),
        socket: &OsStr,
        ended: Sender<ExitStatus>,
    ) -> Result<Self> {
        let mut command = Command::new(program);
        command
            .args(arguments)
            .envs(ON_WAYLAND.iter().copied())
            .env("WAYLAND_DISPLAY", socket)
            .env_remove("WAYLAND_SOCKET")
            .env_remove("DISPLAY")
            .process_group(0);
        let prepare = || {
            // It is to end when this is killed.
            set_pdeathsig(Signal::SIGTERM)?;
            // Those that this waits for are kept from it otherwise, and so from the player.
            Ok(SigSet::all().thread_unblock()?)
        };
        // SAFETY: only system calls, which are allowed between fork and exec.
        #[allow(
            unsafe_code,
            reason = "the player has to do this itself, before it is one"
        )]
        unsafe {
            command.pre_exec(prepare);
        }
        let child = command
            .spawn()
            .with_context(|| format!("cannot start {}", program.display()))?;
        let group = Pid::from_raw(child.id().cast_signed());
        tracing::info!(%group, "player started");
        std::thread::Builder::new()
            .name("player".into())
            .spawn(move || wait(child, &ended))?;
        Ok(Self { group })
    }

    /// Holds it where it is, or lets it go on.
    pub fn hold(&self, on: bool) {
        self.signal(if on { Signal::SIGSTOP } else { Signal::SIGCONT });
    }

    /// Asks it to end, also if it is held.
    pub fn stop(&self) {
        self.signal(Signal::SIGTERM);
        self.signal(Signal::SIGCONT);
    }

    fn signal(&self, signal: Signal) {
        if let Err(error) = killpg(self.group, signal) {
            tracing::debug!(%error, ?signal, "the player cannot be told");
        }
    }
}

fn wait(mut child: Child, ended: &Sender<ExitStatus>) {
    match child.wait() {
        // Nobody listens once the window is gone.
        Ok(status) => drop(ended.send(status)),
        Err(error) => tracing::error!(%error, "cannot follow the player"),
    }
}

/// The code to exit with for a player that ended with `status`: its own, or that of a shell for
/// one that a signal ended.
pub fn exit_code(status: ExitStatus) -> u8 {
    let code = status.code().or(status.signal().map(|signal| 128 + signal));
    code.and_then(|code| u8::try_from(code).ok()).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use calloop::EventLoop;
    use calloop::channel::{Event, channel};

    use super::*;

    /// Runs `script` with `act` done to it, and returns its exit code, if it ended in time.
    fn run(script: &str, act: impl FnOnce(&Player)) -> Option<u8> {
        // As in this program.
        let blocked = SigSet::from_iter([Signal::SIGTERM, Signal::SIGINT]);
        blocked.thread_block().unwrap();
        let (sender, ended) = channel();
        let arguments = ["-c".into(), script.into()];
        let player = Player::start((OsStr::new("sh"), &arguments), OsStr::new("none"), sender);
        act(&player.unwrap());
        let mut events = EventLoop::try_new().unwrap();
        let handle = events.handle();
        let took = |event, _: &mut (), code: &mut Option<u8>| {
            if let Event::Msg(status) = event {
                *code = Some(exit_code(status));
            }
        };
        handle.insert_source(ended, took).unwrap();
        let mut code = None;
        for _ in 0..20 {
            events
                .dispatch(Duration::from_millis(50), &mut code)
                .unwrap();
            if code.is_some() {
                break;
            }
        }
        code
    }

    #[test]
    fn its_exit_code_is_known() {
        assert_eq!(run("exit 0", |_| {}), Some(0));
        assert_eq!(run("exit 7", |_| {}), Some(7));
        assert_eq!(run("kill -KILL $$", |_| {}), Some(137));
    }

    #[test]
    fn it_has_wayland_and_nothing_else() {
        let script = r#"[ "$WAYLAND_DISPLAY" = none ] && [ -z "$DISPLAY" ] && exit 3"#;
        assert_eq!(run(script, |_| {}), Some(3));
    }

    #[test]
    fn one_that_is_held_does_nothing_until_it_goes_on() {
        assert_eq!(run("sleep 0.2; exit 5", |player| player.hold(true)), None);
        let and_on = |player: &Player| {
            player.hold(true);
            player.hold(false);
        };
        assert_eq!(run("sleep 0.2; exit 5", and_on), Some(5));
    }

    #[test]
    fn one_that_is_held_can_be_asked_to_end() {
        let and_stop = |player: &Player| {
            // Until it hears.
            std::thread::sleep(Duration::from_millis(200));
            player.hold(true);
            player.stop();
        };
        let script = "trap 'exit 6' TERM; while :; do sleep 0.05; done";
        assert_eq!(run(script, and_stop), Some(6));
    }
}
