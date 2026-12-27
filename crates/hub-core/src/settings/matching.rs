//! The pages of a menu on which the user says which entry of a service is meant.

use crate::edits::Target;
use crate::matches::{Candidate, Match, Question, Service};

use super::{Action, Input, Page, Row, SettingsPages, SettingsRequest};

/// A service that can have an entry for what the menu is about.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Matching {
    pub(crate) service: Service,
    /// What to look for there, unless the user says otherwise.
    pub(crate) name: String,
    /// What the user said it is.
    pub(crate) chosen: Option<Match>,
}

/// What a service was asked, and what came of it as soon as something has.
pub(super) struct Asked {
    pub(super) question: Question,
    pub(super) answer: Option<Result<Vec<Candidate>, String>>,
}

/// The rows above those for the entries.
const ABOVE: usize = 3;

impl SettingsPages {
    /// The services to choose an entry of. Without lookups there are none.
    pub(super) fn matching(&self) -> impl Iterator<Item = &Matching> {
        let preferences = &self.preferences;
        let subject = self.subject.iter().filter(|_| preferences.online);
        let all = subject.flat_map(|subject| &subject.matching);
        all.filter(|matching| {
            let service = matching.service;
            !service.needs_key() || preferences.keys.contains(&service)
        })
    }

    pub(super) fn matching_rows(&self) -> Vec<Row> {
        let texts = &self.texts().matching;
        let rows = self.matching().map(|matching| {
            let chosen = match &matching.chosen {
                None => texts.automatic,
                Some(Match::Nothing) => texts.nothing,
                Some(Match::Entry(entry)) => &entry.title,
            };
            Row::new(matching.service.name(), Action::Ask(matching.service)).value(chosen)
        });
        rows.collect()
    }

    /// What there is to choose from for `service`.
    pub(super) fn match_rows(&self, service: Service) -> Vec<Row> {
        let texts = &self.texts().matching;
        let matching = self.matching().find(|matching| matching.service == service);
        let (Some(matching), Some(target), Some(asked)) = (matching, self.target(), &self.asked)
        else {
            return Vec::new();
        };
        let choose =
            |to: Option<Match>| Action::Finish(SettingsRequest::Match(target.clone(), service, to));
        let type_name = Action::Open(Page::Text(Input::Match(service)));
        let mut rows = vec![
            Row::new(texts.search_for, type_name).value(&asked.question.name),
            Row::new(texts.automatic, choose(None)).chosen(matching.chosen.is_none()),
            Row::new(texts.nothing, choose(Some(Match::Nothing)))
                .chosen(matching.chosen == Some(Match::Nothing)),
        ];
        let candidates = asked.answer.iter().flatten().flatten();
        rows.extend(candidates.map(|Candidate { entry, about }| {
            let is_used = match &matching.chosen {
                Some(Match::Entry(chosen)) => chosen.id == entry.id,
                _ => false,
            };
            let choose = choose(Some(Match::Entry(entry.clone())));
            Row::new(&entry.title, choose).value(about).chosen(is_used)
        }));
        rows
    }

    /// How the search for entries is going, if there is something to say.
    pub(super) fn match_note(&self) -> String {
        let texts = &self.texts().matching;
        match self.asked.as_ref().map(|asked| &asked.answer) {
            Some(None) => texts.searching.into(),
            Some(Some(Ok(candidates))) if candidates.is_empty() => texts.not_found.into(),
            Some(Some(Err(problem))) => problem.clone(),
            _ => String::new(),
        }
    }

    /// Asks `service` for `name`, or for what it is most likely called there.
    pub(super) fn ask(
        &mut self,
        service: Service,
        name: Option<String>,
    ) -> Option<SettingsRequest> {
        let matching = self
            .matching()
            .find(|matching| matching.service == service)?;
        let question = Question {
            target: self.target()?.clone(),
            service,
            name: name.unwrap_or_else(|| matching.name.clone()),
        };
        self.asked = Some(Asked {
            question: question.clone(),
            answer: None,
        });
        Some(SettingsRequest::Candidates(question))
    }

    /// Shows what a service answered, if that is still what the user wants to know. Focus
    /// goes to the first entry, unless it was moved meanwhile.
    pub(crate) fn set_candidates(
        &mut self,
        question: &Question,
        answer: Result<Vec<Candidate>, String>,
    ) {
        let Some(asked) = &mut self.asked else { return };
        if asked.question != *question || asked.answer.is_some() {
            return;
        }
        let some = answer.as_ref().is_ok_and(|answer| !answer.is_empty());
        asked.answer = Some(answer);
        if let Some((Page::Match(_), focused @ 0)) = self.pages.last_mut()
            && some
        {
            *focused = ABOVE;
        }
    }

    /// The name that was looked for.
    pub(super) fn asked_name(&self) -> String {
        let asked = self.asked.as_ref();
        asked.map_or(String::new(), |asked| asked.question.name.clone())
    }

    fn target(&self) -> Option<&Target> {
        Some(&self.subject.as_ref()?.target)
    }
}
