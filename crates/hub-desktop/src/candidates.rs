//! Asking online services what an item or a collection could be, in the background
//! (ADR-0031).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use anyhow::{Context, Result};
use hub_core::{Candidate, Question};
use hub_metadata::{Network, Pace, Search, Settings};

use crate::http::DesktopHttp;

/// The number of a question, the question, and for a game its console.
type Ask = (u64, Question, Option<String>);
/// What came of it, or why nothing did.
type Answer = (Question, Result<Vec<Candidate>, String>);

/// A thread that answers the latest question.
///
/// Dropping this stops it: after a request in progress, nothing more is sent to any
/// service.
pub struct Candidates {
    questions: Sender<Ask>,
    answers: Receiver<Answer>,
    /// The number of the only question still of interest.
    latest: Arc<AtomicU64>,
}

impl Drop for Candidates {
    fn drop(&mut self) {
        self.latest.fetch_add(1, Ordering::Relaxed);
    }
}

impl Candidates {
    /// Gets ready to ask the services `settings` allow, at the `pace` of the lookups.
    pub fn start(settings: Settings, pace: Arc<Pace>) -> Result<Self> {
        let (questions, asked) = channel::<Ask>();
        let (sender, answers) = channel();
        let latest = Arc::new(AtomicU64::new(0));
        let current = latest.clone();
        std::thread::Builder::new()
            .name("candidates".into())
            .spawn(move || {
                let http = DesktopHttp::new();
                let mut search = Search::new(&settings);
                while let Ok((number, question, system)) = asked.recv() {
                    let outdated = || current.load(Ordering::Relaxed) != number;
                    let network = Network {
                        http: &http,
                        pace: pace.clone(),
                        pause: &std::thread::sleep,
                        cancelled: &outdated,
                    };
                    let Question { service, name, .. } = &question;
                    let answer = search.candidates(*service, name, system.as_deref(), &network);
                    if outdated() {
                        continue;
                    }
                    let answer = answer.map_err(|error| {
                        tracing::warn!(service = service.name(), %error, "nothing to choose from");
                        error.to_string()
                    });
                    if sender.send((question, answer)).is_err() {
                        return;
                    }
                }
            })
            .context("starting the search for entries")?;
        Ok(Self {
            questions,
            answers,
            latest,
        })
    }

    /// Asks `question`, which for a game is about one for `system`, in place of those not
    /// yet answered.
    pub fn ask(&self, question: Question, system: Option<String>) {
        let number = self.latest.fetch_add(1, Ordering::Relaxed) + 1;
        // Without the thread there is no answer either.
        let _ = self.questions.send((number, question, system));
    }

    /// An answer, if there is one that was not taken yet.
    pub fn poll(&self) -> Option<Answer> {
        self.answers.try_iter().last()
    }
}
