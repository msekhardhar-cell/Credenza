//! The mouse wheel, and two fingers on a touchpad, as steps.

use hub_traits::{NavInput, Way};

/// How far it has to turn for a step, in pixels: what Slint makes of one notch.
const STEP: f32 = 60.0;
/// The most steps at a time, so that a flick does not run off with focus.
const MAX_STEPS: usize = 5;

/// How far the wheel has turned since the last step.
#[derive(Default)]
pub(crate) struct Wheel {
    turned: (f32, f32),
}

impl Wheel {
    /// Turns it by `x` and `y` pixels, right and down being negative, and returns the steps
    /// that makes. Only the direction it is turned in more counts.
    pub(crate) fn turn(&mut self, x: f32, y: f32) -> impl Iterator<Item = NavInput> + use<> {
        // What is left of a turn the other way would delay this one.
        let add = |sum: f32, by: f32| if sum * by < 0.0 { by } else { sum + by };
        let sideways = x.abs() > y.abs();
        self.turned = if sideways {
            (add(self.turned.0, x), 0.0)
        } else {
            (0.0, add(self.turned.1, y))
        };
        let (turned, ahead, back) = if sideways {
            (&mut self.turned.0, Way::Left, Way::Right)
        } else {
            (&mut self.turned.1, Way::Up, Way::Down)
        };
        let steps = (*turned / STEP).trunc();
        *turned -= steps * STEP;
        let nav = NavInput::Scroll(if steps > 0.0 { ahead } else { back });
        std::iter::repeat_n(nav, (steps.abs() as usize).min(MAX_STEPS))
    }
}

#[cfg(test)]
mod tests {
    use NavInput::Scroll;

    use super::*;

    #[test]
    fn notches_are_steps_and_pixels_add_up() {
        let mut wheel = Wheel::default();
        let mut turn = |x, y| wheel.turn(x, y).collect::<Vec<_>>();
        assert_eq!(turn(0.0, -60.0), [Scroll(Way::Down)]);
        assert_eq!(turn(0.0, 120.0), [Scroll(Way::Up), Scroll(Way::Up)]);
        assert_eq!(turn(60.0, 0.0), [Scroll(Way::Left)]);
        assert_eq!(turn(0.0, -40.0), []);
        assert_eq!(turn(3.0, -25.0), [Scroll(Way::Down)]);
        // Turning back starts anew.
        assert_eq!(turn(0.0, -50.0), []);
        assert_eq!(turn(0.0, 59.0), []);
        assert_eq!(turn(0.0, 1.0), [Scroll(Way::Up)]);
        assert_eq!(turn(0.0, -6000.0).len(), MAX_STEPS);
    }
}
