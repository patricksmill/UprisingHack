//! what the user chose, kept between runs in the system's place for settings

use std::path::{Path, PathBuf};

use crate::gamepad::Button;
use serde::{Deserialize, Serialize};
use winit::keyboard::KeyCode;
use zakuro_core::services::hid::PadState;
use zakuro_gpu::{ScreenLayout, ScreenOrientation};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Renderer {
    #[default]
    Vulkan,
    OpenGl,
}

/// how pictures meet the display's refreshes: V-Sync and its kinds, or none
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Presentation {
    /// mailbox where there's one; under the variable step, what its frame rate needs
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "fifo")]
    VSync,
    #[serde(rename = "fifo relaxed")]
    AdaptiveVSync,
    #[serde(rename = "mailbox")]
    FastVSync,
    #[serde(rename = "immediate")]
    Off,
}

impl Presentation {
    pub const ALL: [Presentation; 5] =
        [Presentation::Auto, Presentation::VSync, Presentation::AdaptiveVSync, Presentation::FastVSync, Presentation::Off];

    pub fn name(self) -> &'static str {
        match self {
            Presentation::Auto => "Auto",
            Presentation::VSync => "V-Sync (FIFO)",
            Presentation::AdaptiveVSync => "Adaptive V-Sync (FIFO relaxed)",
            Presentation::FastVSync => "Fast V-Sync (Mailbox)",
            Presentation::Off => "Off, tears (Immediate)",
        }
    }

    /// the mode it asks the presenter for, None for Auto
    pub fn mode(self) -> Option<zakuro_gpu::PresentMode> {
        match self {
            Presentation::Auto => None,
            Presentation::VSync => Some(zakuro_gpu::PresentMode::Fifo),
            Presentation::AdaptiveVSync => Some(zakuro_gpu::PresentMode::FifoRelaxed),
            Presentation::FastVSync => Some(zakuro_gpu::PresentMode::Mailbox),
            Presentation::Off => Some(zakuro_gpu::PresentMode::Immediate),
        }
    }
}

/// the fewest frames a second a refresh lock runs: two console frames a
/// step, the most an update covers, a little under to take a 59.94 Hz
/// display's every 2nd refresh
const LOCK_SLOWEST_FPS: f64 = 29.9;

/// the most frames a second the game runs: an update never moves it by less than a 240th of a second, so more of them
/// than that ran the game too fast, half again as fast on a 360 Hz display
pub const FASTEST_FPS: f64 = 240.0;

/// a 240 Hz display may refresh, or be read, a little faster
const DISPLAY_SLACK: f64 = 1.02;

/// how often the game updates and shows a picture in High Refresh Mode by a
/// variable step, Kid Icarus's. A lock runs one game
/// frame every one, two or three refreshes of the display, which is smooth
/// on any display; a cap or Uncapped runs as often as it can up to the rate,
/// which is smooth only where the display follows the game (VRR).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FrameRate {
    #[default]
    #[serde(rename = "every refresh")]
    EveryRefresh,
    #[serde(rename = "every 2nd refresh")]
    Every2ndRefresh,
    #[serde(rename = "every 3rd refresh")]
    Every3rdRefresh,
    #[serde(rename = "90")]
    Cap90,
    #[serde(rename = "120")]
    Cap120,
    #[serde(rename = "165")]
    Cap165,
    #[serde(rename = "240")]
    Cap240,
    #[serde(rename = "uncapped")]
    Uncapped,
}

impl FrameRate {
    pub const ALL: [FrameRate; 8] = [
        FrameRate::EveryRefresh,
        FrameRate::Every2ndRefresh,
        FrameRate::Every3rdRefresh,
        FrameRate::Cap90,
        FrameRate::Cap120,
        FrameRate::Cap165,
        FrameRate::Cap240,
        FrameRate::Uncapped,
    ];

    /// its name, with what a lock comes to at the display's rate
    pub fn name(self, display_hz: f64) -> String {
        // a lock past 30 fps reads as the one that runs
        match self.refreshes_at(display_hz) {
            Some(1) => format!("Every refresh, {display_hz:.0} fps"),
            Some(2) => format!("Every 2nd refresh, {:.0} fps", display_hz / 2.0),
            Some(3) => format!("Every 3rd refresh, {:.0} fps", display_hz / 3.0),
            Some(n) => format!("Every {n}th refresh, {:.0} fps", display_hz / f64::from(n)),
            None => match self.cap() {
                Some(hz) => format!("Up to {hz} fps, needs VRR"),
                None => "Uncapped, needs VRR".to_owned(),
            },
        }
    }

    /// the refreshes each game frame is shown for, for a lock
    pub fn refreshes(self) -> Option<u32> {
        match self {
            FrameRate::EveryRefresh => Some(1),
            FrameRate::Every2ndRefresh => Some(2),
            FrameRate::Every3rdRefresh => Some(3),
            _ => None,
        }
    }

    /// the refreshes a lock shows each game frame for on a display of this
    /// rate: the fewest it runs is 30 fps, the longest step the game takes
    /// (two console frames), so a lock past it (every 3rd refresh at 60 Hz,
    /// 20 fps) shows a frame each refresh it can instead of slowing the game,
    /// and the most is FASTEST_FPS, so every refresh at 360 Hz is every 2nd
    pub fn refreshes_at(self, display_hz: f64) -> Option<u32> {
        self.refreshes().map(|n| {
            let most = (display_hz / LOCK_SLOWEST_FPS).floor().max(1.0) as u32;
            let fewest = (display_hz / (FASTEST_FPS * DISPLAY_SLACK)).ceil().max(1.0) as u32;
            n.min(most).max(fewest)
        })
    }

    /// whether to offer it on a display of this rate: a cap or Uncapped
    /// always, a lock if it keeps to 30 to 240 fps and Every refresh, the
    /// fastest the display allows, isn't already the same
    pub fn fits(self, display_hz: f64) -> bool {
        let runs = self.refreshes_at(display_hz);
        match self {
            FrameRate::EveryRefresh => true,
            _ => self.refreshes().is_none_or(|n| runs == Some(n) && FrameRate::EveryRefresh.refreshes_at(display_hz) != runs),
        }
    }

    /// the most frames a second, for a cap
    pub fn cap(self) -> Option<u32> {
        match self {
            FrameRate::Cap90 => Some(90),
            FrameRate::Cap120 => Some(120),
            FrameRate::Cap165 => Some(165),
            FrameRate::Cap240 => Some(240),
            _ => None,
        }
    }

    /// the present mode it wants under Auto: a lock waits for the display's
    /// refreshes (FIFO), Uncapped must not, a cap waits too so VRR follows it
    pub fn present_mode(self) -> zakuro_gpu::PresentMode {
        match self {
            FrameRate::Uncapped => zakuro_gpu::PresentMode::Mailbox,
            _ => zakuro_gpu::PresentMode::Fifo,
        }
    }
}

/// the most pictures a second High Refresh Mode shows, or Off to follow the
/// display's refresh rate. it never goes below 60, so the mode can't show
/// fewer pictures than the 60 FPS patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HighRefreshCap {
    #[default]
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "90")]
    Hz90,
    #[serde(rename = "120")]
    Hz120,
    #[serde(rename = "144")]
    Hz144,
    #[serde(rename = "165")]
    Hz165,
    #[serde(rename = "240")]
    Hz240,
}

impl HighRefreshCap {
    #[cfg(test)]
    pub const ALL: [HighRefreshCap; 6] =
        [HighRefreshCap::Off, HighRefreshCap::Hz90, HighRefreshCap::Hz120, HighRefreshCap::Hz144, HighRefreshCap::Hz165, HighRefreshCap::Hz240];

