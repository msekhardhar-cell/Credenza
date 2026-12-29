//! The gamepads that are connected, through SDL. Nothing else in Hub calls it.

use std::collections::BTreeMap;

use hub_traits::{Control, NavInput};
use sdl3::EventPump;
use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button, Gamepad};
use sdl3::joystick::{Joystick, JoystickId};
use sdl3::{GamepadSubsystem, JoystickSubsystem, Sdl};
use thiserror::Error;

use crate::assign::Raw;
use crate::capture::{Capture, Held};
use crate::digital::{Reach, stick_as_dpad};
use crate::guess::guess;
use crate::repeat::repeats;
use crate::stick::stick_direction;

/// Mappings for thousands of gamepads, official and clones: SDL's own has far fewer. From
/// <https://github.com/mdqinc/SDL_GameControllerDB>, which `data/LICENSE` is for.
const DATABASE: &str = include_str!("../data/gamecontrollerdb.txt");

/// How far a trigger is pulled to count as pressed, out of 1...
const TRIGGER_ON: f32 = 0.5;
/// ...and how far it has to come back not to.
const TRIGGER_OFF: f32 = 0.35;

/// The buttons that do something in Hub. They go by their place, as on an Xbox: South is A.
///
/// The D-pad drives focus, as the left stick does. South confirms and East goes back, as on
/// most consoles; North opens the filter panel, West marks a favorite, the shoulders switch
/// tabs, Start searches and Select opens the menu of what is focused, once it is let go: held,
/// it makes something else of the others.
const BUTTONS: [(Button, NavInput); 12] = [
    (Button::DPadUp, NavInput::Up),
    (Button::DPadDown, NavInput::Down),
    (Button::DPadLeft, NavInput::Left),
    (Button::DPadRight, NavInput::Right),
    (Button::South, NavInput::Confirm),
    (Button::East, NavInput::Back),
    (Button::North, NavInput::Filter),
    (Button::West, NavInput::Favorite),
    (Button::LeftShoulder, NavInput::PrevTab),
    (Button::RightShoulder, NavInput::NextTab),
    (Button::Start, NavInput::Search),
    (Button::Back, NavInput::Menu),
];

/// The triggers, which jump between sections. To SDL they are axes on every gamepad.
const TRIGGERS: [(Axis, NavInput); 2] = [
    (Axis::TriggerLeft, NavInput::PrevSection),
    (Axis::TriggerRight, NavInput::NextSection),
];

/// Every button by its place.
const CONTROLS: [(Button, Control); 14] = [
    (Button::DPadUp, Control::Up),
    (Button::DPadDown, Control::Down),
    (Button::DPadLeft, Control::Left),
    (Button::DPadRight, Control::Right),
    (Button::South, Control::South),
    (Button::East, Control::East),
    (Button::West, Control::West),
    (Button::North, Control::North),
    (Button::LeftShoulder, Control::LeftShoulder),
    (Button::RightShoulder, Control::RightShoulder),
    (Button::Start, Control::Start),
    (Button::Back, Control::Select),
    (Button::LeftStick, Control::LeftStick),
    (Button::RightStick, Control::RightStick),
];

/// Every axis: what moving it back and forth is.
const AXES: [(Axis, Option<Control>, Control); 6] = [
    (Axis::TriggerLeft, None, Control::LeftTrigger),
    (Axis::TriggerRight, None, Control::RightTrigger),
    (
        Axis::LeftX,
        Some(Control::LeftStickLeft),
        Control::LeftStickRight,
    ),
    (
        Axis::LeftY,
        Some(Control::LeftStickUp),
        Control::LeftStickDown,
    ),
    (
        Axis::RightX,
        Some(Control::RightStickLeft),
        Control::RightStickRight,
    ),
    (
        Axis::RightY,
        Some(Control::RightStickUp),
        Control::RightStickDown,
    ),
];

/// How far an axis is moved to be meant, out of 1.
const MEANT: f32 = 0.6;

/// Why there are no gamepads.
#[derive(Debug, Error)]
#[error("SDL: {0}")]
pub(crate) struct PadsError(String);

fn failed(error: impl std::fmt::Display) -> PadsError {
    PadsError(error.to_string())
}

/// A gamepad that can be used.
struct Pad {
    id: JoystickId,
    gamepad: Gamepad,
    name: String,
    /// Whether it is in use. One with a guessed layout is only once a button is pressed: what
    /// is no gamepad after all must not lock the keyboard out.
    in_use: bool,
    /// The direction its stick is pushed in.
    stick: Option<NavInput>,
    /// Which of [`TRIGGERS`] are pulled.
    pulled: [bool; TRIGGERS.len()],
    reach: Reach,
    /// Whether Select is held.
    select: Held,
    /// Whether Start is.
    start: bool,
}

