//! Asking for the buttons of a gamepad one after another, for one that is not known or known
//! wrong. Works on what a joystick reports, before any layout.

use std::time::{Duration, Instant};

use hub_traits::Control;

/// How long there can be no press before it is given up. Someone whose gamepad is the only
/// thing at hand has no other way out.
const GIVE_UP_AFTER: Duration = Duration::from_secs(15);
/// How far an axis has to move from where it rests to count as pressed. All the way is
/// 32767, or twice that from one end to the other.
const PUSHED: i32 = 20_000;

/// What each control is called in SDL's mappings, in the order of [`Control::ASKED`].
const NAMES: [&str; Control::ASKED.len()] = [
    "dpup",
    "dpdown",
    "dpleft",
    "dpright",
    "a",
    "b",
    "x",
    "y",
    "leftshoulder",
    "rightshoulder",
    "lefttrigger",
    "righttrigger",
    "start",
    "back",
];
/// The controls that Hub cannot be used without: the directions, and two buttons.
const NEEDED: usize = 6;

/// What a joystick reports at one moment.
#[derive(Clone, Default, Debug)]
pub(crate) struct Raw {
    pub(crate) buttons: Vec<bool>,
    /// The directions of each, as SDL's bits.
    pub(crate) hats: Vec<u8>,
    pub(crate) axes: Vec<i16>,
}

/// Something on a joystick that can be pressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Source {
    Button(usize),
    /// A hat, and one of its directions.
    Hat(usize, u8),
    /// An axis that rests in the middle, and the way it was moved.
    Half(usize, char),
    /// One that rests at one end, as triggers do, and whether that is the far one.
    Whole(usize, bool),
}

impl Source {
    /// As it is written in SDL's mappings.
    fn text(self) -> String {
        match self {
            Source::Button(button) => format!("b{button}"),
            Source::Hat(hat, direction) => format!("h{hat}.{direction}"),
            Source::Half(axis, way) => format!("{way}a{axis}"),
            Source::Whole(axis, false) => format!("a{axis}"),
            Source::Whole(axis, true) => format!("a{axis}~"),
        }
    }

    fn is_on_axis(self, wanted: usize) -> bool {
        matches!(self, Source::Half(axis, _) | Source::Whole(axis, _) if axis == wanted)
    }
}

/// What came of looking at the joystick.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    /// The next control is still to be pressed.
    Waiting,
    /// This is the layout, as in SDL's mappings.
    Done(String),
    /// Nobody pressed anything for too long.
    GivenUp,
}

/// The controls that were asked for so far.
pub(crate) struct Assignment {
    /// Where the axes were at the start.
    rest: Vec<i16>,
    /// What each control is, or `None` if the gamepad has none for it.
    given: Vec<Option<Source>>,
    /// Whether everything was let go since the last press. Whoever starts this has a button
    /// down for it.
    released: bool,
    last_press: Instant,
}

impl Assignment {
    pub(crate) fn new(raw: &Raw, now: Instant) -> Self {
        Self {
            rest: raw.axes.clone(),
            given: Vec::new(),
            released: false,
            last_press: now,
        }
    }

    /// Whether each control asked for so far is on the gamepad. The one after them is being
    /// asked for.
    pub(crate) fn given(&self) -> Vec<bool> {
        self.given.iter().map(Option::is_some).collect()
    }

    /// Looks what is pressed now. What was given before means that the gamepad lacks the
    /// control asked for, unless Hub needs it.
    pub(crate) fn look(&mut self, raw: &Raw, now: Instant) -> Step {
        if now.duration_since(self.last_press) >= GIVE_UP_AFTER {
            return Step::GivenUp;
        }
        let Some(source) = self.pressed(raw) else {
            self.released = true;
            // Not before the last button is let go, as that would do something in Hub.
            return if self.given.len() == NAMES.len() {
                Step::Done(self.layout(raw.axes.len()))
            } else {
                Step::Waiting
            };
        };
        if self.released && self.given.len() < NAMES.len() {
            self.released = false;
            self.last_press = now;
            if !self.given.contains(&Some(source)) {
                self.given.push(Some(source));
            } else if self.given.len() >= NEEDED {
                self.given.push(None);
            }
        }
        Step::Waiting
    }

    /// The first thing that is pressed. Buttons come first, as many triggers are both a
    /// button and an axis.
    fn pressed(&self, raw: &Raw) -> Option<Source> {
        let button = raw.buttons.iter().position(|pressed| *pressed);
        let hat = raw.hats.iter().position(|directions| *directions != 0);
        let hat = hat.map(|hat| Source::Hat(hat, first_direction(raw.hats[hat])));
        let mut axes = self.rest.iter().zip(&raw.axes).enumerate();
        button
            .map(Source::Button)
            .or(hat)
            .or_else(|| axes.find_map(|(axis, (rest, at))| pushed(axis, *rest, *at)))
    }

