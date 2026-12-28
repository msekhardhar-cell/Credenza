//! Getting the BIOS files that an emulator lacks (ADR-0048): from the user's folders, or else from
//! those who let anyone download them. All of it is for a thread of its own.
//!
//! Files of the user are only copied. What does not work out is logged: an emulator can be used
//! without, and Hub says that something is missing.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use hub_players::bios::{Destination, Given, Needs, Source};
use hub_players::checksum;
use hub_players::emulator::Emulators;
use hub_players::release::Download;
use zip::ZipArchive;

use crate::http::DesktopHttp;
use crate::installs::{Progress, download, newest, wait};

/// The largest file there can be in an archive.
const MAX_SIZE: u64 = 64 << 20;
/// How long an emulator may take to take in what it is given.
const GIVING: Duration = Duration::from_secs(120);

/// What an emulator is supplied with.
pub struct Supplies {
    /// The emulator.
    id: String,
    emulators: Emulators,
    needs: Needs,
    /// What the user has that it has to be given.
    found: Vec<(PathBuf, Given)>,
    downloads: Vec<(Download, Source, Destination)>,
}

impl Supplies {
    /// Copies what is in `folders`, and looks up what is to be downloaded.
    pub fn look(
        id: &str,
        (emulators, needs): (Emulators, Needs),
        folders: &[PathBuf],
        http: &DesktopHttp,
        progress: &Progress,
    ) -> Self {
        let mut found = Vec::new();
        for one in needs.find(folders, &|| progress.is_cancelled()) {
            match one.to {
                Destination::Emulator(given) => found.push((one.file, given)),
                Destination::Path(to) => {
                    tracing::info!(from = %one.file.display(), to = %to.display(), "BIOS file found");
                    if let Err(error) = put(&one.file, &to, true) {
                        tracing::error!(to = %to.display(), "cannot copy a BIOS file: {error:#}");
                    }
                }
            }
        }
        needs.prefer_originals();
        let is_found = |to: &Destination| {
            found
                .iter()
                .any(|(_, given)| *to == Destination::Emulator(*given))
        };
        let downloads = needs.downloads().into_iter();
        let downloads = downloads
            .filter(|(_, to)| !is_found(to))
            .filter_map(
                |(source, to)| match progress.note(look_up(source, &to, http)) {
                    Ok(download) => Some((download?, source, to)),
                    Err(error) => {
                        tracing::warn!(id, "cannot look for a BIOS file: {error:#}");
                        None
                    }
                },
            );
        Self {
            id: id.into(),
            downloads: downloads.collect(),
            emulators,
            needs,
            found,
        }
    }

    /// How much there is to download, in bytes.
    pub fn size(&self) -> u64 {
        self.downloads
            .iter()
            .map(|(download, ..)| download.size)
            .sum()
    }

    /// Downloads the rest in the folder `work`, and gives the emulator what it has to be given.
    /// `program` is what starts it.
    pub fn get(self, program: &Path, work: &Path, http: &DesktopHttp, progress: &Progress) {
        for (file, given) in &self.found {
            self.report(self.give(program, *given, file, progress));
        }
        for (index, (download, source, to)) in self.downloads.iter().enumerate() {
            if progress.is_cancelled() {
                return;
            }
            let get = || {
                let file = fetch(download, *source, work, index, http, progress)?;
                match to {
                    // An older one that Hub downloaded is of no use.
                    Destination::Path(to) => put(&file, to, matches!(source, Source::Fixed { .. })),
                    Destination::Emulator(given) => self.give(program, *given, &file, progress),
                }
            };
            self.report(get());
        }
        // One may have come meanwhile.
        self.needs.prefer_originals();
    }

    fn report(&self, result: Result<()>) {
        if let Err(error) = result {
            tracing::error!(id = self.id, "cannot get a BIOS file: {error:#}");
        }
    }

