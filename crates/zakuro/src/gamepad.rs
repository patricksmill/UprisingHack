//! game controllers, read thru SDL3, which knows the layouts of Xbox,
//! PlayStation and Switch controllers and their motion sensors, and the
//! controllers Steam Input hands a game in place of the real ones.

use sdl3::gamepad::{Axis, Button as SdlButton};
use sdl3::sensor::SensorType;
use zakuro_core::services::hid::InputState;
use zakuro_core::services::prompts::{Direction, Input, Label, Prompts};

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::settings::PadButtons;

/// how far a stick has to lean before it counts by default, some rest a
/// little off center.
pub const DEADZONE: f32 = 0.15;

/// how far a stick has to lean before the player counts as using the
/// controller rather than the keyboard.
const USE_LEAN: f32 = 0.5;

/// a gyroscope's readings stop counting when none is new for this long:
/// one held or lying still still trembles, so a reading that stays the
/// same is one that stopped, as after Steam's Big Picture took the
/// controller and turned its sensor off.
const GYRO_STALE: Duration = Duration::from_millis(300);

/// after this long without a new reading the sensor is turned on again,
/// and after REOPEN the controller is opened again.
const GYRO_RESTART: Duration = Duration::from_secs(1);
const GYRO_REOPEN: Duration = Duration::from_secs(3);

/// a controller button, by where it sits: South is the bottom face button
/// whatever is printed on it. Saved bindings name them as gilrs, which read
/// the controllers before SDL, did, so the names stay.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum Button {
    South,
    East,
    North,
    West,
    C,
    Z,
    LeftTrigger,
    LeftTrigger2,
    RightTrigger,
    RightTrigger2,
    Select,
    Start,
    Mode,
    LeftThumb,
    RightThumb,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
    #[default]
    Unknown,
}

/// the buttons SDL has, as the port names them. The triggers are axes.
const BUTTONS: [(Button, SdlButton); 15] = [
    (Button::South, SdlButton::South),
    (Button::East, SdlButton::East),
    (Button::North, SdlButton::North),
    (Button::West, SdlButton::West),
    (Button::LeftTrigger, SdlButton::LeftShoulder),
    (Button::RightTrigger, SdlButton::RightShoulder),
    (Button::Select, SdlButton::Back),
    (Button::Start, SdlButton::Start),
    (Button::Mode, SdlButton::Guide),
    (Button::LeftThumb, SdlButton::LeftStick),
    (Button::RightThumb, SdlButton::RightStick),
    (Button::DPadUp, SdlButton::DPadUp),
    (Button::DPadDown, SdlButton::DPadDown),
    (Button::DPadLeft, SdlButton::DPadLeft),
    (Button::DPadRight, SdlButton::DPadRight),
];

/// the names a controller's face buttons have printed on them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Faces {
    /// A at the bottom, B right, X left, Y top, as Xbox and most others.
    Letters,
    /// cross, circle, square and triangle.
    PlayStation,
}

impl Faces {
    fn of(name: &str) -> Faces {
        let name = name.to_ascii_lowercase();
        let sony = ["playstation", "dualshock", "dualsense", "ps3", "ps4", "ps5", "sony"];
        if sony.iter().any(|word| name.contains(word)) { Faces::PlayStation } else { Faces::Letters }
    }
}

/// what a controller holds at a moment: its buttons, and the left and
/// right sticks, x and y from -1 to 1, up positive.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub buttons: Vec<Button>,
    pub left: [f32; 2],
    pub right: [f32; 2],
}

/// what can be said of the controllers' gyroscopes.
#[derive(Debug, Clone, PartialEq)]
pub enum Gyroscope {
    /// SDL could not start, so no controller can be read.
    Unavailable,
    NoController,
    /// controllers, none with a gyroscope.
    None,
    /// the first controller with one, by name, and how fast it turns,
    /// radians a second about its x (pitch), y (yaw) and z (roll), none
    /// when it gave no reading.
    Reading(String, Option<[f32; 3]>),
}

/// a controller SDL opened.
struct Pad {
    pad: sdl3::gamepad::Gamepad,
    name: String,
    faces: Faces,
    /// it has a gyroscope, turned on.
    gyroscope: bool,
    /// a stick leaned past USE_LEAN at the last poll.
    leaning: bool,
    /// the gyroscope's last reading, when it last changed, and whether its
    /// sensor was turned on again since.
    gyro: Option<([f32; 3], Instant, bool)>,
}

