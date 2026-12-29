//! Games and videos that the `hub-compositor` shows (ADR-0088), and what Hub has around them: the program of
//! [`surround`].

use std::cell::{Cell, Ref, RefCell};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hub_core::Mode;
use hub_display::window::decor;
use hub_display::window::front;
use hub_display::window::overlay::{Choice, Shown};
use hub_players::compositor::{self, Said};
use hub_supervisor::is_in_flatpak;
use hub_traits::{Ended, LaunchError, LaunchPlan, NavInput, Report, Running};

use super::decorated::Played;
use super::{Handoff, reporter};
use crate::awake::Awake;
use crate::programs::own_program;
use crate::surround::{self, Asked, Press};

/// Turns the compositor off if it is `off`: the desktop shows games then, all over the screen.
const VARIABLE: &str = "CREDENZA_COMPOSITOR";

/// Whether the compositor shows anything, which there is for Linux only.
pub fn compositor_is_on() -> bool {
    cfg!(target_os = "linux") && std::env::var_os(VARIABLE).is_none_or(|value| value != "off")
}

/// How a game is shown.
pub struct Frame {
    pub mode: Mode,
    /// What it is, unless there is nothing to show around it.
    pub played: Option<Played>,
}

impl Frame {
    /// All over the screen, with nothing around.
    pub fn whole() -> Self {
        Self {
            mode: Mode::Fullscreen,
            played: None,
        }
    }
}

/// How soon after its start a program of the system comes to the compositor, or ends because it
/// cannot. Later it was seen, perhaps by the desktop.
const FAILS_WITHIN: Duration = Duration::from_secs(5);

/// The compositor beside a program of the system, which Hub starts itself: that may have to be
/// outside of the sandbox that the compositor is in.
struct Apart {
    /// Where the program finds it.
    socket: PathBuf,
    /// Whether it is ready, and the program is not started yet.
    is_ready: bool,
    /// The compositor, once the program was started, and when that was.
    beside: Option<(Box<dyn Running>, Receiver<Report>, Instant)>,
}

/// A game that the compositor shows, or is about to.
pub(super) struct Framed {
    /// What is started first: the compositor.
    plan: LaunchPlan,
    /// How the player is started without it.
    plain: LaunchPlan,
    /// Nothing if the compositor starts the player.
    apart: Option<Apart>,
    pub(super) mode: Mode,
    pub(super) played: Option<Played>,
    /// When it was seen first.
    pub(super) since: Option<Instant>,
    _awake: Awake,
}

impl Framed {
    pub(super) fn plan(&self) -> &LaunchPlan {
        &self.plan
    }

    /// How to start the player, if it is time for that. Said once.
    pub(super) fn player_to_start(&mut self) -> Option<LaunchPlan> {
        let apart = self.apart.as_mut()?;
        let is_ready = std::mem::take(&mut apart.is_ready);
        is_ready.then(|| compositor::come(self.plain.clone(), apart.socket.as_os_str()))
    }

    /// Whether the player is still to be started.
    pub(super) fn waits(&self) -> bool {
        self.apart.as_ref().is_some_and(|it| it.beside.is_none())
    }

    /// Keeps the compositor, now that the player was started.
    pub(super) fn keep(&mut self, running: Box<dyn Running>, reports: Receiver<Report>) {
        if let Some(apart) = &mut self.apart {
            apart.beside = Some((running, reports, Instant::now()));
        }
    }

    /// The compositor, which may be what is `running` for the player.
    pub(super) fn compositor<'a>(&'a self, running: &'a dyn Running) -> &'a dyn Running {
        let apart = self.apart.as_ref().and_then(|it| it.beside.as_ref());
        apart.map_or(running, |(beside, ..)| &**beside)
    }

    /// Whether the compositor holds the player where it is, rather than Hub.
    pub(super) fn holds(&self) -> bool {
        self.apart.is_none()
    }

    /// Whether the compositor hears the key for the overlay, or will soon. A program that has not
    /// come to it by then is shown by the desktop, which may ask the user about the key.
    pub(super) fn hears_key(&self) -> bool {
        let beside = self.apart.as_ref().map(|it| it.beside.as_ref());
        let may_come = match beside {
            None | Some(None) => true,
            Some(Some((.., since))) => since.elapsed() < FAILS_WITHIN,
        };
        self.since.is_some() || may_come
    }

    /// Ends the compositor after the player, which ended as `report` says. Returns how to start
    /// that without it, if it seems that it could not be shown.
    pub(super) fn end(self, report: &Report) -> Option<LaunchPlan> {
        if let Some((compositor, _, since)) = self.apart.as_ref().and_then(|it| it.beside.as_ref())
        {
            compositor.stop();
            if since.elapsed() > FAILS_WITHIN {
                return None;
            }
        }
        let has_failed = match report {
            Report::Ended(Ended::Exited(code)) => *code != 0,
            Report::Ended(Ended::Crashed(_) | Ended::Unknown) => true,
            Report::Failed(error) => !matches!(error, LaunchError::Script),
            Report::Ended(Ended::Stopped) | Report::Running { .. } | Report::Said(_) => false,
        };
        (has_failed && !self.since.is_some()).then_some(self.plain)
    }
}

