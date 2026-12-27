//! What services answered, kept so as not to ask them again.

use crate::StorageError;

/// An answer as it was kept.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeptAnswer {
    /// When it was given, in seconds since the Unix epoch.
    pub fetched: u64,
    /// What it is; only who kept it can read that.
    pub text: String,
}

/// Keeps answers by a key. Both calls block, so they belong on a background thread.
pub trait Answers: Send + Sync {
    /// What is kept under each of `keys`. Together, as there are thousands at the start.
    fn answers(&self, keys: Vec<String>) -> Vec<Option<KeptAnswer>>;

    /// Keeps `answer` under `key`, in place of an earlier one.
    fn keep_answer(&self, key: &str, answer: KeptAnswer) -> Result<(), StorageError>;
}