    pub fn name(self) -> &'static str {
        match self {
            HighRefreshCap::Off => "Off, match the display",
            HighRefreshCap::Hz90 => "90 Hz",
            HighRefreshCap::Hz120 => "120 Hz",
            HighRefreshCap::Hz144 => "144 Hz",
            HighRefreshCap::Hz165 => "165 Hz",
            HighRefreshCap::Hz240 => "240 Hz",
        }
    }

    /// the pictures a second it caps the mode at, none when it follows the
    /// display.
    pub fn hz(self) -> Option<u32> {
        match self {
            HighRefreshCap::Off => None,
            HighRefreshCap::Hz90 => Some(90),
            HighRefreshCap::Hz120 => Some(120),
            HighRefreshCap::Hz144 => Some(144),
            HighRefreshCap::Hz165 => Some(165),
            HighRefreshCap::Hz240 => Some(240),
        }
    }

    /// the longest gap between two pictures, the cap's or the display's,
    /// whichever is slower: a cap never raises the rate past the display's.
    pub fn step(self, display: std::time::Duration) -> std::time::Duration {
        match self.hz() {
            Some(hz) => display.max(std::time::Duration::from_secs_f64(1.0 / f64::from(hz))),
            None => display,
        }
    }
}

/// how the screens are arranged in the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Screens {
    Stacked,
    SideBySide,
    #[default]
    TopOnly,
    BottomOnly,
    LargeTop,
    /// the top screen in the window and the bottom one on a second display the compositor leases, a dual-screen
    /// handheld's lower panel in gamescope, top over bottom in the window while there's none
    SecondDisplay,
}

impl Screens {
    // the second display is only built in on ARM Linux, see zakuro-gpu's build.rs
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    pub const ALL: [Screens; 6] = [Screens::Stacked, Screens::SideBySide, Screens::LargeTop, Screens::TopOnly, Screens::BottomOnly, Screens::SecondDisplay];
    #[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
    pub const ALL: [Screens; 5] = [Screens::Stacked, Screens::SideBySide, Screens::LargeTop, Screens::TopOnly, Screens::BottomOnly];

    pub fn name(self) -> &'static str {
        match self {
            Screens::Stacked => "Top over bottom",
            Screens::SideBySide => "Screens side by side",
            Screens::TopOnly => "Top screen only",
            Screens::BottomOnly => "Bottom screen only",
            Screens::LargeTop => "Big top screen, small bottom one",
            Screens::SecondDisplay => "Bottom screen on the second display",
        }
    }

    pub fn screens(self) -> ScreenLayout {
        match self {
            Screens::Stacked => ScreenLayout::Stacked,
            Screens::SideBySide => ScreenLayout::SideBySide,
            Screens::TopOnly => ScreenLayout::TopOnly,
            Screens::BottomOnly => ScreenLayout::BottomOnly,
            Screens::LargeTop => ScreenLayout::LargeTop,
            // the window's arrangement while the second display isn't there, the presenter shows the top screen alone
            // while it is
            Screens::SecondDisplay => ScreenLayout::Stacked,
        }
    }

    /// does the bottom screen go on the second display
    pub fn second_display(self) -> bool {
        self == Screens::SecondDisplay
    }

    /// the one after it, going round
    pub fn next(self) -> Screens {
        let at = Screens::ALL.iter().position(|&layout| layout == self).unwrap_or(0);
        Screens::ALL[(at + 1) % Screens::ALL.len()]
    }

    /// w/ one screen showing, the other one alone, otherwise the same
    pub fn other_screen(self) -> Screens {
        match self {
            Screens::TopOnly => Screens::BottomOnly,
            Screens::BottomOnly => Screens::TopOnly,
            both => both,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    #[default]
    North,
    East,
    South,
    West,
}

impl Orientation {
    pub const ALL: [Orientation; 4] = [Orientation::North, Orientation::East, Orientation::South, Orientation::West];

    pub fn name(self) -> &'static str {
        match self {
            Orientation::North => "0 degree",
            Orientation::East => "90 degree",
            Orientation::South => "180 degree",
            Orientation::West => "270 degree",
        }
    }

    pub fn screen_orientation(self) -> ScreenOrientation {
        match self {
            Orientation::North => ScreenOrientation::North,
            Orientation::East => ScreenOrientation::East,
            Orientation::South => ScreenOrientation::South,
            Orientation::West => ScreenOrientation::West,
        }
    }
}

/// how the screens' pixels look scaled up to the window
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Filter {
    #[default]
    Smooth,
    Sharp,
    Pixels,
}

impl Filter {
    pub const ALL: [Filter; 3] = [Filter::Smooth, Filter::Sharp, Filter::Pixels];

    pub fn name(self) -> &'static str {
        match self {
            Filter::Smooth => "Smooth",
            Filter::Sharp => "Sharp",
            Filter::Pixels => "Pixels",
        }
    }

    pub fn screens(self) -> zakuro_gpu::ScreenFilter {
        match self {
            Filter::Smooth => zakuro_gpu::ScreenFilter::Smooth,
            Filter::Sharp => zakuro_gpu::ScreenFilter::Sharp,
            Filter::Pixels => zakuro_gpu::ScreenFilter::Pixels,
        }
    }
}

/// how fast game card and SD reads finish
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadSpeed {
    #[default]
    Console,
    Fast,
    Instant,
}

impl ReadSpeed {
    pub const ALL: [ReadSpeed; 3] = [ReadSpeed::Console, ReadSpeed::Fast, ReadSpeed::Instant];

    pub fn name(self) -> &'static str {
        match self {
            ReadSpeed::Console => "Console",
            ReadSpeed::Fast => "Fast",
            ReadSpeed::Instant => "Instant",
        }
    }

    pub fn read_speed(self) -> zakuro_core::ReadSpeed {
        match self {
            ReadSpeed::Console => zakuro_core::ReadSpeed::Console,
            ReadSpeed::Fast => zakuro_core::ReadSpeed::Fast,
            ReadSpeed::Instant => zakuro_core::ReadSpeed::Instant,
        }
    }
}

/// the top screen's shape
/// a game draws into 400x240 whatever this is,
/// so anything but the console's own only looks right w/ a widescreen code on,
/// which makes the game draw a wider scene into those pixels
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopShape {
    Console,
    FourThree,
    Wide16x9,
    Wide21x9,
    /// as wide as the window leaves it, see App::top_size.
    #[default]
    Fit,
}

impl TopShape {
    pub const ALL: [TopShape; 5] = [TopShape::Console, TopShape::FourThree, TopShape::Wide16x9, TopShape::Wide21x9, TopShape::Fit];

    pub fn name(self) -> &'static str {
        match self {
            TopShape::Console => "The console's, 5:3",
            TopShape::FourThree => "4:3",
            TopShape::Wide16x9 => "16:9",
            TopShape::Wide21x9 => "21:9",
            TopShape::Fit => "Fit the window",
        }
    }

    pub fn size(self) -> zakuro_gpu::TopSize {
        use zakuro_gpu::TopSize;
        match self {
            TopShape::Console | TopShape::Fit => TopSize::NATIVE,
            TopShape::FourThree => TopSize::FOUR_THREE,
            TopShape::Wide16x9 => (240.0 * 16.0 / 9.0).into(),
            TopShape::Wide21x9 => 560.0.into(),
        }
    }
}

/// how the top screen's 3D shows, for games that draw it
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stereo3d {
    /// games draw flat, like w/ the console's 3D slider down
    #[default]
    Off,
    Anaglyph,
    SideBySide,
    HalfSideBySide,
    Interlaced,
    TopAndBottom,
    HalfTopAndBottom,
}

impl Stereo3d {
    pub const ALL: [Stereo3d; 7] = [
        Stereo3d::Off,
        Stereo3d::Anaglyph,
        Stereo3d::SideBySide,
        Stereo3d::HalfSideBySide,
        Stereo3d::TopAndBottom,
        Stereo3d::HalfTopAndBottom,
        Stereo3d::Interlaced,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Stereo3d::Off => "Off",
            Stereo3d::Anaglyph => "Red and cyan glasses",
            Stereo3d::SideBySide => "Side by side",
            Stereo3d::HalfSideBySide => "Side by side, half width",
            Stereo3d::TopAndBottom => "Top and bottom",
            Stereo3d::HalfTopAndBottom => "Top and bottom, half height",
            Stereo3d::Interlaced => "Alternate rows",
        }
    }

    pub fn mode(self) -> zakuro_gpu::StereoMode {
        match self {
            Stereo3d::Off => zakuro_gpu::StereoMode::Off,
            Stereo3d::Anaglyph => zakuro_gpu::StereoMode::Anaglyph,
            Stereo3d::SideBySide => zakuro_gpu::StereoMode::SideBySide,
            Stereo3d::HalfSideBySide => zakuro_gpu::StereoMode::HalfSideBySide,
            Stereo3d::Interlaced => zakuro_gpu::StereoMode::Interlaced,
            Stereo3d::TopAndBottom => zakuro_gpu::StereoMode::TopAndBottom,
            Stereo3d::HalfTopAndBottom => zakuro_gpu::StereoMode::HalfTopAndBottom,
        }
    }
}

