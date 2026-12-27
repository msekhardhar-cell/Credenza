//! A question over everything else, which has to be answered before anything goes on.

use crate::language::Texts;
use crate::library::ItemId;
use crate::system::System;
use crate::view::{ViewDialog, Zone};

/// The answer that leaves Hub, of the [`leave_options`](Texts::leave_options).
pub(crate) const LEAVE: usize = 1;

/// What there is to say or ask about BIOS files that are missing (ADR-0048).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BiosQuestion {
    /// The id of the emulator that lacks them.
    pub emulator: String,
    /// The consoles they are for. There is at least one.
    pub systems: Vec<System>,
    /// The game that is to be played once they are there.
    pub game: Option<ItemId>,
    /// Whether that is not to go on where it was left.
    pub anew: bool,
    /// How far this is.
    pub stage: BiosStage,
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
    /// Whether to leave Hub.
    Leaving,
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
            About::Leaving => &texts.leave_options,
            About::Bios(question) => match question.stage {
                BiosStage::Looking => &texts.bios.looking_options,
                BiosStage::Missing | BiosStage::NotThere => &texts.bios.options,
            },
        }
    }

    pub(crate) fn view(&self, texts: &'static Texts) -> ViewDialog {
        let title = match &self.about {
            About::Leaving => texts.leave_question.into(),
            About::Bios(question) => {
                let title = match question.stage {
                    BiosStage::Looking => texts.bios.looking,
                    BiosStage::Missing => texts.bios.needed,
                    BiosStage::NotThere => texts.bios.not_there,
                };
                title(&question.consoles())
            }
        };
        ViewDialog {
            title,
            options: self.options(texts),
            focused: self.focused,
        }
    }
}

impl BiosQuestion {
    /// What the consoles are called.
    pub(crate) fn consoles(&self) -> Vec<&'static str> {
        self.systems.iter().map(|system| system.label()).collect()
    }
}
