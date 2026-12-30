//! Tries every kind of gamepad without having one: pretends that it is plugged in, so that the kernel's own
//! driver takes it, presses each button, and checks that Hub sees the same (ADR-0107).
//!
//! Only for those who work on Hub: it is not built without the feature `pad-test`.

mod check;
mod device;
mod layout;
mod model;
mod nintendo;
mod pads;
mod playstation;
mod recorded;
mod root;
mod steam;
mod uhid;
mod usb;
mod wii;
mod xbox;

use std::io::{self, Write};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use check::{Outcome, Reader, Use};
use model::{Held, Press};
use pads::Pad;
use root::Root;

const HELP: &str = "\
Tries gamepads that are not there, through the kernel's own drivers.

  pad-test list                             the gamepads there are
  pad-test run [--yes] [--json] <pads>...   checks these, or all of them with --all
  pad-test ids [--yes] [<start>...]         checks each that the driver xpad knows by its numbers, or those
                                            whose numbers start like this, such as 045e
  pad-test hold [--yes] <pads>...           plugs these in, and presses what it reads:
                                              south up    one after the other
                                              +south      holds it
                                              -south      lets it go
                                              2:south     on the second one

It asks for root by itself, to pretend the devices. Other programs see them too, so close those
that react to a gamepad, and unplug your own. --yes does not ask about that.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["list"] => {
            list();
            Ok(true)
        }
        ["run", ref rest @ ..] => run(rest),
        ["ids", ref rest @ ..] => ids(rest),
        ["hold", ref rest @ ..] => hold(rest).map(|()| true),
        [root::WORD] => root::serve().map(|()| true),
        ["--help" | "-h"] => {
            println!("{HELP}");
            Ok(true)
        }
        _ => {
            eprintln!("{HELP}");
            Ok(false)
        }
    };
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("pad-test: {error}");
            ExitCode::FAILURE
        }
    }
}

const NOT_HERE: &str = "\
Not here:
  - Steam Deck, Steam Controller of 2026, Switch 2: their drivers are new, and not done yet.
  - GameCube adapter of Nintendo, by its own numbers: SDL reads it itself, and the kernel has no driver.
  - What SDL reads by itself instead of a driver: it needs the right to do so, which only a real seat has.
  - Gameport, serial and parallel port: nothing pretends to be those.
  - Wheels, guitars, dance mats and the like, but for those among the ids.";

fn list() {
    for pad in pads::all() {
        let way = if pad.wireless { "Bluetooth" } else { "USB" };
        println!("{:26}{:13}{way:11}{}", pad.id, pad.driver, pad.name);
    }
    println!("\n{NOT_HERE}");
}

/// What was asked for with a command.
struct Asked {
    pads: Vec<&'static Pad>,
    json: bool,
}

/// Reads what comes after a command that takes gamepads, and asks whether to go on if there was no `--yes`.
fn asked(args: &[&str]) -> io::Result<Asked> {
    let mut asked = Asked {
        pads: Vec::new(),
        json: false,
    };
    let mut yes = false;
    for arg in args {
        match *arg {
            "--yes" => yes = true,
            "--json" => asked.json = true,
            "--all" => asked.pads.extend(pads::all()),
            id => {
                let pad = Pad::find(id);
                let unknown =
                    || io::Error::other(format!("there is no gamepad {id:?}; see pad-test list"));
                asked.pads.push(pad.ok_or_else(unknown)?);
            }
        }
    }
    if asked.pads.is_empty() {
        return Err(io::Error::other("say which gamepads, or --all"));
    }
    go_on(yes)?;
    Ok(asked)
}

/// Asks whether to go on, if that was not said before.
fn go_on(yes: bool) -> io::Result<()> {
    if !yes {
        eprint!("Every program that is open sees the buttons that are pressed. Go on? [y/N] ");
        io::stderr().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        if answer.trim() != "y" {
            return Err(io::Error::other("nothing was done"));
        }
    }
    Ok(())
}

