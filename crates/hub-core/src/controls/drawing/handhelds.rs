//! Handhelds as large as the screen, for a game to be on theirs (ADR-0090). Each is on the sheet
//! of [`decor`](crate::decor), and has its colors and not those of the interface.

use hub_traits::Control::*;

use super::*;
use crate::decor::Area;

/// A handheld.
#[derive(PartialEq, Eq, Debug)]
pub struct Handheld {
    /// Its body and its buttons.
    pub drawing: Drawing,
    /// Where its screen is.
    pub screen: Area,
    /// Where there is room to say what is played.
    pub title: Area,
    /// Whether its body is light, for dark text.
    pub is_light: bool,
}

const fn area(x: u16, y: u16, width: u16, height: u16) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

const PLUM: u32 = 0x8d2350;
const INKY: u32 = 0x232a36;
const LILAC: u32 = 0xc9c6e2;
const STONE: u32 = 0x77746a;
const SLATE: u32 = 0x8a91a1;
const COAL: u32 = 0x15171b;

static GAME_BOY: Handheld = Handheld {
    drawing: Drawing {
        body: include_str!("../devices/gameboy.svg"),
        spots: &[
            &arms((172, 330), 60, 90, PAD),
            &[
                round(South, (1058, 372), 44, PLUM),
                round(East, (1162, 302), 44, PLUM),
                bar(Select, (126, 560), (70, 18), 9).colored(STONE),
                bar(Start, (218, 560), (70, 18), 9).colored(STONE),
            ],
        ],
    },
    screen: area(340, 86, 600, 540),
    title: area(76, 64, 200, 160),
    is_light: true,
};

static GAME_BOY_ADVANCE: Handheld = Handheld {
    drawing: Drawing {
        body: include_str!("../devices/gba.svg"),
        spots: &[
            &arms((160, 250), 54, 84, PAD),
            &[
                path(
                    LeftShoulder,
                    (180, 70),
                    (170, 80),
                    "M96 110 C122 56 176 32 258 30 V54 C190 56 148 74 120 122 Z",
                )
                .colored(LILAC),
                path(
                    RightShoulder,
                    (1100, 70),
                    (170, 80),
                    "M1184 110 C1158 56 1104 32 1022 30 V54 C1090 56 1132 74 1160 122 Z",
                )
                .colored(LILAC),
                round(Start, (160, 400), 16, LILAC),
                round(Select, (160, 452), 16, LILAC),
                round(South, (1084, 296), 40, LILAC),
                round(East, (1172, 240), 40, LILAC),
            ],
        ],
    },
    screen: area(295, 72, 690, 460),
    title: area(295, 592, 690, 50),
    is_light: false,
};

static DS: Handheld = Handheld {
    drawing: Drawing {
        body: include_str!("../devices/ds.svg"),
        spots: &[
            &arms((270, 500), 52, 80, PAD),
            &[
                bar(LeftShoulder, (200, 380), (120, 20), 8).colored(SLATE),
                bar(RightShoulder, (1080, 380), (120, 20), 8).colored(SLATE),
                round(North, (1016, 436), 32, INKY),
                round(West, (952, 500), 32, INKY),
                round(East, (1080, 500), 32, INKY),
                round(South, (1016, 564), 32, INKY),
                round(Start, (988, 644), 14, INKY),
                round(Select, (1044, 644), 14, INKY),
            ],
        ],
    },
    screen: area(427, 40, 426, 640),
    title: area(160, 50, 220, 160),
    is_light: true,
};

static GAME_GEAR: Handheld = Handheld {
    drawing: Drawing {
        body: include_str!("../devices/gamegear.svg"),
        spots: &[
            &arms((160, 300), 56, 86, PAD),
            &[
                round(Start, (1120, 160), 22, BLUE),
                round(South, (1080, 380), 44, COAL),
                round(East, (1160, 296), 44, COAL),
            ],
        ],
    },
    screen: area(320, 72, 640, 480),
    title: area(320, 606, 640, 50),
    is_light: false,
};

