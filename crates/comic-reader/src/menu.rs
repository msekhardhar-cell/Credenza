//! The menu over a page: where one is, and how comics are shown.

use crate::settings::{Background, Choices, Direction, Fit, Settings};
use crate::texts;

/// A row of the menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    /// The page, to go to another.
    Page,
    Direction,
    TwoPages,
    CoverAlone,
    Fit,
    SplitWide,
    Crop,
    Background,
}

/// The rows that do something with these `settings`. Those that depend on a row come after
/// it, so that changing it does not move it.
pub fn rows(settings: &Settings) -> Vec<Row> {
    let is_strip = settings.direction == Direction::Strip;
    let pairs = settings.two_pages && !is_strip;
    let rows = [
        (Row::Page, true),
        (Row::Direction, true),
        (Row::TwoPages, !is_strip),
        (Row::CoverAlone, pairs),
        (Row::Fit, true),
        (Row::SplitWide, !pairs),
        (Row::Crop, true),
        (Row::Background, true),
    ];
    let rows = rows.into_iter().filter(|(_, applies)| *applies);
    rows.map(|(row, _)| row).collect()
}

impl Row {
    pub fn label(self) -> &'static str {
        match self {
            Row::Page => texts::PAGE,
            Row::Direction => texts::DIRECTION,
            Row::TwoPages => texts::TWO_PAGES,
            Row::CoverAlone => texts::COVER_ALONE,
            Row::Fit => texts::FIT,
            Row::SplitWide => texts::SPLIT_WIDE,
            Row::Crop => texts::CROP,
            Row::Background => texts::BACKGROUND,
        }
    }

    /// What is set; nothing for the page.
    pub fn value(self, settings: &Settings) -> &'static str {
        let on_off = |on| if on { texts::ON } else { texts::OFF };
        match self {
            Row::Page => "",
            Row::Direction => match settings.direction {
                Direction::LeftToRight => texts::LEFT_TO_RIGHT,
                Direction::RightToLeft => texts::RIGHT_TO_LEFT,
                Direction::Strip => texts::STRIP,
            },
            Row::TwoPages => on_off(settings.two_pages),
            Row::CoverAlone => on_off(settings.cover_alone),
            Row::Fit => match settings.fit {
                Fit::Screen => texts::FIT_SCREEN,
                Fit::Width => texts::FIT_WIDTH,
            },
            Row::SplitWide => on_off(settings.split_wide),
            Row::Crop => on_off(settings.crop),
            Row::Background => match settings.background {
                Background::Black => texts::BLACK,
                Background::Gray => texts::GRAY,
                Background::White => texts::WHITE,
            },
        }
    }

    /// The choice after the one in `settings`, or before it; nothing for the page.
    pub fn step(self, settings: &Settings, ahead: bool) -> Choices {
        let none = Choices::default();
        match self {
            Row::Page => none,
            Row::Direction => {
                let all = [
                    Direction::LeftToRight,
                    Direction::RightToLeft,
                    Direction::Strip,
                ];
                Choices {
                    direction: Some(around(&all, settings.direction, ahead)),
                    ..none
                }
            }
            Row::TwoPages => Choices {
                two_pages: Some(!settings.two_pages),
                ..none
            },
            Row::CoverAlone => Choices {
                cover_alone: Some(!settings.cover_alone),
                ..none
            },
            Row::Fit => Choices {
                fit: Some(around(&[Fit::Screen, Fit::Width], settings.fit, ahead)),
                ..none
            },
            Row::SplitWide => Choices {
                split_wide: Some(!settings.split_wide),
                ..none
            },
            Row::Crop => Choices {
                crop: Some(!settings.crop),
                ..none
            },
            Row::Background => {
                let all = [Background::Black, Background::Gray, Background::White];
                Choices {
                    background: Some(around(&all, settings.background, ahead)),
                    ..none
                }
            }
        }
    }
}

/// The one after `current` in `all`, or before it, starting over at the ends.
fn around<T: Copy + PartialEq>(all: &[T], current: T, ahead: bool) -> T {
    let at = all.iter().position(|one| *one == current).unwrap_or(0);
    let step = if ahead { 1 } else { all.len() - 1 };
    all[(at + step) % all.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_rows_that_do_something_are_shown() {
        let mut settings = Settings::default();
        let has = |settings: &Settings, row| rows(settings).contains(&row);
        assert!(has(&settings, Row::CoverAlone) && !has(&settings, Row::SplitWide));
        settings.two_pages = false;
        assert!(!has(&settings, Row::CoverAlone) && has(&settings, Row::SplitWide));
        settings.direction = Direction::Strip;
        assert!(!has(&settings, Row::TwoPages) && has(&settings, Row::SplitWide));
    }

    #[test]
    fn every_setting_can_be_stepped_through_and_back() {
        let settings = Settings::default();
        for row in rows(&settings).into_iter().skip(1) {
            let there = row.step(&settings, true);
            assert_ne!(there.settings(), settings, "{row:?}");
            let back = row.step(&there.settings(), false);
            assert_eq!(back.settings(), settings, "{row:?}");
            assert_ne!(row.value(&there.settings()), row.value(&settings));
        }
    }
}
