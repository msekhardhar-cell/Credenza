//! What items have to be like to be found, besides their type and what they are in.

use std::collections::BTreeSet;

use crate::genres::Genre;
use crate::language::Texts;
use crate::library::{ContentKind, LibraryItem, Rating};

/// How far the user is with something.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
pub enum Status {
    /// Not yet begun.
    #[default]
    New,
    /// Begun. A game or music that was played is no further.
    Begun,
    /// Read or watched to the end.
    Done,
}

impl Status {
    /// Each of them.
    pub const ALL: [Self; 3] = [Self::New, Self::Begun, Self::Done];
}

/// The scores to choose from, in percent.
const RATINGS: [u8; 5] = [90, 80, 70, 60, 50];

/// The numbers of players to choose from.
const PLAYERS: [u32; 4] = [1, 2, 3, 4];

/// All of these have to hold, as far as there are any.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Conditions {
    /// One of its genres.
    pub genre: Option<Genre>,
    /// The first year of the ten it is from.
    pub decade: Option<u32>,
    /// How many can play at once: alone if it is one, and else at least that many.
    pub players: Option<u32>,
    /// What people think of it at least, in percent.
    pub rating: Option<u8>,
    /// How far the user is with it.
    pub status: Option<Status>,
}

impl Conditions {
    /// Whether there are none.
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether all of them hold for `item`, or for the show, album or series it is part of if it
    /// is to stand for that.
    pub(crate) fn hold(&self, item: &LibraryItem, for_work: bool) -> bool {
        let Self {
            genre,
            decade,
            players,
            rating,
            status,
        } = self;
        let metadata = &item.metadata;
        let is_status = status.is_none_or(|status| status == item.status);
        let is_year = |first: u32| metadata.year.is_some_and(|year| decade_of(year) == first);
        let has_players = |least: u32| {
            let most = metadata.players;
            most.is_some_and(|most| if least == 1 { most == 1 } else { most >= least })
        };
        is_status
            && decade.is_none_or(is_year)
            && players.is_none_or(has_players)
            && rating.is_none_or(|least| score(item, for_work).is_some_and(|own| own >= least))
            && genre
                .as_ref()
                .is_none_or(|genre| item.genres.contains(genre))
    }

    /// What they are, for a name.
    pub(crate) fn names(&self, kind: Option<ContentKind>, texts: &Texts) -> Vec<String> {
        let filter = &texts.filter;
        let genre = self.genre.as_ref().map(|genre| genre.name().to_string());
        let names = [
            genre,
            self.decade.map(filter.decade),
            self.players.map(filter.at_least_players),
            self.rating.map(filter.at_least_rating),
            self.status
                .map(|status| (filter.is_status)(kind, status).to_string()),
        ];
        names.into_iter().flatten().collect()
    }
}

fn decade_of(year: u32) -> u32 {
    year - year % 10
}

/// What people think of `item`, or else of what it is part of; or the other way round.
fn score(item: &LibraryItem, for_work: bool) -> Option<u8> {
    let metadata = &item.metadata;
    let (own, series) = (&metadata.rating, &metadata.series_rating);
    let (first, second) = if for_work {
        (series, own)
    } else {
        (own, series)
    };
    first.as_ref().or(second.as_ref()).map(Rating::percent)
}

/// What there is to choose from among some items. Without a choice there is nothing.
#[derive(Clone, Default)]
pub(crate) struct Choices {
    pub(crate) genres: Vec<Genre>,
    pub(crate) decades: Vec<u32>,
    pub(crate) players: Vec<u32>,
    pub(crate) ratings: Vec<u8>,
    pub(crate) statuses: Vec<Status>,
}