/// the console's system language, a title reads it from cfg:u and picks its localized text and files by it,
/// the codes the console numbers them by
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Japanese,
    #[default]
    English,
    French,
    German,
    Italian,
    Spanish,
    ChineseSimplified,
    Korean,
    Dutch,
    Portuguese,
    Russian,
    ChineseTraditional,
}

impl Language {
    pub const ALL: [Language; 12] = [
        Language::Japanese,
        Language::English,
        Language::French,
        Language::German,
        Language::Italian,
        Language::Spanish,
        Language::ChineseSimplified,
        Language::Korean,
        Language::Dutch,
        Language::Portuguese,
        Language::Russian,
        Language::ChineseTraditional,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Language::Japanese => "Japanese",
            Language::English => "English",
            Language::French => "French",
            Language::German => "German",
            Language::Italian => "Italian",
            Language::Spanish => "Spanish",
            Language::ChineseSimplified => "Chinese (Simplified)",
            Language::Korean => "Korean",
            Language::Dutch => "Dutch",
            Language::Portuguese => "Portuguese",
            Language::Russian => "Russian",
            Language::ChineseTraditional => "Chinese (Traditional)",
        }
    }

    /// the number the console's blocks give the language
    pub fn code(self) -> u8 {
        match self {
            Language::Japanese => 0,
            Language::English => 1,
            Language::French => 2,
            Language::German => 3,
            Language::Italian => 4,
            Language::Spanish => 5,
            Language::ChineseSimplified => 6,
            Language::Korean => 7,
            Language::Dutch => 8,
            Language::Portuguese => 9,
            Language::Russian => 10,
            Language::ChineseTraditional => 11,
        }
    }

    /// the languages a Kid Icarus: Uprising dump has text for, the first its
    /// own; every language for another title, or w/o a known dump
    pub fn of_title(program_id: Option<u64>) -> &'static [Language] {
        use zakuro_core::aim_mouse::{EUR_PROGRAM_ID, JPN_PROGRAM_ID, PROGRAM_ID, UNDUB_PROGRAM_ID};
        match program_id {
            // each list is the language folders at the root of the dump's
            // RomFS. USA (CTR-P-AKDE) and the Undub: us, us_fr and us_es
            Some(PROGRAM_ID | UNDUB_PROGRAM_ID) => &[Language::English, Language::French, Language::Spanish],
            // Europe (CTR-P-AKDP): eu, eu_fr, eu_de, eu_it and eu_es
            Some(EUR_PROGRAM_ID) => &[Language::English, Language::French, Language::German, Language::Italian, Language::Spanish],
            // Japan (CTR-P-AKDJ, 0004000000030000): jp only
            Some(JPN_PROGRAM_ID) => &[Language::Japanese],
            _ => &Language::ALL,
        }
    }

    /// the language the title plays in: this one when it has text for it or
    /// it's one of those imported for it (`language_pack::installed`), else
    /// its own (English, or Japanese for the Japanese game)
    pub fn for_title(self, program_id: Option<u64>, imported: &[Language]) -> Language {
        let has = Self::of_title(program_id);
        if has.contains(&self) || imported.contains(&self) { self } else { has[0] }
    }
}

/// what the console's cameras see
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CameraSource {
    /// the computer's camera, on only while a game takes pictures
    #[default]
    Webcam,
    /// a picture from a file, like a QR code's
    Picture,
    /// nothing, black
    Nothing,
}

impl CameraSource {
    pub const ALL: [CameraSource; 3] = [CameraSource::Webcam, CameraSource::Picture, CameraSource::Nothing];

    pub fn name(self) -> &'static str {
        match self {
            CameraSource::Webcam => "The computer's camera",
            CameraSource::Picture => "A picture",
            CameraSource::Nothing => "Nothing",
        }
    }
}

/// what the console's microphone hears
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MicrophoneSource {
    /// the computer's mic, only open while a game listens
    Computer,
    /// nothing except the blowing key
    /// the default, since some games listen all the time (Super Mario 3D Land from its start) and the computer's
    /// mic would stay open w/ them
    #[default]
    Nothing,
}

impl MicrophoneSource {
    pub const ALL: [MicrophoneSource; 2] = [MicrophoneSource::Computer, MicrophoneSource::Nothing];

    pub fn name(self) -> &'static str {
        match self {
            MicrophoneSource::Computer => "The computer's microphone",
            MicrophoneSource::Nothing => "Nothing",
        }
    }
}

/// the keys the console's buttons, circle pad and C stick are on
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    pub a: KeyCode,
    pub b: KeyCode,
    pub x: KeyCode,
    pub y: KeyCode,
    pub l: KeyCode,
    pub r: KeyCode,
    pub start: KeyCode,
    pub select: KeyCode,
    pub up: KeyCode,
    pub down: KeyCode,
    pub left: KeyCode,
    pub right: KeyCode,
    pub circle_up: KeyCode,
    pub circle_down: KeyCode,
    pub circle_left: KeyCode,
    pub circle_right: KeyCode,
    pub zl: KeyCode,
    pub zr: KeyCode,
    pub c_up: KeyCode,
    pub c_down: KeyCode,
    pub c_left: KeyCode,
    pub c_right: KeyCode,
    /// uses the current power in a battle, as touching its box does.
    pub power: KeyCode,
    pub vehicle_ability: KeyCode,
    pub vehicle_exit: KeyCode,
}

impl Default for Keys {
    fn default() -> Self {
        Keys {
            a: KeyCode::KeyX,
            b: KeyCode::KeyZ,
            x: KeyCode::KeyS,
            y: KeyCode::KeyA,
            l: KeyCode::KeyQ,
            r: KeyCode::KeyW,
            start: KeyCode::Enter,
            select: KeyCode::Backspace,
            up: KeyCode::ArrowUp,
            down: KeyCode::ArrowDown,
            left: KeyCode::ArrowLeft,
            right: KeyCode::ArrowRight,
            circle_up: KeyCode::KeyI,
            circle_down: KeyCode::KeyK,
            circle_left: KeyCode::KeyJ,
            circle_right: KeyCode::KeyL,
            zl: KeyCode::Digit3,
            zr: KeyCode::Digit2,
            c_up: KeyCode::KeyT,
            c_down: KeyCode::KeyG,
            c_left: KeyCode::KeyF,
            c_right: KeyCode::KeyH,
            power: KeyCode::Digit1,
            vehicle_ability: KeyCode::Digit4,
            vehicle_exit: KeyCode::Digit5,
        }
    }
}

impl Keys {
    /// is a console button on key
    pub fn binds(&self, key: KeyCode) -> bool {
        self.clone().all_mut().into_iter().any(|(_, bound)| *bound == key)
    }

