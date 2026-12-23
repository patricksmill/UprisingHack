//! the one process that puts a game-owned Screen's drawing and input on the
//! top screen, and the registry of the Screens it knows.
//!
//! Pause, its dialog, the 29 Scripted Menus, the Fiend's Cauldron and the
//! Midstage Loading are here; see docs/agents/screen-transform.md.

use serde::{Deserialize, Serialize};

use super::layer_rule::{horizontal_at, vertical_at, Anchor, Horizontal, LayerRule, Role, RuledLayers, ScaleMode, Vertical};

use super::{
    outline_altar, outline_armory, outline_buttons, outline_chapter, outline_controls, outline_dialog, outline_file,
    outline_continue, outline_idol, outline_none, outline_other, outline_practice, outline_profile, outline_queued, outline_solo, outline_subtitles,
    outline_together, outline_treasure, outline_vault, outline_volume, outline_yes_no, Found, MenuCall, Recorded, System, ToTop,
    CAULDRON, PAUSE_MENU, PAUSE_MENU_OFFSET,
};

/// a Screen from the glossary's Screens table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    FileSelect,
    ChapterSelect,
    MainMenu,
    Options,
    Other,
    Controls,
    ReticleCamera,
    Subtitles,
    Volume,
    Profile,
    ProfileYesNo,
    SpotPassDialog,
    SoloHub,
    ArmsAltar,
    ArmoryGear,
    ArmoryRedeemHearts,
    ArmoryConvertToHearts,
    ArmoryFuseWeapons,
    ArmoryPowers,
    ArmoryWeapons,
    ArmoryCategories,
    PracticeRange,
    IdolTossSolo,
    TreasureHunt,
    Vault,
    IdolTossVault,
    Idols,
    PowerPortrait,
    ChapterResults,
    MusicGallery,
    Offering,
    Records,
    ImFinished,
    BirthdayEntry,
    Together,
    FiendsCauldron,
    Pause,
    RetreatDialog,
    MidstageLoading,
}

impl Screen {
    /// its name in GLOSSARY.md's Screens table, which saved layouts are
    /// keyed by. Both Idol Toss rows are the one Screen.
    pub fn name(self) -> &'static str {
        use Screen::*;
        match self {
            FileSelect => "File Select",
            ChapterSelect => "Chapter Select",
            MainMenu => "Main Menu",
            Options => "Options",
            Other => "Other",
            Controls => "Controls",
            ReticleCamera => "Reticle/Camera",
            Subtitles => "Subtitles",
            Volume => "Volume",
            Profile => "Profile",
            ProfileYesNo => "Profile Yes/No",
            SpotPassDialog => "SpotPass Dialog",
            SoloHub => "Solo Hub",
            ArmsAltar => "Arms Altar",
            ArmoryGear => "Armory — Gear",
            ArmoryRedeemHearts => "Armory — Redeem Hearts",
            ArmoryConvertToHearts => "Armory — Convert to Hearts",
            ArmoryFuseWeapons => "Armory — Fuse Weapons",
            ArmoryPowers => "Armory — Powers",
            ArmoryWeapons => "Armory — Weapons",
            ArmoryCategories => "Armory — Categories",
            PracticeRange => "Practice Range",
            IdolTossSolo | IdolTossVault => "Idol Toss",
            TreasureHunt => "Treasure Hunt",
            Vault => "Vault",
            Idols => "Idols",
            PowerPortrait => "Power Portrait",
            ChapterResults => "Chapter Results",
            MusicGallery => "Music Gallery",
            Offering => "Offering",
            Records => "Records",
            ImFinished => "I'm Finished!",
            BirthdayEntry => "Birthday Entry",
            Together => "Together",
            FiendsCauldron => "Fiend's Cauldron",
            Pause => "Pause",
            RetreatDialog => "Retreat Dialog",
            MidstageLoading => "Midstage Loading",
        }
    }
}

/// the fastest a Screen may be drawn in High Refresh Mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenRate {
    /// every host refresh, like the 3D scene.
    #[default]
    Host,
    /// the title's own frames only: 60 a second, no picture in between.
    /// A Screen found to misbehave under interpolation takes this instead
    /// of being excluded from High Refresh Mode by category.
    Sixty,
}

/// which subsystem owns a Screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Family {
    InGame,
    Scripted,
    Cauldron,
}

/// how a Screen activates a Control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InputMode {
    TouchesOnly,
    PressA(#[allow(dead_code)] u32),
    ClickAsTouch,
}

/// what a Screen is detected by.
#[derive(Clone, Copy, Debug)]
pub(super) enum Identity {
    CallSites(&'static [ToTop]),
    Vtable { vtable: u32, update: u32 },
    TaskProbe { show: [u32; 2] },
}

/// how a click uses the outlined Control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Activate {
    /// the game function A uses.
    Call(u32),
    /// no A: the menu owns its list input.
    None,
    /// the click becomes a native touch where it is.
    Touch,
}

pub(super) type OutlineFn = fn(&mut System, u32, Found) -> Option<Vec<MenuCall>>;

/// Hubs have individual animated models; a list or board stays one group.
const SOLO: &[(&str, [f32; 4])] = &[
    ("MenSgHomeBt0001", [0.0, 92.0, 88.0, 112.0]),
    ("MenSgHomeBt0003", [188.0, 68.0, 132.0, 124.0]),
    ("MenSgHomeBt0004", [226.0, 0.0, 94.0, 76.0]),
    ("MenSgHomeBt0005", [178.0, 160.0, 142.0, 80.0]),
    ("MenSgHomeBt0006", [84.0, 174.0, 96.0, 66.0]),
    ("MenSgHomeBt9999", [0.0, 194.0, 48.0, 46.0]),
    ("MenSgHomeBt0002", [12.0, 0.0, 242.0, 164.0]),
];
pub(super) const ALTAR: &[(&str, [f32; 4])] = &[
    ("MenAlterBt0002", [140.0, 28.0, 180.0, 132.0]),
    ("MenAlterBt0003", [0.0, 88.0, 206.0, 122.0]),
    ("MenAlterBt0004", [130.0, 150.0, 190.0, 90.0]),
    ("MenAlterBt9999", [0.0, 192.0, 58.0, 48.0]),
    ("MenAlterBt0001", [0.0, 0.0, 198.0, 108.0]),
];
/// The Solo Hub's top screen: the hall, its ceiling, torches, torch glows
/// and light shafts. `MenCmnUpFace0000` draws nothing here; the heart
/// counter is its own part already.
const SOLO_TOP: &[TopLayer] = &[
    ("Hall", "MenSgHomeUp0001", &[]),
    ("Ceiling", "MenSgHomeUp0001", &["pCube63", "pCylinder2", "polySurface100"]),
    ("Torches", "MenSgHomeUp0001", &["polySurface107", "polySurface74"]),
    ("Torch glows", "MenSgHomeUp0001", &["pCube74", "pCube75", "pCube76", "pCube77", "pCube80", "pCube81", "pCube82", "pCube83"]),
    ("Light shafts", "MenSgHomeUp0001", &["pCube84", "pCube85", "pCube86", "pCube90"]),
];
/// The Main Menu uses a different model per highlighted Control and one shared flourish.
const MAIN_TOP: &[TopLayer] = &[
    ("Paper background", "MenTopUp0010", &["DN_U0000"]),
    ("Ink wash", "MenTopUp0000", &["NN_U0006"]),
    ("Ornaments", "MenTopUp00*", &[]),
    // Back to front as the game draws them. Each picture has its own copy of
    // these, and `PN_` nodes their shadows.
    ("Picture wash", "MenTopUp0001", &["NN_U0000"]), // Together's globe
    ("Picture wash", "MenTopUp0002", &["NN_U0006"]), // the Vault's chest
    ("Picture wash", "MenTopUp0003", &["NN_U0006"]), // StreetPass's letter
    ("Picture wash", "MenTopUp0004", &["NN_U0006"]), // Options' gears
    ("Torn curtain", "MenTopUp0002", &["NN_U0003"]),
    ("Right border", "MenTopUp0002", &["NN_U0002", "NN_U00032"]),
    ("Right border", "MenTopUp0004", &["NN_U0008"]),
    ("Right border", "MenTopUp0007", &["NN_U0002_1"]),
    ("Left border", "MenTopUp0002", &["NN_U0004", "NN_U00042"]),
    ("Corner flourish", "MenTopUp0000", &["NN_U0004", "PN_U0004"]),
    ("Corner flourish", "MenTopUp0001", &["NN_U0004", "PN_U0004"]),
    ("Corner flourish", "MenTopUp0004", &["NN_U0007_1"]),
    ("Corner flourish", "MenTopUp0007", &["NN_U0007"]),
    ("Winged laurel", "MenTopUp0000", &["NN_U0005"]),
    ("Winged laurel", "MenTopUp0001", &["NN_U0005"]),
    ("Winged laurel", "MenTopUp0002", &["NN_U0005", "NN_U00052"]),
    ("Winged laurel", "MenTopUp0003", &["NN_U0005"]),
    ("Winged laurel", "MenTopUp0004", &["NN_U0005", "PN_U0005"]),
    ("Winged laurel", "MenTopUp0005", &["NN_U0005"]),
    ("Wing", "MenTopUp0000", &["NN_U0003", "PN_U0003"]),
    ("Wing", "MenTopUp0001", &["NN_U0003", "PN_U0003"]),
    ("Wing", "MenTopUp0003", &["NN_U0003", "PN_U0003"]),
    ("Wing", "MenTopUp0005", &["NN_U0003", "PN_U0003"]),
    ("Thorn tree", "MenTopUp0000", &["NN_U0002", "PN_U0002"]),
    ("Thorn tree", "MenTopUp0001", &["NN_U0002", "PN_U0002"]),
    ("Thorn tree", "MenTopUp0003", &["NN_U0002", "PN_U0002"]),
    ("Thorn tree", "MenTopUp0004", &["NN_U0002", "PN_U0002"]),
    ("Thorn tree", "MenTopUp0007", &["NN_U0002", "PN_U0002"]),
    ("Garland", "MenTopUp0000", &["NN_U0000_2", "PN_U0000_2"]),
    ("Garland", "MenTopUp0001", &["NN_U0000_2", "PN_U0000_2"]),
    ("Garland", "MenTopUp0002", &["NN_U0000_2", "PN_U0000_2"]),
    ("Garland", "MenTopUp0003", &["NN_U0000_2", "PN_U0000_2"]),
    ("Garland", "MenTopUp0004", &["NN_U0000_2", "PN_U0000_2"]),
    ("Garland", "MenTopUp0005", &["NN_U0000_2", "PN_U0000_2"]),
    ("Leaf sprig", "MenTopUp0000", &["NN_U0000_1", "PN_U0000_1"]),
    ("Leaf sprig", "MenTopUp0001", &["NN_U0000_1", "PN_U0000_1"]),
    ("Leaf sprig", "MenTopUp0002", &["NN_U0000_1", "PN_U0000_1"]),
    ("Leaf sprig", "MenTopUp0003", &["NN_U0000_1", "PN_U0000_1"]),
    ("Leaf sprig", "MenTopUp0004", &["NN_U0000_1", "PN_U0000_1"]),
    ("Ground", "MenTopUp0010", &["NN_U0001"]),
    ("AR card", "MenTopUp0007", &["NN_U0020"]),
    ("AR figure", "MenTopUp0007", &["NN_U0001", "NN_U00064"]),
    ("How to Play book", "MenTopUp0005", &["NN_U0001"]),
    ("How to Play title", "MenTopUp0005", &["NN_U0000"]),
    ("AR title", "MenTopUp0007", &["NN_U0000"]),
    ("Back arrow", "MenTopUp0006", &["NN_U0001"]),
    ("Title flourish", "MenTopUp0010", &["NN_U0008"]),
    ("Page title", "MenTopUp0000", &["NN_U0007"]),
    ("Silhouette", "MenTopUp0000", &["NN_U0009"]),
    // Keep the first entries for each Layer as the layout file keys.
    ("Page title", "MenTopUp0001", &["NN_U0007"]), // Together
    ("Page title", "MenTopUp0002", &["NN_U0007"]), // Vault
    ("Page title", "MenTopUp0003", &["NN_U0000"]), // StreetPass
    ("Page title", "MenTopUp0004", &["NN_U0007"]), // Options
    ("Page title", "MenTopUp0006", &["NN_U0006"]), // Back
    ("Silhouette", "MenTopUp0001", &["NN_U0300", "NN_U0000_3"]),
    ("Silhouette", "MenTopUp0002", &["NN_U1005"]),
    ("Silhouette", "MenTopUp0003", &["NN_U0107", "NN_U00063"]),
    ("Silhouette", "MenTopUp0004", &["NN_U0009", "NN_U00058", "NN_U00059", "NN_U00060"]),
];
/// Options pages share one backdrop mesh (`...Up0000`). Over it the game shows
/// one picture model, the outlined Control's, so each has a layer of its own;
/// one without would be drawn by the leftover ("Top screen"), which goes
/// behind the paper as soon as it is moved. New layers go last, so
/// index-keyed files stay valid (`menu_models` checks none is missing).
const OPTIONS_TOP: &[TopLayer] = &[
    ("Paper background", "MenOptionTopUp0000", &["NN_U1000"]),
    ("Corner flourish", "MenOptionTopUp0000", &["NN_U0100"]),
    ("Lower ornaments", "MenOptionTopUp0000", &["NN_U0005"]),
    ("Paper lines", "MenOptionTopUp0000", &["NN_U0001"]),
    ("Paper wash", "MenOptionTopUp0000", &["NN_U0002"]),
    ("Big gear", "MenOptionTopUp0000", &["NN_U00010"]),
    ("Top-right thorns", "MenOptionTopUp0000", &["NN_U0000"]),
    ("Left leaves", "MenOptionTopUp0000", &["NN_U0004", "PN_U0004"]),
    ("Far-left leaves", "MenOptionTopUp0000", &["PN_U0005"]),
    ("Right thorns", "MenOptionTopUp0000", &["PN_U0001"]),
    ("Right leaves", "MenOptionTopUp0000", &["PN_U0000"]),
    ("Ornaments", "MenOptionTopUp0000", &[]),
    ("Controls 3DS top", "MenOptionTopUp0001", &["pCube3"]),
    ("Controls screen target", "MenOptionTopUp0001", &["mark3"]),
    ("Controls screen Pit", "MenOptionTopUp0001", &["mark0", "mark1", "mark2"]),
    ("Controls picture", "MenOptionTopUp0001", &[]),
    ("Controls stylus", "MenOptionTopUp0001", &["pen_1"]),
    ("Volume picture", "MenOptionTopUp0002", &[]),
    ("Volume notes", "MenOptionTopUp0002", &["mark01", "mark02", "mark03", "mark04", "mark05"]),
    ("Other picture", "MenOptionTopUp0003", &[]),
    ("Other sparkle", "MenOptionTopUp0003", &["mark_1"]),
    ("Back picture", "MenOptionTopUp0004", &[]),
    ("Page title", "MenOptionTopUp0000", &["PN_U00035"]),
    ("Title gears", "MenOptionTopUp0000", &["NN_U00058", "NN_U00060", "NN_U00059", "NN_U0009"]),
];
const OTHER_TOP: &[TopLayer] = &[
    ("Paper background", "MenOptionTopUp0000", &["NN_U1000"]),
    ("Corner flourish", "MenOptionTopUp0000", &["NN_U0100"]),
    ("Lower ornaments", "MenOptionTopUp0000", &["NN_U0005"]),
    ("Paper lines", "MenOptionTopUp0000", &["NN_U0001"]),
    ("Paper wash", "MenOptionTopUp0000", &["NN_U0002"]),
    ("Big gear", "MenOptionTopUp0000", &["NN_U00010"]),
    ("Top-right thorns", "MenOptionTopUp0000", &["NN_U0000"]),
    ("Left leaves", "MenOptionTopUp0000", &["NN_U0004", "PN_U0004"]),
    ("Far-left leaves", "MenOptionTopUp0000", &["PN_U0005"]),
    ("Right thorns", "MenOptionTopUp0000", &["PN_U0001"]),
    ("Right leaves", "MenOptionTopUp0000", &["PN_U0000"]),
    ("Ornaments", "MenOptionTopUp0000", &[]),
    ("Profile left wing", "MenOptionOtherUp0001", &["NN_U0001"]),
    ("Profile right wing", "MenOptionOtherUp0001", &["NN_U0004"]),
    ("Profile torso", "MenOptionOtherUp0001", &["NN_U0003"]),
    ("Profile picture", "MenOptionOtherUp0001", &[]),
    ("Profile laurel", "MenOptionOtherUp0001", &["NN_U0002"]),
    ("Subtitles 3DS top", "MenOptionOtherUp0002", &["pCube3"]),
    ("Subtitles picture", "MenOptionOtherUp0002", &[]),
    ("Subtitles text", "MenOptionOtherUp0002", &["NN_U00010", "NN_U00011"]),
    ("Hidden Options picture", "MenOptionOtherUp0003", &[]),
    ("Back picture", "MenOptionOtherUp0004", &[]),
    ("SpotPass seeds", "MenOptionOtherUp0005", &["tane", "tane1", "tane2"]),
    ("SpotPass sprout", "MenOptionOtherUp0005", &["hkr000", "hkr01"]),
    ("SpotPass picture", "MenOptionOtherUp0005", &[]),
    ("Page title", "MenOptionTopUp0000", &["PN_U00035"]),
    ("Title gears", "MenOptionTopUp0000", &["NN_U00058", "NN_U00060", "NN_U00059", "NN_U0009"]),
];
const CONTROLS_TOP: &[TopLayer] = &[
    ("Paper background", "MenOptionControlUp0000", &["NN_U1000"]),
    ("Corner flourish", "MenOptionControlUp0000", &["NN_U0100"]),
    ("Lower ornaments", "MenOptionControlUp0000", &["NN_U0005"]),
    ("Paper lines", "MenOptionControlUp0000", &["NN_U0001"]),
    ("Paper wash", "MenOptionControlUp0000", &["NN_U0002"]),
    ("Big gear", "MenOptionControlUp0000", &["NN_U00010"]),
    ("Top-right thorns", "MenOptionControlUp0000", &["NN_U0000"]),
    ("Left leaves", "MenOptionControlUp0000", &["NN_U0004", "PN_U0004"]),
    ("Far-left leaves", "MenOptionControlUp0000", &["PN_U0005"]),
    ("Right thorns", "MenOptionControlUp0000", &["PN_U0001"]),
    ("Right leaves", "MenOptionControlUp0000", &["PN_U0000"]),
    ("Ornaments", "MenOptionControlUp0000", &[]),
    ("Control Configuration picture", "MenOptionControlUp0001", &[]),
    ("Control Configuration B button", "MenOptionControlUp0001", &["NN_U0002", "NN_U0021", "NN_U0022", "NN_U0023", "NN_U0026"]),
    ("Control Configuration Y button", "MenOptionControlUp0001", &["NN_U0003", "NN_U0010", "NN_U0011", "NN_U0012", "NN_U0024"]),
    ("Control Configuration X button", "MenOptionControlUp0001", &["NN_U0004", "NN_U0017", "NN_U0018", "NN_U0019", "NN_U0020"]),
    ("Reticle/Camera arrows", "MenOptionControlUp0002", &["NN_U0003"]),
    ("Reticle/Camera picture", "MenOptionControlUp0002", &[]),
    ("Autofire picture", "MenOptionControlUp0003", &[]),
    ("Autofire scythe", "MenOptionControlUp0003", &["NN_U0001"]),
    ("Autofire reticle", "MenOptionControlUp0003", &["target", "target_00", "target_01", "target_02", "target_03"]),
    ("Guide Arrow picture", "MenOptionControlUp0004", &[]),
    ("Guide Arrow bubble", "MenOptionControlUp0004", &["Fukidasi", "hatena", "bikkuri", "onpu", "ppika"]),
    ("Guide Arrow arrows", "MenOptionControlUp0004", &["allow1", "allow2", "houkou"]),
    ("Back picture", "MenOptionControlUp0005", &[]),
    ("Try It! picture", "MenOptionControlUp0006", &[]),
    ("More Controls picture", "MenOptionControlUp0007", &[]),
    ("More Controls plus marks", "MenOptionControlUp0007", &["plus", "plus1", "NN_U00018"]),
    ("Aim Assist Reaper", "MenOptionControlUp0008", &["NN_U0000", "NN_U0002"]),
    ("Aim Assist picture", "MenOptionControlUp0008", &[]),
    ("Aim Assist reticle", "MenOptionControlUp0008", &["target", "target1", "targetSH", "targetSH1", "targetSH2"]),
    ("Shot Homing Reaper", "MenOptionControlUp0009", &["NN_U0000", "NN_U0001", "NN_U0002", "NN_U0003"]),
    ("Shot Homing picture", "MenOptionControlUp0009", &[]),
    ("Shot Homing effects", "MenOptionControlUp0009", &["NN_U00014", "NN_U00015", "edff", "edff1", "renge"]),
    ("Page title", "MenOptionControlUp0000", &["PN_U0003"]),
    ("Title gears", "MenOptionControlUp0000", &["NN_U00058", "NN_U00060", "NN_U00059", "NN_U0009"]),
];
const RETICLE_CAMERA_TOP: &[TopLayer] = &[
    ("Paper background", "MenOptionCtlTpnUp0000", &["NN_U1000"]),
    ("Corner flourish", "MenOptionCtlTpnUp0000", &["NN_U0100"]),
    ("Lower ornaments", "MenOptionCtlTpnUp0000", &["NN_U0005"]),
    ("Paper lines", "MenOptionCtlTpnUp0000", &["NN_U0001"]),
    ("Paper wash", "MenOptionCtlTpnUp0000", &["NN_U0002"]),
    ("Big gear", "MenOptionCtlTpnUp0000", &["NN_U00010"]),
    ("Top-right thorns", "MenOptionCtlTpnUp0000", &["NN_U0000"]),
    ("Left leaves", "MenOptionCtlTpnUp0000", &["NN_U0004", "PN_U0004"]),
    ("Far-left leaves", "MenOptionCtlTpnUp0000", &["PN_U0005"]),
    ("Right thorns", "MenOptionCtlTpnUp0000", &["PN_U0001"]),
    ("Right leaves", "MenOptionCtlTpnUp0000", &["PN_U0000"]),
    ("Ornaments", "MenOptionCtlTpnUp0000", &[]),
    ("Air and Land Battle arrows", "MenOptionCtlTpnUp0001", &["NN_U0003"]),
    ("Air and Land Battle picture", "MenOptionCtlTpnUp0001", &[]),
    ("Back picture", "MenOptionCtlTpnUp0003", &[]),
    ("Page title", "MenOptionCtlTpnUp0000", &["PN_U0003"]),
    ("Title gears", "MenOptionCtlTpnUp0000", &["NN_U00058", "NN_U00060", "NN_U00059", "NN_U0009"]),
];
const SUBTITLES_TOP: &[TopLayer] = &[
    ("Picture", "MenOptionOtherCaptionUp0001", &[]),
];
const VOLUME_TOP: &[TopLayer] = &[
    ("Paper background", "MenOptionSoundUp0000", &["NN_U1000"]),
    ("Corner flourish", "MenOptionSoundUp0000", &["NN_U0100"]),
    ("Lower ornaments", "MenOptionSoundUp0000", &["NN_U0005"]),
    ("Paper lines", "MenOptionSoundUp0000", &["NN_U0001"]),
    ("Paper wash", "MenOptionSoundUp0000", &["NN_U0002"]),
    ("Big gear", "MenOptionSoundUp0000", &["NN_U00010"]),
    ("Top-right thorns", "MenOptionSoundUp0000", &["NN_U0000"]),
    ("Left leaves", "MenOptionSoundUp0000", &["NN_U0004", "PN_U0004"]),
    ("Far-left leaves", "MenOptionSoundUp0000", &["PN_U0005"]),
    ("Right thorns", "MenOptionSoundUp0000", &["PN_U0001"]),
    ("Right leaves", "MenOptionSoundUp0000", &["PN_U0000"]),
    ("Ornaments", "MenOptionSoundUp0000", &[]),
    ("Gramophone horn", "MenOptionSoundUp0001", &["NN_U0003"]),
    ("Gramophone arm", "MenOptionSoundUp0001", &["NN_U0002"]),
    ("Volume sliders picture", "MenOptionSoundUp0001", &[]),
    ("Gramophone record", "MenOptionSoundUp0001", &["NN_U0006", "NN_U0007", "NN_U0008"]),
    ("Gramophone notes", "MenOptionSoundUp0001", &["NN_U0004", "NN_U0005"]),
    ("Music Gallery picture", "MenOptionSoundUp0002", &[]),
    ("Back picture", "MenOptionSoundUp0003", &[]),
    ("Page title", "MenOptionSoundUp0000", &["PN_U0003"]),
    ("Title gears", "MenOptionSoundUp0000", &["NN_U00058", "NN_U00060", "NN_U00059", "NN_U0009"]),
];
const PROFILE_TOP: &[TopLayer] = &[
    ("Paper background", "MenOptionTopUp0000", &["NN_U1000"]),
    ("Corner flourish", "MenOptionTopUp0000", &["NN_U0100"]),
    ("Lower ornaments", "MenOptionTopUp0000", &["NN_U0005"]),
    ("Paper lines", "MenOptionTopUp0000", &["NN_U0001"]),
    ("Paper wash", "MenOptionTopUp0000", &["NN_U0002"]),
    ("Big gear", "MenOptionTopUp0000", &["NN_U00010"]),
    ("Top-right thorns", "MenOptionTopUp0000", &["NN_U0000"]),
    ("Left leaves", "MenOptionTopUp0000", &["NN_U0004", "PN_U0004"]),
    ("Far-left leaves", "MenOptionTopUp0000", &["PN_U0005"]),
    ("Right thorns", "MenOptionTopUp0000", &["PN_U0001"]),
    ("Right leaves", "MenOptionTopUp0000", &["PN_U0000"]),
    ("Ornaments", "MenOptionTopUp0000", &[]),
    ("Profile left wing", "MenOptionNameUp0001", &["NN_U0001"]),
    ("Profile right wing", "MenOptionNameUp0001", &["NN_U0004"]),
    ("Profile torso", "MenOptionNameUp0001", &["NN_U0003"]),
    ("Profile picture", "MenOptionNameUp0001", &[]),
    ("Profile laurel", "MenOptionNameUp0001", &["NN_U0002"]),
    ("Back picture", "MenOptionNameUp0002", &[]),
    ("Page title", "MenOptionTopUp0000", &["PN_U00035"]),
    ("Title gears", "MenOptionTopUp0000", &["NN_U00058", "NN_U00060", "NN_U00059", "NN_U0009"]),
    ("Book", "MenOptionNameUp0001", &["Book01"]),
];
/// Profile Yes/No's and Birthday Entry's file card, split as File Select's
/// backdrop is: the same model. "Ornaments" is the black card behind the
/// words with the file's numeral and its green ring, which must be drawn in
/// one pass: the numeral's green fill only shows through the ring it is
/// masked by. The red box is behind the field being entered.
const PROFILE_CHOICE_TOP: &[TopLayer] = &[
    ("Paper background", "MenSelFileUp0001", &["NN_U0000"]),
    ("Paper lines", "MenSelFileUp0001", &["NN_U0001"]),
    ("Paper wash", "MenSelFileUp0001", &["NN_U0002"]),
    ("Coloured ribbons", "MenSelFileUp0001", &["NN_U0004", "NN_U0010"]),
    ("Coloured crest", "MenSelFileUp0001", &["NN_U0009"]),
    ("Feather decoration", "MenSelFileUp0001", &["NN_U0007"]),
    ("Ground", "MenSelFileUp0001", &["NN_U0003"]),
    ("Top-left decoration", "MenSelFileUp0001", &["NN_U0005"]),
    ("Bottom-right decoration", "MenSelFileUp0001", &["NN_U0006"]),
    ("Right-edge decoration", "MenSelFileUp0001", &["NN_U0007_1"]),
    ("Ornaments", "MenSelFileUp0001", &[]),
    ("Zodiac sign", "MenSelFileUp0001", &["NN_B0004"]),
    ("Red box", "MenSelFileUp0002", &[]),
];
/// Birthday Entry's Controls, cut from its one bottom mesh
/// (`MenSelnameBt0003`, whose atlas bakes the tan panel around them): the
/// month's and the day's columns (arrows and number), Cancel and Confirm.
/// Cut apart, the tan between them and the "Birthday:" label are left out.
const BIRTHDAY: &[(&str, [f32; 4])] = &[
    ("MenSelnameBt0003", [85.0, 40.0, 65.0, 138.0]),
    ("MenSelnameBt0003", [170.0, 40.0, 66.0, 138.0]),
    ("MenSelnameBt0003", [0.0, 208.0, 120.0, 32.0]),
    ("MenSelnameBt0003", [200.0, 208.0, 120.0, 32.0]),
];
const SPOTPASS_TOP: &[TopLayer] = &[
    ("Paper background", "MenOptionTopUp0000", &["NN_U1000"]),
    ("Corner flourish", "MenOptionTopUp0000", &["NN_U0100"]),
    ("Lower ornaments", "MenOptionTopUp0000", &["NN_U0005"]),
    ("Paper lines", "MenOptionTopUp0000", &["NN_U0001"]),
    ("Paper wash", "MenOptionTopUp0000", &["NN_U0002"]),
    ("Big gear", "MenOptionTopUp0000", &["NN_U00010"]),
    ("Top-right thorns", "MenOptionTopUp0000", &["NN_U0000"]),
    ("Left leaves", "MenOptionTopUp0000", &["NN_U0004", "PN_U0004"]),
    ("Far-left leaves", "MenOptionTopUp0000", &["PN_U0005"]),
    ("Right thorns", "MenOptionTopUp0000", &["PN_U0001"]),
    ("Right leaves", "MenOptionTopUp0000", &["PN_U0000"]),
    ("Ornaments", "MenOptionTopUp0000", &[]),
    ("Page title", "MenOptionTopUp0000", &["PN_U00035"]),
    ("Title gears", "MenOptionTopUp0000", &["NN_U00058", "NN_U00060", "NN_U00059", "NN_U0009"]),
    ("SpotPass seeds", "MenOptionOtherUp0005", &["tane", "tane1", "tane2"]),
    ("SpotPass sprout", "MenOptionOtherUp0005", &["hkr000", "hkr01"]),
    ("Picture", "MenOptionOtherUp0005", &[]),
];
/// The Arms Altar: the hall, its ink frame and the outlined Control's picture.
/// Fuse Weapons' sparkles are a particle model of their own.
const ALTAR_TOP: &[TopLayer] = &[
    ("Hall", "MenAlterUp0000", &["NN_U0100"]),
    ("Side curtains", "MenAlterUp0000", &["NN_U0000"]),
    ("Top vines", "MenAlterUp0000", &["NN_U0024"]),
    ("Left leaves", "MenAlterUp0000", &["NN_U0018"]),
    ("Top-right leaves", "MenAlterUp0000", &["NN_U0019"]),
    ("Bottom-right leaves", "MenAlterUp0000", &["NN_U0020"]),
    ("Ink frame", "MenAlterUp0000", &[]),
    ("Redeem Hearts beam", "MenAlterUp0001", &["NN_U0005"]),
    ("Redeem Hearts ring", "MenAlterUp0001", &["circl2"]),
    ("Redeem Hearts left blade", "MenAlterUp0001", &["LswordN"]),
    ("Redeem Hearts right blade", "MenAlterUp0001", &["RswordN1"]),
    ("Redeem Hearts picture", "MenAlterUp0001", &[]),
    ("Fuse Weapons outer swirl", "MenAlterUp0002", &["NN_U00013"]),
    ("Fuse Weapons inner swirl", "MenAlterUp0002", &["NN_U00014"]),
    ("Fuse Weapons picture", "MenAlterUp0002", &[]),
    ("Convert to Hearts rings", "MenAlterUp0003", &["circl", "circl1"]),
    ("Convert to Hearts picture", "MenAlterUp0003", &[]),
    ("Convert to Hearts hearts", "MenAlterUp0003", &["heart", "heart1", "heart2"]),
    ("Gear rings", "MenAlterUp0004", &["NN_U0003", "NN_U00015", "NN_U00016", "NN_U00017"]),
    ("Gear left blade", "MenAlterUp0004", &["LswordN"]),
    ("Gear picture", "MenAlterUp0004", &[]),
    ("Back picture", "MenAlterUp0005", &[]),
    ("Fuse Weapons picture", "PtcCmnMenuAlterMix", &[]),
    ("Redeem Hearts title", "MenAlterUp0001", &["NN_U0000"]),
    ("Fuse Weapons title", "MenAlterUp0002", &["NN_U001"]),
    ("Convert to Hearts title", "MenAlterUp0003", &["NN_U0000"]),
    ("Gear title", "MenAlterUp0004", &["NN_U0000"]),
];
/// Redeem Hearts' card by model.
const REDEEM_TOP: &[TopLayer] = &[
    ("Paper background", "MenAlterbuyUp0100", &[]),
    ("Showcase weapon shadow", "MenAlterbuyUp0101", &["NN_U0004"]),
    ("Weapon showcase", "MenAlterbuyUp0101", &[]),
    ("Showcase emblem", "MenAlterbuyUp0101", &["NN_U0000"]),
    ("Showcase board", "MenAlterbuyUp0101", &["NN_U0007", "NN_U0008"]),
    ("Showcase stats card", "MenAlterbuyUp0101", &["NN_U0009"]),
    ("Hearts", "MenAlterbuyUp0102", &[]),
    ("Price tag", "MenAlterbuyUp0103", &[]),
    ("Back arrow", "MenAlterbuyUp0104", &[]),
];
/// Convert to Hearts' card by model.
const CONVERT_TOP: &[TopLayer] = &[
    ("Paper background", "MenAltersoldUp0100", &[]),
    ("Shadow of the weapon", "MenAltersoldUp0101", &["NN_U0002"]),
    ("Weapon", "MenAltersoldUp0101", &[]),
    ("Category emblem", "MenAltersoldUp0101", &["NN_U0000"]),
    ("Description board", "MenAltersoldUp0101", &["NN_U0004", "NN_U0009"]),
    ("Stats card", "MenAltersoldUp0101", &["NN_U0003"]),
    ("Value card", "MenAltersoldUp0103", &[]),
    ("Heart bar", "MenAltersoldUp0104", &[]),
    ("Arrow 1", "MenAltersoldUp0104", &["NN_U0001"]),
    ("Arrow 2", "MenAltersoldUp0104", &["NN_U0002"]),
    ("Arrow 3", "MenAltersoldUp0104", &["NN_U0003"]),
    ("Heart value", "MenAltersoldUp0104", &["NN_U0004", "NN_U00010"]),
    ("Heart cup", "MenAltersoldUp0104", &["HeartmakerM", "IklsM", "red"]),
    ("Heart total", "MenAltersoldUp0105", &[]),
    ("Bonus board", "MenAltersoldUp0106", &[]),
];
/// Armory Categories: paper, category emblem, weapon shadow, weapon.
const CATEGORIES_TOP: &[TopLayer] = &[
    ("Paper background", "MenEquipUp0100", &[]),
    ("Hint bar", "MenEquipUp0100", &["nn_b0001"]),
    ("Category emblem", "MenEquipUp0101", &["NN_U0000"]),
    ("Weapon shadow", "MenEquipUp0101", &["NN_U0002"]),
    ("Weapon", "MenEquipUp0101", &["NN_U0001"]),
    ("Back arrow", "MenEquipUp0003", &[]),
];
/// Practice Range: paper, emblem, arrows and the outlined Control's picture
/// with its title.
const PRACTICE_TOP: &[TopLayer] = &[
    ("Paper background", "MenTrymissionUp0000", &["NN_U0000"]),
    ("Emblem", "MenTrymissionUp0000", &["NN_U0001", "NN_U0003"]),
    ("Arrows", "MenTrymissionUp0000", &["NN_U0002"]),
    ("Land Battle picture", "MenTrymissionUp0002", &[]),
    ("Land Battle arrow", "MenTrymissionUp0002", &["NN_U0002"]),
    ("Land Battle target", "MenTrymissionUp0002", &["NN_U0003"]),
    ("Air Battle picture", "MenTrymissionUp0001", &[]),
    ("Air Battle shot", "MenTrymissionUp0001", &["NN_U0001"]),
    ("Back picture", "MenTrymissionUp0005", &[]),
    ("Gear picture", "MenTrymissionUp0003", &[]),
    ("Gear weapon", "MenTrymissionUp0003", &["NN_U0001"]),
    ("Gear weapon 2", "MenTrymissionUp0003", &["NN_U0002", "NN_U0002a", "NN_U0002b"]),
    ("Gear weapon 3", "MenTrymissionUp0003", &["NN_U0003", "NN_U0004", "NN_U0004a", "NN_U0004b"]),
    ("Land Battle title", "MenTrymissionUp0002", &["NN_U0022"]),
    ("Air Battle title", "MenTrymissionUp0001", &["NN_U0004"]),
    ("Gear title", "MenTrymissionUp0003", &["NN_U0022"]),
];
/// Treasure Hunt: frame, Palutena, description paper, Power bar and reward icon.
const TREASURE_TOP: &[TopLayer] = &[
    ("Frame", "MenStockroomUp0000", &[]),
    ("Reward icon", "MenStockroomUp0014", &["NN_U0000"]),
    ("Description paper", "MenStockroomUp0002", &[]),
    ("Power bar", "MenStockroomUp0001", &[]),
    ("Title frame", "MenStockroomUp0001", &["NN_U0000"]),
    ("Reward icon backing", "MenStockroomUp0014", &[]),
];
/// The Vault: background, ornaments, the title and the outlined Control's picture.
const VAULT_TOP: &[TopLayer] = &[
    ("Paper background", "MenCollectionTopUp0000", &["back_00"]),
    ("Backdrop chest and key", "MenCollectionTopUp0000", &["box"]),
    ("Backdrop left leaves", "MenCollectionTopUp0000", &["Lkage"]),
    ("Backdrop right leaves", "MenCollectionTopUp0000", &["Rkage"]),
    ("Backdrop left vine", "MenCollectionTopUp0000", &["Lkazari"]),
    ("Backdrop right vine", "MenCollectionTopUp0000", &["Rkazari"]),
    ("Backdrop notes", "MenCollectionTopUp0000", &["onpu"]),
    ("Ornaments", "MenCollectionTopUp0000", &[]),
    ("Idols picture", "MenCollectionTopUp0001", &[]),
    ("Idols wing", "MenCollectionTopUp0001", &["NN_U0015"]),
    ("Title chest", "MenCollectionTopUp0005", &["mesh0"]),
    ("Hint bar", "MenCollectionTopUp0005", &["mesh3"]),
    ("Title flourish", "MenCollectionTopUp0005", &["mesh4"]),
    ("Page title", "MenCollectionTopUp0005", &[]),
    ("Music Gallery picture", "MenCollectionTopUp0002", &[]),
    ("Music Gallery note", "MenCollectionTopUp0002", &["mesh1"]),
    ("Records picture", "MenCollectionTopUp0003", &[]),
    ("Records quill", "MenCollectionTopUp0003", &["mesh1"]),
    ("Back picture", "MenCollectionTopUp0004", &[]),
    ("Power Portrait picture", "MenCollectionTopUp0007", &[]),
    ("Power Portrait panel 2", "MenCollectionTopUp0007", &["panel02"]),
    ("Power Portrait panel 3", "MenCollectionTopUp0007", &["panel03"]),
    ("Power Portrait panel 4", "MenCollectionTopUp0007", &["panel04"]),
    ("Offering picture", "MenCollectionTopUp0008", &[]),
    ("Offering hearts", "MenCollectionTopUp0008", &["NN_U8002", "NN_U8003", "NN_U8004"]),
    ("Idol Toss picture", "MenCollectionTopUp0009", &[]),
    ("Idol Toss top shell", "MenCollectionTopUp0009", &["NN_U9002"]),
    ("Idol Toss sparks", "MenCollectionTopUp0009", &["NN_U9003", "NN_U9004"]),
    ("AR Cards picture", "MenCollectionTopUp0010", &[]),
    ("AR Cards figure", "MenCollectionTopUp0010", &["pit_10"]),
    ("AR Cards wing", "MenCollectionTopUp0010", &["hane_10"]),
];
/// The Vault's Music Gallery (MENUID 38; `trace/musicgallery.state`),
/// top back to front: the Vault's shared backdrop, Palutena's figure, and
/// the emblem under the title with the track box (one model). The title's
/// words stay with the Details card.
const MUSIC_GALLERY_TOP: &[TopLayer] = &[
    ("Backdrop", "MenCollectionTopUp0000", &[]),
    ("Backdrop chest and key", "MenCollectionTopUp0000", &["box"]),
    ("Backdrop left leaves", "MenCollectionTopUp0000", &["Lkage"]),
    ("Backdrop right leaves", "MenCollectionTopUp0000", &["Rkage"]),
    ("Backdrop left vine", "MenCollectionTopUp0000", &["Lkazari"]),
    ("Backdrop right vine", "MenCollectionTopUp0000", &["Rkazari"]),
    ("Backdrop notes", "MenCollectionTopUp0000", &["onpu"]),
    ("Figure", "MenColSdtstMusicUp0001", &[]),
    ("Hint bar", "MenColSdtstMusicUp0002", &["mesh7"]),
    ("Track box", "MenColSdtstMusicUp0002", &[]),
    ("Title icon", "MenColSdtstMusicUp0002", &["mesh4", "mesh5", "mesh6"]),
    ("Title flourish", "MenColSdtstMusicUp0002", &["mesh8"]),
    ("Page title", "MenColSdtstMusicUp0002", &["mesh9"]),
];

