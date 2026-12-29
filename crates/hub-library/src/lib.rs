//! `hub-library` — build the content library from disk (ADR-0017).
//!
//! [`scan`] walks the configured content directories and turns what it finds
//! into a [`Library`]. Existing collections import as they are: each content
//! type is read through the folder, file-name and metadata conventions its
//! community already uses, and a file with no metadata at all still shows up
//! under its file name.
//!
//! - [`games`] — ES `gamelist.xml`, RetroArch `.lpl`, No-Intro/Redump names.
//! - [`video`] — Kodi `.nfo`, Jellyfin/Plex names.
//! - [`music`] — ID3, Vorbis and MP4 tags, `Artist/Album/NN Title` folders.
//! - [`comics`] — `ComicInfo.xml` inside a CBZ, `Series #NN (Year)` names.
//! - [`about`] — `info.xml` and images of a collection, for all of them.
//!
//! Only metadata is read here; no content is decoded (invariant #3). All I/O
//! goes through the [`FileSystem`] port. Files are untrusted input: a broken
//! one is logged and falls back to its name, and never stops a scan.

#![forbid(unsafe_code)]

pub mod about;
mod art;
pub mod comics;
pub mod games;
pub mod music;
mod names;
mod roots;
pub mod video;
mod walk;
mod xml;

#[cfg(test)]
mod testing;

use std::collections::HashSet;

use hub_core::{ContentKind, Library};
use hub_traits::FileSystem;

use about::About;
pub use roots::Roots;

/// Scans every directory in `roots` into a library.
///
/// The result depends only on the files: the same tree gives the same library
/// in the same order. A file reachable from two roots is listed once. `begin` is told
/// each content type as its turn comes.
pub fn scan(fs: &dyn FileSystem, roots: &Roots, begin: &dyn Fn(ContentKind)) -> Library {
    let mut about = About::default();
    begin(ContentKind::Game);
    let mut items = games::for_pc(fs, &roots.pc_games);
    items.extend(games::scan(
        fs,
        &roots.games,
        &roots.playlists,
        &roots.thumbnails,
        &mut about,
    ));
    about.add_consoles(fs, &roots.consoles, &items);
    begin(ContentKind::Video);
    items.extend(video::scan(fs, &roots.video, &roots.not_video, &mut about));
    begin(ContentKind::Music);
    let (tracks, playlists) = music::scan(fs, &roots.music, &mut about);
    items.extend(tracks);
    begin(ContentKind::Comic);
    items.extend(comics::scan(fs, &roots.comics, &mut about));

    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.id));
    Library::from_items(items)
        .with_playlists(playlists)
        .with_about(about.into_groups())
}
