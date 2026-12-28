//! What is downloaded from GitHub, and what that says about the newest release of it.

use serde::Deserialize;

/// A file to download.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Download {
    /// The version it is of.
    pub version: String,
    /// Where it is.
    pub url: String,
    /// Its SHA-256 checksum, in hexadecimal digits.
    pub sha256: String,
    /// How large it is, in bytes.
    pub size: u64,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    name: Option<String>,
    published_at: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

/// Something that its makers release on GitHub.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Releases {
    /// The repository it is in.
    pub(crate) repository: &'static str,
    /// How the name of its file for this kind of machine begins and ends.
    pub(crate) file: (&'static str, &'static str),
}

impl Releases {
    /// Where to ask for the newest release.
    pub fn url(&self) -> String {
        format!(
            "https://api.github.com/repos/{}/releases/latest",
            self.repository
        )
    }

    /// Finds the file in what GitHub `said` there. There is none without a checksum, or that is
    /// somewhere else.
    pub fn find(&self, said: &[u8]) -> Option<Download> {
        let release: Release = serde_json::from_slice(said).ok()?;
        let version = version(&release);
        let mut assets = release.assets.into_iter();
        let asset = assets.find(|asset| self.is_file(&asset.name))?;
        let digest = asset.digest?;
        let sha256 = digest.strip_prefix("sha256:")?;
        let is_checksum = sha256.len() == 64 && sha256.chars().all(|c| c.is_ascii_hexdigit());
        let place = format!("https://github.com/{}/releases/download/", self.repository);
        (is_checksum && asset.browser_download_url.starts_with(&place)).then(|| Download {
            version,
            sha256: sha256.to_ascii_lowercase(),
            size: asset.size,
            url: asset.browser_download_url,
        })
    }

    /// Whether this is the name of the file, and not of another build: for debugging, or for the
    /// oldest processors, which on others asks for the usual one at every start.
    fn is_file(&self, name: &str) -> bool {
        let (start, end) = self.file;
        let between = name
            .strip_prefix(start)
            .and_then(|rest| rest.strip_suffix(end));
        between.is_some_and(|between| !["dbg", "SSE2"].iter().any(|other| between.contains(other)))
    }
}

/// The number of a release, or else the day it is of, as some have only a name.
fn version(release: &Release) -> String {
    let number = |text: &str| {
        let text = text.strip_prefix('v').unwrap_or(text);
        text.starts_with(|c: char| c.is_ascii_digit())
            .then(|| text.to_string())
    };
    let day = || Some(release.published_at.as_deref()?.split('T').next()?.into());
    number(&release.tag_name)
        .or_else(|| number(release.name.as_deref()?))
        .or_else(day)
        .unwrap_or_else(|| release.tag_name.clone())
}

#[cfg(test)]
mod tests {
    use crate::emulator::releases;

    fn said(tag: &str, name: &str, file: &str, digest: &str, from: &str) -> String {
        format!(
            r#"{{"tag_name": "{tag}", "name": "{name}", "published_at": "2026-12-20T10:00:00Z",
                "assets": [
                    {{"name": "xemu-0.8.141-dbg-x86_64.AppImage", "size": 1, "digest": null,
                      "browser_download_url": "https://github.com/"}},
                    {{"name": "DuckStation-x64-SSE2.AppImage", "size": 1, "digest": null,
                      "browser_download_url": "https://github.com/"}},
                    {{"name": "{file}", "size": 7, "digest": "{digest}",
                      "browser_download_url": "https://github.com/{from}/releases/download/{tag}/{file}"}}
                ]}}"#
        )
    }

    #[test]
    fn the_file_for_this_machine_is_found() {
        let digest = format!("sha256:{}", "aB".repeat(32));
        for (id, tag, name, file, version) in [
            (
                "xemu",
                "v0.8.141",
                "v0.8.141",
                "xemu-0.8.141-x86_64.AppImage",
                "0.8.141",
            ),
            (
                "rpcs3",
                "build-127867be",
                "0.0.44-20783",
                "rpcs3-v0.0.44-20783-127867be_linux64.AppImage",
                "0.0.44-20783",
            ),
            (
                "duckstation",
                "latest",
                "Stable Release",
                "DuckStation-x64.AppImage",
                "2026-12-20",
            ),
            (
                "gamescope",
                "3.17.3-1@2026-12-22_1797965352",
                "gamescope 3.17.3-1",
                "gamescope-3.17.3-1-anylinux-x86_64.AppImage",
                "3.17.3-1@2026-12-22_1797965352",
            ),
        ] {
            let releases = releases(id).unwrap();
            let said = said(tag, name, file, &digest, releases.repository);
            let found = releases.find(said.as_bytes());
            let found = found.unwrap();
            assert_eq!((found.version.as_str(), found.size), (version, 7));
            assert!(found.url.ends_with(file));
            assert_eq!(found.sha256, "ab".repeat(32));
        }
    }

    #[test]
    fn what_cannot_be_checked_is_not_taken() {
        let (file, digest) = (
            "xemu-1-x86_64.AppImage",
            format!("sha256:{}", "0".repeat(64)),
        );
        let find = |digest: &str, from: &str| {
            let releases = releases("xemu").unwrap();
            releases.find(said("v1", "", file, digest, from).as_bytes())
        };
        assert!(find(&digest, "xemu-project/xemu").is_some());
        assert_eq!(find("sha256:12", "xemu-project/xemu"), None);
        assert_eq!(find("md5:12", "xemu-project/xemu"), None);
        assert_eq!(find(&digest, "somebody/else"), None);
        assert_eq!(releases("xemu").unwrap().find(b"no"), None);
    }
}
