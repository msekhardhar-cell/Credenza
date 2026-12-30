//! A question over everything else, which has to be answered before anything goes on.

use crate::drivers::Driver;
use crate::language::Texts;
use crate::library::ItemId;
use crate::system::System;
use crate::view::{ViewDialog, Zone};

/// The answer that leaves Hub, of the [`leave_options`](Texts::leave_options).
pub(crate) const LEAVE: usize = 1;
/// The answers after it, which are only there if the computer can be told.
pub(crate) const RESTART: usize = 2;
pub(crate) const TURN_OFF: usize = 3;
/// The answer that goes on with what is tried out, of the
/// [`keep_display_options`](crate::language::SettingsTexts::keep_display_options).
pub(crate) const KEEP: usize = 1;
/// The answer that opens the page of the network, of the
/// [`sign_in_options`](crate::language::NetworkTexts::sign_in_options).
pub(crate) const SIGN_IN: usize = 1;

/// The answer that installs drivers, of the
/// [`drivers_options`](crate::language::SettingsTexts::drivers_options).
pub(crate) const INSTALL: usize = 1;
/// The answer that starts the computer again with them, of the
/// [`drivers_ready_options`](crate::language::SettingsTexts::drivers_ready_options).
pub(crate) const RESTART_NOW: usize = 1;

/// What the computer is to do once Hub has ended (ADR-0097).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ending {
    Restart,
    TurnOff,
}

/// What there is to say or ask about BIOS files that are missing (ADR-0048).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BiosQuestion {
    /// The id of the emulator that lacks them.
    pub emulator: String,
    /// What they are for. There is at least one.
    pub lacks: Vec<Lack>,
    /// The game that is to be played once they are there.
    pub game: Option<ItemId>,
    /// Whether that is not to go on where it was left.
    pub anew: bool,
    /// How far this is.
    pub stage: BiosStage,
}

/// A console whose games do not start without a BIOS file that is missing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lack {
    /// The console.
    pub system: System,
    /// Where these games were sold, if there is one for others.
    pub region: Option<String>,
}

/// How far getting BIOS files is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BiosStage {
    /// Hub is looking for them.
    Looking,
    /// It has not found them. The user may know the folder they are in.
    Missing,
    /// They are not in the folder that the user chose.
    NotThere,
}

/// What a question is about.
pub(crate) enum About {
    /// Whether to leave Hub, perhaps with the computer.
    Leaving {
        with_computer: bool,
    },
    /// Whether to open the page that a network wants to be seen first.
    SigningIn,
    /// Whether to go on with a display that is tried out.
    KeepingDisplay,
    /// Whether to install these drivers, which are so large.
    Drivers {
        which: Vec<Driver>,
        size: u32,
    },
    /// Whether to start the computer again, now that they are there.
    DriversReady,
    Bios(BiosQuestion),
}

/// The question that is being asked.
pub(crate) struct Asking {
    pub(crate) about: About,
    /// The answer in focus.
    pub(crate) focused: usize,
    /// Where focus was, and returns to.
    pub(crate) from: Zone,
}

impl Asking {
    pub(crate) fn options(&self, texts: &'static Texts) -> &'static [&'static str] {
        match &self.about {
            About::Leaving {
                with_computer: true,
            } => &texts.leave_options,
            About::Leaving {
                with_computer: false,
            } => &texts.leave_options[..RESTART],
            About::SigningIn => &texts.network.sign_in_options,
            About::KeepingDisplay => &texts.settings.keep_display_options,
            About::Drivers { .. } => &texts.settings.drivers_options,
            About::DriversReady => &texts.settings.drivers_ready_options,
            About::Bios(question) => match question.stage {
                BiosStage::Looking => &texts.bios.looking_options,
                BiosStage::Missing | BiosStage::NotThere => &texts.bios.options,
            },
        }
    }

    pub(crate) fn view(&self, texts: &'static Texts) -> ViewDialog {
        let title = match &self.about {
            About::Leaving { .. } => texts.leave_question.into(),
            About::SigningIn => texts.network.sign_in_question.into(),
            About::KeepingDisplay => texts.settings.keep_display_question.into(),
            About::Drivers { which, size } => (texts.settings.drivers_question)(which, *size),
            About::DriversReady => texts.settings.drivers_ready.into(),
            About::Bios(question) => {
                let title = match question.stage {
                    BiosStage::Looking => texts.bios.looking,
                    BiosStage::Missing => texts.bios.needed,
                    BiosStage::NotThere => texts.bios.not_there,
                };
                let consoles: Vec<_> = question.lacks.iter().map(Lack::name).collect();
                title(&consoles.iter().map(String::as_str).collect::<Vec<_>>())
            }
        };
        ViewDialog {
            title,
            options: self.options(texts),
            focused: self.focused,
        }
    }
}

impl Lack {
    /// Of all games for `system`, or only of those from a `region`.
    pub fn new(system: System, region: Option<&str>) -> Self {
        Self {
            system,
            region: region.map(Into::into),
        }
    }

    fn name(&self) -> String {
        let label = self.system.label();
        match &self.region {
            Some(region) => format!("{label} ({region})"),
            None => label.into(),
        }
    }
}
