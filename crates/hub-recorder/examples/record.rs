//! Takes a picture and makes a video of the screen, for trying it out:
//!
//!     cargo run -p hub-recorder --example record -- <folder> [seconds] [speaker]
//!
//! What allows it is kept in the folder. While the video is made, there is a second picture.

use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use hub_recorder::{Event, Recorder, Video};

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .init();
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().context("which folder?")?);
    let seconds = args.next().map_or(Ok(5.0), |seconds| seconds.parse())?;
    let speaker = args.next();
    let permission = folder.join("permission");
    hub_recorder::recover(&folder);

    let (sender, events) = channel();
    let known = std::fs::read_to_string(&permission).ok();
    let recorder = Recorder::start(known, move |event| {
        let _ = sender.send(event);
    });
    let wait = |wanted: fn(&Event) -> bool| -> Result<()> {
        loop {
            let event = events.recv()?;
            println!("{event:?}");
            match &event {
                Event::Permission(Some(new)) => std::fs::write(&permission, new)?,
                Event::Refused(error) | Event::NotTaken(error) | Event::NotRecorded(error) => {
                    bail!(error.clone())
                }
                _ => {}
            }
            if wanted(&event) {
                return Ok(());
            }
        }
    };
    std::fs::create_dir_all(&folder)?;
    recorder.allow();
    recorder.take_picture(folder.join("before.png"));
    wait(|event| matches!(event, Event::Taken(_)))?;
    recorder.record(Video {
        cover: None,
        to: folder.join("video.mkv"),
        speaker,
    });
    wait(|event| matches!(event, Event::Recording))?;
    std::thread::sleep(Duration::from_secs_f64(seconds / 2.0));
    recorder.take_picture(folder.join("meanwhile.png"));
    std::thread::sleep(Duration::from_secs_f64(seconds / 2.0));
    recorder.stop();
    wait(|event| matches!(event, Event::Saved(_)))
}
