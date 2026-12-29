//! What players speak to: the protocols of Wayland that they need, and the windows they open.

use std::ffi::OsString;
use std::os::unix::io::OwnedFd;
use std::path::Path;
use std::process::ExitStatus;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use calloop::generic::Generic;
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, Interest, LoopHandle, LoopSignal, Mode as Trigger, PostAction};
use hub_pipe::Pipe;
use hub_pipe::compositor::Said;
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::drm::DrmNode;
use smithay::backend::egl::{EGLDevice, EGLDisplay};
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::utils::{on_commit_buffer_handler, with_renderer_surface_state};
use smithay::backend::renderer::{ImportDma, ImportMemWl};
use smithay::backend::winit::WinitGraphicsBackend;
use smithay::desktop::{
    PopupKind, PopupManager, find_popup_root_surface, get_popup_toplevel_coords,
};
use smithay::input::keyboard::Keycode;
use smithay::input::pointer::CursorImageStatus;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as Decoration;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State;
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::{wl_buffer, wl_output::WlOutput, wl_seat, wl_surface::WlSurface};
use smithay::reexports::wayland_server::{Client, Display, DisplayHandle, Resource};
use smithay::utils::{Clock, Logical, Monotonic, Point, Rectangle, SERIAL_COUNTER, Serial, Size};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    CompositorClientState, CompositorHandler, CompositorState, get_parent, is_sync_subsurface,
    with_states,
};
use smithay::wayland::cursor_shape::CursorShapeManagerState;
use smithay::wayland::dmabuf::{
    DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier,
};
use smithay::wayland::fifo::FifoManagerState;
use smithay::wayland::idle_inhibit::{IdleInhibitHandler, IdleInhibitManagerState};
use smithay::wayland::output::{OutputHandler, OutputManagerState};
use smithay::wayland::pointer_constraints::PointerConstraintsState;
use smithay::wayland::presentation::PresentationState;
use smithay::wayland::relative_pointer::RelativePointerManagerState;
use smithay::wayland::selection::SelectionHandler;
use smithay::wayland::selection::data_device::{
    ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
    set_data_device_focus,
};
use smithay::wayland::shell::xdg::decoration::{XdgDecorationHandler, XdgDecorationState};
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, SurfaceCachedState, ToplevelSurface, XdgShellHandler,
    XdgShellState,
};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::wayland::single_pixel_buffer::SinglePixelBufferState;
use smithay::wayland::socket::ListeningSocketSource;
use smithay::wayland::tablet_manager::TabletSeatHandler;
use smithay::wayland::viewporter::ViewporterState;

use crate::child::{Player, exit_code};
use crate::glow::Glow;
use crate::input::Pointer;
use crate::lock::Lock;
use crate::pace::{CatchUp, Pace, SOON};
use crate::region::{Fitted, Region};

/// What the screen is taken to do, if nobody says, in thousandths of a hertz.
const USUAL_REFRESH: i32 = 60_000;

/// Whom a window belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Whose {
    #[default]
    Player,
    /// Something of Hub around the player.
    Hub,
}

