//! What the `file-explorer` hears. It has nothing to say but that it is ready.

use serde::Deserialize;

/// What Hub asks the explorer for: nothing yet but to end.
#[derive(Deserialize, Debug)]
pub enum Asked {}