/// The Music Gallery's page reaches past the bottom screen on both sides,
/// so it is a node layer, cut at its box.
const MUSIC_GALLERY_BOTTOM: &[TopLayer] = &[
    ("Background", "MenColSdtstMusicBt0100", &[]),
];

/// The Music Gallery's bottom Board with native boxes, back to front: the
/// page (with the clef strip), the Track List's Rows, their Cursor and play
/// mark, the List's top and bottom fades, the Scroll bar, then Back.
const MUSIC_GALLERY: &[(&str, [f32; 4])] = &[
    ("Background", [0.0, 0.0, 320.0, 240.0]),
    ("MenColSdtstMusicBt0103", [46.0, 0.0, 248.0, 240.0]),
    ("MenColSdtstMusicBt0104", [46.0, 0.0, 248.0, 240.0]),
    ("MenColSdtstMusicBt0105", [46.0, 0.0, 248.0, 240.0]),
    ("MenCmnScbar", [294.0, 0.0, 26.0, 240.0]),
    ("MenColViewerBt9999", [0.0, 196.0, 46.0, 44.0]),
];

/// The Vault's Offering (MENUID 48; `trace/offering.state`), top back to
/// front: the sky (`MenColGifUp0000`), Palutena (`BosPalu00`) and the
/// offered hearts' bar.
const OFFERING_TOP: &[TopLayer] = &[
    ("Sky", "MenColGifUp0000", &[]),
    ("Sky beams", "MenColGifUp0000", &["NN_U0001", "NN_U0007"]),
    ("Sky rainbow", "MenColGifUp0000", &["NN_U0004"]),
    ("Sky halo", "MenColGifUp0000", &["cir", "cir1"]),
    ("Sky light", "MenColGifUp0000", &["NN_U0005", "NN_U0006"]),
    ("Palutena", "BosPalu00", &[]),
    ("Heart bar", "MenColGifUp0002", &[]),
];

/// The Offering's backdrop, `MenCmnBg0000`, reaches far past the bottom
/// screen, so it is a node layer, cut at its box.
const OFFERING_BOTTOM: &[TopLayer] = &[
    ("Background", "MenCmnBg0000", &[]),
];

/// The Offering's bottom Board with native boxes, back to front: the
/// backdrop, the scale with its dial and reels (`MenColGifBt0002`, which
/// keeps its depth test), the reels' digits, OFFER, then Back.
const OFFERING: &[(&str, [f32; 4])] = &[
    ("Background", [0.0, 0.0, 320.0, 240.0]),
    ("MenColGifBt0002", [0.0, 0.0, 320.0, 240.0]),
    ("MenColGifBt0003", [0.0, 0.0, 320.0, 240.0]),
    ("MenColGifBt0004", [0.0, 0.0, 320.0, 240.0]),
    ("CmnBack0000", [0.0, 190.0, 60.0, 50.0]),
];

/// The Vault's Records (MENUID 36; `trace/records.state`), top back to
/// front: the Vault's shared backdrop, the quill and paper, the emblem
/// under the title. `MenCollectionTopUp0004` draws nothing on this page.
const RECORDS_TOP: &[TopLayer] = &[
    ("Backdrop", "MenCollectionTopUp0000", &[]),
    ("Backdrop chest and key", "MenCollectionTopUp0000", &["box"]),
    ("Backdrop left leaves", "MenCollectionTopUp0000", &["Lkage"]),
    ("Backdrop right leaves", "MenCollectionTopUp0000", &["Rkage"]),
    ("Backdrop left vine", "MenCollectionTopUp0000", &["Lkazari"]),
    ("Backdrop right vine", "MenCollectionTopUp0000", &["Rkazari"]),
    ("Backdrop notes", "MenCollectionTopUp0000", &["onpu"]),
    ("Picture", "MenCollectionTopUp0003", &[]),
    ("Quill", "MenCollectionTopUp0003", &["mesh1"]),
    ("Up0004", "MenCollectionTopUp0004", &[]),
    ("Emblem", "MenCollectionTopUp0005", &[]),
    ("Hint bar", "MenCollectionTopUp0005", &["mesh3"]),
    ("Title flourish", "MenCollectionTopUp0005", &["mesh4"]),
    ("Page title", "MenCollectionTopUp0005", &["mesh5"]),
];

/// The Records page, the List's frame (its section bars run hundreds of
/// pixels past both sides) and the fades reach past the bottom screen, so
/// they are node layers, cut at their boxes.
const RECORDS_BOTTOM: &[TopLayer] = &[
    ("Background", "MenColRecordBt0001", &[]),
    ("Frame", "MenColRecordBt0000", &[]),
    ("Fades", "MenColRecordBt0005", &[]),
];

/// The Records bottom Board with native boxes, back to front: the page,
/// the frame, the section header, one model per Row (they carry the
/// words), the Cursor, the List's fades, the Scroll bar's section marks,
/// then Back.
const RECORDS: &[(&str, [f32; 4])] = &[
    ("Background", [0.0, 0.0, 320.0, 240.0]),
    ("Frame", [0.0, 0.0, 320.0, 240.0]),
    ("MenColRecordBt0002", [0.0, 0.0, 296.0, 240.0]),
    ("MenColRecordBt0003", [0.0, 0.0, 296.0, 240.0]),
    ("MenColRecordBt0004", [0.0, 0.0, 296.0, 240.0]),
    ("Fades", [0.0, 0.0, 320.0, 240.0]),
    ("MenColRecordBt0006", [296.0, 0.0, 24.0, 240.0]),
    ("CmnBack0000", [0.0, 200.0, 60.0, 40.0]),
];

/// I'm Finished! (MENUID 51, `trace/finished.state`), shown when Pit
/// falls: top back to front, the backdrop, the title banner, then the
/// score card (score, hearts acquired, loot), whose words are the Details
/// card's.
const IM_FINISHED_TOP: &[TopLayer] = &[
    ("Backdrop", "MenContinueUp0000", &[]),
    ("Title plate", "MenContinueUp0001", &["yarare_base"]),
    ("Title", "MenContinueUp0001", &["yarare", "yarare_base"]),
    ("Score card", "MenContinueUp0001", &[]),
    ("Card lines", "MenContinueUp0001", &["sen"]),
    ("Heart icon", "MenContinueUp0001", &["heart", "heartFukuro"]),
    ("Loot icon", "MenContinueUp0001", &["takaraBox"]),
];

/// I'm Finished!'s bottom, back to front: the plane behind, the pot (its
/// water is the particle model), the heart tags, the intensity card, and
/// the choices with their Cursor.
const IM_FINISHED_BOTTOM: &[TopLayer] = &[
    ("Background", "MenContinueBt0005", &[]),
    ("Cauldron", "MenContinueBt0001", &["KamaM", "OyuN", "pPlane1"]),
    ("Hearts", "MenContinueBt0001", &["kama_heart", "heart_base", "lostheart_base"]),
    ("Intensity", "MenContinueBt0001", &["base", "exe", "honki", "honkido", "Left", "Right"]),
    ("Choices", "MenContinueBt0004", &[]),
];

/// I'm Finished!'s bottom Board with native boxes. The pot, its heart
/// tags and the intensity card share the box around all three (the tags
/// reach past the screen's left edge), so the same placement keeps them
/// together at any width; the pot's `pPlane1` (its glow as Pit continues)
/// is drawn whole with it.
const IM_FINISHED: &[(&str, [f32; 4])] = &[
    ("Background", [0.0, 0.0, 320.0, 240.0]),
    ("Cauldron", IM_FINISHED_POT),
    ("PtcCmnMenuKamaMizu", IM_FINISHED_POT),
    ("Hearts", IM_FINISHED_POT),
    ("Intensity", IM_FINISHED_POT),
    ("Choices", [10.0, 134.0, 284.0, 100.0]),
];
const IM_FINISHED_POT: [f32; 4] = [-30.0, 0.0, 350.0, 135.0];

/// Chapter Results (MENUID 34, `MenOnlineRsltte*`): the results after a
/// chapter, then each reward with Take. Probed from save state 9 (weapon
/// reward pages) and `menus.json` (`340`). `MenOnlineRsltteUp0001` splits
/// into paper (`bg_play`) and side ornaments (`kazari`); `Up0003` is the
/// weapon reward picture (`NN_U3001`, `NN_U9003`); `Up0002`, `Up0008`,
/// `Up0009` and `Up0010` are the online results models; `Results board`
/// keeps `Up0011` and any unowned rest.
const RESULTS_TOP: &[TopLayer] = &[
    ("Paper background", "MenOnlineRsltteUp0001", &["bg_play", "kazari"]),
    ("Side ornaments", "MenOnlineRsltteUp0001", &["kazari"]),
    ("Special background", "MenOnlineRsltteUp0002", &["bg_special", "spark_02", "waku"]),
    ("Weapon picture", "MenOnlineRsltteUp0003", &["NN_U3001", "NN_U9003"]),
    ("Team results board", "MenOnlineRsltteUp0008", &["NN_U8001", "NN_U8003", "baseWaku1", "base_win1", "killBase", "killMark", "pointBase", "wing_black", "wing_white", "wing_win"]),
    ("Player results board", "MenOnlineRsltteUp0009", &["NN_U9001", "base", "killMark", "nameBase", "pBase", "pasted__base1"]),
    ("Help bar", "MenOnlineRsltteUp0010", &["help"]),
    ("Results board", "MenOnlineRsltteUp*", &[]),
    ("Name bar", "MenOnlineRsltteUp0006", &["MN_U6001", "nameBase"]),
    ("Seal", "MenOnlineRsltteUp0007", &["hanko", "hanko2"]),
    ("Reward icon", "MenOnlineRsltteUp0005", &["NN_U5002"]),
];

/// Chapter Results' bottom, back to front; the score board's models are the
/// rest of `MenOnlineRsltteBt*`. The named parts list their nodes so the
/// prefix owner, earlier in the table, does not take them. A weapon's
/// reward page adds the heart chip and Convert to Hearts (`Bt0014`).
const RESULTS_BOTTOM: &[TopLayer] = &[
    ("Background", "MenOnlineRsltteBt0000", &["back", "kazari", "moyou"]),
    ("Results board", "MenOnlineRsltteBt*", &[]),
    ("Message bar", "MenOnlineRsltteBt0008", &["bace2", "base2"]),
    ("Message", "MenOnlineRsltteBt0010", &["MN_B1010"]),
    ("Take", "MenOnlineRsltteBt0001", &["base", "cursor"]),
    ("Window", "MenCmnWindowBt0000", &[]),
    ("Heart chip", "MenOnlineRsltteBt0014", &["base15", "heart", "fukuro"]),
    ("Convert to Hearts", "MenOnlineRsltteBt0014", &["base", "cursor"]),
];