impl Choices {
    pub(crate) fn among<'a>(items: impl Iterator<Item = &'a LibraryItem>, for_works: bool) -> Self {
        let mut genres = BTreeSet::new();
        let mut decades = BTreeSet::new();
        let mut most_players = 0;
        let mut alone = false;
        let mut best = None;
        let mut has = [false; 3];
        for item in items {
            let metadata = &item.metadata;
            genres.extend(&item.genres);
            decades.extend(metadata.year.map(decade_of));
            most_players = most_players.max(metadata.players.unwrap_or(0));
            alone |= metadata.players == Some(1);
            best = best.max(score(item, for_works));
            has[item.status as usize] = true;
        }
        let players = PLAYERS.into_iter();
        let players = players.filter(|least| match least {
            1 => alone,
            least => most_players >= *least,
        });
        let ratings = RATINGS.into_iter();
        let ratings = ratings.filter(|least| best.is_some_and(|best| best >= *least));
        let statuses = Status::ALL.into_iter().filter(|s| has[*s as usize]);
        let mut choices = Self {
            genres: genres.into_iter().cloned().collect(),
            decades: decades.into_iter().rev().collect(),
            players: players.collect(),
            ratings: ratings.collect(),
            statuses: statuses.collect(),
        };
        if choices.statuses.len() < 2 {
            choices.statuses.clear();
        }
        choices
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::ItemDetails;

    fn rated(percent: u8) -> Option<Rating> {
        Rating::new(percent.into(), 100.0, None, None)
    }

    fn item(
        year: Option<u32>,
        genre: &str,
        players: Option<u32>,
        rating: Option<u8>,
    ) -> LibraryItem {
        let details = ItemDetails::Game {
            system: "S".into(),
            region: None,
        };
        let mut item = LibraryItem::new("x", "/x", year, details);
        item.genres = Genre::all_in(genre);
        item.metadata.players = players;
        item.metadata.rating = rating.and_then(rated);
        item
    }

    #[test]
    fn each_condition_holds_by_itself() {
        let game = item(Some(1994), "RPG, Action", Some(3), Some(84));
        let holds = |conditions: Conditions| conditions.hold(&game, false);
        let usual = Conditions::default;
        assert!(holds(usual()) && usual().is_empty());
        for (name, expected) in [("Role-Playing", true), ("action", true), ("Puzzle", false)] {
            let genre = Genre::new(name);
            assert_eq!(holds(Conditions { genre, ..usual() }), expected, "{name}");
        }
        for (first, expected) in [(1980, false), (1990, true), (2000, false)] {
            let decade = Some(first);
            assert_eq!(holds(Conditions { decade, ..usual() }), expected);
        }
        for (least, expected) in [(1, false), (2, true), (3, true), (4, false)] {
            let players = Some(least);
            assert_eq!(holds(Conditions { players, ..usual() }), expected);
        }
        for (least, expected) in [(80, true), (90, false)] {
            let rating = Some(least);
            assert_eq!(holds(Conditions { rating, ..usual() }), expected);
        }
        for (status, expected) in [(Status::New, true), (Status::Begun, false)] {
            let status = Some(status);
            assert_eq!(holds(Conditions { status, ..usual() }), expected);
        }
        // All of them, or none.
        let both = Conditions {
            decade: Some(1990),
            players: Some(4),
            ..usual()
        };
        assert!(!holds(both));
        // What is not known holds nothing.
        let unknown = item(None, "", None, None);
        let decade = Some(1990);
        assert!(!Conditions { decade, ..usual() }.hold(&unknown, false));
    }

    #[test]
    fn a_work_has_the_rating_of_the_whole() {
        let mut episode = item(None, "", None, Some(95));
        episode.metadata.series_rating = rated(60);
        let conditions = Conditions {
            rating: Some(90),
            ..Conditions::default()
        };
        assert!(conditions.hold(&episode, false));
        assert!(!conditions.hold(&episode, true));
    }

    #[test]
    fn only_what_there_is_can_be_chosen() {
        let mut items = [
            item(Some(1994), "RPG, Action", Some(1), Some(84)),
            item(Some(2003), "action", Some(2), None),
        ];
        let choices = Choices::among(items.iter(), false);
        let genres: Vec<_> = choices.genres.iter().map(Genre::name).collect();
        assert_eq!(genres, ["Action", "Role-playing"]);
        assert_eq!(choices.decades, [2000, 1990]);
        assert_eq!(choices.players, [1, 2]);
        assert_eq!(choices.ratings, [80, 70, 60, 50]);
        assert!(choices.statuses.is_empty(), "all are the same");
        items[1].status = Status::Begun;
        let statuses = Choices::among(items.iter(), false).statuses;
        assert_eq!(statuses, [Status::New, Status::Begun]);
    }
}
