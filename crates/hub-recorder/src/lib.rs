//! `hub-recorder` — pictures and videos of the whole screen (ADR-0064).
//!
//! A [`Recorder`] takes in what the desktop shows, so it is all the same to it what that is: a
//! game in any emulator, a video, a comic or Hub. The desktop asks the user once whether it
//! may. All work is done on a thread of its own, which tells what became of it as [`Event`]s.

#![forbid(unsafe_code)]

#[cfg(target_os = "linux")]
mod encoder;
mod file;
#[cfg(target_os = "linux")]
mod pipeline;
#[cfg(target_os = "linux")]
mod portal;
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
    /// The user has not allowed it, or not any more. Only [`Recorder::allow`] asks.
    #[error("the screen may not be recorded")]
    NotAllowed,
    /// The desktop does not let anything record it.
    #[error("the desktop has no way to record the screen: {0}")]
    NoPortal(String),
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
    /// This is what allows recording the screen from now on, in place of the one before, which is
    /// worth nothing any more. Without one, the user has to be asked again.
    Permission(Option<String>),
    /// The user was asked, and it may not be recorded, or cannot.
    Refused(RecordError),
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
    Allow,
    Forget,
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

impl Recorder {
    /// One that tells `tell` what becomes of everything, on another thread. `permission` is what
    /// came with [`Event::Permission`] last. Nothing is opened before it is needed.
    pub fn start(permission: Option<String>, tell: impl Fn(Event) + Send + 'static) -> Self {
        let (sender, orders) = channel();
        #[cfg(target_os = "linux")]
        let work = move || work::work(&orders, permission, &tell);
        #[cfg(not(target_os = "linux"))]
        let work = move || {
            let _ = permission;
            let no = || RecordError::NoPortal("not made for this system yet".into());
            for order in orders {
                match order {
                    Order::Take(_) => tell(Event::NotTaken(no())),
                    Order::Allow => tell(Event::Refused(no())),
                    Order::Record(_) => tell(Event::NotRecorded(no())),
                    Order::Forget | Order::Stop => {}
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

    /// Asks the user whether the screen may be recorded, unless that is known.
    pub fn allow(&self) {
        self.order(Order::Allow);
    }

    /// Gives up what allows it.
    pub fn forget(&self) {
        self.order(Order::Forget);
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
