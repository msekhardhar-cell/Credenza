//! Covers of comics that have no image beside them. The comic-reader makes them from the first
//! page, in the background; Hub itself opens no page (ADR-0036).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::UNIX_EPOCH;

use hub_core::{ContentKind, ItemId, Library, Metadata};
use hub_traits::{Ended, LaunchPlan, Report, Running, Supervisor};

/// A cover that is not there yet.
#[derive(PartialEq, Debug)]
pub struct Wanted {
    id: ItemId,
    pub comic: PathBuf,
    /// Where it will be.
    pub cover: PathBuf,
}

/// Gives comics in `library` the covers that were made before, in the folder `covers`. Also
/// returns those that are to be made.
pub fn fill(library: &Library, covers: &Path) -> (Library, Vec<Wanted>) {
    let mut wanted = Vec::new();
    let items = library.items().iter().map(|item| {
        if item.kind() != ContentKind::Comic || item.metadata.cover.is_some() {
            return item.clone();
        }
        // A comic that was changed can have another cover.
        let changed = std::fs::metadata(&item.source).and_then(|file| file.modified());
        let changed = changed
            .ok()
            .and_then(|at| at.duration_since(UNIX_EPOCH).ok());
        let changed = changed.unwrap_or_default().as_secs();
        let cover = covers.join(format!("{:016x}-{changed}.jpg", item.id.get()));
        if cover.is_file() {
            let cover = Some(cover);
            return item.clone().with(&Metadata {
                cover,
                ..Metadata::default()
            });
        }
        wanted.push(Wanted {
            id: item.id,
            comic: item.source.clone(),
            cover,
        });
        item.clone()
    });
    let playlists = library.playlists().to_vec();
    let library = Library::from_items(items.collect())
        .with_playlists(playlists)
        .with_about(library.about().clone());
    remove_outdated(covers, &wanted);
    (library, wanted)
}

/// Removes the covers these comics had before they were changed.
fn remove_outdated(covers: &Path, wanted: &[Wanted]) {
    let Ok(files) = std::fs::read_dir(covers) else {
        return; // None was ever made.
    };
    let begins = |cover: &Path| Some(cover.file_name()?.to_str()?.split_once('-')?.0.to_string());
    let changed: Vec<_> = wanted.iter().map(|one| begins(&one.cover)).collect();
    for file in files.flatten() {
        let path = file.path();
        let of = begins(&path);
        if of.is_some()
            && changed.contains(&of)
            && let Err(error) = std::fs::remove_file(&path)
        {
            tracing::warn!(path = %path.display(), %error, "cannot delete an old cover");
        }
    }
}

/// Covers being made. Dropping this stops it; those that are done stay.
pub struct Making {
    running: Box<dyn Running>,
    reports: Receiver<Report>,
    wanted: Vec<Wanted>,
}

impl Making {
    /// Has `supervisor` carry out `plan`, which makes those that are `wanted`.
    pub fn start(supervisor: &dyn Supervisor, plan: &LaunchPlan, wanted: Vec<Wanted>) -> Self {
        tracing::info!(count = wanted.len(), "making covers of comics");
        let (sender, reports) = channel();
        let report = move |report| {
            // Nobody waits for them any more, perhaps.
            let _ = sender.send(report);
        };
        Self {
            running: supervisor.start(plan, Box::new(report)),
            reports,
            wanted,
        }
    }

    /// The covers made since the last call, and whether those were the last.
    pub fn poll(&mut self) -> (HashMap<ItemId, PathBuf>, bool) {
        // Before looking for files, or the last ones could be missed.
        let is_over = self.reports.try_iter().any(|report| match report {
            Report::Running { .. } | Report::Said(_) => false,
            Report::Ended(ended) => {
                if ended != Ended::Exited(0) {
                    tracing::warn!(?ended, "covers of comics are missing");
                }
                true
            }
            Report::Failed(error) => {
                tracing::warn!(%error, "no covers of comics");
                true
            }
        });
        let made = self.wanted.extract_if(.., |one| one.cover.is_file());
        (made.map(|one| (one.id, one.cover)).collect(), is_over)
    }
}

impl Drop for Making {
    fn drop(&mut self) {
        self.running.stop();
    }
}

#[cfg(test)]
mod tests {
    use hub_core::{Group, ItemDetails, LibraryItem};

    use hub_core::Playlist;

    use super::*;

    #[test]
    fn covers_are_made_once_until_a_comic_changes() {
        let dir = std::env::temp_dir().join(format!("hub-covers-{}", std::process::id()));
        let covers = dir.join("covers");
        std::fs::create_dir_all(&covers).unwrap();
        let comic = |name: &str| {
            let details = ItemDetails::Comic {
                series: None,
                number: None,
            };
            let path = dir.join(name);
            std::fs::write(&path, "").unwrap();
            LibraryItem::new(name, path, None, details)
        };
        let own = Metadata {
            cover: Some("/own.jpg".into()),
            ..Metadata::default()
        };
        let library = Library::from_items(vec![comic("a.cbz"), comic("b.cbz").with(&own)]);
        let library = library.with_playlists(vec![Playlist {
            name: "Mix".into(),
            file: "/m/Mix.m3u".into(),
            tracks: Vec::new(),
        }]);
        let library = library.with_about([(Group::Movies, own.clone())].into());
        let (same, wanted) = fill(&library, &covers);
        assert_eq!(same, library);
        assert_eq!(wanted.len(), 1);
        std::fs::write(&wanted[0].cover, "").unwrap();
        let (filled, none) = fill(&library, &covers);
        let of = |library: &Library, index: usize| library.items()[index].metadata.cover.clone();
        assert_eq!(of(&filled, 0), Some(wanted[0].cover.clone()));
        assert_eq!((of(&filled, 1), none), (own.cover, vec![]));

        let file = std::fs::File::options().write(true).open(&wanted[0].comic);
        file.unwrap().set_modified(UNIX_EPOCH).unwrap();
        let (_, again) = fill(&library, &covers);
        assert_eq!(again.len(), 1);
        assert_ne!(again[0].cover, wanted[0].cover);
        assert!(!wanted[0].cover.exists(), "the old one is gone");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
