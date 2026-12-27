//! What GStreamer does: from the screen to a file.

use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

use gstreamer as gst;
use gstreamer::prelude::*;

use crate::RecordError;
use crate::encoder::Encoder;
use crate::file;
use crate::portal::Screen;

/// How long a picture takes at most, and a pipeline to begin.
const SOON: gst::ClockTime = gst::ClockTime::from_seconds(5);
/// How long what is left of a video takes at most.
const LAST_WORDS: gst::ClockTime = gst::ClockTime::from_seconds(5);

/// Every frame, however soon it comes after the last, with square pixels. GNOME offers no more frames than the
/// screen shows, and leaves out each that is a moment early: 47 a second of 60. It also says nothing of the pixels, which are
/// taken for very high ones then.
const EVERY_FRAME: &str =
    "capsfilter caps=\"video/x-raw(ANY),max-framerate=0/1,pixel-aspect-ratio=1/1\"";

/// Another color format, made by the graphics card, and by the processor where that fails. The
/// frames only leave the card once they are smaller.
fn converted(format: &str) -> [String; 2] {
    [
        format!(
            "glupload ! glcolorconvert ! video/x-raw(memory:GLMemory),format={format} \
             ! gldownload ! video/x-raw,format={format}"
        ),
        format!("videoconvert n-threads=4 ! video/x-raw,format={format}"),
    ]
}

