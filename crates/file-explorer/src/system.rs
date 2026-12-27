//! What the desktop does: opening files, and its trash. `gio` comes with GLib, and within a
//! Flatpak it asks the portals of the system.

use std::path::Path;
use std::process::{Command, Stdio};

const GIO: &str = "gio";

/// Has the system open the file at `path` with the application that it has for such files. Takes
/// until that was started. Why it was not is in the log.
pub fn open(path: &Path) -> bool {
    // The application has the same place for errors as gio, and keeps it as long as it runs. So
    // that cannot be a pipe to here.
    let status = gio("open", path).stdout(Stdio::null()).status();
    match status {
        Ok(status) => status.success(),
        Err(error) => {
            tracing::error!(%error, "cannot start {GIO}");
            false
        }
    }
}

/// Moves what is at `path` to the trash of the system, or returns why it cannot.
pub fn trash(path: &Path) -> Result<(), String> {
    match gio("trash", path).output() {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(reason(&String::from_utf8_lossy(&output.stderr), path)),
        Err(error) => Err(format!("{GIO}: {error}")),
    }
}

/// Has gio do something with an absolute `path`.
fn gio(what: &str, path: &Path) -> Command {
    let mut command = Command::new(GIO);
    command.arg(what).arg(path).stdin(Stdio::null());
    command
}

/// The part of what gio `said` about `path` that is about the reason.
fn reason(said: &str, path: &Path) -> String {
    let line = said.lines().rev().find(|line| line.starts_with(GIO));
    let line = line.or_else(|| said.lines().last()).unwrap_or_default();
    // As in `gio: file:///a%20b: No application is registered`.
    let of_uri = line.split_once("file://").and_then(|(_, rest)| {
        let (_, reason) = rest.split_once(": ")?;
        Some(reason)
    });
    let reason = of_uri.unwrap_or(line).trim();
    reason.replace(&*path.to_string_lossy(), "").trim().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_reason_is_told() {
        let path = Path::new("/dev/shm/a b: c.txt");
        let said = "gio: file:///dev/shm/a%20b:%20c.txt: Trashing on system internal mounts is \
                    not supported\n";
        let reason = reason(said, path);
        assert_eq!(
            reason,
            "Trashing on system internal mounts is not supported"
        );
        assert_eq!(super::reason("", path), "");
    }
}
