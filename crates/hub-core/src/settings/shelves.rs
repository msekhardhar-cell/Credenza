//! Arranging the tabs and the shelves of the home tab.

use crate::layout::{Layout, Section, Selector, Shelf};

use super::{Action, Input, Page, Row, SettingsPages, SettingsRequest, Step, ViewControl};

impl SettingsPages {
    /// What to call `shelf`.
    fn shelf_label(&self, shelf: &Shelf) -> String {
        let shown = Shelf {
            section: self.names.section(&shelf.section),
            ..shelf.clone()
        };
        shown.label(&self.names, self.texts())
    }

    /// A request for the layout `change` makes.
    pub(super) fn arrange(&self, change: impl FnOnce(&mut Layout)) -> SettingsRequest {
        let mut layout = self.preferences.layout.clone();
        change(&mut layout);
        SettingsRequest::Layout(layout)
    }

    /// A request for the shelves `change` makes of all there can be.
    pub(super) fn arrange_shelves(&self, change: impl FnOnce(&mut Vec<Shelf>)) -> SettingsRequest {
        self.arrange(|layout| {
            layout.home = layout.all_shelves();
            change(&mut layout.home);
        })
    }

    pub(super) fn shelves(&self) -> Vec<Row> {
        let texts = self.texts();
        let shelves = self.preferences.layout.all_shelves();
        let count = shelves.len();
        let rows = shelves.into_iter().enumerate().map(|(index, shelf)| {
            let swap = |other: usize| {
                let request = self.arrange_shelves(|shelves| shelves.swap(index, other));
                let focus = other;
                Some(Step { request, focus })
            };
            Row {
                left: index.checked_sub(1).and_then(swap),
                right: Some(index + 1)
                    .filter(|&below| below < count)
                    .and_then(swap),
                ..Row::new(self.shelf_label(&shelf), Action::Open(Page::Shelf(index)))
            }
            .value(if shelf.hidden {
                texts.settings.hidden
            } else {
                texts.settings.shown
            })
        });
        rows.collect()
    }

    /// Everything about the shelf at `index`.
    pub(super) fn shelf(&self, index: usize) -> Vec<Row> {
        let texts = self.texts();
        let shelves = self.preferences.layout.all_shelves();
        let Some(shelf) = shelves.into_iter().nth(index) else {
            return Vec::new();
        };
        let toggle = self.arrange_shelves(|shelves| shelves[index].hidden = !shelf.hidden);
        let toggle = Row::new(texts.settings.show_shelf, Action::Request(toggle))
            .control(ViewControl::Switch(!shelf.hidden));
        let title = Action::Open(Page::Text(Input::ShelfTitle(index)));
        let title = Row::new(texts.settings.shelf_title, title).value(self.shelf_label(&shelf));
        let mut rows = vec![toggle, title];
        // The others are only hidden, as there is no other place to get them back from.
        if matches!(&shelf.section, Section::Groups(Selector::One(_))) {
            let remove = self.arrange_shelves(|shelves| {
                shelves.remove(index);
            });
            rows.push(Row::new(texts.settings.remove, Action::Finish(remove)));
        }
        rows
    }
}