impl Pad {
    fn holds(&self, nav: NavInput) -> bool {
        let mut buttons = BUTTONS.iter().filter(|(_, does)| *does == nav);
        let mut triggers = TRIGGERS.iter().zip(self.pulled);
        self.stick == Some(nav)
            || buttons.any(|(button, _)| self.gamepad.button(*button))
            || triggers.any(|((_, does), pulled)| *does == nav && pulled)
    }

    /// How far `axis` is from its middle, from -1 to 1.
    fn axis(&self, axis: Axis) -> f32 {
        f32::from(self.gamepad.axis(axis)) / f32::from(i16::MAX)
    }

    /// What is pressed or moved now, whatever that does in Hub.
    fn held(&self) -> impl Iterator<Item = Control> {
        let buttons = CONTROLS.into_iter();
        let buttons = buttons.filter(|(button, _)| self.gamepad.button(*button));
        let moved = |(axis, back, forth)| match self.axis(axis) {
            at if at >= MEANT => Some(forth),
            at if at <= -MEANT => back,
            _ => None,
        };
        let buttons = buttons.map(|(_, control)| control);
        buttons.chain(AXES.into_iter().filter_map(moved))
    }

    /// Looks where the stick and the triggers are, and returns what that newly does.
    fn look(&mut self) -> Vec<NavInput> {
        let mut pressed = Vec::new();
        let stick = stick_direction(self.axis(Axis::LeftX), self.axis(Axis::LeftY), self.stick);
        if stick != self.stick {
            pressed.extend(stick);
            self.stick = stick;
        }
        for (index, (axis, nav)) in TRIGGERS.into_iter().enumerate() {
            let before = self.pulled[index];
            let least = if before { TRIGGER_OFF } else { TRIGGER_ON };
            self.pulled[index] = self.axis(axis) >= least;
            if self.pulled[index] && !before {
                pressed.push(nav);
            }
        }
        pressed
    }
}

/// The connected gamepads. SDL allows one of these at a time, on one thread.
pub(crate) struct Pads {
    pads: Vec<Pad>,
    /// Joysticks whose buttons are not known.
    unknown: Vec<(JoystickId, String)>,
    /// Whether something was connected or disconnected.
    changed: bool,
    /// What was asked for with Select held, until somebody takes it.
    captures: Vec<Capture>,
    /// How often Select and Start came to be held together, until somebody takes it.
    leaving: usize,
    /// Whether the button in the middle was pressed, until somebody takes it.
    guide: bool,
    events: EventPump,
    gamepads: GamepadSubsystem,
    joysticks: JoystickSubsystem,
    _sdl: Sdl,
}

