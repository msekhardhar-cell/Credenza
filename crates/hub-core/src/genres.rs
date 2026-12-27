//! Genres as something to choose by. Every source has words of its own for them, and some put
//! several into one text. What is shown about an item stays as its source has it.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::text::folded;

/// What sources call the same, in the form of [`key`], and what it is called here.
const SAME: &[(&str, &[&str])] = &[
    (
        "Role-playing",
        &["rpg", "roleplay", "roleplayingrpg", "rolesplaying"],
    ),
    ("Sci-fi", &["scifi", "sciencefiction", "sf"]),
    (
        "Sci-fi & fantasy",
        &["scififantasy", "sciencefictionfantasy"],
    ),
    ("Sports", &["sport"]),
    (
        "Racing",
        &["race", "racingdriving", "driving", "racedriving"],
    ),
    (
        "Platform",
        &["platformer", "platforms", "platformers", "jumpnrun"],
    ),
    ("Puzzle", &["puzzles", "puzzler"]),
    ("Shooter", &["shooters", "shooting"]),
    ("Shoot 'em up", &["shootemup", "shmup", "shootthemup"]),
    ("Beat 'em up", &["beatemup", "beatthemup", "brawler"]),
    ("Fighting", &["fighter", "fight"]),
    ("Strategy", &["strategic"]),
    ("Simulation", &["simulator", "simulations", "sim"]),
    ("Board game", &["board", "boardgames", "tabletop"]),
    ("Card game", &["card", "cards", "cardgames"]),
    ("Animation", &["animated", "cartoon", "cartoons"]),
    ("Children", &["childrens", "kids", "kid"]),
    ("Documentary", &["documentaries"]),
    ("Biography", &["biographical", "biopic"]),
    ("Musical", &["musicals"]),
    ("Superhero", &["superheroes"]),
    ("Electronic", &["electronica"]),
    ("Hip-hop", &["hiphop", "hiphoprap", "raphiphop"]),
    ("R&B", &["rb", "rnb", "rhythmblues", "rhythmandblues"]),
    ("Alternative", &["alternativerock", "altrock"]),
    ("Classical", &["classic"]),
    ("Soundtrack", &["soundtracks", "ost", "score"]),
];

/// The same, to be looked up: this is asked for every item there is.
static KNOWN: LazyLock<HashMap<String, Genre>> = LazyLock::new(|| {
    let all = SAME.iter().flat_map(|(name, others)| {
        let genre = Genre {
            key: key(name).into(),
            name: (*name).into(),
        };
        let others = others.iter().map(|other| other.to_string());
        let keys = others.chain([key(name)]);
        keys.map(move |key| (key, genre.clone()))
    });
    all.collect()
});

/// A genre. Two are the same if they are only spelled differently.
#[derive(Clone, Debug)]
pub struct Genre {
    key: Box<str>,
    name: Box<str>,
}

impl PartialEq for Genre {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for Genre {}

impl PartialOrd for Genre {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Genre {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key.cmp(&other.key)
    }
}

impl Genre {
    /// The genre that is called `name`, if that is a name at all.
    pub fn new(name: &str) -> Option<Self> {
        let name = name.trim();
        let key = key(name);
        if key.is_empty() {
            return None;
        }
        // "Puzzle game" is no more than "Puzzle", but there is nothing before "Games".
        let plain = [key.strip_suffix("games"), key.strip_suffix("game")];
        let plain = plain.into_iter().flatten().find(|key| !key.is_empty());
        let same = |key: &str| KNOWN.get(key).cloned();
        if let Some(known) = same(&key).or_else(|| same(plain?)) {
            return Some(known);
        }
        let name = match plain {
            Some(_) => name.rsplit_once([' ', '-']).map_or(name, |(name, _)| name),
            None => name,
        };
        Some(Self {
            key: plain.unwrap_or(&key).into(),
            name: name.into(),
        })
    }

    /// Those in a `text`, which has them one after another.
    pub(crate) fn all_in(text: &str) -> Vec<Self> {
        let mut genres = Vec::new();
        for genre in text.split([',', ';', '/', '|']).filter_map(Self::new) {
            if !genres.contains(&genre) {
                genres.push(genre);
            }
        }
        genres
    }

    /// What it is called.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// `name` without all that is written in more than one way.
fn key(name: &str) -> String {
    let letters = folded(name).filter(|c| c.is_alphanumeric());
    letters.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<String> {
        let genres = Genre::all_in(text).into_iter();
        genres.map(|genre| genre.name().to_string()).collect()
    }

    #[test]
    fn genres_are_told_apart_and_named_once() {
        assert_eq!(names("Comedy, Drama"), ["Comedy", "Drama"]);
        assert_eq!(
            names("RPG / Role-Playing;Roleplaying (RPG)"),
            ["Role-playing"]
        );
        assert_eq!(names("Role playing game"), ["Role-playing"]);
        assert_eq!(names("Science Fiction|Sci-Fi"), ["Sci-fi"]);
        assert_eq!(
            names("Puzzle game, Tower Defense Games"),
            ["Puzzle", "Tower Defense"]
        );
        assert_eq!(names("Board Game"), ["Board game"]);
        assert_eq!(names(" , — ,"), [""; 0]);
        assert_eq!(names("Game"), ["Game"]);
    }

    #[test]
    fn unknown_words_are_kept_and_differ_by_more_than_their_spelling() {
        assert_eq!(names("Nhạc Trịnh"), ["Nhạc Trịnh"]);
        assert_eq!(Genre::new("nhac trinh"), Genre::new("Nhạc Trịnh"));
        assert_eq!(Genre::new("COMEDY"), Genre::new("Comedy"));
        assert_ne!(Genre::new("Horror"), Genre::new("Comedy"));
    }
}
