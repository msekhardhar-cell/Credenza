//! The screen itself, where there is no desktop (ADR-0092): the kernel shows what is drawn into its
//! memory, and libinput says what is done with the keyboard and the mouse. Who sits at the machine
//! may have both, which logind sees to; it takes them away while another console is on.

use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use calloop::LoopHandle;
use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::drm::{DrmDevice, DrmDeviceFd, DrmEvent, GbmBufferedSurface};
use smithay::backend::egl::{EGLContext, EGLDisplay};
use smithay::backend::input::InputEvent;
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::renderer::Bind;
use smithay::backend::renderer::damage::{Error as DamageError, OutputDamageTracker};
use smithay::backend::renderer::element::{RenderElement, RenderElementStates};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::session::libseat::LibSeatSession;
use smithay::backend::session::{Event as SessionEvent, Session};
use smithay::backend::udev::{UdevBackend, UdevEvent, all_gpus, primary_gpu};
use smithay::output::Mode as OutputMode;
use smithay::reexports::drm::control::connector::{self, Interface};
use smithay::reexports::drm::control::{Device, Mode, ModeTypeFlags, crtc};
use smithay::reexports::input::event::{DeviceEvent, EventTrait};
use smithay::reexports::input::{
    AccelProfile, Device as InputDevice, Event as InputEventOf, Libinput,
};
use smithay::reexports::rustix::fs::OFlags;
use smithay::utils::{DeviceFd, Physical, Size};

use crate::backend::{Backend, MouseStyle, Shown};
use crate::screen::Screen;

/// How large the screen is taken to be while there is none.
const USUAL_SIZE: (i32, i32) = (1280, 720);
/// How long a frame shows while nobody says when the next one is wanted.
const USUAL_TIME: Duration = Duration::from_micros(16_667);
/// How the colors of a pixel are written, the best first. Every screen has one of these.
const COLORS: [Fourcc; 2] = [Fourcc::Xrgb8888, Fourcc::Argb8888];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

type Surface = GbmBufferedSurface<GbmAllocator<DrmDeviceFd>, ()>;

/// The display that shows something.
struct Lit {
    connector: connector::Handle,
    surface: Surface,
}

pub struct Direct {
    renderer: GlesRenderer,
    gbm: GbmDevice<DrmDeviceFd>,
    /// None while no display is connected.
    lit: Option<Lit>,
    size: Size<i32, Physical>,
    refresh: Option<i32>,
    input: Libinput,
    session: LibSeatSession,
    /// Every keyboard, mouse and so on.
    devices: Vec<InputDevice>,
    /// How each mouse is to be, once Hub said that.
    mouse: Option<MouseStyle>,
    /// Whether this console is the one that is on.
    is_on: bool,
    /// Whether the last frame could not be shown.
    has_failed: bool,
    // Last, as it puts back what the console showed.
    drm: DrmDevice,
}

impl Direct {
    /// Takes the screen, the keyboard and the mouse of the console that this was started on.
    pub fn open(events: &LoopHandle<'static, Screen>) -> Result<Self> {
        let (mut session, notifier) =
            LibSeatSession::new().context("it takes a login at the machine itself")?;
        let seat = session.seat();
        let card = primary_gpu(&seat).ok().flatten();
        let card = card.or_else(|| all_gpus(&seat).ok()?.into_iter().next());
        let card = card.context("there is no graphics card")?;
        let flags = OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK;
        let file = session.open(&card, flags);
        let file = file.with_context(|| format!("cannot open {}", card.display()))?;
        let file = DrmDeviceFd::new(DeviceFd::from(file));
        let (drm, flips) = DrmDevice::new(file.clone(), true)?;
        let gbm = GbmDevice::new(file)?;
        // SAFETY: the device is alive for as long as the renderer, which has a part of it.
        #[allow(unsafe_code, reason = "there is no other way to draw on a card")]
        let renderer = unsafe {
            let display = EGLDisplay::new(gbm.clone())?;
            GlesRenderer::new(EGLContext::new(&display)?)?
        };
        tracing::info!(card = %card.display(), atomic = drm.is_atomic(), "drawing without a desktop");

        let mut input = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
        let seated = input.udev_assign_seat(&seat);
        seated.map_err(|()| anyhow!("there is no keyboard and no mouse"))?;

        // Those that are there already are told only with the first event otherwise.
        input.dispatch().context("the devices are not known")?;
        let there = input.by_ref().filter_map(|event| match event {
            InputEventOf::Device(DeviceEvent::Added(event)) => Some(event.device()),
            _ => None,
        });
        let devices = there.collect();

        let failed = |error: String| anyhow!("cannot follow what happens: {error}");
        let heard = LibinputInputBackend::new(input.clone());
        let heard = events.insert_source(heard, |mut event, (), screen| {
            match (&mut event, screen.direct()) {
                (InputEvent::DeviceAdded { device }, Some(direct)) => direct.meet(device),
                (InputEvent::DeviceRemoved { device }, Some(direct)) => {
                    direct.devices.retain(|other| other != device);
                }
                _ => {}
            }
            screen.input(event);
        });
        heard.map_err(|error| failed(error.to_string()))?;
        let flipped = events.insert_source(flips, |event, _, screen| match event {
            DrmEvent::VBlank(_) => screen.flipped(),
            DrmEvent::Error(error) => tracing::error!(%error, "the screen does not go on"),
        });
        flipped.map_err(|error| failed(error.to_string()))?;
        let switched = events.insert_source(notifier, |event, &mut (), screen| {
            screen.switched(matches!(event, SessionEvent::ActivateSession));
        });
        switched.map_err(|error| failed(error.to_string()))?;
        let plugged = events.insert_source(UdevBackend::new(&seat)?, |event, (), screen| {
            if let UdevEvent::Changed { .. } = event {
                screen.plugged();
            }
        });
        plugged.map_err(|error| failed(error.to_string()))?;

        let mut direct = Self {
            renderer,
            gbm,
            lit: None,
            size: USUAL_SIZE.into(),
            refresh: None,
            input,
            session,
            devices,
            mouse: None,
            is_on: true,
            has_failed: false,
            drm,
        };
        direct.look();
        Ok(direct)
    }