    /// every binding with the name it goes by, to show and change them.
    pub fn all_mut(&mut self) -> [(&'static str, &mut KeyCode); 25] {
        [
            ("A", &mut self.a),
            ("B", &mut self.b),
            ("X", &mut self.x),
            ("Y", &mut self.y),
            ("L", &mut self.l),
            ("R", &mut self.r),
            ("Start", &mut self.start),
            ("Select", &mut self.select),
            ("D-pad up", &mut self.up),
            ("D-pad down", &mut self.down),
            ("D-pad left", &mut self.left),
            ("D-pad right", &mut self.right),
            ("Circle pad up", &mut self.circle_up),
            ("Circle pad down", &mut self.circle_down),
            ("Circle pad left", &mut self.circle_left),
            ("Circle pad right", &mut self.circle_right),
            ("ZL", &mut self.zl),
            ("ZR", &mut self.zr),
            ("C-stick up", &mut self.c_up),
            ("C-stick down", &mut self.c_down),
            ("C-stick left", &mut self.c_left),
            ("C-stick right", &mut self.c_right),
            ("Use power", &mut self.power),
            ("Vehicle ability", &mut self.vehicle_ability),
            ("Exit vehicle", &mut self.vehicle_exit),
        ]
    }
}

/// the controller buttons the console's buttons are on, the face buttons where the 3DS has them instead of by their letters
/// the circle pad is the left stick and the C stick the right one
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PadButtons {
    pub a: Button,
    pub b: Button,
    pub x: Button,
    pub y: Button,
    pub l: Button,
    pub r: Button,
    pub start: Button,
    pub select: Button,
    pub up: Button,
    pub down: Button,
    pub left: Button,
    pub right: Button,
    pub zl: Button,
    pub zr: Button,
    pub vehicle_ability: Button,
    pub vehicle_exit: Button,
}

impl Default for PadButtons {
    fn default() -> Self {
        PadButtons {
            a: Button::East,
            b: Button::South,
            x: Button::North,
            y: Button::West,
            l: Button::LeftTrigger,
            r: Button::RightTrigger,
            start: Button::Start,
            select: Button::Select,
            up: Button::DPadUp,
            down: Button::DPadDown,
            left: Button::DPadLeft,
            right: Button::DPadRight,
            zl: Button::LeftTrigger2,
            zr: Button::RightTrigger2,
            vehicle_ability: Button::LeftThumb,
            vehicle_exit: Button::RightThumb,
        }
    }
}

impl PadButtons {
    /// every binding with the name it goes by, to show and change them.
    pub fn all_mut(&mut self) -> [(&'static str, &mut Button); 16] {
        [
            ("A", &mut self.a),
            ("B", &mut self.b),
            ("X", &mut self.x),
            ("Y", &mut self.y),
            ("L", &mut self.l),
            ("R", &mut self.r),
            ("Start", &mut self.start),
            ("Select", &mut self.select),
            ("D-pad up", &mut self.up),
            ("D-pad down", &mut self.down),
            ("D-pad left", &mut self.left),
            ("D-pad right", &mut self.right),
            ("ZL", &mut self.zl),
            ("ZR", &mut self.zr),
            ("Vehicle ability", &mut self.vehicle_ability),
            ("Exit vehicle", &mut self.vehicle_exit),
        ]
    }

    /// each of the console's buttons and the controller button it's on
    pub fn map(&self) -> [(PadState, Button); 14] {
        [
            (PadState::A, self.a),
            (PadState::B, self.b),
            (PadState::X, self.x),
            (PadState::Y, self.y),
            (PadState::L, self.l),
            (PadState::R, self.r),
            (PadState::START, self.start),
            (PadState::SELECT, self.select),
            (PadState::UP, self.up),
            (PadState::DOWN, self.down),
            (PadState::LEFT, self.left),
            (PadState::RIGHT, self.right),
            (PadState::ZL, self.zl),
            (PadState::ZR, self.zr),
        ]
    }
}

/// what a game has of its own over the general settings, each one left out follows them
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameSettings {
    pub hardware_rasterizer: Option<bool>,
    pub resolution: Option<u32>,
    pub texture_packs: Option<bool>,
    pub frame_interpolation: Option<bool>,
    pub scale: Option<u32>,
    #[serde(deserialize_with = "or_default")]
    pub layout: Option<Screens>,
    #[serde(deserialize_with = "or_default")]
    pub orientation: Option<Orientation>,
    #[serde(deserialize_with = "or_default")]
    pub filter: Option<Filter>,
    pub integer_scale: Option<bool>,
    #[serde(deserialize_with = "or_default")]
    pub top_shape: Option<TopShape>,
    #[serde(deserialize_with = "or_default")]
    pub stereo: Option<Stereo3d>,
    pub depth_3d: Option<u32>,
    #[serde(deserialize_with = "or_default")]
    pub language: Option<Language>,
    #[serde(deserialize_with = "or_default")]
    pub read_speed: Option<ReadSpeed>,
    pub recompiled: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// the folder the library lists games from
    pub games: Option<PathBuf>,
    /// the player's Kid Icarus dump, which UprisingHack boots on launch
    pub dump: Option<PathBuf>,
    /// automatically recompile the remembered dump on startup when its build needs updating
    pub recompile_on_startup: bool,
    /// the console's system language, titles pick their localized text and files by it
    #[serde(deserialize_with = "or_default")]
    pub language: Language,
    /// how fast game card and SD reads finish
    #[serde(deserialize_with = "or_default")]
    pub read_speed: ReadSpeed,
    #[serde(deserialize_with = "or_default")]
    pub renderer: Renderer,
    /// draw the 3D on the GPU instead of in software
    pub hardware_rasterizer: bool,
    /// how many times the console's res the GPU draws the 3D at
    pub resolution: u32,
    /// draw the texture packs put in games' mods folders
    pub texture_packs: bool,
    /// the Graphics Pack picked, downloaded or still to be
    #[serde(deserialize_with = "or_default")]
    pub graphics: crate::graphics_pack::Graphics,
    /// ask at launch whether there's a newer one
    pub graphics_updates: bool,
    /// the Setup Screen has asked which languages to play with
    pub languages_chosen: bool,
    /// and offered the Graphics Pack
    pub graphics_offered: bool,
    /// a new picture on every refresh of the display, drawn in between the
    /// last two the game made. hidden and always off for now: it slows the
    /// emulation down, so a saved value is neither read nor written.
    #[serde(skip)]
    pub high_refresh_mode: bool,
    /// the most pictures a second High Refresh Mode shows.
    #[serde(deserialize_with = "or_default")]
    pub high_refresh_cap: HighRefreshCap,
    /// how often the game updates under the variable step (research)
    #[serde(deserialize_with = "or_default")]
    pub frame_rate: FrameRate,
    /// V-Sync or not
    #[serde(deserialize_with = "or_default")]
    pub presentation: Presentation,
    /// run a game's recompiled code when it has some, rather than
    /// interpreting everything.
    pub recompiled: bool,
    /// window size, times the console's
    pub scale: u32,
    #[serde(deserialize_with = "or_default")]
    pub layout: Screens,
    /// Kid Icarus as the console shows it, its menus, pause menu, Fiend's
    /// Cauldron, hearts and narration left on the bottom screen rather than
    /// moved onto the top one; the top screen as wide as ever.
    pub dual_screen: bool,
    #[serde(deserialize_with = "or_default")]
    pub orientation: Orientation,
    /// how the screens' pixels look scaled up
    #[serde(deserialize_with = "or_default")]
    pub filter: Filter,
    /// only scale the screens by whole numbers, leaving a border
    pub integer_scale: bool,
    /// how wide the top screen shows
    #[serde(deserialize_with = "or_default")]
    pub top_shape: TopShape,
    /// how the 3D shows, Stereo 3D (ADR 0020). off, Kid Icarus builds only
    /// the left eye (Single View).
    #[serde(deserialize_with = "or_default")]
    pub stereo: Stereo3d,
    /// how deep games draw the 3D, the console's slider, 0 to 100. 0 draws
    /// flat, as off does.
    pub depth_3d: u32,
    /// each eye gets the other's picture.
    pub swap_eyes: bool,
    /// 0 to 1
    pub volume: f32,
    pub mute: bool,
    /// optional local voice overlay ("original" or installed voice pack name)
    #[serde(default)]
    pub voice_pack: crate::voice_pack::VoiceSelection,
    /// standalone release discovery channel
    #[serde(default, deserialize_with = "or_default")]
    pub update_channel: crate::updater::UpdateChannel,
    pub show_fps: bool,
    /// the Debug window on F7 (warp, invincibility, hearts), for testing
    pub developer_tools: bool,
    /// Use the native renderer where available (ADR 0023).
    pub native_preview: bool,
    /// anisotropic filtering level for the native renderer (1 = Native, 2, 4, 8, 16)
    #[serde(default = "default_native_anisotropy")]
    pub native_anisotropy: u8,
    /// extra mipmap LOD bias for 3D textures in the native renderer (-3.0..=2.0, negative = sharper)
    #[serde(default)]
    pub native_lod_bias: f32,
    /// samples of each pixel the native renderer smooths outlines with (1 = off, 2, 4, 8)
    #[serde(default = "default_native_antialiasing")]
    pub native_antialiasing: u32,
    /// screen-space ambient occlusion strength for the native renderer (0.0 = off, up to 2.0)
    #[serde(default = "default_native_ao")]
    pub native_ao: f32,
    /// directional shadow map resolution for the native renderer (0 = off, 1 = ray-traced, 1024, 2048, 4096, 8192)
    #[serde(default = "default_native_shadows")]
    pub native_shadows: u32,
    /// hardware ray-traced reflection strength for the native renderer (0.0 = off, up to 1.0)
    #[serde(default)]
    pub native_rt_reflections: f32,
    /// camera-velocity screen-space motion blur in the native renderer
    #[serde(default)]
    pub native_motion_blur: bool,
    /// how much smaller the native renderer draws battles for FSR to make them as large as the picture
    #[serde(default, with = "upscaling_name")]
    pub native_upscaling: kiu_renderer::Upscaling,
    /// radial chromatic aberration in the native renderer
    #[serde(default)]
    pub native_chromatic_aberration: bool,
    /// animated film grain in the native renderer
    #[serde(default)]
    pub native_film_grain: bool,
    /// FP16 HDR rendering in the native renderer and Vulkan HDR swapchain output
    #[serde(default)]
    pub native_hdr: bool,
    /// HDR display peak luminance in nits (250..=4000)
    #[serde(default = "default_native_hdr_peak")]
    pub native_hdr_peak_nits: f32,
    /// HDR SDR-reference paper white in nits (80..=600)
    #[serde(default = "default_native_hdr_paper_white")]
    pub native_hdr_paper_white_nits: f32,
    /// HDR UI/HUD brightness in nits (80..=600)
    #[serde(default = "default_native_hdr_ui")]
    pub native_hdr_ui_nits: f32,
    /// HDR highlight expansion strength for bright 3D world pixels (0.0..=1.0)
    #[serde(default = "default_native_hdr_boost")]
    pub native_hdr_boost: f32,
    /// the emulator draws nothing where the native renderer can
    #[serde(default = "yes")]
    pub native_only: bool,
    /// the console window beside the game, where the log scrolls (Windows)
    #[serde(default = "yes")]
    pub show_log: bool,
    /// a picture behind the library
    pub background: Option<PathBuf>,
    /// how much of it shows, 0 to 1
    pub background_opacity: f32,
    pub keys: Keys,
    pub pad: PadButtons,
    /// the enhancements turned on, by name, for each game by its title id
    pub enhancements: std::collections::BTreeMap<String, Vec<String>>,
    /// what each game has of its own, by its title id
    pub per_game: std::collections::BTreeMap<String, GameSettings>,
    /// what the console's cameras see, and the picture when it's one
    #[serde(deserialize_with = "or_default")]
    pub camera: CameraSource,
    pub camera_picture: Option<PathBuf>,
    /// what the console's mic hears
    #[serde(deserialize_with = "or_default")]
    pub microphone: MicrophoneSource,
    /// the name the player goes by in rooms, the console's own too
    pub nickname: String,
    /// the number that tells this console apart over local wireless, made once
    pub console_id: u64,
    /// the room last joined, and the one opened, its name and port
    pub room_address: String,
    pub room_name: String,
    pub room_port: u16,
    /// Kid Icarus: Uprising's PC Preferences, shown in its own Options.
    pub pc: crate::preferences::PcPreferences,
    /// the UprisingHack Window's sections folded shut, as device/section.
    pub folded_sections: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            games: None,
            dump: None,
            recompile_on_startup: true,
            language: Language::English,
            read_speed: ReadSpeed::Console,
            renderer: Renderer::Vulkan,
            hardware_rasterizer: true,
            resolution: 3,
            texture_packs: true,
            graphics: crate::graphics_pack::Graphics::Original,
            graphics_updates: true,
            languages_chosen: false,
            graphics_offered: false,
            high_refresh_mode: false,
            high_refresh_cap: HighRefreshCap::Off,
            frame_rate: FrameRate::EveryRefresh,
            presentation: Presentation::Auto,
            recompiled: true,
            scale: 2,
            layout: Screens::TopOnly,
            dual_screen: false,
            orientation: Orientation::North,
            filter: Filter::Smooth,
            integer_scale: false,
            top_shape: TopShape::Fit,
            stereo: Stereo3d::Off,
            depth_3d: 50,
            swap_eyes: false,
            volume: 1.0,
            mute: false,
            voice_pack: crate::voice_pack::VoiceSelection::Original,
            update_channel: crate::updater::UpdateChannel::Stable,
            show_fps: false,
            developer_tools: false,
            native_preview: false,
            native_anisotropy: default_native_anisotropy(),
            native_lod_bias: 0.0,
            native_antialiasing: default_native_antialiasing(),
            native_ao: default_native_ao(),
            native_shadows: default_native_shadows(),
            native_rt_reflections: 0.0,
            native_motion_blur: false,
            native_upscaling: kiu_renderer::Upscaling::Off,
            native_chromatic_aberration: false,
            native_film_grain: false,
            native_hdr: false,
            native_hdr_peak_nits: default_native_hdr_peak(),
            native_hdr_paper_white_nits: default_native_hdr_paper_white(),
            native_hdr_ui_nits: default_native_hdr_ui(),
            native_hdr_boost: default_native_hdr_boost(),
            native_only: true,
            show_log: true,
            background: None,
            background_opacity: 0.35,
            keys: Keys::default(),
            pad: PadButtons::default(),
            enhancements: std::collections::BTreeMap::new(),
            per_game: std::collections::BTreeMap::new(),
            camera: CameraSource::Webcam,
            camera_picture: None,
            microphone: MicrophoneSource::Nothing,
            nickname: String::new(),
            console_id: 0,
            room_address: String::new(),
            room_name: String::new(),
            room_port: zakuro_core::room::DEFAULT_PORT,
            pc: crate::preferences::PcPreferences::default(),
            folded_sections: Vec::new(),
        }
    }
}

