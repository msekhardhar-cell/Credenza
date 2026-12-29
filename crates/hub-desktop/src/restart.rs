//! Starting Hub anew, in place of the one that has just ended.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};

use crate::own_screen;

/// What the system gave Hub for having the focus. It was for one start only.
pub const TOKENS: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];

/// How to start this program again, with the folder `data` and `fullscreen` if those were named.
/// What it was to do first is done.
pub fn command(data: Option<&Path>, fullscreen: Option<bool>) -> Result<Command> {
    let program = std::env::current_exe().context("finding out where Credenza is")?;
    let mut command = Command::new(program);
    if let Some(data) = data {
        command.arg("--data-dir").arg(data);
    }
    command.args(fullscreen.map(|fills| if fills { "--fullscreen" } else { "--windowed" }));
    for token in TOKENS {
        command.env_remove(token);
    }
    own_screen::leave(&mut command);
    Ok(command)
}

/// Runs `command` in place of this process, so whoever waits for that goes on waiting, and a
/// sandbox stays.
#[cfg(unix)]
pub fn run(mut command: Command) -> Result<()> {
    use std::os::unix::process::CommandExt;

    tracing::debug!("starting anew");
    Err(command.exec()).context("starting Credenza anew")
}

/// Starts `command`, which goes on when this process ends.
#[cfg(not(unix))]
pub fn run(mut command: Command) -> Result<()> {
    tracing::info!("starting anew");
    command.spawn().context("starting Credenza anew")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_starts_as_before_but_for_what_was_done_first() {
        let args = |data: Option<&str>, fullscreen| {
            let command = command(data.map(Path::new), fullscreen).unwrap();
            let args = command
                .get_args()
                .map(|arg| arg.to_str().unwrap().to_string());
            args.collect::<Vec<_>>()
        };
        assert!(args(None, None).is_empty());
        assert_eq!(
            args(Some("/a b"), Some(false)),
            ["--data-dir", "/a b", "--windowed"]
        );
        assert_eq!(args(None, Some(true)), ["--fullscreen"]);
    }
}
