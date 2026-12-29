//! Gives Hub what is on the screen, to be recorded: the protocol `ext-image-copy-capture`, which only
//! Hub finds here (ADR-0091).
//!
//! What was drawn for the desktop is drawn once more, into memory of the graphics card, and read from
//! there while the desktop shows it. So a program never waits for that. Encoding is up to Hub: where
//! that fails, nothing here does.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Result, anyhow};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::RenderElement;
use smithay::backend::renderer::gles::{GlesMapping, GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, ExportMem, Offscreen};
use smithay::reexports::wayland_protocols::ext::image_capture_source::v1::server::{
    ext_image_capture_source_v1::{self, ExtImageCaptureSourceV1},
    ext_output_image_capture_source_manager_v1::{self, ExtOutputImageCaptureSourceManagerV1},
};
use smithay::reexports::wayland_protocols::ext::image_copy_capture::v1::server::{
    ext_image_copy_capture_cursor_session_v1::{self, ExtImageCopyCaptureCursorSessionV1},
    ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1, FailureReason},
    ext_image_copy_capture_manager_v1::{self, ExtImageCopyCaptureManagerV1},
    ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_output::Transform;
use smithay::reexports::wayland_server::protocol::wl_shm::Format;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use smithay::utils::{Physical, Rectangle, Size};
use smithay::wayland::shm::with_buffer_contents_mut;

use hub_pipe::compositor::Layer;

use crate::glow;
use crate::screen::{Screen, layer_of};

/// How a pixel is there: red, green, blue and a byte that means nothing.
const FORMAT: Format = Format::Xbgr8888;
const PIXEL: usize = 4;

/// What is being captured.
#[derive(Default)]
pub struct Captures {
    sessions: Vec<ExtImageCopyCaptureSessionV1>,
    /// The frames that are to have what was drawn last, or is drawn next.
    waiting: Vec<ExtImageCopyCaptureFrameV1>,
    /// What it is drawn into, which is as large as the screen.
    room: Option<(Size<i32, Physical>, GlesTexture)>,
    taken: Option<Taken>,
}

/// What was drawn, on its way out of the graphics card. It is there until somebody asks for it or
/// more is drawn: whoever records asks for the next frame once they have one, and that is drawn
/// by then.
struct Taken {
    pixels: GlesMapping,
    size: Size<i32, Physical>,
    /// When it showed, by the monotonic clock. Not known before the desktop says so.
    time: Option<Duration>,
}

/// What a frame knows.
pub struct Frame {
    session: ExtImageCopyCaptureSessionV1,
    /// Where it goes.
    buffer: Mutex<Option<WlBuffer>>,
}

/// What a session knows.
#[derive(Default)]
pub struct Session {
    /// Whether it had a frame. Only the first one does not wait until something changes.
    has_begun: AtomicBool,
}

impl Captures {
    /// Has them offered on `display`.
    pub fn offer(display: &DisplayHandle) {
        display.create_global::<Screen, ExtOutputImageCaptureSourceManagerV1, ()>(1, ());
        display.create_global::<Screen, ExtImageCopyCaptureManagerV1, ()>(1, ());
    }

    /// Whether somebody wants to have what is drawn.
    pub fn is_wanted(&self) -> bool {
        let has_begun = |session: &ExtImageCopyCaptureSessionV1| {
            let session = session.data::<Session>();
            session.is_some_and(|it| it.has_begun.load(Ordering::Relaxed))
        };
        self.sessions.iter().any(has_begun)
    }

    /// Takes in these `elements`, which are what a screen of this `size` shows.
    pub fn take<E: RenderElement<GlesRenderer>>(
        &mut self,
        renderer: &mut GlesRenderer,
        size: Size<i32, Physical>,
        elements: &[E],
    ) {
        match self.read(renderer, size, elements) {
            Ok(pixels) => {
                self.taken = Some(Taken {
                    pixels,
                    size,
                    time: None,
                });
            }
            Err(error) => {
                tracing::warn!("the screen cannot be captured: {error:#}");
                fail(&std::mem::take(&mut self.waiting), FailureReason::Unknown);
            }
        }
    }

