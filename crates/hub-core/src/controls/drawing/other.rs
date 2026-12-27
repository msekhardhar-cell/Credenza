//! Gamepads of all the others.

use hub_traits::Control::*;

use super::*;

pub(super) static COLECOVISION: Drawing = Drawing {
    body: include_str!("../bodies/colecovision.svg"),
    spots: &[
        &stick((380, 84), super::PAD),
        &[
            bar(South, (276, 150), (20, 48), 6)
                .colored(LIGHT)
                .sign_at(208, 150),
            bar(East, (484, 150), (20, 48), 6)
                .colored(LIGHT)
                .sign_at(558, 150),
            bar(West, (328, 200), (48, 40), 6),
            bar(North, (380, 200), (48, 40), 6),
            bar(LeftShoulder, (432, 200), (48, 40), 6),
            bar(RightShoulder, (328, 252), (48, 40), 6),
            bar(LeftTrigger, (380, 252), (48, 40), 6),
            bar(RightTrigger, (432, 252), (48, 40), 6),
            bar(LeftStick, (328, 304), (48, 40), 6),
            bar(RightStick, (380, 304), (48, 40), 6),
            bar(Start, (328, 356), (48, 40), 6),
            bar(Select, (432, 356), (48, 40), 6),
        ],
    ],
};

pub(super) static INTELLIVISION: Drawing = Drawing {
    body: include_str!("../bodies/intellivision.svg"),
    spots: &[
        &stick((380, 314), super::PAD),
        &[
            bar(West, (270, 100), (20, 44), 6)
                .colored(LIGHT)
                .sign_at(206, 100),
            bar(East, (270, 160), (20, 44), 6)
                .colored(LIGHT)
                .sign_at(206, 160),
            bar(South, (490, 160), (20, 44), 6)
                .colored(LIGHT)
                .sign_at(560, 160),
            bar(RightStick, (380, 102), (50, 38), 6),
            bar(LeftTrigger, (328, 198), (50, 38), 6),
            bar(LeftStick, (380, 198), (50, 38), 6),
            bar(RightTrigger, (432, 198), (50, 38), 6),
            extra(LeftShoulder, (640, 246), 160),
            extra(North, (640, 288), 160),
            extra(Start, (640, 330), 160),
            extra(Select, (640, 372), 160),
        ],
    ],
};

pub(super) static VECTREX: Drawing = Drawing {
    body: include_str!("../bodies/vectrex.svg"),
    spots: &[
        &stick((166, 126), LEFT_STICK),
        // It has none, but is played with one too.
        &cross((166, 326), 38, 58),
        &[
            round(East, (350, 126), 30, DARK),
            round(South, (440, 126), 30, DARK),
            round(North, (530, 126), 30, DARK),
            round(West, (620, 126), 30, DARK),
        ],
    ],
};

pub(super) static PC_ENGINE: Drawing = Drawing {
    body: include_str!("../bodies/pcengine.svg"),
    spots: &[
        &cross((184, 220), 40, 60),
        &[
            bar(LeftTrigger, (362, 160), (76, 28), 8),
            bar(Select, (320, 270), (76, 28), 14).colored(BUTTON),
            bar(Start, (406, 270), (76, 28), 14).colored(BUTTON),
            round(North, (498, 174), 23, BUTTON),
            round(LeftShoulder, (558, 174), 23, BUTTON),
            round(RightShoulder, (618, 174), 23, BUTTON),
            round(West, (498, 254), 26, DARK),
            round(South, (558, 254), 26, DARK),
            round(East, (618, 254), 26, DARK),
        ],
    ],
};

pub(super) static NEO_GEO: Drawing = Drawing {
    body: include_str!("../bodies/neogeo.svg"),
    spots: &[
        &stick((186, 214), super::PAD),
        &[
            bar(Select, (340, 86), (80, 30), 10).colored(DARK),
            bar(Start, (432, 86), (80, 30), 10).colored(DARK),
            round(South, (408, 248), 29, RED),
            round(East, (474, 208), 29, YELLOW),
            round(West, (548, 192), 29, GREEN),
            round(North, (622, 190), 29, BLUE),
        ],
    ],
};

pub(super) static NEO_GEO_POCKET: Drawing = Drawing {
    body: include_str!("../bodies/neogeopocket.svg"),
    spots: &[
        &stick((142, 200), super::PAD),
        &[
            round(Start, (662, 104), 14, DARK).sign_at(610, 104),
            round(South, (590, 246), 25, DARK),
            round(East, (642, 206), 25, DARK),
        ],
    ],
};

pub(super) static WONDERSWAN: Drawing = Drawing {
    body: include_str!("../bodies/wonderswan.svg"),
    spots: &[&[
        round(RightTrigger, (138, 74), 18, BUTTON),
        round(LeftShoulder, (102, 110), 18, BUTTON),
        round(RightShoulder, (174, 110), 18, BUTTON),
        round(LeftTrigger, (138, 146), 18, BUTTON),
        round(Up, (138, 226), 18, BUTTON),
        round(Left, (102, 262), 18, BUTTON),
        round(Right, (174, 262), 18, BUTTON),
        round(Down, (138, 298), 18, BUTTON),
        bar(Start, (388, 327), (80, 28), 10).colored(LIGHT),
        round(South, (596, 292), 24, BUTTON),
        round(East, (656, 262), 24, BUTTON),
        extra(Select, (626, 396), 132),
    ]],
};

