//! Games, from the databases and thumbnails RetroArch itself uses.
//!
//! There is no search: a console's database and the list of its thumbnails are
//! fetched whole, and matched here.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use hub_core::{Candidate, Metadata, Service, System, thumbnail_name};
use serde::Deserialize;

use super::{Found, Source, candidate};
use crate::client::{Client, LookupError};
use crate::matching::{encode, normalize};
use crate::rdb::{self, Release};
use crate::subject::Subject;

const INTERVAL: Duration = Duration::from_millis(200);
/// How many games to offer for a name.
const MOST_CANDIDATES: usize = 50;
const BOXES: &str = "Named_Boxarts";
const SNAPS: &str = "Named_Snaps";

#[derive(Default)]
pub struct Libretro {
    /// Box art names (without extension) by database.
    listings: HashMap<&'static str, Listing>,
    /// The console asked about last. Subjects come in order of console, and
    /// databases are large, so one is kept at a time.
    releases: Option<(System, Releases)>,
}

#[derive(Default)]
struct Listing {
    names: Vec<String>,
    /// Indices into `names` by normalized title.
    by_title: HashMap<String, Vec<usize>>,
}

/// The game databases of one console.
#[derive(Default)]
struct Releases {
    all: Vec<Release>,
    /// Indices into `all` by normalized title.
    by_title: HashMap<String, Vec<usize>>,
    /// Indices into `all` by file name, without extension.
    by_file: HashMap<String, usize>,
}

#[derive(Deserialize)]
struct Tree {
    tree: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    path: String,
}

impl Source for Libretro {
    fn service(&self) -> Service {
        Service::Libretro
    }

