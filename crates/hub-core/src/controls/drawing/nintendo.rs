//! Gamepads of Nintendo.

use hub_traits::Control::*;

use super::*;

pub(super) static NES: Drawing = Drawing {
    body: include_str!("../bodies/nes.svg"),
    spots: &[
        &cross((194, 208), 40, 62),
        &[
            bar(Select, (324, 241), (50, 18), 9)
                .colored(DARK)
                .sign_at(324, 188),
            bar(Start, (404, 241), (50, 18), 9)
                .colored(DARK)
                .sign_at(404, 188),
            round(South, (510, 238), 30, RED),
            round(East, (598, 238), 30, RED),
            extra(West, (506, 372), 88),
            extra(North, (602, 372), 88),
        ],
    ],
};

pub(super) static SNES: Drawing = Drawing {
    body: include_str!("../bodies/snes.svg"),
    spots: &[
        &cross((181, 224), 40, 62),
        &[
            path(
                LeftShoulder,
                (190, 63),
                (150, 40),
                "M108 92 C118 62 150 50 190 50 H246 Q260 50 260 64 V73 H181 A149 149 0 0 0 108 92 Z",
            ),
            path(
                RightShoulder,
                (570, 63),
                (150, 40),
                "M652 92 C642 62 610 50 570 50 H514 Q500 50 500 64 V73 H579 A149 149 0 0 1 652 92 Z",
            ),
            bar(Select, (322, 240), (58, 22), 11)
                .colored(DARK)
                .turned(-40)
                .sign_at(322, 290),
            bar(Start, (398, 240), (58, 22), 11)
                .colored(DARK)
                .turned(-40)
                .sign_at(398, 290),
            round(North, (579, 171), 28, LILAC),
            round(West, (512, 224), 28, LILAC),
            round(East, (646, 224), 28, PURPLE),
            round(South, (579, 277), 28, PURPLE),
        ],
    ],
};
const LILAC: u32 = 0xa99fe0;
const PURPLE: u32 = 0x5b46b8;

pub(super) static N64: Drawing = Drawing {
    body: include_str!("../bodies/n64.svg"),
    spots: &[
        &cross((245, 128), 28, 42),
        &stick((380, 218), LEFT_STICK),
        &[
            path(
                LeftShoulder,
                (236, 28),
                (120, 44),
                "M178 62 C184 26 210 14 240 14 H296 V28 C256 33 210 40 178 62 Z",
            ),
            path(
                RightShoulder,
                (524, 28),
                (120, 44),
                "M582 62 C576 26 550 14 520 14 H464 V28 C504 33 550 40 582 62 Z",
            ),
            round(Start, (380, 136), 17, RED).sign_at(380, 106),
            round(West, (457, 134), 18, GREEN),
            round(South, (486, 172), 18, BLUE),
            round(RightStickUp, (521, 85), 14, YELLOW),
            round(RightStickDown, (521, 139), 14, YELLOW),
            round(RightStickLeft, (494, 112), 14, YELLOW),
            round(RightStickRight, (548, 112), 14, YELLOW),
            extra(LeftTrigger, (488, 300), 60),
        ],
    ],
};

pub(super) static GAMECUBE: Drawing = Drawing {
    body: include_str!("../bodies/gamecube.svg"),
    spots: &[
        &cross((290, 252), 28, 44),
        &stick((206, 144), LEFT_STICK),
        &stick((468, 252), RIGHT_STICK),
        &[
            path(LeftTrigger, (208, 39), (130, 50), "M144 76 C148 42 172 26 194 26 H262 Q274 26 274 38 V60 C254 54 232 51 208 51 C182 51 160 60 144 76 Z"),
            bar(RightTrigger, (552, 15), (100, 28), 12),
            path(RightShoulder, (552, 45), (130, 40), "M616 76 C612 48 588 34 566 34 H498 Q486 34 486 46 V61 C506 55 528 52 552 52 C578 52 600 60 616 76 Z"),
            round(Start, (380, 142), 13, LIGHT).sign_at(380, 114),
            round(East, (556, 152), 30, GREEN),
            round(South, (494, 180), 18, RED),
            path(North, (608, 148), (26, 70), "M608.2 116.8 A63.0 63.0 0 0 1 612.6 179.6 A12 12 0 0 1 591.1 169.1 A39.0 39.0 0 0 0 588.3 130.2 A12 12 0 0 1 608.2 116.8 Z").colored(LIGHT),
            path(West, (543, 103), (74, 28), "M510.7 108.2 A63.0 63.0 0 0 1 573.4 91.4 A12 12 0 0 1 566.7 114.5 A39.0 39.0 0 0 0 527.9 124.9 A12 12 0 0 1 510.7 108.2 Z").colored(LIGHT),
        ],
    ],
};