impl Pad {
    fn report(&self) -> Report {
        let pad = &self.pad;
        let mut buttons: Vec<Button> = BUTTONS.iter().filter(|&&(_, button)| pad.button(button)).map(|&(button, _)| button).collect();
        let pushed = |axis: Axis| pad.axis(axis) > i16::MAX / 2;
        if pushed(Axis::TriggerLeft) {
            buttons.push(Button::LeftTrigger2);
        }
        if pushed(Axis::TriggerRight) {
            buttons.push(Button::RightTrigger2);
        }
        // SDL's y goes down, a Report's up
        let lean = |axis: Axis| (pad.axis(axis) as f32 / i16::MAX as f32).clamp(-1.0, 1.0);
        Report {
            buttons,
            left: [lean(Axis::LeftX), -lean(Axis::LeftY)],
            right: [lean(Axis::RightX), -lean(Axis::RightY)],
        }
    }
}

pub struct Gamepads {
    /// SDL and its gamepads, none when it could not start
    sdl: Option<(sdl3::Sdl, sdl3::GamepadSubsystem)>,
    pads: Vec<Pad>,
    buttons: PadButtons,
    /// the controller pressed or leaned since the last look, see used.
    used: Option<Faces>,
    /// a controller went away since the last look, see disconnected.
    gone: bool,
    /// the buttons held at the last poll, to tell which got pressed and let go since
    held: Vec<Button>,
    /// what each controller held at the last poll, read once a poll
    reports: Vec<Report>,
}

/// how the sticks read: how far one leans before it counts, and how far the
/// right one turns, 1 as it leans.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sticks {
    pub dead_zone: f32,
    pub right_scale: f32,
    /// the right stick turned the other way, across and up and down.
    pub right_invert: [bool; 2],
}

impl Default for Sticks {
    fn default() -> Self {
        Sticks { dead_zone: DEADZONE, right_scale: 1.0, right_invert: [false; 2] }
    }
}

