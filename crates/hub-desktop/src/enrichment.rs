//! Online metadata lookups in the background (ADR-0018).

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use hub_core::{ItemId, Library, Matches, Metadata};
use hub_metadata::{Env, Network, Pace, Settings, Update};
use hub_store::Store;

use crate::fs::DesktopFs;
use crate::http::DesktopHttp;

/// When to delete answers and images that no lookup has refreshed. TMDB's terms allow
/// keeping its data for six months at most.
const KEEP_FOR: Duration = Duration::from_secs(180 * 24 * 60 * 60);

/// Lookups running on their own threads.
///
/// Dropping this stops them: after the lookup in progress, nothing more is sent to
/// any service.
pub struct Enrichment {
    updates: Receiver<Update>,
    cancelled: Arc<AtomicBool>,
    cache_read: Cell<bool>,
}

impl Drop for Enrichment {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl Enrichment {
    /// Starts looking up what `library` lacks, following `matches` and keeping answers in `store` and images in
    /// `artwork`.
    pub fn start(
        (library, matches): (Library, Matches),
        settings: Settings,
        pace: Arc<Pace>,
        store: Arc<Store>,
        artwork: PathBuf,
    ) -> Result<Self> {
        let (sender, updates) = channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        std::thread::Builder::new()
            .name("metadata".into())
            .spawn(move || {
                let now = SystemTime::now().duration_since(UNIX_EPOCH);
                let env = Env {
                    network: Network {
                        http: &DesktopHttp::new(),
                        pace,
                        pause: &std::thread::sleep,
                        cancelled: &|| stop.load(Ordering::Relaxed),
                    },
                    fs: &DesktopFs::new(),
                    answers: &*store,
                    artwork: &artwork,
                    now: now.unwrap_or_default().as_secs(),
                };
                hub_metadata::enrich(&library, &matches, &settings, &env, &sender);
            })
            .context("starting the metadata lookup")?;
        Ok(Self {
            updates,
            cancelled,
            cache_read: Cell::new(false),
        })
    }

    /// Adds to `found` what has been found since the last call.
    pub fn poll(&self, found: &mut HashMap<ItemId, Metadata>) {
        for update in self.updates.try_iter() {
            let Update::Found(items, metadata) = update else {
                self.cache_read.set(true);
                continue;
            };
            for id in items {
                // An item can get several: a game's facts and its artwork come
                // separately, and a cached result may be followed by a new one.
                let earlier = found.insert(id, (*metadata).clone());
                if let (Some(earlier), Some(newest)) = (earlier, found.get_mut(&id)) {
                    newest.fill(&earlier);
                }
            }
        }
    }

    /// Whether [`poll`](Self::poll) has got to the end of what was cached.
    pub fn cache_read(&self) -> bool {
        self.cache_read.get()
    }
}

/// Deletes what services answered, and their images in `artwork`, when older than
/// [`KEEP_FOR`], whether or not lookups are still enabled.
pub fn purge(store: &Store, artwork: &Path) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let oldest = now.unwrap_or_default().saturating_sub(KEEP_FOR);
    store.forget_answers(oldest.as_secs());

    let Ok(entries) = std::fs::read_dir(artwork) else {
        return; // Never created.
    };
    let expired = entries.flatten().filter(|entry| {
        let modified = entry.metadata().and_then(|metadata| {
            // Not the user's own images, which are in a directory in there.
            if metadata.is_file() {
                metadata.modified()
            } else {
                Err(std::io::ErrorKind::IsADirectory.into())
            }
        });
        modified.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEEP_FOR))
    });
    for entry in expired {
        if let Err(error) = std::fs::remove_file(entry.path()) {
            tracing::warn!(path = %entry.path().display(), %error, "cannot delete an old image");
        }
    }
}

#[cfg(test)]
mod tests {
    use hub_traits::{Answers, KeptAnswer};

    use super::*;

    #[test]
    fn updates_to_one_item_are_merged() {
        let details = hub_core::ItemDetails::Game {
            system: "SNES".into(),
            region: None,
        };
        let game = hub_core::LibraryItem::new("A", "/a", None, details);
        let id = Library::from_items(vec![game]).items()[0].id;
        let (sender, receiver) = channel();
        let facts = Metadata {
            year: Some(1998),
            ..Metadata::default()
        };
        let art = Metadata {
            cover: Some("/a.png".into()),
            ..Metadata::default()
        };
        sender.send(Update::Found(vec![id], facts.into())).unwrap();
        sender.send(Update::Found(vec![id], art.into())).unwrap();
        let enrichment = Enrichment {
            updates: receiver,
            cancelled: Arc::default(),
            cache_read: Cell::default(),
        };
        let mut found = HashMap::new();
        enrichment.poll(&mut found);
        assert_eq!(found[&id].year, Some(1998));
        assert_eq!(found[&id].cover, Some("/a.png".into()));
    }

    #[test]
    fn only_old_images_and_answers_are_purged() {
        let dir = std::env::temp_dir().join(format!("hub-purge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (old, new) = (dir.join("old.png"), dir.join("new.png"));
        std::fs::write(&new, "").unwrap();
        let file = std::fs::File::create(&old).unwrap();
        file.set_modified(SystemTime::now() - KEEP_FOR - Duration::from_secs(60))
            .unwrap();

        let store = Store::in_memory().unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        for (key, time) in [("old", now - KEEP_FOR * 2), ("new", now)] {
            let answer = KeptAnswer {
                fetched: time.as_secs(),
                text: String::new(),
            };
            store.keep_answer(key, answer).unwrap();
        }

        purge(&store, &dir);
        let left = (old.exists(), new.exists());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(left, (false, true));
        let kept = store.answers(vec!["old".into(), "new".into()]);
        assert!(kept[0].is_none() && kept[1].is_some());
    }
}