pub(super) static WII: Drawing = Drawing {
    body: include_str!("../bodies/wii.svg"),
    spots: &[
        &cross((285, 74), 28, 44),
        &[
            round(East, (285, 154), 24, LIGHT),
            round(Select, (255, 212), 12, LIGHT),
            round(RightStick, (285, 212), 10, BLUE).blank(),
            round(Start, (315, 212), 12, LIGHT),
            round(North, (285, 310), 16, LIGHT),
            round(West, (285, 352), 16, LIGHT),
            // It is on the back.
            extra(South, (180, 154), 60),
            // It is moved as a whole.
            extra(LeftStickUp, (550, 160), 120),
            extra(LeftStickLeft, (446, 206), 96),
            extra(RightTrigger, (550, 206), 90),
            extra(LeftStickRight, (658, 206), 104),
            extra(LeftStickDown, (550, 252), 96),
        ],
    ],
};

pub(super) static GAME_BOY: Drawing = Drawing {
    body: include_str!("../bodies/gameboy.svg"),
    spots: &[
        &cross((306, 262), 28, 44),
        &[
            round(South, (418, 282), 21, MAGENTA),
            round(East, (474, 256), 21, MAGENTA),
            bar(Select, (322, 346), (44, 14), 7)
                .colored(DARK)
                .turned(-25)
                .sign_at(322, 374),
            bar(Start, (388, 346), (44, 14), 7)
                .colored(DARK)
                .turned(-25)
                .sign_at(388, 374),
            extra(North, (590, 256), 88),
            extra(West, (590, 298), 88),
        ],
    ],
};
const MAGENTA: u32 = 0xb0447c;

pub(super) static GAME_BOY_ADVANCE: Drawing = Drawing {
    body: include_str!("../bodies/gba.svg"),
    spots: &[
        &cross((134, 152), 32, 50),
        &[
            path(
                LeftShoulder,
                (166, 33),
                (150, 60),
                "M76 82 C92 40 118 22 156 22 H214 Q226 22 226 34 V44 H150 C116 44 92 56 76 82 Z",
            ),
            path(
                RightShoulder,
                (594, 33),
                (150, 60),
                "M684 82 C668 40 642 22 604 22 H546 Q534 22 534 34 V44 H610 C644 44 668 56 684 82 Z",
            ),
            round(Start, (172, 238), 10, LIGHT).sign_at(130, 238),
            round(Select, (172, 270), 10, LIGHT).sign_at(130, 270),
            round(South, (592, 182), 24, LIGHT),
            round(East, (650, 158), 24, LIGHT),
            extra(West, (554, 396), 88),
            extra(North, (650, 396), 88),
        ],
    ],
};

pub(super) static DS: Drawing = Drawing {
    body: include_str!("../bodies/ds.svg"),
    spots: &[
        &cross((148, 268), 28, 44),
        &[
            bar(LeftShoulder, (140, 195), (92, 20), 8),
            bar(RightShoulder, (500, 195), (92, 20), 8),
            round(North, (494, 240), 16, DARK),
            round(West, (465, 269), 16, DARK),
            round(East, (523, 269), 16, DARK),
            round(South, (494, 298), 16, DARK),
            round(Start, (472, 340), 9, DARK).sign_at(508, 340),
            round(Select, (472, 368), 9, DARK).sign_at(510, 368),
            // What is touched.
            bar(RightTrigger, (320, 306), (68, 32), 8),
            bar(RightStickUp, (320, 262), (40, 32), 8),
            bar(RightStickDown, (320, 350), (40, 32), 8),
            bar(RightStickLeft, (260, 306), (32, 40), 8),
            bar(RightStickRight, (380, 306), (32, 40), 8),
            extra(LeftStick, (652, 250), 170),
            extra(RightStick, (652, 292), 170),
        ],
    ],
};

pub(super) static VIRTUAL_BOY: Drawing = Drawing {
    body: include_str!("../bodies/virtualboy.svg"),
    spots: &[
        &cross((200, 126), 32, 50),
        &arms((560, 126), 32, 50, RIGHT_STICK),
        &[
            bar(LeftShoulder, (200, 17), (100, 28), 12),
            bar(RightShoulder, (560, 17), (100, 28), 12),
            round(Select, (288, 164), 14, LIGHT).sign_at(288, 136),
            round(Start, (334, 190), 14, LIGHT).sign_at(346, 162),
            round(South, (430, 190), 18, RED),
            round(East, (474, 164), 18, RED),
        ],
    ],
};
