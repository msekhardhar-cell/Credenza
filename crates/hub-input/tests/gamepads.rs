//! Gamepads as SDL sees them, with virtual ones in place of hardware.
//!
//! One test, as SDL is for one thread of a process at a time.

use std::time::{Duration, Instant};

use hub_input::{Capture, Combo, Input, Key};
use hub_traits::{Control, InputSource, NavInput, Pressed};
use sdl3::gamepad::{Axis, Button};
use sdl3::joystick::{HatState, Joystick, JoystickType, VirtualJoystickDescription};

/// Gamepads by the GUIDs that Linux gives them, and the button at the bottom of each.
#[cfg(target_os = "linux")]
const KNOWN: [(&str, &str, &str); 10] = [
    ("Xbox 360", "030000005e0400008e02000014010000", "a:b0"),
    ("Xbox One", "030000005e040000ea02000008040000", "a:b0"),
    ("Xbox Series", "030000005e040000120b000017050000", "a:b0"),
    ("DualShock 4", "050000004c050000cc09000000810000", "a:b0"),
    ("DualSense", "030000004c050000e60c000011810000", "a:b0"),
    ("Switch Pro", "050000007e0500000920000001800000", "a:b0"),
    // Clones, the first in a revision that the database does not have.
    ("DragonRise", "03000000790000000600000010010000", "a:b2"),
    ("Twin USB", "03000000100800000100000010010000", "a:b2"),
    ("SNES", "030000001008000001e5000010010000", "a:b2"),
    ("Retro", "03000000790000001100000010010000", "a:b1"),
];

fn drain(input: &mut Input) -> Vec<NavInput> {
    // SDL reports a virtual device in the round after the one it changed in.
    for _ in 0..3 {
        input.update(Instant::now());
    }
    std::iter::from_fn(|| input.poll()).collect()
}

