//! `hub-recorder` — pictures and videos of the whole screen of Hub (ADR-0064, ADR-0091).
//!
//! A [`Recorder`] takes in what the `hub-compositor` shows, so it is all the same to it what that is:
//! a game in any emulator, a video, a comic or Hub. Nobody else is asked, and what the desktop has
//! over it is not there. All work is done on a thread of its own, which tells what became of it as
//! [`Event`]s.

#![forbid(unsafe_code)]

#[cfg(target_os = "linux")]
mod encoder;
mod file;
#[cfg(target_os = "linux")]
mod pipeline;
#[cfg(target_os = "linux")]
mod screen;
#[cfg(target_os = "linux")]
mod work;

use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

use thiserror::Error;

pub use file::recover;

/// Why there is no picture or video.
#[derive(Clone, PartialEq, Eq, Debug, Error)]
pub enum RecordError {
    /// There is no compositor that gives what it shows.
    #[error("there is no screen to record: {0}")]
    NoScreen(String),
    /// The graphics card cannot make videos.
    #[error("there is no graphics card that encodes video")]
    NoEncoder,
    /// Something else went wrong.
    #[error("{0}")]
    Failed(String),
}

/// What became of what a [`Recorder`] was asked to do.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event {
    /// There is a picture in this file.
    Taken(PathBuf),
    /// A video has begun.
    Recording,
    /// It is over, and in this file.
    Saved(PathBuf),
    /// There is no picture.
    NotTaken(RecordError),
    /// There is no video.
    NotRecorded(RecordError),
}

/// What to do.
enum Order {
    Take(PathBuf),
    Record(Video),
    Stop,
}

/// A video to be made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Video {
    /// The file it goes into, which ends in `.mkv`.
    pub to: PathBuf,
    /// The file for a small picture of how it begins, which ends in `.png`.
    pub cover: Option<PathBuf>,
    /// The device whose sound is to be in it, by its name in PipeWire or PulseAudio. The usual
    /// one if there is none.
    pub speaker: Option<String>,
}

/// Takes pictures and makes videos of the screen. Dropping it ends a video that is being made,
/// and waits until that is saved.
pub struct Recorder {
    orders: Option<Sender<Order>>,
    thread: Option<JoinHandle<()>>,
}

/// Whether a graphics card here can make videos. It has to show that, which can take some seconds.
pub fn can_record() -> bool {
    #[cfg(target_os = "linux")]
    return gstreamer::init().is_ok() && encoder::find().is_some();
    #[cfg(not(target_os = "linux"))]
    return false;
}

impl Recorder {
    /// One that tells `tell` what becomes of everything, on another thread. `screen` is where the
    /// compositor listens for Hub, if there is one. Nothing is opened before it is needed.
    pub fn start(screen: Option<PathBuf>, tell: impl Fn(Event) + Send + 'static) -> Self {
        let (sender, orders) = channel();
        #[cfg(target_os = "linux")]
        let work = move || work::work(&orders, screen, &tell);
        #[cfg(not(target_os = "linux"))]
        let work = move || {
            let _ = screen;
            let no = || RecordError::NoScreen("not made for this system yet".into());
            for order in orders {
                match order {
                    Order::Take(_) => tell(Event::NotTaken(no())),
                    Order::Record(_) => tell(Event::NotRecorded(no())),
                    Order::Stop => {}
                }
            }
        };
        let thread = std::thread::Builder::new().name("recorder".into());
        let thread = thread
            .spawn(work)
            .inspect_err(|error| tracing::error!(%error, "nothing can be recorded"));
        Self {
            orders: Some(sender),
            thread: thread.ok(),
        }
    }

    /// Takes a picture into the file `to`, which ends in `.png`.
    pub fn take_picture(&self, to: PathBuf) {
        self.order(Order::Take(to));
    }

    /// Makes a `video` until [`stop`](Self::stop), unless one is being made.
    pub fn record(&self, video: Video) {
        self.order(Order::Record(video));
    }

    /// Ends the video.
    pub fn stop(&self) {
        self.order(Order::Stop);
    }

    fn order(&self, order: Order) {
        if let Some(orders) = &self.orders {
            // Nobody listens where there is no thread, and that was logged.
            let _ = orders.send(order);
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.orders = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
