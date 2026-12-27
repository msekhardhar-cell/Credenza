//! What online services know about the library: filled in on its own, or asked for by the user.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Instant;

use hub_core::Question;
use hub_metadata::{Pace, Settings};

use crate::candidates::Candidates;
use crate::enrichment::Enrichment;
use crate::session::Session;
use crate::storage::Storage;
use crate::{LOOK_EVERY, SHOW_FOUND_EVERY};

/// The lookups that run, if any.
pub struct Lookups {
    session: Rc<Session>,
    storage: Rc<Storage>,
    /// Where images are kept.
    artwork: PathBuf,
    /// Whether and how to go online.
    settings: RefCell<Settings>,
    /// When services were asked last, by whatever part of Hub.
    pace: Arc<Pace>,
    /// Shows what is found; without one there are no lookups.
    timer: RefCell<Option<slint::Timer>>,
    /// Whether what earlier lookups found is still being read from the cache.
    reading_cache: Cell<bool>,
    /// Asks services what something could be, once the user has wanted to know.
    candidates: RefCell<Option<Candidates>>,
    candidates_timer: slint::Timer,
    this: Weak<Self>,
}

impl Lookups {
    /// None yet. Images they find are kept in the folder `artwork`.
    pub fn new(session: Rc<Session>, storage: Rc<Storage>, artwork: PathBuf) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            session,
            storage,
            artwork,
            settings: RefCell::default(),
            pace: Arc::default(),
            timer: RefCell::default(),
            reading_cache: Cell::default(),
            candidates: RefCell::default(),
            candidates_timer: slint::Timer::default(),
            this: this.clone(),
        })
    }

    /// Stops what goes on for the library, which is about to be another one, and goes by
    /// `settings` from now on.
    pub fn stop(&self, settings: Settings) {
        self.settings.replace(settings);
        self.timer.replace(None);
    }

    /// Goes by `settings` when asked what something could be, and in the next lookups.
    pub fn set(&self, settings: Settings) {
        // It asks by the settings it began with.
        self.candidates_timer.stop();
        self.candidates.replace(None);
        self.settings.replace(settings);
    }

    /// Whether the cache is still being read.
    pub fn is_reading_cache(&self) -> bool {
        self.reading_cache.get()
    }

    /// Looks up online what the library lacks, if the user has enabled that, instead
    /// of what was being looked up before.
    pub fn start(&self) {
        self.timer.replace(None);
        self.reading_cache.set(false);
        let settings = self.settings.borrow().clone();
        if !settings.online {
            return;
        }
        let library = self.session.library_for_lookups();
        let matches = self.storage.matches.borrow().clone();
        let (store, artwork) = (self.storage.store.clone(), self.artwork.clone());
        let wanted = (library, matches);
        let enrichment =
            match Enrichment::start(wanted, settings, self.pace.clone(), store, artwork) {
                Ok(enrichment) => enrichment,
                Err(error) => {
                    tracing::error!("no online metadata: {error:#}");
                    return;
                }
            };
        self.reading_cache.set(true);
        let this = self.this.clone();
        let timer = slint::Timer::default();
        let mut found = HashMap::new();
        let mut shown = Instant::now();
        timer.start(slint::TimerMode::Repeated, LOOK_EVERY, move || {
            let Some(lookups) = this.upgrade() else {
                return;
            };
            enrichment.poll(&mut found);
            // What is cached is shown at once, and all together.
            let cache_read = lookups.reading_cache.get() && enrichment.cache_read();
            let due = !lookups.reading_cache.get() && shown.elapsed() >= SHOW_FOUND_EVERY;
            if !cache_read && !due {
                return;
            }
            if cache_read || !found.is_empty() {
                // With the cache comes everything that is known by now.
                let found = std::mem::take(&mut found);
                lookups.session.found(found, cache_read);
            }
            shown = Instant::now();
            lookups.reading_cache.set(false);
        });
        self.timer.replace(Some(timer));
    }

    /// Asks a service what something could be, and shows the answer when there is one.
    pub fn ask(&self, question: Question) {
        let settings = self.settings.borrow().clone();
        if !settings.online {
            return;
        }
        let mut candidates = self.candidates.borrow_mut();
        if candidates.is_none() {
            match Candidates::start(settings, self.pace.clone()) {
                Ok(started) => *candidates = Some(started),
                Err(error) => {
                    self.session
                        .set_candidates(&question, Err(error.to_string()));
                    return;
                }
            }
        }
        if let Some(candidates) = &*candidates {
            let system = self.session.system_of(&question.target);
            candidates.ask(question.clone(), system);
        }
        let this = self.this.clone();
        let poll = move || {
            let Some(lookups) = this.upgrade() else {
                return;
            };
            let candidates = lookups.candidates.borrow();
            if let Some((answered, answer)) = candidates.as_ref().and_then(Candidates::poll) {
                lookups.session.set_candidates(&answered, answer);
                if answered == question {
                    lookups.candidates_timer.stop();
                }
            }
        };
        self.candidates_timer
            .start(slint::TimerMode::Repeated, LOOK_EVERY, poll);
    }
}
