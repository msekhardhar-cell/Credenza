//! Scanning video directories.
//!
//! A Kodi `.nfo` beside a file outranks its name. Names follow the convention
//! Jellyfin and Plex share: `Movie (2010).mkv` for a movie, and
//! `Show/Season 01/Show S01E02 Title.mkv` for an episode. Artwork is found by
//! the names those programs save it under. The folder of a show, or of all
//! movies, says what there is to say about that.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use hub_core::{Group, ItemDetails, LibraryItem, Metadata, Rating};
use hub_traits::FileSystem;

use crate::about::{self, About, agree};
use crate::art::{files_in, named};
use crate::names::{despace, leading_number, leading_year, parse_year, split_tags};
use crate::walk::{extension, file_name, stem, walk};
use crate::xml::{Record, records};

const EXTENSIONS: [&str; 14] = [
    "mkv", "mp4", "m4v", "avi", "mov", "webm", "ts", "m2ts", "mpg", "mpeg", "wmv", "flv", "ogv",
    "3gp",
];

/// Folders of extra material, by the names Jellyfin and Plex give them.
const EXTRAS: [&str; 10] = [
    "extras",
    "trailers",
    "samples",
    "sample",
    "featurettes",
    "behind the scenes",
    "deleted scenes",
    "interviews",
    "shorts",
    "other",
];

/// What a folder of all movies is called. One with another name needs an `info.xml`.
const MOVIES: [&str; 4] = ["movies", "movie", "films", "film"];

/// Scans `roots` for videos, but not what is in one of the directories in `except`. What folders
/// say about shows and about all movies goes to `about`.
pub fn scan(
    fs: &dyn FileSystem,
    roots: &[PathBuf],
    except: &[PathBuf],
    about: &mut About,
) -> Vec<LibraryItem> {
    let not_extras = |dir: &Path| {
        let name = file_name(dir).to_ascii_lowercase();
        !EXTRAS.contains(&name.as_str()) && !except.iter().any(|other| other == dir)
    };
    let mut items = Vec::new();
    for root in roots {
        // The folders of one show, and those with any episode in them.
        let (mut shows, mut with_episodes) = (HashMap::new(), HashSet::new());
        let mut folders = Vec::new();
        walk(fs, root, &not_extras, &mut |dir, files| {
            let videos: Vec<_> = files.iter().filter(|path| is_video(path)).collect();
            if let Some(folder) = about::Folder::read(fs, dir, files) {
                folders.push((folder, videos.len() == 1));
            }
            if videos.is_empty() {
                return;
            }
            let folder = Folder::of(fs, dir, root);
            let first = items.len();
            items.extend(videos.iter().map(|path| {
                let alone = videos.len() == 1;
                let nfo = read_nfo(fs, path, alone);
                let art = movie_art(path, files, alone);
                video(path, &folder, nfo, art)
            }));
            let of = items[first..]
                .iter()
                .filter_map(|item| match &item.details {
                    ItemDetails::Video { show, .. } => show.clone(),
                    _ => None,
                });
            for show in of {
                if let Some(dir) = &folder.show_dir {
                    agree(&mut shows, dir, Some(Group::Show(show)));
                }
                with_episodes.extend(dir.ancestors().map(PathBuf::from));
            }
        });
        for (folder, has_one) in folders {
            let dir = &folder.dir;
            let is_of_movies = || {
                let name = file_name(dir).to_ascii_lowercase();
                // Or else it could be about one movie, or some of them.
                let is_top = dir == root || dir.parent() == Some(root);
                MOVIES.contains(&name.as_str())
                    || (folder.has_info && is_top && !has_one && !with_episodes.contains(dir))
            };
            match shows.get(dir) {
                Some(Some(show)) => about.add(Clone::clone(show), &folder.said),
                None if is_of_movies() => about.add(Group::Movies, &folder.said),
                _ => {}
            }
        }
    }
    items
}

fn is_video(path: &Path) -> bool {
    let name = stem(path).to_ascii_lowercase();
    EXTENSIONS.contains(&extension(path).as_str())
        && name != "sample"
        && !name.ends_with("-sample")
        && !name.ends_with("-trailer")
}

/// What the directory holding a video says about it.
struct Folder {
    /// The folder's own name, unless it is the scanned root.
    name: Option<String>,
    /// Where its show is, if it is of one, unless that is the scanned root.
    show_dir: Option<PathBuf>,
    /// The season a `Season 01` folder is for.
    season: Option<u32>,
    /// The show, from the show folder's `tvshow.nfo` or its name.
    show: Option<String>,
    /// What is known about the show itself.
    about_show: Metadata,
    /// Whether `show` came from `tvshow.nfo`, which settles that this is one.
    show_is_certain: bool,
}