    fn read<E: RenderElement<GlesRenderer>>(
        &mut self,
        renderer: &mut GlesRenderer,
        size: Size<i32, Physical>,
        elements: &[E],
    ) -> Result<GlesMapping> {
        if self.room.as_ref().is_none_or(|(room, _)| *room != size) {
            let room = Offscreen::<GlesTexture>::create_buffer(
                renderer,
                Fourcc::Abgr8888,
                (size.w, size.h).into(),
            );
            let room = room.map_err(|error| anyhow!("there is no room for it: {error}"))?;
            self.room = Some((size, room));
        }
        let (_, room) = self.room.as_mut().ok_or_else(|| anyhow!("no room"))?;
        glow::draw(renderer, room, (size.w, size.h), elements)?;
        let target = renderer.bind(room)?;
        let whole = Rectangle::from_size((size.w, size.h).into());
        // This only has the card begin with it.
        Ok(renderer.copy_framebuffer(&target, whole, Fourcc::Abgr8888)?)
    }

    /// Takes in that what was taken shows since this `time` of the monotonic clock.
    pub fn showed(&mut self, renderer: &mut GlesRenderer, time: Duration) {
        if let Some(taken) = &mut self.taken {
            taken.time.get_or_insert(time);
        }
        self.hand_out(renderer);
    }

    /// Hands out what was taken, if that showed and somebody waits for it.
    fn hand_out(&mut self, renderer: &mut GlesRenderer) {
        let has_shown = |taken: &mut Taken| taken.time.is_some();
        if self.waiting.is_empty() {
            return;
        }
        let Some(Taken { pixels, size, time }) = self.taken.take_if(has_shown) else {
            return;
        };
        let time = time.unwrap_or_default();
        let frames = std::mem::take(&mut self.waiting);
        let pixels = match renderer.map_texture(&pixels) {
            Ok(pixels) => pixels,
            Err(error) => {
                tracing::warn!(%error, "the screen cannot be captured");
                return fail(&frames, FailureReason::Unknown);
            }
        };
        for frame in frames.iter().filter(|frame| frame.is_alive()) {
            let buffer = frame
                .data::<Frame>()
                .and_then(|it| it.buffer.lock().ok()?.take());
            if !buffer.is_some_and(|buffer| write(&buffer, size, pixels)) {
                frame.failed(FailureReason::BufferConstraints);
                continue;
            }
            let seconds = time.as_secs();
            frame.transform(Transform::Normal);
            frame.damage(0, 0, size.w, size.h);
            frame.presentation_time((seconds >> 32) as u32, seconds as u32, time.subsec_nanos());
            frame.ready();
        }
    }

    /// Says to all that the screen has this `size` now.
    pub fn resize(&mut self, size: Size<i32, Physical>) {
        self.taken = None;
        for session in &self.sessions {
            describe(session, size);
        }
        fail(
            &std::mem::take(&mut self.waiting),
            FailureReason::BufferConstraints,
        );
    }
}

fn fail(frames: &[ExtImageCopyCaptureFrameV1], reason: FailureReason) {
    for frame in frames.iter().filter(|frame| frame.is_alive()) {
        frame.failed(reason);
    }
}

/// Says to a `session` what buffers have to be like.
fn describe(session: &ExtImageCopyCaptureSessionV1, size: Size<i32, Physical>) {
    session.buffer_size(size.w.unsigned_abs(), size.h.unsigned_abs());
    session.shm_format(FORMAT);
    session.done();
}

/// Writes `pixels` of a screen of this `size` into `buffer`. Returns whether that is as it has to be.
fn write(buffer: &WlBuffer, size: Size<i32, Physical>, pixels: &[u8]) -> bool {
    let row = size.w.unsigned_abs() as usize * PIXEL;
    let written = with_buffer_contents_mut(buffer, |memory, length, data| {
        let is_right = data.format == FORMAT && (data.width, data.height) == (size.w, size.h);
        let (Ok(start), Ok(stride)) = (usize::try_from(data.offset), usize::try_from(data.stride))
        else {
            return false;
        };
        let rows = size.h.unsigned_abs() as usize;
        let needed = start + stride * rows.saturating_sub(1) + row;
        if !is_right || stride < row || length < needed || pixels.len() < row * rows {
            return false;
        }
        for (index, from) in pixels.chunks_exact(row).take(rows).enumerate() {
            // SAFETY: `needed` bytes are there from `memory` on, and this row ends within them. No
            // reference is made to memory that Hub can write to.
            #[allow(unsafe_code, reason = "the memory is shared with Hub")]
            unsafe {
                let to = memory.add(start + index * stride);
                std::ptr::copy_nonoverlapping(from.as_ptr(), to, row);
            }
        }
        true
    });
    written.unwrap_or(false)
}

