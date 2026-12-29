//! What has the focus, what is open over the music, and what a press does then.

use crate::menu::{Row, VOLUME_STEP};
use crate::playback::{Action, Mode};
use crate::press::Press;
use crate::queue::Queue;

/// How many tracks of the queue there is room for.
pub fn room(mode: &Mode) -> usize {
    if mode.decorated { 7 } else { 10 }
}

/// A button under the bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    Previous,
    Toggle,
    Next,
    /// The next visual.
    Visual,
    Favorite,
    Queue,
    Menu,
}

impl Control {
    pub const ALL: [Self; 7] = [
        Self::Previous,
        Self::Toggle,
        Self::Next,
        Self::Visual,
        Self::Favorite,
        Self::Queue,
        Self::Menu,
    ];

    /// The one that is so many buttons further to the right, or the last on the way.
    fn beside(self, by: isize, mode: &Mode) -> Self {
        let there = |control: &Self| match control {
            // Not everybody keeps favorites.
            Self::Favorite => mode.favorite.is_some(),
            // There is a record in place of it.
            Self::Visual => !mode.decorated,
            _ => true,
        };
        let there: Vec<_> = Self::ALL.into_iter().filter(there).collect();
        let at = there.iter().position(|control| *control == self);
        let to = at.unwrap_or(0).saturating_add_signed(by);
        there[to.min(there.len() - 1)]
    }
}

/// What has the focus while nothing is open.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Focus {
    /// The place in the track.
    #[default]
    Bar,
    Button(Control),
}

/// What there is on a row of the queue, from the left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Track,
    /// Moves the track.
    Up,
    Down,
    /// Takes it out.
    Remove,
}

impl Part {
    pub const ALL: [Self; 4] = [Self::Track, Self::Up, Self::Down, Self::Remove];

    fn beside(self, by: isize) -> Self {
        let at = (self as usize).saturating_add_signed(by);
        Self::ALL[at.min(Self::ALL.len() - 1)]
    }
}

/// What is over the music, with the row that has the focus.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    Queue(usize, Part),
    Menu(usize),
}

/// What a press asks for.
#[derive(Clone, PartialEq, Debug)]
pub enum Wish {
    Act(Action),
    /// To go through the track for as long as the button is held.
    Seek {
        ahead: bool,
    },
    /// The user has seen enough.
    Leave,
}

#[derive(Default, Debug)]
pub struct View {
    pub overlay: Option<Overlay>,
    pub focus: Focus,
}

impl View {
    /// Takes a press, while `queue` is played like `mode` says, and the controls are `shown` or
    /// not.
    pub fn press(&mut self, press: Press, queue: &Queue, mode: &Mode, shown: bool) -> Option<Wish> {
        let act = match press {
            Press::Toggle => Some(Action::Toggle),
            Press::Click(control) => self.push(control, queue, mode),
            Press::Menu => self.push(Control::Menu, queue, mode),
            _ => match self.overlay {
                None => return self.press_bare(press, queue, mode, shown),
                Some(Overlay::Queue(row, part)) => self.press_queue(press, (row, part), queue),
                Some(Overlay::Menu(row)) => self.press_menu(press, row, mode),
            },
        };
        act.map(Wish::Act)
    }

    /// Does what a button does.
    fn push(&mut self, control: Control, queue: &Queue, mode: &Mode) -> Option<Action> {
        let act = match control {
            Control::Previous => Action::Previous,
            Control::Toggle => Action::Toggle,
            Control::Next => Action::Next,
            Control::Visual => Row::Visual.step(mode, true),
            Control::Favorite if mode.favorite.is_none() => return None,
            Control::Favorite => Action::Favorite,
            Control::Queue => {
                self.overlay = match self.overlay {
                    Some(Overlay::Queue(..)) => None,
                    _ => (!queue.is_empty()).then(|| Overlay::Queue(queue.at(), Part::Track)),
                };
                return None;
            }
            Control::Menu => {
                self.overlay = match self.overlay {
                    Some(Overlay::Menu(_)) => None,
                    _ => Some(Overlay::Menu(0)),
                };
                return None;
            }
        };
        Some(act)
    }

