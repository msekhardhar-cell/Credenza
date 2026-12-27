//! The menu of a picture or video of the screen (ADR-0064).

use std::path::{Path, PathBuf};

use crate::captures::Capture;

use super::{Action, Page, Row, SettingsPages, SettingsRequest, ViewIcon};

impl SettingsPages {
    /// Shows the menu of `capture`.
    pub(crate) fn open_capture_menu(&mut self, capture: &Capture) {
        self.reset();
        self.capture = Some((capture.title.clone(), capture.path.clone()));
    }

    /// The file the menu showing is about.
    pub(crate) fn menu_capture(&self) -> Option<&Path> {
        self.capture.as_ref().map(|(_, path)| path.as_path())
    }

    pub(super) fn capture_sections(&self) -> Vec<Row> {
        let delete = Action::Open(Page::DeleteCapture);
        vec![Row::new(self.texts().captures.delete, delete).icon(ViewIcon::Delete)]
    }

    /// Whether to delete it. What does no harm comes first.
    pub(super) fn delete_capture(&self) -> Vec<Row> {
        let texts = &self.texts().captures;
        let path = self.menu_capture().map(PathBuf::from);
        let delete = path.map(|path| {
            let delete = Action::Request(SettingsRequest::DeleteCapture(path));
            Row::new(texts.delete, delete).icon(ViewIcon::Delete)
        });
        let keep = Row::new(texts.keep, Action::Leave);
        std::iter::once(keep).chain(delete).collect()
    }
}