/// The screen that players have, and all that is on it.
///
/// A pixel is a pixel here: nothing is enlarged for a dense screen, so that a game is drawn as fine as
/// it can be shown.
pub struct Screen {
    pub player: Option<Player>,
    pub pace: Pace,
    pub(crate) backend: WinitGraphicsBackend<GlesRenderer>,
    pub(crate) damage: OutputDamageTracker,
    pub(crate) output: Output,
    region: Region,
    /// Whether what is around the player has its colors.
    pub has_glow: bool,
    /// What makes them, once that was needed. Nothing if it cannot be done.
    pub(crate) glow: Option<Option<Glow>>,
    /// Speaks with Hub, if that is there.
    pub pipe: Option<Pipe>,
    /// Whether Shift+Tab is for Hub.
    pub has_overlay_key: bool,
    /// Those of the player, in the order they were opened. The last one is in front.
    windows: Vec<ToplevelSurface>,
    /// Those of Hub. The first one is under the player, and the others are over it.
    around: Vec<ToplevelSurface>,
    /// Those that opened after the player was asked to end. Some show their menus once more.
    late: Vec<ToplevelSurface>,
    is_ending: bool,
    /// How many programs of the player are connected.
    players: Arc<AtomicUsize>,
    /// Whether Hub was there, and is gone.
    pub is_alone: bool,
    pub(crate) popups: PopupManager,
    pub(crate) seat: Seat<Self>,
    pub(crate) pointer: Pointer,
    /// What keeps the pointer where it is, if something does.
    pub(crate) lock: Option<Lock>,
    /// The key that was kept from the player, while it is held.
    pub(crate) taken_key: Option<Keycode>,
    pub(crate) clock: Clock<Monotonic>,
    pub(crate) events: LoopHandle<'static, Self>,
    /// Whether something is to be drawn, or to be answered at least.
    pub(crate) is_due: bool,
    /// Whether something is to be drawn with the next frame of the player.
    pub(crate) goes_along: bool,
    /// Whether the desktop wants a frame.
    pub(crate) is_wanted: bool,
    pub(crate) catch_up: CatchUp,
    /// What was drawn last, until that shows.
    pub(crate) drawn: Option<RenderElementStates>,
    /// Whether the player has shown anything yet.
    pub(crate) is_shown: bool,
    /// Whether the window has the keyboard.
    has_focus: bool,
    ended: Option<ExitStatus>,
    signal: LoopSignal,
    display: DisplayHandle,
    protocols: Protocols,
}

/// The protocols, each of which smithay does most of.
struct Protocols {
    compositor: CompositorState,
    shell: XdgShellState,
    shm: ShmState,
    dmabuf: DmabufState,
    data_device: DataDeviceState,
    seats: SeatState<Screen>,
}

/// What is known of each program that is connected.
#[derive(Default)]
struct Connected {
    whose: Whose,
    compositor: CompositorClientState,
    /// How many of its kind there are.
    count: Arc<AtomicUsize>,
}

impl ClientData for Connected {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {
        self.count.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Screen {
    /// Makes one in the window of `backend`, with its player in `region`.
    pub fn new(
        display: Display<Self>,
        events: &EventLoop<'static, Self>,
        mut backend: WinitGraphicsBackend<GlesRenderer>,
        region: Region,
    ) -> Result<Self> {
        let handle = display.handle();
        let mut seats = SeatState::new();
        let mut seat = seats.new_wl_seat(&handle, "seat0");
        // How keys repeat, as with GNOME.
        seat.add_keyboard(Default::default(), 500, 30)
            .map_err(|error| anyhow!("there is no keyboard: {error}"))?;
        seat.add_pointer();
        let clock = Clock::new();
        let protocols = Protocols {
            compositor: CompositorState::new::<Self>(&handle),
            shell: XdgShellState::new::<Self>(&handle),
            shm: ShmState::new::<Self>(&handle, backend.renderer().shm_formats()),
            dmabuf: share_memory(&handle, &mut backend)?,
            data_device: DataDeviceState::new::<Self>(&handle),
            seats,
        };
        // These need nothing more than to be there.
        OutputManagerState::new_with_xdg_output::<Self>(&handle);
        XdgDecorationState::new::<Self>(&handle);
        ViewporterState::new::<Self>(&handle);
        PresentationState::new::<Self>(&handle, clock.id() as u32);
        // Without it, SDL 3 takes X11 instead.
        FifoManagerState::new::<Self>(&handle);
        SinglePixelBufferState::new::<Self>(&handle);
        CursorShapeManagerState::new::<Self>(&handle);
        IdleInhibitManagerState::new::<Self>(&handle);
        PointerConstraintsState::new::<Self>(&handle);
        RelativePointerManagerState::new::<Self>(&handle);

        let properties = PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "Credenza".into(),
            model: "Screen".into(),
        };
        let output = Output::new("Credenza".into(), properties);
        output.create_global::<Self>(&handle);

        hear(&events.handle(), display)?;
        let mut screen = Self {
            player: None,
            pace: Pace::default(),
            damage: damage_of(&backend),
            backend,
            output,
            region,
            has_glow: false,
            glow: None,
            pipe: None,
            has_overlay_key: false,
            windows: Vec::new(),
            around: Vec::new(),
            late: Vec::new(),
            is_ending: false,
            players: Arc::default(),
            is_alone: false,
            popups: PopupManager::default(),
            seat,
            pointer: Pointer::default(),
            lock: None,
            taken_key: None,
            clock,
            events: events.handle(),
            is_due: false,
            goes_along: false,
            is_wanted: true,
            catch_up: CatchUp::default(),
            drawn: None,
            is_shown: false,
            has_focus: false,
            ended: None,
            signal: events.get_signal(),
            display: handle,
            protocols,
        };
        screen.resize();
        Ok(screen)
    }

