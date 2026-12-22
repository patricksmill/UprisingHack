//! Kid Icarus: Uprising's Action Bindings: keys, mouse buttons and
//! controller buttons assigned to what the player does, Attack or Use Power,
//! rather than to the console's buttons. Each action has a context, battle
//! or Screen, and turns into the console's input only there, so one key can
//! be Confirm in a Screen and Pause in a battle.

use std::collections::BTreeMap;

use crate::gamepad::Button;
use serde::{Deserialize, Serialize};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;
use zakuro_core::services::hid::PadState;
use zakuro_core::services::prompts::{Direction, Input, Label, Prompts};

/// where an action does something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Context {
    /// a battle, its UI drawn and not paused.
    Gameplay,
    /// other Screens, Pause and the scenes between battles.
    #[default]
    Screens,
    ChapterSelect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    /// held, the movement keys lean the circle pad only part way, so Pit
    /// walks instead of dashing and sprinting. Keyboard only: a stick
    /// already leans as far as it is pushed.
    Walk,
    Dodge,
    AimUp,
    AimDown,
    AimLeft,
    AimRight,
    Attack,
    UsePower,
    /// the +Control Pad's left and right in a battle, which turn the Power
    /// Palette to the power before or after; its down is Use Power and its
    /// up attacks, as L does. Named for the palette's sides in older files.
    #[serde(alias = "power_left")]
    PreviousPower,
    #[serde(alias = "power_right")]
    NextPower,
    VehicleAbility,
    ExitVehicle,
    /// the game's X, for Change View in a battle and Gear on Chapter Select.
    ChangeView,
    /// held, the gyro aims, when its mode is Hold.
    GyroAim,
    Pause,
    NavigateUp,
    NavigateDown,
    NavigateLeft,
    NavigateRight,
    Confirm,
    Back,
    /// Start outside a battle, which skips a scene.
    Skip,
    /// on Idols, L and R: the idol before and after.
    PreviousIdol,
    NextIdol,
    /// on Idols, X and Y: the Idol View's Zoom.
    ZoomIn,
    ZoomOut,
    /// on Idols, a stick turning the Idol View's camera around the idol.
    /// Controller only, and only a stick holds it.
    IdolViewOrbit,
}

impl Action {
    pub const ALL: [Action; 31] = [
        Action::MoveUp,
        Action::MoveDown,
        Action::MoveLeft,
        Action::MoveRight,
        Action::Walk,
        Action::Dodge,
        Action::AimUp,
        Action::AimDown,
        Action::AimLeft,
        Action::AimRight,
        Action::Attack,
        Action::UsePower,
        Action::PreviousPower,
        Action::NextPower,
        Action::VehicleAbility,
        Action::ExitVehicle,
        Action::ChangeView,
        Action::GyroAim,
        Action::Pause,
        Action::NavigateUp,
        Action::NavigateDown,
        Action::NavigateLeft,
        Action::NavigateRight,
        Action::Confirm,
        Action::Back,
        Action::Skip,
        Action::PreviousIdol,
        Action::NextIdol,
        Action::ZoomIn,
        Action::ZoomOut,
        Action::IdolViewOrbit,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Action::MoveUp => "Move Forward",
            Action::MoveDown => "Move Back",
            Action::MoveLeft => "Move Left",
            Action::MoveRight => "Move Right",
            Action::Walk => "Walk (hold)",
            Action::Dodge => "Dodge",
            Action::AimUp => "Aim Up",
            Action::AimDown => "Aim Down",
            Action::AimLeft => "Aim Left",
            Action::AimRight => "Aim Right",
            Action::Attack => "Attack",
            Action::UsePower => "Use Power",
            Action::PreviousPower => "Previous Power",
            Action::NextPower => "Next Power",
            Action::VehicleAbility => "Vehicle Ability",
            Action::ExitVehicle => "Exit Vehicle",
            Action::ChangeView => "Change View",
            Action::GyroAim => "Gyro Aim (hold)",
            Action::Pause => "Pause",
            Action::NavigateUp => "Menu Up",
            Action::NavigateDown => "Menu Down",
            Action::NavigateLeft => "Menu Left",
            Action::NavigateRight => "Menu Right",
            Action::Confirm => "Confirm",
            Action::Back => "Back",
            Action::Skip => "Skip Scene",
            Action::PreviousIdol => "Previous Idol",
            Action::NextIdol => "Next Idol",
            Action::ZoomIn => "Zoom In",
            Action::ZoomOut => "Zoom Out",
            Action::IdolViewOrbit => "Idol View Orbit",
        }
    }

    /// the contexts the action does something in.
    pub fn contexts(self) -> &'static [Context] {
        use Action::*;
        match self {
            MoveUp | MoveDown | MoveLeft | MoveRight => &[Context::Gameplay, Context::Screens, Context::ChapterSelect],
            NavigateUp | NavigateDown | NavigateLeft | NavigateRight | Confirm | Back | Skip => &[Context::Screens, Context::ChapterSelect],
            ChangeView => &[Context::Gameplay, Context::ChapterSelect],
            PreviousIdol | NextIdol | ZoomIn | ZoomOut | IdolViewOrbit => &[Context::Screens],
            _ => &[Context::Gameplay],
        }
    }

    pub fn active(self, context: Context) -> bool {
        self.contexts().contains(&context)
    }

    /// whether a device can hold the action: Walk is the keyboard's alone,
    /// Gyro Aim the controller's, whose gyroscope it turns on.
    pub fn on(self, device: Device) -> bool {
        match self {
            Action::Walk => device == Device::KeyboardMouse,
            Action::GyroAim | Action::IdolViewOrbit => device == Device::Controller,
            _ => true,
        }
    }

    /// the part of the UprisingHack Window the action is listed in.
    pub fn section(self) -> Section {
        use Action::*;
        match self {
            MoveUp | MoveDown | MoveLeft | MoveRight | Walk | Dodge => Section::Movement,
            AimUp | AimDown | AimLeft | AimRight | GyroAim => Section::Aim,
            Attack | UsePower | PreviousPower | NextPower | ChangeView | Pause => Section::Combat,
            VehicleAbility | ExitVehicle => Section::Vehicles,
            NavigateUp | NavigateDown | NavigateLeft | NavigateRight | Confirm | Back | Skip => Section::Screens,
            PreviousIdol | NextIdol | ZoomIn | ZoomOut | IdolViewOrbit => Section::Idols,
        }
    }

    /// whether two actions can be wanted at the same time, so cannot share
    /// an input.
    pub fn overlaps(self, other: Action) -> bool {
        self.contexts().iter().any(|&context| other.active(context))
    }

    /// whether a stick holds the action rather than a button.
    pub fn stick(self) -> bool {
        self == Action::IdolViewOrbit
    }

    /// a Tap Action: one that does all its work as its input goes down, so
    /// a Wheel Notch can tap it. All of them act in a battle.
    pub fn tap(self) -> bool {
        use Action::*;
        matches!(self, Dodge | PreviousPower | NextPower | UsePower | ChangeView | VehicleAbility | ExitVehicle | Pause)
    }

    /// whether the action can take source at all, on its device.
    fn takes(self, source: Source) -> bool {
        self.on(source.device()) && self.stick() == matches!(source, Source::Stick(_)) && (self.tap() || !matches!(source, Source::Wheel(_)))
    }

    /// the action a Row of Solo Pause's Bindings page stands for, by the
    /// Row's key, which is the action's saved name.
    pub fn of_row(key: &str) -> Option<Action> {
        use serde::de::IntoDeserializer;
        let listed = zakuro_core::aim_mouse::BINDING_ROWS.iter().any(|&(row, _)| row == key);
        let action: Result<Action, serde::de::value::Error> = Action::deserialize(key.into_deserializer());
        action.ok().filter(|_| listed)
    }

    /// the console's button the action holds, if it holds one.
    fn button(self) -> Option<PadState> {
        use Action::*;
        Some(match self {
            Attack => PadState::L,
            ChangeView => PadState::X,
            NavigateUp => PadState::UP,
            NavigateDown => PadState::DOWN,
            PreviousPower | NavigateLeft => PadState::LEFT,
            NextPower | NavigateRight => PadState::RIGHT,
            Pause | Skip => PadState::START,
            Confirm => PadState::A,
            Back => PadState::B,
            PreviousIdol => PadState::L,
            NextIdol => PadState::R,
            ZoomIn => PadState::X,
            ZoomOut => PadState::Y,
            _ => return None,
        })
    }

    /// actions a player must always be able to reach on each device, to get
    /// around the Screens and out of a battle.
    fn required(self) -> bool {
        use Action::*;
        matches!(self, NavigateUp | NavigateDown | NavigateLeft | NavigateRight | Confirm | Back | Pause)
    }
}

