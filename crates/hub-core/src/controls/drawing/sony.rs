//! Gamepads of Sony.

use hub_traits::Control::*;

use super::*;

const GREEN_SIGN: u32 = 0x5fd3a5;
const PINK_SIGN: u32 = 0xf0a0d8;
const RED_SIGN: u32 = 0xff8a8a;
const BLUE_SIGN: u32 = 0x8fb0ff;

/// A D-pad of which only the four ends are to be seen.
const fn ends((x, y): (i16, i16)) -> [Spot; 4] {
    const fn end(place: Control, at: (i16, i16), size: (i16, i16), degrees: i16) -> Spot {
        shaped(place, at, size, Shape::Arrow(degrees)).colored(DARK)
    }
    [
        end(Up, (x, y - 35), (30, 38), 180),
        end(Down, (x, y + 35), (30, 38), 0),
        end(Left, (x - 35, y), (38, 30), 90),
        end(Right, (x + 35, y), (38, 30), 270),
    ]
}

const fn signs((x, y): (i16, i16), far: i16, radius: i16) -> [Spot; 4] {
    [
        round(North, (x, y - far), radius, DARK).inked(GREEN_SIGN),
        round(West, (x - far, y), radius, DARK).inked(PINK_SIGN),
        round(East, (x + far, y), radius, DARK).inked(RED_SIGN),
        round(South, (x, y + far), radius, DARK).inked(BLUE_SIGN),
    ]
}

/// The first PlayStation had it later on, and those of the next two are much the same.
pub(super) static DUALSHOCK: Drawing = Drawing {
    body: include_str!("../bodies/dualshock.svg"),
    spots: &[
        &ends((194, 165)),
        &signs((566, 165), 43, 23),
        &stick((288, 252), LEFT_STICK),
        &stick((472, 252), RIGHT_STICK),
        &[
            bar(LeftTrigger, (195, 21), (100, 32), 12),
            bar(RightTrigger, (565, 21), (100, 32), 12),
            path(
                LeftShoulder,
                (196, 55),
                (110, 30),
                "M140 80 C144 52 160 43 180 43 H236 Q250 43 250 57 V74 C232 66 214 65 194 65 C170 65 152 71 140 80 Z",
            ),
            path(
                RightShoulder,
                (564, 55),
                (110, 30),
                "M620 80 C616 52 600 43 580 43 H524 Q510 43 510 57 V74 C528 66 546 65 566 65 C590 65 608 71 620 80 Z",
            ),
            bar(Select, (338, 158), (42, 18), 5)
                .colored(DARK)
                .sign_at(338, 132),
            path(
                Start,
                (422, 158),
                (34, 26),
                "M409 146 Q406 144 406 148 V168 Q406 172 409 170 L437 160 Q441 158 437 156 Z",
            )
            .colored(DARK)
            .sign_at(422, 132),
            round(LeftStick, (288, 252), 27, BUTTON),
            round(RightStick, (472, 252), 27, BUTTON),
        ],
    ],
};

pub(super) static PSP: Drawing = Drawing {
    body: include_str!("../bodies/psp.svg"),
    spots: &[
        &ends((114, 156)),
        &signs((648, 180), 42, 22),
        &stick((114, 272), LEFT_STICK),
        &[
            path(
                LeftShoulder,
                (160, 42),
                (170, 70),
                "M66 104 C86 52 118 30 160 30 H224 Q236 30 236 42 V54 H150 C116 56 90 72 66 104 Z",
            ),
            path(
                RightShoulder,
                (600, 42),
                (170, 70),
                "M694 104 C674 52 642 30 600 30 H536 Q524 30 524 42 V54 H610 C644 56 670 72 694 104 Z",
            ),
            bar(Select, (462, 340), (70, 26), 9).colored(DARK),
            bar(Start, (540, 340), (70, 26), 9).colored(DARK),
        ],
    ],
};