    pub(crate) fn display(&self) -> DisplayHandle {
        self.display.clone()
    }

    /// The part of the screen that windows of this one have.
    pub(crate) fn area(&self, whose: Whose) -> Rectangle<i32, Logical> {
        let size = self.backend.window_size();
        let region = match whose {
            Whose::Player => self.region,
            Whose::Hub => Region::Whole,
        };
        region.on((size.w, size.h).into())
    }

    fn whose(&self, surface: &WlSurface) -> Whose {
        let client = surface.client();
        let connected = client.as_ref().and_then(Client::get_data::<Connected>);
        connected.map_or(Whose::default(), |connected| connected.whose)
    }

    /// Takes in how large the window is. The player takes its part for a whole screen.
    pub fn resize(&mut self) {
        self.damage = damage_of(&self.backend);
        let area = self.area(Whose::Player);
        let mode = Mode {
            size: (area.size.w, area.size.h).into(),
            refresh: self.refresh(),
        };
        if self.output.current_mode() != Some(mode) {
            tracing::info!(?area, refresh = mode.refresh, "the player's screen");
            for other in self.output.modes() {
                self.output.delete_mode(other);
            }
            let place = Some((0, 0).into());
            self.output
                .change_current_state(Some(mode), None, None, place);
            self.output.set_preferred(mode);
        }
        for window in self.windows.iter().chain(&self.around) {
            if window.is_initial_configure_sent() {
                self.fit(window);
            }
        }
        self.is_due = true;
    }

    /// Gives the player another `region`, with a `glow` around it or without.
    pub fn place(&mut self, region: Region, glow: bool) {
        self.has_glow = glow;
        if region != self.region {
            self.region = region;
            self.resize();
        }
    }

    /// Whether there is something around the player that has its colors.
    pub(crate) fn glows(&self) -> bool {
        self.has_glow && self.region != Region::Whole
    }

    fn refresh(&self) -> i32 {
        let window = self.backend.window();
        // It is on none before it shows.
        let monitor = window.current_monitor();
        let monitor = monitor.or_else(|| window.available_monitors().next());
        let refresh = monitor.and_then(|monitor| monitor.refresh_rate_millihertz());
        refresh
            .and_then(|refresh| i32::try_from(refresh).ok())
            .unwrap_or(USUAL_REFRESH)
    }

    /// How long a frame shows.
    pub(crate) fn frame_time(&self) -> Duration {
        let refresh = self.output.current_mode().map(|mode| mode.refresh);
        Duration::from_secs_f64(1000.0 / f64::from(refresh.unwrap_or(USUAL_REFRESH)))
    }

    /// Has `window` fill the part of the player, unless it belongs to another one, and says so.
    fn fit(&self, window: &ToplevelSurface) {
        let size = window.parent().is_none().then(|| {
            let whose = self.whose(window.wl_surface());
            self.area(whose).size
        });
        window.with_pending_state(|state| {
            state.size = size;
            state.states.set(State::Activated);
            if size.is_some() {
                state.states.set(State::Fullscreen);
            }
        });
        window.send_configure();
    }

