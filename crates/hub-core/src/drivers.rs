//! Drivers that Fedora leaves out, and that this machine could use (ADR-0106).

/// One that Hub can have installed, or two that belong together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Driver {
    /// Those with which cards of Intel make videos, for new ones and for old ones. The system finds out
    /// which of them works.
    IntelVideo,
    /// The same for AMD.
    AmdVideo,
}

impl Driver {
    pub const ALL: [Self; 2] = [Self::IntelVideo, Self::AmdVideo];

    /// What it is stored as, and what the machine is asked for.
    pub fn id(self) -> &'static str {
        match self {
            Self::IntelVideo => "intel",
            Self::AmdVideo => "amd",
        }
    }

    /// How much there is to download, in megabytes.
    pub fn size(self) -> u32 {
        match self {
            Self::IntelVideo => 10,
            Self::AmdVideo => 15,
        }
    }
}

/// How the machine is with them.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Drivers {
    /// Those that would help and are not there.
    pub missing: Vec<Driver>,
    /// Whether the user has said no to all of these.
    pub is_refused: bool,
    /// Whether the user had them installed since Hub started. How that goes is a
    /// [`SystemUpdate`](crate::SystemUpdate).
    pub is_asked_for: bool,
    /// Whether a graphics card can make videos, which was tried. Nothing while that is not known.
    pub records: Option<bool>,
}

/// What is to be done about them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DriverRequest {
    /// Ask the user, who wants that now.
    Ask,
    /// Install those that are missing.
    Install,
    /// Do not ask about these again.
    Refuse,
}

impl Drivers {
    /// How much there is to download, in megabytes.
    pub(crate) fn size(&self) -> u32 {
        self.missing.iter().map(|driver| driver.size()).sum()
    }
}
