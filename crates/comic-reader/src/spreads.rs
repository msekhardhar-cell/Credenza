//! Which pages are shown together.

use crate::book::Size;
use crate::settings::{Direction, Settings};

/// One of the two pages on a page that is both.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Half {
    Left,
    Right,
}

/// What is shown as one page.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Leaf {
    /// The page, counted from 0.
    pub page: usize,
    /// Which half of it, or `None` for all of it.
    pub half: Option<Half>,
}

impl Leaf {
    fn whole(page: usize) -> Self {
        Self { page, half: None }
    }
}

/// What is shown at the same time: one leaf or two, in the order they are read.
pub type Spread = Vec<Leaf>;

/// The spreads that pages of these `sizes` make. Two pages are side by side only if there is
/// `room` for them.
pub fn spreads(sizes: &[Size], settings: &Settings, room: bool) -> Vec<Spread> {
    let is_strip = settings.direction == Direction::Strip;
    if settings.two_pages && room && !is_strip {
        return pairs(sizes, settings.cover_alone);
    }
    let leaves = sizes.iter().enumerate().flat_map(|(page, size)| {
        let halves = match settings.direction {
            Direction::RightToLeft => [Half::Right, Half::Left],
            Direction::LeftToRight | Direction::Strip => [Half::Left, Half::Right],
        };
        if settings.split_wide && size.is_wide() {
            let half = |half| Leaf {
                page,
                half: Some(half),
            };
            halves.map(half).to_vec()
        } else {
            vec![Leaf::whole(page)]
        }
    });
    leaves.map(|leaf| vec![leaf]).collect()
}

/// Pairs of pages, as in a book. One that is two already is by itself, so there is no need to
/// split it.
fn pairs(sizes: &[Size], cover_alone: bool) -> Vec<Spread> {
    let mut spreads: Vec<Spread> = Vec::new();
    // Whether the last spread waits for a second page.
    let mut open = false;
    for (page, size) in sizes.iter().enumerate() {
        let alone = size.is_wide() || (page == 0 && cover_alone);
        match spreads.last_mut() {
            Some(last) if open && !alone => {
                last.push(Leaf::whole(page));
                open = false;
            }
            _ => {
                spreads.push(vec![Leaf::whole(page)]);
                open = !alone;
            }
        }
    }
    spreads
}

#[cfg(test)]
mod tests {
    use super::*;

    const TALL: Size = Size {
        width: 2,
        height: 3,
    };
    const WIDE: Size = Size {
        width: 4,
        height: 3,
    };

    /// The spreads as text: `0 1-2 3L`.
    fn shown(sizes: &[Size], settings: Settings, room: bool) -> String {
        let leaf = |leaf: &Leaf| {
            let half = match leaf.half {
                None => "",
                Some(Half::Left) => "L",
                Some(Half::Right) => "R",
            };
            format!("{}{half}", leaf.page)
        };
        let spread = |spread: &Spread| spread.iter().map(leaf).collect::<Vec<_>>().join("-");
        let all = spreads(sizes, &settings, room);
        all.iter().map(spread).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn pages_are_paired_as_in_a_book() {
        let settings = Settings::default();
        assert_eq!(shown(&[TALL; 6], settings, true), "0 1-2 3-4 5");
        let together = Settings {
            cover_alone: false,
            ..settings
        };
        assert_eq!(shown(&[TALL; 5], together, true), "0-1 2-3 4");
        assert_eq!(shown(&[TALL; 3], settings, false), "0 1 2");
        assert_eq!(shown(&[], settings, true), "");
    }

    #[test]
    fn a_wide_page_is_by_itself_or_split() {
        let sizes = [TALL, TALL, WIDE, TALL, TALL];
        let mut settings = Settings {
            split_wide: true,
            ..Settings::default()
        };
        assert_eq!(shown(&sizes, settings, true), "0 1 2 3-4");
        settings.two_pages = false;
        assert_eq!(shown(&sizes, settings, true), "0 1 2L 2R 3 4");
        settings.direction = Direction::RightToLeft;
        assert_eq!(shown(&sizes, settings, true), "0 1 2R 2L 3 4");
        settings.split_wide = false;
        assert_eq!(shown(&sizes, settings, true), "0 1 2 3 4");
    }

    #[test]
    fn a_strip_never_has_pages_side_by_side() {
        let settings = Settings {
            direction: Direction::Strip,
            ..Settings::default()
        };
        assert_eq!(shown(&[TALL; 3], settings, true), "0 1 2");
    }
}
