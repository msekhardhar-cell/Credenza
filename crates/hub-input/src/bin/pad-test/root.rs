//! The part that has to be root, as only root may pretend a device. Everything else runs as the user, or
//! it would not come out that they may not read a gamepad.
//!
//! It is this program again, which does what it reads and answers with a line for each. Every gamepad is
//! gone when it ends, however that comes about.

use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::MetadataExt;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use crate::model::Held;
use crate::pads::{Connected, Pad};

/// The word on the command line that makes this program that part.
pub const WORD: &str = "as-root";

/// Does what is asked for, until nothing more comes.
pub fn serve() -> io::Result<()> {
    for module in ["vhci-hcd", "uhid"] {
        let loaded = Command::new("modprobe").arg(module).status()?;
        if !loaded.success() {
            println!("the kernel has no {module}");
            return Ok(());
        }
    }
    println!("ok");
    let mut connected = BTreeMap::new();
    for line in io::stdin().lines() {
        match obey(&line?, &mut connected) {
            Ok(()) => println!("ok"),
            Err(error) => println!("{error}"),
        }
        io::stdout().flush()?;
    }
    Ok(())
}

fn obey(line: &str, connected: &mut BTreeMap<u8, Connected>) -> Result<(), String> {
    let mut words = line.split(' ');
    let mut word = || words.next().unwrap_or_default();
    let (command, number) = (word(), word());
    let number = number
        .parse()
        .map_err(|_| format!("{number:?} is no number"))?;
    match command {
        "connect" => {
            let id = word();
            let pad = Pad::find(id).ok_or_else(|| format!("there is no gamepad {id:?}"))?;
            let new = pad.connect(number).map_err(|error| error.to_string())?;
            connected.insert(number, new);
        }
        "hold" => {
            let held = word().parse()?;
            connected
                .get(&number)
                .ok_or("it is not connected")?
                .hold(held);
        }
        "disconnect" => drop(connected.remove(&number)),
        _ => return Err(format!("there is no command {command:?}")),
    }
    Ok(())
}

/// That part, as the rest of the program sees it.
pub struct Root {
    child: Child,
    /// Taken when it is to end.
    orders: Option<ChildStdin>,
    answers: BufReader<ChildStdout>,
}

impl Root {
    /// Starts it, for which `sudo` or `run0` may ask for a password.
    pub fn start() -> io::Result<Self> {
        if std::fs::metadata("/proc/self")?.uid() == 0 {
            let error = "run it as the user who plays; it asks for root by itself";
            return Err(io::Error::other(error));
        }
        let program = std::env::current_exe()?;
        let by = |asker: &str, how: &str| {
            Command::new(asker)
                .args([how.as_ref(), program.as_os_str(), WORD.as_ref()])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
        };
        let mut child = match by("sudo", "--") {
            // The image has only that of systemd.
            Err(error) if error.kind() == io::ErrorKind::NotFound => by("run0", "--pipe")?,
            child => child?,
        };
        let (Some(orders), Some(answers)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::Error::other("nothing can be said to it"));
        };
        let mut root = Self {
            child,
            orders: Some(orders),
            answers: BufReader::new(answers),
        };
        root.answered()?;
        Ok(root)
    }

    /// Connects `pad` as the one with this number.
    pub fn connect(&mut self, number: u8, pad: &Pad) -> io::Result<()> {
        self.order(&format!("connect {number} {}", pad.id))
    }

    pub fn hold(&mut self, number: u8, held: &Held) -> io::Result<()> {
        self.order(&format!("hold {number} {held}"))
    }

    pub fn disconnect(&mut self, number: u8) -> io::Result<()> {
        self.order(&format!("disconnect {number}"))
    }

    fn order(&mut self, line: &str) -> io::Result<()> {
        if let Some(orders) = &mut self.orders {
            writeln!(orders, "{line}")?;
        }
        self.answered()
    }

    fn answered(&mut self) -> io::Result<()> {
        let mut line = String::new();
        self.answers.read_line(&mut line)?;
        match line.trim_end() {
            "ok" => Ok(()),
            "" => Err(io::Error::other("the part that is root has ended")),
            error => Err(io::Error::other(error)),
        }
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        // It ends when nothing more can come.
        self.orders = None;
        let _ = self.child.wait();
    }
}
