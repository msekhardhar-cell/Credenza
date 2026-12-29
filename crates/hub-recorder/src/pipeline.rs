//! What GStreamer does: from the screen to a file.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::AppSrc;

use crate::RecordError;
use crate::encoder::Encoder;
use crate::file;
use crate::screen::{Screen, Size};

/// How long the screen has to show something.
const SOON: Duration = Duration::from_secs(5);
/// How long what is left of a video or a picture takes at most.
const LAST_WORDS: gst::ClockTime = gst::ClockTime::from_seconds(5);

/// How often a screen on which nothing moves gives the frame again that it had.
const AGAIN_AFTER: Duration = Duration::from_secs(1);
/// How often whoever waits for a frame looks whether it is still wanted.
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// How many frames wait at most for a graphics card that is busy. Then the oldest is left out.
const WAITING: u64 = 6;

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
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

/// Begins with the pipeline `described`, which has a `screen` and a `file`. What else is to be
/// set is up to `set`. Returns where the frames go.
fn begin(
    described: &str,
    size: Size,
    file: &Path,
    set: impl FnOnce(&gst::Pipeline),
) -> Result<(Running, AppSrc), RecordError> {
    let failed = |why: &str| RecordError::Failed(why.into());
    let pipeline = gst::parse::launch(described)?.downcast::<gst::Pipeline>();
    let pipeline = pipeline.map_err(|_| failed("this is no pipeline"))?;
    let source = pipeline.by_name("screen");
    let source = source.and_then(|source| source.downcast::<AppSrc>().ok());
    let (Some(source), Some(sink), Some(bus)) = (source, pipeline.by_name("file"), pipeline.bus())
    else {
        return Err(failed("the pipeline lacks an end"));
    };
    source.set_caps(Some(&caps(size)));
    source.set_format(gst::Format::Time);
    sink.set_property("location", file);
    // The one that says when frames showed.
    pipeline.use_clock(Some(&gst::SystemClock::obtain()));
    set(&pipeline);
    let running = Running { pipeline, bus };
    if running.pipeline.set_state(gst::State::Playing).is_err() {
        let error = running.bus.pop_filtered(&[gst::MessageType::Error]);
        return Err(error.map_or_else(|| failed("the pipeline does not start"), |why| said(&why)));
    }
    Ok((running, source))
}

/// What frames of this `size` are for GStreamer. When they come is up to the screen.
fn caps((width, height): Size) -> gst::Caps {
    gst::Caps::builder("video/x-raw")
        .field("format", "RGBx")
        .field("width", width.cast_signed())
        .field("height", height.cast_signed())
        .field("framerate", gst::Fraction::new(0, 1))
        .field("pixel-aspect-ratio", gst::Fraction::new(1, 1))
        .build()
}