/// upscaling is saved by name, and a name that this build doesn't know is off
mod upscaling_name {
    use kiu_renderer::Upscaling;
    use serde::{Deserialize as _, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(mode: &Upscaling, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(mode.name())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Upscaling, D::Error> {
        let value = toml::Value::deserialize(deserializer)?;
        Ok(value.as_str().and_then(Upscaling::named).unwrap_or_default())
    }
}

/// a setting's value, or its default when the file holds one this build doesn't know (a newer Zakuro's say),
/// so one value doesn't lose all the others
fn or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    let value = toml::Value::deserialize(deserializer)?;
    Ok(T::deserialize(value).unwrap_or_default())
}

// Group [general controls before] { overridable field => editor, ... } [general controls after].
// Order within each group is shared by the window and the per-game editor.
macro_rules! host_fields {
    ($consume:ident) => { $consume! {
        Graphics [renderer] {
            hardware_rasterizer => rasterizer,
            texture_packs => texture_packs,
        } []
        Display [] {
            resolution => resolution,
        } [presentation, frame_rate]
        Screens [dual_screen] {
            scale => window_scale,
            layout => screens,
            orientation => rotation,
            filter => filter,
            integer_scale => integer_scale,
            top_shape => top_shape,
        } []
        Stereo [] {
            stereo => stereo_3d,
            depth_3d => depth_3d,
        } [swap_eyes]
        Startup [] {} [recompile_on_startup]
        Emulation [] { read_speed => read_speed, } [camera]
        Languages [] { language => language, } []
        Input [microphone] { recompiled => code, } []
        Sound [] {} [volume, mute]
        Interface [] {} [show_fps, developer_tools, show_log]
        Updates [] {} [update_channel]
    }};
}
pub(crate) use host_fields;

impl GameSettings {
    /// the settings w/ these over them
    fn over(&self, settings: &mut Settings) {
        // Legacy frame_interpolation remains readable but has no active editor.
        macro_rules! apply {
            ($($group:ident $before:tt { $($field:ident => $editor:ident,)* } $after:tt)*) => {
                $($(if let Some(value) = self.$field { settings.$field = value; })*)*
            };
        }
        host_fields!(apply);
    }
}

/// what a game goes by in the settings file, its title id
pub fn game_key(program_id: u64) -> String {
    format!("{program_id:016X}")
}

impl Settings {
    pub(crate) fn set_dual_screen(&mut self, on: bool) {
        self.dual_screen = on;
        self.layout = match (on, self.layout) {
            (true, Screens::TopOnly | Screens::BottomOnly) => Screens::Stacked,
            (false, _) => Screens::TopOnly,
            (true, both) => both,
        };
    }

