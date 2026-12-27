//! Where content comes from: its folders, what is looked up about it online, and what is left
//! out of it.

use crate::library::ContentKind;
use crate::matches::Service;

use super::{Action, FolderUse, Input, Page, Row, SettingsPages, SettingsRequest, ViewControl};

impl SettingsPages {
    pub(super) fn library(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let folders = ContentKind::ALL.map(|kind| {
            let label = (self.texts().kinds)(kind);
            self.folders_row(label, FolderUse::Content(kind))
        });
        let files = Row::new(texts.files, Action::Request(SettingsRequest::OpenFiles));
        let rescan = Action::Request(SettingsRequest::Rescan);
        let rescan =
            Row::new(texts.rescan, rescan).value(if self.scanning { texts.scanning } else { "" });
        let online = Row::new(texts.online, Action::Open(Page::Online)).value(self.is_online());
        let hidden = self.hidden_items().len();
        let hidden = (hidden > 0).then(|| {
            Row::new(texts.hidden_items, Action::Open(Page::Hidden)).value(hidden.to_string())
        });
        let collections = self.hidden_collections();
        let collections = (collections > 0).then(|| {
            let open = Action::Open(Page::HiddenCollections);
            Row::new(texts.hidden_collections, open).value(collections.to_string())
        });
        let rows = folders.into_iter().chain([files, rescan, online]);
        rows.chain(hidden).chain(collections).collect()
    }

    /// The row that opens the folders for `of`.
    pub(super) fn folders_row(&self, label: &str, of: FolderUse) -> Row {
        let count = (self.texts().settings.folder_count)(self.paths(of).len());
        Row::new(label, Action::Open(Page::Folders(of))).value(count)
    }

    fn is_online(&self) -> &'static str {
        let texts = &self.texts().settings;
        if self.preferences.online {
            texts.on
        } else {
            texts.off
        }
    }

    /// Whether metadata is looked up online, and the keys for that, in the order of the tabs.
    pub(super) fn online(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let toggle = Action::Request(SettingsRequest::Online(!self.preferences.online));
        let toggle =
            Row::new(texts.online, toggle).control(ViewControl::Switch(self.preferences.online));
        let services = ContentKind::ALL.into_iter().flat_map(|kind| {
            let services = Service::ALL.into_iter();
            services.filter(move |service| service.needs_key() && service.kind() == kind)
        });
        let keys = services.map(|service| {
            let open = Action::Open(Page::Text(Input::Key(service)));
            let set = self.preferences.keys.contains(&service);
            Row::new((texts.key_for)(service.name()), open).value(if set {
                texts.key_set
            } else {
                texts.not_set
            })
        });
        std::iter::once(toggle).chain(keys).collect()
    }

    /// The hidden items, to be shown again.
    pub(super) fn hidden_items(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let kinds = ContentKind::ALL.into_iter();
        let items: Vec<_> = kinds
            .flat_map(|kind| self.preferences.hidden.of(kind))
            .collect();
        let rows = items.iter().map(|item| {
            let same = items.iter().filter(|other| other.title == item.title);
            // Such as the discs of a game.
            let label = match item.path.file_name() {
                Some(name) if same.count() > 1 => name.to_string_lossy().into_owned(),
                _ => item.title.clone(),
            };
            let show = Action::Request(SettingsRequest::Show(item.id));
            Row::new(label, show).value(texts.show_again)
        });
        rows.collect()
    }
}