/// the groups the UprisingHack Window lists the actions in, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Movement,
    Aim,
    Combat,
    Vehicles,
    Screens,
    Idols,
}

impl Section {
    pub const ALL: [Section; 6] = [Section::Movement, Section::Aim, Section::Combat, Section::Vehicles, Section::Screens, Section::Idols];

    pub fn name(self) -> &'static str {
        match self {
            Section::Movement => "Movement",
            Section::Aim => "Aim",
            Section::Combat => "Combat",
            Section::Vehicles => "Vehicles",
            Section::Screens => "Screens",
            Section::Idols => "Idols",
        }
    }

    /// the section's actions a device can hold, in Action::ALL's order.
    pub fn actions(self, device: Device) -> impl Iterator<Item = Action> {
        Action::ALL.into_iter().filter(move |action| action.section() == self && action.on(device))
    }
}

/// a key, mouse button, controller button or controller stick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Key(KeyCode),
    Mouse(MouseButton),
    Pad(Button),
    Stick(Stick),
    /// a Wheel Notch, which taps the actions it is bound to.
    Wheel(Wheel),
}

/// the way a Wheel Notch turns the mouse wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wheel {
    Up,
    Down,
}

/// a controller's stick, for the actions a stick holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stick {
    Left,
    Right,
}

impl Source {
    pub fn device(self) -> Device {
        match self {
            Source::Key(_) | Source::Mouse(_) | Source::Wheel(_) => Device::KeyboardMouse,
            Source::Pad(_) | Source::Stick(_) => Device::Controller,
        }
    }

