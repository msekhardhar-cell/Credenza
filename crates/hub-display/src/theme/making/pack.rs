//! `theme pack`: a theme as one file to pass on.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::{check, files};

/// Writes the theme in `dir` to `out`, or beside `dir`, replacing what an earlier call
/// wrote there. The archive is checked as Hub will read it before it gets its name. `ui` is
/// Hub's directory with the shell.
pub fn pack(dir: &Path, out: Option<&Path>, ui: &Path) -> Result<PathBuf> {
    ensure!(dir.is_dir(), "{} is not a directory", dir.display());
    // First, as this names files as they are in `dir`.
    check(dir, ui)?;
    let dir = dir.canonicalize()?;
    let out = match out {
        Some(out) => out.to_path_buf(),
        None => {
            // Not `with_extension`, as the name can have a dot in it.
            let mut name = dir.clone().into_os_string();
            name.push(".zip");
            name.into()
        }
    };
    ensure!(
        out.extension().is_some_and(|extension| extension == "zip"),
        "the file must be a .zip"
    );
    let partial = out.with_extension("zip.partial");
    let written = write(&dir, &partial).and_then(|()| {
        check(&partial, ui).context("the archive does not work")?;
        Ok(fs::rename(&partial, &out)?)
    });
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written.map(|()| out)
}

fn write(dir: &Path, archive: &Path) -> Result<()> {
    let files = files(dir)?;
    let file = File::create(archive).with_context(|| format!("writing {}", archive.display()))?;
    let mut zip = ZipWriter::new(file);
    for file in files {
        let parts = file.iter().map(|part| part.to_str());
        let name = parts.collect::<Option<Vec<_>>>();
        let name = name.with_context(|| format!("{} is not valid text", file.display()))?;
        zip.start_file(name.join("/"), SimpleFileOptions::default())?;
        std::io::copy(&mut File::open(dir.join(&file))?, &mut zip)?;
    }
    zip.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::Scratch;
    use super::*;
    use crate::theme::package;
    use crate::theme::ui;

    #[test]
    fn an_archive_has_the_theme_and_nothing_else() {
        let scratch = Scratch::new().unwrap();
        let dir = scratch.0.join("my.theme");
        fs::create_dir_all(dir.join("reference")).unwrap();
        fs::create_dir(dir.join("img")).unwrap();
        let cinema = ui::source().join("themes/cinema");
        for file in files(&cinema).unwrap() {
            fs::copy(cinema.join(&file), dir.join(&file)).unwrap();
        }
        for extra in ["AGENTS.md", "reference/a.slint", ".hidden", "img/a.svg"] {
            fs::write(dir.join(extra), "x").unwrap();
        }
        let archive = pack(&dir, None, &ui::source()).unwrap();
        assert!(archive.ends_with("my.theme.zip"));
        let first = fs::read(&archive).unwrap();
        pack(&dir, None, &ui::source()).unwrap();
        assert_eq!(fs::read(&archive).unwrap(), first, "always the same");

        let unpacked = scratch.0.join("unpacked");
        fs::create_dir(&unpacked).unwrap();
        let theme = package::open(&archive, &unpacked).unwrap();
        let mut expected = files(&cinema).unwrap();
        expected.push("img/a.svg".into());
        expected.sort();
        assert_eq!(files(&theme.dir).unwrap(), expected);
        assert!(!unpacked.join("AGENTS.md").exists() && !unpacked.join(".hidden").exists());

        fs::write(dir.join("list.slint"), "component {").unwrap();
        assert!(pack(&dir, None, &ui::source()).is_err());
        assert_eq!(
            fs::read(&archive).unwrap(),
            first,
            "the last good one stays"
        );
    }
}