    /// the settings a game plays w/, or the general ones w/o a game
    pub fn for_game(&self, program_id: Option<u64>) -> Settings {
        let mut settings = self.clone();
        if let Some(own) = program_id.and_then(|id| self.per_game.get(&game_key(id))) {
            own.over(&mut settings);
        }
        settings
    }

    /// does a game have anything of its own
    pub fn has_own(&self, program_id: u64) -> bool {
        self.per_game.contains_key(&game_key(program_id))
    }

    /// where the console's 3D slider is, down while the 3D is off, so games don't draw a picture nobody sees
    pub fn slider_3d(&self) -> f32 {
        if self.stereo == Stereo3d::Off {
            0.0
        } else {
            self.depth_3d.min(100) as f32 / 100.0
        }
    }

    /// the 3D the presenter shows
    pub fn stereo(&self) -> zakuro_gpu::Stereo {
        zakuro_gpu::Stereo { mode: self.stereo.mode(), swap: self.swap_eyes }
    }

    /// the saved settings, or the defaults when there are none
    pub fn load() -> Settings {
        let Some(path) = path() else { return Settings::default() };
        match std::fs::read_to_string(&path) {
            Ok(text) => Settings::parse(&text).unwrap_or_else(|error| {
                // kept aside, the next save would write over it
                let aside = path.with_extension("toml.bad");
                let _ = std::fs::copy(&path, &aside);
                log::warn!("could not read {}, {error}, using the defaults, it is kept as {}", path.display(), aside.display());
                Settings::default()
            }),
            Err(_) => Settings::default(),
        }
    }

    /// settings from a file's text. a file from before the PC Preferences
    /// gets its changed console keys as Action Bindings where they have one
    /// meaning, and the rest listed for the player to review.
    pub fn parse(text: &str) -> Result<Settings, toml::de::Error> {
        let mut settings: Settings = toml::from_str(text)?;
        crate::settings_registry::validate(&mut settings.pc.presentation);
        let older = text.parse::<toml::Table>().is_ok_and(|table| !table.contains_key("pc"));
        if older {
            settings.pc.bindings = crate::bindings::migrate(&settings.keys, &settings.pad);
            settings.pc.review = crate::bindings::unmigrated(&settings.keys, &settings.pad).into_iter().map(str::to_owned).collect();
        }
        Ok(settings)
    }

    /// writes the settings, through a file beside them renamed over them,
    /// so a failed write leaves the last ones whole.
    pub fn save(&self) -> Result<(), String> {
        let path = path().ok_or("there is no place for settings on this system")?;
        self.save_to(&path).map_err(|error| {
            log::warn!("could not save the settings to {}, {error}", path.display());
            error
        })
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string_pretty(self).map_err(|error| error.to_string())?;
        write(path, &text).map_err(|error| format!("{} ({error})", path.display()))
    }
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let fresh = path.with_extension("toml.new");
    std::fs::write(&fresh, text)?;
    std::fs::rename(&fresh, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&fresh);
    })
}