/// Chapter Results' bottom Board with native boxes. Message bar and
/// Message cover a weapon's whole stats card (native y 0..120), not only a
/// Power's shorter bar; the heart chip carries its own words (+270).
const RESULTS: &[(&str, [f32; 4])] = &[
    ("Background", [0.0, 0.0, 320.0, 240.0]),
    ("Results board", [0.0, 0.0, 320.0, 240.0]),
    ("Message bar", [8.0, 0.0, 304.0, 124.0]),
    ("Message", [8.0, 0.0, 304.0, 124.0]),
    ("Take", [176.0, 196.0, 116.0, 44.0]),
    ("Window", [0.0, 0.0, 320.0, 240.0]),
    ("Heart chip", [28.0, 166.0, 116.0, 36.0]),
    ("Convert to Hearts", [32.0, 202.0, 112.0, 36.0]),
];
/// Idol Toss's top screen (both rows): the backdrop (the sky and rays in a
/// reveal) and the new Idol (`Dol*`), drawn only while it is revealed.
/// `MenColVisionUp0003` is the return picture, shown while Back is outlined;
/// `...Up0001` and `...Up0004` drew nothing idle, on Back or in a reveal.
const IDOL_TOSS_TOP: &[TopLayer] = &[
    ("Backdrop", "MenColVisionUp0000", &[]),
    ("Light beam", "MenColVisionUp0000", &["pPlane1"]),
    ("Tower", "MenColVisionUp0000", &["NN_B0008"]),
    ("Hanging tower", "MenColVisionUp0000", &["NN_B0009"]),
    ("Left vine", "MenColVisionUp0000", &["polySurface1"]),
    ("Corner ivy", "MenColVisionUp0000", &["NN_B0007"]),
    ("Back arrow", "MenColVisionUp0003", &[]),
    ("Idol", "Dol*", &[]),
];
/// Redeem Hearts' bottom Board, back to front, with native boxes: the
/// backdrops, the weapon list, its icons and Cursor, the header, Back and
/// the Buy dialog.
const REDEEM: &[(&str, [f32; 4])] = &[
    ("MenAlterbuyBt0100", [0.0, 0.0, 320.0, 240.0]),
    ("MenAlterbuyBt0101", [0.0, 0.0, 320.0, 240.0]),
    ("MenAlterbuyBt0120", [0.0, 22.0, 320.0, 170.0]),
    ("MenAlterbuyBt0131", [0.0, 22.0, 320.0, 170.0]),
    ("MenAlterbuyBt0125", [0.0, 22.0, 320.0, 170.0]),
    ("MenAlterbuyBt0123", [0.0, 0.0, 320.0, 22.0]),
    ("MenAlterbuyBt8888", [0.0, 0.0, 320.0, 240.0]),
    ("MenAlterbuyBt9999", [0.0, 190.0, 60.0, 50.0]),
    ("MenAlterbuyBt0130", [0.0, 0.0, 320.0, 240.0]),
];
/// Convert to Hearts' bottom Board, as Redeem Hearts', with its scroll bar.
const CONVERT: &[(&str, [f32; 4])] = &[
    ("MenAltersoldBt0100", [0.0, 0.0, 320.0, 240.0]),
    ("MenAltersoldBt0101", [0.0, 0.0, 320.0, 240.0]),
    ("MenAltersoldBt0120", [0.0, 22.0, 320.0, 170.0]),
    ("MenAltersoldBt0124", [0.0, 22.0, 320.0, 170.0]),
    ("MenAltersoldBt0121", [0.0, 22.0, 320.0, 170.0]),
    ("MenAltersoldBt0125", [0.0, 22.0, 320.0, 170.0]),
    ("MenAltersoldBt0132", [296.0, 22.0, 24.0, 170.0]),
    ("MenAltersoldBt0123", [0.0, 0.0, 320.0, 22.0]),
    ("MenAltersoldBt9999", [0.0, 190.0, 60.0, 50.0]),
    ("MenAltersoldBt0130", [0.0, 0.0, 320.0, 240.0]),
];
/// Treasure Hunt's bottom, one part per model: tile board, the
/// tiles, feathers, Back and the reward dialog. The board's pieces share
/// the whole screen's box so they stay together until moved. The bottom's
/// backdrop (`MenStockroomBt0000`, with a black matte and a red block
/// off its edges) is left out, as the other hubs' backdrops are.
const TREASURE: &[(&str, [f32; 4])] = &[
    ("MenStockroomBt0001", [0.0, 0.0, 320.0, 240.0]),
    ("MenStockroomBt0021", [0.0, 0.0, 320.0, 240.0]),
    ("MenStockroomBt0003", [0.0, 0.0, 320.0, 240.0]),
    ("MenStockroomBt0002", [284.0, 0.0, 36.0, 80.0]),
    ("MenStockroomBt0004", [0.0, 0.0, 320.0, 240.0]),
    ("MenStockroomBt9999", [0.0, 196.0, 50.0, 44.0]),
    ("MenStockroomBt0010", [0.0, 0.0, 320.0, 240.0]),
    ("MenCmnWindowBt0000", [0.0, 0.0, 320.0, 240.0]),
];
const MAIN: &[(&str, [f32; 4])] = &[
    ("MenTopBt0000", [260.0, 178.0, 60.0, 62.0]),
    ("MenTopBt0002", [120.0, 82.0, 200.0, 98.0]),
    ("MenTopBt0003", [0.0, 82.0, 130.0, 98.0]),
    ("MenTopBt0004", [198.0, 0.0, 122.0, 86.0]),
    ("MenTopBt0005", [40.0, 176.0, 188.0, 64.0]),
    ("MenTopBt0006", [4.0, 190.0, 62.0, 50.0]),
    ("MenTopBt0007", [220.0, 178.0, 50.0, 62.0]),
    ("MenTopBt0001", [0.0, 0.0, 210.0, 100.0]),
];
const OPTIONS: &[(&str, [f32; 4])] = &[
    ("MenOptionTopBt0001", [58.0, 0.0, 262.0, 104.0]),
    ("MenOptionTopBt0002", [0.0, 78.0, 266.0, 102.0]),
    ("MenOptionTopBt0003", [100.0, 148.0, 220.0, 92.0]),
    ("MenOptionTopBt9999", [0.0, 198.0, 50.0, 42.0]),
];
const OTHER: &[(&str, [f32; 4])] = &[
    ("MenOptionOtherBt0001", [0.0, 0.0, 320.0, 60.0]),
    ("MenOptionOtherBt0002", [0.0, 60.0, 320.0, 60.0]),
    ("MenOptionOtherBt0004", [0.0, 120.0, 320.0, 60.0]),
    ("MenOptionOtherBt9999", [0.0, 196.0, 52.0, 44.0]),
    ("MenOptionOtherBt0003", [88.0, 190.0, 232.0, 50.0]),
];
const CONTROLS: &[(&str, [f32; 4])] = &[
    ("MenOptionControlBt0001", [0.0, 12.0, 320.0, 62.0]),
    ("MenOptionControlBt0002", [0.0, 74.0, 320.0, 62.0]),
    ("MenOptionControlBt0006", [0.0, 136.0, 320.0, 62.0]),
    ("MenOptionControlBt9999", [0.0, 196.0, 52.0, 44.0]),
    ("MenOptionControlBt0003", [0.0, 154.0, 320.0, 46.0]),
    ("MenOptionControlBt0004", [0.0, 0.0, 320.0, 58.0]),
    ("MenOptionControlBt0007", [0.0, 106.0, 320.0, 48.0]),
    ("MenOptionControlBt0008", [0.0, 58.0, 320.0, 48.0]),
    ("MenOptionControlBt0005", [80.0, 198.0, 220.0, 42.0]),
    // generated (menu_top::GENERATED_ROWS): natively Autofire's box, two
    // Rows (96) below, under the screen's bottom edge
    ("MenOptionControlBt0010", [0.0, 250.0, 320.0, 46.0]),
    ("MenOptionControlBt0011", [0.0, 250.0, 320.0, 46.0]),
    ("MenOptionControlBt0012", [0.0, 250.0, 320.0, 46.0]),
    ("MenOptionControlBt0013", [0.0, 250.0, 320.0, 46.0]),
    ("MenOptionControlBt0014", [0.0, 250.0, 320.0, 46.0]),
    ("MenOptionControlBt0015", [0.0, 250.0, 320.0, 46.0]),
    ("MenOptionControlBt0016", [0.0, 250.0, 320.0, 46.0]),
    ("MenOptionControlBt0017", [0.0, 250.0, 320.0, 46.0]),
    ("MenOptionControlBt0018", [0.0, 250.0, 320.0, 46.0]),
    ("MenOptionControlBt0019", [0.0, 250.0, 320.0, 46.0]),
    ("MenOptionControlBt0020", [0.0, 250.0, 320.0, 46.0]),
    // and the System and HUD buttons: Reticle/Camera's box, three buttons
    // below it
    ("MenOptionControlBt0021", [0.0, 254.0, 320.0, 62.0]),
    ("MenOptionControlBt0022", [0.0, 254.0, 320.0, 62.0]),
];
const RETICLE_CAMERA: &[(&str, [f32; 4])] = &[
    ("MenOptionCtlTpenBt0001", [0.0, 24.0, 166.0, 160.0]),
    ("MenOptionCtlTpenBt0002", [166.0, 24.0, 154.0, 160.0]),
    ("MenOptionCtlTpenBt9999", [0.0, 196.0, 52.0, 44.0]),
];
const SUBTITLES: &[(&str, [f32; 4])] = &[
    ("MenOptionOtherCaptionBt0001", [0.0, 68.0, 180.0, 64.0]),
    ("MenOptionOtherCaptionBt0002", [0.0, 140.0, 180.0, 64.0]),
    ("MenOptionOtherCaptionBt0003", [188.0, 104.0, 132.0, 64.0]),
];
const VOLUME: &[(&str, [f32; 4])] = &[
    ("MenOptionSoundBt0002", [0.0, 32.0, 288.0, 44.0]),
    ("MenOptionSoundBt0003", [0.0, 76.0, 288.0, 40.0]),
    ("MenOptionSoundBt0004", [0.0, 116.0, 288.0, 44.0]),
    ("MenOptionSoundBt0005", [120.0, 196.0, 200.0, 44.0]),
    ("MenOptionSoundBt9999", [0.0, 196.0, 52.0, 44.0]),
];
const PROFILE: &[(&str, [f32; 4])] = &[
    ("MenOptionNameBt0001", [0.0, 12.0, 320.0, 172.0]),
    ("MenOptionNameBt9999", [0.0, 196.0, 52.0, 44.0]),
];
const PROFILE_CHOICE: &[(&str, [f32; 4])] = &[
    ("MenSelnameBt0001", [72.0, 12.0, 224.0, 92.0]),
    ("MenSelnameBt0002", [12.0, 108.0, 248.0, 100.0]),
    ("MenSelnameBt9999", [0.0, 196.0, 52.0, 44.0]),
];
const SPOTPASS_CHOICE: &[(&str, [f32; 4])] = &[
    ("MenCmnWindowBt0000", [0.0, 0.0, 320.0, 170.0]),
    ("MenCmnWindowBt0000", [0.0, 170.0, 160.0, 70.0]),
    ("MenCmnWindowBt0000", [160.0, 170.0, 160.0, 70.0]),
];
const PRACTICE: &[(&str, [f32; 4])] = &[
    ("MenTrymissionBt0002", [46.0, 94.0, 274.0, 122.0]),
    ("MenTrymissionBt0003", [46.0, 192.0, 274.0, 48.0]),
    ("MenTrymissionBt9999", [0.0, 196.0, 50.0, 44.0]),
    ("MenTrymissionBt0001", [0.0, 0.0, 294.0, 116.0]),
];
const VAULT: &[(&str, [f32; 4])] = &[
    ("MenCollectionTopBt0002", [168.0, 0.0, 130.0, 110.0]),
    ("MenCollectionTopBt0003", [100.0, 184.0, 156.0, 56.0]),
    ("MenCollectionTopBt0005", [0.0, 98.0, 110.0, 92.0]),
    ("MenCollectionTopBt0006", [108.0, 98.0, 110.0, 92.0]),
    ("MenCollectionTopBt0007", [212.0, 98.0, 108.0, 92.0]),
    ("CmnBack0000", [0.0, 196.0, 50.0, 44.0]),
    ("MenCollectionTopBt0009", [260.0, 194.0, 60.0, 46.0]),
    ("MenCollectionTopBt0001", [0.0, 0.0, 170.0, 110.0]),
];

const FILE_SELECT: &[(&str, [f32; 4])] = &[
    ("MenSelfileBt0000", [0.0, 0.0, 125.0, 190.0]),
    ("MenSelfileBt0001", [100.0, 20.0, 115.0, 170.0]),
    ("MenSelfileBt0002", [205.0, 20.0, 115.0, 170.0]),
    ("MenSelfileBt0003", [0.0, 195.0, 50.0, 45.0]),
    ("MenSelfileBt0004", [185.0, 192.0, 135.0, 48.0]),
];

/// The owner naming the game's `CircleShadow` sprites (drawn by 0x0080B100
/// in every scene pass) rather than a model: only that layer's replay draws
/// them.
pub(super) const CIRCLE_SHADOW: &str = "CircleShadow";

/// Editor label, owning model and mesh nodes; an empty list owns the rest.
/// An owner ending in `*` owns every model whose name starts with the rest.
/// A model without mesh nodes has its meshes instead, `mesh0`, `mesh1`, ...
/// in its file's order. Several layers may list the same node, each cut at its
/// `TOP_CUTS` box.
pub(super) type TopLayer = (&'static str, &'static str, &'static [&'static str]);

/// Top layers that show one part of a mesh other layers show the rest of
/// (three icons drawn as one mesh): the native box each is cut at. Every
/// layer of that mesh has one, and the gaps between the boxes hold no art.
pub(super) const TOP_CUTS: &[(Screen, &str, [f32; 4])] = &[
    (Screen::Together, "Stats bar 1", [0.0, 60.0, 400.0, 50.0]),
    (Screen::Together, "Stats bar 2", [0.0, 110.0, 400.0, 40.0]),
    (Screen::Together, "Stats bar 3", [0.0, 150.0, 400.0, 50.0]),
    (Screen::Together, "Stats icon 1", [0.0, 60.0, 400.0, 49.0]),
    (Screen::Together, "Stats icon 2", [0.0, 109.0, 400.0, 41.0]),
    (Screen::Together, "Stats icon 3", [0.0, 150.0, 400.0, 50.0]),
    (Screen::Together, "Paper right leaves", [300.0, 0.0, 100.0, 90.0]),
    (Screen::Together, "Paper sword", [300.0, 90.0, 100.0, 150.0]),
    (Screen::Together, "Paper right ornament", [300.0, 0.0, 100.0, 97.0]),
    (Screen::Together, "Paper black sword", [300.0, 97.0, 100.0, 143.0]),
    (Screen::ArmoryPowers, "Power preview", [178.0, 0.0, 222.0, 240.0]),
    (Screen::ArmoryPowers, "Power grid", [0.0, 0.0, 178.0, 240.0]),
    (Screen::PowerPortrait, "Frame", [0.0, 0.0, 27.0, 240.0]),
    (Screen::PowerPortrait, "Frame right", [373.0, 0.0, 27.0, 240.0]),
    (Screen::PowerPortrait, "Frame top", [27.0, 0.0, 346.0, 13.0]),
    (Screen::PowerPortrait, "Frame bottom", [27.0, 227.0, 346.0, 13.0]),
    (Screen::PowerPortrait, "Green board", [27.0, 13.0, 346.0, 214.0]),
];

/// Words of a Screen's top text pass that are layers of their own: the
/// layer's name and the native box their anchors are in (a string is one
/// anchor: its left end, middle or right end). They leave the leftover top
/// layer, which draws every other string.
pub(super) const TOP_WORDS: &[(Screen, &str, [f32; 4])] = &[
    (Screen::Together, "Stats label 1", [60.0, 75.0, 140.0, 30.0]),
    (Screen::Together, "Stats label 2", [60.0, 115.0, 140.0, 30.0]),
    (Screen::Together, "Stats label 3", [60.0, 156.0, 140.0, 30.0]),
    (Screen::Together, "Stats number 1", [200.0, 75.0, 200.0, 30.0]),
    (Screen::Together, "Stats number 2", [200.0, 115.0, 200.0, 30.0]),
    (Screen::Together, "Stats number 3", [200.0, 156.0, 200.0, 30.0]),
    (Screen::ArmoryRedeemHearts, "Weapon name", [100.0, 0.0, 200.0, 25.0]),
    (Screen::ArmoryRedeemHearts, "Ranged stars", [240.0, 25.0, 160.0, 22.0]),
    (Screen::ArmoryRedeemHearts, "Melee stars", [240.0, 47.0, 160.0, 23.0]),
    (Screen::ArmoryRedeemHearts, "Weapon value", [240.0, 70.0, 160.0, 22.0]),
    (Screen::ArmoryRedeemHearts, "Modifiers", [200.0, 92.0, 200.0, 120.0]),
    (Screen::ArmoryRedeemHearts, "Heart total number", [300.0, 212.0, 100.0, 28.0]),
    (Screen::ArmoryConvertToHearts, "Weapon name", [100.0, 0.0, 200.0, 25.0]),
    (Screen::ArmoryConvertToHearts, "Ranged stars", [0.0, 27.0, 100.0, 21.0]),
    (Screen::ArmoryConvertToHearts, "Melee stars", [0.0, 48.0, 100.0, 21.0]),
    (Screen::ArmoryConvertToHearts, "Weapon value", [0.0, 69.0, 100.0, 22.0]),
    (Screen::ArmoryConvertToHearts, "Modifiers", [200.0, 40.0, 200.0, 110.0]),
    (Screen::ArmoryConvertToHearts, "Weapon Hearts number", [100.0, 195.0, 150.0, 30.0]),
    (Screen::ArmoryConvertToHearts, "Heart total number", [300.0, 210.0, 100.0, 30.0]),
    (Screen::ArmoryCategories, "Category name", [0.0, 140.0, 150.0, 40.0]),
    (Screen::ArmoryCategories, "Category caption", [100.0, 212.0, 200.0, 28.0]),
    (Screen::ArmoryWeapons, "Weapon name", [100.0, 0.0, 200.0, 25.0]),
    (Screen::ArmoryWeapons, "Ranged stars", [0.0, 27.0, 100.0, 21.0]),
    (Screen::ArmoryWeapons, "Melee stars", [0.0, 48.0, 100.0, 21.0]),
    (Screen::ArmoryWeapons, "Weapon value", [0.0, 69.0, 100.0, 22.0]),
    (Screen::ArmoryWeapons, "Modifiers", [200.0, 45.0, 200.0, 120.0]),
    (Screen::ArmoryPowers, "Power name", [60.0, 0.0, 110.0, 28.0]),
    (Screen::ArmoryPowers, "Power level", [200.0, 0.0, 80.0, 28.0]),
    (Screen::ArmoryPowers, "Power uses", [290.0, 0.0, 110.0, 28.0]),
    (Screen::ArmoryPowers, "Power description", [100.0, 170.0, 200.0, 45.0]),
    (Screen::ArmoryPowers, "Rotate hint", [100.0, 217.0, 150.0, 23.0]),
    (Screen::ArmoryFuseWeapons, "Weapon A name", [10.0, 0.0, 90.0, 24.0]),
    (Screen::ArmoryFuseWeapons, "Weapon A ranged stars", [0.0, 55.0, 60.0, 18.0]),
    (Screen::ArmoryFuseWeapons, "Weapon A melee stars", [0.0, 73.0, 60.0, 14.0]),
    (Screen::ArmoryFuseWeapons, "Weapon A value", [0.0, 87.0, 60.0, 18.0]),
    (Screen::ArmoryFuseWeapons, "Weapon A modifiers", [100.0, 20.0, 150.0, 95.0]),
    (Screen::ArmoryFuseWeapons, "Weapon B name", [10.0, 107.0, 90.0, 22.0]),
    (Screen::ArmoryFuseWeapons, "Weapon B ranged stars", [0.0, 163.0, 60.0, 17.0]),
    (Screen::ArmoryFuseWeapons, "Weapon B melee stars", [0.0, 180.0, 60.0, 14.0]),
    (Screen::ArmoryFuseWeapons, "Weapon B value", [0.0, 194.0, 60.0, 18.0]),
    (Screen::ArmoryFuseWeapons, "Weapon B modifiers", [100.0, 125.0, 150.0, 85.0]),
    (Screen::TreasureHunt, "Treasure Hunt title", [150.0, 0.0, 200.0, 30.0]),
    (Screen::TreasureHunt, "Description", [200.0, 50.0, 200.0, 50.0]),
    (Screen::TreasureHunt, "Reward kind", [20.0, 195.0, 120.0, 30.0]),
    (Screen::ImFinished, "Score label", [90.0, 65.0, 100.0, 28.0]),
    (Screen::ImFinished, "Score number", [200.0, 93.0, 140.0, 28.0]),
    (Screen::ImFinished, "Hearts label", [90.0, 170.0, 90.0, 24.0]),
    (Screen::ImFinished, "Hearts number", [200.0, 170.0, 140.0, 24.0]),
    (Screen::ImFinished, "Loot label", [90.0, 196.0, 90.0, 24.0]),
    (Screen::ImFinished, "Loot number", [200.0, 196.0, 140.0, 28.0]),
    (Screen::ProfileYesNo, "Name label", [90.0, 33.0, 110.0, 24.0]),
    (Screen::ProfileYesNo, "Player name", [60.0, 57.0, 200.0, 30.0]),
    (Screen::ProfileYesNo, "Birthday label", [90.0, 95.0, 110.0, 24.0]),
    (Screen::ProfileYesNo, "Birthday month", [90.0, 119.0, 30.0, 26.0]),
    (Screen::ProfileYesNo, "Birthday slash", [120.0, 119.0, 32.0, 26.0]),
    (Screen::ProfileYesNo, "Birthday day", [152.0, 119.0, 33.0, 26.0]),
    (Screen::BirthdayEntry, "Name label", [90.0, 33.0, 110.0, 24.0]),
    (Screen::BirthdayEntry, "Player name", [60.0, 57.0, 200.0, 30.0]),
    (Screen::BirthdayEntry, "Birthday label", [90.0, 95.0, 110.0, 24.0]),
    (Screen::BirthdayEntry, "Birthday month", [90.0, 119.0, 30.0, 26.0]),
    (Screen::BirthdayEntry, "Birthday slash", [120.0, 119.0, 32.0, 26.0]),
    (Screen::BirthdayEntry, "Birthday day", [152.0, 119.0, 33.0, 26.0]),
    (Screen::FileSelect, "Play time", [60.0, 28.0, 220.0, 32.0]),
    (Screen::FileSelect, "Player name", [60.0, 60.0, 220.0, 40.0]),
    (Screen::FileSelect, "Completion", [60.0, 100.0, 220.0, 30.0]),
    (Screen::FileSelect, "Current chapter", [60.0, 130.0, 220.0, 35.0]),
    (Screen::ChapterResults, "Reward kind", [30.0, 190.0, 80.0, 35.0]),
    (Screen::ChapterResults, "Reward name", [110.0, 190.0, 160.0, 35.0]),
    (Screen::ChapterResults, "Reward value", [270.0, 190.0, 100.0, 35.0]),
];

/// Art and the word layers that lie on it, where moving the art without
/// them leaves the words behind: they came from the leftover (`TOP_SPLITS`)
/// and the art from another layer. A layout saved when only the art could
/// be moved, or that moved only it, gives them its place, and a word first
/// edited in the Layout editor takes its Anchor and Scale Mode. A row added
/// later needs a new `SPLITS_KNOWN` too.
pub(super) const WORD_BASES: &[(Screen, &str, &[&str])] = &[
    (Screen::Together, "Stats bar 1", &["Stats label 1", "Stats number 1"]),
    (Screen::Together, "Stats bar 2", &["Stats label 2", "Stats number 2"]),
    (Screen::Together, "Stats bar 3", &["Stats label 3", "Stats number 3"]),
    (Screen::ChapterResults, "Name bar", &["Reward kind", "Reward name", "Reward value"]),
];

/// The leftover top layer, as `TOP_SPLITS` names it.
pub(super) const LEFTOVER: &str = "";
/// The hint's part, as a parent in `TOP_SPLITS`: words taken out of it.
pub(super) const HINT: &str = "hint";

