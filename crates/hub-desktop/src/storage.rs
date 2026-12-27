//! The database, and what could not be stored in it.

use std::cell::RefCell;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use hub_core::{
    Collections, Edits, Emulator, Favorites, Hidden, Layout, Matches, Players, Progress, Texts,
};
use hub_store::{KeptField, OpenError, Settings, Store, StoreError};

/// The open database, and what is needed from it at the start. That is read while opening it,
/// when there is still something to be done about damage.
pub struct Storage {
    pub store: Arc<Store>,
    pub settings: RefCell<Settings>,
    /// As they were at the start.
    pub favorites: Favorites,
    /// The user's collections, as they were at the start.
    pub collections: Collections,
    /// How far the user is with each item, as it was at the start.
    pub progress: Progress,
    /// How players are set up now. Changed with the store.
    pub players: RefCell<Players>,
    /// The emulators the user added. Changed with the store.
    pub emulators: RefCell<Vec<Emulator>>,
    /// What the user entered about items. Changed with the store.
    pub edits: RefCell<Edits>,
    /// Which entries of services the user chose. Changed with the store.
    pub matches: RefCell<Matches>,
    /// The items the user does not want to see. Changed with the store.
    pub hidden: RefCell<Hidden>,
    /// Where the buttons of gamepads are that the user assigned, each after the model, as it
    /// was at the start.
    pub gamepads: Vec<(String, String)>,
    /// What the user changed about themes, as it was at the start.
    pub theme_fields: Vec<KeptField>,
    failures: Receiver<String>,
}

impl Storage {
    /// The words of the interface, in the language that is chosen.
    pub fn texts(&self) -> &'static Texts {
        let language = self.settings.borrow().language();
        language.unwrap_or_default().texts()
    }

    /// Opens the database at `path`, creating it if it is missing. The images the user
    /// chose are in `images`.
    pub fn open(path: &Path, images: &Path) -> Result<Self, OpenError> {
        let (sender, failures) = channel();
        let store = Store::open(path, move |error: &StoreError| {
            tracing::error!(%error, "cannot store a change");
            let _ = sender.send(error.to_string());
        });
        let storage = Self::new(store?, images, failures)?;
        tracing::info!(path = %path.display(), "database open");
        Ok(storage)
    }

    /// Keeps things only until it is dropped.
    pub fn in_memory() -> Result<Self, OpenError> {
        let (_, failures) = channel();
        Self::new(Store::in_memory()?, Path::new(""), failures)
    }

    fn new(store: Store, images: &Path, failures: Receiver<String>) -> Result<Self, OpenError> {
        let store = Arc::new(store);
        let mut settings = Settings::load(store.clone())?;
        let favorites = store.favorites()?;
        let progress = store.progress()?;
        let players = store.players()?;
        let emulators = store.emulators()?;
        let matches = store.matches()?;
        let hidden = store.hidden()?;
        let gamepads = store.gamepad_mappings()?;
        let theme_fields = store.theme_fields()?;
        let mut edits = store.edits(images)?;
        // Then what was found is shown, as if there had never been another.
        for image in edits.forget_images(|image| !image.is_file()) {
            tracing::warn!(path = %image.display(), "an image the user chose is gone");
        }
        let mut collections = store.collections()?;
        if let Some(views) = settings.views() {
            let texts = settings.language().unwrap_or_default().texts();
            let layout = settings.layout().unwrap_or_else(Layout::standard);
            let (all, arranged) =
                collections
                    .clone()
                    .with_views(&views, &edits, layout.clone(), texts);
            if all != collections {
                store.set_collections(&all);
            }
            if arranged != layout {
                settings.set_layout(&arranged);
            }
            // At last, for it to be done again if this is as far as it came.
            settings.forget_views();
            collections = all;
        }
        Ok(Self {
            store,
            settings: RefCell::new(settings),
            favorites,
            collections,
            progress,
            players: RefCell::new(players),
            emulators: RefCell::new(emulators),
            edits: RefCell::new(edits),
            matches: RefCell::new(matches),
            hidden: RefCell::new(hidden),
            gamepads,
            theme_fields,
            failures,
        })
    }

    /// Why a change since the last call could not be stored, if one could not.
    pub fn failure(&self) -> Option<String> {
        self.failures.try_iter().last()
    }
}
