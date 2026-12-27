//! The left stick as a D-pad.

use hub_traits::NavInput;

/// How far the stick has to be pushed to count as a direction...
const STICK_ON: f32 = 0.6;
/// ...and how far it has to come back not to. The gap keeps a stick held near the
/// threshold from flickering.
const STICK_OFF: f32 = 0.4;

/// The direction a stick at `x`, `y` is pushed in, given the one it was in before.
/// Down is positive, as SDL has it.
pub(crate) fn stick_direction(x: f32, y: f32, before: Option<NavInput>) -> Option<NavInput> {
    let along = |nav| match nav {
        NavInput::Up => -y,
        NavInput::Down => y,
        NavInput::Left => -x,
        NavInput::Right => x,
        _ => 0.0,
    };
    let strongest = [
        NavInput::Up,
        NavInput::Down,
        NavInput::Left,
        NavInput::Right,
    ]
    .into_iter()
    .max_by(|a, b| along(*a).total_cmp(&along(*b)))
    .filter(|nav| along(*nav) >= STICK_ON);
    match before {
        // A diagonal does not alternate between its two directions.
        Some(before) if along(before) >= STICK_ON => Some(before),
        Some(before) if strongest.is_none() && along(before) > STICK_OFF => Some(before),
        _ => strongest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stick_is_a_direction_once_pushed_far_enough() {
        use NavInput::{Down, Left, Right, Up};
        assert_eq!(stick_direction(0.0, 0.0, None), None);
        assert_eq!(stick_direction(0.5, 0.0, None), None);
        assert_eq!(stick_direction(0.7, 0.1, None), Some(Right));
        assert_eq!(stick_direction(-0.7, 0.1, None), Some(Left));
        assert_eq!(stick_direction(0.1, -0.9, None), Some(Up));
        assert_eq!(stick_direction(0.1, 0.9, None), Some(Down));
        // It lasts until the stick is well back, and through a diagonal.
        assert_eq!(stick_direction(0.5, 0.0, Some(Right)), Some(Right));
        assert_eq!(stick_direction(0.3, 0.0, Some(Right)), None);
        assert_eq!(stick_direction(0.65, -0.7, Some(Right)), Some(Right));
        assert_eq!(stick_direction(0.5, -0.8, Some(Right)), Some(Up));
    }
}