impl From<gst::glib::Error> for RecordError {
    fn from(error: gst::glib::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

/// A pipeline that is ended together with this.
struct Running {
    pipeline: gst::Pipeline,
    bus: gst::Bus,
    /// Is closed after the pipeline.
    _screen: Screen,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

/// Begins with the pipeline `described`, which has a `screen` and a `file`. What else is to be
/// set is up to `set`.
fn begin(
    described: &str,
    screen: Screen,
    file: &Path,
    set: impl FnOnce(&gst::Pipeline),
) -> Result<Running, (Screen, RecordError)> {
    let pipeline = match gst::parse::launch(described) {
        Ok(pipeline) => pipeline.downcast::<gst::Pipeline>(),
        Err(error) => return Err((screen, error.into())),
    };
    let failed = |why: &str| RecordError::Failed(why.into());
    let Ok(pipeline) = pipeline else {
        return Err((screen, failed("this is no pipeline")));
    };
    let (Some(source), Some(sink), Some(bus)) = (
        pipeline.by_name("screen"),
        pipeline.by_name("file"),
        pipeline.bus(),
    ) else {
        return Err((screen, failed("the pipeline lacks an end")));
    };
    source.set_property("fd", screen.pipewire.as_raw_fd());
    source.set_property("path", screen.node.to_string());
    sink.set_property("location", file);
    set(&pipeline);
    let started = pipeline.set_state(gst::State::Playing);
    let error = started.err().map(|_| {
        let error = bus.pop_filtered(&[gst::MessageType::Error]);
        error.map_or_else(|| failed("the pipeline does not start"), |why| said(&why))
    });
    match error {
        Some(error) => {
            let _ = pipeline.set_state(gst::State::Null);
            Err((screen, error))
        }
        None => Ok(Running {
            pipeline,
            bus,
            _screen: screen,
        }),
    }
}

/// What a message about an error says.
fn said(message: &gst::Message) -> RecordError {
    let gst::MessageView::Error(error) = message.view() else {
        return RecordError::Failed("the pipeline ended".into());
    };
    tracing::debug!(debug = ?error.debug(), "GStreamer failed");
    RecordError::Failed(error.error().to_string())
}

impl Running {
    /// Waits for the end, for so long at most.
    fn end(&self, within: gst::ClockTime) -> Result<(), RecordError> {
        let ends = [gst::MessageType::Eos, gst::MessageType::Error];
        match self.bus.timed_pop_filtered(within, &ends) {
            Some(end) if end.type_() == gst::MessageType::Eos => Ok(()),
            Some(error) => Err(said(&error)),
            None => Err(RecordError::Failed("the screen shows nothing".into())),
        }
    }
}

/// Writes the first frame of a screen into `to`, no larger than it is or `width` wide. `open` opens the screen, for each way there is
/// to do it.
pub(crate) fn picture(
    mut open: impl FnMut() -> Result<Screen, RecordError>,
    to: &Path,
    width: Option<u32>,
) -> Result<(), RecordError> {
    let unfinished = file::unfinished(to);
    let scaled = width.map_or(String::new(), |width| {
        format!("! videoscale ! video/x-raw,width={width},pixel-aspect-ratio=1/1 ")
    });
    let mut last = RecordError::NoEncoder;
    for converted in converted("RGBA") {
        let described = format!(
            "pipewiresrc name=screen num-buffers=1 ! {EVERY_FRAME} ! {converted} \
             {scaled}! videoconvert ! video/x-raw,format=RGB ! pngenc snapshot=true compression-level=3 ! filesink name=file"
        );
        let begun = begin(&described, open()?, &unfinished, |_| ());
        let taken = begun.map_err(|(_, error)| error);
        match taken.and_then(|running| running.end(SOON)) {
            Ok(()) => return finish(to),
            Err(error) => last = error,
        }
        tracing::warn!(error = %last, "no picture that way");
    }
    let _ = std::fs::remove_file(&unfinished);
    Err(last)
}

fn finish(file: &Path) -> Result<(), RecordError> {
    file::finish(file).map_err(|error| RecordError::Failed(error.to_string()))
}

/// A video that is being made.
pub(crate) struct Recording {
    running: Running,
    pub(crate) to: PathBuf,
}

impl Recording {
    /// Begins a video in the file `to`, with what is heard on `speaker`.
    pub(crate) fn begin(
        mut screen: Screen,
        encoder: &Encoder,
        to: PathBuf,
        speaker: Option<&str>,
    ) -> Result<Self, RecordError> {
        let unfinished = file::unfinished(&to);
        // One that was chosen may not be connected now, and then all is played on the usual one.
        let chosen = speaker.map(|speaker| format!("{speaker}.monitor"));
        let sounds = chosen.into_iter().chain(["@DEFAULT_MONITOR@".into()]);
        let mut last = RecordError::NoEncoder;
        for (sound, converted) in sounds.flat_map(|sound| {
            let ways = converted("NV12").into_iter();
            ways.map(move |converted| (sound.clone(), converted))
        }) {
            // A screen on which nothing moves gives a frame a second.
            let described = format!(
                "pipewiresrc name=screen do-timestamp=true keepalive-time=1000 ! {EVERY_FRAME} \
                 ! queue ! {converted} ! {encoder} ! h264parse ! queue ! mux. \
                 pulsesrc name=sound client-name=\"Credenza\" ! audioconvert \
                 ! audioresample ! audio/x-raw,rate=48000,channels=2 ! opusenc bitrate=160000 \
                 ! queue ! mux. \
                 matroskamux name=mux ! filesink name=file"
            );
            let set = |pipeline: &gst::Pipeline| {
                if let Some(source) = pipeline.by_name("sound") {
                    source.set_property("device", &sound);
                }
            };
            match begin(&described, screen, &unfinished, set) {
                Ok(running) => return Ok(Self { running, to }),
                Err((back, error)) => (screen, last) = (back, error),
            }
            tracing::warn!(sound, error = %last, "no video that way");
        }
        let _ = std::fs::remove_file(&unfinished);
        Err(last)
    }

    /// Why it cannot go on, if so: the user can take the screen away again, and a disk be full.
    pub(crate) fn problem(&self) -> Option<RecordError> {
        let ends = [gst::MessageType::Eos, gst::MessageType::Error];
        self.running.bus.pop_filtered(&ends).map(|end| said(&end))
    }

    /// Ends it, and returns the file it is in.
    pub(crate) fn end(self) -> Result<PathBuf, RecordError> {
        self.running.pipeline.send_event(gst::event::Eos::new());
        // What is there can be played, even if the end of it was not written.
        if let Err(error) = self.running.end(LAST_WORDS) {
            tracing::warn!(%error, "a video was not ended properly");
        }
        drop(self.running);
        let unfinished = file::unfinished(&self.to);
        if std::fs::metadata(&unfinished).is_ok_and(|file| file.len() == 0) {
            let _ = std::fs::remove_file(&unfinished);
            return Err(RecordError::Failed("the screen showed nothing".into()));
        }
        finish(&self.to)?;
        Ok(self.to)
    }
}
