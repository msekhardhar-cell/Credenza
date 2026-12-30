//! Tries every kind of gamepad without having one: pretends that it is plugged in, so that the kernel's own
//! driver takes it, presses each button, and checks that Hub sees the same (ADR-0107).
//!
//! Only for those who work on Hub: it is not built without the feature `pad-test`.

mod check;
mod device;
mod layout;
mod model;
mod pads;
mod playstation;
mod root;
mod uhid;
mod usb;
mod xbox;

use std::io::{self, Write};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use check::{Outcome, Reader, Use};
use model::{Held, Press};
use pads::{PADS, Pad};
use root::Root;

const HELP: &str = "\
Tries gamepads that are not there, through the kernel's own drivers.

  pad-test list                             the gamepads there are
  pad-test run [--yes] [--json] <pads>...   checks these, or all of them with --all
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

fn list() {
    for pad in &PADS {
        let way = if pad.is_wireless() {
            "Bluetooth"
        } else {
            "USB"
        };
        println!("{:22}{:12}{way:11}{}", pad.id, pad.driver, pad.name);
    }
}

/// What was asked for with a command.
struct Asked {
    pads: Vec<&'static Pad>,
    json: bool,
}

/// Reads what comes after a command, and asks whether to go on if there was no `--yes`.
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
            "--all" => asked.pads.extend(&PADS),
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
    if !yes {
        eprint!("Every program that is open sees the buttons that are pressed. Go on? [y/N] ");
        io::stderr().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        if answer.trim() != "y" {
            return Err(io::Error::other("nothing was done"));
        }
    }
    Ok(asked)
}

/// Returns whether nothing was wrong.
fn run(args: &[&str]) -> io::Result<bool> {
    let asked = asked(args)?;
    let mut root = Root::start()?;
    let mut outcomes: Vec<(&Pad, Use, Outcome)> = Vec::new();
    for as_used in [Use::Browsing, Use::Playing] {
        let mut reader = Reader::open(as_used);
        if let Some(gamepad) = reader.gamepads().first() {
            let error = format!("unplug your own gamepads first: {}", gamepad.name);
            return Err(io::Error::other(error));
        }
        for pad in &asked.pads {
            if !asked.json {
                eprintln!("{} ({as_used:?})", pad.id);
            }
            outcomes.push((pad, as_used, reader.check(&mut root, pad)?));
        }
    }
    if asked.json {
        let all = outcomes
            .iter()
            .map(|(pad, as_used, outcome)| outcome.to_json(pad, *as_used));
        println!("{}", serde_json::Value::Array(all.collect()));
    } else {
        show(&outcomes);
    }
    Ok(outcomes
        .iter()
        .all(|(.., outcome)| outcome.wrong.is_empty()))
}

fn show(outcomes: &[(&Pad, Use, Outcome)]) {
    println!("\n{:22}{:10}{:16}{:10}read by", "", "", "driver", "buttons");
    for (pad, as_used, outcome) in outcomes {
        let drivers: Vec<_> = outcome.drivers.iter().map(String::as_str).collect();
        let by = if outcome.directly {
            "SDL"
        } else {
            "the driver"
        };
        println!(
            "{:22}{:10}{:16}{:10}{by}",
            pad.id,
            format!("{as_used:?}"),
            drivers.join(", "),
            format!("{}/{}", outcome.right, outcome.all),
        );
        for wrong in &outcome.wrong {
            println!("  WRONG: {wrong}");
        }
    }
    let wrong = outcomes
        .iter()
        .filter(|(.., outcome)| !outcome.wrong.is_empty())
        .count();
    println!("\n{} right, {wrong} wrong", outcomes.len() - wrong);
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