impl Gamepads {
    pub fn new(buttons: PadButtons) -> Gamepads {
        // the window is winit's, not SDL's: SDL is to read the controllers
        // whichever window has the focus, the frontend deciding what to do
        // with them
        sdl3::hint::set("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
        let sdl = sdl3::init()
            .and_then(|sdl| sdl.gamepad().map(|gamepads| (sdl, gamepads)))
            .inspect_err(|error| log::warn!("controllers are not available, {error}"))
            .ok();
        let mut gamepads = Gamepads { sdl, pads: Vec::new(), buttons, used: None, gone: false, held: Vec::new(), reports: Vec::new() };
        gamepads.scan();
        gamepads
    }

    pub fn set_buttons(&mut self, buttons: PadButtons) {
        self.buttons = buttons;
    }

    /// lets go of the controllers that went away and opens the ones that
    /// came, each with its gyroscope turned on when it has one.
    fn scan(&mut self) {
        let Some((_, subsystem)) = &self.sdl else { return };
        subsystem.update();
        let before = self.pads.len();
        self.pads.retain(|pad| pad.pad.connected());
        if self.pads.len() < before {
            log::info!("controller disconnected");
            self.gone = true;
        }
        let open: Vec<_> = self.pads.iter().filter_map(|pad| pad.pad.id().ok()).collect();
        for id in subsystem.gamepads().unwrap_or_default() {
            if open.contains(&id) {
                continue;
            }
            let pad = match subsystem.open(id) {
                Ok(pad) => pad,
                Err(error) => {
                    log::warn!("a controller can't be opened, {error}");
                    continue;
                }
            };
            let name = pad.name().unwrap_or_else(|| "a controller".to_owned());
            // SAFETY: the gamepad is open, as SDL_GamepadHasSensor needs
            let gyroscope = unsafe { pad.has_sensor(SensorType::Gyroscope) } && pad.sensor_set_enabled(SensorType::Gyroscope, true).is_ok();
            log::info!("controller connected, {name}{}", if gyroscope { ", with a gyroscope" } else { "" });
            let gyro = gyroscope.then(|| ([f32::NAN; 3], Instant::now(), false));
            self.pads.push(Pad { faces: Faces::of(&name), pad, name, gyroscope, leaning: false, gyro });
        }
    }

    /// takes in what the controllers did since the last call, and returns
    /// the buttons pressed (true) and let go (false) meanwhile.
    pub fn poll(&mut self) -> Vec<(Button, bool)> {
        self.scan();
        self.revive_gyroscopes();
        self.reports = self.pads.iter().map(Pad::report).collect();
        let mut changed = Vec::new();
        let mut held = Vec::new();
        for (pad, report) in self.pads.iter_mut().zip(&self.reports) {
            for &button in &report.buttons {
                if held.contains(&button) {
                    continue;
                }
                held.push(button);
                if !self.held.contains(&button) {
                    changed.push((button, true));
                    self.used = Some(pad.faces);
                }
            }
            let leaning = [report.left, report.right].iter().any(|lean| lean[0].hypot(lean[1]) > USE_LEAN);
            if leaning && !pad.leaning {
                self.used = Some(pad.faces);
            }
            pad.leaning = leaning;
        }
        changed.extend(self.held.iter().filter(|button| !held.contains(button)).map(|&button| (button, false)));
        self.held = held;
        changed
    }

    /// takes each gyroscope's reading, and brings back one that stopped
    /// giving new ones: its sensor turned on again, then the controller
    /// opened again.
    fn revive_gyroscopes(&mut self) {
        let now = Instant::now();
        let mut reopen = Vec::new();
        for (index, pad) in self.pads.iter_mut().enumerate() {
            let Some((last, changed, restarted)) = &mut pad.gyro else { continue };
            let mut reading = [0.0f32; 3];
            if pad.pad.sensor_get_data(SensorType::Gyroscope, &mut reading).is_ok() && reading != *last {
                (*last, *changed, *restarted) = (reading, now, false);
                continue;
            }
            let quiet = now.duration_since(*changed);
            if quiet >= GYRO_REOPEN {
                log::info!("{}'s gyroscope still gives nothing new, opening it again", pad.name);
                reopen.push(index);
            } else if quiet >= GYRO_RESTART && !*restarted {
                log::info!("{}'s gyroscope stopped giving new readings, turning it on again", pad.name);
                let _ = pad.pad.sensor_set_enabled(SensorType::Gyroscope, false);
                let _ = pad.pad.sensor_set_enabled(SensorType::Gyroscope, true);
                *restarted = true;
            }
        }
        // closed, it is opened again at the next poll, without letting go
        // of the buttons it holds
        for index in reopen.into_iter().rev() {
            self.pads.remove(index);
        }
    }

    /// what the controllers' gyroscopes give, the first one's that has one,
    /// with no reading while it gives none new.
    pub fn gyroscope(&self) -> Gyroscope {
        if self.sdl.is_none() {
            return Gyroscope::Unavailable;
        }
        let Some(pad) = self.pads.iter().find(|pad| pad.gyroscope) else {
            return if self.pads.is_empty() { Gyroscope::NoController } else { Gyroscope::None };
        };
        let fresh = pad.gyro.filter(|&(last, changed, _)| !last[0].is_nan() && changed.elapsed() < GYRO_STALE);
        Gyroscope::Reading(pad.name.clone(), fresh.map(|(last, ..)| last))
    }

    /// whether a controller went away since the last call, whose buttons
    /// then never let go.
    pub fn disconnected(&mut self) -> bool {
        std::mem::take(&mut self.gone)
    }

    /// the face buttons of the controller used since the last call, none
    /// when none was.
    pub fn used(&mut self) -> Option<Faces> {
        self.used.take()
    }

    /// the face buttons of the first controller connected.
    pub fn faces(&self) -> Option<Faces> {
        self.pads.first().map(|pad| pad.faces)
    }

    /// the console's button symbols as the controller's buttons they are on.
    pub fn prompts(&self, faces: Faces) -> Prompts {
        let mut prompts = Prompts::default();
        let buttons = &self.buttons;
        for (input, button) in [
            (Input::A, buttons.a),
            (Input::B, buttons.b),
            (Input::X, buttons.x),
            (Input::Y, buttons.y),
            (Input::L, buttons.l),
            (Input::R, buttons.r),
            (Input::ZL, buttons.zl),
            (Input::ZR, buttons.zr),
        ] {
            prompts.set(input, label(button, faces));
        }
        prompts.set(Input::Home, label(Button::Mode, faces));
        // the d-pad as a whole, or one way, on its own buttons
        let pad = [buttons.up, buttons.down, buttons.left, buttons.right];
        if pad == [Button::DPadUp, Button::DPadDown, Button::DPadLeft, Button::DPadRight] {
            prompts.set(Input::DPad, Label::Cross(None));
        } else {
            for (input, button) in [(Input::Up, buttons.up), (Input::Down, buttons.down), (Input::Left, buttons.left), (Input::Right, buttons.right)] {
                prompts.set(input, label(button, faces));
            }
        }
        prompts.set(Input::CirclePad, Label::Stick("L".into()));
        prompts
    }

    /// does a controller hold button down, as of the last poll
    pub fn holding(&self, button: Button) -> bool {
        self.held.contains(&button)
    }

    /// what the controllers hold down, over what the keyboard does: their
    /// buttons as the console's unless Action Bindings take them, and the
    /// sticks as the circle pad and C-stick.
    pub fn apply(&self, mut state: InputState, sticks: Sticks, acting: bool) -> InputState {
        for report in &self.reports {
            if !acting {
                for (button, bound) in self.buttons.map() {
                    if report.buttons.contains(&bound) {
                        state.buttons.set(button, true);
                    }
                }
            }
            lean_sticks(&mut state, report.left, report.right, sticks);
        }
        state
    }

    /// a stick as it leans on the controller leaning it furthest, up
    /// positive, before any dead zone.
    pub fn stick(&self, stick: crate::bindings::Stick) -> [f32; 2] {
        use crate::bindings::Stick;
        let mut furthest = [0.0f32; 2];
        for report in &self.reports {
            let lean = match stick { Stick::Left => report.left, Stick::Right => report.right };
            if lean[0].hypot(lean[1]) > furthest[0].hypot(furthest[1]) {
                furthest = lean;
            }
        }
        furthest
    }

    /// the stick leaned more than half way, for a binding waiting for one.
    pub fn stick_leaning(&self) -> Option<crate::bindings::Stick> {
        use crate::bindings::Stick;
        [Stick::Left, Stick::Right].into_iter().find(|&stick| {
            let lean = self.stick(stick);
            lean[0].hypot(lean[1]) > 0.5
        })
    }
}

/// how much harder than its lean the aiming stick turns: a power of the
/// lean's length, so a small lean aims finely and a full one as fast.
const STICK_CURVE: f32 = 2.0;

/// an aiming stick's lean, past its dead zone already, through the
/// response curve, keeping its direction.
pub fn stick_response(lean: [f32; 2]) -> [f32; 2] {
    let length = lean[0].hypot(lean[1]);
    if !(length > 0.0) {
        return [0.0; 2];
    }
    let curved = length.min(1.0).powf(STICK_CURVE);
    lean.map(|axis| axis / length * curved)
}

/// a stick's lean past the dead zone, with the dead zone taken out, none
/// inside it.
pub fn lean_past(stick: [f32; 2], dead_zone: f32) -> Option<[f32; 2]> {
    lean((stick[0], stick[1]), dead_zone, 1.0).map(|(x, y)| [x, y])
}

/// a stick's lean past the dead zone, scaled, none inside it. the dead
/// zone is taken out, so the stick starts from nothing at its edge rather
/// than jumping to it.
fn lean((x, y): (f32, f32), dead_zone: f32, scale: f32) -> Option<(f32, f32)> {
    let length = x.hypot(y);
    let dead_zone = dead_zone.clamp(0.0, 0.9);
    if length <= dead_zone {
        return None;
    }
    let past = ((length.min(1.0) - dead_zone) / (1.0 - dead_zone)) * scale / length;
    Some(((x * past).clamp(-1.0, 1.0), (y * past).clamp(-1.0, 1.0)))
}

/// the left stick is the circle pad and the right one the C-stick, up
/// positive as the console has it, each once it leans past the dead zone
fn lean_sticks(state: &mut InputState, left: [f32; 2], right: [f32; 2], sticks: Sticks) {
    if let Some((x, y)) = lean((left[0], left[1]), sticks.dead_zone, 1.0) {
        (state.circle_x, state.circle_y) = (x, y);
    }
    if let Some((x, y)) = lean((right[0], right[1]), sticks.dead_zone, sticks.right_scale) {
        let flip = |invert: bool| if invert { -1.0 } else { 1.0 };
        (state.c_stick_x, state.c_stick_y) = (x * flip(sticks.right_invert[0]), y * flip(sticks.right_invert[1]));
    }
}

/// a controller button as a person would call it.
pub fn button_name(button: Button) -> &'static str {
    match button {
        Button::South => "Bottom face",
        Button::East => "Right face",
        Button::North => "Top face",
        Button::West => "Left face",
        Button::LeftTrigger => "LB / L1",
        Button::RightTrigger => "RB / R1",
        Button::LeftTrigger2 => "LT / L2",
        Button::RightTrigger2 => "RT / R2",
        Button::Select => "Back / Select",
        Button::Start => "Start",
        Button::Mode => "Home",
        Button::LeftThumb => "Left stick",
        Button::RightThumb => "Right stick",
        Button::DPadUp => "D-pad up",
        Button::DPadDown => "D-pad down",
        Button::DPadLeft => "D-pad left",
        Button::DPadRight => "D-pad right",
        Button::C => "C",
        Button::Z => "Z",
        Button::Unknown => "unknown",
    }
}