/// Checks everything in the table of `xpad`. Returns whether nothing was wrong.
fn ids(args: &[&str]) -> io::Result<bool> {
    /// How many USB ports can be pretended.
    const PORTS: usize = 8;

    go_on(args.contains(&"--yes"))?;
    let mut root = Root::start()?;
    let mut reader = reader(Use::Playing)?;
    let some = |pad: &&Pad| {
        let mut starts = args.iter().filter(|arg| **arg != "--yes").peekable();
        starts.peek().is_none() || starts.any(|start| pad.id.starts_with(start))
    };
    let pads: Vec<_> = pads::of_xpad().filter(some).collect();
    let mut wrong = 0;
    for some in pads.chunks(PORTS) {
        if reader.check_together(&mut root, some)? {
            continue;
        }
        for pad in some {
            let outcome = reader.check_buttons(&mut root, pad)?;
            if !outcome.wrong.is_empty() {
                println!("{}", pad.name);
                show(pad, Use::Playing, &outcome);
                wrong += 1;
            }
        }
    }
    println!("{} gamepads, {wrong} wrong", pads.len());
    Ok(wrong == 0)
}

/// Reads gamepads, if none is there that is real.
fn reader(as_used: Use) -> io::Result<Reader> {
    let mut reader = Reader::open(as_used);
    match reader.gamepads().first() {
        Some(gamepad) => {
            let error = format!("unplug your own gamepads first: {}", gamepad.name);
            Err(io::Error::other(error))
        }
        None => Ok(reader),
    }
}

/// Returns whether nothing was wrong.
fn run(args: &[&str]) -> io::Result<bool> {
    let asked = asked(args)?;
    let mut root = Root::start()?;
    let (mut right, mut wrong) = (0, 0);
    let mut all = Vec::new();
    if !asked.json {
        println!("{:26}{:10}{:16}{:10}read by", "", "", "driver", "buttons");
    }
    for as_used in [Use::Browsing, Use::Playing] {
        let mut reader = reader(as_used)?;
        for pad in &asked.pads {
            let outcome = reader.check(&mut root, pad)?;
            if outcome.wrong.is_empty() {
                right += 1;
            } else {
                wrong += 1;
            }
            if asked.json {
                all.push(outcome.to_json(pad, as_used));
            } else {
                show(pad, as_used, &outcome);
            }
        }
    }
    if asked.json {
        println!("{}", serde_json::Value::Array(all));
    } else {
        println!("\n{right} right, {wrong} wrong");
    }
    Ok(wrong == 0)
}

fn show(pad: &Pad, as_used: Use, outcome: &Outcome) {
    let drivers: Vec<_> = outcome.drivers.iter().map(String::as_str).collect();
    let by = if outcome.directly {
        "SDL"
    } else {
        "the driver"
    };
    println!(
        "{:26}{:10}{:16}{:10}{by}",
        pad.id,
        format!("{as_used:?}"),
        drivers.join(", "),
        format!("{}/{}", outcome.right, outcome.all),
    );
    for wrong in &outcome.wrong {
        println!("  WRONG: {wrong}");
    }
    if let Some(mapping) = &outcome.mapping {
        println!("  {mapping}");
    }
}

/// Plugs gamepads in for another program, and presses what is typed.
fn hold(args: &[&str]) -> io::Result<()> {
    let asked = asked(args)?;
    let mut root = Root::start()?;
    let mut held = Vec::new();
    for (pad, number) in asked.pads.iter().zip(1..) {
        root.connect(number, pad)?;
        held.push(Held::default());
    }
    eprintln!("plugged in; press Ctrl-D to pull them out");
    for line in io::stdin().lines() {
        for word in line?.split_whitespace() {
            if let Err(error) = press(&mut root, &mut held, word) {
                eprintln!("{word}: {error}");
            }
        }
    }
    Ok(())
}

/// Does what one word says, such as `south`, `+2:up` or `-2:up`.
fn press(root: &mut Root, held: &mut [Held], word: &str) -> io::Result<()> {
    /// How long a button is held that is only pressed.
    const TAP: Duration = Duration::from_millis(120);

    let (hold, rest) = match (word.strip_prefix('+'), word.strip_prefix('-')) {
        (Some(rest), _) => (Some(true), rest),
        (_, Some(rest)) => (Some(false), rest),
        _ => (None, word),
    };
    let (number, name) = rest.split_once(':').unwrap_or(("1", rest));
    let number: u8 = number.parse().map_err(io::Error::other)?;
    let press: Press = name.parse().map_err(io::Error::other)?;
    let there = usize::from(number)
        .checked_sub(1)
        .and_then(|index| held.get_mut(index));
    let held = there.ok_or_else(|| io::Error::other("there are not so many gamepads"))?;
    if hold != Some(false) {
        held.hold(press);
        root.hold(number, held)?;
    }
    if hold.is_none() {
        thread::sleep(TAP);
    }
    if hold != Some(true) {
        held.let_go(press);
        root.hold(number, held)?;
        thread::sleep(TAP);
    }
    Ok(())
}
