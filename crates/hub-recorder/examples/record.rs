//! Records the screen of a `hub-compositor`, for trying that without Hub:
//! `record <its display "hub"> <folder> <seconds> [<speaker>]`.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use hub_recorder::{Recorder, Video};

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    let usage = "record <display> <folder> <seconds> [<speaker>]";
    let mut arguments = std::env::args().skip(1);
    let display = PathBuf::from(arguments.next().context(usage)?);
    let folder = PathBuf::from(arguments.next().context(usage)?);
    let seconds = arguments.next().context(usage)?.parse()?;
    let speaker = arguments.next();
    let recorder = Recorder::start(Some(display), |event| println!("{event:?}"));
    recorder.record(Video {
        to: folder.join("video.mkv"),
        cover: Some(folder.join("cover.png")),
        speaker,
    });
    std::thread::sleep(Duration::from_secs_f64(seconds));
    recorder.take_picture(folder.join("picture.png"));
    recorder.stop();
    Ok(())
}