    pub fn renderer(&mut self) -> &mut GlesRenderer {
        &mut self.renderer
    }

    pub fn size(&self) -> Size<i32, Physical> {
        self.size
    }

    pub fn refresh(&self) -> Option<i32> {
        self.refresh
    }

    /// Has each mouse be so, also those that come later.
    pub fn set_mouse(&mut self, style: MouseStyle) {
        self.mouse = Some(style);
        for device in &mut self.devices {
            set_up(device, style);
        }
    }

    /// Takes in a `device` that was plugged in.
    fn meet(&mut self, device: &mut InputDevice) {
        if let Some(style) = self.mouse {
            set_up(device, style);
        }
        self.devices.push(device.clone());
    }

    /// Goes to the console with this number.
    pub fn go_to(&mut self, console: i32) {
        if let Err(error) = self.session.change_vt(console) {
            tracing::warn!(%error, console, "cannot go to another console");
        }
    }

    /// Finds out which displays are connected, and shows on one of them. Returns whether that is
    /// another one than before.
    fn look(&mut self) -> bool {
        let wanted = self.connected();
        let was = self.lit.as_ref().map(|lit| lit.connector);
        if was == wanted.as_ref().map(|(connector, ..)| *connector) {
            return false;
        }
        // Another display can only have what this one lets go of.
        self.lit = None;
        let Some((connector, name, mode)) = wanted else {
            tracing::info!("no display is connected");
            return true;
        };
        match self.light(connector, mode) {
            Ok(surface) => {
                let shown = OutputMode::from(mode);
                tracing::info!(name, size = ?shown.size, refresh = shown.refresh, "showing on this display");
                self.size = shown.size;
                self.refresh = Some(shown.refresh);
                self.lit = Some(Lit { connector, surface });
            }
            Err(error) => tracing::error!(name, "nothing can be shown: {error:#}"),
        }
        true
    }

