//! Every text of the interface.

pub const PAGE: &str = "Page";
pub const DIRECTION: &str = "Direction";
pub const LEFT_TO_RIGHT: &str = "Left to right";
pub const RIGHT_TO_LEFT: &str = "Right to left";
pub const STRIP: &str = "Long strip";
pub const TWO_PAGES: &str = "Two pages";
pub const COVER_ALONE: &str = "Cover by itself";
pub const FIT: &str = "Fit";
pub const FIT_SCREEN: &str = "Whole page";
pub const FIT_WIDTH: &str = "Width of the screen";
pub const SPLIT_WIDE: &str = "Split wide pages";
pub const CROP: &str = "Crop borders";
pub const BACKGROUND: &str = "Background";
pub const BLACK: &str = "Black";
pub const GRAY: &str = "Gray";
pub const WHITE: &str = "White";
pub const ON: &str = "On";
pub const OFF: &str = "Off";

pub const UP_NEXT: &str = "Up next";
pub const THE_END: &str = "The end";
pub const READ: &str = "Read";
pub const CLOSE: &str = "Close";

/// Where the page `first` is, counted from 1, with `last` beside it.
pub fn place(first: usize, last: usize, count: usize) -> String {
    if first == last {
        format!("{first} / {count}")
    } else {
        format!("{first}–{last} / {count}")
    }
}

/// In place of a page that cannot be read.
pub fn broken_page(page: usize) -> String {
    format!("Page {page} is damaged")
}

/// In place of a comic that cannot be opened.
pub fn cannot_open(name: &str, error: &str) -> String {
    format!("{name} cannot be opened: {error}")
}