    /// The layout, for a joystick with so many axes.
    fn layout(&self, axes: usize) -> String {
        let given = NAMES.iter().zip(&self.given);
        let mut parts: Vec<_> = given
            .filter_map(|(name, source)| Some(format!("{name}:{}", (*source)?.text())))
            .collect();
        // The directions are only asked for once, and the first two axes are the left stick
        // wherever there is one.
        let is_free = |axis: usize| {
            let rests = self.rest.get(axis).is_some_and(|rest| !is_at_end(*rest));
            rests && !self.given.iter().flatten().any(|on| on.is_on_axis(axis))
        };
        if axes >= 2 && is_free(0) && is_free(1) {
            parts.push("leftx:a0,lefty:a1".into());
        }
        parts.join(",")
    }
}

/// One of the directions of a hat that is pressed between two.
fn first_direction(directions: u8) -> u8 {
    directions.isolate_lowest_one()
}

/// Whether an axis that rests there is one that goes only one way.
fn is_at_end(rest: i16) -> bool {
    i32::from(rest).abs() >= PUSHED
}

fn pushed(axis: usize, rest: i16, at: i16) -> Option<Source> {
    let moved = i32::from(at) - i32::from(rest);
    if moved.abs() < PUSHED {
        None
    } else if is_at_end(rest) {
        Some(Source::Whole(axis, rest > 0))
    } else {
        Some(Source::Half(axis, if moved > 0 { '+' } else { '-' }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(axes: &[i16]) -> Raw {
        Raw {
            buttons: vec![false; 12],
            hats: vec![0],
            axes: axes.to_vec(),
        }
    }

    fn button(number: usize, axes: &[i16]) -> Raw {
        let mut raw = raw(axes);
        raw.buttons[number] = true;
        raw
    }

    fn hat(directions: u8, axes: &[i16]) -> Raw {
        Raw {
            hats: vec![directions],
            ..raw(axes)
        }
    }

    /// Presses each of `presses` and lets go of it, with the axes resting at `rest`.
    fn assign(rest: &[i16], presses: &[Raw]) -> (Assignment, Step) {
        let now = Instant::now();
        // The button that started it is still down.
        let mut assignment = Assignment::new(&button(9, rest), now);
        assert_eq!(assignment.look(&button(9, rest), now), Step::Waiting);
        let mut step = assignment.look(&raw(rest), now);
        for press in presses {
            for _ in 0..2 {
                assert_eq!(assignment.look(press, now), Step::Waiting);
            }
            step = assignment.look(&raw(rest), now);
        }
        (assignment, step)
    }

    #[test]
    fn a_whole_gamepad_is_assigned() {
        // Two sticks, and triggers that rest at one end.
        let rest = [0, 0, i16::MIN, 0, 0, i16::MIN];
        let mut presses: Vec<_> = [1, 4, 8, 2].map(|way| hat(way, &rest)).into();
        presses.extend([0, 1, 2, 3, 4, 5].map(|number| button(number, &rest)));
        presses.push(raw(&[0, 0, 30_000, 0, 0, i16::MIN]));
        presses.push(raw(&[0, 0, i16::MIN, 0, 0, 30_000]));
        presses.extend([7, 6].map(|number| button(number, &rest)));
        let (_, step) = assign(&rest, &presses);
        let layout = "dpup:h0.1,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,a:b0,b:b1,x:b2,y:b3,\
                      leftshoulder:b4,rightshoulder:b5,lefttrigger:a2,righttrigger:a5,\
                      start:b7,back:b6,leftx:a0,lefty:a1";
        assert_eq!(step, Step::Done(layout.into()));
    }

    #[test]
    fn a_small_one_is_too_with_what_it_lacks_left_out() {
        // The D-pad is a pair of axes, which are then no stick.
        let rest = [0, 0];
        let ways = [[0, i16::MIN], [0, i16::MAX], [i16::MIN, 0], [i16::MAX, 0]];
        let mut presses: Vec<_> = ways.iter().map(|axes| raw(axes)).collect();
        presses.extend([1, 0].map(|number| button(number, &rest)));
        // What it lacks is answered with a button it has.
        presses.extend((0..6).map(|_| button(1, &rest)));
        presses.extend([9, 8].map(|number| button(number, &rest)));
        let (_, step) = assign(&rest, &presses);
        let layout = "dpup:-a1,dpdown:+a1,dpleft:-a0,dpright:+a0,a:b1,b:b0,start:b9,back:b8";
        assert_eq!(step, Step::Done(layout.into()));
    }

    #[test]
    fn what_hub_needs_cannot_be_left_out() {
        let up = hat(1, &[]);
        let (assignment, step) = assign(&[], &[up.clone(), up.clone(), up]);
        assert_eq!((assignment.given(), step), (vec![true], Step::Waiting));
    }

    #[test]
    fn it_is_given_up_after_a_while_without_a_press() {
        let (mut assignment, _) = assign(&[], &[hat(1, &[])]);
        let start = assignment.last_press;
        let soon = start + Duration::from_secs(14);
        assert_eq!(assignment.look(&raw(&[]), soon), Step::Waiting);
        assert_eq!(assignment.look(&hat(4, &[]), soon), Step::Waiting);
        let later = start + Duration::from_secs(20);
        assert_eq!(assignment.look(&raw(&[]), later), Step::Waiting);
        assert_eq!(
            assignment.look(&raw(&[]), soon + GIVE_UP_AFTER),
            Step::GivenUp
        );
    }
}
