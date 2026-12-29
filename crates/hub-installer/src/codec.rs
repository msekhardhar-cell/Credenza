//! What plays H.264, which most videos are in (ADR-0101).
//!
//! Cisco pays for the patents of its own build, and only if the machine of the user gets it from there,
//! and if the user can do without. So it cannot be part of anything that is handed out. ffmpeg finds it
//! by its name.

use std::fs::{self, File};
use std::io::{BufReader, copy};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use bzip2::bufread::BzDecoder;
use hub_players::mpv::CODEC;
use hub_traits::Downloads;

use crate::{Download, Progress, WORK, delete, download};

/// The version that has the name ffmpeg looks for.
const BUILD: Download<'_> = Download {
    url: "https://ciscobinary.openh264.org/libopenh264-2.6.0-linux64.8.so.bz2",
    sha256: "27ab53323c110b76214c1c72222f459d17febbcd1e252136cadc292b0308d75b",
    size: 634_264,
};
/// Whether there is one for this machine.
const HAS_BUILD: bool = cfg!(all(target_os = "linux", target_arch = "x86_64"));

pub struct Codec {
    folder: PathBuf,
    downloads: Arc<dyn Downloads>,
    /// Whether it is on its way.
    comes: Arc<AtomicBool>,
}

impl Codec {
    /// The one in `folder`, unless there is none for this machine. Nothing is downloaded yet.
    pub fn new(folder: PathBuf, downloads: Arc<dyn Downloads>) -> Option<Self> {
        HAS_BUILD.then(|| Self {
            folder,
            downloads,
            comes: Arc::default(),
        })
    }

    /// Gets it, unless it is there. If that fails, it is to be asked for another time.
    pub fn get(&self) {
        if self.folder.join(CODEC).is_file() || self.comes.swap(true, Ordering::Relaxed) {
            return;
        }
        let (folder, downloads, comes) = (
            self.folder.clone(),
            self.downloads.clone(),
            self.comes.clone(),
        );
        let get = move || {
            match install(&folder, &*downloads, &BUILD) {
                Ok(()) => tracing::info!("installed the codec for H.264"),
                Err(error) => tracing::error!("cannot install the codec for H.264: {error:#}"),
            }
            comes.store(false, Ordering::Relaxed);
        };
        let started = std::thread::Builder::new().name("codec".into()).spawn(get);
        if let Err(error) = started {
            tracing::error!(%error, "cannot install the codec for H.264");
            self.comes.store(false, Ordering::Relaxed);
        }
    }

    /// Does without it from the next video on.
    pub fn remove(&self) -> std::io::Result<()> {
        match fs::remove_file(self.folder.join(CODEC)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// Puts what is in `build` in the `folder`, all of it or nothing.
fn install(folder: &Path, downloads: &dyn Downloads, build: &Download<'_>) -> Result<()> {
    let work = folder.join(WORK);
    fs::create_dir_all(&work)?;
    let (pressed, whole) = (work.join("download"), work.join("unpacked"));
    let unpack = || {
        download(downloads, build, &pressed, &Progress::default())?;
        let mut file = File::create(&whole)?;
        copy(
            &mut BzDecoder::new(BufReader::new(File::open(&pressed)?)),
            &mut file,
        )?;
        file.sync_all()?;
        Ok(fs::rename(&whole, folder.join(CODEC))?)
    };
    let unpacked = unpack();
    delete(&work);
    unpacked
}

#[cfg(all(test, unix))]
mod tests {
    use std::io::Write;

    use aws_lc_rs::digest::{SHA256, digest};
    use bzip2::Compression;
    use bzip2::write::BzEncoder;
    use hub_players::checksum::hexadecimal;

    use super::*;
    use crate::work::tests::{Always, Folder};

    #[test]
    fn only_what_is_whole_takes_its_place() {
        let folder = Folder::new("codec");
        let mut encoder = BzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(b"a library").unwrap();
        let pressed = encoder.finish().unwrap();
        let sum = hexadecimal(digest(&SHA256, &pressed).as_ref());
        let build = |sha256| Download {
            url: "",
            sha256,
            size: pressed.len() as u64,
        };
        let there = || fs::read(folder.0.join(CODEC)).ok();
        let downloads = Always(pressed.clone());

        assert!(install(&folder.0, &downloads, &build("00")).is_err());
        assert_eq!(there(), None);
        install(&folder.0, &downloads, &build(&sum)).unwrap();
        assert_eq!(there().unwrap(), b"a library");
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);

        let codec = Codec::new(folder.0.clone(), Arc::new(downloads)).unwrap();
        codec.remove().unwrap();
        codec.remove().unwrap();
        assert_eq!(there(), None);
    }
}
