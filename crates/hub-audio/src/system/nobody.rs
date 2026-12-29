//! Where nobody can be asked what there is to play on.

use super::{Place, State};

/// How far Hub may go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reach {
    Look,
    Own,
    Everything,
}

/// The sound of the system, of which nothing is known here.
pub enum SystemSound {}

impl SystemSound {
    pub fn open(
        _: Reach,
        _: fn(u32) -> bool,
        _: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    pub fn finish(self) {
        match self {}
    }

    pub fn state(&self) -> Option<State> {
        match *self {}
    }

    pub fn keep(&self, _: Option<Place>) {
        match *self {}
    }

    pub fn play_at(&self, _: Option<Place>) {
        match *self {}
    }

    pub fn set_volume(&self, _: Option<&str>, _: u32) {
        match *self {}
    }

    pub fn set_muted(&self, _: Option<&str>, _: bool) {
        match *self {}
    }

    pub fn record_from(&self, _: &str) {
        match *self {}
    }

    pub fn set_record_volume(&self, _: u32) {
        match *self {}
    }
}