/// Layers split out of a layer the port already had: that layer (or
/// `LEFTOVER`) and its pieces. A layout saved before the split places the
/// pieces where it placed the layer they came from. Pieces take part
/// indices after all the others', so index-keyed layouts still hold, and
/// while they sit together they draw in one replay. A row added after these
/// have shipped needs an older file's edits carried over again: see
/// `SPLITS_KNOWN` in the frontend's `layout_file.rs`.
pub(super) const TOP_SPLITS: &[(Screen, &str, &[&str])] = &[
    (Screen::Together, "Paper background", &[
        "Paper left leaves", "Paper right leaves", "Paper sword", "Paper left ornament", "Paper wing",
        "Paper right ornament", "Paper black sword", "Paper emblem",
    ]),
    (Screen::Together, "Far Away globe", &[
        "Far Away fighter 1", "Far Away fighter 2", "Far Away fighter 3",
    ]),
    (Screen::Together, "Page title", &[
        "Hint bar", "Title icon", "Title icon lines", "Corner decoration", "Title flourish",
    ]),
    (Screen::Together, "Stats card", &[
        "Stats bar 1", "Stats bar 2", "Stats bar 3", "Stats icon 1", "Stats icon 2", "Stats icon 3", "Stats crown",
        "Battle Stats title",
    ]),
    (Screen::Together, LEFTOVER, &[
        "Nearby house", "Nearby fighter 1", "Nearby fighter 2", "Gear fighter 1", "Gear fighter 2", "Gear fighter 3",
        "Back arrow", "Stick tally", "Knife tally", "Sword tally", "Medal tally", "Gem tally", "Crown tally",
        "Stats label 1", "Stats label 2", "Stats label 3", "Stats number 1", "Stats number 2", "Stats number 3",
    ]),
    (Screen::MainMenu, "Ornaments", &[
        "Picture wash", "Ground", "Leaf sprig", "Garland", "Thorn tree", "Wing", "Corner flourish", "Winged laurel",
        "Right border", "Torn curtain", "Left border", "How to Play book", "How to Play title", "AR figure", "AR card",
        "AR title", "Back arrow",
    ]),
    (Screen::ArmoryRedeemHearts, "Weapon showcase", &[
        "Showcase weapon shadow", "Showcase emblem", "Showcase board", "Showcase stats card",
    ]),
    (Screen::ArmoryConvertToHearts, "Weapon", &["Shadow of the weapon", "Category emblem", "Description board", "Stats card"]),
    (Screen::ArmoryConvertToHearts, "Heart bar", &["Arrow 1", "Arrow 2", "Arrow 3", "Heart value", "Heart cup"]),
    (Screen::ArmoryCategories, "Paper background", &["Hint bar"]),
    (Screen::ArmoryCategories, LEFTOVER, &["Back arrow"]),
    (Screen::TreasureHunt, "Power bar", &["Title frame"]),
    (Screen::MusicGallery, "Backdrop", &[
        "Backdrop chest and key", "Backdrop left leaves", "Backdrop right leaves", "Backdrop left vine",
        "Backdrop right vine", "Backdrop notes",
    ]),
    (Screen::MusicGallery, "Track box", &["Title icon", "Hint bar", "Title flourish", "Page title"]),
    (Screen::Offering, "Sky", &["Sky beams", "Sky rainbow", "Sky halo", "Sky light"]),
    (Screen::Records, "Backdrop", &[
        "Backdrop chest and key", "Backdrop left leaves", "Backdrop right leaves", "Backdrop left vine",
        "Backdrop right vine", "Backdrop notes",
    ]),
    (Screen::Records, "Picture", &["Quill"]),
    (Screen::Records, "Emblem", &["Hint bar", "Title flourish", "Page title"]),
    (Screen::ImFinished, "Title", &["Title plate"]),
    (Screen::ImFinished, "Score card", &["Card lines", "Heart icon", "Loot icon"]),
    (Screen::IdolTossSolo, "Backdrop", &["Light beam", "Tower", "Hanging tower", "Left vine", "Corner ivy"]),
    (Screen::IdolTossVault, "Backdrop", &["Light beam", "Tower", "Hanging tower", "Left vine", "Corner ivy"]),
    (Screen::ArmoryRedeemHearts, LEFTOVER, &["Back arrow"]),
    (Screen::IdolTossSolo, LEFTOVER, &["Back arrow"]),
    (Screen::IdolTossVault, LEFTOVER, &["Back arrow"]),
    (Screen::ArmoryPowers, "Power preview", &["Power grid"]),
    (Screen::ArmoryPowers, LEFTOVER, &["Rotate piece"]),
    (Screen::ArmoryFuseWeapons, LEFTOVER, &["Weapon A shade", "Weapon B shade"]),
    (Screen::ArmoryRedeemHearts, LEFTOVER, &[
        "Weapon name", "Ranged stars", "Melee stars", "Weapon value", "Modifiers",
        "Heart total number",
    ]),
    (Screen::ArmoryConvertToHearts, LEFTOVER, &[
        "Weapon name", "Ranged stars", "Melee stars", "Weapon value", "Modifiers",
        "Weapon Hearts number", "Heart total number",
    ]),
    (Screen::ArmoryCategories, LEFTOVER, &["Category name", "Category caption"]),
    (Screen::ArmoryWeapons, LEFTOVER, &["Weapon name", "Ranged stars", "Melee stars", "Weapon value", "Modifiers"]),
    (Screen::ArmoryPowers, LEFTOVER, &["Power name", "Power level", "Power uses", "Power description", "Rotate hint"]),
    (Screen::ArmoryFuseWeapons, LEFTOVER, &[
        "Weapon A name", "Weapon A ranged stars", "Weapon A melee stars", "Weapon A value", "Weapon A modifiers",
        "Weapon B name", "Weapon B ranged stars", "Weapon B melee stars", "Weapon B value", "Weapon B modifiers",
    ]),
    (Screen::TreasureHunt, LEFTOVER, &["Treasure Hunt title", "Description"]),
    // the reward's name and level are one string, which stays the hint
    (Screen::TreasureHunt, HINT, &["Reward kind"]),
    (Screen::ImFinished, LEFTOVER, &[
        "Score label", "Score number", "Hearts label", "Hearts number", "Loot label",
        "Loot number",
    ]),
    (Screen::ProfileYesNo, "Ornaments", &[
        "Paper wash", "Coloured ribbons", "Coloured crest", "Feather decoration", "Ground", "Top-left decoration",
        "Bottom-right decoration", "Right-edge decoration",
    ]),
    (Screen::ProfileYesNo, LEFTOVER, &[
        "Name label", "Player name", "Birthday label", "Birthday month", "Birthday slash", "Birthday day",
    ]),
    (Screen::BirthdayEntry, "Ornaments", &[
        "Paper wash", "Coloured ribbons", "Coloured crest", "Feather decoration", "Ground", "Top-left decoration",
        "Bottom-right decoration", "Right-edge decoration",
    ]),
    (Screen::BirthdayEntry, LEFTOVER, &[
        "Name label", "Player name", "Birthday label", "Birthday month", "Birthday slash", "Birthday day",
    ]),
    // Options family backdrop ornaments and button pictures
    (Screen::Options, "Ornaments", &[
        "Paper lines", "Paper wash", "Big gear", "Top-right thorns",
        "Left leaves", "Far-left leaves", "Right thorns", "Right leaves",
    ]),
    (Screen::Options, "Controls picture", &["Controls 3DS top", "Controls screen target", "Controls screen Pit", "Controls stylus"]),
    (Screen::Options, "Volume picture", &["Volume notes"]),
    (Screen::Options, "Other picture", &["Other sparkle"]),
    (Screen::Other, "Ornaments", &[
        "Paper lines", "Paper wash", "Big gear", "Top-right thorns",
        "Left leaves", "Far-left leaves", "Right thorns", "Right leaves",
    ]),
    (Screen::Other, "Profile picture", &["Profile left wing", "Profile right wing", "Profile torso", "Profile laurel"]),
    (Screen::Other, "Subtitles picture", &["Subtitles 3DS top", "Subtitles text"]),
    (Screen::Other, "SpotPass picture", &["SpotPass seeds", "SpotPass sprout"]),
    (Screen::Controls, "Ornaments", &[
        "Paper lines", "Paper wash", "Big gear", "Top-right thorns",
        "Left leaves", "Far-left leaves", "Right thorns", "Right leaves",
    ]),
    (Screen::Controls, "Control Configuration picture", &[
        "Control Configuration B button", "Control Configuration Y button", "Control Configuration X button",
    ]),
    (Screen::Controls, "Reticle/Camera picture", &["Reticle/Camera arrows"]),
    (Screen::Controls, "Autofire picture", &["Autofire scythe", "Autofire reticle"]),
    (Screen::Controls, "Guide Arrow picture", &["Guide Arrow bubble", "Guide Arrow arrows"]),
    (Screen::Controls, "More Controls picture", &["More Controls plus marks"]),
    (Screen::Controls, "Aim Assist picture", &["Aim Assist Reaper", "Aim Assist reticle"]),
    (Screen::Controls, "Shot Homing picture", &["Shot Homing Reaper", "Shot Homing effects"]),
    (Screen::ReticleCamera, "Ornaments", &[
        "Paper lines", "Paper wash", "Big gear", "Top-right thorns",
        "Left leaves", "Far-left leaves", "Right thorns", "Right leaves",
    ]),
    (Screen::ReticleCamera, "Air and Land Battle picture", &["Air and Land Battle arrows"]),
    (Screen::Volume, "Ornaments", &[
        "Paper lines", "Paper wash", "Big gear", "Top-right thorns",
        "Left leaves", "Far-left leaves", "Right thorns", "Right leaves",
    ]),
    (Screen::Volume, "Volume sliders picture", &["Gramophone horn", "Gramophone arm", "Gramophone record", "Gramophone notes"]),
    (Screen::Profile, "Ornaments", &[
        "Paper lines", "Paper wash", "Big gear", "Top-right thorns",
        "Left leaves", "Far-left leaves", "Right thorns", "Right leaves",
    ]),
    (Screen::Profile, "Profile picture", &["Profile left wing", "Profile right wing", "Profile torso", "Profile laurel"]),
    (Screen::SpotPassDialog, "Ornaments", &[
        "Paper lines", "Paper wash", "Big gear", "Top-right thorns",
        "Left leaves", "Far-left leaves", "Right thorns", "Right leaves",
        "Page title", "Title gears",
    ]),
    (Screen::SpotPassDialog, "Picture", &["SpotPass seeds", "SpotPass sprout"]),
    // Hubs: Solo Hub, Arms Altar, Practice Range, Vault, Armory — Gear
    (Screen::SoloHub, "Hall", &["Ceiling", "Torches", "Torch glows", "Light shafts"]),
    (Screen::ArmsAltar, "Ink frame", &["Side curtains", "Top vines", "Left leaves", "Top-right leaves", "Bottom-right leaves"]),
    (Screen::ArmsAltar, "Redeem Hearts picture", &["Redeem Hearts beam", "Redeem Hearts ring", "Redeem Hearts left blade", "Redeem Hearts right blade"]),
    (Screen::ArmsAltar, "Fuse Weapons picture", &["Fuse Weapons outer swirl", "Fuse Weapons inner swirl"]),
    (Screen::ArmsAltar, "Convert to Hearts picture", &["Convert to Hearts rings", "Convert to Hearts hearts"]),
    (Screen::ArmsAltar, "Gear picture", &["Gear rings", "Gear left blade"]),
    (Screen::PracticeRange, "Land Battle picture", &["Land Battle arrow", "Land Battle target"]),
    (Screen::PracticeRange, "Air Battle picture", &["Air Battle shot"]),
    (Screen::PracticeRange, "Gear picture", &["Gear weapon", "Gear weapon 2", "Gear weapon 3"]),
    (Screen::Vault, "Ornaments", &[
        "Backdrop chest and key", "Backdrop left leaves", "Backdrop right leaves",
        "Backdrop left vine", "Backdrop right vine", "Backdrop notes",
    ]),
    (Screen::Vault, "Idols picture", &["Idols wing"]),
    (Screen::Vault, "Page title", &["Title chest", "Hint bar", "Title flourish"]),
    (Screen::Vault, "Music Gallery picture", &["Music Gallery note"]),
    (Screen::Vault, "Records picture", &["Records quill"]),
    (Screen::Vault, "Power Portrait picture", &["Power Portrait panel 2", "Power Portrait panel 3", "Power Portrait panel 4"]),
    (Screen::Vault, "Offering picture", &["Offering hearts"]),
    (Screen::Vault, "Idol Toss picture", &["Idol Toss top shell", "Idol Toss sparks"]),
    (Screen::Vault, "AR Cards picture", &["AR Cards figure", "AR Cards wing"]),
    (Screen::ArmoryGear, "Ornaments", &[
        "Top bar", "Top wave", "Top-left ornament", "Top-right flourish",
        "Right wing", "Bottom-right leaves", "Bottom-right ornament",
    ]),
    (Screen::ArmoryGear, "Powers grid", &["Powers grid shadow", "Powers grid board"]),
    // File Select and Power Portrait
    (Screen::FileSelect, "Player information Board", &["Play time", "Player name", "Completion", "Current chapter"]),
    (Screen::PowerPortrait, "Frame", &["Frame right", "Frame top", "Frame bottom", "Green board"]),
    // Chapter Results
    (Screen::ChapterResults, "Paper background", &["Side ornaments"]),
    (Screen::ChapterResults, "Results board", &["Special background", "Weapon picture", "Team results board", "Player results board", "Help bar"]),
    (Screen::ChapterResults, LEFTOVER, &["Reward kind", "Reward name", "Reward value"]),
];

/// Armory Gear's top screen, split into editor layers by mesh node:
/// (layer name, model, nodes). Ornaments are the rest of the backdrop
/// model. The game swaps `MenEquipUp0001` for `MenEquipUp0002` while Powers
/// is outlined: its title is a layer, and the grid of set Powers is the rest.
/// Anything else on the top screen stays in the Details card, which the port
/// hides, so art the player needs must be a layer here.
const GEAR_TOP: &[TopLayer] = &[
    ("Paper background", "MenEquipUp0000", &["NN_U0000", "NN_U0001"]),
    ("Silhouette", "MenEquipUp0000", &["NN_U0027"]),
    ("Crest", "MenEquipUp0000", &["NN_U0002"]),
    ("Top bar", "MenEquipUp0000", &["NN_U0016"]),
    ("Top wave", "MenEquipUp0000", &["NN_U0017"]),
    ("Top-left ornament", "MenEquipUp0000", &["NN_U0003", "NN_U0014"]),
    ("Top-right flourish", "MenEquipUp0000", &["NN_U0008"]),
    ("Right wing", "MenEquipUp0000", &["NN_U0013"]),
    ("Bottom-right leaves", "MenEquipUp0000", &["NN_U0012", "NN_U0025"]),
    ("Bottom-right ornament", "MenEquipUp0000", &["NN_U0029"]),
    ("Ornaments", "MenEquipUp0000", &[]),
    ("Page title", "MenEquipUp0001", &["NN_U0000", "NN_U0001"]),
    ("Weapon", "MenEquipUp0001", &["NN_U0002", "NN_U00022"]),
    ("Powers title", "MenEquipUp0002", &["NN_U0000", "NN_U0001"]),
    ("Powers grid shadow", "MenEquipUp0002", &["NN_U0003"]),
    ("Powers grid board", "MenEquipUp0002", &["tabbase"]),
    ("Powers grid", "MenEquipUp0002", &[]),
    ("Back picture", "MenEquipUp0003", &[]),
];

/// Armory Weapons' top screen, split into editor layers back to front.
/// Identified by moving one node at a time. `MenEquipUp0100` is the paper
/// with its crest, ornaments and ink frame in one mesh. The weapon is a
/// node of the board model, so it is a layer too; the Details card keeps
/// the words. `NN_1111` and `pPlane2` draw nothing here and stay in it.
/// `MenEquipUp0500` is the equip flash.
const WEAPONS_TOP: &[TopLayer] = &[
    ("Paper background", "MenEquipUp0100", &[]),
    ("Description board", "MenEquipUp0121", &["NN_U0005", "NN_U0007"]),
    ("Category emblem", "MenEquipUp0121", &["NN_U0000"]),
    ("Stats card", "MenEquipUp0121", &["NN_U0003", "pPlane1"]),
    ("Weapon shadow", "MenEquipUp0121", &["NN_U0002"]),
    ("Weapon", "MenEquipUp0121", &["NN_U0001"]),
    ("Equip flash", "MenEquipUp0500", &[]),
];

const POWERS_TOP: &[TopLayer] = &[
    ("Paper background", "MenEquipUp0200", &[]),
    ("Power set board", "MenEquipUp0202", &[]),
    ("Power preview", "MenEquipUp0210", &["NN_U0000"]),
    ("Power grid", "MenEquipUp0210", &["NN_U0000"]),
    ("Power shape", "MenEquipUp0210", &["ML_B0000"]),
    ("Description background", "MenEquipUp0210", &["Wbase"]),
    ("Rotate piece", "MenEquipUp0211", &[]),
];

/// Armory — Fuse Weapons' top screen, back to front. Identified by moving
/// one node at a time (`MenAltermixUp0000`). `NN_U0000` is the paper with
/// both weapons' coloured headers in one mesh. Each weapon's bonus slots
/// are dark bars over one shared mesh of yellow filled bars (`NN_U0009`),
/// which shows where a dark bar is hidden. The sparkles are a particle
/// model. `light2` and `light3` are the white rays of the fusion's flash:
/// left to the Details card, they drew over the new weapon. `NN_U0006`,
/// `NN_U0007`, `Seed1`, `Seed2`, `MenAltermixUp0001` and `MenAltermixUp0102`
/// draw nothing on this Screen or in its fusion and stay in the Details
/// card, which keeps the words.
const FUSE_TOP: &[TopLayer] = &[
    ("Paper background", "MenAltermixUp0000", &["NN_U0000"]),
    ("Ornament", "MenAltermixUp0000", &["NN_U01"]),
    ("Weapon A", "MenAltermixUp0000", &["NN_U0003"]),
    ("Weapon B", "MenAltermixUp0000", &["NN_U0005"]),
    ("Filled bonus slots", "MenAltermixUp0000", &["NN_U0009"]),
    ("Weapon A bonus slots", "MenAltermixUp0000", &["MN_U0001", "MN_U0002", "MN_U0003", "MN_U0004", "MN_U0005", "MN_U0006"]),
    ("Weapon B bonus slots", "MenAltermixUp0000", &["MN_U0007", "MN_U0008", "MN_U0009", "MN_U0010", "MN_U0011", "MN_U0012"]),
    ("Result bar", "MenAltermixUp0000", &["NN_U0008"]),
    ("Result rings", "MenAltermixUp0000", &["cir", "cir1"]),
    ("Result rays", "MenAltermixUp0000", &["light", "light1", "light2", "light3"]),
    ("Result shadow", "MenAltermixUp0000", &["NN_U0001"]),
    ("Result weapon", "MenAltermixUp0000", &["NN_U0002"]),
    ("Sparkles", "PtcCmnMenuAlterMix", &[]),
    ("Weapon A shade", "MenAltermixUp0000", &["NN_U0006"]),
    ("Weapon B shade", "MenAltermixUp0000", &["NN_U0007"]),
];

/// Armory — Fuse Weapons' bottom models split by mesh node, probed from
/// the user's desktop slot 4. `MenAltermixBt0000` holds the two lists'
/// backgrounds and a grey mask the Frame covers; `MenAltermixBt0002` the
/// Frame (corner art, A and B tabs, bottom bar), both scroll bars and Back.
/// Weapon A's list is the row along the top, Weapon B's the column at the
/// left. The three Cursors follow the Outline. `MenAltermixBt0003` (the
/// fusion's flash), `MenAltermixBt0010` (Fuse and Cancel) and the Window
/// (Yes and No) draw nothing while the Board is idle.
const FUSE_BOTTOM: &[TopLayer] = &[
    ("Weapon A background", "MenAltermixBt0000", &["NN_B0002"]),
    ("Weapon B background", "MenAltermixBt0000", &["NN_B0003"]),
    ("Frame mask", "MenAltermixBt0000", &["NN_U0000"]),
    ("Frame", "MenAltermixBt0002", &["NN_B0000"]),
    ("Weapon A scroll bar", "MenAltermixBt0002", &["MN_B0000_", "MN_B0004", "MN_B0005", "NN_B0004"]),
    ("Weapon B scroll bar", "MenAltermixBt0002", &["MN_B0001_", "MN_B0002", "MN_B0003"]),
    ("Back", "MenAltermixBt0002", &["NN_B0005"]),
    ("Fusion flash", "MenAltermixBt0003", &[]),
    ("Weapon A Cursor", "MenAltermixBt0006", &[]),
    ("Weapon B Cursor", "MenAltermixBt0007", &[]),
    ("Grid Cursor", "MenAltermixBt0008", &[]),
    ("Sort order", "MenAltermixBt0009", &[]),
    ("Fusion grid", "MenAltermixBt0001", &[]),
    ("Weapon A list", "MenAltermixBt0004", &[]),
    ("Weapon B list", "MenAltermixBt0005", &[]),
    ("Fusion dialog", "MenAltermixBt0010", &[]),
    ("Window", "MenCmnWindowBt0000", &[]),
];

/// The Fuse Weapons Board, back to front, with native boxes. Node layers
/// are cut at their boxes: a Cursor's box covers every place it can go, a
/// list's box is its window.
const FUSE: &[(&str, [f32; 4])] = &[
    ("Weapon A background", [56.0, 0.0, 264.0, 46.0]),
    ("Weapon B background", [0.0, 26.0, 72.0, 214.0]),
    ("Frame mask", [48.0, 30.0, 272.0, 210.0]),
    ("Frame", [0.0, 0.0, 320.0, 240.0]),
    ("Weapon A scroll bar", [118.0, 44.0, 184.0, 12.0]),
    ("Weapon B scroll bar", [70.0, 80.0, 14.0, 130.0]),
    ("Back", [8.0, 212.0, 48.0, 28.0]),
    ("Fusion flash", [0.0, 0.0, 320.0, 240.0]),
    ("Weapon A Cursor", [84.0, 0.0, 236.0, 214.0]),
    ("Weapon B Cursor", [0.0, 56.0, 320.0, 158.0]),
    ("Grid Cursor", [86.0, 58.0, 234.0, 156.0]),
    ("Sort order", [136.0, 214.0, 168.0, 26.0]),
    ("Fusion grid", [86.0, 58.0, 234.0, 156.0]),
    ("Weapon A list", [84.0, 0.0, 220.0, 44.0]),
    ("Weapon B list", [0.0, 56.0, 72.0, 154.0]),
    ("Fusion dialog", [0.0, 0.0, 320.0, 240.0]),
    ("Window", [0.0, 0.0, 320.0, 240.0]),
];

/// Top layers drawn under the hint's words, the bar its words sit on
/// natively: placed with the hint by default, not in the Details card.
pub(super) const HINT_BACKING: &[&str] = &["Result bar"];

/// The Vault's Idols, back to front: the backdrop, the figure's shadow and
/// the figure. Each idol is its own `Dol*` model, so that owner is a prefix.
/// The floor shadow is the game's `CircleShadow` sprite, not a model, so
/// its owner is `CIRCLE_SHADOW`; `maru_kage` draws nothing visible here.
const IDOLS_TOP: &[TopLayer] = &[
    ("Backdrop", "MenColViewerUp0000", &[]),
    ("Shadow", CIRCLE_SHADOW, &[]),
    ("Idol", "Dol*", &[]),
];

/// A layer that is a texture inside another layer's mesh, not a mesh of
/// its own: editor label, owning model, and the box (top-screen pixels of
/// the model's native drawing) the texture fills at its identity transform.
/// It is placed by the material's texture Scale and Translate, so it shows
/// only inside that box: the mesh's texture coordinates are not linear
/// outside it.
pub(super) type TextureLayer = (&'static str, &'static str, [f32; 4]);

/// The Idols backdrop's category emblem. The game binds one texture per
/// category (`MenColVwUp_Dynamic00NN`) to the backdrop's only material, so
/// the emblem shares the backdrop's one mesh node. Measured from
/// `trace/idols-viewer.state` with a black border: Scale divides the box
/// about its bottom left corner; Translate moves it by its own size.
const IDOLS_TEXTURE: &[TextureLayer] = &[
    ("Emblem", "MenColViewerUp0000", [248.0, 25.0, 114.0, 113.0]),
];

/// The Idols chrome, `MenColViewerBt0000`, split by mesh node. Probed from
/// `trace/idols-viewer.state` and its List (Back from there). `base` is the
/// description page's white panel and `NN_B0002` the Zoom bar's knob; the
/// panel reaches under the Title bar's band (`UNDER_LAYERS`).
const IDOLS_BOTTOM: &[TopLayer] = &[
    ("Background", "MenColViewerBt0000", &["bg"]),
    ("Controls hint", "MenColViewerBt0000", &["sousa", "sousa_base"]),
    ("Title bar", "MenColViewerBt0000", &["title", "L_button", "R_button"]),
    ("Zoom bar", "MenColViewerBt0000", &["bar", "NN_B0002"]),
    ("Description", "MenColViewerBt0000", &[]),
    ("Page counter", "MenColViewerBt0000", &["pbase"]),
];

/// The Idols bottom Board, back to front within each model: the chrome
/// layers, the List's frame, Rows (with their Cursor and mask) and Scroll
/// bar, then Back and AR. Both pages, the List and one idol's description,
/// are this Screen (MENUID 46); models a page lacks draw nothing.
const IDOLS: &[(&str, [f32; 4])] = &[
    ("Background", [0.0, 0.0, 320.0, 240.0]),
    ("Controls hint", [0.0, 0.0, 300.0, 18.0]),
    ("Title bar", [0.0, 18.0, 300.0, 32.0]),
    ("Zoom bar", [296.0, 0.0, 24.0, 196.0]),
    ("Description", [0.0, 50.0, 300.0, 176.0]),
    ("Page counter", [100.0, 196.0, 120.0, 30.0]),
    ("MenColViewlistBt0000", [0.0, 0.0, 300.0, 230.0]),
    ("MenColViewlistBt0003", [0.0, 0.0, 286.0, 196.0]),
    ("MenCmnScbar", [286.0, 0.0, 34.0, 196.0]),
    ("MenColViewerBt9999", [0.0, 196.0, 52.0, 44.0]),
    ("MenColViewerBt0002", [260.0, 194.0, 60.0, 46.0]),
];

/// The Vault's Power Portrait, `MenColPazUp0000`, back to front: the frame
/// (`NN_U1101`, cut into its four ornate border strips and the green-striped
/// board inside it), the checkerboard (`NN_U1102`) and the 60 portrait pieces
/// (`NN_U0001`..`NN_U0060`, kept in one layer because separate layers made
/// earned pieces disappear). The pieces own the rest, `MN_U1103`, `complete`
/// and `flash` included, which draw nothing at 15% completion.
const POWER_PORTRAIT_TOP: &[TopLayer] = &[
    ("Green board", "MenColPazUp0000", &["NN_U1101"]),
    ("Frame top", "MenColPazUp0000", &["NN_U1101"]),
    ("Frame bottom", "MenColPazUp0000", &["NN_U1101"]),
    ("Frame right", "MenColPazUp0000", &["NN_U1101"]),
    ("Frame", "MenColPazUp0000", &["NN_U1101"]),
    ("Checkerboard", "MenColPazUp0000", &["NN_U1102"]),
    ("Portrait pieces", "MenColPazUp0000", &[]),
];

/// The Power Portrait's bottom models split by mesh node: `NN_B1000` is the
/// Current Completion banner and its ring in one mesh, `NN_B1001` the
/// percentage's digits. `pPlane1` and `comp` draw nothing; the Message
/// layer owns `pPlane1` so the line of words has a layer of its own.
const POWER_PORTRAIT_BOTTOM: &[TopLayer] = &[
    ("Background", "MenCmnBg0000", &[]),
    ("Message", "MenColPazBt0001", &["pPlane1"]),
    ("Completion badge", "MenColPazBt0001", &["NN_B1000", "comp"]),
    ("Completion number", "MenColPazBt0001", &["NN_B1001"]),
];

/// The Power Portrait's bottom Board (MENUID 47), back to front, then Back.
/// Node layers are cut at their boxes, so each box covers its artwork.
const POWER_PORTRAIT: &[(&str, [f32; 4])] = &[
    ("Background", [0.0, 0.0, 320.0, 240.0]),
    ("Message", [0.0, 0.0, 320.0, 56.0]),
    ("Completion badge", [8.0, 78.0, 280.0, 108.0]),
    ("Completion number", [184.0, 100.0, 96.0, 76.0]),
    ("CmnBack0000", [0.0, 190.0, 60.0, 50.0]),
];

/// Armory Controls are cut from the shared Board: their names, values,
/// rows and highlights are text and models drawn across the whole screen.
const GEAR: &[(&str, [f32; 4])] = &[
    ("MenEquipBt0001", [0.0, 0.0, 320.0, 142.0]),
    ("MenEquipBt0002", [128.0, 136.0, 192.0, 104.0]),
    ("MenEquipBt9999", [0.0, 190.0, 60.0, 50.0]),
];
/// Category tiles in native order: All, Blade, ?, Claws, Bow, ?, Club, ?, ?, Arm.
const CATEGORIES: &[(&str, [f32; 4])] = &[
    ("MenEquipBt0102", [56.0, 8.0, 132.0, 40.0]),
    ("MenEquipBt0103", [184.0, 8.0, 126.0, 40.0]),
    ("MenEquipBt0104", [56.0, 44.0, 132.0, 38.0]),
    ("MenEquipBt0105", [184.0, 44.0, 126.0, 38.0]),
    ("MenEquipBt0106", [56.0, 78.0, 132.0, 38.0]),
    ("MenEquipBt0107", [184.0, 78.0, 126.0, 38.0]),
    ("MenEquipBt0108", [56.0, 112.0, 132.0, 38.0]),
    ("MenEquipBt0109", [184.0, 112.0, 126.0, 38.0]),
    ("MenEquipBt0110", [56.0, 146.0, 132.0, 38.0]),
    ("MenEquipBt0111", [184.0, 146.0, 126.0, 38.0]),
    ("MenEquipBt9999", [0.0, 190.0, 60.0, 50.0]),
];
const WEAPON_LIST: &[(&str, [f32; 4])] = &[
    ("MenEquipBt0123", [0.0, 0.0, 146.0, 22.0]),
    ("MenEquipBt0121", [146.0, 0.0, 174.0, 22.0]),
    ("MenEquipBt0120", [0.0, 22.0, 320.0, 194.0]),
    ("MenEquipBt0122", [100.0, 203.0, 220.0, 37.0]),
    ("MenEquipBt9999", [0.0, 190.0, 60.0, 50.0]),
];
const POWERS: &[(&str, [f32; 4])] = &[
    ("MenEquipBt0204", [0.0, 0.0, 146.0, 24.0]),
    ("MenEquipBt0212", [146.0, 0.0, 174.0, 24.0]),
    ("MenEquipBt0203", [0.0, 24.0, 148.0, 170.0]),
    ("MenEquipBt0211", [146.0, 24.0, 174.0, 170.0]),
    ("MenEquipBt0205", [60.0, 192.0, 260.0, 48.0]),
    ("MenEquipBt9999", [0.0, 190.0, 60.0, 50.0]),
];

const HINT_BOTTOM: Option<[f32; 4]> = Some([0.0, 210.0, 400.0, 30.0]);
const HINT_TOP: Option<[f32; 4]> = Some([0.0, 0.0, 400.0, 30.0]);
const HINT_PRACTICE: Option<[f32; 4]> = Some([0.0, 0.0, 400.0, 108.0]);
const HINT_IDOL: Option<[f32; 4]> = Some([0.0, 170.0, 400.0, 70.0]);
const HINT_TREASURE: Option<[f32; 4]> = Some([0.0, 190.0, 400.0, 50.0]);
const HINT_VAULT: Option<[f32; 4]> = Some([0.0, 200.0, 400.0, 40.0]);

/// how one Screen places its scene models, named rather than indexed.
#[derive(Clone, Copy)]
pub(super) enum LayoutKind {
    /// no layout stage yet: the in-game Screens.
    None,
    /// chapter artwork above its controls.
    Chapter,
    /// animated 3D books, Controls and a separately editable information Board.
    FileSelect,
    /// the game's fixed board of models.
    Group { group: &'static [(&'static str, [f32; 4])], hint: Option<[f32; 4]>, details: bool, heart: bool, top_layers: &'static [TopLayer] },
    /// Controls cut from the whole native Board, beside the details card.
    Board { group: &'static [(&'static str, [f32; 4])], hint: Option<[f32; 4]>, top_layers: &'static [TopLayer], bottom_layers: &'static [TopLayer], texture_layers: &'static [TextureLayer] },
    /// Idol Toss's counters, Back and launcher, placed apart.
    Idol,
}

