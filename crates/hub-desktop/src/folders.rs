//! Listing folders for the settings tab's file browser.

use std::io;
use std::path::{Path, PathBuf};

use hub_core::{Files, Listing};
use hub_supervisor::is_in_flatpak;

/// Where a Flatpak has the folders of the system that are its own in the sandbox.
const HOST: &str = "/run/host";

/// The folders in `path`, and those of its files that are asked for, without hidden ones.
/// An empty path is the place above all drives, on systems that have those. Programs are those of
/// the system, also from within a Flatpak.
pub fn list(path: &Path, files: Files) -> io::Result<Listing> {
    let is_outside = files == Files::Programs && is_in_flatpak();
    list_from(path, files, is_outside.then_some(Path::new(HOST)))
}

/// Does what [`list`] says. With a `host`, that is where the folders of the system are, but the
/// paths are those that they have there.
fn list_from(path: &Path, files: Files, host: Option<&Path>) -> io::Result<Listing> {
    if path.as_os_str().is_empty() {
        return Ok(Listing {
            folders: drives(),
            ..Listing::default()
        });
    }
    let here = |path: &Path| host.map_or_else(|| path.into(), |host| seen(path, host));
    let shown = std::fs::read_dir(here(path))?
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| (path.join(entry.file_name()), entry.path()));
    // Following links: a linked folder can be chosen like any other.
    let (folders, mut others): (Vec<_>, Vec<_>) = shown.partition(|(_, at)| at.is_dir());
    others.retain(|(path, at)| {
        if files == Files::Programs {
            // A link can lead to where something is outside.
            let to = std::fs::read_link(at).ok().filter(|to| to.is_absolute());
            return is_program(at) || to.is_some_and(|to| is_program(&here(&to)));
        }
        let extension = path.extension().unwrap_or_default().to_string_lossy();
        extensions(files).contains(&extension.to_lowercase().as_str())
    });
    let paths = |list: Vec<(PathBuf, PathBuf)>| list.into_iter().map(|(path, _)| path).collect();
    let (mut folders, mut others): (Vec<PathBuf>, Vec<PathBuf>) = (paths(folders), paths(others));
    for list in [&mut folders, &mut others] {
        list.sort_by_cached_key(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            (name.to_lowercase(), path.clone())
        });
    }
    let parent = path.parent().map(Path::to_path_buf);
    Ok(Listing {
        parent: parent.or_else(|| cfg!(windows).then(PathBuf::new)),
        path: path.into(),
        folders,
        files: others,
    })
}

/// Where `path` of the system is to be seen from within a sandbox. Most is in its place. What the
/// sandbox has one of its own of is below `host`: all of it in newer versions of Flatpak, and else
/// only what programs are in.
fn seen(path: &Path, host: &Path) -> PathBuf {
    const OF_SANDBOX: [&str; 10] = [
        "bin", "boot", "etc", "lib", "lib64", "root", "run", "sbin", "usr", "var",
    ];
    let Ok(below) = path.strip_prefix("/") else {
        return path.into();
    };
    let first = below.iter().next();
    if first.is_some_and(|first| OF_SANDBOX.iter().all(|own| first != *own)) {
        return path.into();
    }
    let mut places = vec![host.join("root").join(below)];
    if first.is_some() {
        places.push(host.join(below));
    }
    let place = places.into_iter().find(|place| place.exists());
    place.unwrap_or_else(|| path.into())
}

#[cfg(unix)]
fn is_program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let metadata = path.metadata();
    metadata.is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_program(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
}

/// How the names of `files` end.
fn extensions(files: Files) -> &'static [&'static str] {
    match files {
        Files::None | Files::Programs => &[],
        // The presets of the three languages RetroArch has shaders in.
        Files::Shaders => &["slangp", "glslp", "cgp"],
        Files::Images => &["jpg", "jpeg", "png"],
        Files::Music => hub_audio::EXTENSIONS,
    }
}

fn drives() -> Vec<PathBuf> {
    let drives = ('A'..='Z').map(|letter| PathBuf::from(format!("{letter}:\\")));
    drives.filter(|drive| drive.is_dir()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_visible_folders_are_listed_by_name() {
        let dir = std::env::temp_dir().join(format!("hub-folders-{}", std::process::id()));
        for name in ["b", "A", "c", ".hidden"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
        }
        for name in ["file", "b.slangp", "A.GLSLP", "a.slang"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        let listing = list(&dir, Files::None);
        let shaders = list(&dir, Files::Shaders);
        let programs = list(&dir, Files::Programs).unwrap().files;
        assert!(programs.is_empty());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let program = dir.join("a.slang");
            std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();
            assert_eq!(list(&dir, Files::Programs).unwrap().files, [program]);
        }
        std::fs::remove_dir_all(&dir).unwrap();
        let listing = listing.unwrap();
        assert_eq!(listing.folders, ["A", "b", "c"].map(|name| dir.join(name)));
        assert_eq!(listing.parent.as_deref(), dir.parent());
        assert!(listing.files.is_empty());
        let shaders = shaders.unwrap();
        assert_eq!(shaders.folders, listing.folders);
        assert_eq!(
            shaders.files,
            ["A.GLSLP", "b.slangp"].map(|name| dir.join(name))
        );
        assert!(list(&dir, Files::None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn programs_have_the_paths_of_the_system_in_a_sandbox() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let host = std::env::temp_dir().join(format!("hub-host-{}", std::process::id()));
        let list = |path: &str| list_from(Path::new(path), Files::Programs, Some(&host));
        let program = |path: &str| {
            let path = host.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
        };
        // An older Flatpak has only this.
        program("usr/hub-test/old");
        let old = list("/usr/hub-test").unwrap();
        program("root/usr/hub-test/new");
        program("root/usr/lib/hub-test/linked");
        let link = host.join("root/usr/hub-test/link");
        symlink("/usr/lib/hub-test/linked", link).unwrap();
        let new = list("/usr/hub-test").unwrap();
        let top = list("/").unwrap();
        // This one is in its place, so it is not looked for elsewhere.
        program("root/hub-test/elsewhere");
        let same = list("/hub-test");
        std::fs::remove_dir_all(&host).unwrap();

        assert_eq!(old.files, [Path::new("/usr/hub-test/old")]);
        assert_eq!(old.parent.as_deref(), Some(Path::new("/usr")));
        let paths = ["/usr/hub-test/link", "/usr/hub-test/new"].map(PathBuf::from);
        assert_eq!(new.files, paths);
        assert_eq!(top.folders, [Path::new("/usr")]);
        assert!(same.is_err());
    }
}
