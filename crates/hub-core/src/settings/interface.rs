//! How Hub itself looks: its language, the screen and the home tab.

use crate::language::Language;

use super::{
    ACCENTS, Action, Page, Row, SIZES, SettingsPages, SettingsRequest, Step, ViewControl, around,
};

impl SettingsPages {
    pub(super) fn interface(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let fullscreen = self.preferences.fullscreen;
        let fill = Action::Request(SettingsRequest::Fullscreen(!fullscreen));
        let fill = Row::new(texts.fullscreen, fill).control(ViewControl::Switch(fullscreen));
        let shelves = &self.preferences.layout.home;
        let shown = shelves.iter().filter(|shelf| !shelf.hidden).count();
        let home =
            Row::new(texts.shelves, Action::Open(Page::Shelves)).value((texts.shelf_count)(shown));
        let captures = self.preferences.captures;
        let capture = Action::Request(SettingsRequest::Captures(!captures));
        let capture = Row::new(texts.captures, capture).control(ViewControl::Switch(captures));
        let by_key = self.preferences.overlay_key;
        let key = Action::Request(SettingsRequest::OverlayKey(!by_key));
        let key = Row::new(texts.overlay_key, key).control(ViewControl::Switch(by_key));
        vec![
            self.languages(0),
            self.size(1),
            self.accent(2),
            fill,
            Row::new(texts.date_time, Action::Open(Page::Time)),
            home,
            capture,
            key,
            Row::new(texts.restart, Action::Request(SettingsRequest::Restart)),
        ]
    }

    /// The setting for the language, which is row `index` of its page.
    fn languages(&self, index: usize) -> Row {
        let texts = &self.texts().settings;
        let choices = around(Language::ALL, self.language());
        self.choice(index, texts.language, choices, SettingsRequest::Language)
            .value(self.language().name())
            .control(ViewControl::Steps)
    }

    /// The setting for the size of the interface, which is row `index` of its page.
    fn size(&self, index: usize) -> Row {
        let size = self.preferences.size;
        let label = self.texts().settings.size;
        let at = SIZES.iter().position(|other| *other == size).unwrap_or(0);
        let ends = (SIZES[at.saturating_sub(1)], SIZES[(at + 1) % SIZES.len()]);
        let mut row = self.choice(index, label, ends, SettingsRequest::Size);
        if at + 1 == SIZES.len() {
            row.right = Some(Step {
                request: SettingsRequest::Size(size),
                focus: index,
            });
        }
        row.value(format!("{size}%")).control(ViewControl::Level {
            at,
            last: SIZES.len() - 1,
        })
    }

    /// The setting for the color of what is on or chosen, which is row `index` of its page.
    fn accent(&self, index: usize) -> Row {
        let accent = self.preferences.accent;
        let label = self.texts().settings.accent;
        let at = ACCENTS.iter().position(|other| *other == accent);
        let choices = around(&ACCENTS, accent);
        self.choice(index, label, choices, SettingsRequest::Accent)
            .control(ViewControl::Colors {
                all: ACCENTS.into(),
                at: at.unwrap_or(0),
            })
    }
}
