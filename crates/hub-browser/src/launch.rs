//! How it is opened.

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::Path;

use hub_installer::{PROGRAM, STARTED};
use hub_traits::{LaunchPlan, Scripts};

/// The folder, in that of the browser, for what it keeps: tabs, cookies, passwords.
pub const PROFILE: &str = "profile";
/// The one for what it can load again.
pub const CACHE: &str = "cache";

/// What a new profile begins with. This build has nothing to search with, so what is typed as an
/// address and is none would lead nowhere. The user can choose another.
const FIRST_PREFERENCES: &str = r#"{"default_search_provider_data": {"template_url_data": {
    "short_name": "DuckDuckGo",
    "keyword": "duckduckgo.com",
    "url": "https://duckduckgo.com/?q={searchTerms}",
    "favicon_url": "https://duckduckgo.com/favicon.ico",
    "input_encodings": ["UTF-8"],
    "id": "0",
    "is_active": 1,
    "prepopulate_id": 0,
    "safe_for_autoreplace": false
}}}"#;

/// Ends the browser with the profile in `HUB_BROWSER_PROFILE`, if it still runs when all that Hub
/// started is over. Chromium moves itself to a unit of its own in systemd, where stopping that of
/// Hub does not reach it. The lock of the profile names its process, but stays when that is killed,
/// so the number can be that of something else by now. Chromium puts spaces between the arguments
/// that `/proc` shows of it.
const END: &str = r#"
lock=$(readlink "$HUB_BROWSER_PROFILE/SingletonLock") || exit 0
pid=${lock##*-}
runs() {
    case "$(tr '\0' ' ' <"/proc/$pid/cmdline") " in
        *" --user-data-dir=$HUB_BROWSER_PROFILE "*) ;;
        *) return 1 ;;
    esac
}
runs 2>/dev/null || exit 0
kill -TERM "$pid"
tries=50
while [ "$tries" -gt 0 ]; do
    sleep 0.1
    runs 2>/dev/null || exit 0
    tries=$((tries - 1))
done
kill -KILL "$pid"
"#;

/// Sets up the profile of the one in `folder`, unless there is one.
pub fn set_up(folder: &Path) {
    let profile = folder.join(PROFILE).join("Default");
    let write = || {
        fs::create_dir_all(&profile)?;
        File::create_new(profile.join("Preferences"))?.write_all(FIRST_PREFERENCES.as_bytes())
    };
    match write() {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => {
            // It can be used without.
            tracing::warn!(%error, "cannot set up the browser");
        }
        _ => {}
    }
}

/// How large its window is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Screen,
    Small,
}

impl Size {
    fn option(self) -> &'static str {
        match self {
            Self::Screen => "--start-maximized",
            Self::Small => "--window-size=1200,680",
        }
    }
}

/// How to open the one in `folder`, with the tabs there were.
///
/// It runs outside of the sandbox of a Flatpak, as it needs one of its own, which cannot be made in
/// there. It is never started without.
pub fn plan(folder: &Path, size: Size) -> LaunchPlan {
    let option = |name: &str, folder: &Path| {
        let mut option = std::ffi::OsString::from(name);
        option.push(folder);
        option
    };
    let (profile, cache) = (folder.join(PROFILE), folder.join(CACHE));
    LaunchPlan::new(folder.join(PROGRAM).join(STARTED))
        .of_system()
        .arg(option("--user-data-dir=", &profile))
        .arg(option("--disk-cache-dir=", &cache))
        .args([
            "--restore-last-session",
            size.option(),
            "--no-first-run",
            "--no-default-browser-check",
            // Else it can ask for the password of a keyring, on a television too.
            "--password-store=basic",
        ])
        .env("HUB_BROWSER_PROFILE", profile.to_string_lossy())
        .scripts(Scripts {
            ended: Some(END.into()),
            ..Scripts::default()
        })
        .folder(profile)
        .folder(cache)
}

#[cfg(test)]
mod tests {
    use std::process::{Child, Command, Stdio};

    use super::*;

    /// Something that runs with the profile in `folder`, until its input ends. With `is_joined`
    /// its arguments are shown as Chromium has them.
    fn running(folder: &Path, is_joined: bool) -> Child {
        let option = format!("--user-data-dir={}", folder.display());
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "read line"]);
        if is_joined {
            command.arg(format!("chrome {option} --more"));
        } else {
            command.args(["chrome", &option]);
        }
        command.stdin(Stdio::piped()).spawn().unwrap()
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_end_reaches_the_browser_and_nothing_else() {
        let folder = std::env::temp_dir().join(format!("hub-browser-end-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let end = || {
            let mut command = Command::new("/bin/sh");
            command
                .args(["-c", END])
                .env("HUB_BROWSER_PROFILE", &folder);
            assert!(command.status().unwrap().success());
        };
        let lock = folder.join("SingletonLock");
        // There is none after it was closed.
        end();
        let mut other = running(&folder.join("another"), true);
        std::os::unix::fs::symlink(format!("my-host-{}", other.id()), &lock).unwrap();
        end();
        assert_eq!(other.try_wait().unwrap(), None);
        other.kill().unwrap();
        other.wait().unwrap();

        for is_joined in [false, true] {
            let mut browser = running(&folder, is_joined);
            fs::remove_file(&lock).unwrap();
            std::os::unix::fs::symlink(format!("my-host-{}", browser.id()), &lock).unwrap();
            end();
            assert!(!browser.wait().unwrap().success());
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn what_a_profile_begins_with_can_be_read() {
        let read: serde_json::Value = serde_json::from_str(FIRST_PREFERENCES).unwrap();
        let search = &read["default_search_provider_data"]["template_url_data"];
        assert!(search["url"].as_str().unwrap().contains("{searchTerms}"));
    }

    #[test]
    fn it_has_a_profile_of_its_own_and_its_sandbox() {
        let plan = plan(Path::new("/data/browser"), Size::Screen);
        assert!(plan.program().starts_with("/data/browser/program"));
        assert!(plan.is_of_system());
        let arguments = plan.args_slice();
        let has = |argument: &str| arguments.iter().any(|one| one == argument);
        assert!(has("--user-data-dir=/data/browser/profile"));
        assert!(has("--disk-cache-dir=/data/browser/cache"));
        assert!(has("--restore-last-session"));
        assert!(!has("--no-sandbox"));
    }
}