    fn look_up(
        &mut self,
        subject: &Subject,
        entry: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Option<Found>, LookupError> {
        let (Subject::Game {
            system,
            file,
            title,
        }
        | Subject::GameFacts {
            system,
            file,
            title,
        }) = subject
        else {
            return Ok(None);
        };
        let Some(system) = System::from_label(system) else {
            return Ok(None);
        };
        // There is no database of these.
        if system == System::Pc {
            return Ok(None);
        }
        // An entry is known by its full name, and what goes by names can go by that.
        let chosen = entry.map(|entry| (entry.to_string(), split(entry).0.to_string()));
        let (file, title) = chosen
            .as_ref()
            .map_or((file, title), |(file, title)| (file, title));
        if matches!(subject, Subject::GameFacts { .. }) {
            let metadata = self.releases(system, client)?.facts(file, title);
            let metadata = match entry {
                // In place of the code.
                Some(_) if system.files_are_codes() => Some(Metadata {
                    title: Some(title.clone()),
                    ..metadata.unwrap_or_default()
                }),
                _ => metadata,
            };
            return Ok(metadata.map(|metadata| Found {
                metadata,
                ..Found::default()
            }));
        }
        // Thumbnails go by the full name, arcade files by a code such as `sf2`.
        let named = if system.files_are_codes() {
            self.releases(system, client)?.named(file)
        } else {
            None
        };
        let file = named.as_ref().unwrap_or(file);
        for database in system.databases() {
            let Some(name) = self.listing(database, client)?.find(file, title) else {
                continue;
            };
            let name = encode(&format!("{name}.png"));
            let url = |kind: &str| {
                let repository = repository(database);
                format!(
                    "https://raw.githubusercontent.com/libretro-thumbnails/{repository}/master/{kind}/{name}"
                )
            };
            return Ok(Some(Found {
                cover: Some(url(BOXES)),
                // Named alike. Listing them as well would double the calls to
                // GitHub's API, which allows only 60 an hour; if there is none,
                // fetching it says so.
                background: Some(url(SNAPS)),
                ..Found::default()
            }));
        }
        Ok(None)
    }

    /// Many names are symbolic links to another region's image, which are served
    /// as a file containing the name they point to.
    fn image(&self, url: &str, client: &mut Client<'_>) -> Result<Option<Vec<u8>>, LookupError> {
        let Some(bytes) = client.file(url)? else {
            return Ok(None);
        };
        let target = (bytes.len() < 512)
            .then(|| std::str::from_utf8(&bytes).ok())
            .flatten()
            .filter(|target| target.ends_with(".png") && !target.contains('/'));
        match (target, url.rsplit_once('/')) {
            (Some(target), Some((folder, _))) => {
                client.image(&format!("{folder}/{}", encode(target)))
            }
            _ => Ok(crate::client::image_extension(&bytes).map(|_| bytes)),
        }
    }

    fn candidates(
        &mut self,
        name: &str,
        system: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Vec<Candidate>, LookupError> {
        let system = system.and_then(System::from_label);
        let Some(system) = system.filter(|system| *system != System::Pc) else {
            return Ok(Vec::new());
        };
        let releases = self.releases(system, client)?.named_like(name).into_iter();
        let releases = releases.map(|release| {
            let year = release.year.map(|year| year.to_string());
            let about = [year, release.publisher.clone()];
            candidate(&release.name, release.name.clone(), about)
        });
        Ok(releases.collect())
    }
}

impl Libretro {
    fn releases(
        &mut self,
        system: System,
        client: &mut Client<'_>,
    ) -> Result<&Releases, LookupError> {
        let kept = self.releases.take().filter(|(kept, _)| *kept == system);
        let current = match kept {
            Some(current) => current,
            None => {
                let mut all = Vec::new();
                for database in system.databases() {
                    let url = format!(
                        "https://raw.githubusercontent.com/libretro/libretro-database/master/rdb/{}",
                        encode(&format!("{database}.rdb"))
                    );
                    let data = client.data(&url)?;
                    let releases = data.as_deref().and_then(rdb::releases);
                    if releases.is_none() {
                        tracing::warn!(database, "no usable game database");
                    }
                    all.extend(releases.unwrap_or_default());
                }
                (system, Releases::new(all, system.files_are_codes()))
            }
        };
        Ok(&self.releases.insert(current).1)
    }

    fn listing(
        &mut self,
        database: &'static str,
        client: &mut Client<'_>,
    ) -> Result<&Listing, LookupError> {
        use std::collections::hash_map::Entry::{Occupied, Vacant};
        match self.listings.entry(database) {
            Occupied(listing) => Ok(listing.into_mut()),
            Vacant(slot) => {
                let url = format!(
                    "https://api.github.com/repos/libretro-thumbnails/{}/git/trees/master:{BOXES}",
                    repository(database)
                );
                let tree: Option<Tree> = client.json(&url, INTERVAL)?;
                let entries = tree.map(|tree| tree.tree).unwrap_or_default();
                Ok(slot.insert(Listing::new(entries.into_iter().map(|entry| entry.path))))
            }
        }
    }
}

impl Releases {
    /// Indexes `all`; by file name only if `coded`, as those names mean
    /// something only where they are a standard.
    fn new(all: Vec<Release>, coded: bool) -> Self {
        let mut releases = Self::default();
        for (index, release) in all.iter().enumerate() {
            let title = normalize(split(&release.name).0);
            releases.by_title.entry(title).or_default().push(index);
            if let Some((file, _)) = release.rom_name.rsplit_once('.')
                && coded
            {
                releases.by_file.entry(file.into()).or_insert(index);
            }
        }
        releases.all = all;
        releases
    }

    /// The full name of the release whose file is called `file`.
    fn named(&self, file: &str) -> Option<String> {
        let index = *self.by_file.get(file)?;
        Some(self.all[index].name.clone())
    }

    /// The releases that have the most words of `name` in theirs, those with the least
    /// besides first.
    fn named_like(&self, name: &str) -> Vec<&Release> {
        let name = normalize(name);
        let wanted: HashSet<&str> = name.split(' ').filter(|word| !word.is_empty()).collect();
        let mut seen = HashSet::new();
        let releases = self.all.iter().filter(|release| !altered(release));
        let releases = releases.filter_map(|release| {
            let title = normalize(&release.name);
            let words: HashSet<&str> = title.split(' ').collect();
            let shared = wanted.intersection(&words).count();
            (shared > 0).then_some((Reverse(shared), words.len(), release))
        });
        let mut releases: Vec<_> = releases
            // A database has a game once for each of its files.
            .filter(|(_, _, release)| seen.insert(release.name.as_str()))
            .collect();
        releases.sort_by_key(|(shared, words, release)| (*shared, *words, &release.name));
        let releases = releases.into_iter().map(|(_, _, release)| release);
        releases.take(MOST_CANDIDATES).collect()
    }

    /// What is known about a game. Databases record a fact for one release and
    /// leave it out for the next, so each comes from the closest that has it.
    fn facts(&self, file: &str, title: &str) -> Option<Metadata> {
        let named = self.named(file);
        let name = named.as_deref().unwrap_or(file);
        let titles = [normalize(split(name).0), normalize(title)];
        let mut releases: Vec<&Release> = titles
            .iter()
            .filter(|title| !title.is_empty())
            .find_map(|title| self.by_title.get(title))?
            .iter()
            .map(|&index| &self.all[index])
            .filter(|release| !altered(release))
            .collect();
        releases.sort_by_key(|release| closeness(&release.name, name));

        let text = |get: fn(&Release) -> &Option<String>| {
            releases.iter().find_map(|release| get(release).clone())
        };
        let metadata = Metadata {
            year: releases
                .iter()
                .filter_map(|release| release.year)
                .find(|year| (1950..2100).contains(year)),
            genre: text(|release| &release.genre),
            developer: text(|release| &release.developer),
            publisher: text(|release| &release.publisher),
            players: releases.iter().find_map(|release| release.players),
            // Often only the name again.
            description: releases
                .iter()
                .filter_map(|release| Some((release, release.description.as_ref()?)))
                .find(|(release, about)| !about.starts_with(&release.name))
                .map(|(_, about)| about.clone()),
            title: named.as_deref().map(|name| split(name).0.into()),
            ..Metadata::default()
        };
        (metadata != Metadata::default()).then_some(metadata)
    }
}

/// Whether a release is not the original game: a hack, a bootleg or a fan
/// translation, whose publisher and year are its own.
fn altered(release: &Release) -> bool {
    let publisher = release.publisher.as_deref().unwrap_or_default();
    let tags = split(&release.name).1;
    matches!(publisher, "hack" | "bootleg")
        || tags.contains('[')
        || ["Hack", "Pirate", "bootleg"]
            .iter()
            .any(|tag| tags.contains(tag))
}

/// Orders releases of one title by how close they are to the one called `file`.
fn closeness<'a>(name: &'a str, file: &str) -> impl Ord + use<'a> {
    let region = split(file).1.split([')', ',']).next().unwrap_or_default();
    let tags = split(name).1;
    let other_region = region.is_empty() || !tags.contains(region);
    let unfinished = ["Beta", "Proto", "Demo", "Sample", "Pirate", "Hack"];
    let unfinished = unfinished.iter().any(|tag| tags.contains(tag));
    // English releases first where the region cannot decide.
    let foreign = !["USA", "World", "Europe"].iter().any(|r| tags.contains(r));
    (
        name != file,
        unfinished,
        other_region,
        foreign,
        tags.len(),
        name,
    )
}