    /// The display to show on: one that is not built in, if there is one.
    fn connected(&self) -> Option<(connector::Handle, String, Mode)> {
        let resources = self.drm.resource_handles().ok()?;
        let handles = resources.connectors().iter();
        let infos = handles.filter_map(|handle| self.drm.get_connector(*handle, true).ok());
        let mut infos: Vec<_> = infos
            .filter(|info| info.state() == connector::State::Connected)
            .collect();
        infos.sort_by_key(|info| {
            let is_built_in = matches!(
                info.interface(),
                Interface::EmbeddedDisplayPort | Interface::LVDS | Interface::DSI
            );
            (is_built_in, info.interface_id())
        });
        infos.iter().find_map(|info| {
            let preferred = |mode: &&Mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED);
            let modes = info.modes();
            let mode = modes.iter().find(preferred).or_else(|| modes.first())?;
            let name = format!("{}-{}", info.interface().as_str(), info.interface_id());
            Some((info.handle(), name, *mode))
        })
    }

    /// Has the display at `connector` show what is drawn from now on.
    fn light(&mut self, connector: connector::Handle, mode: Mode) -> Result<Surface> {
        let crtc = self.crtc_for(connector)?;
        let surface = self.drm.create_surface(crtc, mode, &[connector])?;
        let flags = GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT;
        let allocator = GbmAllocator::new(self.gbm.clone(), flags);
        let formats = self.renderer.egl_context().dmabuf_render_formats().clone();
        GbmBufferedSurface::new(surface, allocator, &COLORS, formats)
            .map_err(|error| anyhow!("{error}"))
    }

    /// What of the card can drive the display at `connector`.
    fn crtc_for(&self, connector: connector::Handle) -> Result<crtc::Handle> {
        let resources = self.drm.resource_handles()?;
        let info = self.drm.get_connector(connector, false)?;
        for encoder in info.encoders() {
            let encoder = self.drm.get_encoder(*encoder)?;
            let fitting = resources.filter_crtcs(encoder.possible_crtcs());
            if let Some(crtc) = fitting.first() {
                return Ok(*crtc);
            }
        }
        bail!("the card cannot drive it")
    }

    /// Draws the `elements`, and has them shown next.
    pub fn show<E: RenderElement<GlesRenderer>>(
        &mut self,
        damage: &mut OutputDamageTracker,
        elements: &[E],
    ) -> Shown {
        if self.lit.is_none() || !self.is_on {
            return Shown::Nowhere(USUAL_TIME);
        }
        match self.queue(damage, elements) {
            Ok(states) => {
                self.has_failed = false;
                Shown::Yes(states)
            }
            // Such as while the console changes. It is drawn once more, as nothing else may come.
            Err(error) => {
                if !std::mem::replace(&mut self.has_failed, true) {
                    tracing::warn!(error, "a frame is lost");
                }
                Shown::Nowhere(USUAL_TIME)
            }
        }
    }

    fn queue<E: RenderElement<GlesRenderer>>(
        &mut self,
        damage: &mut OutputDamageTracker,
        elements: &[E],
    ) -> Result<RenderElementStates, String> {
        let lit = self.lit.as_mut().ok_or("there is no display")?;
        let (mut memory, _) = lit
            .surface
            .next_buffer()
            .map_err(|error| error.to_string())?;
        let mut buffer = self
            .renderer
            .bind(&mut memory)
            .map_err(|error| error.to_string())?;
        let drawn = damage.render_output(&mut self.renderer, &mut buffer, 0, elements, BLACK);
        let drawn = drawn.map_err(|error: DamageError<_>| error.to_string())?;
        let queued = lit.surface.queue_buffer(Some(drawn.sync), None, ());
        queued.map_err(|error| error.to_string())?;
        Ok(drawn.states)
    }

    /// Takes in that the display shows what was drawn last.
    fn flipped(&mut self) {
        if let Some(lit) = &mut self.lit
            && let Err(error) = lit.surface.frame_submitted()
        {
            tracing::warn!(%error, "a frame is lost");
        }
    }

    /// Takes in whether this console is on. While it is not, nothing may be shown or heard.
    fn switch(&mut self, on: bool) {
        self.is_on = on;
        if !on {
            self.input.suspend();
            self.drm.pause();
            return;
        }
        if self.input.resume().is_err() {
            tracing::error!("there is no keyboard and no mouse any more");
        }
        if let Err(error) = self.drm.activate(true) {
            tracing::error!(%error, "the screen cannot be had again");
        }
        // What was on its way is gone, and another display may be there now.
        self.lit = None;
        self.look();
    }
}

/// Has a `device` be so, as far as it can. One that is no mouse can do nothing of it.
fn set_up(device: &mut InputDevice, style: MouseStyle) {
    let profile = match style.accelerates {
        true => AccelProfile::Adaptive,
        false => AccelProfile::Flat,
    };
    let mut done = Vec::new();
    if device.config_accel_is_available() {
        done.push(device.config_accel_set_profile(profile));
        done.push(device.config_accel_set_speed(style.speed));
    }
    if device.config_scroll_has_natural_scroll() {
        done.push(device.config_scroll_set_natural_scroll_enabled(style.natural));
    }
    if device.config_left_handed_is_available() {
        done.push(device.config_left_handed_set(style.left_handed));
    }
    if done.is_empty() {
        return;
    }
    let name = device.name();
    match done.into_iter().find_map(Result::err) {
        None => tracing::info!(%name, ?style, "a mouse"),
        Some(error) => tracing::warn!(%name, ?error, "a mouse stays as it is"),
    }
}

impl Screen {
    fn direct(&mut self) -> Option<&mut Direct> {
        match &mut self.backend {
            Backend::Direct(direct) => Some(direct),
            Backend::Window(_) => None,
        }
    }

    fn flipped(&mut self) {
        if let Some(direct) = self.direct() {
            direct.flipped();
        }
        self.wanted();
    }

    fn switched(&mut self, on: bool) {
        tracing::info!(on, "the console");
        if let Some(direct) = self.direct() {
            direct.switch(on);
        }
        self.focus(on);
        self.resize();
        self.wanted();
    }

    fn plugged(&mut self) {
        if self.direct().is_some_and(Direct::look) {
            self.resize();
            self.wanted();
        }
    }

    /// Goes to another console, if `number` is the one of a key for that.
    pub(crate) fn go_to_console(&mut self, number: i32) {
        if let Some(direct) = self.direct() {
            direct.go_to(number);
        }
    }
}
