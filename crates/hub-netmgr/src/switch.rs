//! The switch of the kernel for Bluetooth. The desktop turns it off with that, and systemd has it
//! stay that way over a restart; so nobody else can turn it on.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// Which radios, and what to do, as in `linux/rfkill.h`.
const BLUETOOTH: u8 = 2;
const CHANGE_ALL: u8 = 3;

/// Whether a switch on the machine itself has it off, which nobody else can change.
pub(crate) fn is_locked() -> bool {
    locks(Path::new("/sys/class/rfkill"))
}

/// Whether one of the switches in `folder` does that.
fn locks(folder: &Path) -> bool {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let says = |folder: &Path, name, what: &str| {
        fs::read_to_string(folder.join(name)).is_ok_and(|text| text.trim() == what)
    };
    entries
        .map(|entry| entry.path())
        .any(|path| says(&path, "type", "bluetooth") && says(&path, "hard", "1"))
}

pub(crate) fn turn(on: bool) -> io::Result<()> {
    let mut switch = OpenOptions::new().write(true).open("/dev/rfkill")?;
    // Of all there are, whose number does not matter then.
    switch.write_all(&[0, 0, 0, 0, BLUETOOTH, CHANGE_ALL, u8::from(!on), 0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_switch_of_bluetooth_counts() {
        let folder = std::env::temp_dir().join(format!("hub-switch-{}", std::process::id()));
        let add = |name: &str, kind: &str, hard: &str| {
            let of = folder.join(name);
            fs::create_dir_all(&of).unwrap();
            fs::write(of.join("type"), format!("{kind}\n")).unwrap();
            fs::write(of.join("hard"), format!("{hard}\n")).unwrap();
        };
        assert!(!locks(&folder), "there is none");
        add("rfkill0", "wlan", "1");
        add("rfkill1", "bluetooth", "0");
        assert!(!locks(&folder));
        add("rfkill2", "bluetooth", "1");
        assert!(locks(&folder));
        fs::remove_dir_all(&folder).unwrap();
    }
}