    /// Has the emulator take in `file`.
    fn give(&self, program: &Path, given: Given, file: &Path, progress: &Progress) -> Result<()> {
        ensure!(program.is_file(), "the emulator is not there");
        let plan = self.emulators.give_plan(&self.id, program, given, file);
        for folder in plan.folders() {
            fs::create_dir_all(folder)?;
        }
        let environment = plan.env_slice().iter();
        let giving = Command::new(plan.program())
            .args(plan.args_slice())
            .envs(environment.map(|(name, value)| (name, value)))
            // It has nothing to show.
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        // RPCS3 crashes when it is done, so how it ended says nothing.
        wait(giving, GIVING, progress)?;
        let has = self.emulators.folder_of(&self.id).join(given.has);
        ensure!(has.is_file(), "the emulator did not take it");
        tracing::info!(id = self.id, file = %file.display(), "gave an emulator a BIOS file");
        Ok(())
    }
}

/// What to download from `source`, unless that is what is there already.
fn look_up(source: Source, to: &Destination, http: &DesktopHttp) -> Result<Option<Download>> {
    let Source::Newest(releases) = source else {
        return Ok(source.fixed());
    };
    let newest = newest(http, releases)?;
    let there = match to {
        Destination::Path(path) => checksum::sha256(path).ok(),
        Destination::Emulator(_) => None,
    };
    Ok((there.as_ref() != Some(&newest.sha256)).then_some(newest))
}

/// Downloads a file in the folder `work`, and returns the one that is meant.
fn fetch(
    about: &Download,
    source: Source,
    work: &Path,
    index: usize,
    http: &DesktopHttp,
    progress: &Progress,
) -> Result<PathBuf> {
    fs::create_dir_all(work)?;
    let file = work.join(format!("bios-{index}"));
    download(http, about, &file, progress)?;
    let Source::Fixed {
        inside: Some(name), ..
    } = source
    else {
        return Ok(file);
    };
    let mut archive = ZipArchive::new(File::open(&file)?)?;
    let meant = archive.by_name(name)?;
    ensure!(meant.size() <= MAX_SIZE, "it is too large");
    let unpacked = work.join(format!("bios-{index}-file"));
    io::copy(&mut meant.take(MAX_SIZE), &mut File::create(&unpacked)?)?;
    Ok(unpacked)
}

/// Copies the file `from` to where it belongs. One that is there is not the right one. If that is
/// to be kept, it gets another name.
fn put(from: &Path, to: &Path, keep_other: bool) -> Result<()> {
    let folder = to.parent().context("there is no place for it")?;
    fs::create_dir_all(folder)?;
    let beside = |extension: &str| {
        let mut name = to.file_name().unwrap_or_default().to_os_string();
        name.push(extension);
        folder.join(name)
    };
    let new = beside(".new");
    fs::copy(from, &new)?;
    if keep_other && to.exists() {
        let mut old = (1..).map(|number| beside(&format!(".old{number}")));
        let old = old.find(|old| !old.exists());
        fs::rename(to, old.context("there is no name for the old one")?)?;
    }
    Ok(fs::rename(new, to)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_in_the_way_is_kept() {
        let folder = std::env::temp_dir().join(format!("hub-supplies-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let from = folder.join("mine");
        let to = folder.join("bios/a.bin");
        for contents in ["one", "two", "three"] {
            fs::write(&from, contents).unwrap();
            put(&from, &to, true).unwrap();
            assert_eq!(fs::read_to_string(&to).unwrap(), contents);
        }
        let old = |number| fs::read_to_string(folder.join(format!("bios/a.bin.old{number}")));
        assert_eq!(
            (old(1).unwrap(), old(2).unwrap()),
            ("one".into(), "two".into())
        );
        assert!(from.is_file());
        fs::write(&from, "four").unwrap();
        put(&from, &to, false).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "four");
        assert_eq!(fs::read_dir(folder.join("bios")).unwrap().count(), 3);
        fs::remove_dir_all(&folder).unwrap();
    }
}