static LYNX: Handheld = Handheld {
    drawing: Drawing {
        body: include_str!("../devices/lynx.svg"),
        spots: &[
            &arms((144, 340), 60, 88, PAD),
            &[
                round(South, (1090, 144), 38, COAL),
                round(East, (1184, 144), 38, COAL),
                bar(LeftShoulder, (1136, 262), (130, 36), 10).colored(COAL),
                bar(Start, (1136, 336), (130, 36), 10).colored(COAL),
                bar(RightShoulder, (1136, 410), (130, 36), 10).colored(COAL),
            ],
        ],
    },
    screen: area(280, 84, 720, 458),
    title: area(280, 596, 720, 50),
    is_light: false,
};

static NEO_GEO_POCKET: Handheld = Handheld {
    drawing: Drawing {
        body: include_str!("../devices/neogeopocket.svg"),
        spots: &[&[
            path(
                Up,
                (180, 295),
                (98, 40),
                "M131 297 A80 80 0 0 1 229 297 L205 317 A50 50 0 0 0 155 317 Z",
            )
            .colored(INKY),
            path(
                Right,
                (245, 360),
                (40, 98),
                "M243 311 A80 80 0 0 1 243 409 L223 385 A50 50 0 0 0 223 335 Z",
            )
            .colored(INKY),
            path(
                Down,
                (180, 425),
                (98, 40),
                "M229 423 A80 80 0 0 1 131 423 L155 403 A50 50 0 0 0 205 403 Z",
            )
            .colored(INKY),
            path(
                Left,
                (115, 360),
                (40, 98),
                "M117 409 A80 80 0 0 1 117 311 L137 335 A50 50 0 0 0 137 385 Z",
            )
            .colored(INKY),
            round(Start, (1090, 170), 26, INKY),
            round(South, (1040, 401), 46, INKY),
            round(East, (1140, 339), 46, INKY),
        ]],
    },
    screen: area(356, 76, 568, 540),
    title: area(76, 64, 220, 180),
    is_light: true,
};

static WONDERSWAN: Handheld = Handheld {
    drawing: Drawing {
        body: include_str!("../devices/wonderswan.svg"),
        spots: &[&[
            round(RightTrigger, (146, 144), 28, SLATE),
            round(LeftShoulder, (94, 196), 28, SLATE),
            round(RightShoulder, (198, 196), 28, SLATE),
            round(LeftTrigger, (146, 248), 28, SLATE),
            round(Up, (146, 378), 28, SLATE),
            round(Left, (94, 430), 28, SLATE),
            round(Right, (198, 430), 28, SLATE),
            round(Down, (146, 482), 28, SLATE),
            bar(Start, (1140, 520), (96, 32), 12).colored(SLATE),
            round(South, (1104, 400), 40, SLATE),
            round(East, (1184, 330), 40, SLATE),
        ]],
    },
    screen: area(283, 76, 714, 458),
    title: area(283, 590, 714, 50),
    is_light: true,
};

