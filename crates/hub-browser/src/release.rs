//! What GitHub says about the newest release.

use anyhow::{Context, Result, ensure};
use hub_installer::Download;
use serde::Deserialize;

/// The repository it is released in.
const REPOSITORY: &str = "ungoogled-software/ungoogled-chromium-portablelinux";
/// How the name of the file for this kind of machine begins and ends.
const FILE: (&str, &str) = ("ungoogled-chromium-", "-x86_64.AppImage");
/// The largest answer there can be. They are around 10 KB.
pub const MAX_ANSWER: u64 = 1 << 20;

/// Where to ask for the newest release.
pub fn address() -> String {
    format!("https://api.github.com/repos/{REPOSITORY}/releases/latest")
}

/// A build of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Release {
    /// Its version, such as `159.0.8154.112-1`.
    pub version: String,
    url: String,
    sha256: String,
    /// How large its file is, in bytes.
    pub size: u64,
}

#[derive(Deserialize)]
struct Said {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

impl Release {
    /// Finds the file in what GitHub `said`. It is refused without a checksum, or if it is
    /// somewhere else.
    pub fn find(said: &[u8]) -> Result<Self> {
        let said: Said = serde_json::from_slice(said).context("the answer makes no sense")?;
        let mut assets = said.assets.into_iter();
        let is_file = |name: &str| name.starts_with(FILE.0) && name.ends_with(FILE.1);
        let asset = assets.find(|asset| is_file(&asset.name));
        let asset = asset.context("there is no build for this machine")?;
        let digest = asset.digest.unwrap_or_default().to_ascii_lowercase();
        let sha256 = digest.strip_prefix("sha256:").unwrap_or_default();
        let is_checksum = sha256.len() == 64 && sha256.chars().all(|c| c.is_ascii_hexdigit());
        ensure!(is_checksum, "it has no checksum");
        let place = format!("https://github.com/{REPOSITORY}/releases/download/");
        let is_there = asset.browser_download_url.starts_with(&place);
        ensure!(is_there, "it is somewhere else");
        Ok(Self {
            version: said.tag_name,
            url: asset.browser_download_url,
            sha256: sha256.into(),
            size: asset.size,
        })
    }

    /// Its file.
    pub fn file(&self) -> Download<'_> {
        Download {
            url: &self.url,
            sha256: &self.sha256,
            size: self.size,
        }
    }

    /// Whether it is newer than the `version` there is. A release can be taken back, and the
    /// profile of a newer Chromium is of no use to an older one.
    pub fn is_newer_than(&self, version: &str) -> bool {
        let numbers = |version: &str| -> Vec<u64> {
            let numbers = version.split(['.', '-']);
            numbers.map(|part| part.parse().unwrap_or(0)).collect()
        };
        numbers(&self.version) > numbers(version)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// What GitHub says about this `version`, whose file has this `digest` and `size`.
    pub fn said(version: &str, digest: &str, size: u64, repository: &str) -> String {
        let asset = |end: &str, digest: &str| {
            let name = format!("ungoogled-chromium-{version}-{end}");
            let url = format!("https://github.com/{repository}/releases/download/{version}/{name}");
            format!(
                r#"{{"name": "{name}", "size": {size}, "digest": "{digest}",
                    "browser_download_url": "{url}"}}"#
            )
        };
        let other = format!("sha256:{}", "0".repeat(64));
        let assets = [
            asset("arm64.AppImage", &other),
            asset("x86_64.AppImage.zsync", &other),
            asset("x86_64_linux.tar.xz", &other),
            asset("x86_64.AppImage", digest),
        ];
        let assets = assets.join(", ");
        format!(r#"{{"tag_name": "{version}", "name": null, "assets": [{assets}]}}"#)
    }

    /// The same, from where it belongs.
    pub fn says(version: &str, sha256: &str, size: u64) -> String {
        said(version, &format!("sha256:{sha256}"), size, REPOSITORY)
    }

    #[test]
    fn the_file_for_this_machine_is_found() {
        let said = says("159.0.8154.112-1", &"aB".repeat(32), 7);
        let release = Release::find(said.as_bytes()).unwrap();
        assert_eq!(
            (release.version.as_str(), release.size),
            ("159.0.8154.112-1", 7)
        );
        let file = release.file();
        assert!(file.url.ends_with("-1-x86_64.AppImage"));
        assert_eq!(file.sha256, "ab".repeat(32));
    }

    #[test]
    fn what_cannot_be_checked_is_refused() {
        let right = format!("sha256:{}", "0".repeat(64));
        let find = |digest: &str, repository: &str| {
            Release::find(said("1", digest, 7, repository).as_bytes())
        };
        assert!(find(&right, REPOSITORY).is_ok());
        assert!(find("sha256:12", REPOSITORY).is_err());
        assert!(find("md5:12", REPOSITORY).is_err());
        assert!(find(&right, "somebody/else").is_err());
        assert!(Release::find(b"no").is_err());
        assert!(Release::find(br#"{"tag_name": "1", "assets": []}"#).is_err());
    }

    #[test]
    fn only_a_later_version_is_newer() {
        let release =
            |version: &str| Release::find(says(version, &"0".repeat(64), 1).as_bytes()).unwrap();
        let newest = release("159.0.8154.112-1");
        assert!(newest.is_newer_than("159.0.8154.58-2"));
        assert!(newest.is_newer_than("99.0.1.1-1"));
        assert!(!newest.is_newer_than("159.0.8154.112-1"));
        assert!(!newest.is_newer_than("159.0.8154.112-2"));
        assert!(!newest.is_newer_than("160.0.1.1-1"));
    }
}