    /// Answers a wish of `window` for another size with the one it has.
    fn insist(&self, window: &ToplevelSurface) {
        // Else that is said when it asks what size it is to begin with.
        if window.is_initial_configure_sent() {
            self.fit(window);
        }
    }

    /// The windows that show, from the front to the back, and where they are. That of the player is
    /// as large as its part of the screen allows, whatever size it has; those that belong to it are
    /// no larger than they want to be.
    pub(crate) fn shown(&self) -> impl Iterator<Item = (&WlSurface, Fitted)> {
        let over = self.around.iter().skip(1).rev();
        let under = self.around.first();
        let own = |window| (window, self.area(Whose::Hub));
        let area = self.area(Whose::Player);
        let windows = self.windows.iter().rev().map(move |window| (window, area));
        let windows = over.map(own).chain(windows).chain(under.map(own));
        windows.filter_map(|(window, area)| {
            let surface = window.wl_surface();
            let belongs = window.parent().is_some();
            Some((surface, Fitted::new(frame_of(surface)?, area, belongs)))
        })
    }

    /// Takes in whether the window has the keyboard.
    pub fn focus(&mut self, on: bool) {
        self.has_focus = on;
        if !on {
            self.let_go_of_keys();
        }
        self.refocus();
    }

    /// The window of the player that is in front, if nothing is over it and it has the keyboard.
    pub(crate) fn played(&self) -> Option<&WlSurface> {
        let is_front = self.has_focus && self.around.len() <= 1;
        let window = self.windows.last().filter(|_| is_front)?;
        Some(window.wl_surface())
    }

    /// The window of the player that is in front of its others.
    pub(crate) fn played_window(&self) -> Option<&WlSurface> {
        self.windows.last().map(ToplevelSurface::wl_surface)
    }

    /// Gives the keyboard to the window in front.
    fn refocus(&mut self) {
        let over = self.around.iter().skip(1).next_back();
        let front = over.or(self.windows.last()).filter(|_| self.has_focus);
        let front = front.map(|window| window.wl_surface().clone());
        if let Some(keyboard) = self.seat.get_keyboard()
            && keyboard.current_focus() != front
        {
            keyboard.set_focus(self, front, SERIAL_COUNTER.next_serial());
        }
    }

    /// Holds the player where it is, or lets it go on. The window is there all the same.
    pub fn hold(&self, on: bool) {
        if let Some(player) = &self.player {
            player.hold(on);
        }
    }

    /// Tells Hub, if that is there.
    pub(crate) fn say(&self, message: &Said) {
        if let Some(pipe) = &self.pipe {
            pipe.say(message);
        }
    }

    /// Asks the player to end, and with it this. One that somebody else started is theirs to end.
    pub fn stop(&mut self) {
        self.is_ending = true;
        match &self.player {
            Some(player) => player.stop(),
            None => self.signal.stop(),
        }
    }

    /// Does what closing the window means, which the user did with something of the desktop.
    pub fn close(&mut self) {
        if self.player.is_some() {
            return self.stop();
        }
        for window in &self.windows {
            window.send_close();
        }
    }

    /// Takes in that the player is over.
    pub fn ended(&mut self, status: ExitStatus) {
        tracing::info!(%status, "player ended");
        self.ended = Some(status);
        self.signal.stop();
    }

    /// What this is to exit with, once the player is over.
    pub fn exit_code(&self) -> u8 {
        let unknown = u8::from(self.player.is_some());
        self.ended.map_or(unknown, exit_code)
    }

