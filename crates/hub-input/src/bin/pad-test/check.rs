//! What is to become of each gamepad, checked with the same code by which Hub reads them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{fs, io, thread};

use hub_input::{Combo, Input};
use hub_traits::{Control, Gamepad};
use serde_json::{Value, json};

use crate::model::{Held, Press};
use crate::pads::Pad;
use crate::root::Root;

/// The longest that a driver takes for a gamepad, and Hub for a button.
const TO_CONNECT: Duration = Duration::from_secs(6);
const TO_PRESS: Duration = Duration::from_millis(400);
/// How long something has to stay as it is to count.
const TO_STAY: Duration = Duration::from_millis(250);
const TO_STAY_PRESSED: Duration = Duration::from_millis(20);

/// Both ways in which Hub reads gamepads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    /// While browsing, SDL may do without the kernel's driver.
    Browsing,
    /// While a player has them too.
    Playing,
}

/// What became of a gamepad in one of these uses.
#[derive(Default)]
pub struct Outcome {
    /// The drivers that took it.
    pub drivers: BTreeSet<String>,
    /// Whether SDL did without them.
    pub directly: bool,
    /// Buttons that did what they should, and all there are.
    pub right: usize,
    pub all: usize,
    /// What went wrong.
    pub wrong: Vec<String>,
}

impl Outcome {
    pub fn to_json(&self, pad: &Pad, as_used: Use) -> Value {
        json!({
            "pad": pad.id,
            "use": format!("{as_used:?}").to_lowercase(),
            "drivers": self.drivers,
            "read_directly": self.directly,
            "buttons_right": self.right,
            "buttons": self.all,
            "wrong": self.wrong,
        })
    }
}

/// Hub's part of reading gamepads.
pub struct Reader {
    input: Input,
    as_used: Use,
}

impl Reader {
    /// There can be one at a time.
    pub fn open(as_used: Use) -> Self {
        let input = match as_used {
            Use::Browsing => Input::open(None, []),
            Use::Playing => Input::away([]),
        };
        Self { input, as_used }
    }

    pub fn gamepads(&mut self) -> Vec<Gamepad> {
        self.input.update(Instant::now());
        self.input.gamepads()
    }