#[test]
fn gamepads_are_known_or_guessed_and_then_navigate() {
    let mut input = Input::open(None, []);
    let had = input.active();
    let sdl = sdl3::init().unwrap();
    let joysticks = sdl.joystick().unwrap();

    drain(&mut input);
    // One that says what it is.
    let description = VirtualJoystickDescription::new()
        .name("Good, with a comma")
        .joystick_type(JoystickType::Gamepad)
        .with_axes([
            Axis::LeftX,
            Axis::LeftY,
            Axis::TriggerLeft,
            Axis::TriggerRight,
        ])
        .with_buttons([Button::South, Button::East, Button::DPadUp]);
    let good = joysticks.attach_virtual_joystick(description).unwrap();
    let pad: Joystick = joysticks.open(good.id()).unwrap();
    assert_eq!(drain(&mut input), []);
    assert_eq!(input.active(), Combo::Gamepad, "at once");
    assert!(!input.key(Key::Enter, false));

    #[cfg(target_os = "linux")]
    {
        let gamepads = sdl.gamepad().unwrap();
        for (name, digits, south) in KNOWN {
            let mut guid = pad.guid();
            for (index, byte) in guid.raw.data.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&digits[index * 2..][..2], 16).unwrap();
            }
            let mapping = gamepads.mapping_for_guid(guid);
            let mapping = mapping.unwrap_or_else(|error| panic!("{name}: {error}"));
            assert!(mapping.contains(&format!(",{south},")), "{name}: {mapping}");
        }
    }

    pad.set_virtual_button(0, true).unwrap();
    assert_eq!(drain(&mut input), [NavInput::Confirm]);
    input.update(Instant::now() + Duration::from_secs(5));
    assert_eq!(input.poll(), None, "confirming does not repeat");
    assert_eq!(input.held(), None);
    pad.set_virtual_button(0, false).unwrap();
    pad.set_virtual_axis(1, i16::MIN).unwrap();
    assert_eq!(drain(&mut input), [NavInput::Up]);
    input.update(Instant::now() + Duration::from_secs(5));
    assert_eq!(input.poll(), Some(NavInput::Up), "a direction does");
    assert_eq!(input.held(), Some(NavInput::Up));

    // For a button of a console anything is taken, and does nothing else. What is held is not.
    use Pressed::Control as Heard;
    input.hear(Instant::now());
    assert_eq!((drain(&mut input), input.take_heard()), (vec![], None));
    pad.set_virtual_axis(1, 0).unwrap();
    assert_eq!((drain(&mut input), input.take_heard()), (vec![], None));
    assert_eq!(input.held(), None, "it was let go");
    pad.set_virtual_axis(2, i16::MAX).unwrap();
    assert_eq!(drain(&mut input), []);
    assert_eq!(input.take_heard(), Some(Heard(Control::LeftTrigger)));
    assert!(!input.is_hearing());
    pad.set_virtual_axis(2, i16::MIN).unwrap();
    drain(&mut input);
    input.hear(Instant::now());
    drain(&mut input);
    pad.set_virtual_axis(1, i16::MIN).unwrap();
    assert_eq!(drain(&mut input), []);
    assert_eq!(input.take_heard(), Some(Heard(Control::LeftStickUp)));
    // It never was in between, so a player may take it for a D-pad; after that no more.
    let is_dpad = |input: &Input| {
        let mappings = input.mappings_with_dpads();
        mappings.iter().any(|mapping| {
            mapping.starts_with(&pad.guid().string()) && mapping.contains("dpup:-a1,dpdown:+a1")
        })
    };
    assert!(is_dpad(&input), "{:?}", input.mappings_with_dpads());
    pad.set_virtual_axis(1, i16::MAX / 2).unwrap();
    drain(&mut input);
    assert!(!is_dpad(&input));
    drop((pad, good));
    drain(&mut input);
    input.update(Instant::now() + Duration::from_secs(9));
    assert_eq!(input.poll(), None, "it is gone, and so holds nothing");
    assert_eq!(input.active(), had);

    // One that does not.
    let description = VirtualJoystickDescription::new()
        .name("Clone")
        .joystick_type(JoystickType::Unknown)
        .num_hats(1)
        .with_axes([Axis::LeftX, Axis::LeftY])
        .with_buttons([Button::South, Button::East, Button::West, Button::North]);
    let clone = joysticks.attach_virtual_joystick(description).unwrap();
    let pad = joysticks.open(clone.id()).unwrap();
    drain(&mut input);
    pad.set_virtual_axis(1, i16::MAX).unwrap();
    assert_eq!(drain(&mut input), [], "it may be no gamepad");
    assert_eq!(input.active(), had);
    pad.set_virtual_axis(1, 0).unwrap();
    pad.set_virtual_button(1, true).unwrap();
    assert_eq!(drain(&mut input), [NavInput::Confirm]);
    assert_eq!(input.active(), Combo::Gamepad, "from the first button on");
    pad.set_virtual_hat(0, HatState::Down).unwrap();
    assert_eq!(drain(&mut input), [NavInput::Down]);
    pad.set_virtual_hat(0, HatState::Centered).unwrap();
    pad.set_virtual_button(1, false).unwrap();

    // Its buttons are assigned, the first two the other way round.
    let gamepads = input.gamepads();
    let found = gamepads.iter().find(|gamepad| gamepad.name == "Clone");
    let found = found.unwrap();
    assert!(found.usable && !found.assigned);
    input.assign(found.id, Instant::now());
    assert_eq!(input.assigning(), Some(vec![]));
    drain(&mut input);
    use HatState::{Down, Left, Right, Up};
    for way in [Up, Down, Left, Right] {
        pad.set_virtual_hat(0, way).unwrap();
        assert_eq!(drain(&mut input), [], "nothing else happens meanwhile");
        pad.set_virtual_hat(0, HatState::Centered).unwrap();
        drain(&mut input);
    }
    assert_eq!(input.assigning(), Some(vec![true; 4]));
    // Everything after the first two is not there.
    for button in [0, 1].into_iter().chain([0; 8]) {
        pad.set_virtual_button(button, true).unwrap();
        drain(&mut input);
        pad.set_virtual_button(button, false).unwrap();
        drain(&mut input);
    }
    assert_eq!(input.assigning(), None);
    let assigned = input.take_assigned().unwrap();
    assert!(
        assigned.mapping.contains(",a:b0,b:b1,leftx:a0,"),
        "{assigned:?}"
    );
    assert!(input.take_changed());
    let gamepads = input.gamepads();
    assert!(gamepads.iter().any(|gamepad| gamepad.assigned));
    pad.set_virtual_button(0, true).unwrap();
    assert_eq!(drain(&mut input), [NavInput::Confirm]);
    pad.set_virtual_button(0, false).unwrap();
    drain(&mut input);

    // Escape changes nothing, though a gamepad is in use.
    let id = gamepads.iter().find(|gamepad| gamepad.assigned).unwrap().id;
    input.assign(id, Instant::now());
    assert!(!input.key(Key::Escape, false));
    assert_eq!((input.assigning(), input.take_assigned()), (None, None));

    // It is known the next time.
    drop(input);
    let mut input = Input::open(None, [assigned.clone()]);
    drain(&mut input);
    pad.set_virtual_button(1, true).unwrap();
    assert_eq!(drain(&mut input), [NavInput::Back]);
    assert_eq!(input.reset(id + 1000), None);
    assert_eq!(input.reset(id), Some(assigned.guid));
    drop((pad, clone, input));

    // Select does something by itself once it is let go, and not if it was for the others.
    let mut input = Input::open(None, []);
    let description = VirtualJoystickDescription::new()
        .name("Whole")
        .joystick_type(JoystickType::Gamepad)
        .with_axes([Axis::LeftX, Axis::LeftY])
        .with_buttons([
            Button::South,
            Button::East,
            Button::West,
            Button::North,
            Button::Back,
            Button::Start,
            Button::DPadUp,
        ]);
    let whole = joysticks.attach_virtual_joystick(description).unwrap();
    let pad = joysticks.open(whole.id()).unwrap();
    drain(&mut input);
    let set = |button, down| pad.set_virtual_button(button, down).unwrap();
    const WEST: u32 = 2;
    const NORTH: u32 = 3;
    const SELECT: u32 = 4;
    const START: u32 = 5;
    set(SELECT, true);
    assert_eq!(drain(&mut input), []);
    set(SELECT, false);
    assert_eq!(drain(&mut input), [NavInput::Menu]);
    let captured = |input: &mut Input, others: &[u32]| {
        set(SELECT, true);
        let mut navs = drain(input);
        for button in others {
            set(*button, true);
            navs.extend(drain(input));
            set(*button, false);
            navs.extend(drain(input));
        }
        set(SELECT, false);
        navs.extend(drain(input));
        let captures: Vec<_> = std::iter::from_fn(|| input.take_capture()).collect();
        (navs, captures)
    };
    let both = vec![Capture::Picture, Capture::Video];
    assert_eq!(captured(&mut input, &[WEST, NORTH]), (vec![], both.clone()));
    assert_eq!(captured(&mut input, &[0]), (vec![], vec![]));
    set(WEST, true);
    assert_eq!(drain(&mut input), [NavInput::Favorite]);
    set(WEST, false);
    // One that is taken for a console does not open a menu when it is let go.
    input.hear(Instant::now());
    drain(&mut input);
    set(SELECT, true);
    drain(&mut input);
    assert_eq!(input.take_heard(), Some(Heard(Control::Select)));
    set(SELECT, false);
    assert_eq!(drain(&mut input), []);

    // While another program has the devices, that is all there is.
    drop(input);
    let mut input = Input::away([]);
    drain(&mut input);
    set(0, true);
    assert_eq!((drain(&mut input), input.held()), (vec![], None));
    set(0, false);
    assert_eq!(captured(&mut input, &[]), (vec![], vec![]));
    assert_eq!(captured(&mut input, &[WEST, NORTH]), (vec![], both));
    assert_eq!(input.active(), Combo::KeyboardMouse);

    // Select and Start leave it when pressed twice, whichever of them comes first.
    assert_eq!(captured(&mut input, &[START]), (vec![], vec![]));
    assert!(!input.take_left(), "once is not enough");
    set(START, true);
    drain(&mut input);
    assert!(!input.take_left(), "that was only one of them");
    set(SELECT, true);
    drain(&mut input);
    assert!(input.take_left() && !input.take_left());
    set(SELECT, false);
    set(START, false);
    drain(&mut input);

    // In Hub there is nothing to leave.
    drop(input);
    let mut input = Input::open(None, []);
    drain(&mut input);
    assert_eq!(captured(&mut input, &[START, START]), (vec![], vec![]));
    assert!(!input.take_left());
}
