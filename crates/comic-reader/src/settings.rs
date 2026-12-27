//! How comics are shown, and where that is said: by whoever starts the reader, by the comic,
//! or by the user in the menu.

use serde::{Deserialize, Serialize};

/// The way pages follow each other.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Direction {
    #[serde(rename = "ltr")]
    LeftToRight,
    #[serde(rename = "rtl")]
    RightToLeft,
    /// One below the other, without gaps.
    #[serde(rename = "strip")]
    Strip,
}

/// How large pages are before zooming in.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// As large as they are seen whole. A strip is as wide as the screen is high.
    Screen,
    /// As wide as the screen.
    Width,
}

/// What is around the pages.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Background {
    Black,
    Gray,
    White,
}

/// Everything that can be set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub direction: Direction,
    /// Whether two pages are shown side by side, on a screen that is wide enough.
    pub two_pages: bool,
    /// Whether the first page is shown by itself then, as the cover of a book is.
    pub cover_alone: bool,
    pub fit: Fit,
    /// Whether a page that is two pages is shown as those, one after the other.
    pub split_wide: bool,
    /// Whether empty borders are cut off.
    pub crop: bool,
    pub background: Background,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            direction: Direction::LeftToRight,
            two_pages: true,
            cover_alone: true,
            fit: Fit::Screen,
            split_wide: false,
            crop: false,
            background: Background::Black,
        }
    }
}

/// What somebody chose. The rest is up to others.
#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case", default)]
pub struct Choices {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub two_pages: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_alone: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<Fit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split_wide: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
}

impl Choices {
    /// These, and what is in `others` where these say nothing.
    #[must_use]
    pub fn or(self, others: Self) -> Self {
        Self {
            direction: self.direction.or(others.direction),
            two_pages: self.two_pages.or(others.two_pages),
            cover_alone: self.cover_alone.or(others.cover_alone),
            fit: self.fit.or(others.fit),
            split_wide: self.split_wide.or(others.split_wide),
            crop: self.crop.or(others.crop),
            background: self.background.or(others.background),
        }
    }

    /// Only those that `others` say nothing about.
    #[must_use]
    pub fn without(self, others: Self) -> Self {
        fn keep<T>(own: Option<T>, other: Option<T>) -> Option<T> {
            own.filter(|_| other.is_none())
        }
        Self {
            direction: keep(self.direction, others.direction),
            two_pages: keep(self.two_pages, others.two_pages),
            cover_alone: keep(self.cover_alone, others.cover_alone),
            fit: keep(self.fit, others.fit),
            split_wide: keep(self.split_wide, others.split_wide),
            crop: keep(self.crop, others.crop),
            background: keep(self.background, others.background),
        }
    }

    /// The settings these make, with the usual ones for the rest.
    pub fn settings(self) -> Settings {
        let usual = Settings::default();
        Settings {
            direction: self.direction.unwrap_or(usual.direction),
            two_pages: self.two_pages.unwrap_or(usual.two_pages),
            cover_alone: self.cover_alone.unwrap_or(usual.cover_alone),
            fit: self.fit.unwrap_or(usual.fit),
            split_wide: self.split_wide.unwrap_or(usual.split_wide),
            crop: self.crop.unwrap_or(usual.crop),
            background: self.background.unwrap_or(usual.background),
        }
    }
}

/// Everybody who has a say, with the user's own settings last.
#[derive(Clone, Copy, Default, Debug)]
pub struct Layers {
    /// What was changed in the menu since the start.
    pub changed: Choices,
    /// What the reader was started with.
    pub given: Choices,
    /// The direction it was started with for comics that do not say theirs.
    pub given_direction: Option<Direction>,
    /// The user's own settings.
    pub own: Choices,
}

impl Layers {
    /// What others than the user say about a comic, which may say that it is
    /// `right_to_left`.
    fn given(&self, right_to_left: bool) -> Choices {
        let said = right_to_left.then_some(Direction::RightToLeft);
        self.given.or(Choices {
            direction: said.or(self.given_direction),
            ..Choices::default()
        })
    }

    /// The settings that count for a comic.
    pub fn settings(&self, right_to_left: bool) -> Settings {
        let given = self.given(right_to_left);
        self.changed.or(given).or(self.own).settings()
    }

    /// Takes a `change` made in the menu while reading a comic. It counts until the end. The
    /// user's own settings only change where nobody else had said something: one comic must
    /// not change all others.
    pub fn change(&mut self, change: Choices, right_to_left: bool) {
        self.changed = change.or(self.changed);
        let own = change.without(self.given(right_to_left));
        self.own = own.or(self.own);
    }
}

#[cfg(test)]
mod tests {
    use Direction::{LeftToRight, RightToLeft, Strip};

    use super::*;

    fn direction(direction: Direction) -> Choices {
        Choices {
            direction: Some(direction),
            ..Choices::default()
        }
    }

    #[test]
    fn the_closest_word_counts() {
        let mut layers = Layers::default();
        assert_eq!(layers.settings(false), Settings::default());
        layers.own = direction(Strip);
        assert_eq!(layers.settings(false).direction, Strip);
        // The comic knows better than what is meant for all.
        assert_eq!(layers.settings(true).direction, RightToLeft);
        layers.given_direction = Some(LeftToRight);
        assert_eq!(layers.settings(false).direction, LeftToRight);
        assert_eq!(layers.settings(true).direction, RightToLeft);
        // What is meant for this one knows better still.
        layers.given = direction(LeftToRight);
        assert_eq!(layers.settings(true).direction, LeftToRight);
        layers.change(direction(Strip), true);
        assert_eq!(layers.settings(true).direction, Strip);
    }

    #[test]
    fn only_what_nobody_else_said_becomes_the_users_own() {
        let mut layers = Layers {
            given: Choices {
                crop: Some(true),
                ..Choices::default()
            },
            ..Layers::default()
        };
        let crop = |crop| Choices {
            crop: Some(crop),
            ..Choices::default()
        };
        layers.change(crop(false), false);
        layers.change(direction(LeftToRight), true);
        assert_eq!(layers.own, Choices::default());
        assert!(!layers.settings(false).crop);
        layers.change(direction(Strip), false);
        assert_eq!(layers.own, direction(Strip));
    }

    #[test]
    fn choices_are_stored_by_name() {
        let choices = Choices {
            two_pages: Some(false),
            ..direction(RightToLeft)
        };
        let text = serde_json::to_string(&choices).unwrap();
        assert_eq!(text, r#"{"direction":"rtl","two-pages":false}"#);
        assert_eq!(serde_json::from_str::<Choices>(&text).unwrap(), choices);
    }
}
