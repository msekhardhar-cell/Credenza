//! What the user can choose.

use serde::{Deserialize, Serialize};

/// The order of files. Folders come first in all of them.
#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Sort {
    #[default]
    Name,
    Newest,
    Largest,
}

impl Sort {
    /// The one after it, or before it, starting over at the ends.
    pub fn step(self, ahead: bool) -> Self {
        match (self, ahead) {
            (Self::Name, true) | (Self::Largest, false) => Self::Newest,
            (Self::Newest, true) | (Self::Name, false) => Self::Largest,
            (Self::Largest, true) | (Self::Newest, false) => Self::Name,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case", default)]
pub struct Settings {
    pub sort: Sort,
    /// Whether to show files whose names begin with a dot.
    pub hidden: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorting_can_be_stepped_through_and_back() {
        for sort in [Sort::Name, Sort::Newest, Sort::Largest] {
            assert_eq!(sort.step(true).step(false), sort);
            assert_eq!(sort.step(true).step(true).step(true), sort);
        }
    }
}
