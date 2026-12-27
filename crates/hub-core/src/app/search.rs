//! Looking for something by typing.

use hub_traits::NavInput;

use crate::typing::{Typed, Typing};
use crate::view::Zone;

use super::{AppState, Search};

impl AppState {
    pub(super) fn handle_typing(&mut self, input: NavInput) {
        let Some(search) = &mut self.search else {
            return;
        };
        if input == NavInput::Back {
            self.go_back();
            return;
        }
        match search.typing.handle_input(input) {
            Typed::Nothing => {}
            Typed::Changed => self.run_search(),
            Typed::Done => self.finish_typing(),
        }
    }

    /// Asks what to search the library for, or to change that if there are results.
    pub(super) fn start_search(&mut self) {
        if self.search.is_none() {
            self.search = Some(Search {
                typing: Typing::new(""),
                before: self.open.take(),
            });
            self.run_search();
        }
        self.zone = Zone::Typing;
    }

    /// Lists what the text typed so far is found in, as the list was filtered and sorted.
    pub(super) fn run_search(&mut self) {
        let Some(search) = &self.search else { return };
        let query = self.open.take().map(|open| open.query);
        self.open_query(query.unwrap_or_default().matching(search.typing.text()));
    }

    /// Goes on to the results. Without any, the text is still to be changed; without
    /// text there was nothing to search for.
    pub(super) fn finish_typing(&mut self) {
        if self.is_blank_search() {
            self.go_back();
        } else if !self.entries.is_empty() {
            self.zone = Zone::Grid;
        }
    }

    /// Whether a search has nothing to look for yet.
    pub(super) fn is_blank_search(&self) -> bool {
        let open = self.open.as_ref();
        self.search.is_some() && open.is_some_and(|open| open.query.text().is_empty())
    }
}