    /// the input as a person would call it.
    pub fn name(self) -> String {
        match self {
            Source::Key(key) => crate::menus::key_name(key),
            Source::Mouse(MouseButton::Left) => "Left Click".to_owned(),
            Source::Mouse(MouseButton::Right) => "Right Click".to_owned(),
            Source::Mouse(MouseButton::Middle) => "Middle Click".to_owned(),
            Source::Mouse(MouseButton::Back) => "Mouse Back".to_owned(),
            Source::Mouse(MouseButton::Forward) => "Mouse Forward".to_owned(),
            Source::Mouse(MouseButton::Other(n)) => format!("Mouse {n}"),
            Source::Pad(button) => crate::gamepad::button_name(button).to_owned(),
            Source::Stick(Stick::Left) => "Left Stick".to_owned(),
            Source::Stick(Stick::Right) => "Right Stick".to_owned(),
            Source::Wheel(Wheel::Up) => "Wheel Up".to_owned(),
            Source::Wheel(Wheel::Down) => "Wheel Down".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    KeyboardMouse,
    Controller,
}

/// what assigning an input already used by another action does to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolve {
    /// the other action takes this one's old input in that slot.
    Swap,
    /// the other action loses the input.
    Replace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindError {
    /// the slot is past the primary and secondary.
    NoSuchSlot,
    /// taking it would leave a Screen or battle unreachable from the device.
    Required(Action),
    /// the action takes no input from that device.
    NotOnDevice(Action),
    /// a stick for a button's action, or a button for a stick's.
    WrongKind(Action),
    /// a Wheel Notch for an action that is held, not a Tap Action.
    NotTap(Action),
}

/// each action's primary and secondary input, one map a device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, from = "StoredBindings")]
pub struct ActionBindings {
    pub keyboard_mouse: BTreeMap<Action, Vec<Source>>,
    pub controller: BTreeMap<Action, Vec<Source>>,
}

/// bindings as saved, which may predate some actions or name ones since
/// retired (Powers Up and Powers Down), whose inputs are dropped.
#[derive(Deserialize)]
#[serde(default)]
struct StoredBindings {
    #[serde(deserialize_with = "known_actions")]
    keyboard_mouse: BTreeMap<Action, Vec<Source>>,
    #[serde(deserialize_with = "known_actions")]
    controller: BTreeMap<Action, Vec<Source>>,
}

impl Default for StoredBindings {
    fn default() -> Self {
        let ActionBindings { keyboard_mouse, controller } = ActionBindings::default();
        StoredBindings { keyboard_mouse, controller }
    }
}

/// a saved map's actions, less any name no action answers to.
fn known_actions<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<BTreeMap<Action, Vec<Source>>, D::Error> {
    use serde::de::IntoDeserializer;
    let saved = BTreeMap::<String, Vec<Source>>::deserialize(deserializer)?;
    Ok(saved
        .into_iter()
        .filter_map(|(name, sources)| {
            let action = Action::deserialize(name.as_str().into_deserializer()).map_err(|_: serde::de::value::Error| ()).ok()?;
            Some((action, sources))
        })
        .collect())
}

impl From<StoredBindings> for ActionBindings {
    /// an action saved bindings lack gets its defaults, less any input an
    /// action wanted at the same time already uses.
    fn from(stored: StoredBindings) -> Self {
        let mut bindings = ActionBindings { keyboard_mouse: stored.keyboard_mouse, controller: stored.controller };
        // an input saved for an action its device no longer holds
        for device in [Device::KeyboardMouse, Device::Controller] {
            bindings.map_mut(device).retain(|action, _| action.on(device));
            // a Wheel Notch saved for an action that is no longer a Tap Action
            for (action, sources) in bindings.map_mut(device) {
                sources.retain(|&source| action.takes(source));
            }
        }
        let defaults = ActionBindings::default();
        // Escape opens the Frontend Menu since 0.4.0, so it no longer
        // reaches an action: an action saved with it, Pause and Back as
        // they once were, takes its free defaults in its place
        let escape = Source::Key(KeyCode::Escape);
        let lost: Vec<Action> = bindings.keyboard_mouse.iter().filter(|(_, sources)| sources.contains(&escape)).map(|(&action, _)| action).collect();
        for action in lost {
            bindings.keyboard_mouse.get_mut(&action).expect("listed above").retain(|&source| source != escape);
            for &source in defaults.sources(Device::KeyboardMouse, action) {
                let sources = &bindings.keyboard_mouse[&action];
                if sources.len() < 2 && !sources.contains(&source) && bindings.conflicts(action, source).is_empty() {
                    bindings.keyboard_mouse.get_mut(&action).expect("listed above").push(source);
                }
            }
        }
        for device in [Device::KeyboardMouse, Device::Controller] {
            for (&action, sources) in defaults.map(device) {
                if bindings.map(device).contains_key(&action) { continue; }
                let free: Vec<Source> = sources.iter().copied().filter(|&source| bindings.conflicts(action, source).is_empty()).collect();
                bindings.map_mut(device).insert(action, free);
            }
        }
        bindings
    }
}

impl Default for ActionBindings {
    fn default() -> Self {
        use Action::*;
        let key = Source::Key;
        let pad = Source::Pad;
        let keyboard_mouse = [
            (MoveUp, vec![key(KeyCode::KeyW)]),
            (MoveDown, vec![key(KeyCode::KeyS)]),
            (MoveLeft, vec![key(KeyCode::KeyA)]),
            (MoveRight, vec![key(KeyCode::KeyD)]),
            (Walk, vec![key(KeyCode::ShiftLeft)]),
            (Dodge, vec![key(KeyCode::ControlLeft)]),
            (Attack, vec![Source::Mouse(MouseButton::Left), key(KeyCode::Space)]),
            (UsePower, vec![key(KeyCode::KeyE), Source::Mouse(MouseButton::Right)]),
            (PreviousPower, vec![key(KeyCode::ArrowLeft), Source::Wheel(Wheel::Up)]),
            (NextPower, vec![key(KeyCode::ArrowRight), Source::Wheel(Wheel::Down)]),
            (VehicleAbility, vec![key(KeyCode::KeyF)]),
            (ExitVehicle, vec![key(KeyCode::KeyG)]),
            (ChangeView, vec![key(KeyCode::KeyV)]),
            (Pause, vec![key(KeyCode::Enter)]),
            (NavigateUp, vec![key(KeyCode::ArrowUp)]),
            (NavigateDown, vec![key(KeyCode::ArrowDown)]),
            (NavigateLeft, vec![key(KeyCode::ArrowLeft)]),
            (NavigateRight, vec![key(KeyCode::ArrowRight)]),
            (Confirm, vec![key(KeyCode::Enter), key(KeyCode::Space)]),
            (Back, vec![key(KeyCode::Backspace)]),
            (Skip, vec![key(KeyCode::KeyX)]),
            (PreviousIdol, vec![key(KeyCode::KeyQ)]),
            (NextIdol, vec![key(KeyCode::KeyE)]),
            (ZoomIn, vec![key(KeyCode::KeyR)]),
            (ZoomOut, vec![key(KeyCode::KeyF)]),
        ];
        let controller = [
            (Dodge, vec![pad(Button::South)]),
            (Attack, vec![pad(Button::RightTrigger2)]),
            (UsePower, vec![pad(Button::RightTrigger), pad(Button::DPadDown)]),
            (PreviousPower, vec![pad(Button::DPadLeft)]),
            (NextPower, vec![pad(Button::DPadRight)]),
            (VehicleAbility, vec![pad(Button::LeftThumb)]),
            (ExitVehicle, vec![pad(Button::RightThumb)]),
            (ChangeView, vec![pad(Button::North)]),
            (GyroAim, vec![pad(Button::LeftTrigger2)]),
            (Pause, vec![pad(Button::Start)]),
            (NavigateUp, vec![pad(Button::DPadUp)]),
            (NavigateDown, vec![pad(Button::DPadDown)]),
            (NavigateLeft, vec![pad(Button::DPadLeft)]),
            (NavigateRight, vec![pad(Button::DPadRight)]),
            (Confirm, vec![pad(Button::South)]),
            (Back, vec![pad(Button::East)]),
            (Skip, vec![pad(Button::Start)]),
            (PreviousIdol, vec![pad(Button::LeftTrigger)]),
            (NextIdol, vec![pad(Button::RightTrigger)]),
            (ZoomIn, vec![pad(Button::RightTrigger2)]),
            (ZoomOut, vec![pad(Button::LeftTrigger2)]),
            (IdolViewOrbit, vec![Source::Stick(Stick::Right)]),
        ];
        ActionBindings { keyboard_mouse: keyboard_mouse.into_iter().collect(), controller: controller.into_iter().collect() }
    }
}

impl ActionBindings {
    fn map(&self, device: Device) -> &BTreeMap<Action, Vec<Source>> {
        match device {
            Device::KeyboardMouse => &self.keyboard_mouse,
            Device::Controller => &self.controller,
        }
    }

    fn map_mut(&mut self, device: Device) -> &mut BTreeMap<Action, Vec<Source>> {
        match device {
            Device::KeyboardMouse => &mut self.keyboard_mouse,
            Device::Controller => &mut self.controller,
        }
    }

    /// the action's primary then secondary input on a device.
    pub fn sources(&self, device: Device, action: Action) -> &[Source] {
        self.map(device).get(&action).map_or(&[], Vec::as_slice)
    }

    /// the other actions wanted at the same time as action that already
    /// use source.
    pub fn conflicts(&self, action: Action, source: Source) -> Vec<Action> {
        self.map(source.device())
            .iter()
            .filter(|&(&other, sources)| other != action && other.overlaps(action) && sources.contains(&source))
            .map(|(&other, _)| other)
            .collect()
    }

    /// puts source in the action's slot (0 primary, 1 secondary), taking
    /// it from any action it conflicts with as resolve says.
    pub fn assign(&mut self, action: Action, slot: usize, source: Source, resolve: Resolve) -> Result<(), BindError> {
        self.assign_over(action, slot, source, resolve, self.conflicts(action, source))
    }

    /// gives an action of Solo Pause's Bindings page a new primary button.
    /// Another action listed there that has it takes the old one; the
    /// menus' own actions, not listed, always keep theirs, so no choice
    /// made there can leave the menus without a button.
    pub fn assign_row(&mut self, action: Action, button: Button) -> Result<(), BindError> {
        let source = Source::Pad(button);
        let listed = zakuro_core::aim_mouse::BINDING_ROWS.iter().filter_map(|&(key, _)| Action::of_row(key));
        let conflicts = listed.filter(|&other| other != action && self.sources(Device::Controller, other).contains(&source)).collect();
        self.assign_over(action, 0, source, Resolve::Swap, conflicts)
    }

    fn assign_over(&mut self, action: Action, slot: usize, source: Source, resolve: Resolve, conflicts: Vec<Action>) -> Result<(), BindError> {
        if slot > 1 {
            return Err(BindError::NoSuchSlot);
        }
        let device = source.device();
        if !action.on(device) {
            return Err(BindError::NotOnDevice(action));
        }
        if action.stick() != matches!(source, Source::Stick(_)) {
            return Err(BindError::WrongKind(action));
        }
        if !action.takes(source) {
            return Err(BindError::NotTap(action));
        }
        let previous = self.sources(device, action).get(slot).copied();
        let mut next = self.clone();
        for other in conflicts {
            let sources = next.map_mut(device).entry(other).or_default();
            let at = sources.iter().position(|&bound| bound == source).expect("a conflict holds the source");
            match (resolve, previous) {
                (Resolve::Swap, Some(previous)) if !sources.contains(&previous) && other.takes(previous) => sources[at] = previous,
                _ => {
                    sources.remove(at);
                }
            }
            if other.required() && sources.is_empty() {
                return Err(BindError::Required(other));
            }
        }
        let sources = next.map_mut(device).entry(action).or_default();
        // the action's own other slot holding it: the two change places
        match (sources.iter().position(|&bound| bound == source), sources.get(slot).copied()) {
            (Some(at), Some(previous)) => {
                sources[at] = previous;
                sources[slot] = source;
            }
            (Some(_), None) => {}
            (None, Some(_)) => sources[slot] = source,
            (None, None) => sources.push(source),
        }
        *self = next;
        Ok(())
    }

    /// takes the input out of the action's slot.
    pub fn clear(&mut self, device: Device, action: Action, slot: usize) -> Result<(), BindError> {
        let sources = self.map_mut(device).entry(action).or_default();
        if slot >= sources.len() {
            return Ok(());
        }
        if action.required() && sources.len() == 1 {
            return Err(BindError::Required(action));
        }
        sources.remove(slot);
        Ok(())
    }

    /// whether any action uses source.
    pub fn binds(&self, source: Source) -> bool {
        self.map(source.device()).values().any(|sources| sources.contains(&source))
    }

    /// whether an input on the action does it in context. Change View is
    /// Gear on Chapter Select, among the menus' actions: sharing an input
    /// with one of them, it leaves it to that one there.
    fn acts(&self, action: Action, source: Source, context: Context) -> bool {
        let bound = |action: Action| self.sources(source.device(), action).contains(&source);
        action.active(context)
            && bound(action)
            && !(action == Action::ChangeView
                && context == Context::ChapterSelect
                && Action::ALL.into_iter().any(|other| other.section() == Section::Screens && bound(other)))
    }

    /// the actions source starts in context.
    pub fn actions(&self, source: Source, context: Context) -> impl Iterator<Item = Action> + '_ {
        self.map(source.device()).keys().copied().filter(move |&action| self.acts(action, source, context))
    }

    /// the console's button symbols as a device's inputs for the actions on
    /// those buttons, label drawing an input: A as Confirm's, B as Back's,
    /// L as Attack's, the +Control Pad as the menu directions' and the
    /// circle pad as Move's.
    pub fn prompts(&self, device: Device, label: impl Fn(Source) -> Label) -> Prompts {
        use Action::*;
        let mut prompts = Prompts::default();
        let first = |action: Action| self.sources(device, action).first().copied();
        for (input, action) in [
            (Input::A, Confirm),
            (Input::B, Back),
            (Input::L, Attack),
            (Input::X, ChangeView),
            (Input::Up, NavigateUp),
            (Input::Down, NavigateDown),
            (Input::Left, NavigateLeft),
            (Input::Right, NavigateRight),
        ] {
            if let Some(source) = first(action) {
                prompts.set(input, label(source));
            }
        }
        let directions = [NavigateUp, NavigateLeft, NavigateDown, NavigateRight].map(first);
        let moves = [MoveUp, MoveLeft, MoveDown, MoveRight].map(first);
        match device {
            Device::Controller => {
                let cross = [Button::DPadUp, Button::DPadLeft, Button::DPadDown, Button::DPadRight].map(|button| Some(Source::Pad(button)));
                if directions == cross {
                    prompts.set(Input::DPad, Label::Cross(None));
                    prompts.set(Input::UpDown, Label::Cross(Some(Direction::UpDown)));
                    prompts.set(Input::LeftRight, Label::Cross(Some(Direction::LeftRight)));
                }
                prompts.set(Input::CirclePad, Label::Stick("L".into()));
            }
            Device::KeyboardMouse => {
                // the keys side by side on one cap, as WASD reads
                let together = |sources: &[Option<Source>]| {
                    let names: Vec<String> = sources
                        .iter()
                        .flatten()
                        .map(|&source| match label(source) {
                            Label::Key(name) => name,
                            _ => source.name(),
                        })
                        .collect();
                    Label::Key(names.join(""))
                };
                prompts.set(Input::DPad, together(&directions));
                prompts.set(Input::UpDown, together(&[directions[0], directions[2]]));
                prompts.set(Input::LeftRight, together(&[directions[1], directions[3]]));
                prompts.set(Input::CirclePad, together(&moves));
            }
        }
        prompts
    }
}

/// each action's first input on the device the faces say is in use (a
/// controller's, or the keyboard and mouse's for none), as the action's
/// symbol, for Dynamic Input Textures that show an action rather than a
/// console button. The Idol View's mouse gestures count as bindings:
/// left-drag turns it (Idol View Orbit) and right-drag moves it (Idol View
/// Pan).
pub fn action_prompts(prompts: &mut Prompts, bindings: &ActionBindings, faces: Option<crate::gamepad::Faces>) {
    let device = if faces.is_some() { Device::Controller } else { Device::KeyboardMouse };
    let label = |source: Source| match source {
        Source::Pad(button) => match faces {
            Some(faces) => crate::gamepad::label(button, faces),
            None => crate::input::label(source),
        },
        Source::Stick(Stick::Left) => Label::Stick("L".into()),
        Source::Stick(Stick::Right) => Label::Stick("R".into()),
        other => crate::input::label(other),
    };
    for action in Action::ALL {
        let first = bindings.sources(device, action).first().copied();
        prompts.set_action(&format!("{action:?}"), first.map(label));
    }
    if device == Device::KeyboardMouse {
        use zakuro_core::services::prompts::MouseButton as Click;
        prompts.set_action("IdolViewOrbit", Some(Label::Mouse(Click::Left)));
        prompts.set_action("IdolViewPan", Some(Label::Mouse(Click::Right)));
    }
}

/// the movement keys' lean shortened to Walk's, the length and not each
/// axis so a diagonal walks no faster.
pub fn walk(circle: [f32; 2], lean: f32) -> [f32; 2] {
    let length = circle[0].hypot(circle[1]);
    if length == 0.0 {
        return circle;
    }
    circle.map(|axis| axis * lean / length)
}

/// the console's input the held inputs make in a context: its buttons and
/// the circle pad and C-stick as keys push them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Held {
    pub buttons: PadState,
    pub circle: [f32; 2],
    pub c_stick: [f32; 2],
    pub gyro_aim: bool,
    /// Walk is held: the circle pad is for walk to shorten.
    pub walk: bool,
}