impl LayoutKind {
    pub fn hint(self) -> Option<[f32; 4]> {
        match self {
            LayoutKind::None | LayoutKind::Chapter | LayoutKind::FileSelect => None,
            LayoutKind::Group { hint, .. } | LayoutKind::Board { hint, .. } => hint,
            LayoutKind::Idol => HINT_IDOL,
        }
    }

    pub fn details(self) -> bool {
        match self {
            LayoutKind::Group { details, .. } => details,
            LayoutKind::FileSelect | LayoutKind::Board { .. } => true,
            LayoutKind::None | LayoutKind::Chapter | LayoutKind::Idol => false,
        }
    }

    pub fn group(self) -> &'static [(&'static str, [f32; 4])] {
        match self {
            LayoutKind::Group { group, .. } | LayoutKind::Board { group, .. } => group,
            LayoutKind::FileSelect => FILE_SELECT,
            _ => &[],
        }
    }

    pub fn top_layers(self) -> &'static [TopLayer] {
        match self {
            LayoutKind::Board { top_layers, .. } | LayoutKind::Group { top_layers, .. } => top_layers,
            LayoutKind::Idol => IDOL_TOSS_TOP,
            _ => &[],
        }
    }

    /// top layers drawn by moving a texture inside its model's mesh.
    pub fn texture_layers(self) -> &'static [TextureLayer] {
        match self { LayoutKind::Board { texture_layers, .. } => texture_layers, _ => &[] }
    }

    /// node layers of the bottom Board, named in `group` by layer name.
    pub fn bottom_layers(self) -> &'static [TopLayer] {
        match self { LayoutKind::Board { bottom_layers, .. } => bottom_layers, _ => &[] }
    }

    pub fn heart(self) -> bool {
        matches!(self, LayoutKind::Group { heart: true, .. })
    }
}

/// one Screen's row. Fields the current slices do not read yet are kept so
/// the row shape is the same when the remaining stages join.
pub(super) struct ScreenSpec {
    pub id: Screen,
    #[allow(dead_code)]
    pub family: Family,
    pub identity: Identity,
    /// where this Screen's calls start in the shared call table.
    pub first_call: usize,
    #[allow(dead_code)]
    pub input: InputMode,
    #[allow(dead_code)]
    pub fallback: &'static str,
    pub outline: Option<OutlineFn>,
    pub activate: Activate,
    pub layout: LayoutKind,
    /// Keep this Screen's native layout outside the menu editor.
    pub editor_only_layout: bool,
    /// the declared High Refresh Mode rate, overridable per run by
    /// `ScreenTransform::set_rate`.
    pub rate: ScreenRate,
}

impl ScreenSpec {
    const fn editor_only(mut self) -> Self {
        self.editor_only_layout = true;
        self
    }

    pub fn calls(&self) -> &'static [ToTop] {
        match self.identity {
            Identity::CallSites(calls) => &calls[self.first_call..],
            Identity::Vtable { .. } | Identity::TaskProbe { .. } => &[],
        }
    }

    pub fn update(&self) -> Option<u32> {
        match self.identity {
            Identity::Vtable { update, .. } => Some(update),
            Identity::CallSites(_) | Identity::TaskProbe { .. } => None,
        }
    }

    pub fn vtable(&self) -> Option<u32> {
        match self.identity {
            Identity::Vtable { vtable, .. } => Some(vtable),
            Identity::CallSites(_) | Identity::TaskProbe { .. } => None,
        }
    }
}

/// the update function of each Scripted Menu, in registry order. Kept
/// separately so `PLACES` can read it in a const context.
/// Together (`MENUID_ONLINE_TOP`, MENUID 15): the paper and title, one
/// silhouette scene per Control (only the outlined one's shows), the Battle
/// Stats card, and the rows of pictures that count opponents defeated while
/// the card is hidden. The paper's, title's, arrow's and tallies' models
/// have no mesh nodes. The card's words are glyphs (`TOP_WORDS`).
const TOGETHER_TOP: &[TopLayer] = &[
    ("Paper background", "MenOnlineTopUp0000", &[]),
    ("Paper left leaves", "MenOnlineTopUp0000", &["mesh1"]),
    ("Paper right leaves", "MenOnlineTopUp0000", &["mesh2"]),
    ("Paper sword", "MenOnlineTopUp0000", &["mesh2"]),
    ("Paper left ornament", "MenOnlineTopUp0000", &["mesh3"]),
    ("Paper wing", "MenOnlineTopUp0000", &["mesh4"]),
    ("Paper right ornament", "MenOnlineTopUp0000", &["mesh5"]),
    ("Paper black sword", "MenOnlineTopUp0000", &["mesh5"]),
    ("Paper emblem", "MenOnlineTopUp0000", &["mesh6"]),
    ("Far Away globe", "MenOnlineTopUp0001", &[]),
    ("Far Away fighter 1", "MenOnlineTopUp0001", &["fighter_01", "f01L", "f01_ctr", "f01R"]),
    ("Far Away fighter 2", "MenOnlineTopUp0001", &["fighter_02", "f02L", "f01_ctr1", "f02R"]),
    ("Far Away fighter 3", "MenOnlineTopUp0001", &["fighter_03", "f03L", "f01_ctr2", "f03R"]),
    ("Hint bar", "MenOnlineTopUp8888", &["mesh0"]),
    ("Title icon", "MenOnlineTopUp8888", &["mesh1"]),
    ("Title icon lines", "MenOnlineTopUp8888", &["mesh2"]),
    ("Corner decoration", "MenOnlineTopUp8888", &["mesh3"]),
    ("Title flourish", "MenOnlineTopUp8888", &["mesh4"]),
    ("Page title", "MenOnlineTopUp8888", &[]),
    ("Stats card", "MenOnlineTopUp9999", &[]),
    ("Stats bar 1", "MenOnlineTopUp9999", &["subBase_99"]),
    ("Stats bar 2", "MenOnlineTopUp9999", &["subBase_99"]),
    ("Stats bar 3", "MenOnlineTopUp9999", &["subBase_99"]),
    ("Stats icon 1", "MenOnlineTopUp9999", &["icon_99"]),
    ("Stats icon 2", "MenOnlineTopUp9999", &["icon_99"]),
    ("Stats icon 3", "MenOnlineTopUp9999", &["icon_99"]),
    ("Stats crown", "MenOnlineTopUp9999", &["king_99"]),
    ("Battle Stats title", "MenOnlineTopUp9999", &["lang_99"]),
    ("Nearby house", "MenOnlineTopUp0002", &[]),
    ("Nearby fighter 1", "MenOnlineTopUp0002", &["fighter_04", "cc4L", "ctr6", "cc4R"]),
    ("Nearby fighter 2", "MenOnlineTopUp0002", &["fighter_05", "cc5L", "cc5R", "ctr5"]),
    ("Gear fighter 1", "MenOnlineTopUp0003", &["buki1", "cc1", "cc1L", "cc1R", "kiseki1"]),
    ("Gear fighter 2", "MenOnlineTopUp0003", &["buki2", "cc2", "cc2L", "cc2R", "kiseki2"]),
    ("Gear fighter 3", "MenOnlineTopUp0003", &["buki3", "cc3", "cc3L", "cc3R", "kiseki3"]),
    ("Back arrow", "MenOnlineTopUp0004", &[]),
    ("Stick tally", "MenOnlineTopUp9991", &[]),
    ("Knife tally", "MenOnlineTopUp9992", &[]),
    ("Sword tally", "MenOnlineTopUp9993", &[]),
    ("Medal tally", "MenOnlineTopUp9994", &[]),
    ("Gem tally", "MenOnlineTopUp9995", &[]),
    ("Crown tally", "MenOnlineTopUp9996", &[]),
];
/// Together (`MENUID_ONLINE_TOP`, MENUID 15): Far Away, Nearby, Gear, Show/Hide Stats, Back.
const TOGETHER: &[(&str, [f32; 4])] = &[
    ("MenOnlineTopBt0001", [0.0, 14.0, 285.0, 112.0]),
    ("MenOnlineTopBt0002", [25.0, 90.0, 285.0, 112.0]),
    ("MenOnlineTopBt0003", [164.0, 180.0, 154.0, 60.0]),
    ("MenOnlineTopBt0004", [146.0, 0.0, 174.0, 32.0]),
    ("CmnBack0000", [3.0, 198.0, 48.0, 42.0]),
];

/// Controls of a `LayoutKind::Group` Screen whose label is words of the
/// bottom text pass, not a texture on their mesh. They are drawn whole, in
/// a band the words follow (`whole_card`), and take only those anchored in
/// their box.
pub(super) const WORD_CONTROLS: &[(Screen, &str)] = &[
    // "Show/Hide Stats"
    (Screen::Together, "MenOnlineTopBt0004"),
];

pub(super) const SCRIPTED_UPDATES: [u32; 35] = [
    0x002A3EC4, 0x002A3FCC, 0x002A3F9C, 0x00224BA0, 0x001ECB4C, 0x00224C18, 0x001B4C74, 0x001ECBBC, 0x00224BD4,
    0x001ECBF4, 0x0016756C, 0x002A4070, 0x002ECCF4, 0x002A1FD8, 0x002B6DB8, 0x00238CBC, 0x001C9734, 0x00230B5C,
    0x002BB14C, 0x0019CDC8, 0x0019BDC4, 0x0023A9FC, 0x001B4D58, 0x0018AF44, 0x00224B80, 0x001B4D4C, 0x001B4D70,
    0x0018AEB8, 0x00260868, 0x001B4D28, 0x001B4DC4, 0x001B4CB4, 0x00167410, 0x001ED480, 0x002609A4,
];

pub(super) const SCRIPTED_COUNT: usize = SCRIPTED_UPDATES.len();

impl Activate {
    const fn input(self) -> InputMode {
        match self {
            Activate::Call(address) => InputMode::PressA(address),
            Activate::Touch => InputMode::ClickAsTouch,
            Activate::None => InputMode::TouchesOnly,
        }
    }
}

macro_rules! scripted {
    ($index:expr, $id:ident, $vtable:expr, $outline:path, $activate:expr, $layout:expr) => {{
        let activate = $activate;
        ScreenSpec {
            id: Screen::$id,
            family: Family::Scripted,
            identity: Identity::Vtable { vtable: $vtable, update: SCRIPTED_UPDATES[$index] },
            first_call: 0,
            input: activate.input(),
            fallback: "ZAKURO_MENUS_TOP",
            outline: Some($outline),
            activate,
            layout: $layout,
            editor_only_layout: false,
            rate: ScreenRate::Host,
        }
    }};
}

pub(super) static SCREENS: &[ScreenSpec] = &[
    scripted!(0, FileSelect, 0x00CEC3F4, outline_file, Activate::Call(0x003374D0), LayoutKind::FileSelect),
    scripted!(1, ChapterSelect, 0x00CF243C, outline_chapter, Activate::Call(0x003675C0), LayoutKind::Chapter),
    scripted!(2, MainMenu, 0x00CFBD9C, outline_buttons, Activate::Call(0x0036F59C), LayoutKind::Group { group: MAIN, hint: HINT_BOTTOM, details: false, heart: false, top_layers: MAIN_TOP }),
    scripted!(3, Options, 0x00CEAE98, outline_queued, Activate::Call(0x002FB9E0), LayoutKind::Group { group: OPTIONS, hint: HINT_BOTTOM, details: false, heart: false, top_layers: OPTIONS_TOP }),
    scripted!(4, Other, 0x00CF2368, outline_other, Activate::Call(0x002D50FC), LayoutKind::Group { group: OTHER, hint: HINT_BOTTOM, details: false, heart: false, top_layers: OTHER_TOP }),
    scripted!(5, Controls, 0x00CF84DC, outline_controls, Activate::Call(0x003186E8), LayoutKind::Group { group: CONTROLS, hint: HINT_BOTTOM, details: false, heart: false, top_layers: CONTROLS_TOP }),
    scripted!(6, ReticleCamera, 0x00CF9B60, outline_queued, Activate::Call(0x0029B26C), LayoutKind::Group { group: RETICLE_CAMERA, hint: HINT_BOTTOM, details: false, heart: false, top_layers: RETICLE_CAMERA_TOP }),
    scripted!(7, Subtitles, 0x00CFA034, outline_subtitles, Activate::Call(0x002E5448), LayoutKind::Group { group: SUBTITLES, hint: None, details: true, heart: false, top_layers: SUBTITLES_TOP }),
    scripted!(8, Volume, 0x00CF2390, outline_volume, Activate::Call(0x002D56CC), LayoutKind::Group { group: VOLUME, hint: HINT_BOTTOM, details: false, heart: false, top_layers: VOLUME_TOP }),
    scripted!(9, Profile, 0x00CF8E8C, outline_profile, Activate::Call(0x002E2F4C), LayoutKind::Group { group: PROFILE, hint: HINT_BOTTOM, details: false, heart: false, top_layers: PROFILE_TOP }),
    scripted!(10, ProfileYesNo, 0x00CEC41C, outline_yes_no, Activate::Call(0x001C16D4), LayoutKind::Group { group: PROFILE_CHOICE, hint: HINT_BOTTOM, details: false, heart: false, top_layers: PROFILE_CHOICE_TOP }),
    scripted!(11, SpotPassDialog, 0x00CF8270, outline_dialog, Activate::Call(0x00314DF8), LayoutKind::Group { group: SPOTPASS_CHOICE, hint: HINT_BOTTOM, details: false, heart: false, top_layers: SPOTPASS_TOP }),
    scripted!(12, SoloHub, 0x00CFC3D0, outline_solo, Activate::Call(0x00370300), LayoutKind::Group { group: SOLO, hint: HINT_BOTTOM, details: false, heart: true, top_layers: SOLO_TOP }),
    scripted!(13, ArmsAltar, 0x00CFCA28, outline_altar, Activate::Call(0x00322C34), LayoutKind::Group { group: ALTAR, hint: HINT_BOTTOM, details: false, heart: false, top_layers: ALTAR_TOP }),
    scripted!(14, ArmoryGear, 0x00CEC2B8, outline_armory, Activate::None, LayoutKind::Board { group: GEAR, hint: HINT_TOP, top_layers: GEAR_TOP, bottom_layers: &[], texture_layers: &[] }).editor_only(),
    scripted!(15, ArmoryRedeemHearts, 0x00CEFCA8, outline_armory, Activate::None, LayoutKind::Board { group: REDEEM, hint: None, top_layers: REDEEM_TOP, bottom_layers: &[], texture_layers: &[] }).editor_only(),
    scripted!(16, ArmoryConvertToHearts, 0x00CEEBFC, outline_armory, Activate::None, LayoutKind::Board { group: CONVERT, hint: None, top_layers: CONVERT_TOP, bottom_layers: &[], texture_layers: &[] }).editor_only(),
    scripted!(17, ArmoryFuseWeapons, 0x00CEE148, outline_armory, Activate::None, LayoutKind::Board { group: FUSE, hint: HINT_BOTTOM, top_layers: FUSE_TOP, bottom_layers: FUSE_BOTTOM, texture_layers: &[] }).editor_only(),
    scripted!(18, ArmoryPowers, 0x00CEC2E0, outline_armory, Activate::None, LayoutKind::Board { group: POWERS, hint: None, top_layers: POWERS_TOP, bottom_layers: &[], texture_layers: &[] }).editor_only(),
    scripted!(19, ArmoryWeapons, 0x00CEE1E8, outline_armory, Activate::None, LayoutKind::Board { group: WEAPON_LIST, hint: HINT_BOTTOM, top_layers: WEAPONS_TOP, bottom_layers: &[], texture_layers: &[] }).editor_only(),
    scripted!(20, ArmoryCategories, 0x00CEE1C0, outline_armory, Activate::None, LayoutKind::Board { group: CATEGORIES, hint: HINT_TOP, top_layers: CATEGORIES_TOP, bottom_layers: &[], texture_layers: &[] }).editor_only(),
    scripted!(21, PracticeRange, 0x00CF0154, outline_practice, Activate::Call(0x0030B5B4), LayoutKind::Group { group: PRACTICE, hint: HINT_PRACTICE, details: false, heart: false, top_layers: PRACTICE_TOP }),
    scripted!(22, IdolTossSolo, 0x00CF9400, outline_idol, Activate::Touch, LayoutKind::Idol),
    scripted!(23, TreasureHunt, 0x00CEEDD8, outline_treasure, Activate::Touch, LayoutKind::Group { group: TREASURE, hint: HINT_TREASURE, details: false, heart: false, top_layers: TREASURE_TOP }).editor_only(),
    scripted!(24, Vault, 0x00CF8248, outline_vault, Activate::Call(0x00345FDC), LayoutKind::Group { group: VAULT, hint: HINT_VAULT, details: false, heart: false, top_layers: VAULT_TOP }),
    scripted!(25, IdolTossVault, 0x00CF9400, outline_idol, Activate::Touch, LayoutKind::Idol),
    scripted!(26, Idols, 0x00CF93D8, outline_none, Activate::Touch, LayoutKind::Board { group: IDOLS, hint: None, top_layers: IDOLS_TOP, bottom_layers: IDOLS_BOTTOM, texture_layers: IDOLS_TEXTURE }),
    scripted!(27, PowerPortrait, 0x00CF9388, outline_none, Activate::Touch, LayoutKind::Board { group: POWER_PORTRAIT, hint: None, top_layers: POWER_PORTRAIT_TOP, bottom_layers: POWER_PORTRAIT_BOTTOM, texture_layers: &[] }),
    scripted!(28, ChapterResults, 0x00CF7414, outline_none, Activate::Touch, LayoutKind::Board { group: RESULTS, hint: None, top_layers: RESULTS_TOP, bottom_layers: RESULTS_BOTTOM, texture_layers: &[] }),
    scripted!(29, MusicGallery, 0x00CFB010, outline_none, Activate::Touch, LayoutKind::Board { group: MUSIC_GALLERY, hint: None, top_layers: MUSIC_GALLERY_TOP, bottom_layers: MUSIC_GALLERY_BOTTOM, texture_layers: &[] }),
    scripted!(30, Offering, 0x00CF8AC0, outline_none, Activate::Touch, LayoutKind::Board { group: OFFERING, hint: None, top_layers: OFFERING_TOP, bottom_layers: OFFERING_BOTTOM, texture_layers: &[] }),
    scripted!(31, Records, 0x00CF93B0, outline_none, Activate::Touch, LayoutKind::Board { group: RECORDS, hint: None, top_layers: RECORDS_TOP, bottom_layers: RECORDS_BOTTOM, texture_layers: &[] }),
    scripted!(32, ImFinished, 0x00CEE198, outline_continue, Activate::Call(0x001F8228), LayoutKind::Board { group: IM_FINISHED, hint: None, top_layers: IM_FINISHED_TOP, bottom_layers: IM_FINISHED_BOTTOM, texture_layers: &[] }),
    // the birthday picker a new file asks for after its name, a mode of
    // Profile Yes/No's class (MENUID_SELNAME) with its own object: its
    // Controls cut from the bottom beside the file card, a click a touch
    scripted!(33, BirthdayEntry, 0x00CA046C, outline_none, Activate::Touch, LayoutKind::Group { group: BIRTHDAY, hint: HINT_BOTTOM, details: false, heart: false, top_layers: PROFILE_CHOICE_TOP }),
    scripted!(34, Together, 0x00CEECCC, outline_together, Activate::Touch, LayoutKind::Group { group: TOGETHER, hint: HINT_BOTTOM, details: false, heart: false, top_layers: TOGETHER_TOP }),
    ScreenSpec {
        id: Screen::FiendsCauldron,
        family: Family::Cauldron,
        identity: Identity::TaskProbe { show: CAULDRON },
        first_call: 0,
        input: InputMode::TouchesOnly,
        fallback: "ZAKURO_CAULDRON_TOP",
        outline: None,
        activate: Activate::Touch,
        layout: LayoutKind::None,
        editor_only_layout: false,
        rate: ScreenRate::Host,
    },
    ScreenSpec {
        id: Screen::Pause,
        family: Family::InGame,
        identity: Identity::CallSites(&PAUSE_MENU),
        first_call: 0,
        input: InputMode::TouchesOnly,
        fallback: "ZAKURO_PAUSE_TOP",
        outline: None,
        activate: Activate::Touch,
        layout: LayoutKind::None,
        editor_only_layout: false,
        rate: ScreenRate::Host,
    },
    ScreenSpec {
        id: Screen::RetreatDialog,
        family: Family::InGame,
        identity: Identity::CallSites(&PAUSE_MENU),
        first_call: 1,
        input: InputMode::TouchesOnly,
        fallback: "ZAKURO_PAUSE_TOP",
        outline: None,
        activate: Activate::Touch,
        layout: LayoutKind::None,
        editor_only_layout: false,
        rate: ScreenRate::Host,
    },
    // the loading between an air and a land battle, drawn by the dialogs'
    // 2D context: its top pass's tip bar, Loading orb and Tip, and the
    // Midstage Progress words its bottom pass draws through the dialogs'
    // text calls, the shared call table's from DIALOG_TEXT_CALLS on
    ScreenSpec {
        id: Screen::MidstageLoading,
        family: Family::InGame,
        identity: Identity::CallSites(&PAUSE_MENU),
        first_call: DIALOG_TEXT_CALLS,
        input: InputMode::TouchesOnly,
        fallback: "ZAKURO_PAUSE_TOP",
        outline: None,
        activate: Activate::None,
        layout: LayoutKind::None,
        editor_only_layout: false,
        rate: ScreenRate::Host,
    },
];

/// where the dialogs' words start in the shared call table: the bottom
/// pass's text calls, which the Midstage Loading's words come through too.
const DIALOG_TEXT_CALLS: usize = 3;

/// a source rectangle on the game's screen and where it shows on the top
/// screen. Drawing, hit-testing and the future editor all use this mapping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub from: [f32; 4],
    pub to: [f32; 4],
}

impl Placement {
    pub fn map_x(&self, x: f32) -> f32 {
        self.to[0] + (x - self.from[0]) * self.to[2] / self.from[2]
    }

    pub fn unmap_x(&self, x: f32) -> f32 {
        self.from[0] + (x - self.to[0]) * self.from[2] / self.to[2]
    }

    pub fn map_point(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [
            self.to[0] + (x - self.from[0]) * self.to[2] / self.from[2],
            self.to[1] + (y - self.from[1]) * self.to[3] / self.from[3],
        ]
    }

    pub fn unmap_point(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [
            self.from[0] + (x - self.to[0]) * self.from[2] / self.to[2],
            self.from[1] + (y - self.to[1]) * self.from[3] / self.to[3],
        ]
    }

    /// where a box of from's screen, x, y, width and height, shows.
    pub fn to_box(&self, part: [f32; 4]) -> [f32; 4] {
        let [x, y] = self.map_point([part[0], part[1]]);
        [x, y, part[2] * self.to[2] / self.from[2], part[3] * self.to[3] / self.from[3]]
    }

    /// the same mapping over the whole top screen, 400 by 240: drawn with
    /// it, a part is moved and scaled as placed, and nothing of it is cut
    /// at its box's edges.
    pub fn whole(&self) -> Placement {
        let [x, y] = self.unmap_point([0.0, 0.0]);
        Placement { from: [x, y, 400.0 * self.from[2] / self.to[2], 240.0 * self.from[3] / self.to[3]], to: [0.0, 0.0, 400.0, 240.0] }
    }
}

/// the parts of the pause screen, each with its own placement: the kinds
/// of quad its flushes draw, and the top screen's own Hint and Paused
/// label. Center is the Panel: whatever no other part owns, such as an
/// Options page's sliders. New parts go last, so saved indices keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuadRole {
    Span = 0,
    Center = 1,
    LeftButton = 2,
    RightButton = 3,
    Corner = 4,
    Band = 5,
    OptionsButton = 6,
    Loot = 7,
    Row1 = 8,
    Row2 = 9,
    Row3 = 10,
    Row4 = 11,
    Back = 12,
    HintBar = 13,
    Hint = 14,
    PausedLabel = 15,
    Row5 = 16,
    Row6 = 17,
    Scrollbar = 18,
}

/// how many parts the pause screen has.
pub const PAUSE_PARTS: usize = 19;

impl QuadRole {
    pub const ALL: [QuadRole; PAUSE_PARTS] = [
        QuadRole::Span, QuadRole::Center, QuadRole::LeftButton, QuadRole::RightButton, QuadRole::Corner,
        QuadRole::Band, QuadRole::OptionsButton, QuadRole::Loot, QuadRole::Row1, QuadRole::Row2,
        QuadRole::Row3, QuadRole::Row4, QuadRole::Back, QuadRole::HintBar, QuadRole::Hint, QuadRole::PausedLabel,
        QuadRole::Row5, QuadRole::Row6, QuadRole::Scrollbar,
    ];

    /// the Options page's rows, top to bottom.
    pub const ROWS: [QuadRole; 6] = [QuadRole::Row1, QuadRole::Row2, QuadRole::Row3, QuadRole::Row4, QuadRole::Row5, QuadRole::Row6];

    /// the name in the rules' Rust, change requests and saved layouts.
    pub fn name(self) -> &'static str {
        [
            "span", "center", "left", "right", "corner", "band", "options", "loot",
            "row1", "row2", "row3", "row4", "back", "hint_bar", "hint", "label", "row5", "row6", "scrollbar",
        ][self as usize]
    }

    /// the editor's label, from GLOSSARY.md.
    pub fn label(self) -> &'static str {
        [
            "Dimming", "Panel", "Resume", "Retreat", "Remove Display", "Band", "Options", "Loot",
            "Option row 1", "Option row 2", "Option row 3", "Option row 4", "Back", "Hint bar", "Hint", "Paused label", "Option row 5", "Option row 6", "Scrollbar",
        ][self as usize]
    }

    /// where the game draws the part: the bottom screen's whole 320 for the
    /// dimming, the panel and the band, the part's box for the rest.
    pub fn from(self) -> [f32; 4] {
        let whole = [0.0, 0.0, 320.0, 240.0];
        let row = |index: f32| [ROW_BOX[0], ROW_BOX[1] + index * ROW_STEP, ROW_BOX[2], ROW_BOX[3]];
        match self {
            QuadRole::Span | QuadRole::Center | QuadRole::Band => whole,
            QuadRole::LeftButton => RESUME_BOX,
            QuadRole::RightButton => RETREAT_BOX,
            QuadRole::Corner => REMOVE_DISPLAY_BOX,
            QuadRole::OptionsButton => OPTIONS_BOX,
            QuadRole::Loot => LOOT_BOX,
            QuadRole::Row1 => row(0.0),
            QuadRole::Row2 => row(1.0),
            QuadRole::Row3 => row(2.0),
            QuadRole::Row4 => row(3.0),
            QuadRole::Row5 => row(3.0),
            QuadRole::Row6 => row(4.0),
            QuadRole::Scrollbar => super::pause_settings::SCROLLBAR,
            QuadRole::Back => BACK_BOX,
            QuadRole::HintBar => HINT_BAR_BOX,
            QuadRole::Hint => HINT_BOX,
            QuadRole::PausedLabel => PAUSED_LABEL_BOX,
        }
    }

    /// what the part is for as a Layer: the dimming and the band are
    /// Backgrounds, the panel and the Hint bar Boards, the buttons and rows
    /// Controls.
    pub fn layer_role(self) -> Role {
        match self {
            QuadRole::Span | QuadRole::Band => Role::Background,
            QuadRole::Center | QuadRole::HintBar => Role::Board,
            QuadRole::Hint => Role::Hint,
            QuadRole::Loot | QuadRole::PausedLabel => Role::Information,
            _ if self.control() => Role::Control,
            _ => Role::Decoration,
        }
    }

    /// whether the part is drawn by the top screen's own pass, in its 400
    /// across, rather than replayed from the bottom screen's 320.
    pub fn top(self) -> bool {
        matches!(self, QuadRole::HintBar | QuadRole::Hint | QuadRole::PausedLabel)
    }

    /// whether a click on the part touches the bottom screen there.
    pub fn control(self) -> bool {
        matches!(
            self,
            QuadRole::LeftButton | QuadRole::RightButton | QuadRole::Corner | QuadRole::OptionsButton
                | QuadRole::Row1 | QuadRole::Row2 | QuadRole::Row3 | QuadRole::Row4 | QuadRole::Row5 | QuadRole::Row6
                | QuadRole::Back | QuadRole::Scrollbar
        )
    }
}