pub(super) static THREE_DO: Drawing = Drawing {
    body: include_str!("../bodies/threedo.svg"),
    spots: &[
        &cross((166, 212), 40, 60),
        &[
            path(
                LeftShoulder,
                (200, 55),
                (170, 70),
                "M96 106 C116 60 152 42 198 42 H272 Q284 42 284 54 V72 C254 66 222 64 190 66 C154 69 122 82 96 106 Z",
            ),
            path(
                RightShoulder,
                (560, 55),
                (170, 70),
                "M664 106 C644 60 608 42 562 42 H488 Q476 42 476 54 V72 C506 66 538 64 570 66 C606 69 638 82 664 106 Z",
            ),
            round(Select, (344, 172), 17, BUTTON).sign_at(344, 140),
            round(Start, (416, 172), 17, BUTTON).sign_at(416, 140),
            round(West, (506, 258), 27, BUTTON),
            round(South, (568, 224), 27, BUTTON),
            round(East, (630, 190), 27, BUTTON),
        ],
    ],
};

/// A cabinet, as each has its own.
pub(super) static ARCADE: Drawing = Drawing {
    body: include_str!("../bodies/arcade.svg"),
    spots: &[
        &stick((180, 228), super::PAD),
        &[
            bar(Select, (538, 82), (84, 32), 12).colored(DARK),
            bar(Start, (634, 82), (84, 32), 12).colored(DARK),
            round(South, (400, 208), 34, YELLOW),
            round(East, (490, 182), 34, YELLOW),
            round(West, (584, 182), 34, YELLOW),
            round(North, (414, 302), 34, BLUE),
            round(RightShoulder, (504, 276), 34, BLUE),
            round(LeftShoulder, (598, 276), 34, BLUE),
        ],
    ],
};

pub(super) static XBOX: Drawing = Drawing {
    body: include_str!("../bodies/xbox.svg"),
    spots: &[
        &cross((290, 236), 30, 47),
        &stick((192, 142), LEFT_STICK),
        &stick((470, 236), RIGHT_STICK),
        &letters((570, 150)),
        &[
            path(
                LeftTrigger,
                (204, 37),
                (120, 50),
                "M140 74 C144 40 164 24 186 24 H256 Q268 24 268 36 V60 C246 53 226 49 204 49 C178 49 158 58 140 74 Z",
            ),
            path(
                RightTrigger,
                (556, 37),
                (120, 50),
                "M620 74 C616 40 596 24 574 24 H504 Q492 24 492 36 V60 C514 53 534 49 556 49 C582 49 602 58 620 74 Z",
            ),
            round(LeftStick, (192, 142), 27, BUTTON).blank(),
            round(RightStick, (470, 236), 27, BUTTON).blank(),
            round(Select, (124, 222), 13, DARK).sign_at(124, 248),
            round(Start, (174, 242), 13, DARK).sign_at(174, 268),
            round(LeftShoulder, (578, 262), 14, LIGHT).blank(),
            round(RightShoulder, (622, 238), 14, DARK).blank(),
        ],
    ],
};

pub(super) static XBOX_360: Drawing = Drawing {
    body: include_str!("../bodies/xbox360.svg"),
    spots: &[
        &cross((290, 248), 30, 47),
        &stick((192, 160), LEFT_STICK),
        &stick((470, 248), RIGHT_STICK),
        &letters((570, 164)),
        &[
            bar(LeftTrigger, (195, 21), (100, 32), 12),
            bar(RightTrigger, (565, 21), (100, 32), 12),
            path(
                LeftShoulder,
                (200, 55),
                (130, 40),
                "M134 86 C140 54 160 43 182 43 H262 Q276 43 276 57 V78 C250 70 220 67 196 67 C170 67 150 74 134 86 Z",
            ),
            path(
                RightShoulder,
                (560, 55),
                (130, 40),
                "M626 86 C620 54 600 43 578 43 H498 Q484 43 484 57 V78 C510 70 540 67 564 67 C590 67 610 74 626 86 Z",
            ),
            round(LeftStick, (192, 160), 27, BUTTON).blank(),
            round(RightStick, (470, 248), 27, BUTTON).blank(),
            round(Select, (318, 152), 13, DARK).sign_at(318, 126),
            round(Start, (442, 152), 13, DARK).sign_at(442, 126),
        ],
    ],
};

const fn letters((x, y): (i16, i16)) -> [Spot; 4] {
    [
        round(North, (x, y - 44), 23, YELLOW),
        round(West, (x - 44, y), 23, BLUE),
        round(East, (x + 44, y), 23, RED),
        round(South, (x, y + 44), 23, GREEN),
    ]
}