    /// Draws, and has everything told that is waiting to be. To be called after whatever happens.
    pub fn go_on(&mut self) {
        self.look_under_pointer();
        self.follow_lock();
        self.draw();
        self.popups.cleanup();
        if let Err(error) = self.display.flush_clients() {
            tracing::warn!(%error, "a program cannot be told");
        }
        // Nobody will end this when Hub is gone, so it does with the last program that is shown.
        let has_company = self.players.load(Ordering::Relaxed) > 0;
        if self.is_alone && self.player.is_none() && !has_company {
            self.signal.stop();
        }
    }
}

fn damage_of(backend: &WinitGraphicsBackend<GlesRenderer>) -> OutputDamageTracker {
    // OpenGL counts from the bottom.
    let upwards = smithay::utils::Transform::Flipped180;
    OutputDamageTracker::new(backend.window_size(), 1.0, upwards)
}

/// What a window is of its surface, without shadows, once it has drawn anything.
pub(crate) fn frame_of(surface: &WlSurface) -> Option<Rectangle<i32, Logical>> {
    let size: Size<i32, Logical> =
        with_renderer_surface_state(surface, |state| state.surface_size())??;
    let said = with_states(surface, |states| {
        let mut state = states.cached_state.get::<SurfaceCachedState>();
        state.current().geometry
    });
    Some(said.unwrap_or_else(|| Rectangle::from_size(size)))
}

/// Lets players share memory of the graphics card, and says which card that is.
fn share_memory(
    display: &DisplayHandle,
    backend: &mut WinitGraphicsBackend<GlesRenderer>,
) -> Result<DmabufState> {
    let renderer = backend.renderer();
    let formats = renderer.dmabuf_formats();
    let mut state = DmabufState::new();
    match graphics_card(renderer.egl_context().display()) {
        Ok(node) => {
            tracing::info!(%node, "drawing with this graphics card");
            let feedback = DmabufFeedbackBuilder::new(node.dev_id(), formats).build()?;
            state.create_global_with_default_feedback::<Screen>(display, &feedback);
        }
        Err(error) => {
            tracing::warn!("it is not known which graphics card draws: {error:#}");
            state.create_global::<Screen>(display, formats);
        }
    }
    Ok(state)
}

/// Which graphics card draws on `display`.
fn graphics_card(display: &EGLDisplay) -> Result<DrmNode> {
    let device = EGLDevice::device_for_display(display);
    let node = device.and_then(|device| device.try_get_render_node());
    match node {
        Ok(Some(node)) => Ok(node),
        // The driver of NVIDIA does not say, and players that use it show nothing without knowing.
        Ok(None) => card_of_nvidia().context("it has no name"),
        Err(error) => card_of_nvidia().context(error),
    }
}

/// The card that the driver of NVIDIA has, if there is one.
fn card_of_nvidia() -> Option<DrmNode> {
    let cards = std::fs::read_dir("/sys/class/drm").ok()?.flatten();
    let mut names = cards.filter_map(|card| {
        let driver = std::fs::read_link(card.path().join("device/driver")).ok()?;
        let name = card.file_name().into_string().ok()?;
        (name.starts_with("renderD") && driver.ends_with("nvidia")).then_some(name)
    });
    DrmNode::from_path(format!("/dev/dri/{}", names.next()?)).ok()
}

/// Has what programs say on `display` heard from now on.
fn hear(events: &LoopHandle<'static, Screen>, display: Display<Screen>) -> Result<()> {
    let said = Generic::new(display, Interest::READ, Trigger::Level);
    let heard = events.insert_source(said, |_, display, screen| {
        // SAFETY: it is not dropped, but stays in the loop.
        #[allow(unsafe_code, reason = "there is no other way to hear programs")]
        unsafe { display.get_mut() }.dispatch_clients(screen)?;
        Ok(PostAction::Continue)
    });
    heard.map_err(|error| anyhow!("nobody can be heard: {error}"))?;
    Ok(())
}

/// Lets programs connect, whose windows are those of `whose`: at `path`, or else where there is
/// room. Returns by what name they find this.
pub fn listen(
    events: &LoopHandle<'static, Screen>,
    whose: Whose,
    path: Option<&Path>,
) -> Result<OsString> {
    let socket = match path {
        // A whole path is taken as it is.
        Some(path) => ListeningSocketSource::with_name(path.to_str().context("not UTF-8")?)?,
        None => ListeningSocketSource::new_auto()?,
    };
    let name = socket.socket_name().to_os_string();
    let connected = events.insert_source(socket, move |stream, (), screen| {
        let count = match whose {
            Whose::Player => screen.players.clone(),
            Whose::Hub => Arc::default(),
        };
        let data = Connected {
            whose,
            count: count.clone(),
            ..Connected::default()
        };
        match screen.display.insert_client(stream, Arc::new(data)) {
            Ok(_) => _ = count.fetch_add(1, Ordering::Relaxed),
            Err(error) => tracing::warn!(%error, "a program cannot be connected"),
        }
    });
    connected.map_err(|error| anyhow!("nobody can connect: {error}"))?;
    Ok(name)
}

impl CompositorHandler for Screen {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.protocols.compositor
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        let connected = client.get_data::<Connected>();
        #[allow(clippy::expect_used, reason = "every program is connected in `listen`")]
        &connected.expect("a program without data").compositor
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.popups.commit(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            self.committed(&root);
        }
        if let Some(PopupKind::Xdg(popup)) = self.popups.find_popup(surface)
            && !popup.is_initial_configure_sent()
            && let Err(error) = popup.send_configure()
        {
            tracing::debug!(%error, "a menu cannot open");
        }
        if self.whose(surface) == Whose::Hub && self.pace.goes_on(Instant::now()) {
            self.go_along();
        } else {
            self.is_due = true;
        }
    }
}