    /// Waits until this is so and stays so. Returns whether it came to that.
    fn wait(
        &mut self,
        most: Duration,
        stays: Duration,
        mut so: impl FnMut(&mut Input) -> bool,
    ) -> bool {
        let end = Instant::now() + most;
        let mut since = None;
        loop {
            let now = Instant::now();
            self.input.update(now);
            if so(&mut self.input) {
                if now - *since.get_or_insert(now) >= stays {
                    return true;
                }
            } else if now >= end {
                return false;
            } else {
                since = None;
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn count(&mut self, count: usize) -> bool {
        // What is gone does not come back, but there may be one too many.
        let stays = if count == 0 { Duration::ZERO } else { TO_STAY };
        self.wait(TO_CONNECT, stays, |input| {
            let gamepads = input.gamepads();
            gamepads.len() == count && gamepads.iter().all(|gamepad| gamepad.usable)
        })
    }

    /// Whether these are held, and no others.
    fn holds(&mut self, controls: &[Control]) -> bool {
        self.wait(TO_PRESS, TO_STAY_PRESSED, |input| {
            let held: BTreeSet<_> = input.held_by_player().into_iter().collect();
            held == controls.iter().copied().collect()
        })
    }

    /// Tries everything with a gamepad.
    pub fn check(&mut self, root: &mut Root, pad: &Pad) -> io::Result<Outcome> {
        let mut outcome = Outcome::default();
        root.connect(1, pad)?;
        let there = self.count(1);
        outcome.drivers = drivers();
        if !outcome.drivers.iter().eq([pad.driver]) {
            outcome
                .wrong
                .push(format!("the driver is to be {}", pad.driver));
        }
        if there {
            self.check_connected(root, pad, &mut outcome)?;
        } else {
            let names: Vec<_> = self
                .gamepads()
                .into_iter()
                .map(|gamepad| gamepad.name)
                .collect();
            outcome
                .wrong
                .push(format!("Hub is to see one gamepad, and sees {names:?}"));
            outcome.wrong.extend(unreadable());
        }
        for number in [2, 1] {
            root.disconnect(number)?;
        }
        if !self.count(0) {
            outcome
                .wrong
                .push("it is still there after it was pulled out".into());
        }
        Ok(outcome)
    }

    fn check_connected(
        &mut self,
        root: &mut Root,
        pad: &Pad,
        outcome: &mut Outcome,
    ) -> io::Result<()> {
        if let Some(gamepad) = self.gamepads().first() {
            // SDL says so by the letter h at the end.
            outcome.directly = gamepad.model.get(28..30) == Some("68");
        }
        if self.as_used == Use::Browsing {
            // One with a guessed layout only counts from its first press on.
            let known = self.input.active() == Combo::Gamepad;
            if known != pad.known {
                let was = if known { "knows" } else { "guesses" };
                outcome.wrong.push(format!("Hub {was} its buttons"));
            }
            // Now what is held can be asked for, and SDL goes on as it was.
            self.input.set_away(true);
        }
        let mut wrongs = Vec::new();
        for press in pad.presses() {
            outcome.all += 1;
            match self.check_press(root, press)? {
                None => outcome.right += 1,
                Some(wrong) => wrongs.push(wrong),
            }
        }

        if outcome.right == 0 {
            outcome.wrong.push("no button does what it should".into());
            return Ok(());
        }
        outcome.wrong.extend(wrongs);

        // A second one of its kind, with something held on each.
        root.connect(2, pad)?;
        let [one, other] = [Control::South, Control::East];
        let both = self.count(2) && {
            root.hold(1, &Press::Control(one).into())?;
            root.hold(2, &Press::Control(other).into())?;
            self.holds(&[one, other])
        };
        if !both {
            outcome
                .wrong
                .push("two of them do not work at the same time".into());
        }
        root.disconnect(2)?;
        root.disconnect(1)?;
        if !self.count(0) {
            outcome
                .wrong
                .push("they are still there after they were pulled out".into());
        }
        root.connect(1, pad)?;
        let again = self.count(1) && {
            root.hold(1, &Press::Control(one).into())?;
            self.holds(&[one])
        };
        if !again {
            outcome
                .wrong
                .push("it does not work when it is plugged in again".into());
        }
        if self.as_used == Use::Browsing {
            self.input.set_away(false);
        }
        Ok(())
    }

    /// Presses this and lets it go. Returns what was wrong with that.
    fn check_press(&mut self, root: &mut Root, press: Press) -> io::Result<Option<String>> {
        self.input.take_guide();
        root.hold(1, &press.into())?;
        let as_it_should = match press {
            Press::Control(control) => self.holds(&[control]) && !self.input.take_guide(),
            Press::Guide => {
                let mut pressed = false;
                self.wait(TO_PRESS, Duration::ZERO, |input| {
                    pressed |= input.take_guide();
                    pressed && input.held_by_player().is_empty()
                })
            }
        };
        let instead = self.input.held_by_player();
        root.hold(1, &Held::default())?;
        let let_go = self.holds(&[]);
        Ok(match (as_it_should, let_go) {
            (true, true) => None,
            (true, false) => Some(format!("{} stays pressed", press.name())),
            (false, _) => Some(format!("{} is {instead:?}", press.name())),
        })
    }
}

/// The nodes of the gamepads that are pretended, below `/sys`.
fn nodes() -> Vec<PathBuf> {
    let nodes = fs::read_dir("/sys/class/input")
        .into_iter()
        .flatten()
        .flatten();
    let nodes = nodes.filter(|node| node.file_name().as_encoded_bytes().starts_with(b"event"));
    let nodes = nodes.filter_map(|node| node.path().canonicalize().ok());
    nodes.filter(|node| is_pretended(node)).collect()
}

fn is_pretended(node: &Path) -> bool {
    let mut parts = node.iter();
    parts.any(|part| part == "vhci_hcd.0" || part == "uhid")
}

/// The drivers behind these.
fn drivers() -> BTreeSet<String> {
    let nodes = nodes();
    let drivers = nodes.iter().filter_map(|node| {
        let driver = node
            .ancestors()
            .find_map(|part| fs::read_link(part.join("driver")).ok())?;
        Some(driver.file_name()?.to_string_lossy().into_owned())
    });
    drivers.collect()
}

/// Says which of these the user may not read.
fn unreadable() -> Vec<String> {
    let devices = nodes().into_iter().filter_map(|node| {
        let device = Path::new("/dev/input").join(node.file_name()?);
        let error = fs::File::open(&device).err()?;
        Some(format!("{}: {error}", device.display()))
    });
    devices.collect()
}