/// the inputs held now, on both devices, each with the context it was
/// pressed in: an input acts only there, so Enter held from a battle into
/// the Pause it opened does not go on to press Confirm there.
#[derive(Debug, Clone, Default)]
pub struct Inputs {
    held: Vec<(Source, Context)>,
}

impl Inputs {
    /// presses source in context, returning the actions the press starts:
    /// those it is bound to that no other held input already holds, so an
    /// action done once a press is done once however many of its inputs
    /// are down.
    pub fn press(&mut self, bindings: &ActionBindings, source: Source, context: Context) -> Vec<Action> {
        if self.held.iter().any(|&(held, _)| held == source) {
            return Vec::new();
        }
        let already = |action: Action| {
            self.held.iter().any(|&(held, pressed_in)| pressed_in == context && bindings.sources(held.device(), action).contains(&held))
        };
        let started = bindings.actions(source, context).filter(|&action| !already(action)).collect();
        self.held.push((source, context));
        started
    }

    pub fn release(&mut self, source: Source) {
        self.held.retain(|&(held, _)| held != source);
    }

    /// lets go of everything, when the window loses focus.
    pub fn release_all(&mut self) {
        self.held.clear();
    }

    /// lets go of the inputs of one kind, a controller's when it goes away
    /// or the mouse's when it stops aiming.
    pub fn release_where(&mut self, gone: impl Fn(Source) -> bool) {
        self.held.retain(|&(held, _)| !gone(held));
    }

