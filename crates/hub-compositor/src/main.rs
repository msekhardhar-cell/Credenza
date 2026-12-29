//! `hub-compositor` — shows a player in a part of the screen (ADR-0088).
//!
//! It is what the screen is to the player: a Wayland compositor, itself in a window of the desktop.
//! Players hand it their finished frames in the memory of the graphics card, as they would to the
//! desktop, so nothing is put into them. [`screen`] is what they speak to, [`draw`] puts their windows
//! where [`region`] says, [`glow`] makes light
//! of them, [`input`] passes on the keyboard and the mouse, whose pointer a game can
//! [`lock`], and [`child`] is the player itself, unless Hub starts that. Gamepads are read by the player from the system, and never come by here.

#![deny(unsafe_code)]

mod child;
mod draw;
mod glow;
mod input;
mod lock;
mod mouse;
mod options;
mod pace;
mod region;
mod screen;

use std::process::ExitCode;

use anyhow::{Context, Result, anyhow};
use calloop::EventLoop;
use calloop::channel::{Event, channel};
use calloop::signals::{Signal, Signals};
use smithay::backend::winit::{self, WinitEvent};
use smithay::reexports::wayland_server::Display;
use smithay::reexports::winit::window::{Fullscreen, Window};
use tracing_subscriber::EnvFilter;

use child::Player;
use hub_pipe::compositor::{Asked, Said};
use hub_pipe::{Heard, Pipe};
use mouse::Mouse;
use options::{Options, USAGE, Whom};
use region::Region;
use screen::{Screen, Whose};

fn main() -> ExitCode {
    // Mesa and smithay tell much about themselves.
    let usual = || EnvFilter::new("warn,hub_compositor=info");
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| usual());
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments.first().is_some_and(|first| first == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match Options::parse(arguments).and_then(|options| run(&options)) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Shows the player until it is over, and returns its exit code.
fn run(options: &Options) -> Result<u8> {
    // Before there is another thread, which would hear them in the usual way.
    let signals = Signals::new(&[Signal::SIGTERM, Signal::SIGINT])?;
    let mut events: EventLoop<'static, Screen> = EventLoop::try_new()?;
    let handle = events.handle();

    let fill = (!options.windowed).then_some(Fullscreen::Borderless(None));
    let attributes = Window::default_attributes()
        .with_title("Credenza")
        .with_fullscreen(fill);
    // It shows once something is drawn, so not before the player does.
    let (backend, window) = winit::init_from_attributes(attributes)
        .map_err(|error| anyhow!("there can be no window: {error}"))?;
    let mouse = Mouse::of(backend.window());
    let display = Display::new()?;
    let mut screen = Screen::new(display, &events, backend, options.region)?;
    screen.has_glow = options.glow;
    let path = match &options.player {
        Whom::Program(..) => None,
        Whom::Comes(path) => Some(path.as_path()),
    };
    let socket = screen::listen(&handle, Whose::Player, path)?;

    let insert = |error: String| anyhow!("cannot follow what happens: {error}");
    handle
        .insert_source(window, |event, (), screen| match event {
            WinitEvent::Resized { .. } => screen.resize(),
            WinitEvent::Focus(on) => screen.focus(on),
            WinitEvent::Input(event) => screen.input(event),
            WinitEvent::CloseRequested => screen.close(),
            WinitEvent::Redraw => screen.wanted(),
        })
        .map_err(|error| insert(error.to_string()))?;
    match mouse {
        // After the window, which reads what comes for both.
        Ok(mouse) => {
            handle
                .insert_source(mouse, |moved, (), screen| screen.moved(moved))
                .map_err(|error| insert(error.to_string()))?;
        }
        Err(error) => tracing::warn!("how the mouse moves is not known: {error:#}"),
    }
    handle
        .insert_source(signals, |_, _, screen| screen.stop())
        .map_err(|error| insert(error.to_string()))?;
    let (sender, ended) = channel();
    handle
        .insert_source(ended, |event, (), screen| {
            if let Event::Msg(status) = event {
                screen.ended(status);
            }
        })
        .map_err(|error| insert(error.to_string()))?;

    if options.stdio {
        let mut pipe = Pipe::open().context("cannot speak with Hub")?;
        let (sender, heard) = channel();
        // It may be over already.
        pipe.listen(move |heard| drop(sender.send(heard)))?;
        handle
            .insert_source(heard, |event, (), screen| match event {
                Event::Msg(Heard::Asked(Asked::Hold { on })) => screen.hold(on),
                Event::Msg(Heard::Asked(Asked::Region { part, glow })) => match part {
                    None => screen.place(Region::Whole, glow),
                    Some(part) => match Region::part(part.map(f64::from)) {
                        Some(region) => screen.place(region, glow),
                        None => tracing::warn!(?part, "this is no part of the screen"),
                    },
                },
                Event::Msg(Heard::Quit) => screen.stop(),
                // The player goes on without Hub, which finds it when it is back.
                Event::Msg(Heard::Gone) => {
                    screen.hold(false);
                    screen.pipe = None;
                    screen.is_alone = true;
                }
                Event::Closed => {}
            })
            .map_err(|error| insert(error.to_string()))?;
        let display = screen::listen(&handle, Whose::Hub, None)?;
        let display = display.to_string_lossy().into_owned();
        pipe.say(&Said::Listens { display });
        screen.pipe = Some(pipe);
        screen.has_overlay_key = options.overlay_key;
    }
    if let Whom::Program(program, arguments) = &options.player {
        screen.player = Some(Player::start((program, arguments), &socket, sender)?);
    }
    events
        .run(None, &mut screen, Screen::go_on)
        .context("the loop of events broke")?;
    tracing::info!("{}", screen.pace);
    // What it started may still be there.
    screen.stop();
    Ok(screen.exit_code())
}
