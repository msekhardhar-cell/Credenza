//! D-pads that pretend to be a stick, for players that lose track of them.
//!
//! Many clones report their D-pad as the left stick, which is then at one end or in the middle
//! and never in between. mpv only takes a stick as let go when it sees it somewhere in between,
//! so with those it goes on for ever.

/// From where on an axis is at its end, out of 32767.
const END: u16 = 31_000;

/// What the left stick has reported so far.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Reach {
    middle: [Option<i16>; 2],
    glides: bool,
}

impl Reach {
    /// Notes that an axis, 0 or 1, is `at` a place.
    pub(crate) fn note(&mut self, axis: usize, at: i16) {
        if at.unsigned_abs() < END {
            let middle = self.middle[axis].get_or_insert(at);
            self.glides |= *middle != at;
        }
    }

    /// Whether it was anywhere but at the ends and in one place in the middle, as only a real
    /// stick is.
    pub(crate) fn glides(self) -> bool {
        self.glides
    }
}

/// The `mapping` of a gamepad, as SDL writes it, with the left stick as another D-pad.
pub(crate) fn stick_as_dpad(mapping: &str) -> String {
    let parts = mapping.split(',').map(|part| {
        let Some((name, source)) = part.split_once(':') else {
            return part.into();
        };
        let (back, forth) = match name.trim_start_matches(['-', '+']) {
            "leftx" => ("dpleft", "dpright"),
            "lefty" => ("dpup", "dpdown"),
            _ => return part.into(),
        };
        if name.starts_with('-') {
            return format!("{back}:{source}");
        } else if name.starts_with('+') {
            return format!("{forth}:{source}");
        }
        match (source.starts_with('a'), source.strip_suffix('~')) {
            (true, None) => format!("{back}:-{source},{forth}:+{source}"),
            (true, Some(axis)) => format!("{back}:+{axis},{forth}:-{axis}"),
            // Not a whole axis, so nothing that is known here.
            _ => part.into(),
        }
    });
    parts.collect::<Vec<String>>().join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_stick_is_in_between() {
        let glides = |places: &[(usize, i16)]| {
            let mut reach = Reach::default();
            for (axis, at) in places {
                reach.note(*axis, *at);
            }
            reach.glides()
        };
        assert!(!glides(&[]));
        // The middle of a clone is not quite 0, and not the same on both axes.
        let dpad = [(0, i16::MIN), (0, -129), (1, i16::MAX), (1, 128), (0, -129)];
        assert!(!glides(&dpad));
        assert!(glides(&[(0, 9000), (0, 21000), (0, i16::MAX)]));
        assert!(glides(&[(1, 128), (1, -129)]), "one that trembles");
    }

    #[test]
    fn the_stick_becomes_a_dpad_and_the_rest_stays() {
        let clone = "03,Pad,a:b2,dpleft:h0.8,leftstick:b10,leftx:a0,lefty:a1~,rightx:a3,";
        let expected = "03,Pad,a:b2,dpleft:h0.8,leftstick:b10,dpleft:-a0,dpright:+a0,\
                        dpup:+a1,dpdown:-a1,rightx:a3,";
        assert_eq!(stick_as_dpad(clone), expected);
        let halves = "03,Pad,-leftx:b4,+leftx:b5,lefty:b6";
        let expected = "03,Pad,dpleft:b4,dpright:b5,lefty:b6";
        assert_eq!(stick_as_dpad(halves), expected);
    }
}