impl GlobalDispatch<ExtOutputImageCaptureSourceManagerV1, ()> for Screen {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        manager: New<ExtOutputImageCaptureSourceManagerV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(manager, ());
    }

    /// Whether it is Hub: what is played is not to see the screen.
    fn can_view(client: Client, (): &()) -> bool {
        layer_of(&client) == Layer::Hub
    }
}

impl GlobalDispatch<ExtImageCopyCaptureManagerV1, ()> for Screen {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        manager: New<ExtImageCopyCaptureManagerV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(manager, ());
    }

    fn can_view(client: Client, (): &()) -> bool {
        layer_of(&client) == Layer::Hub
    }
}

impl Dispatch<ExtOutputImageCaptureSourceManagerV1, ()> for Screen {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ExtOutputImageCaptureSourceManagerV1,
        request: ext_output_image_capture_source_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        // There is only one screen.
        if let ext_output_image_capture_source_manager_v1::Request::CreateSource {
            source, ..
        } = request
        {
            init.init(source, ());
        }
    }
}

impl Dispatch<ExtImageCaptureSourceV1, ()> for Screen {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ExtImageCaptureSourceV1,
        _: ext_image_capture_source_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<ExtImageCopyCaptureManagerV1, ()> for Screen {
    fn request(
        screen: &mut Self,
        _: &Client,
        _: &ExtImageCopyCaptureManagerV1,
        request: ext_image_copy_capture_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            ext_image_copy_capture_manager_v1::Request::CreateSession { session, .. } => {
                let session = init.init(session, Session::default());
                describe(&session, screen.backend.window_size());
                screen.captures.sessions.push(session);
            }
            // The pointer is in the picture where it is drawn here.
            ext_image_copy_capture_manager_v1::Request::CreatePointerCursorSession {
                session,
                ..
            } => {
                init.init(session, ());
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureCursorSessionV1, ()> for Screen {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ExtImageCopyCaptureCursorSessionV1,
        request: ext_image_copy_capture_cursor_session_v1::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let ext_image_copy_capture_cursor_session_v1::Request::GetCaptureSession { session } =
            request
        {
            init.init(session, Session::default()).stopped();
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, Session> for Screen {
    fn request(
        _: &mut Self,
        _: &Client,
        session: &ExtImageCopyCaptureSessionV1,
        request: ext_image_copy_capture_session_v1::Request,
        _: &Session,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let ext_image_copy_capture_session_v1::Request::CreateFrame { frame } = request {
            let data = Frame {
                session: session.clone(),
                buffer: Mutex::default(),
            };
            init.init(frame, data);
        }
    }

    fn destroyed(
        screen: &mut Self,
        _: ClientId,
        session: &ExtImageCopyCaptureSessionV1,
        _: &Session,
    ) {
        screen.captures.sessions.retain(|other| other != session);
        if screen.captures.sessions.is_empty() {
            screen.captures.room = None;
            screen.captures.taken = None;
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, Frame> for Screen {
    fn request(
        screen: &mut Self,
        _: &Client,
        frame: &ExtImageCopyCaptureFrameV1,
        request: ext_image_copy_capture_frame_v1::Request,
        data: &Frame,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            ext_image_copy_capture_frame_v1::Request::AttachBuffer { buffer } => {
                if let Ok(mut own) = data.buffer.lock() {
                    own.replace(buffer);
                }
            }
            ext_image_copy_capture_frame_v1::Request::Capture => {
                let has_buffer = data.buffer.lock().is_ok_and(|buffer| buffer.is_some());
                if !has_buffer {
                    frame.post_error(
                        ext_image_copy_capture_frame_v1::Error::NoBuffer,
                        "there is no buffer",
                    );
                    return;
                }
                screen.captures.waiting.push(frame.clone());
                let session = data.session.data::<Session>();
                if session.is_some_and(|it| !it.has_begun.swap(true, Ordering::Relaxed)) {
                    screen.is_due = true;
                }
                screen.captures.hand_out(screen.backend.renderer());
            }
            // All of a buffer is written each time.
            _ => {}
        }
    }

    fn destroyed(screen: &mut Self, _: ClientId, frame: &ExtImageCopyCaptureFrameV1, _: &Frame) {
        screen.captures.waiting.retain(|other| other != frame);
    }
}
