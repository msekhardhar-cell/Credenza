//! What is on the screen, frame by frame, from a compositor that offers `ext-image-copy-capture`
//! to Hub: the `hub-compositor` (ADR-0091).

use std::fs::File;
use std::io;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, WEnum, delegate_noop,
};
use wayland_protocols::ext::image_capture_source::v1::client::ext_image_capture_source_v1::ExtImageCaptureSourceV1;
use wayland_protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::{
    self, ExtImageCopyCaptureFrameV1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::{
    ExtImageCopyCaptureManagerV1, Options,
};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::{
    self, ExtImageCopyCaptureSessionV1,
};

use crate::RecordError;

/// Red, green, blue and a byte that means nothing. GStreamer calls it `RGBx`.
const FORMAT: Format = Format::Xbgr8888;
const PIXEL: u32 = 4;
/// How many frames are on their way at once: while one is read, the next is written.
const BUFFERS: usize = 2;
/// How long the compositor has to answer.
const ANSWERS_WITHIN: Duration = Duration::from_secs(3);

/// How wide and high something is, in pixels.
pub(crate) type Size = (u32, u32);

/// One frame.
pub(crate) struct Frame {
    pub(crate) size: Size,
    pub(crate) pixels: Vec<u8>,
    /// When it showed, by the monotonic clock.
    pub(crate) time: Duration,
}

/// The screen, for as long as this is here.
pub(crate) struct Screen {
    queue: EventQueue<State>,
    state: State,
}

/// Memory that a frame goes into.
struct Room {
    file: File,
    buffer: WlBuffer,
    size: Size,
}

struct State {
    connection: Connection,
    queue: QueueHandle<Self>,
    shm: WlShm,
    session: ExtImageCopyCaptureSessionV1,
    /// How large frames are now, and whether they have our format.
    size: Size,
    is_known: bool,
    is_over: bool,
    /// Where nothing is on its way to.
    free: Vec<Room>,
    /// What is on its way, the first one first.
    asked: Vec<(ExtImageCopyCaptureFrameV1, Room)>,
    /// When the frame showed that is being described.
    time: Duration,
    /// What came, and was not read yet.
    came: Vec<(Room, Duration)>,
}

impl From<wayland_client::DispatchError> for RecordError {
    fn from(error: wayland_client::DispatchError) -> Self {
        Self::NoScreen(error.to_string())
    }
}

impl From<io::Error> for RecordError {
    fn from(error: io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

/// What it is called that the compositor lacks.
fn lacks(what: impl std::fmt::Display) -> RecordError {
    RecordError::NoScreen(what.to_string())
}

impl Screen {
    /// Opens the screen of the compositor that listens at `path`.
    pub(crate) fn open(path: &Path) -> Result<Self, RecordError> {
        let stream = UnixStream::connect(path).map_err(lacks)?;
        let connection = Connection::from_socket(stream).map_err(lacks)?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection).map_err(lacks)?;
        let handle = queue.handle();
        let shm: WlShm = globals.bind(&handle, 1..=1, ()).map_err(lacks)?;
        let output: WlOutput = globals.bind(&handle, 1..=1, ()).map_err(lacks)?;
        let sources: ExtOutputImageCaptureSourceManagerV1 =
            globals.bind(&handle, 1..=1, ()).map_err(lacks)?;
        let captures: ExtImageCopyCaptureManagerV1 =
            globals.bind(&handle, 1..=1, ()).map_err(lacks)?;
        let source = sources.create_source(&output, &handle, ());
        let session = captures.create_session(&source, Options::PaintCursors, &handle, ());
        let mut state = State {
            connection,
            queue: handle,
            shm,
            session,
            size: (0, 0),
            is_known: false,
            is_over: false,
            free: Vec::new(),
            asked: Vec::new(),
            time: Duration::ZERO,
            came: Vec::new(),
        };
        let until = Instant::now() + ANSWERS_WITHIN;
        while !state.is_known {
            if state.is_over || !wait(&mut queue, &mut state, until)? {
                return Err(lacks("it does not say how large the screen is"));
            }
        }
        Ok(Self { queue, state })
    }

    /// How large it is now.
    pub(crate) fn size(&self) -> Size {
        self.state.size
    }

    /// Waits for the next frame. `None` if there is none within that time, as nothing changed.
    pub(crate) fn next(&mut self, within: Duration) -> Result<Option<Frame>, RecordError> {
        let until = Instant::now() + within;
        loop {
            self.state.ask()?;
            if !self.state.came.is_empty() {
                let (room, time) = self.state.came.remove(0);
                // Asked for before this one is read, so that none is missed.
                self.state.ask()?;
                self.state.connection.flush().map_err(lacks)?;
                let (width, height) = room.size;
                let mut pixels = vec![0; length(room.size)];
                room.file.read_exact_at(&mut pixels, 0)?;
                let size = (width, height);
                self.state.free.push(room);
                return Ok(Some(Frame { size, pixels, time }));
            }
            if self.state.is_over {
                return Err(lacks("the screen is gone"));
            }
            if !wait(&mut self.queue, &mut self.state, until)? {
                return Ok(None);
            }
        }
    }
}

/// Takes in what the compositor says, waiting for that `until` then. Returns whether there was
/// anything.
fn wait(
    queue: &mut EventQueue<State>,
    state: &mut State,
    until: Instant,
) -> Result<bool, RecordError> {
    if queue.dispatch_pending(state)? > 0 {
        return Ok(true);
    }
    queue.flush().map_err(lacks)?;
    let Some(guard) = queue.prepare_read() else {
        return Ok(true);
    };
    let left = until.saturating_duration_since(Instant::now());
    let left = Timespec::try_from(left).map_err(|_| lacks("no such time"))?;
    let fd = guard.connection_fd();
    let mut polled = [PollFd::new(&fd, PollFlags::IN | PollFlags::ERR)];
    let ready = match poll(&mut polled, Some(&left)) {
        Err(rustix::io::Errno::INTR) => return Ok(true),
        ready => ready.map_err(io::Error::from)?,
    };
    if ready == 0 {
        return Ok(false);
    }
    guard.read().map_err(lacks)?;
    queue.dispatch_pending(state)?;
    Ok(true)
}

/// How many bytes a frame of this `size` has.
fn length((width, height): Size) -> usize {
    (width * height * PIXEL) as usize
}

impl State {
    /// Asks for a frame, unless one is on its way or there is no room for it. There can only be
    /// one at a time in a session.
    fn ask(&mut self) -> Result<(), RecordError> {
        if !self.asked.is_empty() || !self.is_known {
            return Ok(());
        }
        let size = self.size;
        self.free.retain(|room| room.size == size);
        if self.free.is_empty() {
            if self.came.len() >= BUFFERS {
                return Ok(());
            }
            let room = self.room(size)?;
            self.free.push(room);
        }
        let Some(room) = self.free.pop() else {
            return Ok(());
        };
        let frame = self.session.create_frame(&self.queue, ());
        frame.attach_buffer(&room.buffer);
        let (width, height) = (size.0.cast_signed(), size.1.cast_signed());
        frame.damage_buffer(0, 0, width, height);
        frame.capture();
        self.asked.push((frame, room));
        Ok(())
    }

    fn room(&self, size: Size) -> Result<Room, RecordError> {
        let file = memfd_create("credenza-frame", MemfdFlags::CLOEXEC).map_err(io::Error::from)?;
        let file = File::from(file);
        file.set_len(length(size) as u64)?;
        let (width, height) = (size.0.cast_signed(), size.1.cast_signed());
        let stride = (size.0 * PIXEL).cast_signed();
        let pool = self
            .shm
            .create_pool(file.as_fd(), stride * height, &self.queue, ());
        let buffer = pool.create_buffer(0, width, height, stride, FORMAT, &self.queue, ());
        pool.destroy();
        Ok(Room { file, buffer, size })
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_session_v1::Event;
        match event {
            Event::BufferSize { width, height } => {
                state.is_known = false;
                state.size = (width, height);
            }
            Event::Done => state.is_known = true,
            Event::Stopped => state.is_over = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for State {
    fn event(
        state: &mut Self,
        frame: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_frame_v1::Event;
        let has_come = match event {
            Event::PresentationTime {
                tv_sec_hi,
                tv_sec_lo,
                tv_nsec,
            } => {
                let seconds = u64::from(tv_sec_hi) << 32 | u64::from(tv_sec_lo);
                state.time = Duration::new(seconds, tv_nsec);
                return;
            }
            Event::Ready => true,
            // Mostly as the size is another one now, which was said before.
            Event::Failed { reason } => {
                if reason == WEnum::Value(ext_image_copy_capture_frame_v1::FailureReason::Stopped) {
                    state.is_over = true;
                }
                false
            }
            _ => return,
        };
        if let Some(index) = state.asked.iter().position(|(asked, _)| asked == frame) {
            let (frame, room) = state.asked.remove(index);
            frame.destroy();
            match has_come {
                true => state.came.push((room, state.time)),
                false => state.free.push(room),
            }
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlOutput);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: WlShmPool);
delegate_noop!(State: ExtImageCaptureSourceV1);
delegate_noop!(State: ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(State: ExtImageCopyCaptureManagerV1);