/// the program's settings file: beside it when portable, else the system's place
fn path() -> Option<PathBuf> {
    if let Some(root) = crate::app_dir::portable() {
        return Some(root.join("settings.toml"));
    }
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|home| home.join(".config")))
    };
    dir.map(|dir| crate::app_dir::in_place(&dir).join("settings.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zakuro_core::aim_mouse::{EUR_PROGRAM_ID, JPN_PROGRAM_ID, PROGRAM_ID, UNDUB_PROGRAM_ID};

    #[test]
    fn native_only_is_on_unless_turned_off() {
        assert!(Settings::default().native_only);
        // a file from before the setting was there
        assert!(toml::from_str::<Settings>("show_fps = true\n").unwrap().native_only);
        assert!(!toml::from_str::<Settings>("native_only = false\n").unwrap().native_only);
        // it does nothing by itself
        assert!(!Settings::default().native_preview);
    }

    #[test]
    fn upscaling_is_saved_by_name_and_off_unless_known() {
        use kiu_renderer::Upscaling;
        let read = |text: &str| toml::from_str::<Settings>(text).unwrap().native_upscaling;
        for mode in Upscaling::ALL {
            let settings = Settings { native_upscaling: mode, ..Default::default() };
            assert_eq!(read(&toml::to_string(&settings).unwrap()), mode);
        }
        for text in ["show_fps = true\n", "native_upscaling = \"sharpest\"\n", "native_upscaling = 3\n"] {
            assert_eq!(read(text), Upscaling::Off, "{text}");
        }
    }

    #[test]
    fn each_kid_icarus_dump_offers_only_its_own_languages() {
        use Language::*;
        assert_eq!(Language::of_title(Some(PROGRAM_ID)), &[English, French, Spanish]);
        assert_eq!(Language::of_title(Some(UNDUB_PROGRAM_ID)), &[English, French, Spanish]);
        assert_eq!(Language::of_title(Some(EUR_PROGRAM_ID)), &[English, French, German, Italian, Spanish]);
        assert_eq!(Language::of_title(Some(JPN_PROGRAM_ID)), &[Japanese]);
        // another title, or no dump known, keeps all twelve
        assert_eq!(Language::of_title(Some(0x0004_0000_0005_5D00)), &Language::ALL);
        assert_eq!(Language::of_title(None), &Language::ALL);
    }

    #[test]
    fn a_language_the_dump_lacks_falls_back_to_its_own() {
        use Language::*;
        assert_eq!(French.for_title(Some(PROGRAM_ID), &[]), French);
        assert_eq!(German.for_title(Some(PROGRAM_ID), &[]), English);
        assert_eq!(Japanese.for_title(Some(PROGRAM_ID), &[]), English);
        assert_eq!(German.for_title(Some(EUR_PROGRAM_ID), &[]), German);
        assert_eq!(Korean.for_title(Some(EUR_PROGRAM_ID), &[]), English);
        assert_eq!(English.for_title(Some(JPN_PROGRAM_ID), &[]), Japanese);
        // one imported from another dump plays as well
        assert_eq!(German.for_title(Some(PROGRAM_ID), &[German, Italian]), German);
        assert_eq!(Japanese.for_title(Some(PROGRAM_ID), &[German, Italian]), English);
        assert_eq!(Korean.for_title(None, &[]), Korean);
    }

    /// RecompLauncher's settings, from recomplauncher.json: every value it can write, a
    /// choice's or a slider's ends, has to read back as itself, never as a default the
    /// game falls back to for a value it doesn't know (a misspelt name, say).
    #[test]
    fn recomplauncher_writes_only_values_the_game_reads() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!("../../../recomplauncher.json")).unwrap();
        // what the launcher writes for one key, Section/Key, a TOML table's dotted path before the slash
        let place = |key: &str| -> (Vec<String>, String) {
            match key.rsplit_once('/') {
                Some((section, name)) => (section.split('.').map(str::to_owned).collect(), name.to_owned()),
                None => (Vec::new(), key.to_owned()),
            }
        };
        let value = |text: &str| -> toml::Value { format!("v = {text}").parse::<toml::Table>().unwrap().remove("v").unwrap() };
        let lookup = |table: &toml::Table, key: &str| -> Option<toml::Value> {
            let (section, name) = place(key);
            let mut at = table;
            for part in &section {
                at = at.get(part)?.as_table()?;
            }
            at.get(&name).cloned()
        };
        let same = |a: &toml::Value, b: &toml::Value| match (a.as_float().or(a.as_integer().map(|n| n as f64)), b.as_float().or(b.as_integer().map(|n| n as f64))) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-4,
            _ => a == b,
        };
        let check = |writes: &[(String, String)], what: &str| {
            let mut file = toml::Table::new();
            for (key, text) in writes {
                let (section, name) = place(key);
                let mut at = &mut file;
                for part in section {
                    at = at.entry(part).or_insert_with(|| toml::Value::Table(toml::Table::new())).as_table_mut().unwrap();
                }
                at.insert(name, value(text));
            }
            let text = toml::to_string(&file).unwrap();
            let settings = Settings::parse(&text).unwrap_or_else(|error| panic!("{what}: {text} does not parse, {error}"));
            let saved: toml::Table = toml::to_string(&settings).unwrap().parse().unwrap();
            for (key, text) in writes {
                let read = lookup(&saved, key).unwrap_or_else(|| panic!("{what}: {key} isn't saved"));
                assert!(same(&read, &value(text)), "{what}: {key} = {text} reads back as {read}");
            }
        };
        let defaults: toml::Table = toml::to_string(&Settings::default()).unwrap().parse().unwrap();
        let strings = |values: &serde_json::Value| -> Vec<(String, String)> {
            values.as_object().into_iter().flatten().map(|(key, text)| (key.clone(), text.as_str().unwrap().to_owned())).collect()
        };
        let mut checked = 0;
        for setting in manifest["settings"].as_array().unwrap() {
            if setting["in"] == "args" {
                continue;
            }
            let id = setting["id"].as_str().unwrap();
            // what the launcher shows before the file has the key: the game's own
            for (key, text) in strings(&setting["defaults"]) {
                let own = lookup(&defaults, &key).unwrap_or_else(|| panic!("{id}: the game has no {key}"));
                assert!(same(&own, &value(&text)), "{id}: says {key} starts as {text}, the game's is {own}");
            }
            for choice in setting["choices"].as_array().into_iter().flatten() {
                check(&strings(&choice["set"]), id);
                checked += 1;
            }
            if let Some(slider) = setting.get("slider") {
                let key = slider["key"].as_str().unwrap().to_owned();
                for end in [&slider["min"], &slider["max"]] {
                    let end = end.as_f64().unwrap();
                    let text = match slider["format"].as_str().unwrap_or("%g") {
                        "%d" => format!("{}", end.round() as i64),
                        "%.2f" => format!("{end:.2}"),
                        other => panic!("{id}: no test for the format {other}"),
                    };
                    check(&[(key.clone(), text)], id);
                    checked += 1;
                }
            }
        }
        assert!(checked > 20, "only {checked} values checked");
    }

    /// RecompLauncher edits settings.toml line by line (profile.rs `File::set` in its repo):
    /// a `Section/Key` key is looked for between the line `[Section]`, matched as written, and
    /// the next header, and a plain key anywhere, the first match winning. So each table the
    /// manifest names has to be saved under its own header, never as dotted keys or inline,
    /// and each plain key has to be saved before the first table, or per_game's keys of the
    /// same name would be read and changed instead.
    #[test]
    fn recomplauncher_finds_its_keys_where_the_game_saves_them() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!("../../../recomplauncher.json")).unwrap();
        let mut settings = Settings::default();
        settings.per_game.insert("0004000000030200".into(), GameSettings { resolution: Some(5), language: Some(Language::German), ..Default::default() });
        let text = toml::to_string_pretty(&settings).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let first_table = lines.iter().position(|line| line.trim_start().starts_with('[')).unwrap_or(lines.len());
        let mut keys = Vec::new();
        for setting in manifest["settings"].as_array().unwrap() {
            if setting["in"] == "args" {
                continue;
            }
            for choice in setting["choices"].as_array().into_iter().flatten() {
                keys.extend(choice["set"].as_object().unwrap().keys().cloned());
            }
            if let Some(key) = setting["slider"]["key"].as_str() {
                keys.push(key.to_owned());
            }
        }
        for key in keys {
            let (range, name) = match key.split_once('/') {
                Some((section, name)) => {
                    let header = format!("[{section}]");
                    let start = lines.iter().position(|line| line.trim() == header).unwrap_or_else(|| panic!("{key}: no {header} in\n{text}")) + 1;
                    let end = lines[start..].iter().position(|line| line.trim_start().starts_with('[')).map_or(lines.len(), |i| start + i);
                    (start..end, name)
                }
                None => (0..first_table, key.as_str()),
            };
            let written = lines[range].iter().any(|line| line.split_once('=').is_some_and(|(left, _)| left.trim() == name));
            assert!(written, "{key}: not where RecompLauncher looks for it in\n{text}");
        }
    }

    #[test]
    fn a_refresh_lock_never_runs_under_30_fps() {
        assert_eq!(FrameRate::Every3rdRefresh.refreshes_at(144.0), Some(3));
        assert_eq!(FrameRate::Every3rdRefresh.refreshes_at(60.0), Some(2));
        assert_eq!(FrameRate::Every2ndRefresh.refreshes_at(59.94), Some(2));
        assert_eq!(FrameRate::Every2ndRefresh.refreshes_at(50.0), Some(1));
        assert_eq!(FrameRate::EveryRefresh.refreshes_at(24.0), Some(1));
        assert!(FrameRate::Every2ndRefresh.fits(60.0));
        assert!(!FrameRate::Every3rdRefresh.fits(60.0));
        assert!(FrameRate::Cap240.fits(60.0));
        assert_eq!(FrameRate::Uncapped.refreshes_at(60.0), None);
    }

    /// past 240 updates a second the game ran fast
    #[test]
    fn a_refresh_lock_never_runs_past_240_fps() {
        for hz in [24.0, 59.94, 60.0, 144.0, 239.76, 240.0, 240.1, 280.0, 360.0, 480.0, 500.0, 1000.0] {
            for rate in [FrameRate::EveryRefresh, FrameRate::Every2ndRefresh, FrameRate::Every3rdRefresh] {
                let fps = hz / f64::from(rate.refreshes_at(hz).unwrap());
                assert!(fps <= FASTEST_FPS * DISPLAY_SLACK, "{rate:?} at {hz} Hz runs {fps} fps");
            }
        }
        assert_eq!(FrameRate::EveryRefresh.refreshes_at(240.1), Some(1));
        assert_eq!(FrameRate::EveryRefresh.name(360.0), "Every 2nd refresh, 180 fps");
        // offered once
        assert_eq!(FrameRate::ALL[..3].iter().map(|rate| rate.fits(360.0)).collect::<Vec<_>>(), [true, false, true]);
    }

    #[test]
    fn settings_come_back_as_they_were_saved() {
        let mut settings =
            Settings { games: Some("/games".into()), show_fps: true, layout: Screens::Stacked, language: Language::German, ..Settings::default() };
        settings.recompile_on_startup = false;
        settings.keys.a = KeyCode::KeyK;
        settings.pad.a = Button::South;
        let text = toml::to_string_pretty(&settings).unwrap();
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), settings);
    }

    #[test]
    fn a_value_this_build_does_not_know_keeps_the_others() {
        let settings: Settings = toml::from_str("show_fps = true\nlayout = \"three_screens\"\nfilter = \"crt\"\n").unwrap();
        assert!(settings.show_fps);
        assert_eq!(settings.layout, Screens::default());
        assert_eq!(settings.filter, Filter::default());
    }

    #[test]
    fn missing_fields_take_their_defaults() {
        let settings: Settings = toml::from_str("show_fps = true\n[keys]\na = \"KeyK\"\n").unwrap();
        assert!(settings.show_fps);
        assert!(settings.recompile_on_startup);
        assert_eq!(settings.keys.a, KeyCode::KeyK);
        assert_eq!(settings.keys.b, Keys::default().b);
        assert_eq!(settings.scale, 2);
        assert_eq!(settings.layout, Screens::TopOnly);
        assert_eq!(settings.top_shape, TopShape::Fit);
        assert!(!settings.dual_screen, "the single-screen layout unless asked");
    }

    /// a game plays w/ what it has of its own and w/ the general settings in everything else, and no other game gets touched
    #[test]
    fn a_game_has_its_own_settings_over_the_general_ones() {
        let mut settings = Settings { resolution: 2, layout: Screens::SideBySide, ..Settings::default() };
        settings.per_game.insert(
            game_key(0x0004_0000_0012_3400),
            GameSettings { orientation: Some(Orientation::East), resolution: Some(5), recompiled: Some(false), ..GameSettings::default() },
        );
        let game = settings.for_game(Some(0x0004_0000_0012_3400));
        assert_eq!(game.orientation, Orientation::East);
        assert_eq!(game.resolution, 5);
        assert!(!game.recompiled);
        assert_eq!(game.layout, Screens::SideBySide);
        for other in [Some(0x0004_0000_0012_3500), None] {
            let general = settings.for_game(other);
            assert_eq!(general, settings);
        }
        assert!(settings.has_own(0x0004_0000_0012_3400));
        assert!(!settings.has_own(0x0004_0000_0012_3500));
    }

    #[test]
    fn a_games_settings_come_back_as_they_were_saved() {
        let mut settings = Settings::default();
        settings.per_game.insert(
            game_key(0x0004_0000_0012_3400),
            GameSettings { orientation: Some(Orientation::West), language: Some(Language::Japanese), texture_packs: Some(false), ..GameSettings::default() },
        );
        let text = toml::to_string_pretty(&settings).unwrap();
        let own = text.split("[per_game.").nth(1).unwrap();
        assert!(!own.contains("resolution"), "only what it has of its own is written for a game");
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), settings);
    }

    /// a value from a newer Zakuro leaves the game following the general setting, and takes nothing else w/ it
    #[test]
    fn a_value_this_build_does_not_know_follows_the_general_setting() {
        let text = "[per_game.0004000000123400]\nlayout = \"three_screens\"\nresolution = 4\n";
        let settings: Settings = toml::from_str(text).unwrap();
        let own = &settings.per_game[&game_key(0x0004_0000_0012_3400)];
        assert_eq!(own.layout, None);
        assert_eq!(own.resolution, Some(4));
    }

    #[test]
    fn layouts_go_round() {
        let mut layout = Screens::Stacked;
        for _ in 0..Screens::ALL.len() {
            layout = layout.next();
        }
        assert_eq!(layout, Screens::Stacked);
    }

    /// High Refresh Mode stays off whatever a settings file says, under
    /// its name or the old frame interpolation one, and is not written.
    #[test]
    fn saved_high_refresh_mode_stays_off() {
        for text in ["high_refresh_mode = true\n", "frame_interpolation = true\n"] {
            let settings: Settings = toml::from_str(text).unwrap();
            assert!(!settings.high_refresh_mode, "{text}");
        }
        let text = toml::to_string_pretty(&Settings::default()).unwrap();
        assert!(!text.contains("high_refresh_mode") && !text.contains("frame_interpolation"), "{text}");
    }

    /// Stereo 3D is saved and read back, and the slider follows it: down
    /// while it is off, at the Depth while it is on.
    #[test]
    fn saved_3d_is_read_back() {
        let settings: Settings = toml::from_str("stereo = \"top_and_bottom\"\ndepth_3d = 80\nswap_eyes = true\n").unwrap();
        assert_eq!(settings.stereo, Stereo3d::TopAndBottom);
        assert_eq!(settings.slider_3d(), 0.8);
        assert!(settings.swap_eyes);
        let text = toml::to_string_pretty(&settings).unwrap();
        let again: Settings = toml::from_str(&text).unwrap();
        assert_eq!((again.stereo, again.depth_3d, again.swap_eyes), (Stereo3d::TopAndBottom, 80, true));
        assert_eq!(Settings::default().slider_3d(), 0.0, "off by default");
        let unknown: Settings = toml::from_str("stereo = \"hologram\"\n").unwrap();
        assert_eq!(unknown.stereo, Stereo3d::Off);
    }

    /// the cap offers only rates at or above 60, and at 240 Hz it brings
    /// the pictures down to 120 a second.
    #[test]
    fn a_120_cap_at_240_hz_shows_120_pictures_a_second() {
        for cap in HighRefreshCap::ALL {
            if let Some(hz) = cap.hz() {
                assert!(hz >= 60, "{cap:?} is below 60");
            }
        }
        assert_eq!(HighRefreshCap::ALL.len(), 6);
        let display = std::time::Duration::from_secs_f64(1.0 / 240.0);
        let step = HighRefreshCap::Hz120.step(display);
        // a nanosecond's rounding of the interval, so not exactly 120.0
        let rate = 1.0 / step.as_secs_f64();
        assert!((rate - 120.0).abs() < 0.001, "{rate} pictures a second");
        // off follows the display, and a cap faster than it does not raise
        // the rate past it
        assert_eq!(HighRefreshCap::Off.step(display), display);
        let sixty = std::time::Duration::from_secs_f64(1.0 / 60.0);
        assert_eq!(HighRefreshCap::Hz240.step(sixty), sixty);
    }

    /// the cap is kept between runs, and a value this build does not know,
    /// below 60 say, reads as Off without losing the other settings.
    #[test]
    fn the_frame_rate_persists_and_names_its_locks() {
        let settings = Settings { frame_rate: FrameRate::Every2ndRefresh, ..Settings::default() };
        let text = toml::to_string(&settings).unwrap();
        assert!(text.contains("frame_rate = \"every 2nd refresh\""), "{text}");
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.frame_rate, FrameRate::Every2ndRefresh);
        assert_eq!(FrameRate::Every2ndRefresh.name(144.0), "Every 2nd refresh, 72 fps");
        assert_eq!(FrameRate::Cap90.name(144.0), "Up to 90 fps, needs VRR");
        let unknown: Settings = toml::from_str("frame_rate = \"7\"\n").unwrap();
        assert_eq!(unknown.frame_rate, FrameRate::EveryRefresh);
    }

    #[test]
    fn the_presentation_persists_and_auto_asks_for_nothing() {
        let settings = Settings { presentation: Presentation::AdaptiveVSync, ..Settings::default() };
        let text = toml::to_string(&settings).unwrap();
        assert!(text.contains("presentation = \"fifo relaxed\""), "{text}");
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.presentation, Presentation::AdaptiveVSync);
        assert_eq!(Presentation::Auto.mode(), None);
        assert_eq!(Presentation::Off.mode(), Some(zakuro_gpu::PresentMode::Immediate));
    }

    #[test]
    fn the_high_refresh_cap_persists_and_reads_back() {
        assert_eq!(HighRefreshCap::default(), HighRefreshCap::Off);
        let settings = Settings { high_refresh_cap: HighRefreshCap::Hz144, show_fps: true, ..Settings::default() };
        let text = toml::to_string_pretty(&settings).unwrap();
        assert!(text.contains("high_refresh_cap = \"144\""), "{text}");
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.high_refresh_cap, HighRefreshCap::Hz144);
        assert!(back.show_fps);

        let unknown: Settings = toml::from_str("high_refresh_cap = \"30\"\nshow_fps = true\n").unwrap();
        assert_eq!(unknown.high_refresh_cap, HighRefreshCap::Off);
        assert!(unknown.show_fps, "the other settings are kept");
    }

    /// a save that cannot be written says so and leaves the last settings
    /// as they were.
    #[test]
    fn a_failed_save_keeps_the_last_settings() {
        let dir = std::env::temp_dir().join(format!("zakuro-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.toml");
        let saved = Settings { volume: 0.25, ..Settings::default() };
        saved.save_to(&path).unwrap();
        // the file beside it a directory, so the new one can't be written
        std::fs::create_dir_all(path.with_extension("toml.new")).unwrap();
        let error = Settings { volume: 0.75, ..Settings::default() }.save_to(&path);
        assert!(error.is_err());
        let back: Settings = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(back.volume, 0.25);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn yes() -> bool {
    true
}

fn default_native_anisotropy() -> u8 {
    16
}

fn default_native_antialiasing() -> u32 {
    4
}

fn default_native_ao() -> f32 {
    1.0
}

fn default_native_shadows() -> u32 {
    2048
}

fn default_native_hdr_peak() -> f32 {
    1000.0
}

fn default_native_hdr_paper_white() -> f32 {
    203.0
}

fn default_native_hdr_ui() -> f32 {
    203.0
}

fn default_native_hdr_boost() -> f32 {
    0.35
}

impl Settings {
    pub fn native_hdr_settings(&self) -> kiu_renderer::HdrSettings {
        kiu_renderer::HdrSettings {
            enabled: self.native_hdr,
            peak_nits: self.native_hdr_peak_nits,
            paper_white_nits: self.native_hdr_paper_white_nits,
            ui_nits: self.native_hdr_ui_nits,
            highlight_boost: self.native_hdr_boost,
        }
        .sanitized()
    }

    pub fn presenter_hdr_config(&self, native_active: bool) -> zakuro_gpu::HdrConfig {
        let s = self.native_hdr_settings();
        zakuro_gpu::HdrConfig {
            enabled: native_active && s.enabled,
            peak_nits: s.peak_nits,
            paper_white_nits: s.paper_white_nits,
            ui_nits: s.ui_nits,
        }
    }
}
