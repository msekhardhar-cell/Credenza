//! The browser that comes with Hub (ADR-0083).

/// How it is with the browser.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Browser {
    /// It is not installed.
    NotInstalled,
    /// It is being installed, and so far, in percent.
    Installing(u8),
    /// It can be opened.
    Ready,
}