impl Listing {
    fn new(files: impl Iterator<Item = String>) -> Self {
        let mut listing = Self::default();
        for file in files {
            if let Some(name) = file.strip_suffix(".png") {
                let title = normalize(split(name).0);
                let index = listing.names.len();
                listing.by_title.entry(title).or_default().push(index);
                listing.names.push(name.into());
            }
        }
        listing
    }

    /// The thumbnail for a game: the one of the same name, or else of another
    /// release of the same title, preferably from the same region.
    fn find(&self, file: &str, title: &str) -> Option<&str> {
        let as_listed = |name: &str| {
            let name = thumbnail_name(name);
            name.trim_end_matches(".png").to_string()
        };
        let file = as_listed(file);
        let titles = [normalize(split(&file).0), normalize(&as_listed(title))];
        let candidates = titles
            .iter()
            .filter(|title| !title.is_empty())
            .find_map(|title| self.by_title.get(title))?;
        let names = candidates.iter().map(|&index| self.names[index].as_str());

        names.min_by_key(|name| closeness(name, &file))
    }
}

/// Splits a No-Intro name into its title and its tags, without the first
/// bracket: `A (USA) (Rev 1)` is `A` and `USA) (Rev 1)`.
fn split(name: &str) -> (&str, &str) {
    name.split_once(" (").unwrap_or((name, ""))
}

