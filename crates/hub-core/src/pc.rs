//! Games for the PC, which are programs of their own (ADR-0079).

use std::path::PathBuf;

/// A game that the user added.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PcGame {
    /// The program, which the game is known by.
    pub program: PathBuf,
    /// What it is started with, as for a shell.
    pub arguments: String,
}