impl Folder {
    fn of(fs: &dyn FileSystem, dir: &Path, root: &Path) -> Self {
        let below_root = |dir: &Path| (dir != root).then(|| file_name(dir));
        let name = below_root(dir);
        let season = name.as_deref().and_then(parse_season);
        let show_dir = match season {
            Some(_) => dir.parent().unwrap_or(dir),
            None => dir,
        };
        let xml = fs.read(&show_dir.join("tvshow.nfo")).unwrap_or_default();
        let record = records(&xml, &["tvshow"]).pop();
        let mut nfo = record.map(|(_, record)| record).unwrap_or_default();
        let nfo_title = nfo.remove("title");
        // The root itself is not a show, so its images are nobody's poster.
        let show_files = match below_root(show_dir) {
            Some(_) => files_in(fs, show_dir),
            None => Vec::new(),
        };
        Self {
            name,
            show_dir: below_root(show_dir).map(|_| show_dir.into()),
            season,
            about_show: Metadata {
                genre: nfo.remove("genre"),
                publisher: nfo.remove("studio"),
                series_description: nfo.remove("plot"),
                series_rating: rating(&xml, &nfo),
                ..art(&show_files, "")
            },
            show_is_certain: nfo_title.is_some() || season.is_some(),
            show: nfo_title.or_else(|| {
                let name = below_root(show_dir)?;
                Some(show_name(&name))
            }),
        }
    }
}

/// Cleans up a show's name. A year stays part of it, as `Show (2002)`: it is
/// what tells a show from its remake.
fn show_name(text: &str) -> String {
    let (title, tags) = split_tags(text);
    let title = despace(title);
    match tags.iter().find_map(|tag| parse_year(tag)) {
        Some(year) if !title.is_empty() => format!("{title} ({year})"),
        _ => title,
    }
}

/// The season a folder name denotes. Specials are season 0 by convention.
fn parse_season(name: &str) -> Option<u32> {
    let name = name.to_ascii_lowercase();
    if name == "specials" {
        return Some(0);
    }
    name.strip_prefix("season")?.trim().parse().ok()
}

/// What the `.nfo` of a video says.
#[derive(Default)]
struct Nfo {
    /// The name of its main element.
    kind: String,
    record: Record,
    rating: Option<Rating>,
}

/// Reads the `.nfo` for the video at `path`: the one sharing its name, or a
/// `movie.nfo` when the video has its folder to itself.
fn read_nfo(fs: &dyn FileSystem, path: &Path, alone: bool) -> Option<Nfo> {
    let own = path.with_extension("nfo");
    let xml = fs.read(&own).or_else(|error| {
        if alone {
            fs.read(&path.with_file_name("movie.nfo"))
        } else {
            Err(error)
        }
    });
    let xml = xml.ok()?;
    let record = records(&xml, &["movie", "episodedetails"])
        .into_iter()
        .next();
    if record.is_none() {
        // Commonly just a link to an online database, which is legitimate.
        tracing::debug!(path = %path.display(), "nfo holds no metadata");
    }
    let (kind, record) = record?;
    Some(Nfo {
        rating: rating(&xml, &record),
        kind,
        record,
    })
}

/// The rating in an `.nfo`, whose main element is `record`. Kodi lists one per
/// website, each with its scale; older files have a single one, out of ten.
fn rating(xml: &[u8], record: &Record) -> Option<Rating> {
    let votes = |record: &Record| record.get("votes")?.replace(',', "").parse().ok();
    let listed = records(xml, &["rating"]);
    let listed = listed.iter().filter_map(|(_, rating)| {
        let value = rating.get("value")?.parse().ok()?;
        let max = rating.get("@max").and_then(|max| max.parse().ok());
        let source = rating.get("@name").map(|name| match name.as_str() {
            "imdb" => "IMDb",
            "themoviedb" | "tmdb" => "TMDB",
            "default" => "",
            other => other,
        });
        let source = source.filter(|source| !source.is_empty());
        let preferred = rating.get("@default").is_some_and(|value| value == "true");
        let rating = Rating::new(value, max.unwrap_or(10.0), votes(rating), source)?;
        Some((preferred, rating))
    });
    // The first of those preferred, or else the first.
    let listed = listed.min_by_key(|(preferred, _)| !preferred);
    listed.map(|(_, rating)| rating).or_else(|| {
        let value = record.get("rating")?.parse().ok()?;
        Rating::new(value, 10.0, votes(record), None)
    })
}

