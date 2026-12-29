use super::*;

/// A notebook with speakers, a socket for headphones and one for a television, and a graphics card
/// with two more, as PipeWire describes them. Nothing is plugged in.
fn notebook() -> State {
    let profile = |name: &str, priority, is_there| Profile {
        name: name.into(),
        priority,
        is_there,
    };
    let port = |name: &str, description: &str, is_there, profiles: &[&str]| Port {
        name: name.into(),
        description: description.into(),
        product: None,
        is_there,
        profiles: profiles.iter().map(|profile| profile.to_string()).collect(),
    };
    let analog = [
        "output:analog-stereo",
        "output:analog-stereo+input:analog-stereo",
    ];
    let hdmi = [
        "output:hdmi-stereo",
        "output:hdmi-stereo+input:analog-stereo",
        "output:hdmi-surround",
        "output:hdmi-surround+input:analog-stereo",
    ];
    let built_in = Card {
        index: 50,
        name: "alsa_card.pci-0000_00_1f.3".into(),
        description: "Built-in Audio".into(),
        is_bluetooth: false,
        profile: Some(analog[1].into()),
        profiles: vec![
            profile("off", 0, true),
            profile(analog[1], 6565, true),
            profile(analog[0], 6500, true),
            profile(hdmi[1], 5965, false),
            profile(hdmi[0], 5900, false),
            profile(hdmi[3], 865, false),
            profile(hdmi[2], 800, false),
            profile("input:analog-stereo", 65, true),
            profile("pro-audio", 1, true),
        ],
        ports: vec![
            port("analog-output-speaker", "Speakers", true, &analog),
            port("analog-output-headphones", "Headphones", false, &analog),
            port("hdmi-output-0", "HDMI / DisplayPort", false, &hdmi),
        ],
    };
    let graphics = Card {
        index: 49,
        name: "alsa_card.pci-0000_01_00.1".into(),
        description: "HDA NVidia".into(),
        is_bluetooth: false,
        profile: Some("off".into()),
        profiles: vec![
            profile("off", 0, true),
            profile("output:hdmi-stereo", 5900, false),
            profile("output:hdmi-stereo-extra1", 5700, false),
            profile("pro-audio", 1, true),
        ],
        ports: vec![
            port(
                "hdmi-output-0",
                "HDMI / DisplayPort",
                false,
                &["output:hdmi-stereo"],
            ),
            port(
                "hdmi-output-1",
                "HDMI / DisplayPort 2",
                false,
                &["output:hdmi-stereo-extra1"],
            ),
        ],
    };
    State {
        cards: vec![graphics, built_in],
        sinks: vec![Device {
            index: 60,
            name: "alsa_output.analog".into(),
            description: "Built-in Audio Analog Stereo".into(),
            card: Some(50),
            ports: vec![
                "analog-output-speaker".into(),
                "analog-output-headphones".into(),
            ],
            port: Some("analog-output-speaker".into()),
            volume: 40,
            ..Device::default()
        }],
        default_sink: Some("alsa_output.analog".into()),
        ..State::default()
    }
}

/// With a television at the built-in card.
fn with_television() -> State {
    let mut state = notebook();
    let card = &mut state.cards[1];
    card.ports[2].is_there = true;
    card.ports[2].product = Some("LG TV".into());
    let profiles = card.profiles.iter_mut();
    let hdmi = profiles.filter(|profile| profile.name.contains("hdmi"));
    hdmi.for_each(|profile| profile.is_there = true);
    state
}

/// What the card does when it gets another profile.
fn set_up_for_television(state: &mut State) {
    state.cards[1].profile = Some("output:hdmi-stereo+input:analog-stereo".into());
    state.sinks = vec![Device {
        index: 61,
        name: "alsa_output.hdmi".into(),
        description: "Built-in Audio Digital Stereo (HDMI)".into(),
        card: Some(50),
        ports: vec!["hdmi-output-0".into()],
        port: Some("hdmi-output-0".into()),
        volume: 100,
        ..Device::default()
    }];
}

fn names(state: &State) -> Vec<String> {
    let places = state.places().into_iter();
    places.map(|place| place.name).collect()
}

fn place(state: &State, name: &str) -> Place {
    let mut places = state.places().into_iter();
    places.find(|place| place.name == name).unwrap()
}

#[test]
fn only_where_something_is_plugged_in_can_be_played_on() {
    assert_eq!(names(&notebook()), ["Speakers – Built-in Audio"]);
    let places = with_television();
    assert_eq!(names(&places), ["Speakers – Built-in Audio", "LG TV"]);
    // It has no device yet, as the card is set up for something else.
    assert_eq!(place(&places, "LG TV").node, None);
}

