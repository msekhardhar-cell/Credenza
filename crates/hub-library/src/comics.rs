//! Scanning comic directories for CBZ archives.
//!
//! Metadata comes from the `ComicInfo.xml` inside the archive, then from a
//! `Series #NN (Year)` file name, with the folder naming the series of a file
//! that does not. Covers are image files beside the archive; its pages are
//! content, and are left to the comic-reader. The folder that has the comics of
//! one series says what there is to say about that.

use std::io::Read;
use std::path::{Path, PathBuf};

use hub_core::{Group, ItemDetails, LibraryItem, Metadata, Rating};
use hub_traits::FileSystem;
use zip::ZipArchive;

use crate::about::{About, Folder};
use crate::art::named;
use crate::names::{despace, parse_year, split_tags};
use crate::walk::{extension, file_name, stem, walk};
use crate::xml::{Record, records};

/// The most of a `ComicInfo.xml` to decompress. Real ones are a few kilobytes;
/// the limit stops a crafted archive from exhausting memory.
const MAX_INFO_BYTES: u64 = 1024 * 1024;

/// Scans `roots` for comics. What folders say about series goes to `about`.
pub fn scan(fs: &dyn FileSystem, roots: &[PathBuf], about: &mut About) -> Vec<LibraryItem> {
    let mut items = Vec::new();
    for root in roots {
        walk(fs, root, &|_| true, &mut |dir, files| {
            let folder = (dir != root).then(|| file_name(dir));
            let comics = files.iter().filter(|path| extension(path) == "cbz");
            // An image in the root is not any one series' cover.
            let shared = folder
                .as_ref()
                .and_then(|_| named(files, &["cover", "folder", "poster"]));
            let first = items.len();
            items.extend(comics.map(|path| {
                let cover = named(files, &[&stem(path)]).or_else(|| shared.clone());
                comic(fs, path, folder.as_deref()).with(&Metadata {
                    cover,
                    ..Metadata::default()
                })
            }));
            if folder.is_some()
                && let Some(series) = one_series(&items[first..])
                && let Some(folder) = Folder::read(fs, dir, files)
            {
                about.add(Group::Series(series.into()), &folder.said);
            }
        });
    }
    items
}

/// The series that all of `comics` are of, if that is one.
fn one_series(comics: &[LibraryItem]) -> Option<&str> {
    let mut all = comics.iter().map(|comic| match &comic.details {
        ItemDetails::Comic { series, .. } => series.as_deref(),
        _ => None,
    });
    let first = all.next()??;
    all.all(|other| other == Some(first)).then_some(first)
}

fn comic(fs: &dyn FileSystem, path: &Path, folder: Option<&str>) -> LibraryItem {
    let mut info = read_info(fs, path).unwrap_or_else(|error| {
        tracing::warn!(path = %path.display(), error, "cannot read comic archive");
        Record::new()
    });
    let name = stem(path);
    let parsed = parse_name(&name);

    let number = info.remove("number").or(parsed.number);
    let series = info.remove("series").or_else(|| {
        // A numbered file names its series unless it is only a number; one
        // without a number is an issue of whatever its folder is.
        let own = (number.is_some() && !parsed.series.is_empty()).then_some(parsed.series.clone());
        own.or_else(|| folder.map(|folder| split_tags(folder).0.into()))
    });
    let title = info
        .remove("title")
        .unwrap_or_else(|| match (&series, &number) {
            (Some(series), Some(number)) => format!("{series} #{number}"),
            _ if parsed.series.is_empty() => name.clone(),
            _ => parsed.series,
        });
    let year = info.get("year").and_then(|year| parse_year(year));
    let details = ItemDetails::Comic { series, number };
    LibraryItem::new(title, path, year.or(parsed.year), details).with(&Metadata {
        genre: info.remove("genre"),
        description: info.remove("summary"),
        publisher: info.remove("publisher"),
        // From 0 to 5.
        rating: info
            .get("communityrating")
            .and_then(|rating| Rating::new(rating.parse().ok()?, 5.0, None, None)),
        ..Metadata::default()
    })
}

/// Reads `ComicInfo.xml` from the archive at `path`; empty when it has none.
fn read_info(fs: &dyn FileSystem, path: &Path) -> Result<Record, String> {
    let file = fs.open(path).map_err(|error| error.to_string())?;
    let mut archive = ZipArchive::new(file).map_err(|error| error.to_string())?;
    let name = archive
        .file_names()
        .filter_map(Result::ok)
        .find(|name| name.eq_ignore_ascii_case("ComicInfo.xml"))
        .map(|name| name.into_owned());
    let Some(name) = name else {
        return Ok(Record::new());
    };
    let entry = archive.by_name(&name).map_err(|error| error.to_string())?;
    let mut xml = Vec::new();
    entry
        .take(MAX_INFO_BYTES)
        .read_to_end(&mut xml)
        .map_err(|error| error.to_string())?;
    let info = records(&xml, &["ComicInfo"]).pop();
    Ok(info.map(|(_, record)| record).unwrap_or_default())
}

/// A comic as its file name describes it.
struct Name {
    series: String,
    number: Option<String>,
    year: Option<u32>,
}