    pub fn held(&self, bindings: &ActionBindings, context: Context) -> Held {
        let on = |action: Action| {
            self.held.iter().any(|&(source, pressed_in)| pressed_in == context && bindings.acts(action, source, context))
        };
        let axis = |plus: Action, minus: Action| on(plus) as i8 as f32 - on(minus) as i8 as f32;
        let mut buttons = PadState::default();
        for action in Action::ALL {
            if let Some(button) = action.button().filter(|_| on(action)) {
                buttons.set(button, true);
            }
        }
        Held {
            buttons,
            circle: [axis(Action::MoveRight, Action::MoveLeft), axis(Action::MoveUp, Action::MoveDown)],
            c_stick: [axis(Action::AimRight, Action::AimLeft), axis(Action::AimUp, Action::AimDown)],
            gyro_aim: on(Action::GyroAim),
            walk: on(Action::Walk),
        }
    }
}

/// the Action Bindings an older settings file's console buttons make, as
/// far as each one has a single meaning; the rest keep their defaults.
pub fn migrate(keys: &crate::settings::Keys, pad: &crate::settings::PadButtons) -> ActionBindings {
    use crate::settings::{Keys, PadButtons};
    let mut bindings = ActionBindings::default();
    let (fresh_keys, fresh_pad) = (Keys::default(), PadButtons::default());
    let mut keep = |action: Action, old: Source, fresh: Source| {
        // only what the player changed; the console's defaults are not a
        // choice worth keeping over the new ones
        if old != fresh {
            let _ = bindings.assign(action, 0, old, Resolve::Swap);
        }
    };
    let key = Source::Key;
    for (action, old, fresh) in [
        (Action::MoveUp, keys.circle_up, fresh_keys.circle_up),
        (Action::MoveDown, keys.circle_down, fresh_keys.circle_down),
        (Action::MoveLeft, keys.circle_left, fresh_keys.circle_left),
        (Action::MoveRight, keys.circle_right, fresh_keys.circle_right),
        (Action::AimUp, keys.c_up, fresh_keys.c_up),
        (Action::AimDown, keys.c_down, fresh_keys.c_down),
        (Action::AimLeft, keys.c_left, fresh_keys.c_left),
        (Action::AimRight, keys.c_right, fresh_keys.c_right),
        (Action::Attack, keys.l, fresh_keys.l),
        (Action::UsePower, keys.power, fresh_keys.power),
        (Action::VehicleAbility, keys.vehicle_ability, fresh_keys.vehicle_ability),
        (Action::ExitVehicle, keys.vehicle_exit, fresh_keys.vehicle_exit),
        (Action::ChangeView, keys.x, fresh_keys.x),
        (Action::Confirm, keys.a, fresh_keys.a),
        (Action::Back, keys.b, fresh_keys.b),
    ] {
        keep(action, key(old), key(fresh));
    }
    let pad_source = Source::Pad;
    for (action, old, fresh) in [
        (Action::Confirm, pad.a, fresh_pad.a),
        (Action::Back, pad.b, fresh_pad.b),
        (Action::Attack, pad.l, fresh_pad.l),
        (Action::VehicleAbility, pad.vehicle_ability, fresh_pad.vehicle_ability),
        (Action::ExitVehicle, pad.vehicle_exit, fresh_pad.vehicle_exit),
        (Action::ChangeView, pad.x, fresh_pad.x),
    ] {
        keep(action, pad_source(old), pad_source(fresh));
    }
    bindings
}

/// the console buttons an older file changed that have no single action:
/// the D-pad, Start, Select, Y, R, ZL and ZR, for the player to review.
pub fn unmigrated(keys: &crate::settings::Keys, pad: &crate::settings::PadButtons) -> Vec<&'static str> {
    use crate::settings::{Keys, PadButtons};
    let mut keys_now = keys.clone();
    let mut keys_then = Keys::default();
    let mut changed: Vec<&'static str> = keys_now
        .all_mut()
        .into_iter()
        .zip(keys_then.all_mut())
        .filter(|((name, now), (_, then))| **now != **then && AMBIGUOUS.contains(name))
        .map(|((name, _), _)| name)
        .collect();
    let mut pad_now = pad.clone();
    let mut pad_then = PadButtons::default();
    for ((name, now), (_, then)) in pad_now.all_mut().into_iter().zip(pad_then.all_mut()) {
        if *now != *then && AMBIGUOUS.contains(&name) && !changed.contains(&name) {
            changed.push(name);
        }
    }
    changed
}

