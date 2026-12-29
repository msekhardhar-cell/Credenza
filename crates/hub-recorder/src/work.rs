//! The thread that does the work, one order after the other.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use gstreamer as gst;

use crate::encoder::{self, Encoder};
use crate::pipeline::{self, Recording};
use crate::screen::Screen;
use crate::{Event, Order, RecordError, Video};

/// How often to look whether a video can go on.
const LOOK_EVERY: Duration = Duration::from_millis(200);

/// How wide the small picture of a video is.
const COVER_WIDTH: u32 = 640;

struct Worker<'a> {
    /// Where the compositor listens, if there is one.
    screen: Option<PathBuf>,
    encoder: Option<Encoder>,
    recording: Option<Recording>,
    tell: &'a dyn Fn(Event),
}

/// Does what `orders` say until there is nobody left to give any.
pub(crate) fn work(orders: &Receiver<Order>, screen: Option<PathBuf>, tell: &dyn Fn(Event)) {
    let mut worker = Worker {
        screen,
        encoder: None,
        recording: None,
        tell,
    };
    loop {
        let order = match worker.recording {
            Some(_) => orders.recv_timeout(LOOK_EVERY),
            None => orders.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match order {
            Ok(order) => worker.follow(order),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return worker.end(),
        }
        worker.look();
    }
}

impl Worker<'_> {
    fn follow(&mut self, order: Order) {
        let began = Instant::now();
        match order {
            Order::Take(to) => {
                let taken = self.take(&to);
                tracing::info!(elapsed = ?began.elapsed(), ok = taken.is_ok(), "took a picture");
                self.tell(match taken {
                    Ok(()) => Event::Taken(to),
                    Err(error) => Event::NotTaken(error),
                });
            }
            Order::Record(video) if self.recording.is_none() => match self.record(video) {
                Ok(recording) => {
                    tracing::info!(elapsed = ?began.elapsed(), "recording");
                    self.recording = Some(recording);
                    self.tell(Event::Recording);
                }
                Err(error) => self.tell(Event::NotRecorded(error)),
            },
            Order::Record(_) => {}
            Order::Stop => self.end(),
        }
    }

    fn tell(&self, event: Event) {
        (self.tell)(event);
    }

    fn screen(&self) -> Result<Screen, RecordError> {
        let none = || RecordError::NoScreen("the desktop shows Credenza by itself".into());
        Screen::open(self.screen.as_deref().ok_or_else(none)?)
    }

    fn take(&self, to: &Path) -> Result<(), RecordError> {
        ready(to)?;
        pipeline::picture(self.screen()?, to, None)
    }

    fn cover(&self, to: &Path) -> Result<(), RecordError> {
        ready(to)?;
        pipeline::picture(self.screen()?, to, Some(COVER_WIDTH))
    }

    fn record(&mut self, video: Video) -> Result<Recording, RecordError> {
        let Video { to, cover, speaker } = video;
        ready(&to)?;
        if self.encoder.is_none() {
            self.encoder = encoder::find();
        }
        let encoder = self.encoder.clone().ok_or(RecordError::NoEncoder)?;
        let recording = Recording::begin(|| self.screen(), &encoder, to, speaker.as_deref())?;
        if let Some(cover) = cover
            && let Err(error) = self.cover(&cover)
        {
            tracing::warn!(%error, "a video has no cover");
        }
        Ok(recording)
    }

    /// Ends a video that cannot go on.
    fn look(&mut self) {
        let problem = self.recording.as_ref().and_then(Recording::problem);
        if let Some(error) = problem {
            tracing::warn!(%error, "the video ends here");
            self.end();
        }
    }

    fn end(&mut self) {
        let Some(recording) = self.recording.take() else {
            return;
        };
        self.tell(match recording.end() {
            Ok(file) => Event::Saved(file),
            Err(error) => Event::NotRecorded(error),
        });
    }
}

/// Gets GStreamer ready, and a folder for `file`.
fn ready(file: &Path) -> Result<(), RecordError> {
    gst::init()?;
    let folder = file.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    std::fs::create_dir_all(&folder).map_err(|error| {
        RecordError::Failed(format!("cannot create {}: {error}", folder.display()))
    })
}