/// Gives the frames of a screen to a pipeline, on a thread of its own, for as long as it is here.
struct Feeding {
    is_over: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Feeding {
    fn begin(screen: Screen, source: AppSrc) -> std::io::Result<Self> {
        let is_over = Arc::new(AtomicBool::new(false));
        let until = is_over.clone();
        let thread = std::thread::Builder::new().name("frames".into());
        let thread = thread.spawn(move || {
            if let Err(error) = feed(screen, &source, &until) {
                // Whoever follows the pipeline ends the video there.
                gst::element_error!(source, gst::ResourceError::Read, ("{error}"));
            }
        })?;
        Ok(Self {
            is_over,
            thread: Some(thread),
        })
    }
}

impl Drop for Feeding {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn feed(mut screen: Screen, source: &AppSrc, is_over: &AtomicBool) -> Result<(), RecordError> {
    let mut size = screen.size();
    // The last frame, and when it was given.
    let mut last: Option<gst::Buffer> = None;
    let mut given: Option<gst::ClockTime> = None;
    let mut count = 0_u64;
    while !is_over.load(Ordering::Relaxed) {
        let frame = screen.next(LOOK_EVERY)?;
        // Unknown until the pipeline runs. What came before is given then.
        let base = source.base_time();
        let place = |time: gst::ClockTime| Some(time.saturating_sub(base?));
        let now = source.current_clock_time().and_then(place);
        let (buffer, at) = match frame {
            Some(frame) => {
                if frame.size != size {
                    size = frame.size;
                    source.set_caps(Some(&caps(size)));
                }
                let time = gst::ClockTime::try_from(frame.time).ok().and_then(place);
                (gst::Buffer::from_mut_slice(frame.pixels), time)
            }
            None => {
                let is_due = match (given, now) {
                    (Some(given), Some(now)) => now.saturating_sub(given) >= again_after(),
                    (None, Some(_)) => true,
                    (_, None) => false,
                };
                match last.clone().filter(|_| is_due) {
                    Some(last) => (last, now),
                    None => continue,
                }
            }
        };
        last = Some(buffer.clone());
        let Some(at) = at else { continue };
        // Time only goes on.
        if given.is_some_and(|given| at <= given) {
            continue;
        }
        let mut buffer = buffer;
        buffer.make_mut().set_pts(at);
        given = Some(at);
        count += 1;
        if let Err(error) = source.push_buffer(buffer) {
            tracing::debug!(%error, "nobody takes the frames any more");
            break;
        }
    }
    tracing::info!(count, length = ?given, "frames of the screen");
    Ok(())
}

fn again_after() -> gst::ClockTime {
    gst::ClockTime::from_mseconds(AGAIN_AFTER.as_millis() as u64)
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

/// Writes what is on the `screen` now into `to`, no larger than it is or `width` wide.
pub(crate) fn picture(
    mut screen: Screen,
    to: &Path,
    width: Option<u32>,
) -> Result<(), RecordError> {
    let nothing = || RecordError::Failed("the screen shows nothing".into());
    let frame = screen.next(SOON)?.ok_or_else(nothing)?;
    let unfinished = file::unfinished(to);
    let scaled = width.map_or(String::new(), |width| {
        format!("videoscale ! video/x-raw,width={width},pixel-aspect-ratio=1/1 ! ")
    });
    let described = format!(
        "appsrc name=screen ! {scaled}videoconvert ! video/x-raw,format=RGB \
         ! pngenc snapshot=true compression-level=3 ! filesink name=file"
    );
    let taken = begin(&described, frame.size, &unfinished, |_| ()).and_then(|(running, source)| {
        let mut buffer = gst::Buffer::from_mut_slice(frame.pixels);
        if let Some(buffer) = buffer.get_mut() {
            buffer.set_pts(gst::ClockTime::ZERO);
        }
        let pushed = source.push_buffer(buffer);
        pushed.map_err(|error| RecordError::Failed(error.to_string()))?;
        let _ = source.end_of_stream();
        running.end(LAST_WORDS)
    });
    match taken {
        Ok(()) => finish(to),
        Err(error) => {
            let _ = std::fs::remove_file(&unfinished);
            Err(error)
        }
    }
}

fn finish(file: &Path) -> Result<(), RecordError> {
    file::finish(file).map_err(|error| RecordError::Failed(error.to_string()))
}

/// A video that is being made.
pub(crate) struct Recording {
    /// Ends before the pipeline.
    feeding: Feeding,
    running: Running,
    pub(crate) to: PathBuf,
}

impl Recording {
    /// Begins a video in the file `to`, with what is heard on `speaker`. `open` opens the screen, for each way there
    /// is to do it.
    pub(crate) fn begin(
        open: impl Fn() -> Result<Screen, RecordError>,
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
            let screen = open()?;
            let size = screen.size();
            // Encoders take even sizes only. A window that gets another size is made to fit.
            let (width, height) = (size.0 & !1, size.1 & !1);
            let described = format!(
                "appsrc name=screen is-live=true max-buffers={WAITING} max-bytes=0 \
                 leaky-type=downstream ! videoscale ! video/x-raw,width={width},height={height} \
                 ! {converted} ! {encoder} ! h264parse ! queue ! mux. \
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
            let begun = begin(&described, size, &unfinished, set).and_then(|(running, source)| {
                let feeding = Feeding::begin(screen, source)?;
                Ok((feeding, running))
            });
            match begun {
                Ok((feeding, running)) => {
                    return Ok(Self {
                        feeding,
                        running,
                        to,
                    });
                }
                Err(error) => last = error,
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
        drop(self.feeding);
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