static PSP: Handheld = Handheld {
    drawing: Drawing {
        body: include_str!("../devices/psp.svg"),
        spots: &[&[
            shaped(Up, (150, 220), (42, 54), Shape::Arrow(180)).colored(COAL),
            shaped(Down, (150, 320), (42, 54), Shape::Arrow(0)).colored(COAL),
            shaped(Left, (100, 270), (54, 42), Shape::Arrow(90)).colored(COAL),
            shaped(Right, (200, 270), (54, 42), Shape::Arrow(270)).colored(COAL),
            path(
                LeftStickUp,
                (146, 425),
                (72, 34),
                "M110 424 A58 58 0 0 1 182 424 L162 442 A32 32 0 0 0 130 442 Z",
            )
            .colored(COAL),
            path(
                LeftStickRight,
                (191, 470),
                (34, 72),
                "M192 434 A58 58 0 0 1 192 506 L174 486 A32 32 0 0 0 174 454 Z",
            )
            .colored(COAL),
            path(
                LeftStickDown,
                (146, 515),
                (72, 34),
                "M182 516 A58 58 0 0 1 110 516 L130 498 A32 32 0 0 0 162 498 Z",
            )
            .colored(COAL),
            path(
                LeftStickLeft,
                (101, 470),
                (34, 72),
                "M100 506 A58 58 0 0 1 100 434 L118 454 A32 32 0 0 0 118 486 Z",
            )
            .colored(COAL),
            path(
                LeftShoulder,
                (190, 90),
                (116, 80),
                "M126 122 C164 78 212 54 268 50 V74 C222 78 182 98 148 138 Z",
            )
            .colored(SLATE),
            path(
                RightShoulder,
                (1090, 90),
                (116, 80),
                "M1154 122 C1116 78 1068 54 1012 50 V74 C1058 78 1098 98 1132 138 Z",
            )
            .colored(SLATE),
            round(North, (1142, 250), 28, COAL),
            round(West, (1090, 302), 28, COAL),
            round(East, (1194, 302), 28, COAL),
            round(South, (1142, 354), 28, COAL),
            bar(Select, (878, 590), (76, 26), 10).colored(COAL),
            bar(Start, (970, 590), (76, 26), 10).colored(COAL),
        ]],
    },
    screen: area(250, 92, 780, 442),
    title: area(250, 565, 560, 50),
    is_light: false,
};

impl Handheld {
    /// That of `system`, if it is one that is held in the hands with a screen of its own.
    pub fn of(system: System) -> Option<&'static Self> {
        Some(match system {
            System::GameBoy => &GAME_BOY,
            System::GameBoyAdvance => &GAME_BOY_ADVANCE,
            System::NintendoDs => &DS,
            System::GameGear => &GAME_GEAR,
            System::Lynx => &LYNX,
            System::NeoGeoPocket => &NEO_GEO_POCKET,
            System::WonderSwan => &WONDERSWAN,
            System::PlayStationPortable => &PSP,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decor;

    #[test]
    fn a_handheld_has_all_that_its_gamepad_has() {
        let handhelds = System::ALL.into_iter();
        for system in handhelds.filter(|system| Handheld::of(*system).is_some()) {
            let handheld = Handheld::of(system).unwrap();
            // What is touched is on the screen, under the game.
            let touches = |place| {
                let pointer = [
                    RightTrigger,
                    RightStickUp,
                    RightStickDown,
                    RightStickLeft,
                    RightStickRight,
                ];
                system == System::NintendoDs && pointer.contains(&place)
            };
            for (place, _) in system.controls() {
                let is_there = Drawing::of(system).outline(place).is_some() && !touches(place);
                let drawn = handheld.drawing.outline(place).is_some();
                assert_eq!(drawn, is_there, "{system:?} {place:?}");
            }
        }
    }

    #[test]
    fn nothing_of_a_handheld_is_under_the_game() {
        let handhelds = System::ALL.into_iter().filter_map(Handheld::of);
        for handheld in handhelds {
            let edges = |area: Area| {
                let far = (area.x + area.width, area.y + area.height);
                [area.x, area.y, far.0, far.1].map(i32::from)
            };
            let apart = |one: [i32; 4], other: [i32; 4]| {
                one[2] <= other[0] || other[2] <= one[0] || one[3] <= other[1] || other[3] <= one[1]
            };
            let (screen, title) = (edges(handheld.screen), edges(handheld.title));
            assert!(apart(screen, title), "{handheld:?}");
            for spot in handheld.drawing.spots() {
                let (x, y) = (i32::from(spot.at.0), i32::from(spot.at.1));
                let (wide, high) = (i32::from(spot.size.0) / 2, i32::from(spot.size.1) / 2);
                let edges = [x - wide, y - high, x + wide, y + high];
                assert!(apart(edges, screen), "{:?}", spot.place);
                assert!(apart(edges, title), "{:?}", spot.place);
                assert!(edges[0] >= 0 && edges[2] <= i32::from(decor::WIDTH));
            }
        }
    }
}