/// a controller button in the few characters a Row of the game's own menus
/// has for it, in letters its font has.
pub fn short_name(button: Button, faces: Faces) -> &'static str {
    let either = |letters: &'static str, sony: &'static str| if faces == Faces::PlayStation { sony } else { letters };
    match button {
        Button::South => either("A", "Cross"),
        Button::East => either("B", "Circle"),
        Button::West => either("X", "Square"),
        Button::North => either("Y", "Triangle"),
        Button::LeftTrigger => either("LB", "L1"),
        Button::RightTrigger => either("RB", "R1"),
        Button::LeftTrigger2 => either("LT", "L2"),
        Button::RightTrigger2 => either("RT", "R2"),
        Button::Select => either("Back", "Share"),
        Button::Start => either("Start", "Options"),
        Button::Mode => "Home",
        Button::LeftThumb => "L Stick",
        Button::RightThumb => "R Stick",
        Button::DPadUp => "D-Pad Up",
        Button::DPadDown => "D-Pad Down",
        Button::DPadLeft => "D-Pad Left",
        Button::DPadRight => "D-Pad Right",
        Button::C => "C",
        Button::Z => "Z",
        Button::Unknown => "?",
    }
}

/// how a controller button looks in a prompt.
pub fn label(button: Button, faces: Faces) -> Label {
    let round = |name: &str| Label::Round(name.into());
    let shoulder = |name: &str| Label::Shoulder(name.into());
    match (button, faces) {
        (Button::South, Faces::Letters) => round("A"),
        (Button::East, Faces::Letters) => round("B"),
        (Button::West, Faces::Letters) => round("X"),
        (Button::North, Faces::Letters) => round("Y"),
        (Button::South, Faces::PlayStation) => round("×"),
        (Button::East, Faces::PlayStation) => round("○"),
        (Button::West, Faces::PlayStation) => round("□"),
        (Button::North, Faces::PlayStation) => round("△"),
        (Button::LeftTrigger, Faces::Letters) => shoulder("LB"),
        (Button::RightTrigger, Faces::Letters) => shoulder("RB"),
        (Button::LeftTrigger2, Faces::Letters) => shoulder("LT"),
        (Button::RightTrigger2, Faces::Letters) => shoulder("RT"),
        (Button::LeftTrigger, Faces::PlayStation) => shoulder("L1"),
        (Button::RightTrigger, Faces::PlayStation) => shoulder("R1"),
        (Button::LeftTrigger2, Faces::PlayStation) => shoulder("L2"),
        (Button::RightTrigger2, Faces::PlayStation) => shoulder("R2"),
        (Button::LeftThumb, _) => Label::Stick("L".into()),
        (Button::RightThumb, _) => Label::Stick("R".into()),
        (Button::DPadUp, _) => Label::Cross(Some(Direction::Up)),
        (Button::DPadDown, _) => Label::Cross(Some(Direction::Down)),
        (Button::DPadLeft, _) => Label::Cross(Some(Direction::Left)),
        (Button::DPadRight, _) => Label::Cross(Some(Direction::Right)),
        (Button::Select, Faces::Letters) => shoulder("Back"),
        (Button::Start, Faces::Letters) => shoulder("Start"),
        (Button::Select, Faces::PlayStation) => shoulder("Share"),
        (Button::Start, Faces::PlayStation) => shoulder("Opt"),
        (Button::Mode, _) => Label::Home,
        (Button::C, _) => round("C"),
        (Button::Z, _) => round("Z"),
        (Button::Unknown, _) => round("?"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zakuro_core::services::hid::PadState;

    /// w/ no controller, or no way to ask for one, the keyboard's input goes thru as it was
    #[test]
    fn no_controller_leaves_the_keyboard_alone() {
        let gamepads = Gamepads::new(PadButtons::default());
        let state = InputState { buttons: PadState::A, circle_x: 1.0, circle_y: 0.0, touch: Some((1, 2)), ..InputState::default() };
        let applied = gamepads.apply(state, Sticks::default(), false);
        assert_eq!(applied.buttons, PadState::A);
        assert_eq!((applied.circle_x, applied.circle_y, applied.touch), (1.0, 0.0, Some((1, 2))));
    }

    /// the right stick turns the other way on an inverted axis, and the
    /// left stick never does.
    #[test]
    fn the_right_stick_inverts_per_axis() {
        let sticks = Sticks { dead_zone: 0.0, right_scale: 1.0, right_invert: [true, false] };
        let mut state = InputState::default();
        lean_sticks(&mut state, [0.5, 0.5], [0.5, 0.5], sticks);
        assert!(state.circle_x > 0.0 && state.circle_y > 0.0);
        assert!(state.c_stick_x < 0.0 && state.c_stick_y > 0.0);
        assert_eq!(state.c_stick_x, -state.c_stick_y);
    }

    /// the aiming stick's response keeps its direction, a full lean stays
    /// full, a half lean turns a quarter as fast, and none turns nothing.
    #[test]
    fn the_aiming_stick_responds_on_a_curve() {
        assert_eq!(stick_response([0.0, 0.0]), [0.0, 0.0]);
        assert_eq!(stick_response([1.0, 0.0]), [1.0, 0.0]);
        assert_eq!(stick_response([0.0, -0.5]), [0.0, -0.25]);
        let [x, y] = stick_response([0.6, 0.8]);
        assert!((x - 0.6).abs() < 1e-6 && (y - 0.8).abs() < 1e-6);
    }

    /// a prompt shows the controller button the console's is bound to, by
    /// what is printed on it, and follows a rebinding.
    #[test]
    fn prompts_follow_the_bindings() {
        let mut gamepads = Gamepads::new(PadButtons::default());
        let prompts = gamepads.prompts(Faces::Letters);
        // the console's A is on the right face button, B on a controller
        assert_eq!(prompts.get(Input::A), &Label::Round("B".into()));
        assert_eq!(prompts.get(Input::ZR), &Label::Shoulder("RT".into()));
        assert_eq!(gamepads.prompts(Faces::PlayStation).get(Input::A), &Label::Round("○".into()));
        gamepads.set_buttons(PadButtons { a: Button::South, up: Button::North, ..PadButtons::default() });
        let prompts = gamepads.prompts(Faces::Letters);
        assert_eq!(prompts.get(Input::A), &Label::Round("A".into()));
        assert_eq!(prompts.get(Input::DPad), &Input::DPad.console(), "a d-pad apart stays the console's");
        assert_eq!(prompts.get(Input::Up), &Label::Round("Y".into()));
    }

    /// bindings saved when gilrs read the controllers name buttons as it
    /// did, and load as the same buttons.
    #[test]
    fn saved_buttons_keep_their_names() {
        #[derive(Serialize, Deserialize, PartialEq, Debug)]
        struct Saved {
            pad: Vec<Button>,
        }
        let text = "pad = [\"South\", \"LeftTrigger2\", \"DPadUp\", \"Mode\", \"Select\", \"RightThumb\"]\n";
        let saved: Saved = toml::from_str(text).unwrap();
        assert_eq!(saved.pad, [Button::South, Button::LeftTrigger2, Button::DPadUp, Button::Mode, Button::Select, Button::RightThumb]);
        assert_eq!(toml::to_string(&saved).unwrap(), text.replace("\", \"", "\", \""));
    }

    #[test]
    fn sony_controllers_have_shapes() {
        assert_eq!(Faces::of("Sony Interactive Entertainment DualSense Wireless Controller"), Faces::PlayStation);
        assert_eq!(Faces::of("PS4 Controller"), Faces::PlayStation);
        assert_eq!(Faces::of("Xbox Wireless Controller"), Faces::Letters);
    }
}