impl From<QuadRole> for usize {
    fn from(role: QuadRole) -> usize {
        role as usize
    }
}

/// the most roles one Screen's layout seats: Pause's sixteen.
const ROLES: usize = PAUSE_PARTS;

/// how many roles the Fiend's Cauldron has.
const CAULDRON_ROLES: usize = 12;

/// one Screen's placements for a completed title frame, indexed by its
/// role enum (`QuadRole`, `CauldronRole`). A rule that was hidden has no
/// placement, so neither drawing nor hit-testing reaches it. The frame is
/// the title's own: a picture in between two titles' frames has no number
/// of its own, so it reuses the newer real frame's placements rather than
/// blending them.
#[derive(Clone, Copy, Debug)]
pub(super) struct ScreenLayout {
    frame: u64,
    placements: [Option<Placement>; ROLES],
}

impl ScreenLayout {
    pub fn place(&self, role: impl Into<usize>) -> Option<Placement> {
        self.placements[role.into()]
    }

    /// the completed title frame these placements were seated from.
    pub fn frame(&self) -> u64 {
        self.frame
    }
}

/// how one target rect follows the viewport: fixed size, narrowed by
/// `widen` about its anchor, stretched across the top screen, or fitted:
/// laid out for a screen `design_width` wide as shown, made evenly smaller
/// on a narrower one, by the edges its anchors say.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum RuleScale {
    #[allow(dead_code)]
    Fixed,
    Narrow,
    Stretch,
    Fit { design_width: f32 },
}

/// a rule is shown unless it was hidden, which layouts saved before rules
/// could be hidden have no word for.
fn shown() -> bool {
    true
}

/// one editable placement rule: the source box, the target box at 400 by
/// 240 (for `Fit`, at its design width as shown), the anchors it narrows
/// or fits about, how it follows the viewport, and whether it is shown.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlacementRule {
    pub from: [f32; 4],
    pub to: [f32; 4],
    pub anchor: f32,
    /// for `Fit`, where the room a smaller rule leaves goes: 0 keeps it by
    /// the top, 1 by the bottom. Layouts saved before it read 0.
    #[serde(default)]
    pub anchor_y: f32,
    pub scale: RuleScale,
    /// a hidden rule's group is drawn nowhere and takes no touches.
    #[serde(default = "shown")]
    pub visible: bool,
}

impl PlacementRule {
    pub fn placement(self, widen: f32) -> Placement {
        let widen = if widen.is_finite() && widen > 0.0 { widen } else { 1.0 };
        let [to_x, to_y, to_width, to_height] = self.to;
        let to = match self.scale {
            RuleScale::Fixed => self.to,
            RuleScale::Narrow => {
                let width = to_width / widen;
                [to_x + self.anchor * (to_width - width), to_y, width, to_height]
            }
            RuleScale::Stretch => [0.0, to_y, 400.0, to_height],
            RuleScale::Fit { design_width } => {
                // laid out on the screen as shown, 400 times widen across,
                // then squeezed back into the top screen's 400
                let shown = 400.0 * widen;
                let scale = (shown / design_width).min(1.0);
                let x = to_x * scale + self.anchor * (shown - design_width * scale);
                let y = to_y * scale + self.anchor_y * 240.0 * (1.0 - scale);
                [x / widen, y, to_width * scale / widen, to_height * scale]
            }
        };
        Placement { from: self.from, to }
    }

    /// the target box that places this rule at `to`, in the top screen's
    /// 400 by 240, at `widen`: what an editor drag writes back.
    pub fn target_for(self, widen: f32, to: [f32; 4]) -> [f32; 4] {
        let widen = if widen.is_finite() && widen > 0.0 { widen } else { 1.0 };
        let [x, y, width, height] = to;
        match self.scale {
            RuleScale::Fixed => to,
            RuleScale::Narrow => [x - self.anchor * (width * widen - width), y, width * widen, height],
            RuleScale::Stretch => [self.to[0], y, self.to[2], height],
            RuleScale::Fit { design_width } => {
                let shown = 400.0 * widen;
                let scale = (shown / design_width).min(1.0);
                let x = (x * widen - self.anchor * (shown - design_width * scale)) / scale;
                let y = (y - self.anchor_y * 240.0 * (1.0 - scale)) / scale;
                [x, y, width * widen / scale, height / scale]
            }
        }
    }
}

impl PlacementRule {
    /// the Layer rule that places this one's target the same at every
    /// width (ADR 0019, step 5): Fixed spans across in the squeezed 400
    /// and keeps its height; Stretch spans the whole width; Narrow keeps
    /// its size at the share of the room its anchor point sits at. Fit
    /// (the Cauldron's) stays Fit, its anchors the shares of the room they
    /// kept, laid out for its design width: resolve it in a window
    /// `[design_width, 240]` at the design (`RuledLayers::DESIGN`).
    pub fn layer_rule(self, role: Role) -> LayerRule {
        let [x, y, width, height] = self.to;
        let v = if role == Role::Background && y == 0.0 && height == 240.0 {
            Vertical::Span
        } else {
            Vertical::Top
        };
        let rule = |h, offset, size| LayerRule::new(role, Anchor { h, v }, offset, size, ScaleMode::Fixed, self.visible);
        match self.scale {
            RuleScale::Fixed => rule(Horizontal::Span, [x, y], [width, height]),
            RuleScale::Stretch => rule(Horizontal::Span, [0.0, y], [400.0, height]),
            RuleScale::Fit { design_width } => {
                // the box keeps `anchor` of the room across the window and
                // `anchor_y` of the room a smaller box leaves down it
                let anchor = Anchor { h: horizontal_at(self.anchor), v: vertical_at(self.anchor_y) };
                let offset = [x - self.anchor * (design_width - width), y + self.anchor_y * (height - 240.0)];
                LayerRule::new(role, anchor, offset, [width, height], ScaleMode::Fit, self.visible)
            }
            RuleScale::Narrow => {
                // a Narrow box's point at `anchor` along it is laid out at
                // the same share of the width it was at on 400
                let share = (x + self.anchor * width) / 400.0;
                rule(horizontal_at(share), [width * (share - self.anchor), y], [width, height])
            }
        }
    }
}

/// the pause screen's rules, one per part (`QuadRole`), as
/// `menu-layout.toml` kept them before ADR 0019's step 5: read from older
/// files and converted (`rules`). Rules saved before a part was split out
/// load with its default; Resume's, Retreat's and Remove Display's old
/// whole-screen defaults load as their boxes, which place them the same.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "SavedPauseRules")]
pub struct LegacyPauseRules {
    pub span: PlacementRule,
    pub center: PlacementRule,
    pub left: PlacementRule,
    pub right: PlacementRule,
    pub corner: PlacementRule,
    pub band: PlacementRule,
    pub options: PlacementRule,
    pub loot: PlacementRule,
    pub row1: PlacementRule,
    pub row2: PlacementRule,
    pub row3: PlacementRule,
    pub row4: PlacementRule,
    pub back: PlacementRule,
    pub hint_bar: PlacementRule,
    pub hint: PlacementRule,
    pub label: PlacementRule,
}

/// a saved list of Pause rules, any of them missing.
#[derive(Deserialize)]
struct SavedPauseRules {
    span: Option<PlacementRule>,
    center: Option<PlacementRule>,
    left: Option<PlacementRule>,
    right: Option<PlacementRule>,
    corner: Option<PlacementRule>,
    band: Option<PlacementRule>,
    options: Option<PlacementRule>,
    loot: Option<PlacementRule>,
    row1: Option<PlacementRule>,
    row2: Option<PlacementRule>,
    row3: Option<PlacementRule>,
    row4: Option<PlacementRule>,
    back: Option<PlacementRule>,
    hint_bar: Option<PlacementRule>,
    hint: Option<PlacementRule>,
    label: Option<PlacementRule>,
}

impl From<SavedPauseRules> for LegacyPauseRules {
    fn from(saved: SavedPauseRules) -> LegacyPauseRules {
        let default = LegacyPauseRules::default();
        // a whole-screen rule as Resume, Retreat and Remove Display had
        // before they had boxes: the same place, from their box
        let boxed = |saved: Option<PlacementRule>, default: PlacementRule, offset: f32| match saved {
            Some(rule) if rule == whole_pause_rule(offset, rule.anchor, rule.visible) => PlacementRule { visible: rule.visible, ..default },
            Some(rule) => rule,
            None => default,
        };
        LegacyPauseRules {
            span: saved.span.unwrap_or(default.span),
            center: saved.center.unwrap_or(default.center),
            left: boxed(saved.left, default.left, 0.0),
            right: boxed(saved.right, default.right, 2.0 * PAUSE_MENU_OFFSET),
            corner: boxed(saved.corner, default.corner, 2.0 * PAUSE_MENU_OFFSET),
            band: saved.band.unwrap_or(default.band),
            options: saved.options.unwrap_or(default.options),
            loot: saved.loot.unwrap_or(default.loot),
            row1: saved.row1.unwrap_or(default.row1),
            row2: saved.row2.unwrap_or(default.row2),
            row3: saved.row3.unwrap_or(default.row3),
            row4: saved.row4.unwrap_or(default.row4),
            back: saved.back.unwrap_or(default.back),
            hint_bar: saved.hint_bar.unwrap_or(default.hint_bar),
            hint: saved.hint.unwrap_or(default.hint),
            label: saved.label.unwrap_or(default.label),
        }
    }
}

/// the rule Resume, Retreat and Remove Display had before they had boxes.
fn whole_pause_rule(offset: f32, anchor: f32, visible: bool) -> PlacementRule {
    PlacementRule { from: [0.0, 0.0, 320.0, 240.0], to: [offset, 0.0, 320.0, 240.0], anchor, anchor_y: 0.0, scale: RuleScale::Narrow, visible }
}

/// the boxes of the bottom screen's 320 by 240 the pause screen's parts are
/// drawn in: Resume, Retreat and Remove Display by its edges, the Options
/// button on the first page, the loot below it, the Options page's four
/// rows and its Back.
pub(super) const RESUME_BOX: [f32; 4] = [0.0, 55.0, 148.0, 56.0];
pub(super) const RETREAT_BOX: [f32; 4] = [172.0, 55.0, 148.0, 56.0];
pub(super) const REMOVE_DISPLAY_BOX: [f32; 4] = [193.0, 204.0, 127.0, 36.0];
const OPTIONS_BOX: [f32; 4] = [26.0, 119.0, 268.0, 30.0];
const LOOT_BOX: [f32; 4] = [3.0, 157.0, 71.0, 36.0];
/// the Options page's first row; the next are ROW_STEP lower.
const ROW_BOX: [f32; 4] = [26.0, 47.0, 268.0, 30.0];
pub(super) const ROW_STEP: f32 = 27.0;
const BACK_BOX: [f32; 4] = [2.0, 197.0, 47.0, 41.0];
/// and the top screen's own: the Hint's bar across its foot, the Hint's
/// words on it, and the Paused label in the top left corner.
const HINT_BAR_BOX: [f32; 4] = [0.0, 186.0, 400.0, 54.0];
const HINT_BOX: [f32; 4] = [90.0, 205.0, 220.0, 16.0];
const PAUSED_LABEL_BOX: [f32; 4] = [0.0, 5.0, 172.0, 34.0];

impl Default for LegacyPauseRules {
    fn default() -> LegacyPauseRules {
        let from = [0.0, 0.0, 320.0, 240.0];
        let rule = |to, anchor| PlacementRule { from, to, anchor, anchor_y: 0.0, scale: RuleScale::Narrow, visible: true };
        // a box of the bottom screen, moved right by `offset` and narrowed
        // about the bottom screen's x `about`, as the whole screen was
        let part = |from: [f32; 4], offset: f32, about: f32| PlacementRule {
            from,
            to: [from[0] + offset, from[1], from[2], from[3]],
            anchor: (about - from[0]) / from[2],
            anchor_y: 0.0,
            scale: RuleScale::Narrow,
            visible: true,
        };
        let middle = |from| part(from, PAUSE_MENU_OFFSET, 160.0);
        let row = |index: f32| middle([ROW_BOX[0], ROW_BOX[1] + index * ROW_STEP, ROW_BOX[2], ROW_BOX[3]]);
        // the top screen's own parts stay where the game draws them, and
        // narrow on a wider one as its other 2D does: the Hint about the
        // middle, the Paused label by the left edge, the bar not at all
        let top = |from: [f32; 4], about: f32, scale| PlacementRule { from, to: from, anchor: (about - from[0]) / from[2], anchor_y: 0.0, scale, visible: true };
        LegacyPauseRules {
            span: PlacementRule { scale: RuleScale::Stretch, ..rule([0.0, 0.0, 400.0, 240.0], 0.0) },
            center: rule([PAUSE_MENU_OFFSET, 0.0, 320.0, 240.0], 0.5),
            left: part(RESUME_BOX, 0.0, 0.0),
            right: part(RETREAT_BOX, 2.0 * PAUSE_MENU_OFFSET, 320.0),
            corner: part(REMOVE_DISPLAY_BOX, 2.0 * PAUSE_MENU_OFFSET, 320.0),
            band: PlacementRule { scale: RuleScale::Stretch, ..rule([0.0, 0.0, 400.0, 240.0], 0.0) },
            options: middle(OPTIONS_BOX),
            loot: middle(LOOT_BOX),
            row1: row(0.0),
            row2: row(1.0),
            row3: row(2.0),
            row4: row(3.0),
            back: middle(BACK_BOX),
            hint_bar: top(HINT_BAR_BOX, 0.0, RuleScale::Fixed),
            hint: top(HINT_BOX, 200.0, RuleScale::Narrow),
            label: top(PAUSED_LABEL_BOX, 0.0, RuleScale::Narrow),
        }
    }
}

impl LegacyPauseRules {
    pub fn rule(&self, role: QuadRole) -> PlacementRule {
        match role {
            QuadRole::Span => self.span,
            QuadRole::Center => self.center,
            QuadRole::LeftButton => self.left,
            QuadRole::RightButton => self.right,
            QuadRole::Corner => self.corner,
            QuadRole::Band => self.band,
            QuadRole::OptionsButton => self.options,
            QuadRole::Loot => self.loot,
            QuadRole::Row1 => self.row1,
            QuadRole::Row2 => self.row2,
            QuadRole::Row3 => self.row3,
            QuadRole::Row4 => self.row4,
            QuadRole::Row5 | QuadRole::Row6 | QuadRole::Scrollbar => {
                let from = role.from();
                PlacementRule {
                    from,
                    to: [from[0] + PAUSE_MENU_OFFSET, from[1], from[2], from[3]],
                    anchor: (160.0 - from[0]) / from[2],
                    anchor_y: 0.0,
                    scale: RuleScale::Narrow,
                    visible: true,
                }
            }
            QuadRole::Back => self.back,
            QuadRole::HintBar => self.hint_bar,
            QuadRole::Hint => self.hint,
            QuadRole::PausedLabel => self.label,
        }
    }

    /// the same places as Layer rules.
    pub fn rules(&self) -> PauseRules {
        PauseRules(QuadRole::ALL.map(|role| {
            let mut rule = self.rule(role).layer_rule(role.layer_role());
            // The Options band is a slice of the source box and must stay
            // beside its row when the dimming grows vertically.
            if role == QuadRole::Band {
                rule.anchor.v = Vertical::Top;
            }
            if role == QuadRole::Corner {
                rule.anchor.v = Vertical::Bottom;
                rule.offset[1] += rule.size[1] - 240.0;
            }
            rule
        }))
    }
}

/// Pause's Layers, one per part (`QuadRole`), each with a rule, keyed by
/// the part's name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PauseRules([LayerRule; PAUSE_PARTS]);

impl Default for PauseRules {
    fn default() -> PauseRules {
        LegacyPauseRules::default().rules()
    }
}

impl RuledLayers for PauseRules {
    const SCREEN: &'static str = "Pause";
    const LAYERS: &'static [(&'static str, &'static str)] = &[
        ("span", "Dimming"), ("center", "Panel"), ("left", "Resume"), ("right", "Retreat"), ("corner", "Remove Display"),
        ("band", "Band"), ("options", "Options"), ("loot", "Loot"), ("row1", "Option row 1"), ("row2", "Option row 2"),
        ("row3", "Option row 3"), ("row4", "Option row 4"), ("back", "Back"), ("hint_bar", "Hint bar"), ("hint", "Hint"),
        ("label", "Paused label"), ("row5", "Option row 5"), ("row6", "Option row 6"), ("scrollbar", "Scrollbar"),
    ];

    fn rule(&self, index: usize) -> LayerRule {
        self.0[index]
    }

    fn set_rule(&mut self, index: usize, rule: LayerRule) {
        self.0[index] = rule;
    }
}

impl PauseRules {
    pub fn rule(&self, role: QuadRole) -> LayerRule {
        self.0[role as usize]
    }

    pub fn rule_mut(&mut self, role: QuadRole) -> &mut LayerRule {
        &mut self.0[role as usize]
    }

    /// seats the rules for a completed title frame. `frame` is the title's
    /// own: in-between pictures never seat a second, blended layout.
    pub(super) fn layout(self, frame: u64, top: impl Into<ReplaySize>) -> ScreenLayout {
        let size = top.into().0;
        let mut placements = [None; ROLES];
        for role in QuadRole::ALL {
            let rule = self.rule(role);
            placements[role as usize] = rule.visible.then(|| Placement { from: role.from(), to: rule.squeezed_on(size, [400.0, 240.0]) });
        }
        ScreenLayout { frame, placements }
    }
}

/// the Retreat Dialog's rules as `menu-layout.toml` kept them before ADR
/// 0019's step 5, read from older files and converted (`rules`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegacyDialogRules {
    pub span: PlacementRule,
    pub panel: PlacementRule,
}

impl Default for LegacyDialogRules {
    fn default() -> LegacyDialogRules {
        let pause = LegacyPauseRules::default();
        LegacyDialogRules { span: pause.span, panel: pause.center }
    }
}

impl LegacyDialogRules {
    /// the same places as Layer rules.
    pub fn rules(self) -> DialogRules {
        DialogRules { span: self.span.layer_rule(Role::Background), panel: self.panel.layer_rule(Role::Board) }
    }
}

/// where the Retreat Dialog's two Layers are drawn from: the whole bottom
/// screen, the dimming and the panel's box, buttons and words on it.
const DIALOG_FROM: [f32; 4] = [0.0, 0.0, 320.0, 240.0];

/// the Retreat Dialog's Layers, each with a rule: the dimming across the
/// screen, and the panel, its box, buttons and words, in the middle by
/// default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DialogRules {
    pub span: LayerRule,
    pub panel: LayerRule,
}

impl Default for DialogRules {
    fn default() -> DialogRules {
        LegacyDialogRules::default().rules()
    }
}

impl RuledLayers for DialogRules {
    const SCREEN: &'static str = "Retreat Dialog";
    const LAYERS: &'static [(&'static str, &'static str)] = &[("dimming", "Dimming"), ("panel", "Panel")];

    fn rule(&self, index: usize) -> LayerRule {
        if index == 0 { self.span } else { self.panel }
    }

    fn set_rule(&mut self, index: usize, rule: LayerRule) {
        if index == 0 { self.span = rule } else { self.panel = rule }
    }
}

impl DialogRules {
    /// seats the rules for a completed title frame, in QuadRole order: the
    /// dimming spans, the panel is the middle, and there are no edges.
    pub(super) fn layout(self, frame: u64, top: impl Into<ReplaySize>) -> ScreenLayout {
        let size = top.into().0;
        let place = |rule: LayerRule| rule.visible.then(|| Placement { from: DIALOG_FROM, to: rule.squeezed_on(size, [400.0, 240.0]) });
        let mut placements = [None; ROLES];
        placements[QuadRole::Span as usize] = place(self.span);
        placements[QuadRole::Center as usize] = place(self.panel);
        ScreenLayout { frame, placements }
    }
}

/// the Fiend's Cauldron's parts, each in a place of its own: the top's
/// picture, its intensity panel, the bottom's bar, the bar's dial, Back,
/// Move Out, the rest (the pot, the pan and the hearts bet), the bottom
/// screen's ring background, drawn behind everything else, and the top's
/// hint line. New roles go last, so saved lists keep their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CauldronRole {
    Top,
    Panel,
    Bar,
    Dial,
    Back,
    MoveOut,
    Rest,
    Ring,
    Hint,
    /// the top's hearts box, the hearts there are to bet, drawn out of the
    /// top's picture in a place of its own.
    Hearts,
    /// the top picture's parchment paper (`polySurface50`), drawn under the
    /// shading and mural.
    PicturePaper,
    /// the top picture's border and shading (`polySurface49`).
    PictureShading,
}

impl CauldronRole {
    pub const ALL: [CauldronRole; CAULDRON_ROLES] = [
        CauldronRole::Top,
        CauldronRole::Panel,
        CauldronRole::Bar,
        CauldronRole::Dial,
        CauldronRole::Back,
        CauldronRole::MoveOut,
        CauldronRole::Rest,
        CauldronRole::Ring,
        CauldronRole::Hint,
        CauldronRole::Hearts,
        CauldronRole::PicturePaper,
        CauldronRole::PictureShading,
    ];

    pub fn name(self) -> &'static str {
        ["top", "panel", "bar", "dial", "back", "moveout", "rest", "ring", "hint", "hearts", "picture_paper", "picture_shading"][self as usize]
    }

    pub fn from_name(name: &str) -> Option<CauldronRole> {
        CauldronRole::ALL.into_iter().find(|role| role.name() == name)
    }

    /// what the Layer is for: the picture, the panel and the hearts are
    /// read, the bar, its dial, Back, Move Out and the pot are touched, the
    /// ring and the picture's paper are backdrops, the shading is decoration.
    pub fn role(self) -> Role {
        use Role::*;
        [Information, Information, Control, Control, Control, Control, Control, Background, Hint, Information, Background, Decoration][self as usize]
    }

    /// where the game draws it, for an intensity of 0: the panel's and the
    /// dial's slide with the pot's value (`CauldronRules::boxes`).
    pub fn from(self) -> [f32; 4] {
        match self {
            CauldronRole::Top | CauldronRole::PicturePaper | CauldronRole::PictureShading => [36.0, 22.0, 328.0, 190.0],
            CauldronRole::Panel => [PANEL_ZERO - 70.0, 170.0, 140.0, 72.0],
            CauldronRole::Bar => [14.0, 0.0, 312.0, 32.0],
            CauldronRole::Dial => [DIAL_ZERO - DIAL_SIZE[0] * 0.5, DIAL_TOP, DIAL_SIZE[0], DIAL_SIZE[1]],
            CauldronRole::Back => [6.0, 202.0, 42.0, 38.0],
            CauldronRole::MoveOut => [16.0, 160.0, 288.0, 80.0],
            CauldronRole::Rest | CauldronRole::Ring => [0.0, 0.0, 320.0, 240.0],
            CauldronRole::Hint => [36.0, 2.0, 328.0, 22.0],
            CauldronRole::Hearts => HEARTS_BOX,
        }
    }

    /// the Driver's: the panel and the dial ride the bar's value, centred
    /// across on its point for it, wherever the bar is placed.
    pub fn rides_the_bar(self) -> bool {
        matches!(self, CauldronRole::Panel | CauldronRole::Dial)
    }
}

impl From<CauldronRole> for usize {
    fn from(role: CauldronRole) -> usize {
        role as usize
    }
}

/// the width, as shown, the Cauldron's layout is made for: 16:9.
const CAULDRON_WIDTH: f32 = 427.0;
/// where on the bottom screen the dial points for an intensity of 0 and
/// how far it goes for each 1, the box around it under the bar from its
/// arrow's tip, and how wide and high that is.
const DIAL_ZERO: f32 = 33.0;
const DIAL_STEP: f32 = 28.3;
const DIAL_TOP: f32 = 30.0;
const DIAL_SIZE: [f32; 2] = [54.0, 54.0];
/// the dial's size on the top screen against the bar's: a little under the
/// bar's own, so the skull does not crowd the numbers it points at.
const DIAL_SCALE: f32 = 0.45;
/// where on the bottom screen a press of the dial goes, down the screen:
/// the dial's middle.
const DIAL_GRAB: f32 = 60.0;
/// Move Out on the bottom screen, x, y, width and height: its place has
/// room around it for it to grow when lit, and only this is touched.
const MOVE_OUT_BUTTON: [f32; 4] = [55.0, 182.0, 210.0, 58.0];
/// where the top picture's intensity panel's middle is for 0 and how far
/// it goes for each 1, in top screen pixels: it slides with the value.
const PANEL_ZERO: f32 = 64.0;
const PANEL_STEP: f32 = 30.0;
/// the top's hearts box on the top screen, x, y, width and height: the
/// hearts and the number under them.
const HEARTS_BOX: [f32; 4] = [159.0, 29.0, 81.0, 67.0];
/// its size on the shown screen against the top's, and how far in from the
/// right and bottom edges it sits.
const HEARTS_SCALE: f32 = 0.9 * PARTS_SCALE;
/// the size of every Cauldron part but the top's picture against the size
/// each was first laid out at, so the picture has room around them.
const PARTS_SCALE: f32 = 0.8;
const HEARTS_INSET: f32 = 3.0;

/// what the mouse does over one of the Cauldron's parts: the cursor name
/// it lights (an index into `CAULDRON_CURSOR_NAMES`), the part of the
/// role's source box that takes touches (all of it for none), and, for
/// the dial, the height of the bottom screen a press goes to, along the
/// bar.
pub(super) struct CauldronControl {
    pub role: CauldronRole,
    pub cursor: Option<usize>,
    pub hit: Option<[f32; 4]>,
    pub grab: Option<f32>,
}

/// the Cauldron's Controls in the order they are drawn over each other,
/// the dial first. The top's picture and its panel take no touches.
pub(super) const CAULDRON_CONTROLS: [CauldronControl; 5] = [
    CauldronControl { role: CauldronRole::Dial, cursor: Some(0), hit: None, grab: Some(DIAL_GRAB) },
    CauldronControl { role: CauldronRole::Bar, cursor: Some(0), hit: None, grab: None },
    CauldronControl { role: CauldronRole::Back, cursor: Some(2), hit: None, grab: None },
    CauldronControl { role: CauldronRole::MoveOut, cursor: Some(1), hit: Some(MOVE_OUT_BUTTON), grab: None },
    CauldronControl { role: CauldronRole::Rest, cursor: None, hit: None, grab: None },
];

/// the Cauldron's rules, one per `CauldronRole`, as `menu-layout.toml`
/// kept them before ADR 0019's step 5: read from older files and
/// converted (`rules`). A saved list from before a role was added gets
/// that role's default.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<PlacementRule>")]
pub struct LegacyCauldronRules([PlacementRule; CAULDRON_ROLES]);

