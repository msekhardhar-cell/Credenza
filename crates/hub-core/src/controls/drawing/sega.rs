//! Gamepads of Sega.

use hub_traits::Control::*;

use super::*;

/// That of the SG-1000 is much the same.
pub(super) static MASTER_SYSTEM: Drawing = Drawing {
    body: include_str!("../bodies/mastersystem.svg"),
    spots: &[
        &cross((200, 196), 40, 58),
        &[
            round(South, (508, 221), 34, DARK),
            round(East, (600, 221), 34, DARK),
            // It is on the console.
            extra(Start, (380, 372), 90),
        ],
    ],
};

pub(super) static GAME_GEAR: Drawing = Drawing {
    body: include_str!("../bodies/gamegear.svg"),
    spots: &[
        &cross((116, 170), 36, 56),
        &[
            round(Start, (640, 104), 15, BLUE).sign_at(640, 74),
            round(South, (604, 234), 26, DARK),
            round(East, (668, 188), 26, DARK),
        ],
    ],
};

pub(super) static GENESIS: Drawing = Drawing {
    body: include_str!("../bodies/genesis.svg"),
    spots: &[
        &cross((168, 214), 40, 60),
        &[
            bar(Select, (582, 58), (84, 30), 10),
            bar(Start, (380, 152), (56, 20), 10)
                .colored(LIGHT)
                .sign_at(380, 124),
            round(LeftShoulder, (500, 178), 20, BUTTON),
            round(North, (554, 164), 20, BUTTON),
            round(RightShoulder, (608, 154), 20, BUTTON),
            round(West, (512, 242), 27, DARK),
            round(South, (574, 226), 27, DARK),
            round(East, (636, 214), 27, DARK),
        ],
    ],
};

pub(super) static SATURN: Drawing = Drawing {
    body: include_str!("../bodies/saturn.svg"),
    spots: &[
        &cross((166, 206), 40, 60),
        &[
            path(
                LeftTrigger,
                (200, 63),
                (180, 70),
                "M94 120 C114 72 152 50 198 50 H268 Q280 50 280 62 V86 C250 79 222 74 190 75 C152 77 120 93 94 120 Z",
            ),
            path(
                RightTrigger,
                (560, 63),
                (180, 70),
                "M666 120 C646 72 608 50 562 50 H492 Q480 50 480 62 V86 C510 79 538 74 570 75 C608 77 640 93 666 120 Z",
            ),
            bar(Start, (380, 230), (60, 22), 11)
                .colored(BUTTON)
                .sign_at(380, 202),
            round(West, (500, 172), 20, BUTTON),
            round(North, (554, 156), 20, BUTTON),
            round(LeftShoulder, (608, 146), 20, BUTTON),
            round(South, (512, 238), 27, BUTTON),
            round(East, (574, 222), 27, BUTTON),
            round(RightShoulder, (636, 208), 27, BUTTON),
        ],
    ],
};

pub(super) static DREAMCAST: Drawing = Drawing {
    body: include_str!("../bodies/dreamcast.svg"),
    spots: &[
        &cross((176, 240), 32, 50),
        &stick((176, 126), LEFT_STICK),
        &[
            path(LeftTrigger, (188, 32), (150, 60), "M100 82 C116 40 146 18 178 18 H244 Q256 18 256 28 V32 C200 42 142 54 100 82 Z"),
            path(RightTrigger, (572, 32), (150, 60), "M660 82 C644 40 614 18 582 18 H516 Q504 18 504 28 V32 C560 42 618 54 660 82 Z"),
            path(Start, (380, 238), (44, 36), "M383 219 L402 250 Q404 256 398 256 H362 Q356 256 358 250 L377 219 Q380 215 383 219 Z").colored(DARK).sign_at(380, 272),
            round(North, (580, 116), 24, GREEN),
            round(West, (532, 164), 24, YELLOW),
            round(East, (628, 164), 24, BLUE),
            round(South, (580, 212), 24, RED),
        ],
    ],
};
