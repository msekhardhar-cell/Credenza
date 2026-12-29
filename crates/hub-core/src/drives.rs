//! Drives that are plugged in and taken out while Hub runs (ADR-0100).

use std::path::PathBuf;

/// One that can be read now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Drive {
    /// What the system knows it by.
    pub id: String,
    pub name: String,
    /// Where what is on it can be found. Never empty.
    pub folders: Vec<PathBuf>,
    /// Whether what was written is still on its way, so that it can be taken out after that.
    pub is_leaving: bool,
}

/// What came of something about the drive with this name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DriveNotice {
    /// It can be taken out.
    Out(String),
    /// Something still uses it.
    InUse(String),
    /// It cannot be read, or not let go of, and why.
    Failed(String, String),
}