impl From<Vec<PlacementRule>> for LegacyCauldronRules {
    fn from(saved: Vec<PlacementRule>) -> LegacyCauldronRules {
        let len = saved.len();
        let mut rules = LegacyCauldronRules::default();
        for (rule, saved) in rules.0.iter_mut().zip(saved) {
            *rule = saved;
        }
        // Older files saved before the top picture was split placed the paper
        // and shading where Top was.
        if len > CauldronRole::Top as usize {
            let top = rules.0[CauldronRole::Top as usize];
            if len <= CauldronRole::PicturePaper as usize {
                rules.0[CauldronRole::PicturePaper as usize] = top;
            }
            if len <= CauldronRole::PictureShading as usize {
                rules.0[CauldronRole::PictureShading as usize] = top;
            }
        }
        rules
    }
}

impl Default for LegacyCauldronRules {
    /// one wide screen: the hint across the top, the bar under it, the top's
    /// picture nearly the whole width under that, with the pot, the pan and
    /// the hearts bet over its middle and the panel over them, hanging under
    /// the dial wherever it is on the bar, Move Out wide along the foot over
    /// the picture's lower edge and Back in the corner. The ring is hidden:
    /// the backdrop is the colour of the intensity (see AimMouse's
    /// memory_fill_value). Made for 16:9, smaller on a narrower screen.
    fn default() -> LegacyCauldronRules {
        let rule = |to, from, anchor, anchor_y| PlacementRule {
            from,
            to,
            anchor,
            anchor_y,
            scale: RuleScale::Fit { design_width: CAULDRON_WIDTH },
            visible: true,
        };
        let middle = |width: f32| (CAULDRON_WIDTH - width) * 0.5;
        // every part but the picture at PARTS_SCALE of the size it was
        // made at, each about its own anchor
        let k = PARTS_SCALE;
        let bar_from = [14.0, 0.0, 312.0, 32.0];
        let bar_to = [middle(310.0 * k), 20.0, 310.0 * k, 32.0 * k];
        let (along, down) = (bar_to[2] / bar_from[2], bar_to[3] / bar_from[3]);
        // at 0, the dial's arrow tip on the bar's lower edge, the panel's
        // middle on the dial's, just under it
        let dial_middle = bar_to[0] + (DIAL_ZERO - bar_from[0]) * along;
        let dial = [DIAL_SIZE[0] * along * DIAL_SCALE, DIAL_SIZE[1] * down * DIAL_SCALE];
        let dial_top = bar_to[1] + (DIAL_TOP - bar_from[1]) * down;
        let panel_width = 91.0 * k;
        // the pot and the pan at 0.8 of the bottom's size (then at k),
        // their middle (the bottom screen's 134) near the picture's
        let rest_scale = 0.8 * k;
        let pot_y = 31.0 + 134.0 * 0.8;
        let top_rule = rule([middle(360.0), 54.0, 360.0, 164.0], [36.0, 22.0, 328.0, 190.0], 0.5, 0.0);
        let mut rules = LegacyCauldronRules([
            top_rule,
            rule([dial_middle - panel_width * 0.5, dial_top + dial[1] + 2.0, panel_width, 47.0 * k], [PANEL_ZERO - 70.0, 170.0, 140.0, 72.0], 0.5, 0.0),
            rule(bar_to, bar_from, 0.5, 0.0),
            rule(
                [dial_middle - dial[0] * 0.5, dial_top, dial[0], dial[1]],
                [DIAL_ZERO - DIAL_SIZE[0] * 0.5, DIAL_TOP, DIAL_SIZE[0], DIAL_SIZE[1]],
                0.5,
                0.0,
            ),
            rule([9.0, 237.0 - 30.0 * k, 33.0 * k, 30.0 * k], [6.0, 202.0, 42.0, 38.0], 0.0, 1.0),
            rule([middle(230.0 * k), 240.0 - 64.0 * k, 230.0 * k, 64.0 * k], [16.0, 160.0, 288.0, 80.0], 0.5, 1.0),
            rule([middle(320.0 * rest_scale), pot_y - 134.0 * rest_scale, 320.0 * rest_scale, 240.0 * rest_scale], [0.0, 0.0, 320.0, 240.0], 0.5, 0.0),
            rule([middle(320.0), 0.0, 320.0, 240.0], [0.0, 0.0, 320.0, 240.0], 0.5, 0.0),
            // the hint's line as the game draws it, centred across the top;
            // its box is the line's, so it does not cover the other parts
            rule([middle(328.0 * k), 0.0, 328.0 * k, 22.0 * k], [36.0, 2.0, 328.0, 22.0], 0.5, 0.0),
            // the hearts box in the bottom right corner, out from under the
            // panel and clear of Move Out
            hearts_rule(),
            top_rule,
            top_rule,
        ]);
        rules.rule_mut(CauldronRole::Ring).visible = false;
        rules
    }
}

/// the hearts box's default rule: at HEARTS_SCALE, in the bottom right
/// corner, HEARTS_INSET in from the right edge and the bottom.
fn hearts_rule() -> PlacementRule {
    let [width, height] = [HEARTS_BOX[2] * HEARTS_SCALE, HEARTS_BOX[3] * HEARTS_SCALE];
    PlacementRule {
        from: HEARTS_BOX,
        to: [CAULDRON_WIDTH - HEARTS_INSET - width, 240.0 - HEARTS_INSET - height, width, height],
        anchor: 1.0,
        anchor_y: 1.0,
        scale: RuleScale::Fit { design_width: CAULDRON_WIDTH },
        visible: true,
    }
}

/// how many roles the Cauldron had when saved layouts began to be told
/// apart by fingerprint (see LegacyCauldronRules::fingerprint).
const CAULDRON_FINGERPRINTED_ROLES: usize = 9;

impl LegacyCauldronRules {
    /// the rules a saved layout's Cauldron is told apart by: every role
    /// there was when fingerprints began, and a role added since only once
    /// it differs from its default, so a layout saved before a role was
    /// added keeps its fingerprint and still follows the port's.
    pub fn fingerprint(&self) -> Vec<PlacementRule> {
        let default = LegacyCauldronRules::default();
        let top = self.0[CauldronRole::Top as usize];
        let inherited = |at: usize| {
            self.0[at] == default.0[at]
                || (matches!(at, x if x == CauldronRole::PicturePaper as usize || x == CauldronRole::PictureShading as usize) && self.0[at] == top)
        };
        let kept = (CAULDRON_FINGERPRINTED_ROLES..CAULDRON_ROLES).rev().find(|&at| !inherited(at)).map_or(CAULDRON_FINGERPRINTED_ROLES, |at| at + 1);
        self.0[..kept].to_vec()
    }

    pub fn rule(&self, role: CauldronRole) -> PlacementRule {
        self.0[role as usize]
    }

    pub fn rule_mut(&mut self, role: CauldronRole) -> &mut PlacementRule {
        &mut self.0[role as usize]
    }

    /// the same places as Layer rules, laid out for 16:9's 427.
    pub fn rules(&self) -> CauldronRules {
        CauldronRules(CauldronRole::ALL.map(|role| self.rule(role).layer_rule(role.role())))
    }
}

/// the Fiend's Cauldron's Layers, each with a rule, laid out for a window
/// 427 wide as shown (16:9) and made evenly smaller on a narrower one (Fit
/// about each one's Anchor). The panel's and the dial's rules place them
/// for an intensity of 0, and only down: a Driver rides them across on the
/// bar's point for the pot's value (`boxes`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CauldronRules([LayerRule; CAULDRON_ROLES]);

impl Default for CauldronRules {
    fn default() -> CauldronRules {
        LegacyCauldronRules::default().rules()
    }
}

/// each Layer's key and label, by CauldronRole.
const CAULDRON_LAYERS: [(&str, &str); CAULDRON_ROLES] = [
    ("top", "Top picture"), ("panel", "Panel"), ("bar", "Bar"), ("dial", "Dial"), ("back", "Back"),
    ("moveout", "Move Out"), ("rest", "Rest"), ("ring", "Ring"), ("hint", "Hint"), ("hearts", "Hearts"),
    ("picture_paper", "Picture paper"), ("picture_shading", "Picture shading"),
];

impl RuledLayers for CauldronRules {
    const SCREEN: &'static str = "Fiend's Cauldron";
    const LAYERS: &'static [(&'static str, &'static str)] = &CAULDRON_LAYERS;
    const DESIGN: [f32; 2] = [CAULDRON_WIDTH, 240.0];

    fn rule(&self, index: usize) -> LayerRule {
        self.0[index]
    }

    fn set_rule(&mut self, index: usize, rule: LayerRule) {
        if let Some(kept) = self.0.get_mut(index) { *kept = rule; }
    }

    fn placed(&self, width: f32) -> Vec<[f32; 4]> {
        self.placed_at(width, 0.0)
    }
}

impl CauldronRules {
    pub fn rule(&self, role: CauldronRole) -> LayerRule {
        self.0[role as usize]
    }

    pub fn rule_mut(&mut self, role: CauldronRole) -> &mut LayerRule {
        &mut self.0[role as usize]
    }

    /// every role's placement at the pot's value, hidden ones too: each
    /// from where the game draws it to its rule's box, squeezed into 400.
    /// The Driver slides the panel's and the dial's source with the value
    /// and centres both across on the bar where it shows it.
    pub fn boxes(&self, widen: f32, value: f32) -> [Placement; CAULDRON_ROLES] {
        self.boxes_on((400.0 * widen).into(), value)
    }

    fn boxes_on(&self, size: zakuro_gpu::TopSize, value: f32) -> [Placement; CAULDRON_ROLES] {
        let mut boxes = CauldronRole::ALL.map(|role| Placement { from: role.from(), to: self.rule(role).squeezed_on(size, Self::DESIGN) });
        let point = boxes[CauldronRole::Bar as usize].map_x(DIAL_ZERO + value * DIAL_STEP);
        for (role, from_step) in [(CauldronRole::Panel, PANEL_STEP), (CauldronRole::Dial, DIAL_STEP)] {
            let place = &mut boxes[role as usize];
            place.from[0] += value * from_step;
            place.to[0] = point - place.to[2] * 0.5;
        }
        boxes
    }

    /// every Layer's box on a top screen `width` wide at the pot's value,
    /// in pixels as shown.
    pub fn placed_at(&self, width: f32, value: f32) -> Vec<[f32; 4]> {
        self.placed_on(width.into(), value)
    }

    pub(super) fn placed_on(&self, size: zakuro_gpu::TopSize, value: f32) -> Vec<[f32; 4]> {
        let widen = size.width / 400.0;
        self.boxes_on(size, value).iter().map(|place| {
            let [x, y, w, h] = place.to;
            [x * widen, size.layout_y(y), w * widen, h * size.stretch()]
        }).collect()
    }

    /// seats the rules for a completed title frame at the pot's value: the
    /// panel and the dial slide along the bar with it, and have no place
    /// without one.
    pub(super) fn layout(&self, frame: u64, top: impl Into<ReplaySize>, value: Option<f32>) -> ScreenLayout {
        let boxes = self.boxes_on(top.into().0, value.unwrap_or(0.0));
        let mut placements = [None; ROLES];
        for role in CauldronRole::ALL {
            placements[role as usize] = (self.rule(role).visible && (value.is_some() || !role.rides_the_bar())).then_some(boxes[role as usize]);
        }
        ScreenLayout { frame, placements }
    }
}

/// the Midstage Loading's parts, each with a rule of its own: the grey bar
/// the tip is on, the tip's words, the spinning Loading orb, and the
/// bottom screen's Midstage Progress words. New roles go last, so saved
/// lists keep their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadingRole {
    TipBar,
    Tip,
    Orb,
    Progress,
}

/// how many roles the Midstage Loading has.
const LOADING_ROLES: usize = 4;

impl LoadingRole {
    pub const ALL: [LoadingRole; LOADING_ROLES] = [LoadingRole::TipBar, LoadingRole::Tip, LoadingRole::Orb, LoadingRole::Progress];

    /// the name in the rules' Rust and change requests.
    pub fn name(self) -> &'static str {
        ["tip bar", "tip", "Loading orb", "Midstage Progress"][self as usize]
    }

    /// the editor's label, from GLOSSARY.md.
    pub fn label(self) -> &'static str {
        ["Tip bar", "Tip", "Loading orb", "Midstage Progress"][self as usize]
    }

    /// what the Layer is for: the bar carries the tip, which is read like
    /// Midstage Progress; the orb only turns.
    pub fn role(self) -> Role {
        [Role::Board, Role::Information, Role::Decoration, Role::Information][self as usize]
    }

    /// where the game draws it.
    pub fn from(self) -> [f32; 4] {
        [TIP_BAR, TIP_BAR, LOADING_ORB, MIDSTAGE_PROGRESS][self as usize]
    }
}

impl From<LoadingRole> for usize {
    fn from(role: LoadingRole) -> usize {
        role as usize
    }
}

/// the tip bar on the top screen as the game draws it: across the bottom,
/// 59 high. The tip's words are drawn inside it.
const TIP_BAR: [f32; 4] = [0.0, 181.0, 400.0, 59.0];
/// the Loading orb's one turning quad, 64 square about its middle at
/// (196.6, 105.3) on the top screen.
const LOADING_ORB: [f32; 4] = [164.6, 73.3, 64.0, 64.0];
/// the Midstage Progress words on the bottom screen: the heading at the top
/// left to the last line's foot.
const MIDSTAGE_PROGRESS: [f32; 4] = [0.0, 0.0, 320.0, 230.0];

/// the Midstage Loading's rules as `menu-layout.toml` kept them before
/// ADR 0019's step 5, read from older files and converted (`rules`). A
/// saved list from before a role was added gets that role's default.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<PlacementRule>")]
pub struct LegacyLoadingRules([PlacementRule; LOADING_ROLES]);

impl From<Vec<PlacementRule>> for LegacyLoadingRules {
    fn from(saved: Vec<PlacementRule>) -> LegacyLoadingRules {
        let mut rules = LegacyLoadingRules::default();
        for (rule, saved) in rules.0.iter_mut().zip(saved) {
            *rule = saved;
        }
        rules
    }
}

impl Default for LegacyLoadingRules {
    /// the tip bar and its tip where the game draws them; Midstage Progress
    /// above them at four fifths of its size, in the middle, clear of the
    /// bar; the Loading orb by the right edge, just above the bar.
    fn default() -> LegacyLoadingRules {
        let rule = |from, to, anchor, scale| PlacementRule { from, to, anchor, anchor_y: 0.0, scale, visible: true };
        let progress = 0.8;
        let progress_size = [MIDSTAGE_PROGRESS[2] * progress, MIDSTAGE_PROGRESS[3] * progress];
        LegacyLoadingRules([
            rule(TIP_BAR, TIP_BAR, 0.0, RuleScale::Stretch),
            rule(TIP_BAR, TIP_BAR, 0.5, RuleScale::Narrow),
            rule(LOADING_ORB, [336.0, 125.0, 48.0, 48.0], 1.0, RuleScale::Narrow),
            rule(MIDSTAGE_PROGRESS, [200.0 - progress_size[0] * 0.5, 0.0, progress_size[0], progress_size[1]], 0.5, RuleScale::Narrow),
        ])
    }
}

impl LegacyLoadingRules {
    pub fn rule(&self, role: LoadingRole) -> PlacementRule {
        self.0[role as usize]
    }

    /// the same places as Layer rules.
    pub fn rules(&self) -> LoadingRules {
        LoadingRules(LoadingRole::ALL.map(|role| self.0[role as usize].layer_rule(role.role())))
    }
}

/// the Midstage Loading's Layers, one per `LoadingRole`, each with a rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoadingRules([LayerRule; LOADING_ROLES]);

impl Default for LoadingRules {
    fn default() -> LoadingRules {
        LegacyLoadingRules::default().rules()
    }
}

impl RuledLayers for LoadingRules {
    const SCREEN: &'static str = "Midstage Loading";
    const LAYERS: &'static [(&'static str, &'static str)] =
        &[("tip-bar", "Tip bar"), ("tip", "Tip"), ("loading-orb", "Loading orb"), ("midstage-progress", "Midstage Progress")];

    fn rule(&self, index: usize) -> LayerRule {
        self.0[index]
    }

    fn set_rule(&mut self, index: usize, rule: LayerRule) {
        self.0[index] = rule;
    }
}

impl LoadingRules {
    pub fn rule(&self, role: LoadingRole) -> LayerRule {
        self.0[role as usize]
    }

    pub fn rule_mut(&mut self, role: LoadingRole) -> &mut LayerRule {
        &mut self.0[role as usize]
    }

    /// every role's placement, hidden ones too.
    pub fn boxes(&self, widen: f32) -> [Placement; LOADING_ROLES] {
        LoadingRole::ALL.map(|role| Placement { from: role.from(), to: self.rule(role).squeezed(widen) })
    }

    /// seats the rules for a completed title frame, by `LoadingRole`.
    pub(super) fn layout(&self, frame: u64, top: impl Into<ReplaySize>) -> ScreenLayout {
        let size = top.into().0;
        let mut placements = [None; ROLES];
        let boxes = LoadingRole::ALL.map(|role| Placement { from: role.from(), to: self.rule(role).squeezed_on(size, [400.0, 240.0]) });
        for role in LoadingRole::ALL {
            placements[role as usize] = self.rule(role).visible.then_some(boxes[role as usize]);
        }
        ScreenLayout { frame, placements }
    }
}

pub(super) struct ReplaySize(zakuro_gpu::TopSize);

impl From<f32> for ReplaySize {
    fn from(widen: f32) -> Self {
        Self((400.0 * widen).into())
    }
}

impl From<zakuro_gpu::TopSize> for ReplaySize {
    fn from(size: zakuro_gpu::TopSize) -> Self {
        Self(size)
    }
}

/// the process's state for the Screens it knows: the calls captured in the
/// bottom pass, the frame a Screen was last drawn on the top, and each
/// Screen's High Refresh Mode rate.
pub(super) struct ScreenTransform {
    recorded: [Option<Recorded>; PAUSE_MENU.len()],
    drawn: Option<u64>,
    /// whether a Hover took the Retreat Dialog's light off its buttons.
    dialog_cleared: bool,
    /// the frame the Fiend's Cauldron was last shown, whether its pot was
    /// pouring then, and the pot's task.
    cauldron_drawn: Option<u64>,
    cauldron_pouring: bool,
    cauldron_task: Option<u32>,
    /// the Cauldron's editable rules, and their placements seated on the
    /// frame it was last shown, which drawing and hit-testing both read,
    /// with the width and the pot's value they were seated at.
    cauldron_rules: CauldronRules,
    cauldron_layout: Option<ScreenLayout>,
    top_height: f32,
    cauldron_seat: (f32, Option<f32>),
    /// the pause screen's editable placement rules, and the Retreat
    /// Dialog's over it.
    pause_rules: PauseRules,
    dialog_rules: DialogRules,
    /// the Midstage Loading's editable rules, and the frame its top pass
    /// last drew it.
    loading_rules: LoadingRules,
    loading_drawn: Option<u64>,
    /// each Screen's High Refresh Mode rate, declared on its row and
    /// overridable while the title runs. A Screen capped at 60 shows real
    /// frames only, instead of being excluded from the mode.
    rates: [ScreenRate; SCREENS.len()],
    /// the Screen last drawn on the top screen and the completed frame it
    /// was found on. A picture in between has no frame of its own, so it
    /// reads this one: it never seats placements of its own.
    active: Option<(Screen, u64)>,
}

impl Default for ScreenTransform {
    fn default() -> Self {
        ScreenTransform {
            recorded: [None; PAUSE_MENU.len()],
            drawn: None,
            dialog_cleared: false,
            cauldron_drawn: None,
            cauldron_pouring: false,
            cauldron_task: None,
            cauldron_rules: CauldronRules::default(),
            cauldron_layout: None,
            top_height: 240.0,
            cauldron_seat: (1.0, None),
            pause_rules: PauseRules::default(),
            dialog_rules: DialogRules::default(),
            loading_rules: LoadingRules::default(),
            loading_drawn: None,
            rates: std::array::from_fn(|index| SCREENS[index].rate),
            active: None,
        }
    }
}

