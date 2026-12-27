//! The thread that does the work, one order after the other.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use gstreamer as gst;

use crate::encoder::{self, Encoder};
use crate::pipeline::{self, Recording};
use crate::portal::{Portal, Screen};
use crate::{Event, Order, RecordError, Video};

/// How often to look whether a video can go on.
const LOOK_EVERY: Duration = Duration::from_millis(200);

/// How wide the small picture of a video is.
const COVER_WIDTH: u32 = 640;

struct Worker<'a> {
    /// Is there once it was needed.
    portal: Option<Portal>,
    permission: Option<String>,
    encoder: Option<Encoder>,
    recording: Option<Recording>,
    tell: &'a dyn Fn(Event),
}

/// Does what `orders` say until there is nobody left to give any.
pub(crate) fn work(orders: &Receiver<Order>, permission: Option<String>, tell: &dyn Fn(Event)) {
    let mut worker = Worker {
        portal: None,
        permission,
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
            Order::Allow => {
                if let Err(error) = self.screen(true) {
                    self.tell(Event::Refused(error));
                } else if self.permission.is_none() {
                    let error = "it does not remember what the user allowed".into();
                    self.tell(Event::Refused(RecordError::NoPortal(error)));
                }
            }
            Order::Forget => {
                self.permission = None;
                self.tell(Event::Permission(None));
            }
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

    /// Opens the screen, and tells what allows it from now on.
    fn screen(&mut self, may_ask: bool) -> Result<Screen, RecordError> {
        let portal = match &mut self.portal {
            Some(portal) => portal,
            none => none.insert(Portal::open()?),
        };
        let before = self.permission.clone();
        let screen = portal.screen(&mut self.permission, may_ask);
        if self.permission != before {
            self.tell(Event::Permission(self.permission.clone()));
        }
        if let Err(error) = &screen {
            tracing::warn!(%error, "no screen");
            // It may have been started anew.
            self.portal = None;
        }
        screen
    }

    fn take(&mut self, to: &Path) -> Result<(), RecordError> {
        ready(to)?;
        pipeline::picture(|| self.screen(false), to, None)
    }

    fn cover(&mut self, to: &Path) -> Result<(), RecordError> {
        ready(to)?;
        pipeline::picture(|| self.screen(false), to, Some(COVER_WIDTH))
    }

    fn record(&mut self, video: Video) -> Result<Recording, RecordError> {
        let Video { to, cover, speaker } = video;
        ready(&to)?;
        if self.encoder.is_none() {
            self.encoder = encoder::find();
        }
        let encoder = self.encoder.clone().ok_or(RecordError::NoEncoder)?;
        let screen = self.screen(false)?;
        let recording = Recording::begin(screen, &encoder, to, speaker.as_deref())?;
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
