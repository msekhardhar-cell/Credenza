//! What Hub shows while an external player has the screen, for whoever comes back to its window
//! (ADR-0035).

use hub_traits::{NavInput, Target};

use crate::language::PlayingTexts;
use crate::library::ItemId;
use crate::view::ViewDialog;

/// The answer that stops the player, of the [`stop_options`](PlayingTexts::stop_options).
const STOP: usize = 1;

/// What is being played.
pub(crate) struct Playing {
    title: String,
    /// The item, unless a player was opened by itself.
    item: Option<ItemId>,
    stage: Stage,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// It goes on.
    Runs,
    /// Whether to stop it is being asked. This answer has focus.
    Asked(usize),
    /// It was asked to exit.
    Stopping,
}

impl Playing {
    pub(crate) fn new(title: String, item: Option<ItemId>) -> Self {
        Self {
            title,
            item,
            stage: Stage::Runs,
        }
    }

    pub(crate) fn item(&self) -> Option<ItemId> {
        self.item
    }

    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    /// Applies `input`, and returns whether the player is to be stopped now.
    pub(crate) fn handle(&mut self, input: NavInput) -> bool {
        let (stage, input) = match (self.stage, input) {
            // Clicking an answer is choosing it.
            (Stage::Runs, NavInput::Pick(Target::Answer(0))) => (self.stage, NavInput::Confirm),
            (Stage::Asked(_), NavInput::Pick(Target::Answer(answer @ 0..=STOP))) => {
                (Stage::Asked(answer), NavInput::Confirm)
            }
            other => other,
        };
        self.stage = match (stage, input) {
            (Stage::Runs, NavInput::Confirm) => Stage::Asked(0),
            (Stage::Asked(_), NavInput::Left) => Stage::Asked(0),
            (Stage::Asked(_), NavInput::Right) => Stage::Asked(STOP),
            (Stage::Asked(STOP), NavInput::Confirm) => Stage::Stopping,
            (Stage::Asked(_), NavInput::Confirm | NavInput::Back) => Stage::Runs,
            _ => return false,
        };
        self.stage == Stage::Stopping
    }

    /// The answer in focus.
    pub(crate) fn focused(&self) -> usize {
        match self.stage {
            Stage::Asked(answer) => answer,
            Stage::Runs | Stage::Stopping => 0,
        }
    }

    pub(crate) fn view(&self, texts: &'static PlayingTexts) -> ViewDialog {
        let title = &self.title;
        let (title, options) = match self.stage {
            Stage::Runs => (title.clone(), &texts.playing_options[..]),
            Stage::Asked(_) => ((texts.stop_question)(title), &texts.stop_options[..]),
            Stage::Stopping => ((texts.stopping)(title), &[][..]),
        };
        ViewDialog {
            title,
            options,
            focused: self.focused(),
        }
    }
}

#[cfg(test)]
mod tests {
    use NavInput::{Back, Confirm, Down, Left, Pick, Right};

    use super::*;
    use crate::language::Language;

    fn press(playing: &mut Playing, inputs: &[NavInput]) -> Vec<bool> {
        inputs.iter().map(|input| playing.handle(*input)).collect()
    }

    fn shown(playing: &Playing) -> (String, usize, usize) {
        let view = playing.view(&Language::English.texts().playing);
        (view.title, view.options.len(), view.focused)
    }

    #[test]
    fn stopping_has_to_be_confirmed_and_happens_once() {
        let mut playing = Playing::new("Zelda".into(), None);
        assert_eq!(press(&mut playing, &[Back, Down, Right]), [false; 3]);
        assert_eq!(shown(&playing), ("Zelda".into(), 1, 0));
        assert_eq!(press(&mut playing, &[Confirm]), [false]);
        assert_eq!(shown(&playing), ("Stop Zelda?".into(), 2, 0));
        // It goes on by default, and when going back.
        assert_eq!(press(&mut playing, &[Confirm]), [false]);
        assert_eq!(press(&mut playing, &[Confirm, Right, Back]), [false; 3]);
        assert_eq!(shown(&playing).1, 1);
        let inputs = [Confirm, Right, Left, Right, Confirm, Confirm];
        let stops = [false, false, false, false, true, false];
        assert_eq!(press(&mut playing, &inputs), stops);
        assert_eq!(shown(&playing), ("Stopping Zelda…".into(), 0, 0));
    }

    #[test]
    fn answers_can_be_clicked() {
        let click = |answer| Pick(Target::Answer(answer));
        let mut playing = Playing::new("Zelda".into(), None);
        assert_eq!(
            press(&mut playing, &[click(1), Pick(Target::Tab(0))]),
            [false; 2]
        );
        assert_eq!(shown(&playing).1, 1);
        assert_eq!(press(&mut playing, &[click(0), click(0)]), [false; 2]);
        assert_eq!(shown(&playing).1, 1);
        assert_eq!(press(&mut playing, &[click(0), click(1)]), [false, true]);
    }
}
