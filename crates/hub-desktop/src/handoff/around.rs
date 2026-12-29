//! Games that the `hub-compositor` shows (ADR-0088), and what Hub has around them: the program of
//! [`surround`].

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use hub_core::Placement;
use hub_display::window::front;
use hub_display::window::overlay::{Choice, Shown};
use hub_players::compositor::{self, Said};
use hub_traits::{Ended, LaunchError, LaunchPlan, NavInput, Report, Running};

use super::{Handoff, reporter};
use crate::awake::Awake;
use crate::programs::own_program;
use crate::surround::{self, Asked, Press};

/// Turns the compositor off if it is `off`: the desktop shows games then, all over the screen.
const VARIABLE: &str = "CREDENZA_COMPOSITOR";

/// Whether games are shown by the compositor, which there is for Linux only.
pub fn compositor_is_on() -> bool {
    cfg!(target_os = "linux") && std::env::var_os(VARIABLE).is_none_or(|value| value != "off")
}

/// How a game is shown.
pub struct Frame {
    pub place: Placement,
    /// What is around it.
    pub picture: Option<PathBuf>,
}

/// A game that the compositor shows, or is about to.
pub(super) struct Framed {
    /// How it is started for the compositor...
    plan: LaunchPlan,
    /// ...and without that.
    plain: LaunchPlan,
    picture: Option<PathBuf>,
    /// Whether it was seen.
    is_shown: bool,
    _awake: Awake,
}

impl Framed {
    pub(super) fn plan(&self) -> &LaunchPlan {
        &self.plan
    }

    /// How to start the player without the compositor, if it never was to be seen with it and it
    /// ended as `report` says.
    pub(super) fn without(self, report: &Report) -> Option<LaunchPlan> {
        let has_failed = match report {
            Report::Ended(Ended::Exited(code)) => *code != 0,
            Report::Ended(Ended::Crashed(_) | Ended::Unknown) => true,
            Report::Failed(error) => !matches!(error, LaunchError::Script),
            Report::Ended(Ended::Stopped) | Report::Running { .. } | Report::Said(_) => false,
        };
        (has_failed && !self.is_shown).then_some(self.plain)
    }
}

/// The program that shows what is around a game.
pub(super) struct Around {
    running: Box<dyn Running>,
    reports: Receiver<Report>,
    /// What the overlay shows, while it is open.
    overlay: RefCell<Option<Shown>>,
    /// Whether that has the focus.
    pub(super) has_focus: Cell<bool>,
}

impl Around {
    fn say(&self, asked: &Asked) {
        if let Some(line) = hub_pipe::line(asked) {
            self.running.say(line);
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

impl Handoff {
    /// Has the player of `title`, by the `plain` plan, shown like `frame` says.
    pub(super) fn frame(&self, title: &str, plain: LaunchPlan, frame: Frame) -> Framed {
        let key = self.storage.settings.borrow().overlay_key();
        let program = own_program(compositor::PROGRAM);
        Framed {
            plan: compositor::show(plain.clone(), &program, frame.place, key),
            plain,
            picture: frame.picture,
            is_shown: false,
            _awake: Awake::keep(title),
        }
    }

    /// Takes in what the compositor said in these `lines`.
    pub(super) fn follow_compositor(&self, framed: &mut Framed, lines: &[String]) {
        for said in lines.iter().filter_map(|line| compositor::read(line)) {
            tracing::debug!(?said, "the compositor");
            match said {
                Said::Listens { display } => self.surround(&display, framed.picture.as_deref()),
                Said::Shown => framed.is_shown = true,
                Said::Overlay => self.over.asked.set(true),
            }
        }
    }

    /// Starts what is around the game, for the compositor that listens as `display`.
    fn surround(&self, display: &str, picture: Option<&std::path::Path>) {
        let scale = front::scale(&self.frontend.appearance().window());
        let plan = match surround::plan(display, picture, scale.unwrap_or(1.0)) {
            Ok(plan) => plan,
            Err(error) => return tracing::error!("nothing is around the game: {error:#}"),
        };
        let (report, reports) = reporter();
        self.over.around.replace(Some(Around {
            running: self.supervisor.start(&plan, report),
            reports,
            overlay: RefCell::default(),
            has_focus: Cell::default(),
        }));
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
    use super::*;

    #[test]
    fn only_what_was_never_seen_is_started_again() {
        let framed = |is_shown| Framed {
            plan: LaunchPlan::new("compositor"),
            plain: LaunchPlan::new("emulator"),
            picture: None,
            is_shown,
            _awake: Awake::nothing(),
        };
        let again = |is_shown, report| framed(is_shown).without(&report).is_some();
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
}