    fn press_bare(
        &mut self,
        press: Press,
        queue: &Queue,
        mode: &Mode,
        shown: bool,
    ) -> Option<Wish> {
        // Nobody sees what has the focus. Up and down show it, and everything else is for the
        // music.
        if !shown {
            if matches!(press, Press::Up | Press::Down) {
                return None;
            }
            self.focus = Focus::Bar;
        }
        let act = match (press, self.focus) {
            (Press::Left, Focus::Bar) => return Some(Wish::Seek { ahead: false }),
            (Press::Right, Focus::Bar) => return Some(Wish::Seek { ahead: true }),
            (Press::Confirm, Focus::Bar) => Action::Toggle,
            (Press::Back, Focus::Bar) => return Some(Wish::Leave),
            (Press::Down, Focus::Bar) => {
                self.focus = Focus::Button(Control::Toggle);
                return None;
            }
            (Press::Left, Focus::Button(control)) => {
                self.focus = Focus::Button(control.beside(-1, mode));
                return None;
            }
            (Press::Right, Focus::Button(control)) => {
                self.focus = Focus::Button(control.beside(1, mode));
                return None;
            }
            (Press::Confirm, Focus::Button(control)) => self.push(control, queue, mode)?,
            (Press::Up | Press::Back, Focus::Button(_)) => {
                self.focus = Focus::Bar;
                return None;
            }
            (Press::Turn { up }, _) => {
                Action::VolumeBy(if up { VOLUME_STEP } else { -VOLUME_STEP })
            }
            _ => return None,
        };
        Some(Wish::Act(act))
    }

    fn press_queue(
        &mut self,
        press: Press,
        (row, part): (usize, Part),
        queue: &Queue,
    ) -> Option<Action> {
        // Some may have been taken out since.
        let last = queue.len().checked_sub(1)?;
        let row = row.min(last);
        let (row, part, chosen) = match press {
            Press::Up | Press::Turn { up: true } => (row.saturating_sub(1), Part::Track, false),
            Press::Down | Press::Turn { up: false } => (row + 1, Part::Track, false),
            Press::Left => (row, part.beside(-1), false),
            Press::Right => (row, part.beside(1), false),
            Press::Confirm => (row, part, true),
            Press::Pick(row) => (row, Part::Track, true),
            Press::PickPart(row, part) => (row, part, true),
            Press::Back => {
                self.overlay = None;
                return None;
            }
            _ => return None,
        };
        let row = row.min(last);
        let (to, act) = match part {
            _ if !chosen => (row, None),
            Part::Track => (row, Some(Action::GoTo(row))),
            Part::Up if row > 0 => (row - 1, Some(Action::Swap(row - 1))),
            Part::Down if row < last => (row + 1, Some(Action::Swap(row))),
            Part::Up | Part::Down => (row, None),
            Part::Remove => (row, Some(Action::Remove(row))),
        };
        // The next one is not to go as well with one press too many.
        let part = match act {
            Some(Action::Remove(_)) => Part::Track,
            _ => part,
        };
        self.overlay = Some(Overlay::Queue(to, part));
        act
    }

    fn press_menu(&mut self, press: Press, row: usize, mode: &Mode) -> Option<Action> {
        let last = Row::all(mode).count() - 1;
        let (to, step) = match press {
            Press::Up | Press::Turn { up: true } => (row.saturating_sub(1), None),
            Press::Down | Press::Turn { up: false } => ((row + 1).min(last), None),
            Press::Left => (row, Some(false)),
            Press::Right | Press::Confirm => (row, Some(true)),
            Press::Pick(row) => (row, Some(true)),
            Press::Step { row, ahead } => (row, Some(ahead)),
            Press::Back => {
                self.overlay = None;
                return None;
            }
            _ => return None,
        };
        self.overlay = Some(Overlay::Menu(to));
        step.and_then(|ahead| Some(Row::all(mode).nth(to)?.step(mode, ahead)))
    }
}