/// The repository for a database. GitHub allows no spaces in the name.
fn repository(database: &str) -> String {
    database.replace(' ', "_")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeHttp, PNG, client};

    fn listing(names: &[&str]) -> Listing {
        Listing::new(names.iter().map(|name| format!("{name}.png")))
    }

    #[test]
    fn exact_names_win_then_the_same_region_of_the_same_title() {
        let games = listing(&[
            "Chrono Trigger (Japan)",
            "Chrono Trigger (USA) (Beta)",
            "Chrono Trigger (USA)",
            "Final Fantasy III (USA)",
            "Final Fantasy VII (Europe) (Disc 1)",
            "Final Fantasy VII (USA) (Disc 1)",
            "Legend of Zelda, The (USA)",
            "Q_bert (USA)",
        ]);
        let find = |file: &str, title: &str| games.find(file, title);
        assert_eq!(
            find("Chrono Trigger (Japan)", ""),
            Some("Chrono Trigger (Japan)")
        );
        assert_eq!(
            find("Chrono Trigger (USA) (Rev 1)", ""),
            Some("Chrono Trigger (USA)")
        );
        assert_eq!(
            find("Final Fantasy VII (USA)", ""),
            Some("Final Fantasy VII (USA) (Disc 1)")
        );
        assert_eq!(find("ct", "Chrono Trigger"), Some("Chrono Trigger (USA)"));
        assert_eq!(
            find("zelda", "The Legend of Zelda"),
            Some("Legend of Zelda, The (USA)")
        );
        assert_eq!(find("q", "Q*bert"), Some("Q_bert (USA)"));
        assert_eq!(find("Final Fantasy (USA)", "Final Fantasy"), None);
    }

    #[test]
    fn a_linked_image_is_followed_within_its_folder() {
        let http = FakeHttp::new(&[
            ("https://r/Named_Boxarts/A.png", b"B (USA).png"),
            ("https://r/Named_Boxarts/B%20%28USA%29.png", PNG),
            ("https://r/Named_Boxarts/C.png", b"../../evil.png"),
        ]);
        let mut client = client(&http);
        let source = Libretro::default();
        let image = source.image("https://r/Named_Boxarts/A.png", &mut client);
        assert_eq!(image.unwrap().as_deref(), Some(PNG));
        let image = source.image("https://r/Named_Boxarts/C.png", &mut client);
        assert_eq!(image.unwrap(), None);
    }

    #[test]
    fn a_console_is_listed_once() {
        let api = "https://api.github.com/repos/libretro-thumbnails/Nintendo_-_Super_Nintendo_Entertainment_System/git/trees/master:Named_Boxarts";
        let http = FakeHttp::new(&[(api, br#"{"tree":[{"path":"A (USA).png"}]}"#)]);
        let mut client = client(&http);
        let mut source = Libretro::default();
        for (title, matches) in [("A", true), ("B", false)] {
            let subject = Subject::Game {
                system: System::Snes.label().into(),
                file: format!("{title} (USA)"),
                title: title.into(),
            };
            let found = source.look_up(&subject, None, &mut client).unwrap();
            assert_eq!(found.is_some_and(|f| f.cover.is_some()), matches);
        }
        assert_eq!(http.requests(), [api]);
    }

    fn release(name: &str, rom_name: &str) -> Release {
        Release {
            name: name.into(),
            rom_name: rom_name.into(),
            ..Release::default()
        }
    }

    #[test]
    fn facts_come_from_the_closest_release_that_has_them() {
        let text = |text: &str| Some(text.to_string());
        let games = Releases::new(
            vec![
                Release {
                    year: Some(2020),
                    publisher: text("hack"),
                    ..release("Okami (USA)", "")
                },
                Release {
                    description: text("Okami (USA)"),
                    ..release("Okami (USA)", "")
                },
                Release {
                    year: Some(2007),
                    genre: text("Adventure"),
                    description: text("A wolf."),
                    ..release("Okami (Europe)", "")
                },
                Release {
                    year: Some(2006),
                    ..release("Okami (Japan)", "")
                },
                release("Bare (USA)", ""),
            ],
            false,
        );
        let facts = games.facts("Okami (USA)", "Okami").unwrap();
        assert_eq!(facts.year, Some(2007));
        assert_eq!(facts.genre.as_deref(), Some("Adventure"));
        assert_eq!(facts.description.as_deref(), Some("A wolf."));
        assert_eq!((facts.publisher, facts.title), (None, None));
        let japanese = games.facts("Okami (Japan)", "Okami").unwrap();
        assert_eq!(japanese.year, Some(2006));
        assert_eq!(games.facts("Bare (USA)", "Bare"), None);
        assert_eq!(games.facts("Other (USA)", "Other"), None);
    }

    #[test]
    fn an_arcade_code_stands_for_the_full_name() {
        let base = "https://raw.githubusercontent.com";
        let database =
            format!("{base}/libretro/libretro-database/master/rdb/FBNeo%20-%20Arcade%20Games.rdb");
        let data = rdb::tests::database(&[&[
            (
                "name",
                Ok("Street Fighter II: The World Warrior (World 910522)"),
            ),
            ("rom_name", Ok("sf2.zip")),
            ("releaseyear", Err(1991)),
        ]]);
        let api = "https://api.github.com/repos/libretro-thumbnails/FBNeo_-_Arcade_Games/git/trees/master:Named_Boxarts";
        let listing =
            br#"{"tree":[{"path":"Street Fighter II_ The World Warrior (World 910522).png"}]}"#;
        let http = FakeHttp::new(&[(&database, &data), (api, listing)]);
        let mut client = client(&http);
        let mut source = Libretro::default();
        let [system, file, title] = ["Arcade", "sf2", "sf2"].map(String::from);
        let facts = Subject::GameFacts {
            system: system.clone(),
            file: file.clone(),
            title: title.clone(),
        };
        let facts = source.look_up(&facts, None, &mut client).unwrap().unwrap();
        assert_eq!(facts.metadata.year, Some(1991));
        assert_eq!(
            facts.metadata.title.as_deref(),
            Some("Street Fighter II: The World Warrior")
        );
        let art = Subject::Game {
            system,
            file,
            title,
        };
        let art = source.look_up(&art, None, &mut client).unwrap().unwrap();
        assert!(art.cover.unwrap().contains("Street%20Fighter%20II_"));
        assert_eq!(http.requests().len(), 2, "the database is fetched once");

        // A code nobody knows can be told what it is.
        let unknown = Subject::GameFacts {
            system: "Arcade".into(),
            file: "sf2hack".into(),
            title: "sf2hack".into(),
        };
        assert_eq!(source.look_up(&unknown, None, &mut client).unwrap(), None);
        let offered = source.candidates("street fighter", Some("Arcade"), &mut client);
        let entry = offered.unwrap().remove(0).entry;
        let found = source.look_up(&unknown, Some(&entry.id), &mut client);
        let found = found.unwrap().unwrap().metadata;
        assert_eq!(found.year, Some(1991));
        let title = "Street Fighter II: The World Warrior";
        assert_eq!(found.title.as_deref(), Some(title));
    }

    #[test]
    fn games_are_offered_by_the_words_they_share() {
        let releases = [
            release("Zelda II (USA)", ""),
            release("Legend of Zelda, The (USA) (Rev 1)", ""),
            release("Legend of Zelda, The (USA)", ""),
            release("Legend of Zelda, The (USA)", "again"),
            release("Legend of Zelda, The (USA) (Hack)", ""),
            release("Mario (USA)", ""),
        ];
        let games = Releases::new(releases.into(), false);
        let names = games.named_like("The Legend of Zelda!").into_iter();
        let names: Vec<_> = names.map(|release| release.name.as_str()).collect();
        let expected = [
            "Legend of Zelda, The (USA)",
            "Legend of Zelda, The (USA) (Rev 1)",
            "Zelda II (USA)",
        ];
        assert_eq!(names, expected);
        assert!(games.named_like("!").is_empty());
    }
}