/// The program that shows what is around a game.
pub(super) struct Around {
    running: Box<dyn Running>,
    reports: Receiver<Report>,
    /// What it shows beside the game.
    decor: RefCell<decor::Shown>,
    /// What the overlay shows, while it is open.
    overlay: RefCell<Option<Shown>>,
    /// Whether that has the focus.
    pub(super) has_focus: Cell<bool>,
    /// Whether it can be seen: the compositor has no window until it shows the player.
    is_seen: Cell<bool>,
}

impl Around {
    fn say(&self, asked: &Asked) {
        if let Some(line) = hub_pipe::line(asked) {
            self.running.say(line);
        }
    }

    /// Has this beside the game.
    pub(super) fn decorate(&self, shown: decor::Shown) {
        if *self.decor.borrow() != shown {
            self.say(&Asked::Decorate(shown.clone()));
            self.decor.replace(shown);
        }
    }

    pub(super) fn has_overlay(&self) -> bool {
        self.overlay.borrow().is_some()
    }

    /// Opens the overlay, or has it show what is so now.
    pub(super) fn show(&self, shown: Shown) {
        if self.overlay.borrow().as_ref() != Some(&shown) {
            self.say(&Asked::Show(shown.clone()));
            self.overlay.replace(Some(shown));
        }
    }

    pub(super) fn hide(&self) {
        if self.overlay.take().is_some() {
            self.say(&Asked::Hide);
        }
    }

    pub(super) fn press(&self, nav: NavInput) {
        if let Some(press) = Press::of(nav) {
            self.say(&Asked::Press(press));
        }
    }
}

/// Where programs of the system find a compositor that is new, also from outside of the sandbox of
/// a Flatpak.
fn new_socket() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let folder = match std::env::var_os("FLATPAK_ID") {
        // The one that is the same on both sides.
        Some(id) if is_in_flatpak() => folder.join("app").join(id),
        _ => folder,
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    Some(folder.join(format!("credenza-{}", now.as_millis())))
}

impl Handoff {
    /// Has the player of `title`, by the `plain` plan, shown like `frame` says, and with the
    /// overlay if that is wanted.
    pub(super) fn frame(
        &self,
        (title, has_overlay): (&str, bool),
        plain: LaunchPlan,
        frame: Frame,
    ) -> Framed {
        let key = has_overlay && self.storage.settings.borrow().overlay_key();
        let program = own_program(compositor::PROGRAM);
        let part = frame.played.as_ref().and_then(|it| it.part(frame.mode));
        let socket = plain.is_of_system().then(new_socket).flatten();
        let plan = match &socket {
            Some(socket) => compositor::wait(&program, part, key, socket),
            None => compositor::show(plain.clone(), &program, part, key),
        };
        Framed {
            plan,
            plain,
            apart: socket.map(|socket| Apart {
                socket,
                is_ready: false,
                beside: None,
            }),
            mode: frame.mode,
            played: frame.played,
            since: None,
            _awake: Awake::keep(title),
        }
    }

    /// Takes in what a compositor beside the player did. Returns whether it is gone.
    pub(super) fn follow_apart(&self, framed: &mut Framed) -> bool {
        let beside = framed.apart.as_ref().and_then(|it| it.beside.as_ref());
        let Some((_, reports, _)) = beside else {
            return false;
        };
        let (mut lines, mut is_gone) = (Vec::new(), false);
        for report in reports.try_iter() {
            match report {
                Report::Said(line) => lines.push(line),
                Report::Running { .. } => {}
                Report::Ended(_) | Report::Failed(_) => {
                    tracing::warn!(?report, "the compositor is gone before the player");
                    is_gone = true;
                }
            }
        }
        self.follow_compositor(framed, &lines);
        if is_gone {
            self.end_around();
        }
        is_gone
    }

    /// Takes in what the compositor said in these `lines`.
    pub(super) fn follow_compositor(&self, framed: &mut Framed, lines: &[String]) {
        for said in lines.iter().filter_map(|line| compositor::read(line)) {
            tracing::debug!(?said, "the compositor");
            match said {
                Said::Listens { display } => {
                    self.surround(&display);
                    self.decorate(framed);
                    if let Some(apart) = &mut framed.apart {
                        apart.is_ready = true;
                    }
                }
                Said::Shown => {
                    framed.since.get_or_insert_with(Instant::now);
                    if let Some(around) = &*self.over.around.borrow() {
                        around.is_seen.set(true);
                    }
                }
                Said::Overlay => self.over.asked.set(true),
            }
        }
    }

    /// Starts what is around the game, for the compositor that listens as `display`.
    fn surround(&self, display: &str) {
        let scale = front::scale(&self.frontend.appearance().window());
        let plan = match surround::plan(display, scale.unwrap_or(1.0)) {
            Ok(plan) => plan,
            Err(error) => return tracing::error!("nothing is around the game: {error:#}"),
        };
        let (report, reports) = reporter();
        self.over.around.replace(Some(Around {
            running: self.supervisor.start(&plan, report),
            reports,
            decor: RefCell::default(),
            overlay: RefCell::default(),
            has_focus: Cell::default(),
            is_seen: Cell::default(),
        }));
    }

