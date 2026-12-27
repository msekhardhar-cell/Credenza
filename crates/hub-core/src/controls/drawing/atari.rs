//! Gamepads of Atari.

use hub_traits::Control::*;

use super::*;

pub(super) static JOYSTICK: Drawing = Drawing {
    body: include_str!("../bodies/joystick.svg"),
    spots: &[
        &stick((195, 189), super::PAD),
        &[
            round(South, (84, 78), 24, RED),
            // On gamepads that came later.
            extra(East, (144, 372), 90),
            extra(West, (246, 372), 90),
            // What is on the console.
            extra(Select, (481, 124), 154).colored(DARK),
            extra(Start, (649, 124), 154).colored(DARK),
            extra(LeftStick, (481, 176), 154).colored(DARK),
            extra(RightStick, (649, 176), 154).colored(DARK),
            extra(LeftShoulder, (481, 228), 154).colored(DARK),
            extra(RightShoulder, (649, 228), 154).colored(DARK),
            extra(LeftTrigger, (481, 280), 154).colored(DARK),
            extra(RightTrigger, (649, 280), 154).colored(DARK),
        ],
    ],
};

pub(super) static ATARI_5200: Drawing = Drawing {
    body: include_str!("../bodies/atari5200.svg"),
    spots: &[
        &stick((380, 112), super::PAD),
        &[
            bar(Start, (332, 32), (74, 26), 6).colored(DARK),
            bar(Select, (428, 32), (74, 26), 6).colored(DARK),
            bar(East, (490, 94), (20, 44), 6)
                .colored(RED)
                .sign_at(534, 94),
            bar(South, (490, 146), (20, 44), 6)
                .colored(RED)
                .sign_at(534, 146),
            bar(RightTrigger, (328, 208), (48, 38), 6),
            bar(LeftTrigger, (432, 208), (48, 38), 6),
            bar(RightStick, (380, 258), (48, 38), 6),
            bar(LeftStick, (328, 308), (48, 38), 6),
            bar(West, (328, 358), (48, 38), 6),
            bar(RightShoulder, (380, 358), (48, 38), 6),
            bar(North, (432, 358), (48, 38), 6),
        ],
    ],
};

pub(super) static ATARI_7800: Drawing = Drawing {
    body: include_str!("../bodies/atari7800.svg"),
    spots: &[
        &cross((206, 146), 40, 60),
        &[
            round(South, (470, 222), 32, RED),
            round(East, (570, 222), 32, RED),
            // What is on the console.
            extra(Start, (141, 372), 82),
            extra(North, (233, 372), 82),
            extra(Select, (325, 372), 82),
            extra(LeftShoulder, (444, 372), 136),
            extra(RightShoulder, (591, 372), 138),
        ],
    ],
};

pub(super) static LYNX: Drawing = Drawing {
    body: include_str!("../bodies/lynx.svg"),
    spots: &[
        &cross((116, 202), 40, 60),
        &[
            bar(LeftShoulder, (546, 130), (92, 30), 8).colored(DARK),
            bar(Start, (546, 202), (92, 30), 8).colored(DARK),
            bar(RightShoulder, (546, 274), (92, 30), 8).colored(DARK),
            round(South, (634, 102), 23, BUTTON),
            round(East, (690, 102), 23, BUTTON),
        ],
    ],
};

pub(super) static JAGUAR: Drawing = Drawing {
    body: include_str!("../bodies/jaguar.svg"),
    spots: &[
        &cross((246, 112), 30, 46),
        &[
            bar(Select, (358, 92), (70, 26), 8).colored(DARK),
            bar(Start, (358, 128), (70, 26), 8).colored(DARK),
            bar(West, (438, 152), (48, 34), 10).colored(RED).turned(-14),
            bar(South, (482, 116), (48, 34), 10)
                .colored(RED)
                .turned(-14),
            bar(East, (526, 80), (48, 34), 10).colored(RED).turned(-14),
            bar(LeftShoulder, (320, 236), (54, 34), 6),
            bar(RightShoulder, (380, 236), (54, 34), 6),
            bar(LeftTrigger, (440, 236), (54, 34), 6),
            bar(RightTrigger, (320, 278), (54, 34), 6),
            bar(LeftStick, (380, 278), (54, 34), 6),
            bar(RightStick, (440, 278), (54, 34), 6),
            bar(North, (380, 362), (54, 34), 6),
        ],
    ],
};
