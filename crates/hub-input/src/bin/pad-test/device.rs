//! What a pretended gamepad does whichever way it is connected.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::model::{Held, Model};

/// A gamepad that its connection and the one who presses its buttons both have.
#[derive(Clone)]
pub struct Shared(Arc<Mutex<Device>>);

pub struct Device {
    pub model: Box<dyn Model>,
    held: Held,
    /// Whether it reports all the time, and not only what is new.
    steady: bool,
    reports: VecDeque<Vec<u8>>,
}

impl Shared {
    pub fn pace(&self) -> Duration {
        self.lock().model.pace()
    }

    pub fn new(mut model: Box<dyn Model>, steady: bool) -> Self {
        let reports = model.connected().into();
        let held = Held::default();
        Self(Arc::new(Mutex::new(Device {
            model,
            held,
            steady,
            reports,
        })))
    }

    pub fn lock(&self) -> MutexGuard<'_, Device> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Device {
    /// Holds this and nothing else.
    pub fn hold(&mut self, held: Held) {
        if !self.steady {
            self.reports.extend(self.model.changed(&held));
        }
        self.held = held;
    }

    pub fn told(&mut self, data: &[u8]) {
        let answers = self.model.told(data);
        self.reports.extend(answers);
    }

    /// What it reports whatever is new.
    pub fn state(&mut self) -> Vec<u8> {
        self.model.report(&self.held)
    }

    /// The next thing it reports, if it has anything to say.
    pub fn next_report(&mut self) -> Option<Vec<u8>> {
        let next = self.reports.pop_front();
        next.or_else(|| self.steady.then(|| self.state()))
    }
}