impl Screen {
    /// Has what changed around the player drawn with the next frame of that. By itself it would
    /// take the place of that frame, which would be seen later.
    fn go_along(&mut self) {
        self.goes_along = true;
        let late = |_, (): &mut (), screen: &mut Self| {
            screen.is_due |= screen.goes_along;
            TimeoutAction::Drop
        };
        let timer = Timer::from_duration(SOON);
        if self.events.insert_source(timer, late).is_err() {
            self.is_due = true;
        }
    }

    /// Takes in that a window that has this surface changed.
    fn committed(&mut self, surface: &WlSurface) {
        let mut windows = self.windows.iter().chain(&self.around).chain(&self.late);
        let Some(window) = windows.find(|window| window.wl_surface() == surface) else {
            return;
        };
        if !window.is_initial_configure_sent() {
            self.fit(window);
        } else if self.whose(surface) == Whose::Player && frame_of(surface).is_some() {
            if !self.is_shown {
                tracing::info!("the player shows its first frame");
                self.is_shown = true;
                self.say(&Said::Shown);
            }
            self.pace.came(Instant::now());
        }
    }
}

impl Screen {
    /// Puts a menu where it wants to be, as far as that is within its window: nothing is to be over
    /// what Hub has around that.
    fn place_popup(&self, popup: &PopupSurface, positioner: PositionerState) {
        let kind = PopupKind::Xdg(popup.clone());
        let window = find_popup_root_surface(&kind).ok();
        let room = window.as_ref().and_then(frame_of).map(|frame| {
            let place = Point::default() - get_popup_toplevel_coords(&kind);
            Rectangle::new(place, frame.size)
        });
        popup.with_pending_state(|state| {
            state.geometry = match room {
                Some(room) => positioner.get_unconstrained_geometry(room),
                None => positioner.get_geometry(),
            };
            state.positioner = positioner;
        });
    }
}

impl BufferHandler for Screen {
    fn buffer_destroyed(&mut self, _: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for Screen {
    fn shm_state(&self) -> &ShmState {
        &self.protocols.shm
    }
}

impl DmabufHandler for Screen {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.protocols.dmabuf
    }

    fn dmabuf_imported(&mut self, _: &DmabufGlobal, memory: Dmabuf, notifier: ImportNotifier) {
        match self.backend.renderer().import_dmabuf(&memory, None) {
            Ok(_) => drop(notifier.successful::<Self>()),
            Err(error) => {
                tracing::warn!(%error, "memory of a player cannot be used");
                notifier.failed();
            }
        }
    }
}

impl XdgShellHandler for Screen {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.protocols.shell
    }