/// The poster and backdrop among `files`, for the video or show whose images
/// are prefixed with `prefix` (empty for the folder's own).
fn art(files: &[PathBuf], prefix: &str) -> Metadata {
    let find = |names: &[&str]| {
        let names: Vec<_> = names.iter().map(|name| format!("{prefix}{name}")).collect();
        named(files, &names.iter().map(String::as_str).collect::<Vec<_>>())
    };
    Metadata {
        cover: find(&["poster", "folder", "cover", "movie"]),
        background: find(&["fanart", "backdrop", "background"]),
        ..Metadata::default()
    }
}

/// The artwork for the movie at `path`. Images named only `poster` count when
/// the movie has its folder to itself; otherwise they could be any movie's.
fn movie_art(path: &Path, files: &[PathBuf], alone: bool) -> Metadata {
    let mut found = art(files, &format!("{}-", stem(path)));
    if alone {
        found.fill(&art(files, ""));
    }
    found
}

fn video(path: &Path, folder: &Folder, nfo: Option<Nfo>, movie_art: Metadata) -> LibraryItem {
    let name = stem(path);
    let Nfo {
        kind: nfo_kind,
        record: nfo,
        rating,
    } = nfo.unwrap_or_default();
    let number = |key: &str| nfo.get(key).and_then(|value| value.parse().ok());
    let nfo_year = ["year", "premiered", "aired"]
        .iter()
        .find_map(|key| leading_year(nfo.get(*key)?));
    let described = Metadata {
        genre: nfo.get("genre").cloned(),
        description: nfo.get("plot").cloned(),
        publisher: nfo.get("studio").cloned(),
        rating,
        ..Metadata::default()
    };

    if let Some(episode) = parse_episode(&name, folder.season)
        .or_else(|| (nfo_kind == "episodedetails").then(Episode::default))
    {
        // A loose `Show S01E02.mkv` names its show; in a show's folder the
        // folder does, so that every episode agrees on the spelling.
        let from_name = Some(episode.show).filter(|show| !show.is_empty());
        let show = if folder.show_is_certain {
            folder.show.clone().or(from_name)
        } else {
            let own = nfo.get("showtitle").cloned();
            own.or(from_name).or_else(|| folder.show.clone())
        };
        let number_in_season = number("episode").or(episode.episode);
        let title = nfo.get("title").cloned().unwrap_or_else(|| {
            if !episode.title.is_empty() {
                episode.title
            } else if let Some(number) = number_in_season {
                format!("Episode {number}")
            } else {
                name.clone()
            }
        });
        let details = ItemDetails::Video {
            show: show.or_else(|| Some("Unknown show".into())),
            season: number("season").or(episode.season),
            episode: number_in_season,
        };
        return LibraryItem::new(title, path, nfo_year, details)
            .with(&described)
            .with(&folder.about_show);
    }

    let (title, year) = parse_movie(&name);
    // `Movie (2010)/movie.mkv`: the folder is the better name.
    let from_folder = folder
        .name
        .as_deref()
        .map(parse_movie)
        .filter(|(_, folder_year)| year.is_none() && folder_year.is_some());
    let (title, year) = from_folder.unwrap_or((title, year));
    let details = ItemDetails::Video {
        show: None,
        season: None,
        episode: None,
    };
    let title = nfo.get("title").cloned().unwrap_or(title);
    LibraryItem::new(title, path, nfo_year.or(year), details)
        .with(&described)
        .with(&movie_art)
}

/// An episode as its file name describes it.
#[derive(Default, PartialEq, Debug)]
struct Episode {
    show: String,
    season: Option<u32>,
    episode: Option<u32>,
    title: String,
}