#[test]
fn a_television_takes_another_profile() {
    let mut state = with_television();
    let television = place(&state, "LG TV");
    // The one that keeps the microphone.
    let profile = Step::Profile(
        "alsa_card.pci-0000_00_1f.3".into(),
        "output:hdmi-stereo+input:analog-stereo".into(),
    );
    assert_eq!(state.step(&television, true), profile);

    // The card has it, but the device is still to come.
    let sinks = std::mem::take(&mut state.sinks);
    set_up_for_television(&mut state);
    let television_sinks = std::mem::replace(&mut state.sinks, sinks);
    assert_eq!(state.step(&television, true), Step::Wait);

    state.sinks = television_sinks;
    let usual = Step::Default("alsa_output.hdmi".into());
    assert_eq!(state.step(&television, true), usual);
    let done = Step::Done("alsa_output.hdmi".into());
    // On a desktop the usual device is not ours to change.
    assert_eq!(state.step(&television, false), done);
    state.default_sink = Some("alsa_output.hdmi".into());
    assert_eq!(state.step(&television, true), done);
}

#[test]
fn speakers_and_headphones_can_share_a_device() {
    let mut state = notebook();
    state.cards[1].ports[1].is_there = true;
    let headphones = place(&state, "Headphones – Built-in Audio");
    assert_eq!(headphones.node.as_deref(), Some("alsa_output.analog"));
    let port = Step::Port(
        "alsa_output.analog".into(),
        "analog-output-headphones".into(),
    );
    assert_eq!(state.step(&headphones, true), port);
    state.sinks[0].port = Some("analog-output-headphones".into());
    let done = Step::Done("alsa_output.analog".into());
    assert_eq!(state.step(&headphones, true), done);
}

#[test]
fn what_was_unplugged_is_gone() {
    let television = place(&with_television(), "LG TV");
    assert_eq!(notebook().step(&television, true), Step::Gone);
    let gone = Place {
        name: "Network".into(),
        node: Some("tunnel.1".into()),
        port: None,
    };
    assert_eq!(notebook().step(&gone, true), Step::Gone);
}

#[test]
fn headphones_without_a_wire_have_one_name() {
    let mut state = notebook();
    state.cards.push(Card {
        index: 70,
        name: "bluez_card.00_11".into(),
        description: "WH-1000".into(),
        is_bluetooth: true,
        profile: Some("a2dp-sink".into()),
        profiles: vec![
            Profile {
                name: "a2dp-sink".into(),
                priority: 16,
                is_there: true,
            },
            Profile {
                name: "headset-head-unit".into(),
                priority: 1,
                is_there: true,
            },
        ],
        ports: vec![Port {
            name: "headphone-output".into(),
            description: "Headphone".into(),
            product: None,
            is_there: true,
            profiles: vec!["a2dp-sink".into(), "headset-head-unit".into()],
        }],
    });
    assert_eq!(names(&state), ["Speakers – Built-in Audio", "WH-1000"]);
}

#[test]
fn a_device_without_a_card_is_a_place_too() {
    let mut state = notebook();
    let device = |name: &str, description: &str| Device {
        name: name.into(),
        description: description.into(),
        ..Device::default()
    };
    state.sinks.push(device("tunnel.1", "Living room"));
    // PipeWire has this one when there is nothing else.
    state.sinks.push(device("auto_null", "Dummy Output"));
    let expected = ["Speakers – Built-in Audio", "Living room"];
    assert_eq!(names(&state), expected);
    let living_room = place(&state, "Living room");
    let usual = Step::Default("tunnel.1".into());
    assert_eq!(state.step(&living_room, true), usual);
    // Where nothing may be changed, there are only the devices.
    let devices = state.devices().into_iter().map(|place| place.name);
    let expected = ["Built-in Audio Analog Stereo", "Living room"];
    assert!(devices.eq(expected));
}

#[test]
fn how_loud_it_is_is_that_of_the_device_in_use() {
    let mut state = notebook();
    let level = |volume| {
        Some(Level {
            volume,
            is_muted: false,
        })
    };
    assert_eq!(state.level(None), level(40));
    state.sinks.push(Device {
        name: "tunnel.1".into(),
        volume: 130,
        ..Device::default()
    });
    assert_eq!(state.level(Some("tunnel.1")), level(100));
    assert_eq!(state.level(Some("gone")), level(40));
    state.default_sink = None;
    assert_eq!(state.level(Some("gone")), None);
}