const AMBIGUOUS: [&str; 10] =
    ["Y", "R", "Start", "Select", "D-pad up", "D-pad down", "D-pad left", "D-pad right", "ZL", "ZR"];

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> Source {
        Source::Key(code)
    }

    /// two inputs on one action: letting go of one keeps it held.
    #[test]
    fn a_second_input_keeps_the_action_held() {
        let bindings = ActionBindings::default();
        let mut inputs = Inputs::default();
        inputs.press(&bindings, Source::Mouse(MouseButton::Left), Context::Gameplay);
        inputs.press(&bindings, key(KeyCode::Space), Context::Gameplay);
        inputs.release(key(KeyCode::Space));
        assert!(inputs.held(&bindings, Context::Gameplay).buttons.contains(PadState::L));
        inputs.release(Source::Mouse(MouseButton::Left));
        assert!(!inputs.held(&bindings, Context::Gameplay).buttons.contains(PadState::L));
    }

    /// Enter is Pause in a battle and Confirm in a Screen, and held from a
    /// battle into the Pause it opened it does not go on to press Confirm.
    #[test]
    fn one_key_does_its_contexts_action_only() {
        let bindings = ActionBindings::default();
        let mut inputs = Inputs::default();
        inputs.press(&bindings, key(KeyCode::Enter), Context::Gameplay);
        assert_eq!(inputs.held(&bindings, Context::Gameplay).buttons, PadState::START);
        assert_eq!(inputs.held(&bindings, Context::Screens).buttons, PadState::default());
        inputs.release(key(KeyCode::Enter));
        inputs.press(&bindings, key(KeyCode::Enter), Context::Screens);
        assert_eq!(inputs.held(&bindings, Context::Screens).buttons, PadState::A);
        // Space confirms in a Screen without firing, and fires in a battle
        let mut inputs = Inputs::default();
        inputs.press(&bindings, key(KeyCode::Space), Context::Screens);
        assert_eq!(inputs.held(&bindings, Context::Screens).buttons, PadState::A);
        let mut inputs = Inputs::default();
        inputs.press(&bindings, key(KeyCode::Space), Context::Gameplay);
        assert_eq!(inputs.held(&bindings, Context::Gameplay).buttons, PadState::L);
    }

    /// Change View is the game's X in a battle, as its own hint says.
    #[test]
    fn change_view_presses_x_in_a_battle() {
        let bindings = ActionBindings::default();
        let mut inputs = Inputs::default();
        inputs.press(&bindings, key(KeyCode::KeyV), Context::Gameplay);
        assert_eq!(inputs.held(&bindings, Context::Gameplay).buttons, PadState::X);
        let pad = bindings.prompts(Device::Controller, |source| Label::Key(source.name()));
        assert_eq!(pad.get(Input::X), &Label::Key("Top face".into()));
    }

    #[test]
    fn chapter_select_gear_uses_the_displayed_x_binding() {
        let bindings = ActionBindings::default();
        for (source, device) in [(key(KeyCode::KeyV), Device::KeyboardMouse), (Source::Pad(Button::North), Device::Controller)] {
            let prompts = bindings.prompts(device, |source| Label::Key(source.name()));
            assert_eq!(prompts.get(Input::X), &Label::Key(source.name()));
            let mut inputs = Inputs::default();
            inputs.press(&bindings, source, Context::ChapterSelect);
            assert_eq!(inputs.held(&bindings, Context::ChapterSelect).buttons, PadState::X);
            assert!(inputs.held(&bindings, Context::Screens).buttons.is_empty());
            inputs.release(source);
            inputs.press(&bindings, source, Context::Screens);
            assert!(inputs.held(&bindings, Context::Screens).buttons.is_empty());
        }
    }

    /// movement keys push the circle pad; opposite keys cancel out.
    #[test]
    fn movement_keys_push_the_circle_pad() {
        let bindings = ActionBindings::default();
        let mut inputs = Inputs::default();
        inputs.press(&bindings, key(KeyCode::KeyW), Context::Gameplay);
        inputs.press(&bindings, key(KeyCode::KeyA), Context::Gameplay);
        assert_eq!(inputs.held(&bindings, Context::Gameplay).circle, [-1.0, 1.0]);
        inputs.press(&bindings, key(KeyCode::KeyD), Context::Gameplay);
        assert_eq!(inputs.held(&bindings, Context::Gameplay).circle, [0.0, 1.0]);
        let mut inputs = Inputs::default();
        inputs.press(&bindings, key(KeyCode::KeyS), Context::Screens);
        assert_eq!(inputs.held(&bindings, Context::Screens).circle, [0.0, -1.0]);
    }

    #[test]
    fn dodge_loads_its_defaults_and_only_starts_once_per_press() {
        let bindings: ActionBindings = toml::from_str("[controller]\nconfirm = [{ Pad = \"South\" }]\n").unwrap();
        let south = Source::Pad(Button::South);
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Dodge), &[Source::Key(KeyCode::ControlLeft)]);
        assert_eq!(bindings.sources(Device::Controller, Action::Dodge), &[south]);
        assert!(Action::Dodge.tap());

        let mut inputs = Inputs::default();
        assert_eq!(inputs.press(&bindings, south, Context::Gameplay), vec![Action::Dodge]);
        assert!(inputs.press(&bindings, south, Context::Gameplay).is_empty());
        inputs.release(south);
        assert_eq!(inputs.press(&bindings, south, Context::Screens), vec![Action::Confirm]);
    }

    /// Walk is held in a battle only, and shortens a lean to its length,
    /// diagonals included, keeping no lean none.
    #[test]
    fn walk_shortens_the_lean() {
        let bindings = ActionBindings::default();
        let mut inputs = Inputs::default();
        inputs.press(&bindings, key(KeyCode::ShiftLeft), Context::Gameplay);
        assert!(inputs.held(&bindings, Context::Gameplay).walk);
        inputs.release(key(KeyCode::ShiftLeft));
        assert!(!inputs.held(&bindings, Context::Gameplay).walk);
        inputs.press(&bindings, key(KeyCode::ShiftLeft), Context::Screens);
        assert!(!inputs.held(&bindings, Context::Screens).walk, "a Screen's movement is never shortened");

        assert_eq!(walk([0.0, 0.0], 0.5), [0.0, 0.0], "Walk alone does not move");
        assert_eq!(walk([0.0, 1.0], 0.5), [0.0, 0.5]);
        let [x, y] = walk([1.0, 1.0], 0.5);
        assert!((x.hypot(y) - 0.5).abs() < 1e-6 && (x - y).abs() < 1e-6, "diagonal {x}, {y}");
    }

    /// Walk is the keyboard's: no controller input can be given to it, and
    /// a saved file from before it gets Shift.
    #[test]
    fn walk_is_keyboard_only() {
        let mut bindings = ActionBindings::default();
        assert_eq!(bindings.sources(Device::Controller, Action::Walk), &[]);
        assert_eq!(
            bindings.assign(Action::Walk, 0, Source::Pad(Button::LeftThumb), Resolve::Replace),
            Err(BindError::NotOnDevice(Action::Walk))
        );
        bindings.assign(Action::Walk, 0, key(KeyCode::KeyC), Resolve::Replace).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Walk), &[key(KeyCode::KeyC)]);
        let saved = "[keyboard_mouse]\nmove_up = [{ Key = \"KeyW\" }]\n";
        let bindings: ActionBindings = toml::from_str(saved).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Walk), &[key(KeyCode::ShiftLeft)]);
    }

    /// Gyro Aim is the controller's: a key cannot hold it, and one an older
    /// file saved for it is dropped.
    #[test]
    fn gyro_aim_is_controller_only() {
        let mut bindings = ActionBindings::default();
        assert_eq!(
            bindings.assign(Action::GyroAim, 0, key(KeyCode::KeyG), Resolve::Replace),
            Err(BindError::NotOnDevice(Action::GyroAim))
        );
        let saved = "[keyboard_mouse]\ngyro_aim = [{ Key = \"KeyC\" }]\n";
        let bindings: ActionBindings = toml::from_str(saved).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::GyroAim), &[]);
        assert_eq!(bindings.sources(Device::Controller, Action::GyroAim), &[Source::Pad(Button::LeftTrigger2)]);
    }

    /// every action is listed once, in its section, on each device that
    /// holds it.
    #[test]
    fn sections_list_every_action_once() {
        for device in [Device::KeyboardMouse, Device::Controller] {
            let listed: Vec<Action> = Section::ALL.into_iter().flat_map(|section| section.actions(device)).collect();
            let expected: Vec<Action> = Action::ALL.into_iter().filter(|action| action.on(device)).collect();
            assert_eq!(listed.len(), expected.len());
            assert!(expected.iter().all(|action| listed.contains(action)));
        }
        let combat: Vec<Action> = Section::Combat.actions(Device::Controller).collect();
        assert_eq!(combat.last(), Some(&Action::Pause), "Pause ends Combat");
        assert_eq!(Section::Aim.actions(Device::KeyboardMouse).count(), 4, "no Gyro Aim on the keyboard");
    }

    /// an input used in the same context is a conflict; one used only in
    /// the other context is not.
    #[test]
    fn saved_bindings_without_the_idol_actions_get_their_free_defaults() {
        // Q taken by Confirm in the saved map: Previous Idol gets no key
        let saved = "[keyboard_mouse]\nconfirm = [{ Key = \"KeyQ\" }]\n";
        let bindings: ActionBindings = toml::from_str(saved).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::PreviousIdol), &[]);
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::NextIdol), &[key(KeyCode::KeyE)]);
        assert_eq!(bindings.sources(Device::Controller, Action::ZoomIn), &[Source::Pad(Button::RightTrigger2)]);
    }

    /// a file from before Previous and Next Power keeps its Powers Left
    /// and Right inputs and drops Powers Up and Down's.
    #[test]
    fn saved_power_directions_load_as_previous_and_next_power() {
        let saved = "[keyboard_mouse]\npower_up = [{ Key = \"KeyT\" }]\npower_down = [{ Key = \"KeyG\" }]\npower_left = [{ Key = \"KeyZ\" }]\npower_right = [{ Key = \"KeyC\" }]\n";
        let bindings: ActionBindings = toml::from_str(saved).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::PreviousPower), &[key(KeyCode::KeyZ)]);
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::NextPower), &[key(KeyCode::KeyC)]);
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::ExitVehicle), &[key(KeyCode::KeyG)], "Powers Down's G is free again");
        let resaved = toml::to_string(&bindings).unwrap();
        assert!(resaved.contains("previous_power") && !resaved.contains("power_up"), "{resaved}");
    }

    #[test]
    fn idol_view_orbit_takes_a_stick_and_only_it_does() {
        let mut bindings = ActionBindings::default();
        assert_eq!(bindings.sources(Device::Controller, Action::IdolViewOrbit), &[Source::Stick(Stick::Right)]);
        assert_eq!(bindings.assign(Action::IdolViewOrbit, 0, Source::Pad(Button::South), Resolve::Swap), Err(BindError::WrongKind(Action::IdolViewOrbit)));
        assert_eq!(bindings.assign(Action::Confirm, 0, Source::Stick(Stick::Left), Resolve::Swap), Err(BindError::WrongKind(Action::Confirm)));
        assert_eq!(bindings.assign(Action::IdolViewOrbit, 0, Source::Stick(Stick::Left), Resolve::Swap), Ok(()));
        assert_eq!(bindings.sources(Device::Controller, Action::IdolViewOrbit), &[Source::Stick(Stick::Left)]);
        let saved: ActionBindings = toml::from_str(&toml::to_string(&bindings).unwrap()).unwrap();
        assert_eq!(saved, bindings, "a stick binding saves");
        let older: ActionBindings = toml::from_str("[controller]\nconfirm = [{ Pad = \"South\" }]\n").unwrap();
        assert_eq!(older.sources(Device::Controller, Action::IdolViewOrbit), &[Source::Stick(Stick::Right)], "older saves get the right stick");
    }

    #[test]
    fn conflicts_are_only_within_a_context() {
        let bindings = ActionBindings::default();
        // G is Exit Vehicle, a battle's; Confirm is a Screen's
        assert!(bindings.conflicts(Action::Confirm, key(KeyCode::KeyG)).is_empty());
        // W moves everywhere, so it conflicts with both kinds
        assert_eq!(bindings.conflicts(Action::Attack, key(KeyCode::KeyW)), vec![Action::MoveUp]);
        assert_eq!(bindings.conflicts(Action::Confirm, key(KeyCode::KeyW)), vec![Action::MoveUp]);
    }

    /// Swap gives the other action the old input; Replace takes it away.
    #[test]
    fn swap_and_replace() {
        let mut bindings = ActionBindings::default();
        bindings.assign(Action::Attack, 0, key(KeyCode::KeyE), Resolve::Swap).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Attack)[0], key(KeyCode::KeyE));
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::UsePower)[0], Source::Mouse(MouseButton::Left));

        let mut bindings = ActionBindings::default();
        bindings.assign(Action::Attack, 0, key(KeyCode::KeyE), Resolve::Replace).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::UsePower), &[Source::Mouse(MouseButton::Right)]);
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Attack), &[key(KeyCode::KeyE), key(KeyCode::Space)]);
    }

    /// an action's secondary input put in its primary slot swaps the two,
    /// losing neither.
    #[test]
    fn moving_an_input_within_an_action_swaps_its_slots() {
        let mut bindings = ActionBindings::default();
        bindings.assign(Action::Attack, 0, key(KeyCode::Space), Resolve::Replace).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Attack), &[key(KeyCode::Space), Source::Mouse(MouseButton::Left)]);
    }

    /// a press starts an action only when none of its other inputs holds it,
    /// so Use Power on both of its inputs uses one power.
    #[test]
    fn an_action_starts_once_however_many_inputs_press_it() {
        let bindings = ActionBindings::default();
        let mut inputs = Inputs::default();
        assert_eq!(inputs.press(&bindings, key(KeyCode::KeyE), Context::Gameplay), vec![Action::UsePower]);
        assert!(inputs.press(&bindings, Source::Mouse(MouseButton::Right), Context::Gameplay).is_empty());
        assert!(inputs.press(&bindings, key(KeyCode::KeyE), Context::Gameplay).is_empty(), "a held input is not pressed again");
        inputs.release(key(KeyCode::KeyE));
        inputs.release(Source::Mouse(MouseButton::Right));
        assert_eq!(inputs.press(&bindings, Source::Mouse(MouseButton::Right), Context::Gameplay), vec![Action::UsePower]);
        // the mouse stops aiming: its inputs let go, the keyboard's stay
        inputs.press(&bindings, key(KeyCode::Space), Context::Gameplay);
        inputs.release_where(|source| matches!(source, Source::Mouse(_)));
        assert!(inputs.held(&bindings, Context::Gameplay).buttons.contains(PadState::L));
        assert!(inputs.press(&bindings, Source::Mouse(MouseButton::Right), Context::Gameplay) == vec![Action::UsePower]);
    }

    /// the game's prompts show the inputs on the actions: A as Confirm's,
    /// following a rebinding, and the circle pad as the movement keys.
    #[test]
    fn prompts_follow_the_action_bindings() {
        let keycap = |source: Source| Label::Key(source.name());
        let mut bindings = ActionBindings::default();
        let prompts = bindings.prompts(Device::KeyboardMouse, keycap);
        assert_eq!(prompts.get(Input::A), &Label::Key("Enter".into()));
        assert_eq!(prompts.get(Input::CirclePad), &Label::Key("WASD".into()));
        bindings.assign(Action::Confirm, 0, key(KeyCode::KeyJ), Resolve::Replace).unwrap();
        assert_eq!(bindings.prompts(Device::KeyboardMouse, keycap).get(Input::A), &Label::Key("J".into()));
        let pad = bindings.prompts(Device::Controller, |_| Label::Round("?".into()));
        assert_eq!(pad.get(Input::DPad), &Label::Cross(None), "the menu directions on the d-pad show as it");
    }

    /// Back, Confirm, the menu directions and Pause always keep an input.
    #[test]
    fn required_actions_keep_an_input() {
        let mut bindings = ActionBindings::default();
        bindings.clear(Device::KeyboardMouse, Action::Back, 1).unwrap();
        assert_eq!(bindings.clear(Device::KeyboardMouse, Action::Back, 0), Err(BindError::Required(Action::Back)));
        let before = bindings.clone();
        // taking Pause's only key for a battle action is refused whole
        assert_eq!(
            bindings.assign(Action::Attack, 0, key(KeyCode::Enter), Resolve::Replace),
            Err(BindError::Required(Action::Pause))
        );
        assert_eq!(bindings, before);
        // a Swap gives Pause the old input, so it is allowed
        bindings.assign(Action::Attack, 0, key(KeyCode::Enter), Resolve::Swap).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Pause), &[Source::Mouse(MouseButton::Left)]);
    }

    /// a Wheel Notch binds only to Tap Actions, and a Swap never hands it
    /// to a held one.
    #[test]
    fn the_wheel_binds_only_tap_actions() {
        let wheel_down = Source::Wheel(Wheel::Down);
        let mut bindings = ActionBindings::default();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::NextPower), &[key(KeyCode::ArrowRight), wheel_down]);
        assert_eq!(bindings.assign(Action::Attack, 1, wheel_down, Resolve::Replace), Err(BindError::NotTap(Action::Attack)));
        bindings.assign(Action::ChangeView, 1, wheel_down, Resolve::Replace).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::ChangeView), &[key(KeyCode::KeyV), wheel_down]);
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::NextPower), &[key(KeyCode::ArrowRight)]);
        // Change View swapping its Wheel Down for Attack's Space would hand
        // Attack the wheel, so Attack only loses Space
        bindings.assign(Action::ChangeView, 1, key(KeyCode::Space), Resolve::Swap).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::ChangeView), &[key(KeyCode::KeyV), key(KeyCode::Space)]);
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Attack), &[Source::Mouse(MouseButton::Left)]);
    }

    /// Escape is the Frontend Menu's: no default uses it, and bindings
    /// saved before it was take it off Pause and Back, Pause getting Enter.
    #[test]
    fn escape_is_left_to_the_frontend_menu() {
        let escape = key(KeyCode::Escape);
        assert!(!ActionBindings::default().binds(escape));
        let text = "[keyboard_mouse]\npause = [{ Key = \"Escape\" }]\nback = [{ Key = \"Escape\" }, { Key = \"Backspace\" }]\nattack = [{ Mouse = \"Left\" }]\n";
        let bindings: ActionBindings = toml::from_str(text).unwrap();
        assert!(!bindings.binds(escape));
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Pause), &[key(KeyCode::Enter)]);
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Back), &[key(KeyCode::Backspace)]);
        // a player's own choices stay
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Attack), &[Source::Mouse(MouseButton::Left)]);
        // Enter taken by a battle action leaves Pause on its other key
        let text = "[keyboard_mouse]\npause = [{ Key = \"Escape\" }, { Key = \"KeyP\" }]\nattack = [{ Key = \"Enter\" }]\n";
        let bindings: ActionBindings = toml::from_str(text).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Pause), &[key(KeyCode::KeyP)]);
    }

    /// a Wheel Notch saved on an action that holds is dropped on load.
    #[test]
    fn a_saved_wheel_on_a_held_action_is_dropped() {
        let text = "[keyboard_mouse]\nattack = [{ Wheel = \"Up\" }, { Mouse = \"Left\" }]\n";
        let bindings: ActionBindings = toml::from_str(text).unwrap();
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Attack), &[Source::Mouse(MouseButton::Left)]);
    }

    /// every Row of Solo Pause's Bindings page is a battle action of the
    /// controller's, and none is one the menus need.
    #[test]
    fn the_pause_rows_are_battle_actions() {
        for (key, _) in zakuro_core::aim_mouse::BINDING_ROWS {
            let action = Action::of_row(key).unwrap_or_else(|| panic!("{key} is no action"));
            assert!(action.active(Context::Gameplay) && action.on(Device::Controller), "{key}");
            assert_ne!(action.section(), Section::Screens);
        }
        assert_eq!(Action::of_row("confirm"), None);
    }

    #[test]
    fn a_pause_row_swaps_with_another_and_leaves_the_menus_alone() {
        let pad = Source::Pad;
        let controller = |bindings: &ActionBindings, action| bindings.sources(Device::Controller, action).to_vec();
        let menus = |bindings: &ActionBindings| Section::Screens.actions(Device::Controller).map(|action| controller(bindings, action)).collect::<Vec<_>>();
        let fresh = ActionBindings::default();

        let mut bindings = fresh.clone();
        bindings.assign_row(Action::Attack, Button::LeftTrigger).unwrap();
        assert_eq!(controller(&bindings, Action::Attack), [pad(Button::LeftTrigger)], "a free button moves nothing");
        assert_eq!(bindings.controller.iter().filter(|(action, sources)| fresh.controller[action] != **sources).count(), 1);

        // Dodge and Change View change places; Confirm keeps A with them
        let mut bindings = fresh.clone();
        bindings.assign_row(Action::Dodge, Button::North).unwrap();
        assert_eq!(controller(&bindings, Action::Dodge), [pad(Button::North)]);
        assert_eq!(controller(&bindings, Action::ChangeView), [pad(Button::South)]);
        assert_eq!(menus(&bindings), menus(&fresh));

        // on Chapter Select A then confirms alone, and in a battle it changes the view
        assert_eq!(bindings.actions(pad(Button::South), Context::ChapterSelect).collect::<Vec<_>>(), [Action::Confirm]);
        assert_eq!(bindings.actions(pad(Button::South), Context::Gameplay).collect::<Vec<_>>(), [Action::ChangeView]);
        let mut inputs = Inputs::default();
        inputs.press(&bindings, pad(Button::South), Context::ChapterSelect);
        assert_eq!(inputs.held(&bindings, Context::ChapterSelect).buttons, PadState::A);

        // a secondary button swaps in its place, and Pause is never left without one
        let mut bindings = fresh.clone();
        bindings.assign_row(Action::Attack, Button::DPadDown).unwrap();
        assert_eq!(controller(&bindings, Action::UsePower), [pad(Button::RightTrigger), pad(Button::RightTrigger2)]);
        bindings.assign_row(Action::GyroAim, Button::Start).unwrap();
        assert_eq!(controller(&bindings, Action::Pause), [pad(Button::LeftTrigger2)]);
        bindings.clear(Device::Controller, Action::GyroAim, 0).unwrap();
        assert_eq!(bindings.assign_row(Action::GyroAim, Button::LeftTrigger2), Err(BindError::Required(Action::Pause)));
        assert_eq!(menus(&bindings), menus(&fresh));
    }

    /// the bindings are kept between runs.
    #[test]
    fn bindings_come_back_as_they_were_saved() {
        let mut bindings = ActionBindings::default();
        bindings.assign(Action::Attack, 1, Source::Mouse(MouseButton::Back), Resolve::Replace).unwrap();
        bindings.assign(Action::UsePower, 0, Source::Pad(Button::West), Resolve::Replace).unwrap();
        let text = toml::to_string_pretty(&bindings).unwrap();
        assert_eq!(toml::from_str::<ActionBindings>(&text).unwrap(), bindings);
    }

    /// an older file's changed buttons with one meaning carry over; ones
    /// without are listed for review.
    #[test]
    fn older_bindings_migrate_where_unambiguous() {
        use crate::settings::{Keys, PadButtons};
        let keys = Keys { l: KeyCode::KeyK, circle_up: KeyCode::KeyI, x: KeyCode::KeyC, r: KeyCode::KeyV, ..Keys::default() };
        let pad = PadButtons { a: Button::South, b: Button::East, ..PadButtons::default() };
        let bindings = migrate(&keys, &pad);
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::Attack)[0], key(KeyCode::KeyK));
        // I was the console's default, so the new default W stays
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::MoveUp)[0], key(KeyCode::KeyW));
        assert_eq!(bindings.sources(Device::Controller, Action::Confirm), &[Source::Pad(Button::South)]);
        assert_eq!(bindings.sources(Device::Controller, Action::Back), &[Source::Pad(Button::East)]);
        assert_eq!(bindings.sources(Device::KeyboardMouse, Action::ChangeView)[0], key(KeyCode::KeyC));
        assert_eq!(unmigrated(&keys, &pad), vec!["R"]);
    }
}