/// Parses `Series #001 (2012) (Digital)`, with or without the `#`, or with a
/// volume as `v01`.
fn parse_name(name: &str) -> Name {
    let (title, tags) = split_tags(name);
    let year = tags.iter().find_map(|tag| parse_year(tag));
    let title = despace(title);
    let (series, last) = match title.rsplit_once(' ') {
        Some((series, last)) => (series, last),
        None => ("", title.as_str()),
    };
    match parse_number(last) {
        Some(number) => Name {
            series: series.trim_end_matches([' ', '-']).into(),
            number: Some(number),
            year,
        },
        None => Name {
            series: title.clone(),
            number: None,
            year,
        },
    }
}

/// An issue number without its marker and leading zeros: `#001` is `1`, `v02`
/// is `2`, `1.5` stays.
fn parse_number(word: &str) -> Option<String> {
    let digits = word.trim_start_matches(['#', 'v', 'V']);
    let numeric = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !digits.split('.').all(numeric) || digits.matches('.').count() > 1 {
        return None;
    }
    // An unmarked year ends a title (`Batman 1989`); it is not issue 1989.
    if digits.len() == word.len() && parse_year(digits).is_some() {
        return None;
    }
    let trimmed = digits.trim_start_matches('0');
    Some(if trimmed.is_empty() || trimmed.starts_with('.') {
        format!("0{trimmed}")
    } else {
        trimmed.into()
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::testing::MemoryFs;
    use hub_core::Language;

    fn cbz(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, contents) in files {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(contents).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn summary(fs: &MemoryFs) -> Vec<String> {
        scan(fs, &["/c".into()], &mut About::default())
            .into_iter()
            .map(|i| {
                format!(
                    "{} | {} | {:?}",
                    i.title,
                    i.subtitle(Language::English.texts()),
                    i.metadata.year
                )
            })
            .collect()
    }

    #[test]
    fn comic_info_outranks_the_file_name() {
        let xml = "<?xml version=\"1.0\"?><ComicInfo><Title>At Midnight</Title>
            <Series>Watchmen</Series><Number>1</Number><Year>1986</Year>
            <CommunityRating>4.5</CommunityRating>
            <Pages><Page Image=\"0\"/></Pages></ComicInfo>";
        let archive = cbz(&[("001.jpg", b""), ("ComicInfo.xml", xml.as_bytes())]);
        let fs = MemoryFs::new([("/c/scan-export.cbz", archive)]);
        assert_eq!(summary(&fs), ["At Midnight | Watchmen · #1 | Some(1986)"]);
        let rating = Rating::new(9.0, 10.0, None, None);
        assert_eq!(
            scan(&fs, &["/c".into()], &mut About::default())[0]
                .metadata
                .rating,
            rating
        );
    }

    #[test]
    fn names_and_folders_fill_in() {
        let plain = cbz(&[("001.jpg", b"")]);
        let fs = MemoryFs::new([
            ("/c/Saga #002 (2012) (Digital).cbz", plain.clone()),
            ("/c/One Shot.cbz", plain.clone()),
            ("/c/Akira/Akira v01.cbz", plain.clone()),
            ("/c/Akira/02.cbz", plain),
            ("/c/Akira/broken 3.cbz", b"not a zip".to_vec()),
            ("/c/other.pdf", Vec::new()),
        ]);
        assert_eq!(
            summary(&fs),
            [
                "One Shot |  | None",
                "Saga #2 | Saga · #2 | Some(2012)",
                "Akira #2 | Akira · #2 | None",
                "Akira #1 | Akira · #1 | None",
                "broken #3 | broken · #3 | None",
            ]
        );
    }

    #[test]
    fn covers_are_the_images_beside_the_archives() {
        let fs = MemoryFs::empty_files(&[
            "/c/cover.jpg",
            "/c/Loose.cbz",
            "/c/Saga/Saga 1.cbz",
            "/c/Saga/Saga 1.jpg",
            "/c/Saga/Saga 2.cbz",
            "/c/Saga/cover.jpg",
        ]);
        let covers: Vec<_> = scan(&fs, &["/c".into()], &mut About::default())
            .into_iter()
            .map(|item| item.metadata.cover)
            .collect();
        assert_eq!(
            covers,
            [
                None,
                Some("/c/Saga/Saga 1.jpg".into()),
                Some("/c/Saga/cover.jpg".into())
            ]
        );
    }

    #[test]
    fn numbers() {
        for (word, expected) in [
            ("#001", Some("1")),
            ("1.5", Some("1.5")),
            ("000", Some("0")),
            ("0.5", Some("0.5")),
            ("v10", Some("10")),
            ("1989", None),
            ("#1989", Some("1989")),
            ("1.2.3", None),
            ("V", None),
            ("Two", None),
        ] {
            assert_eq!(parse_number(word).as_deref(), expected, "{word}");
        }
    }

    #[test]
    fn an_oversized_comic_info_is_cut_off() {
        let mut xml = b"<ComicInfo><Series>S</Series><Notes>".to_vec();
        xml.resize(4 * 1024 * 1024, b'x');
        let fs = MemoryFs::new([("/c/bomb.cbz", cbz(&[("ComicInfo.xml", &xml)]))]);
        assert_eq!(summary(&fs), ["bomb |  | None"]);
    }
}