impl ScreenTransform {
    pub fn spec(id: Screen) -> &'static ScreenSpec {
        SCREENS.iter().find(|spec| spec.id == id).expect("every Screen is registered")
    }

    pub fn scripted(index: usize) -> &'static ScreenSpec {
        &SCREENS[index]
    }

    pub fn scripted_len() -> usize {
        SCRIPTED_COUNT
    }

    pub fn scripted_at_update(pc: u32) -> Option<usize> {
        SCREENS[..SCRIPTED_COUNT].iter().position(|spec| spec.update() == Some(pc))
    }

    /// seats the Pause placements for a completed title frame, or the
    /// Retreat Dialog's while it is shown. Drawing and hit-testing both
    /// call this with the same real frame; a picture in between has no
    /// frame of its own and reads the newest real one, never a blended
    /// placement.
    pub fn layout(&self, frame: u64, widen: f32) -> ScreenLayout {
        self.screen_layout(if self.active(frame) == Some(Screen::RetreatDialog) { Screen::RetreatDialog } else { Screen::Pause }, frame, widen)
    }

    /// the placements of one of the shared call table's Screens, Pause or
    /// the Retreat Dialog.
    pub fn screen_layout(&self, screen: Screen, frame: u64, widen: f32) -> ScreenLayout {
        let size = self.top_size(widen);
        match screen {
            Screen::RetreatDialog => self.dialog_rules.layout(frame, size),
            Screen::MidstageLoading => self.loading_rules.layout(frame, size),
            _ => self.pause_rules.layout(frame, size),
        }
    }

    /// the layout for the picture the presenter shows: a picture in between
    /// two title frames has no frame of its own, so the newest real frame's
    /// placements are used and its t never reaches geometry. Only a real
    /// frame ever seats a Placement.
    pub fn layout_for(&self, frame: u64, widen: f32, shown: crate::PictureKind) -> ScreenLayout {
        let _ = shown;
        self.layout(frame, widen)
    }

    pub(super) fn top_size(&self, widen: f32) -> zakuro_gpu::TopSize {
        zakuro_gpu::TopSize { width: 400.0 * widen, height: self.top_height }
    }

    pub(super) fn set_top_height(&mut self, height: f32) {
        if height == self.top_height {
            return;
        }
        self.top_height = height;
        let (widen, value) = self.cauldron_seat;
        if let Some(layout) = self.cauldron_layout {
            self.cauldron_layout = Some(self.cauldron_rules.layout(layout.frame, self.top_size(widen), value));
        }
    }

    pub fn pause_rules(&self) -> PauseRules {
        self.pause_rules
    }

    #[allow(dead_code)]
    pub fn set_pause_rules(&mut self, rules: PauseRules) {
        self.pause_rules = rules;
    }

    pub fn dialog_rules(&self) -> DialogRules {
        self.dialog_rules
    }

    pub fn set_dialog_rules(&mut self, rules: DialogRules) {
        self.dialog_rules = rules;
    }

    pub fn loading_rules(&self) -> LoadingRules {
        self.loading_rules
    }

    pub fn set_loading_rules(&mut self, rules: LoadingRules) {
        self.loading_rules = rules;
    }

    /// the Midstage Loading's top pass drew it on a completed frame.
    pub fn mark_loading(&mut self, frame: u64) {
        self.loading_drawn = Some(frame);
        self.mark_active(Screen::MidstageLoading, frame);
    }

    /// whether the Midstage Loading was drawn lately, within the same grace
    /// as the other Screens.
    pub fn loading_shown(&self, frame: u64) -> bool {
        self.loading_drawn.is_some_and(|drawn| frame <= drawn + 3)
    }

    fn index(screen: Screen) -> usize {
        SCREENS.iter().position(|spec| spec.id == screen).expect("every Screen is registered")
    }

    /// the Screen's High Refresh Mode rate: its row's, unless overridden.
    pub fn rate(&self, screen: Screen) -> ScreenRate {
        self.rates[Self::index(screen)]
    }

    /// caps a Screen at 60 (real frames only), or returns it to the host's
    /// rate. Every Screen, from any family, may be capped this way.
    pub fn set_rate(&mut self, screen: Screen, rate: ScreenRate) {
        self.rates[Self::index(screen)] = rate;
    }

    /// whether a Screen may be drawn in between. Only a Screen found to
    /// misbehave by category takes the 60 cap.
    pub fn capped(&self, screen: Screen) -> bool {
        self.rate(screen) == ScreenRate::Sixty
    }

    /// marks the Screen the top screen drew, on a completed frame.
    pub fn mark_active(&mut self, screen: Screen, frame: u64) {
        self.active = Some((screen, frame));
    }

    /// the Screen shown at `frame`, within the same grace as the drawn
    /// calls, so a cap lapses with the Screen.
    pub fn active(&self, frame: u64) -> Option<Screen> {
        self.active.filter(|&(_, at)| frame <= at + 3).map(|(screen, _)| screen)
    }

    /// the Screen last drawn on the top screen, however long ago: the one
    /// the layout editor edits.
    pub fn last_active(&self) -> Option<Screen> {
        self.active.map(|(screen, _)| screen)
    }

    /// whether the picture at `frame` must be the title's own: the Screen
    /// shown then is capped at 60. The host's presenter asks this before it
    /// shows a picture in between.
    pub fn real_frames_only(&self, frame: u64) -> bool {
        self.active(frame).is_some_and(|screen| self.capped(screen))
    }

    /// Clears what the last frames recorded. The host's editable rules and
    /// its per-Screen caps are not the console's state, so a load keeps
    /// them.
    pub fn reset(&mut self) {
        let (pause_rules, dialog_rules, cauldron_rules, loading_rules, rates) =
            (self.pause_rules, self.dialog_rules, self.cauldron_rules, self.loading_rules, self.rates);
        *self = Self::default();
        self.pause_rules = pause_rules;
        self.dialog_rules = dialog_rules;
        self.loading_rules = loading_rules;
        self.cauldron_rules = cauldron_rules;
        self.rates = rates;
    }

    pub fn pause_calls() -> &'static [ToTop] {
        Self::spec(Screen::Pause).calls()
    }

    pub fn pause_call(index: usize) -> ToTop {
        Self::pause_calls()[index]
    }

    pub fn pause_site(pc: u32) -> bool {
        Self::pause_calls().iter().any(|call| call.site == pc || call.place == pc)
    }

    pub fn pause_call_at(pc: u32) -> Option<usize> {
        Self::pause_calls().iter().position(|call| call.site == pc)
    }

    pub fn pause_place_at(pc: u32) -> Option<usize> {
        Self::pause_calls().iter().position(|call| call.place == pc)
    }

    pub fn record(&mut self, index: usize, call: Option<Recorded>) {
        self.recorded[index] = call;
    }

    pub fn has(&self, index: usize) -> bool {
        self.recorded[index].is_some()
    }

    pub fn take(&mut self, index: usize) -> Option<Recorded> {
        self.recorded[index].take()
    }

    /// the Pause screen or its dialog drew on a completed frame, at `index`
    /// in the shared call table: 0 is Pause, the rest are its dialogs.
    pub fn mark_drawn(&mut self, frame: u64, index: usize) {
        self.drawn = Some(frame);
        self.mark_active(Self::pause_screen(index), frame);
    }

    /// the Screen a call table entry belongs to: Pause itself, or the dialog
    /// over it.
    pub fn pause_screen(index: usize) -> Screen {
        if index == 0 { Screen::Pause } else { Screen::RetreatDialog }
    }

    pub fn shown(&self, frame: u64) -> bool {
        self.drawn.is_some_and(|drawn| frame <= drawn + 3)
    }

    pub fn set_dialog_cleared(&mut self, cleared: bool) {
        self.dialog_cleared = cleared;
    }

    pub fn take_dialog_cleared(&mut self) -> bool {
        std::mem::take(&mut self.dialog_cleared)
    }

    /// whether `pc` is the Cauldron's shown or pouring probe.
    pub fn cauldron_site(pc: u32) -> Option<bool> {
        match Self::spec(Screen::FiendsCauldron).identity {
            Identity::TaskProbe { show } if show[0] == pc => Some(false),
            Identity::TaskProbe { show } if show[1] == pc => Some(true),
            _ => None,
        }
    }

    /// the pot's task ran on a completed frame: the Cauldron is shown, and
    /// its placements are seated for the pot's value, none when it has no
    /// sensible one.
    pub fn mark_cauldron(&mut self, frame: u64, task: u32, pouring: bool, widen: f32, value: Option<f32>) {
        self.cauldron_drawn = Some(frame);
        self.cauldron_task = Some(task);
        self.cauldron_pouring = pouring;
        self.cauldron_seat = (widen, value);
        self.cauldron_layout = Some(self.cauldron_rules.layout(frame, self.top_size(widen), value));
        self.mark_active(Screen::FiendsCauldron, frame);
    }

    pub fn cauldron_shown(&self, frame: u64) -> bool {
        self.cauldron_drawn.is_some_and(|drawn| frame <= drawn + 3)
    }

    pub fn cauldron_pouring(&self, frame: u64) -> bool {
        self.cauldron_shown(frame) && self.cauldron_pouring
    }

    /// the Cauldron's placements seated on the frame it was last shown,
    /// while it is.
    pub fn cauldron_layout(&self, frame: u64) -> Option<ScreenLayout> {
        self.cauldron_layout.filter(|_| self.cauldron_shown(frame))
    }

    pub fn cauldron_rules(&self) -> CauldronRules {
        self.cauldron_rules
    }

    /// the width and the pot's value the Cauldron was last seated at.
    pub fn cauldron_seat(&self) -> (f32, Option<f32>) {
        self.cauldron_seat
    }

    /// seats the Cauldron again at once, at the same frame, width and value,
    /// so drawing and hit-testing follow an edit before its next frame.
    pub fn set_cauldron_rules(&mut self, rules: CauldronRules) {
        self.cauldron_rules = rules;
        let (widen, value) = self.cauldron_seat;
        let size = self.top_size(widen);
        if let Some(layout) = &mut self.cauldron_layout {
            *layout = rules.layout(layout.frame, size, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the Midstage Loading's default parts keep clear of each other at
    /// 5:3, 16:9 and 21:9: Midstage Progress above the tip bar, the Loading
    /// orb beside the words, the tip inside its bar.
    #[test]
    fn loading_parts_keep_apart() {
        let overlap = |a: [f32; 4], b: [f32; 4]| a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
        for widen in [1.0, 427.0 / 400.0, 533.0 / 400.0] {
            let layout = LoadingRules::default().layout(10, widen);
            let place = |role| layout.place(role).expect("every part is shown by default").to;
            let (bar, tip, orb, progress) = (place(LoadingRole::TipBar), place(LoadingRole::Tip), place(LoadingRole::Orb), place(LoadingRole::Progress));
            // the words' own extent: the heading's left to the stats' right
            let words = Placement { from: MIDSTAGE_PROGRESS, to: progress }.to_box([8.0, 8.0, 250.0, 214.0]);
            assert!(!overlap(words, bar) && !overlap(orb, bar) && !overlap(words, orb), "{widen}: {words:?} {orb:?} {bar:?}");
            assert!(tip[1] >= bar[1] && tip[1] + tip[3] <= bar[1] + bar[3] + 0.001, "{widen}: the tip stays in its bar");
            assert!(orb[0] + orb[2] <= 400.001 && progress[0] >= 0.0, "{widen}: on the screen");
        }
    }

    /// a hidden Midstage Loading rule has no placement, and an older list
    /// saved before a role was added gives it its default.
    #[test]
    fn loading_rules_hide_and_load_older_lists() {
        let mut rules = LoadingRules::default();
        rules.rule_mut(LoadingRole::Orb).visible = false;
        assert!(rules.layout(10, 1.0).place(LoadingRole::Orb).is_none());
        assert!(rules.layout(10, 1.0).place(LoadingRole::Progress).is_some());
        let old = LegacyLoadingRules::default();
        let loaded = LegacyLoadingRules::from(vec![old.rule(LoadingRole::TipBar), old.rule(LoadingRole::Tip)]);
        assert_eq!(loaded.rules().rule(LoadingRole::Orb), LoadingRules::default().rule(LoadingRole::Orb));
    }

    /// every kind of older rule the Loading, the Dialog and Pause keep
    /// converts to a Layer rule placing it the same at every width from
    /// 4:3 to 32:9 (ADR 0019, step 5).
    #[test]
    fn an_older_rule_converts_to_a_layer_rule_that_places_it_the_same() {
        let mut rules: Vec<PlacementRule> = LoadingRole::ALL.iter().map(|&role| LegacyLoadingRules::default().rule(role)).collect();
        let dialog = LegacyDialogRules::default();
        rules.extend([dialog.span, dialog.panel]);
        rules.extend(QuadRole::ALL.iter().map(|&role| LegacyPauseRules::default().rule(role)));
        for (x, anchor) in [(-30.0, 0.0), (17.5, 0.25), (140.0, 0.5), (310.0, 1.0), (390.0, 0.7)] {
            for scale in [RuleScale::Fixed, RuleScale::Narrow, RuleScale::Stretch] {
                rules.push(PlacementRule { from: [0.0, 0.0, 10.0, 10.0], to: [x, 30.0, 80.0, 40.0], anchor, anchor_y: 0.0, scale, visible: true });
            }
        }
        for rule in rules {
            let converted = rule.layer_rule(Role::Control);
            for width in (320..=853).map(|width| width as f32) {
                let widen = width / 400.0;
                let (want, got) = (rule.placement(widen).to, converted.squeezed(widen));
                assert!(want.iter().zip(got).all(|(a, b)| (a - b).abs() < 1e-3), "{rule:?} at {width}: {want:?} {got:?}");
            }
        }
    }

    /// moving a part in the editor lands where it was put, at any width,
    /// and a reset keeps the rules across a console state load.
    #[test]
    fn loading_rules_follow_the_editor_and_survive_a_reset() {
        let mut transform = ScreenTransform::default();
        let mut rules = LoadingRules::default();
        let widen = 427.0 / 400.0;
        let progress = rules.rule(LoadingRole::Progress);
        *rules.rule_mut(LoadingRole::Progress) = progress.moved_to([20.0 * widen, 10.0, 200.0 * widen, 150.0], 400.0 * widen);
        let moved = rules.layout(10, widen).place(LoadingRole::Progress).unwrap().to;
        assert!(moved.iter().zip([20.0, 10.0, 200.0, 150.0]).all(|(a, b)| (a - b).abs() < 0.001), "{moved:?}");
        transform.set_loading_rules(rules);
        transform.mark_loading(10);
        assert_eq!(transform.active(11), Some(Screen::MidstageLoading));
        assert!(transform.loading_shown(13) && !transform.loading_shown(14));
        transform.reset();
        assert_eq!(transform.loading_rules(), rules);
        assert!(!transform.loading_shown(10));
    }

    #[test]
    fn every_screen_is_registered_once() {
        for (index, spec) in SCREENS.iter().enumerate() {
            assert!(SCREENS[index + 1..].iter().all(|other| other.id != spec.id));
            match spec.identity {
                Identity::CallSites(_) => assert!(!spec.calls().is_empty()),
                Identity::Vtable { vtable, update } => {
                    assert_ne!(vtable, 0);
                    assert_ne!(update, 0);
                    assert!(spec.outline.is_some());
                }
                Identity::TaskProbe { show } => assert!(show.iter().all(|&site| site != 0)),
            }
        }
    }

    #[test]
    fn scripted_rows_keep_their_order() {
        assert_eq!(SCRIPTED_COUNT, 35);
        for (index, update) in SCRIPTED_UPDATES.iter().enumerate() {
            assert_eq!(SCREENS[index].update(), Some(*update));
        }
    }

    #[test]
    fn pause_rules_follow_the_width_about_their_anchor() {
        let layout = PauseRules::default().layout(10, 1.4);
        let place = |role| layout.place(role).unwrap();
        let near = |value: f32, expected: f32| (value - expected).abs() < 0.001;
        assert!(near(place(QuadRole::Center).to[0], 200.0 - 160.0 / 1.4));
        assert!(near(place(QuadRole::Center).to[2], 320.0 / 1.4));
        assert!(near(place(QuadRole::RightButton).map_x(320.0), 400.0));
        assert!(near(place(QuadRole::RightButton).map_x(172.0), 400.0 - 148.0 / 1.4));
        assert!(near(place(QuadRole::LeftButton).map_x(0.0), 0.0));
        // a split part narrows about the same middle as the Panel
        for role in [QuadRole::Row2, QuadRole::Back, QuadRole::Loot, QuadRole::OptionsButton] {
            for x in [30.0, 160.0, 290.0] {
                assert!(near(place(role).map_x(x), place(QuadRole::Center).map_x(x)), "{role:?} at {x}");
            }
        }
        assert_eq!(place(QuadRole::Span).to[2], 400.0);
    }

    /// the default rules keep the Cauldron where its hand-made layout put
    /// it: made for a 16:9 window as shown, evenly smaller on a narrower
    /// one, by the left or right and the top or bottom edge, then squeezed
    /// into the top screen's 400. the panel and the dial slide along the
    /// bar with the pot's value.
    #[test]
    fn cauldron_rules_fit_the_window_and_follow_the_value() {
        let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.001);
        for widen in [1.0, 427.0 / 400.0, 533.0 / 400.0, 300.0 / 400.0] {
            let shown = 400.0 * widen;
            let scale = (shown / 427.0_f32).min(1.0);
            let fitted = |to: [f32; 4], across: f32, down: bool| {
                let x = to[0] * scale + across * (shown - 427.0 * scale);
                let y = to[1] * scale + if down { 240.0 * (1.0 - scale) } else { 0.0 };
                [x / widen, y, to[2] * scale / widen, to[3] * scale]
            };
            let layout = CauldronRules::default().layout(10, widen, Some(4.0));
            let to = |role| layout.place(role).unwrap().to;
            assert!(near(to(CauldronRole::Top), fitted([33.5, 54.0, 360.0, 164.0], 0.5, false)), "{widen}");
            // every part but the picture at PARTS_SCALE about its anchor
            let k = PARTS_SCALE;
            let middle = |width: f32| (427.0 - width) * 0.5;
            assert!(near(to(CauldronRole::Bar), fitted([middle(310.0 * k), 20.0, 310.0 * k, 32.0 * k], 0.5, false)), "{widen}");
            assert!(near(to(CauldronRole::Back), fitted([9.0, 237.0 - 30.0 * k, 33.0 * k, 30.0 * k], 0.0, true)), "{widen}");
            assert!(near(to(CauldronRole::MoveOut), fitted([middle(230.0 * k), 240.0 - 64.0 * k, 230.0 * k, 64.0 * k], 0.5, true)), "{widen}");
            let rest = 0.8 * k;
            assert!(near(to(CauldronRole::Rest), fitted([middle(320.0 * rest), 31.0 + 134.0 * (0.8 - rest), 320.0 * rest, 240.0 * rest], 0.5, false)), "{widen}");
            // the dial's arrow on the bar where the bottom screen's points,
            // 33 + 28.3 per 1, its tip on the bar's lower edge
            let bar = layout.place(CauldronRole::Bar).unwrap();
            let dial = layout.place(CauldronRole::Dial).unwrap();
            let tip = DIAL_ZERO + 4.0 * DIAL_STEP;
            assert!((dial.from[0] + dial.from[2] * 0.5 - tip).abs() < 0.001);
            assert!((dial.to[0] + dial.to[2] * 0.5 - bar.map_x(tip)).abs() < 0.001);
            assert!((dial.to[1] - bar.map_point([0.0, DIAL_TOP])[1]).abs() < 0.001);
            // the panel's middle over it, showing the top's panel for 4
            let panel = layout.place(CauldronRole::Panel).unwrap();
            assert!((panel.to[0] + panel.to[2] * 0.5 - bar.map_x(tip)).abs() < 0.001);
            assert!((panel.from[0] + panel.from[2] * 0.5 - (PANEL_ZERO + 4.0 * PANEL_STEP)).abs() < 0.001);
        }
        // with no value there is nothing to point at
        let layout = CauldronRules::default().layout(10, 1.0, None);
        assert!(layout.place(CauldronRole::Dial).is_none() && layout.place(CauldronRole::Panel).is_none());
        assert!(layout.place(CauldronRole::Bar).is_some());
    }

    /// a moved or resized bar, or a dial and panel moved across, keeps both
    /// centred on the bar's point for the value as it slides.
    #[test]
    fn the_dial_and_panel_stay_on_an_edited_bar() {
        let mut rules = CauldronRules::default();
        let bar = rules.rule_mut(CauldronRole::Bar);
        (bar.anchor, bar.offset, bar.size) = (Anchor::TOP_LEFT, [60.0, 190.0], [250.0, 26.0]);
        rules.rule_mut(CauldronRole::Dial).offset[0] += 7.0;
        rules.rule_mut(CauldronRole::Panel).offset[0] -= 5.0;
        for widen in [1.0, 533.0 / 400.0] {
            for value in [0.0, 2.1, 8.4, 9.0] {
                let layout = rules.layout(10, widen, Some(value));
                let point = layout.place(CauldronRole::Bar).unwrap().map_x(DIAL_ZERO + value * DIAL_STEP);
                for role in [CauldronRole::Dial, CauldronRole::Panel] {
                    let place = layout.place(role).unwrap();
                    assert!((place.to[0] + place.to[2] * 0.5 - point).abs() < 0.001, "{role:?} at {value}, widen {widen}");
                }
            }
        }
    }

    /// a placement drawn over the whole screen maps every point as the
    /// placement does, so a part is moved and scaled but never cut.
    #[test]
    fn a_whole_screen_placement_keeps_the_mapping() {
        let dial = CauldronRules::default().layout(10, 427.0 / 400.0, Some(8.4)).place(CauldronRole::Dial).unwrap();
        let whole = dial.whole();
        assert_eq!(whole.to, [0.0, 0.0, 400.0, 240.0]);
        for point in [[0.0, 0.0], [dial.from[0], dial.from[1]], [250.0, 60.0], [-40.0, 300.0]] {
            let [a, b] = [whole.map_point(point), dial.map_point(point)];
            assert!((a[0] - b[0]).abs() < 0.001 && (a[1] - b[1]).abs() < 0.001, "{point:?}");
        }
    }

    #[test]
    fn a_hidden_cauldron_role_has_no_placement() {
        let mut rules = CauldronRules::default();
        rules.rule_mut(CauldronRole::Back).visible = false;
        let layout = rules.layout(10, 1.0, Some(2.0));
        assert!(layout.place(CauldronRole::Back).is_none());
        // the ring is hidden by default: the backdrop's colour shows instead
        assert!(layout.place(CauldronRole::Ring).is_none());
        assert!(CauldronRole::ALL.into_iter().filter(|&role| !matches!(role, CauldronRole::Back | CauldronRole::Ring)).all(|role| layout.place(role).is_some()));
    }

    /// the one-screen layout (issue #54) at 16:9: the bar above the
    /// picture, both centred, the pot over the picture's middle, the panel
    /// on the dial at any intensity, Move Out centred along the foot over
    /// the picture's lower edge.
    #[test]
    fn the_default_cauldron_is_one_wide_screen() {
        let widen = 427.0 / 400.0;
        let shown = |place: Placement| [place.to[0] * widen, place.to[1], place.to[2] * widen, place.to[3]];
        let middle = |b: [f32; 4]| [b[0] + b[2] * 0.5, b[1] + b[3] * 0.5];
        for value in [0.0, 2.0, 9.0] {
            let layout = CauldronRules::default().layout(10, widen, Some(value));
            let place = |role| shown(layout.place(role).unwrap());
            let (bar, top, move_out) = (place(CauldronRole::Bar), place(CauldronRole::Top), place(CauldronRole::MoveOut));
            for (name, b) in [("bar", bar), ("picture", top), ("Move Out", move_out)] {
                assert!((middle(b)[0] - 427.0 * 0.5).abs() < 2.0, "{name} centred: {b:?}");
            }
            assert!(bar[1] + bar[3] <= top[1] + 0.001, "the bar above the picture");
            assert!(top[3] / top[2] < 0.5 && top[2] > 427.0 * 0.8, "nearly the full width: {top:?}");
            assert!(move_out[1] < top[1] + top[3] && move_out[1] + move_out[3] >= 239.0, "Move Out over the picture's foot");
            // the pot and pan run 78..190 down the bottom screen, 160 across
            let rest = layout.place(CauldronRole::Rest).unwrap();
            let pot = rest.map_point([160.0, 134.0]);
            let pot = [pot[0] * widen, pot[1]];
            let [mx, my] = middle(top);
            assert!(((pot[0] - mx).powi(2) + (pot[1] - my).powi(2)).sqrt() < 10.0, "pot {pot:?} picture {:?}", [mx, my]);
            let (dial, panel) = (place(CauldronRole::Dial), place(CauldronRole::Panel));
            assert!((middle(panel)[0] - middle(dial)[0]).abs() < 4.0, "panel on the dial at {value}");
            // the hearts box in the bottom right corner, clear of Move
            // Out's button and out from under the panel
            let hearts = place(CauldronRole::Hearts);
            let [right, _] = layout.place(CauldronRole::MoveOut).unwrap().map_point([MOVE_OUT_BUTTON[0] + MOVE_OUT_BUTTON[2], 0.0]);
            assert!((427.0 - (hearts[0] + hearts[2]) - HEARTS_INSET).abs() < 0.5 && (240.0 - (hearts[1] + hearts[3]) - HEARTS_INSET).abs() < 0.5, "hearts {hearts:?}");
            assert!(hearts[0] > right * widen, "hearts {hearts:?} clear of Move Out's button, to {}", right * widen);
            assert!(hearts[1] > panel[1] + panel[3] || hearts[0] > panel[0] + panel[2], "hearts {hearts:?} under the panel {panel:?}");
            // the skull a little under the bar's own size
            assert!(dial[3] < bar[3] * 0.8, "dial {dial:?} bar {bar:?}");
        }
    }

    /// the Cauldron's older rules, the port's and ones edited to every kind
    /// of anchor, convert to Layer rules laid out for 427 that place every
    /// part as before at every width from 4:3 to 32:9, the panel and the
    /// dial still riding the bar.
    #[test]
    fn older_cauldron_rules_place_every_part_the_same() {
        let port = LegacyCauldronRules::default();
        assert_eq!(port.rules(), CauldronRules::default());
        for role in CauldronRole::ALL { assert_eq!(port.rule(role).from, role.from(), "{role:?}"); }
        let mut edited = port;
        for (index, role) in CauldronRole::ALL.into_iter().enumerate() {
            let rule = edited.rule_mut(role);
            (rule.anchor, rule.anchor_y) = ([0.0, 0.3, 0.5, 1.0, 0.75][index % 5], [1.0, 0.0, 0.6, 0.5][index % 4]);
            rule.to[0] += 11.0 * index as f32 - 30.0;
        }
        for old in [port, edited] {
            let new = old.rules();
            for width in (320..=853).map(|width| width as f32) {
                let widen = width / 400.0;
                for value in [0.0, 3.7] {
                    let boxes = new.boxes(widen, value);
                    for role in CauldronRole::ALL {
                        let (want, got) = (old.rule(role).placement(widen).to, boxes[role as usize].to);
                        // the Driver places the panel and the dial across
                        let first = if role.rides_the_bar() { 1 } else { 0 };
                        assert!((first..4).all(|at| (want[at] - got[at]).abs() < 1e-3), "{role:?} at {width}: {want:?} {got:?}");
                    }
                }
            }
        }
    }

    /// Pause's older rules convert to Layer rules that place every part
    /// as before, at every width from 4:3 to 32:9.
    #[test]
    fn older_pause_rules_place_every_part_the_same() {
        let old = LegacyPauseRules::default();
        let new = old.rules();
        assert_eq!(new, PauseRules::default());
        for width in (320..=853).map(|width| width as f32) {
            let widen = width / 400.0;
            let after = new.layout(10, widen);
            for role in QuadRole::ALL {
                let (want, got) = (old.rule(role).placement(widen), after.place(role).unwrap());
                for point in [[0.0, 0.0], [37.0, 120.0], [160.0, 61.0], [320.0, 240.0]] {
                    let (a, b) = (want.map_point(point), got.map_point(point));
                    assert!((a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01, "{role:?} at {width}: {a:?} vs {b:?}");
                }
            }
        }
    }

    #[test]
    fn pause_rules_are_editable_data() {
        let mut rules = PauseRules::default();
        // the panel sits in the middle: 20 more to the right moves it 20
        rules.rule_mut(QuadRole::Center).offset[0] += 20.0;
        let mut transform = ScreenTransform::default();
        transform.set_pause_rules(rules);
        assert_eq!(transform.layout(10, 1.0).place(QuadRole::Center).unwrap().map_x(160.0), 220.0);
    }

    /// Loading a saved state clears what a frame recorded, but the host's
    /// editable Pause and Retreat Dialog rules are not part of the
    /// console's state.
    #[test]
    fn reset_keeps_editor_rules() {
        let mut rules = PauseRules::default();
        rules.rule_mut(QuadRole::Center).offset[0] = 60.0;
        rules.rule_mut(QuadRole::LeftButton).scale = ScaleMode::Stretch;
        let mut dialog = DialogRules::default();
        dialog.panel.visible = false;
        let mut transform = ScreenTransform::default();
        transform.set_pause_rules(rules);
        transform.set_dialog_rules(dialog);
        transform.mark_drawn(12, 0);
        transform.reset();
        assert_eq!(transform.pause_rules(), rules);
        assert_eq!(transform.dialog_rules(), dialog);
        assert!(!transform.shown(12));
    }

    #[test]
    fn placements_match_the_old_offset_and_edges() {
        let layout = PauseRules::default().layout(10, 1.0);
        let place = |role| layout.place(role).unwrap();
        assert_eq!(place(QuadRole::Center).map_x(0.0), 40.0);
        assert_eq!(place(QuadRole::Center).map_x(160.0), 200.0);
        assert_eq!(place(QuadRole::Center).unmap_x(200.0), 160.0);
        assert_eq!(place(QuadRole::LeftButton).map_x(100.0), 100.0);
        assert_eq!(place(QuadRole::RightButton).map_x(0.0), 80.0);
        assert_eq!(place(QuadRole::Span).map_x(320.0), 400.0);
    }

    #[test]
    fn remove_display_follows_the_bottom_edge() {
        let rules = PauseRules::default();
        let box_at = |size: zakuro_gpu::TopSize| {
            let [_, y, _, height] = rules.layout(10, size).place(QuadRole::Corner).unwrap().to;
            (size.layout_y(y), height * size.stretch())
        };
        let (y, height) = box_at(zakuro_gpu::TopSize::NATIVE);
        let (tall_y, tall_height) = box_at(zakuro_gpu::TopSize::FOUR_THREE);
        assert!((tall_y - y - 30.0).abs() < 0.001);
        assert!((tall_height - height).abs() < 0.001);
    }

    /// each rule hides its own group from the layout, at its own index, and
    /// showing it puts the group back.
    #[test]
    fn hidden_pause_rules_leave_the_layout_and_return() {
        let roles = [
            QuadRole::Span,
            QuadRole::Center,
            QuadRole::LeftButton,
            QuadRole::RightButton,
            QuadRole::Corner,
        ];
        for (hidden, role) in roles.iter().enumerate() {
            let mut rules = PauseRules::default();
            rules.rule_mut(*role).visible = false;
            let layout = rules.layout(10, 1.0);
            for (index, other) in roles.iter().enumerate() {
                assert_eq!(layout.place(*other).is_some(), index != hidden, "{other:?}");
            }
            rules.rule_mut(*role).visible = true;
            assert!(rules.layout(10, 1.0).place(*role).is_some(), "{role:?}");
        }
    }

    /// every Screen, of every family, can take the 60 cap: while it is the
    /// one shown its pictures are the title's own, and taking the cap off
    /// lets it draw in between again.
    #[test]
    fn every_screen_can_be_capped_to_sixty() {
        for spec in SCREENS {
            let mut transform = ScreenTransform::default();
            assert_eq!(transform.rate(spec.id), ScreenRate::Host, "{:?} starts on the host's rate", spec.id);
            assert!(!transform.capped(spec.id));
            transform.mark_active(spec.id, 10);
            assert!(!transform.real_frames_only(10), "{:?} draws in between", spec.id);

            transform.set_rate(spec.id, ScreenRate::Sixty);
            assert!(transform.capped(spec.id));
            assert!(transform.real_frames_only(10), "{:?} capped at 60", spec.id);

            transform.set_rate(spec.id, ScreenRate::Host);
            assert!(!transform.real_frames_only(10), "{:?} off the cap", spec.id);
        }
    }

    /// the cap is per Screen: another Screen's cap leaves the shown one
    /// drawing in between, and a cap lapses once its Screen is gone.
    #[test]
    fn a_cap_covers_only_its_screen_and_lapses_with_it() {
        let mut transform = ScreenTransform::default();
        transform.set_rate(Screen::Pause, ScreenRate::Sixty);
        transform.mark_active(Screen::MainMenu, 10);
        assert!(!transform.real_frames_only(10));

        transform.mark_active(Screen::Pause, 11);
        assert_eq!(transform.active(11), Some(Screen::Pause));
        assert!(transform.real_frames_only(11));
        assert!(transform.real_frames_only(14), "the cap holds while the Screen is shown");
        assert_eq!(transform.active(15), None);
        assert!(!transform.real_frames_only(15), "and lapses once it is gone");
    }

    /// loading a state clears what a frame recorded, but the host's caps are
    /// not the console's state.
    #[test]
    fn reset_keeps_screen_caps() {
        let mut transform = ScreenTransform::default();
        transform.set_rate(Screen::Vault, ScreenRate::Sixty);
        transform.mark_active(Screen::Vault, 12);
        transform.reset();
        assert_eq!(transform.rate(Screen::Vault), ScreenRate::Sixty);
        assert_eq!(transform.active(12), None);
        assert!(!transform.real_frames_only(12));
    }

    /// placements are seated from a completed title frame, and a picture in
    /// between reads that same layout: its t never reaches geometry.
    #[test]
    fn in_between_pictures_never_seat_a_blended_layout() {
        let transform = ScreenTransform::default();
        let real = transform.layout(12, 1.4);
        assert_eq!(real.frame(), 12);
        let roles = [QuadRole::Span, QuadRole::Center, QuadRole::LeftButton, QuadRole::RightButton, QuadRole::Corner];
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let between = transform.layout_for(12, 1.4, crate::PictureKind::InBetween(t));
            assert_eq!(between.frame(), 12, "t {t} must not seat a frame of its own");
            for role in roles {
                let (real, between) = (real.place(role), between.place(role));
                assert_eq!(real.map(|place| (place.from, place.to)), between.map(|place| (place.from, place.to)), "{role:?} at t {t}");
            }
        }
    }
}
