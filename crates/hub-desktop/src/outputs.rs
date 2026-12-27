//! What sound can be played on. Only the music-player knows what the system calls that.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::mpsc::channel;

use hub_core::Output;
use hub_players::music;
use hub_traits::{Ended, Report, Supervisor};

use crate::LOOK_EVERY;
use crate::session::Session;

/// The devices.
pub struct Outputs {
    session: Rc<Session>,
    supervisor: Rc<dyn Supervisor>,
    /// Nothing until somebody looked.
    found: RefCell<Option<Vec<Output>>>,
    timer: slint::Timer,
    this: Weak<Self>,
}

impl Outputs {
    pub fn new(session: Rc<Session>, supervisor: Rc<dyn Supervisor>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            session,
            supervisor,
            found: RefCell::default(),
            timer: slint::Timer::default(),
            this: this.clone(),
        })
    }

    /// Those that were there when somebody looked last.
    pub fn found(&self) -> Option<Vec<Output>> {
        self.found.borrow().clone()
    }

    /// Has the music-player say what there is, and does `then` once it did.
    pub fn look(&self, then: impl Fn() + 'static) {
        let plan = self.session.players().music.devices_plan();
        let (sender, reports) = channel();
        let report = move |report| {
            // The settings may not be there any more.
            let _ = sender.send(report);
        };
        // It is over by itself.
        self.supervisor.start(&plan, Box::new(report));
        let this = self.this.clone();
        let mut lines = Vec::new();
        let poll = move || {
            let Some(outputs) = this.upgrade() else {
                return;
            };
            let over = reports.try_iter().find_map(|report| match report {
                Report::Running { .. } => None,
                Report::Said(line) => {
                    lines.push(line);
                    None
                }
                Report::Ended(Ended::Exited(0)) => {
                    let lines = lines.iter().map(|line| &**line);
                    Some(music::outputs(lines).unwrap_or_default())
                }
                Report::Ended(_) | Report::Failed(_) => {
                    tracing::warn!(?report, "nobody knows what can be played on");
                    Some(Vec::new())
                }
            });
            if let Some(found) = over {
                outputs.timer.stop();
                outputs.found.replace(Some(found));
                then();
            }
        };
        self.timer
            .start(slint::TimerMode::Repeated, LOOK_EVERY, poll);
    }
}