/// Parses `Show S01E02 Title`, `Show 1x02 Title`, or, inside a season folder,
/// `02 - Title`.
fn parse_episode(name: &str, folder_season: Option<u32>) -> Option<Episode> {
    for (at, _) in name.char_indices() {
        // The marker starts a word, so `Class1e2` is not one.
        let boundary = name[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        if !boundary {
            continue;
        }
        if let Some((season, episode, rest)) = parse_marker(&name[at..]) {
            let show = show_name(name[..at].trim_end_matches([' ', '-', '.', '_']));
            return Some(Episode {
                show,
                season: Some(season),
                episode: Some(episode),
                title: clean_title(rest),
            });
        }
    }
    let season = folder_season?;
    let (episode, rest) = leading_number(name)?;
    Some(Episode {
        show: String::new(),
        season: Some(season),
        episode: Some(episode),
        title: clean_title(rest),
    })
}

/// Parses `S01E02` or `1x02` at the start of `text`, returning what follows.
fn parse_marker(text: &str) -> Option<(u32, u32, &str)> {
    let (digits, separators) = match text.strip_prefix(['S', 's']) {
        Some(rest) => (rest, ['E', 'e']),
        None => (text, ['x', 'X']),
    };
    let (season, rest) = take_digits(digits, 2)?;
    let rest = rest
        .trim_start_matches([' ', '.'])
        .strip_prefix(separators)?;
    let (episode, rest) = take_digits(rest, 3)?;
    // `1920x1080` and `S01E02foo` are something else.
    let ends = |c: char| !c.is_ascii_digit() && (!c.is_alphabetic() || c == 'E' || c == 'e');
    rest.chars().next().is_none_or(ends).then_some(())?;
    Some((season, episode, rest))
}

/// Takes a number of at most `max` digits off the front of `text`.
fn take_digits(text: &str, max: usize) -> Option<(u32, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    if end == 0 || end > max {
        return None;
    }
    Some((text[..end].parse().ok()?, &text[end..]))
}

/// Tidies the text after an episode marker into a title, dropping bracketed
/// tags and release details. Empty when nothing is left.
fn clean_title(text: &str) -> String {
    // The rest of a double episode's marker: `-E03` or `E03`.
    let text = text.trim_start_matches([' ', '-', '.', '_']);
    let text = match text.strip_prefix(['E', 'e']).map(|t| take_digits(t, 3)) {
        Some(Some((_, rest))) => rest,
        _ => text,
    };
    let first = text.find(['(', '[', '{']).unwrap_or(text.len());
    let spaced = despace(text[..first].trim_matches([' ', '-', '.', '_']));
    let words: Vec<_> = spaced
        .split_whitespace()
        .take_while(|word| !is_release_detail(word))
        .collect();
    words.join(" ").trim_end_matches([' ', '-']).into()
}

/// Whether a word describes the release rather than the work.
fn is_release_detail(word: &str) -> bool {
    const DETAILS: [&str; 16] = [
        "480p", "576p", "720p", "1080p", "2160p", "4k", "uhd", "bluray", "brrip", "bdrip",
        "webrip", "web-dl", "hdtv", "dvdrip", "x264", "x265",
    ];
    DETAILS.contains(&word.to_ascii_lowercase().as_str())
}

/// Parses `Movie (2010) - 1080p` or `Movie.2010.1080p` into title and year.
fn parse_movie(name: &str) -> (String, Option<u32>) {
    let (title, tags) = split_tags(name);
    if let Some(year) = tags.iter().find_map(|tag| parse_year(tag)) {
        return (despace(title), Some(year));
    }
    let spaced = despace(title);
    let words: Vec<_> = spaced.split_whitespace().collect();
    let end = words
        .iter()
        .position(|word| is_release_detail(word))
        .unwrap_or(words.len());
    // The last year-like word, and only in front of release details: `Blade
    // Runner 2049` is a title, `Blade Runner 2049 2017 1080p` has both.
    if end < words.len()
        && let Some(at) = (1..end).rev().find(|&i| parse_year(words[i]).is_some())
    {
        return (words[..at].join(" "), parse_year(words[at]));
    }
    if end == 0 {
        return (spaced, None);
    }
    (words[..end].join(" "), None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::MemoryFs;
    use hub_core::Language;

    fn summary(fs: &MemoryFs) -> Vec<String> {
        scan(fs, &["/v".into()], &[], &mut About::default())
            .into_iter()
            .map(|i| format!("{} | {}", i.title, i.subtitle(Language::English.texts())))
            .collect()
    }

    #[test]
    fn jellyfin_layout_is_understood() {
        let fs = MemoryFs::empty_files(&[
            "/v/Akira (1988).mkv",
            "/v/Heat (1995)/movie.mkv",
            "/v/Heat (1995)/trailers/heat.mkv",
            "/v/Heat (1995)/heat-trailer.mp4",
            "/v/Heat (1995)/poster.jpg",
            "/v/Firefly (2002)/Season 01/Firefly S01E02 The Train Job.mkv",
            "/v/Firefly (2002)/Season 01/03 - Bushwhacked.mkv",
            "/v/Firefly (2002)/Specials/Firefly S00E01.mkv",
            "/v/Loose.Show.S02E05.1080p.WEB-DL.mkv",
        ]);
        assert_eq!(
            summary(&fs),
            [
                "Akira | 1988",
                "Episode 5 | Loose Show · S02E05",
                "Bushwhacked | Firefly (2002) · S01E03",
                "The Train Job | Firefly (2002) · S01E02",
                "Episode 1 | Firefly (2002) · S00E01",
                "Heat | 1995",
            ]
        );
    }

    #[test]
    fn nfo_outranks_names() {
        let fs = MemoryFs::new([
            ("/v/m.mkv", ""),
            (
                "/v/m.nfo",
                "<movie><title>Real &amp; True</title><premiered>2001-02-03</premiered>
                <ratings><rating name=\"metacritic\" max=\"100\"><value>61</value></rating>
                <rating name=\"imdb\" max=\"10\" default=\"true\"><value>7.25</value>
                <votes>1,204</votes></rating></ratings></movie>",
            ),
            (
                "/v/Show/tvshow.nfo",
                "<tvshow><title>The Show</title><rating>8.1</rating></tvshow>",
            ),
            ("/v/Show/Season 1/Show S01E01.mkv", ""),
            (
                "/v/Show/Season 1/Show S01E01.nfo",
                "<episodedetails><title>Pilot</title><episode>1</episode></episodedetails>",
            ),
            ("/v/broken.mkv", ""),
            ("/v/broken.nfo", "<movie><title>Tru"),
        ]);
        assert_eq!(
            summary(&fs),
            [
                "broken | ",
                "Real & True | 2001",
                "Pilot | The Show · S01E01",
            ]
        );
        let items = scan(&fs, &["/v".into()], &[], &mut About::default());
        let about = |title: &str| {
            let item = items.iter().find(|item| item.title == title).unwrap();
            let ratings = [&item.metadata.rating, &item.metadata.series_rating];
            ratings.map(|rating| {
                rating
                    .as_ref()
                    .map(|rating| rating.label(Language::English.texts()))
                    .unwrap_or_default()
            })
        };
        assert_eq!(
            about("Real & True"),
            ["★ 7.3/10 · 1,204 ratings · IMDb", ""]
        );
        assert_eq!(about("Pilot"), ["", "★ 8.1/10"]);
    }

    #[test]
    fn posters_belong_to_their_own_movie_or_show() {
        let fs = MemoryFs::empty_files(&[
            "/v/A (2001).mkv",
            "/v/A (2001)-poster.jpg",
            "/v/B (2002).mkv",
            "/v/poster.jpg",
            "/v/C (2003)/C.mkv",
            "/v/C (2003)/Poster.PNG",
            "/v/C (2003)/fanart.jpg",
            "/v/Show/poster.jpg",
            "/v/Show/Season 1/Show S01E01.mkv",
        ]);
        let items = scan(&fs, &["/v".into()], &[], &mut About::default());
        let cover = |title: &str| {
            let item = items.iter().find(|item| item.title == title).unwrap();
            let cover = item.metadata.cover.as_ref()?;
            Some(cover.display().to_string())
        };
        assert_eq!(cover("A").as_deref(), Some("/v/A (2001)-poster.jpg"));
        assert_eq!(cover("B"), None, "a shared folder's poster is nobody's");
        assert_eq!(cover("C").as_deref(), Some("/v/C (2003)/Poster.PNG"));
        assert_eq!(cover("Episode 1").as_deref(), Some("/v/Show/poster.jpg"));
    }

    #[test]
    fn movie_names() {
        for (name, title, year) in [
            ("The.Movie.2010.1080p.BluRay", "The Movie", Some(2010)),
            ("Blade Runner 2049", "Blade Runner 2049", None),
            ("1917 (2019) - 4k", "1917", Some(2019)),
            ("2012", "2012", None),
            ("holiday_clip", "holiday clip", None),
            ("1080p", "1080p", None),
        ] {
            assert_eq!(parse_movie(name), (title.into(), year), "{name}");
        }
    }

    #[test]
    fn episode_markers() {
        let parse =
            |name| parse_episode(name, None).map(|e| (e.show, e.season, e.episode, e.title));
        for (name, show, season, episode, title) in [
            ("A Show - 1x02 - Name", "A Show", 1, 2, "Name"),
            ("Show (2002) s01e02-e03 Two", "Show (2002)", 1, 2, "Two"),
            ("S03E04", "", 3, 4, ""),
        ] {
            let expected = (show.into(), Some(season), Some(episode), title.into());
            assert_eq!(parse(name), Some(expected), "{name}");
        }
        for name in ["clip 1920x1080", "Apollo 13", "01 - Intro", "Été", ""] {
            assert_eq!(parse(name), None, "{name}");
        }
    }

    #[test]
    fn what_is_no_video_is_left_out() {
        let fs = MemoryFs::empty_files(&["/v/Up (2009).mkv", "/v/Hub/Games/Up/1.mkv"]);
        let items = scan(
            &fs,
            &["/v".into()],
            &["/v/Hub".into()],
            &mut About::default(),
        );
        assert_eq!(items.len(), 1);
    }
}