/// The first of `len` rows to show where there is `room` for so many, so that the one with focus
/// is in the middle.
pub fn first_shown(focused: usize, len: usize, room: usize) -> usize {
    let last = len.saturating_sub(room);
    focused.saturating_sub(room / 2).min(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::Repeat;
    use crate::settings::{Choices, Visual};
    use crate::track::Track;

    fn queue(len: usize) -> Queue {
        let mut queue = Queue::default();
        queue.replace((0..len).map(|_| Track::default()), 1);
        queue
    }

    fn act(action: Action) -> Option<Wish> {
        Some(Wish::Act(action))
    }

    /// What each of `presses` does, one after the other, while the controls are shown.
    fn wishes(view: &mut View, presses: &[Press]) -> Vec<Option<Wish>> {
        let (queue, mode) = (queue(30), Mode::default());
        let presses = presses.iter();
        let wishes = presses.map(|press| view.press(*press, &queue, &mode, true));
        wishes.collect()
    }

    /// The only thing that `presses` do.
    fn only(view: &mut View, presses: &[Press]) -> Option<Wish> {
        let mut wishes = wishes(view, presses).into_iter().flatten();
        let first = wishes.next();
        assert_eq!(wishes.next(), None);
        first
    }

    use Press::{Back, Confirm, Down, Left, Right, Up};

    #[test]
    fn on_the_bar_one_goes_through_the_track() {
        let view = &mut View::default();
        assert_eq!(only(view, &[Left]), Some(Wish::Seek { ahead: false }));
        assert_eq!(only(view, &[Right]), Some(Wish::Seek { ahead: true }));
        assert_eq!(only(view, &[Confirm]), act(Action::Toggle));
        assert_eq!(only(view, &[Up]), None);
        assert_eq!(only(view, &[Back]), Some(Wish::Leave));
        let turn = Press::Turn { up: true };
        assert_eq!(only(view, &[turn]), act(Action::VolumeBy(5)));
    }

    #[test]
    fn every_button_is_reached_by_moving_to_it() {
        let view = &mut View::default();
        assert_eq!(only(view, &[Down, Confirm]), act(Action::Toggle));
        assert_eq!(only(view, &[Left, Left, Confirm]), act(Action::Previous));
        assert_eq!(only(view, &[Right, Right, Confirm]), act(Action::Next));
        let visual = Some(Visual::Ring);
        let change = Choices {
            visual,
            ..Choices::default()
        };
        assert_eq!(only(view, &[Right, Confirm]), act(Action::Change(change)));
        // Nobody keeps favorites here.
        assert_eq!(only(view, &[Right, Confirm, Back]), None);
        assert_eq!(view.focus, Focus::Button(Control::Queue));
        assert_eq!(only(view, &[Right, Right, Right, Confirm]), None);
        assert_eq!(view.overlay, Some(Overlay::Menu(0)));
        for _ in 0..5 {
            only(view, &[Down]);
        }
        assert_eq!(only(view, &[Left]), act(Action::Repeat(Repeat::One)));
        assert_eq!(only(view, &[Back, Back]), None);
        assert_eq!((view.overlay, view.focus), (None, Focus::Bar));
        assert_eq!(only(view, &[Back]), Some(Wish::Leave));
    }

    #[test]
    fn what_has_no_room_beside_a_record_is_not_reached() {
        let mode = Mode {
            decorated: true,
            ..Mode::default()
        };
        assert_eq!(Control::Next.beside(1, &mode), Control::Queue);
        assert_eq!(Control::Queue.beside(-1, &mode), Control::Next);
        assert_eq!(Row::all(&mode).next(), Some(Row::Lyrics));
        assert_eq!(room(&mode), 7);
    }

    #[test]
    fn the_menu_opens_and_closes_from_anywhere() {
        use Press::Menu;
        let view = &mut View::default();
        assert_eq!(only(view, &[Menu]), None);
        assert_eq!(view.overlay, Some(Overlay::Menu(0)));
        assert_eq!(only(view, &[Down, Menu]), None);
        assert_eq!((view.overlay, view.focus), (None, Focus::Bar));
        assert_eq!(only(view, &[Press::Click(Control::Queue), Menu]), None);
        assert_eq!(view.overlay, Some(Overlay::Menu(0)));
        // Also while the controls cannot be seen.
        let view = &mut View::default();
        assert_eq!(view.press(Menu, &queue(1), &Mode::default(), false), None);
        assert_eq!(view.overlay, Some(Overlay::Menu(0)));
    }

    #[test]
    fn favorites_have_a_button_where_somebody_keeps_them() {
        let mode = Mode {
            favorite: Some(false),
            ..Mode::default()
        };
        let mut view = View {
            focus: Focus::Button(Control::Visual),
            ..View::default()
        };
        let mut press = |press| view.press(press, &queue(1), &mode, true);
        assert_eq!(press(Right), None);
        assert_eq!(press(Confirm), act(Action::Favorite));
    }

    #[test]
    fn what_is_not_seen_is_shown_before_it_is_used() {
        let (queue, mode) = (queue(3), Mode::default());
        let mut view = View {
            focus: Focus::Button(Control::Next),
            ..View::default()
        };
        assert_eq!(view.press(Down, &queue, &mode, false), None);
        assert_eq!(view.focus, Focus::Button(Control::Next), "where one was");
        let wish = view.press(Confirm, &queue, &mode, false);
        assert_eq!(wish, act(Action::Toggle));
        assert_eq!(view.focus, Focus::Bar);
    }

    #[test]
    fn a_track_in_the_queue_is_moved_and_taken_out_by_its_buttons() {
        let view = &mut View::default();
        only(view, &[Press::Click(Control::Queue), Down]);
        assert_eq!(only(view, &[Confirm]), act(Action::GoTo(2)));
        assert_eq!(only(view, &[Right, Confirm]), act(Action::Swap(1)));
        // It goes with the track.
        assert_eq!(only(view, &[Confirm]), act(Action::Swap(0)));
        assert_eq!(only(view, &[Confirm]), None, "it is the first");
        assert_eq!(only(view, &[Right, Confirm]), act(Action::Swap(0)));
        assert_eq!(only(view, &[Right, Right, Confirm]), act(Action::Remove(1)));
        assert_eq!(view.overlay, Some(Overlay::Queue(1, Part::Track)));
        let click = Press::PickPart(29, Part::Down);
        assert_eq!(only(view, &[click]), None, "it is the last");
        assert_eq!(only(view, &[Press::Pick(4)]), act(Action::GoTo(4)));
        assert_eq!(only(view, &[Back]), None);
        assert_eq!(view.overlay, None);
    }

    #[test]
    fn every_row_of_the_menu_does_something() {
        for favorite in [None, Some(false)] {
            let mode = Mode {
                volume: 50,
                favorite,
                ..Mode::default()
            };
            assert_eq!(
                Row::all(&mode).any(|row| row == Row::Favorite),
                favorite.is_some()
            );
            for (at, row) in Row::all(&mode).enumerate() {
                let mut view = View {
                    overlay: Some(Overlay::Menu(at)),
                    ..View::default()
                };
                let wish = view.press(Press::Confirm, &queue(1), &mode, true);
                assert_eq!(wish, act(row.step(&mode, true)));
                assert_ne!(wish, act(Action::Change(Choices::default())), "{row:?}");
            }
        }
    }

    #[test]
    fn the_queue_shows_what_is_around_the_focus() {
        assert_eq!(first_shown(0, 30, 10), 0);
        assert_eq!(first_shown(12, 30, 10), 7);
        assert_eq!(first_shown(29, 30, 10), 20);
        assert_eq!(first_shown(3, 5, 10), 0);
    }

    #[test]
    fn an_empty_queue_does_not_open() {
        let mut view = View::default();
        let press = Press::Click(Control::Queue);
        view.press(press, &queue(0), &Mode::default(), true);
        assert_eq!(view.overlay, None);
    }
}