    /// What is around the game, if that can be seen.
    pub(super) fn around(&self) -> Option<Ref<'_, Around>> {
        let around = Ref::filter_map(self.over.around.borrow(), Option::as_ref).ok()?;
        around.is_seen.get().then_some(around)
    }

    /// Ends that, with the game.
    pub(super) fn end_around(&self) {
        self.drop_overlay();
        if let Some(around) = self.over.around.take() {
            around.running.stop();
        }
    }

    /// Takes in what came from around the game. Returns what was chosen in the overlay.
    pub(super) fn follow_around(&self) -> Vec<Choice> {
        let mut chosen = Vec::new();
        let mut is_over = false;
        if let Some(around) = &*self.over.around.borrow() {
            for report in around.reports.try_iter() {
                match report {
                    Report::Running { .. } => {}
                    Report::Said(line) => match hub_pipe::read(&line) {
                        // What was chosen just before it was closed is too late.
                        Some(surround::Said::Chosen { choice }) if around.has_overlay() => {
                            chosen.push(choice);
                        }
                        Some(surround::Said::Focus { on }) => around.has_focus.set(on),
                        Some(surround::Said::Chosen { .. }) | None => {}
                    },
                    Report::Ended(_) | Report::Failed(_) => {
                        tracing::info!(?report, "nothing is around the game any more");
                        is_over = true;
                    }
                }
            }
        }
        if is_over {
            // The overlay is a window of the desktop from now on.
            let was_open = self.has_overlay();
            self.end_around();
            if was_open {
                self.set_aside(false);
            }
        }
        chosen
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::rc::Rc;

    use super::*;

    fn framed(apart: Option<Apart>, is_shown: bool) -> Framed {
        Framed {
            plan: LaunchPlan::new("compositor"),
            plain: LaunchPlan::new("emulator"),
            apart,
            mode: Mode::Fullscreen,
            played: None,
            since: is_shown.then(Instant::now),
            _awake: Awake::nothing(),
        }
    }

    #[test]
    fn only_what_was_never_seen_is_started_again() {
        let again = |is_shown, report| framed(None, is_shown).end(&report).is_some();
        assert!(again(false, Report::Ended(Ended::Exited(1))));
        assert!(again(false, Report::Ended(Ended::Crashed(11))));
        let missing = || LaunchError::NotFound("hub-compositor".into());
        assert!(again(false, Report::Failed(missing())));
        // The user left it, or their own script refused.
        for report in [
            Report::Ended(Ended::Exited(0)),
            Report::Ended(Ended::Stopped),
            Report::Failed(LaunchError::Script),
        ] {
            assert!(!again(false, report));
        }
        assert!(!again(true, Report::Ended(Ended::Crashed(11))));
    }

    /// Something that runs, and counts how often it is stopped.
    struct Counted(Rc<Cell<u32>>);

    impl Running for Counted {
        fn stop(&self) {
            self.0.set(self.0.get() + 1);
        }
        fn hold(&self, _: bool) {}
        fn say(&self, _: String) {}
    }

    #[test]
    fn a_program_of_the_system_is_started_once_the_compositor_is_ready() {
        let apart = Apart {
            socket: "/run/a".into(),
            is_ready: false,
            beside: None,
        };
        let mut framed = framed(Some(apart), false);
        assert!(framed.waits() && !framed.holds() && framed.hears_key());
        assert!(framed.player_to_start().is_none());
        framed.apart.as_mut().unwrap().is_ready = true;
        let plan = framed.player_to_start().unwrap();
        assert_eq!(plan.program(), Path::new("emulator"));
        let display = ("WAYLAND_DISPLAY".into(), "/run/a".into());
        assert!(plan.env_slice().contains(&display));
        assert!(framed.player_to_start().is_none());
        let stops = Rc::new(Cell::new(0));
        framed.keep(Box::new(Counted(stops.clone())), reporter().1);
        assert!(!framed.waits());
        // It ended at once and was not seen, so the desktop is tried.
        let again = framed.end(&Report::Ended(Ended::Exited(1)));
        assert_eq!(again, Some(LaunchPlan::new("emulator")));
        assert_eq!(stops.get(), 1);
    }

    #[test]
    fn what_the_desktop_showed_is_not_started_again() {
        let stops = Rc::new(Cell::new(0));
        let long_ago = Instant::now().checked_sub(2 * FAILS_WITHIN).unwrap();
        let beside: Box<dyn Running> = Box::new(Counted(stops.clone()));
        let framed = framed(
            Some(Apart {
                socket: "/run/a".into(),
                is_ready: false,
                beside: Some((beside, reporter().1, long_ago)),
            }),
            false,
        );
        assert!(!framed.hears_key());
        assert_eq!(framed.end(&Report::Ended(Ended::Exited(1))), None);
        assert_eq!(stops.get(), 1);
    }
}