impl Pads {
    /// `assigned` has what the user said about gamepads: a mapping by GUID. If they are `shared`
    /// with another program, nothing is done to them that it could notice.
    pub(crate) fn open(
        assigned: &BTreeMap<String, String>,
        shared: bool,
    ) -> Result<Self, PadsError> {
        // Ctrl-C is for Hub, and SDL has no window by which to know whether it is in front.
        sdl3::hint::set("SDL_NO_SIGNAL_HANDLERS", "1");
        sdl3::hint::set("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
        // SDL's own drivers switch gamepads to another way of reporting, and send them commands.
        sdl3::hint::set("SDL_JOYSTICK_HIDAPI", if shared { "0" } else { "1" });
        let sdl = sdl3::init().map_err(failed)?;
        let gamepads = sdl.gamepad().map_err(failed)?;
        // Only the entries for this platform are taken. They count over SDL's own, and those
        // in the variable SDL_GAMECONTROLLERCONFIG count over them.
        if let Err(error) = gamepads.load_mappings_from_read(&mut DATABASE.as_bytes()) {
            tracing::error!(%error, "the gamepad database cannot be used");
        }
        // The later of two counts, except over that variable.
        for (guid, mapping) in assigned {
            if let Err(error) = gamepads.add_mapping(mapping) {
                tracing::warn!(guid, %error, "cannot use the buttons that were assigned");
            }
        }
        let mut pads = Self {
            pads: Vec::new(),
            unknown: Vec::new(),
            changed: false,
            captures: Vec::new(),
            leaving: 0,
            guide: false,
            events: sdl.event_pump().map_err(failed)?,
            joysticks: sdl.joystick().map_err(failed)?,
            gamepads,
            _sdl: sdl,
        };
        for id in pads.joysticks.joysticks().map_err(failed)? {
            pads.add(id);
        }
        Ok(pads)
    }

    /// What was pressed since the last time, in order.
    pub(crate) fn pressed(&mut self) -> Vec<NavInput> {
        let mut pressed = Vec::new();
        // Presses come from events, so that one shorter than a poll is not missed.
        while let Some(event) = self.events.poll_event() {
            match event {
                Event::JoyDeviceAdded { which, .. } => self.add(which),
                Event::JoyDeviceRemoved { which, .. } => self.remove(which),
                Event::GamepadButtonDown { which, button, .. } => {
                    let Some(pad) = self.pads.iter_mut().find(|pad| pad.id == which) else {
                        continue;
                    };
                    pad.in_use = true;
                    // Whichever comes first.
                    let others_held = match button {
                        Button::Back => pad.start,
                        Button::Start => pad.select.is_held(),
                        _ => false,
                    };
                    self.leaving += usize::from(others_held);
                    pad.start |= button == Button::Start;
                    self.guide |= button == Button::Guide;
                    if button == Button::Back {
                        pad.select.press();
                    } else if pad.select.is_held() {
                        pad.select.spend();
                        let control = CONTROLS.iter().find(|(known, _)| *known == button);
                        let capture = control.and_then(|(_, control)| Capture::with(*control));
                        self.captures.extend(capture);
                    } else {
                        let does = BUTTONS.iter().find(|(known, _)| *known == button);
                        pressed.extend(does.map(|(_, nav)| nav));
                    }
                }
                Event::GamepadButtonUp {
                    which,
                    button: Button::Back,
                    ..
                } => {
                    let pad = self.pads.iter_mut().find(|pad| pad.id == which);
                    if pad.is_some_and(|pad| pad.select.release()) {
                        pressed.push(NavInput::Menu);
                    }
                }
                Event::GamepadButtonUp {
                    which,
                    button: Button::Start,
                    ..
                } => {
                    let pad = self.pads.iter_mut().find(|pad| pad.id == which);
                    if let Some(pad) = pad {
                        pad.start = false;
                    }
                }
                Event::GamepadAxisMotion {
                    which, axis, value, ..
                } => {
                    let axis = [Axis::LeftX, Axis::LeftY].iter().position(|a| *a == axis);
                    let pad = self.pads.iter_mut().find(|pad| pad.id == which);
                    if let (Some(pad), Some(axis)) = (pad, axis) {
                        pad.reach.note(axis, value);
                    }
                }
                _ => {}
            }
        }
        pressed.extend(self.in_use_mut().flat_map(Pad::look));
        pressed
    }

    /// Whether the button in the middle was pressed since the last time.
    pub(crate) fn take_guide(&mut self) -> bool {
        std::mem::take(&mut self.guide)
    }

    /// What was asked for with Select held since the last time.
    pub(crate) fn take_captures(&mut self) -> Vec<Capture> {
        std::mem::take(&mut self.captures)
    }

    /// How often Select and Start came to be held together since the last time.
    pub(crate) fn take_leaving(&mut self) -> usize {
        std::mem::take(&mut self.leaving)
    }

    /// Has letting go of a Select that is held now do nothing: it was for something else.
    pub(crate) fn spend_select(&mut self) {
        self.pads.iter_mut().for_each(|pad| pad.select.spend());
    }

    /// Whether `nav` repeats and is still held on any gamepad.
    pub(crate) fn is_held(&self, nav: NavInput) -> bool {
        repeats(nav) && self.pads.iter().any(|pad| pad.in_use && pad.holds(nav))
    }

    /// What is held on all gamepads, by its place.
    pub(crate) fn held(&self) -> impl Iterator<Item = Control> {
        self.pads.iter().flat_map(Pad::held)
    }

    /// Whether any gamepad is in use.
    pub(crate) fn any(&self) -> bool {
        self.pads.iter().any(|pad| pad.in_use)
    }

    /// Where the buttons of the gamepads are that can be used, as SDL writes it.
    pub(crate) fn mappings(&self) -> impl Iterator<Item = String> {
        self.pads.iter().filter_map(|pad| pad.gamepad.mapping())
    }

    /// The same, with a stick that never was in between as a D-pad.
    pub(crate) fn mappings_with_dpads(&self) -> impl Iterator<Item = String> {
        self.pads.iter().filter_map(|pad| {
            let mapping = pad.gamepad.mapping()?;
            Some(match pad.reach.glides() {
                true => mapping,
                false => stick_as_dpad(&mapping),
            })
        })
    }

    /// Everything that is connected: which it is, its name, its GUID and whether it can be
    /// used.
    pub(crate) fn connected(&self) -> impl Iterator<Item = (JoystickId, &str, String, bool)> {
        let known = self.pads.iter().map(|pad| (pad.id, &*pad.name, true));
        let unknown = self.unknown.iter().map(|(id, name)| (*id, &**name, false));
        known.chain(unknown).map(|(id, name, usable)| {
            let guid = self.gamepads.guid_for_id(id).string();
            (id, name, guid, usable)
        })
    }

    /// How full the battery of the gamepad with this `id` is, in percent, if it says so.
    pub(crate) fn battery(&self, id: JoystickId) -> Option<u8> {
        let pad = self.pads.iter().find(|pad| pad.id == id)?;
        // One with a cable says so, or nothing at all.
        let percent = pad.gamepad.power_info().percentage;
        u8::try_from(percent).ok().filter(|percent| *percent <= 100)
    }

    /// Whether what is connected changed since the last time.
    pub(crate) fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Opens a joystick as such, whatever is known about it.
    pub(crate) fn joystick(&self, id: JoystickId) -> Result<Joystick, PadsError> {
        self.joysticks.open(id).map_err(failed)
    }

    fn in_use_mut(&mut self) -> impl Iterator<Item = &mut Pad> {
        self.pads.iter_mut().filter(|pad| pad.in_use)
    }

    fn add(&mut self, id: JoystickId) {
        let unknown = self.unknown.iter().any(|(unknown, _)| *unknown == id);
        if unknown || self.pads.iter().any(|pad| pad.id == id) {
            return;
        }
        self.changed = true;
        match self.connect(id) {
            Ok(Some(pad)) => self.pads.push(pad),
            Ok(None) => {
                let name = self.joysticks.open(id).map(|joystick| joystick.name());
                let name = name.unwrap_or_default();
                tracing::info!(name, "a joystick that is no gamepad was connected");
                self.unknown.push((id, name));
            }
            Err(error) => tracing::warn!(%id, %error, "cannot use a gamepad"),
        }
    }

    fn connect(&self, id: JoystickId) -> Result<Option<Pad>, PadsError> {
        let guessed = !self.gamepads.is_gamepad(id);
        if guessed && !self.guess(id)? {
            return Ok(None);
        }
        let gamepad = self.gamepads.open(id).map_err(failed)?;
        let steers = gamepad.has_button(Button::DPadUp) || gamepad.has_axis(Axis::LeftY);
        let presses = [Button::South, Button::East].map(|button| gamepad.has_button(button));
        if !steers || presses.contains(&false) {
            return Ok(None);
        }
        let name = gamepad.name().unwrap_or_default();
        let guid = self.gamepads.guid_for_id(id).string();
        tracing::info!(name, guid, guessed, "gamepad connected");
        Ok(Some(Pad {
            id,
            gamepad,
            name,
            in_use: !guessed,
            stick: None,
            pulled: Default::default(),
            reach: Reach::default(),
            select: Held::default(),
            start: false,
        }))
    }

    /// Gives a joystick without a mapping a likely one, if it can be a gamepad.
    fn guess(&self, id: JoystickId) -> Result<bool, PadsError> {
        let joystick = self.joysticks.open(id).map_err(failed)?;
        let (buttons, axes) = (joystick.num_buttons(), joystick.num_axes());
        let Some(layout) = guess(buttons, axes, joystick.num_hats()) else {
            return Ok(false);
        };
        let mapping = mapping(&joystick.guid().string(), &joystick.name(), &layout);
        self.gamepads.add_mapping(&mapping).map_err(failed)?;
        Ok(true)
    }

    fn remove(&mut self, id: JoystickId) {
        self.changed = true;
        self.unknown.retain(|(unknown, _)| *unknown != id);
        if let Some(index) = self.pads.iter().position(|pad| pad.id == id) {
            let pad = self.pads.remove(index);
            tracing::info!(name = pad.name, "gamepad disconnected");
        }
    }
}

/// What `joystick` reports now.
pub(crate) fn raw(joystick: &Joystick) -> Raw {
    let button = |number| joystick.button(number).unwrap_or_default();
    let hat = |number| joystick.hat(number).map_or(0, |state| state.to_raw());
    let axis = |number| joystick.axis(number).unwrap_or_default();
    Raw {
        buttons: (0..joystick.num_buttons()).map(button).collect(),
        hats: (0..joystick.num_hats()).map(hat).collect(),
        axes: (0..joystick.num_axes()).map(axis).collect(),
    }
}

/// A line of SDL's database: the `layout` of the gamepads with this `guid`.
pub(crate) fn mapping(guid: &str, name: &str, layout: &str) -> String {
    format!("{guid},{},{layout},", name.replace(',', " "))
}