    fn new_toplevel(&mut self, window: ToplevelSurface) {
        // Its size is said when it asks for that; until then it may still get a parent.
        match self.whose(window.wl_surface()) {
            Whose::Hub => self.around.push(window),
            Whose::Player if self.is_ending => self.late.push(window),
            Whose::Player => self.windows.push(window),
        }
        self.refocus();
    }

    fn toplevel_destroyed(&mut self, window: ToplevelSurface) {
        self.windows.retain(|other| *other != window);
        self.late.retain(|other| *other != window);
        self.around.retain(|other| *other != window);
        self.refocus();
        self.is_due = true;
    }

    fn fullscreen_request(&mut self, window: ToplevelSurface, _: Option<WlOutput>) {
        self.insist(&window);
    }

    fn unfullscreen_request(&mut self, window: ToplevelSurface) {
        self.insist(&window);
    }

    fn maximize_request(&mut self, window: ToplevelSurface) {
        self.insist(&window);
    }

    fn unmaximize_request(&mut self, window: ToplevelSurface) {
        self.insist(&window);
    }

    fn new_popup(&mut self, popup: PopupSurface, positioner: PositionerState) {
        self.place_popup(&popup, positioner);
        if let Err(error) = self.popups.track_popup(PopupKind::Xdg(popup)) {
            tracing::debug!(%error, "a menu belongs to nothing");
        }
    }

    fn reposition_request(&mut self, popup: PopupSurface, positioner: PositionerState, token: u32) {
        self.place_popup(&popup, positioner);
        popup.send_repositioned(token);
    }

    fn grab(&mut self, _: PopupSurface, _: wl_seat::WlSeat, _: Serial) {}
}

/// Windows are told that somebody else draws their borders, and nobody does.
impl XdgDecorationHandler for Screen {
    fn new_decoration(&mut self, window: ToplevelSurface) {
        window.with_pending_state(|state| state.decoration_mode = Some(Decoration::ServerSide));
        if window.is_initial_configure_sent() {
            window.send_pending_configure();
        }
    }

    fn request_mode(&mut self, window: ToplevelSurface, _: Decoration) {
        self.new_decoration(window);
    }

    fn unset_mode(&mut self, window: ToplevelSurface) {
        self.new_decoration(window);
    }
}

impl SeatHandler for Screen {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.protocols.seats
    }

    fn cursor_image(&mut self, _: &Seat<Self>, image: CursorImageStatus) {
        self.pointer.image = image;
        self.show_pointer();
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let client = focused.and_then(|surface| self.display.get_client(surface.id()).ok());
        set_data_device_focus(&self.display, seat, client);
    }
}

impl TabletSeatHandler for Screen {}

impl SelectionHandler for Screen {
    type SelectionUserData = ();
}

impl DataDeviceHandler for Screen {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.protocols.data_device
    }
}

impl ClientDndGrabHandler for Screen {}

impl ServerDndGrabHandler for Screen {
    fn send(&mut self, _: String, _: OwnedFd, _: Seat<Self>) {}
}

impl OutputHandler for Screen {}

/// Hub keeps the screen on while something is played.
impl IdleInhibitHandler for Screen {
    fn inhibit(&mut self, _: WlSurface) {}
    fn uninhibit(&mut self, _: WlSurface) {}
}

smithay::delegate_compositor!(Screen);
smithay::delegate_shm!(Screen);
smithay::delegate_dmabuf!(Screen);
smithay::delegate_xdg_shell!(Screen);
smithay::delegate_xdg_decoration!(Screen);
smithay::delegate_seat!(Screen);
smithay::delegate_cursor_shape!(Screen);
smithay::delegate_data_device!(Screen);
smithay::delegate_output!(Screen);
smithay::delegate_viewporter!(Screen);
smithay::delegate_presentation!(Screen);
smithay::delegate_fifo!(Screen);
smithay::delegate_single_pixel_buffer!(Screen);
smithay::delegate_idle_inhibit!(Screen);
smithay::delegate_relative_pointer!(Screen);
