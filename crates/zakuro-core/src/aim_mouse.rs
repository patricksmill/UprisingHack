//! mouse aiming and a smaller HUD for Kid Icarus: Uprising (USA), a test of
//! what a port's overrides will do: the mouse's movement goes straight into
//! the aim delta the game's touch handling produces, with none of its
//! smoothing or flick, and the top screen's HUD and reticle are drawn
//! smaller. only the interpreter stops where this looks, so the functions
//! these places are in run in it, see FUNCTIONS.

use crate::System;

mod dodge;
pub mod debug_tool;
mod idol_view;
pub mod layer_rule;
pub mod layout_check;
mod command_lists;
mod menu_top;
mod pause_settings;
mod generated_rows;
mod hud_display;
mod portrait_dim;
mod idol_award;
mod menu_memory;
pub mod port_arena;
pub use port_arena::PartitionInfo;
pub(crate) use generated_rows::{find_after_load as find_generated_rows_after_load, MORE_CONTROLS_EDIT};
pub use generated_rows::RowSettings;
pub use pause_settings::{RowStep, BINDING_ROWS, SETTING_ROWS};
mod screen_transform;
mod script_fades;
pub mod single_view;
pub mod region;
pub mod variable_step;
mod weapon_rows;
use menu_top::{MenuTop, EIGHTH_ROW};
pub use menu_top::{armory_rules, current_menu, current_scripted_screen, scripted_layout_fallback, layer_rects, node_rects, art_rects, probe_nodes, layer_textures, IdolPointer, LayerTexture,
    scripted_layer_key, scripted_layer_keys, scripted_layer_index, scripted_layer_roles, scripted_split_layers, scripted_word_bases, scripted_screen_name, scripted_screen_named, scripted_screens, seat_override,
    scripted_layers_at, check_scripted_screen};
pub use layer_rule::{Anchor, Edge, LayerRule, Role, Room, RuledLayers, ScaleMode};
pub use screen_transform::{CauldronRole, CauldronRules, LegacyCauldronRules, DialogRules, LegacyDialogRules, LegacyLoadingRules, LoadingRole, LoadingRules, LegacyPauseRules, PauseRules, QuadRole, PAUSE_PARTS, Placement, PlacementRule, RuleScale, Screen, ScreenRate};
use screen_transform::{Activate, ScreenLayout, ScreenTransform, CAULDRON_CONTROLS};

/// Kid Icarus: Uprising, the USA cartridge.
pub const PROGRAM_ID: u64 = 0x0004_0000_0003_0100;

/// the homuhomu Undub, a CIA of its own whose code is the USA cartridge's,
/// byte for byte: the same addresses, so the same hooks.
pub const UNDUB_PROGRAM_ID: u64 = 0x0004_0000_0085_4200;

/// whether the title runs code this module hooks: the USA cartridge's, at
/// its own addresses, or the European or Japanese one's, through `region`.
pub fn ported(program_id: u64) -> bool {
    region::Build::of(program_id).is_some()
}

/// Kid Icarus: Uprising, the European cartridge: English, French, German,
/// Italian and Spanish, picked by the console's language. its code is laid
/// out apart from the USA cartridge's (kiu/analysis/FINDINGS.md, "European
/// build"): the hooks reach it through `region`'s table.
pub const EUR_PROGRAM_ID: u64 = 0x0004_0000_0003_0200;

/// Kid Icarus: Uprising, the Japanese cartridge, always in Japanese. its code
/// is laid out apart from the USA cartridge's, and some of its data and bss
/// (kiu/analysis/jpn-hooks.md): the hooks reach it through `region`'s table.
pub const JPN_PROGRAM_ID: u64 = 0x0004_0000_0003_0000;

/// every Kid Icarus: Uprising UprisingHack boots, each one hooked.
pub const PROGRAM_IDS: [u64; 4] = [PROGRAM_ID, UNDUB_PROGRAM_ID, EUR_PROGRAM_ID, JPN_PROGRAM_ID];

/// whether the title is Kid Icarus: Uprising, of any region.
pub fn kid_icarus(program_id: u64) -> bool {
    PROGRAM_IDS.contains(&program_id)
}

/// the top screen's right eye, which the game draws every frame even with
/// the 3D off, the same draws as the left eye's (0x18080000) with the right
/// camera: never shown, so the GPU drops them. the bottom screen draws
/// into the same VRAM at its own size, 240 by 320, which is kept.
pub const RIGHT_EYE: zakuro_gpu::UnseenTarget = zakuro_gpu::UnseenTarget { address: 0x1800_0000, dimensions: 0x011F_F100 };

/// Extra hook addresses that share a function with an entry in `PLACES`
/// (historically omitted from `PLACES` because `interpret_at` interpreted whole
/// functions, but required explicitly for per-instruction native `HOOK()` sites).
const SHARED_FUNCTION_HOOKS: [u32; 15] = [
    PAUSE_MENU[0].place,
    PAUSE_MENU[2].site,
    PAUSE_MENU[3].site,
    PAUSE_MENU[4].site,
    PAUSE_MENU[5].site,
    PAUSE_MENU[6].site,
    PAUSE_MENU[7].site,
    PAUSE_MENU[8].site,
    DIALOG_TEXT,
    PAUSE_TOUCH,
    PAUSE_INPUT_DONE,
    PAUSE_TOUCHES,
    OPTIONS_TOUCHES,
    DIALOG_CURSOR_SOUND,
    CAMERA_CALL_COPIED,
];

/// The shared hook addresses, plus the Pause settings, shared-function, and 60 FPS patch hooks.
pub fn hook_addresses(_build: region::Build) -> impl Iterator<Item = u32> {
    PLACES
        .into_iter()
        .chain(screen_transform::SCRIPTED_UPDATES)
        .chain(SHARED_FUNCTION_HOOKS)
        .chain(pause_settings::PLACES)
        .chain(variable_step::SIXTY_FPS_HOOKS)
}

/// Intra-function resume targets that hooks may jump to, so recompiled code
/// includes them in `dispatch:` and `entries.c` without interpreter fallback.
pub fn hook_targets(_build: region::Build) -> impl Iterator<Item = u32> {
    [LEFT_EYE_AGAIN, BOTTOM_SCENE_RETURN]
        .into_iter()
        .chain(hud_display::TARGETS)
        .chain(idol_award::TARGETS)
        .chain(pause_settings::TARGETS)
        .chain(menu_top::TARGETS)
        .chain(single_view::RIGHT_EYE_PASSES.iter().map(|pass| pass.resume))
}

/// the places below, which the interpreter has to run for it to stop at
/// them: every function whose code takes one in runs in it, the rest of the
/// game stays recompiled. one place a function does, the pause menu's top
/// places are in the top pass TOP_UI_AFTER_HUD is in, and the dialogs'
/// in one function, their bottom sites in another, and the paused input's
/// in one.
pub const PLACES: [u32; 203] = [
    dodge::LOCAL_PAD, dodge::LAND_FLICK, dodge::AIR_INPUT, dodge::AIR_REQUEST, dodge::AIR_RETURN,
    DRAW_MESSAGE_LINE, DRAW_MESSAGE_LINE_TOP,
    SOLO_CAMERA, SOLO_CAMERA_RET1, SOLO_CAMERA_RET2, APPLY_CONTROLS, INPUT_FRAME, MOVE_CHOICE_PICK,
    0x0025EF84,
    0x00A390F0, 0x00A3872C, 0x00A38514,
    0x002A3374, 0x002A3470, 0x002A34C8, 0x002A3378, 0x002A3474, 0x002A34CC,
    AIM_OWNERSHIP,
    AFTER_AIM_DELTA,
    BEFORE_CAMERA_TURN,
    PITCH_LIMITS,
    CAMERA_DISTANCE,
    CAMERA_ZOOM_RATIO,
    SPRITE_FLUSH,
    PROJECTION,
    PASS_BEGIN,
    RETICLE_DRAW,
    TOP_UI_AFTER_HUD,
    LOADING_PASS,
    TIP_CAMERA,
    UI_COMMANDS,
    PAUSE_MENU[0].site,
    PAUSE_MENU[1].site,
    PAUSE_MENU[1].place,
    MIRRORED[0].site,
    MIRRORED[1].site,
    MIRRORED[2].site,
    MIRRORED[3].site,
    MIRRORED[4].site,
    MIRRORED[5].site,
    MIRRORED[6].site,
    MIRRORED[7].site,
    MIRRORED[8].site,
    BOTTOM_BATTLE_UI,
    PAUSE_KEY,
    PAUSE_OPTION_FOUND,
    OPTIONS_OPTION_FOUND,
    DIALOG_INPUT,
    CAULDRON[0],
    CAULDRON[1],
    CAULDRON_CURSOR_KEYS_DONE,
    TOP_SCENE_3D,
    TOP_TEXT,
    TOP_TEXT_DRAWN,
    TOP_SCENE_DRAWN,
    BOTTOM_SCENE_DRAW,
    BOTTOM_SCENE_3D_DRAWN,
    menu_top::SCISSOR,
    menu_top::SCISSOR_DONE,
    menu_top::BOTTOM_TEXT,
    menu_top::BOTTOM_TRANSLUCENT,
    menu_top::FONT_DRAW,
    menu_top::FONT_DRAWN,
    command_lists::CLEAR_COMMAND_LIST,
    script_fades::CLEAR_WORKS,
    PROFILE_NOTICE,
    FILE_DELETE_CHECK,
    FILE_DELETE_CHORD_DONE,
    CAMERA_CALL,
    RIGHT_EYE_LAYER,
    single_view::EYE_SWITCH,
    menu_top::START,
    menu_top::FINISHED,
    menu_top::CIRCLE_SHADOW_DRAW,
    MENU_NO_TOUCH,
    0x003506C4,
    0x00321720, 0x0032178C, 0x003217F8, 0x00321864,
    0x0026E0A0, 0x0026E114, 0x0026E18C, 0x0026E204,
    0x00284898, 0x00284948, 0x002849F8, 0x00284AA8,
    0x00219A64, 0x00219AD8, 0x00219B50, 0x00219BC8,
    0x0023C1AC, 0x0023C238, 0x0023C2C8, 0x0023C384,
    0x002E135C, 0x002E1854, 0x00293848, 0x002938CC,
    0x002474B0, 0x0024751C, 0x00247588, 0x002475F4,
    0x0019560C, 0x0019568C, 0x0019570C, 0x00195784,
    0x002535C0, 0x00253610, 0x00253660, 0x002536B0,
    0x002D590C, 0x002D5B40, 0x002D5D74, 0x002D699C,
    0x00241368,
    0x002BC5A4, 0x002BC618, 0x002BC688, 0x002BC6CC,
    0x002B75E4, 0x002B7638, 0x002B7688, 0x002B76E0,
    0x001C66CC,
    variable_step::PLACES[0], variable_step::PLACES[1], variable_step::PLACES[2], variable_step::PLACES[3],
    variable_step::PLACES[4], variable_step::PLACES[5], variable_step::PLACES[6], variable_step::PLACES[7],
    variable_step::PLACES[8], variable_step::PLACES[9], variable_step::PLACES[10], variable_step::PLACES[11],
    variable_step::PLACES[12], variable_step::PLACES[13],
    generated_rows::BODY_FOUND, generated_rows::REDRAWN,
    generated_rows::LEFT_MISSED, generated_rows::RIGHT_MISSED, generated_rows::TOUCH_MISSED, generated_rows::A_MISSED,
    generated_rows::submenus::OPEN, generated_rows::submenus::HINT,
    generated_rows::submenus::LEAVE, generated_rows::submenus::PAGE_BACK,
    hud_display::PLACES[0], hud_display::PLACES[1], hud_display::PLACES[2], hud_display::PLACES[3],
    hud_display::PLACES[4], hud_display::PLACES[5], hud_display::PLACES[6], hud_display::PLACES[7],
    hud_display::PLACES[8], hud_display::PLACES[9], hud_display::PLACES[10],
    portrait_dim::BOXES,
    idol_award::PLACES[0], idol_award::PLACES[1], idol_award::PLACES[2], idol_award::PLACES[3], idol_award::PLACES[4],
    menu_memory::PLACES[0], menu_memory::PLACES[1], menu_memory::PLACES[2], menu_memory::PLACES[3], menu_memory::PLACES[4],
    menu_memory::PLACES[5], menu_memory::PLACES[6], menu_memory::PLACES[7], menu_memory::PLACES[8], menu_memory::PLACES[9],
    menu_memory::PLACES[10],
    port_arena::PLACES[0], port_arena::PLACES[1], port_arena::PLACES[2], port_arena::PLACES[3],
    weapon_rows::PLACES[0], weapon_rows::PLACES[1], weapon_rows::PLACES[2], weapon_rows::PLACES[3],
    weapon_rows::PLACES[4], weapon_rows::PLACES[5], weapon_rows::PLACES[6], weapon_rows::PLACES[7],
    weapon_rows::PLACES[8], weapon_rows::PLACES[9], weapon_rows::PLACES[10], weapon_rows::PLACES[11],
    weapon_rows::PLACES[12], weapon_rows::PLACES[13], weapon_rows::PLACES[14],
];

/// the Fiend's Cauldron's pot (a task, vtable 0x00CF9AEC), the update it
/// runs each frame while the bar is shown, then while it pours after Move
/// Out. it runs on that screen alone, not on the chapter select before it,
/// the next screen or in a battle.
const CAULDRON: [u32; 2] = [0x00251624, 0x00251C40];

/// the Fiend's Cauldron's cursor, the dial, Move Out or Back lit for the
/// keys to use, a task (vtable 0x00CEE170). its update, 0x0027B100, goes
/// on at 0x0027BBA0 once it has handled the keys, the cursor in r4. what
/// is lit is named at +0xD8, a hash then a string. an arrow key lights
/// another by 0x003062F0(cursor, name), then 0x00305D44(cursor, 1), which
/// moves the light and plays the cursor's sound, then setting bit 0x10 of
/// +0x191: a name is a hash, then a string, a pointer to its characters
/// and room for 0x20 of them.
const CAULDRON_CURSOR_KEYS_DONE: u32 = 0x0027BBA0;
const CAULDRON_CURSOR: u32 = 0x00CEE170;
const CAULDRON_CURSOR_LIT: u32 = 0xD8;
const SET_CAULDRON_CURSOR: u32 = 0x003062F0;
const CAULDRON_CURSOR_MOVED: u32 = 0x00305D44;
const CAULDRON_CURSOR_FLAGS: u32 = 0x191;
/// the names, and their hashes, of the dial, Move Out and Back.
const CAULDRON_CURSOR_NAMES: [(&str, u32); 3] = [("Level_Bar", 0x53D3_F0F1), ("GO", 0xCD94_A288), ("return", 0x928B_EAA4)];

/// the menus outside battle take touches through one class (vtable
/// 0x00CFC340): 0x0071C420 reads the touch each frame and, with none, calls
/// its slot 0x00A391E4, it in r0. 0x00A38324(out, it, &xy) finds what is
/// under a pixel, frontmost: out gets the layer, then the element's index,
/// -1 for none. a layer's part is at +0x38, and 0x00326D74(part, &PART_KEY)
/// +0x1C is the part's descriptor, its name at +0x18, as CAULDRON_CURSOR's.
const MENU_NO_TOUCH: u32 = 0x00A391E4;
const MENU_TOUCH: u32 = 0x00CFC340;
const MENU_HIT: u32 = 0x00A38324;
const LAYER_PART: u32 = 0x38;
const PART_LOOKUP: u32 = 0x00326D74;
const PART_KEY: u32 = 0x00D71744;
const PART_DESCRIPTOR: u32 = 0x1C;
const DESCRIPTOR_NAME: u32 = 0x18;

/// a call of the game's: the function, r0 to r2.
type MenuCall = (u32, [u32; 3]);

/// what the mouse is over in a menu: its part's hash and where its name is
/// (a hash, then a string), and the element.
#[derive(Clone, Copy)]
struct Found {
    hash: u32,
    name: u32,
    element: u32,
    part: u32,
}

/// the four directions the menus' keys navigate in. the game's native
/// direction codes are up 7, down 1, left 3, right 5; the even codes are
/// diagonals and are not separate editor choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum NavigationDirection {
    Up,
    Down,
    Left,
    Right,
}

impl NavigationDirection {
    /// the direction whose native code this is, when it is a cardinal one.
    fn from_native_code(code: u32) -> Option<Self> {
        match code {
            7 => Some(Self::Up),
            1 => Some(Self::Down),
            3 => Some(Self::Left),
            5 => Some(Self::Right),
            _ => None,
        }
    }
}

/// Explicit directional destination keyed by the same Screen/layer indices
/// as editor placements. Missing links retain the game's native route.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NavigationLink {
    pub screen: usize,
    pub from: usize,
    pub direction: NavigationDirection,
    pub to: usize,
}

/// A menu press waits for release to click, or becomes a native touch
/// when held for 200 ms or moved four bottom-screen pixels.
struct MenuPress {
    pointer: (f32, f32),
    object: u32,
    since: u64,
    dragging: Option<u64>,
    /// on the weapon list's eighth Row, which the game's own touch can't
    /// reach: held, it still waits for release, and it drags the list as a
    /// press on the Row above would.
    eighth: bool,
}


/// The Vault's Idols, Music Gallery, Power Portrait, Offering, Idol Toss,
/// Records, AR and Back: a hash at +0x44 and its name after it.
/// 0x00345C18(object, part, 1) outlines the part where a pointer finds
/// it, as the screen's own pointer handler does (0 for a key), and A
/// 0x00345FDC(object) presses whichever part that hash is.
const OUTLINE_VAULT: u32 = 0x00345C18;

fn outline_vault(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    if read_word(system, object + BUTTONS_OUTLINED) == found.hash {
        return Some(Vec::new());
    }
    Some(vec![(OUTLINE_VAULT, [object, found.name, 1])])
}

/// The Vault's Idols keep no outline state of their own: a tap selects a
/// Row or leaves by Back, so the pointer's press is that tap.
fn outline_none(_: &mut System, _: u32, _: Found) -> Option<Vec<MenuCall>> {
    None
}

/// Birthday Entry's input state: when the current touch began, the
/// buttons held last frame, and a key's tap with the frame it began.
#[derive(Debug, Clone, Copy, Default)]
struct BirthdayInput {
    touched: Option<u64>,
    last: crate::services::hid::PadState,
    tap: Option<((u16, u16), u64)>,
}
/// frames a tap touches; a press held from BIRTHDAY_TAP to BIRTHDAY_REPEAT
/// frames lets go, then touches again to step on (about 0.4 s)
const BIRTHDAY_TAP: u64 = 2;
const BIRTHDAY_REPEAT: u64 = 24;
/// the picker's buttons on the bottom screen: each column's arrows, Cancel, Confirm
const BIRTHDAY_MONTH_UP: (u16, u16) = (117, 58);
const BIRTHDAY_MONTH_DOWN: (u16, u16) = (117, 156);
const BIRTHDAY_DAY_UP: (u16, u16) = (203, 58);
const BIRTHDAY_DAY_DOWN: (u16, u16) = (203, 156);
const BIRTHDAY_CANCEL: (u16, u16) = (60, 224);
const BIRTHDAY_CONFIRM: (u16, u16) = (260, 224);

/// I'm Finished!'s choices (Continue, Return to Menu, Change Gear), the
/// elements `BL_B4000`..`BL_B4002` of its part `sel`: the Cursor is the
/// byte at +0x630, the choices are up while +0x24C is 8, and Change Gear
/// only while +0x248 has 0x40. Its keys, 0x001C59B8(object, buttons,
/// direction), move the Cursor a row (0 up, 1 down) with the Cursor's
/// sound; A is 0x001F8228(object). A touch on a choice outlines it and on
/// the outlined one uses it (0x001C5D2C), as a hover and a click do here.
const CONTINUE_STATE: u32 = 0x24C;
const CONTINUE_CHOOSING: u32 = 8;
const CONTINUE_FLAGS: u32 = 0x248;
const CONTINUE_GEAR: u8 = 0x40;
const CONTINUE_CURSOR: u32 = 0x630;
const CONTINUE_KEYS: u32 = 0x001C_59B8;
const CONTINUE_CHOICES: [&[u8]; 3] = [b"BL_B4000", b"BL_B4001", b"BL_B4002"];

fn outline_continue(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    if read_word(system, object + CONTINUE_STATE) != CONTINUE_CHOOSING {
        return None;
    }
    // an element's first word is its name
    let mut name = [0u8; 8];
    let text = read_word(system, found.element);
    if !system.memory.is_readable(text, 8) {
        return None;
    }
    system.memory.read_bytes(text, &mut name);
    let row = CONTINUE_CHOICES.iter().position(|choice| *choice == name)?;
    let mut bytes = [0u8; 2];
    system.memory.read_bytes(object + CONTINUE_FLAGS, &mut bytes[..1]);
    if row == 2 && bytes[0] & CONTINUE_GEAR == 0 {
        return None;
    }
    system.memory.read_bytes(object + CONTINUE_CURSOR, &mut bytes[1..]);
    let steps = row as i32 - i32::from(bytes[1]);
    // the keys read their press from a button record: bit 0 pressed
    let scratch = ((system.cpu.regs[13] - 0x40) & !7) + 0x30;
    system.memory.write_bytes(scratch, &1u32.to_le_bytes());
    Some((0..steps.unsigned_abs()).map(|_| (CONTINUE_KEYS, [object, scratch, u32::from(steps > 0)])).collect())
}

/// Treasure Hunt's board and Back: the one picked a hash at +0x34 and its
/// name after it. 0x0020207C(object, part) sets both from the part, as a
/// touch on it does (its handler, 0x001CBFCC), and Back goes back.
const TREASURE_PICKED: u32 = 0x34;
const PICK_TREASURE_PART: u32 = 0x0020_207C;

fn outline_treasure(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    if read_word(system, object + TREASURE_PICKED) == found.hash {
        return Some(Vec::new());
    }
    Some(vec![(PICK_TREASURE_PART, [object, found.part, 0])])
}

/// Idol Toss's bowl and Back: the outlined one an index at +0x3B8 into its
/// parts, at +0x44, +0x254 and +0x1D0 of the scene its task keeps (kind
/// 0x00D71458), its hash at +0x48 and its name after it. its keys step
/// the index and copy both from there (0x0024E9F8); so does a touch, with
/// 0x0022CF38(object's +0x38, +0x48), which finds the part under it.
const IDOL_INDEX: u32 = 0x3B8;
const IDOL_OUTLINED: u32 = 0x48;
const IDOL_NAME: u32 = 0x4C;
const IDOL_PARTS: [u32; 3] = [0x44, 0x254, 0x1D0];
const IDOL_KIND: u32 = 0x00D7_1458;

fn outline_idol(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    if read_word(system, object + IDOL_OUTLINED) == found.hash {
        return Some(Vec::new());
    }
    let task = read_word(system, object + 0x30);
    let scene = kept_of_kind(system, task, IDOL_KIND);
    if scene == 0 {
        return None;
    }
    let index = (0..IDOL_PARTS.len()).find(|&part| read_word(system, scene + IDOL_PARTS[part]) == found.hash)?;
    system.memory.write_bytes(object + IDOL_INDEX, &(index as u32).to_le_bytes());
    system.memory.write_bytes(object + IDOL_OUTLINED, &found.hash.to_le_bytes());
    Some(vec![(COPY_NAME, [object + IDOL_NAME, found.name + 4, 0])])
}

/// Practice Range's Air Battle, Land Battle and Gear: the outlined one a
/// hash at +0x2E4, its name a string after it; a key writes the next name
/// into a queue at +0x33C and sets +0x374's bit 0, and the update's own
/// step, 0x00283DE0(object), copies it in with 0x002EA7A0(+0x2E4, +0x33C),
/// plays the cursor's sound and marks the part's animation. the same here,
/// for the part under the mouse: queue it, flag it, then apply it. A,
/// 0x0030B5B4(object), acts on the hash at +0x2E4: Air Battle and Land
/// Battle start with 0x00340ED4(object, 0 or 1), Gear opens the armory
/// with 0x0030B68C(object).
const PRACTICE_OUTLINED: u32 = 0x2E4;
const PRACTICE_QUEUE: u32 = 0x33C;
const PRACTICE_FLAGS: u32 = 0x374;
const OUTLINE_PRACTICE_PART: u32 = 0x002EA7A0;
const APPLY_PRACTICE_QUEUE: u32 = 0x00283DE0;

fn outline_practice(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    if read_word(system, object + PRACTICE_OUTLINED) == found.hash {
        return Some(Vec::new());
    }
    let mut flags = [0u8];
    system.memory.read_bytes(object + PRACTICE_FLAGS, &mut flags);
    system.memory.write_bytes(object + PRACTICE_FLAGS, &[flags[0] | 1]);
    Some(vec![
        (OUTLINE_PRACTICE_PART, [object + PRACTICE_QUEUE, found.name, 0]),
        (APPLY_PRACTICE_QUEUE, [object, 0, 0]),
    ])
}

/// file select's outlined part at +0x34, a hash; its parts, the three
/// books (book_01 to _03), Back (return) and How to Play (guide). its keys
/// go along its navigation table and outline the next part by 0x00302488
/// (object, &name), which also turns its book, shows its file's panel and
/// plays the cursor's sound; A (0x003374D0) opens the book, goes back or
/// shows the guide.
const FILE_OUTLINED: u32 = 0x34;
const FILE_PARTS: [u32; 5] = [0xA70D_5C65, 0xA70D_5C64, 0xA70D_5C67, 0x928B_EAA4, 0x8D79_D12E];
const OUTLINE_FILE_PART: u32 = 0x00302488;

fn outline_file(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    if !FILE_PARTS.contains(&found.hash) {
        return None;
    }
    let outlined = read_word(system, object + FILE_OUTLINED) == found.hash;
    Some(if outlined { Vec::new() } else { vec![(OUTLINE_FILE_PART, [object, found.name, 0])] })
}

/// chapter select's outlined part at +0x6C, a hash: the chapters' list
/// (BtThumbnail) or Back (Return). 0x00367394(object) outlines the list,
/// 0x003668E8(object) Back, as up and down do; the chapter, +0x12C from 0,
/// is picked by 0x00343FF8(object, chapter, 1), as left and right do,
/// which scrolls the list to it. each chapter is an element of the list,
/// named ML_B0001 to ML_B0026 by its number (two of them twice, _0 and
/// _1). on the top screen the list is a row of Rows (menu_top), each
/// picking its own chapter. A, 0x003675C0, goes to the chapter's Fiend's
/// Cauldron or back.
const CHAPTER_OUTLINED: u32 = 0x6C;
const CHAPTER: u32 = 0x12C;
const CHAPTER_LIST: u32 = 0x4D6A_3DE7;
const CHAPTER_BACK: u32 = 0x9A07_E025;
const OUTLINE_CHAPTER_LIST: u32 = 0x00367394;
const OUTLINE_CHAPTER_BACK: u32 = 0x003668E8;
const PICK_CHAPTER: u32 = 0x00343FF8;

fn outline_chapter(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    let outlined = read_word(system, object + CHAPTER_OUTLINED);
    match found.hash {
        CHAPTER_BACK => Some(if outlined == CHAPTER_BACK { Vec::new() } else { vec![(OUTLINE_CHAPTER_BACK, [object, 0, 0])] }),
        // the List is drawn as Rows, which give their chapter (from 0) in
        // name with no element; the native thumbnails under the controls
        // are hidden and found by no one
        CHAPTER_LIST if found.element == 0 => {
            let chapter = found.name;
            let mut calls = Vec::new();
            if outlined != CHAPTER_LIST {
                calls.push((OUTLINE_CHAPTER_LIST, [object, 0, 0]));
            }
            if read_word(system, object + CHAPTER) != chapter {
                calls.push((PICK_CHAPTER, [object, chapter, 1]));
            }
            Some(calls)
        }
        _ => None,
    }
}

/// the hub's button menus (the main menu's Solo, StreetPass, Vault,
/// Together, Options, AR, the guide and Back): the outlined part at +0x44,
/// a hash, and its name at +0x48 (a string). their keys step along a
/// table by 0x0034E1B8(object, direction), which writes both, copies them
/// to +0x70 and +0x74, refreshes the outline with 0x0036FB58(object, 0),
/// reading only +0x44 and +0x48, and plays the cursor's sound with
/// 0x002B435C(object's +0x30, 7). the same here, for the part under the
/// mouse; A is 0x0036F59C(object).
const BUTTONS_OUTLINED: u32 = 0x44;
const BUTTONS_LAST: u32 = 0x70;
const BUTTONS_SOUND_OWNER: u32 = 0x30;
const COPY_NAME: u32 = 0x00352A9C;
const REFRESH_BUTTONS: u32 = 0x0036FB58;
const BUTTONS_SOUND: u32 = 0x002B435C;

fn outline_buttons(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    if read_word(system, object + BUTTONS_OUTLINED) == found.hash {
        return Some(Vec::new());
    }
    system.memory.write_bytes(object + BUTTONS_OUTLINED, &found.hash.to_le_bytes());
    system.memory.write_bytes(object + BUTTONS_LAST, &found.hash.to_le_bytes());
    let owner = read_word(system, object + BUTTONS_SOUND_OWNER);
    Some(vec![
        (COPY_NAME, [object + BUTTONS_OUTLINED + 4, found.name + 4, 0]),
        (COPY_NAME, [object + BUTTONS_LAST + 4, found.name + 4, 0]),
        (REFRESH_BUTTONS, [object, 0, 0]),
        (BUTTONS_SOUND, [owner, 7, 0]),
    ])
}

/// Options' buttons (Controls, Volume, Other and Back), and Reticle/
/// Camera's (Air Battle, Land Battle and Back; its own copies, 0x00251D74
/// outlining, A 0x0029B26C): the outlined part
/// at +0x44 as the main menu's, but a key queues the next one: first
/// 0x002BFE50(object + 0x34, &{hash, name}), which updates the parts'
/// states for it, then its hash
/// and name copied to +0x9C by 0x002EA7A0(at, &{hash, name}) and +0xD4's
/// bit 0 set (bit 1 for a move back), and 0x002B4428(object), early in
/// the update, outlines it, posts it to the buttons' animations and plays
/// the cursor's sound. A is 0x002FB9E0(object).
const QUEUED_PART: u32 = 0x9C;
const QUEUED: u32 = 0xD4;
const QUEUE_PART: u32 = 0x002EA7A0;
const LEAVE_PART: u32 = 0x002BFE50;
const LEAVE_FROM: u32 = 0x34;

fn outline_queued(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    if read_word(system, object + BUTTONS_OUTLINED) == found.hash {
        return Some(Vec::new());
    }
    let mut queued = [0u8];
    system.memory.read_bytes(object + QUEUED, &mut queued);
    system.memory.write_bytes(object + QUEUED, &[queued[0] & !2 | 1]);
    Some(vec![(LEAVE_PART, [object + LEAVE_FROM, found.name, 0]), (QUEUE_PART, [object + QUEUED_PART, found.name, 0])])
}

/// Together queues cursor moves like Options, with its own field offsets.
/// Stats is a touch-only toggle and does not replace the selected button.
fn outline_together(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    if !matches!(found.hash, 0x44DE270A | 0x48B0D8AA | 0x71966FCC | 0x9A07E025) {
        return None;
    }
    if read_word(system, object + 0xA0) == found.hash {
        return Some(Vec::new());
    }
    let mut flags = [0u8];
    system.memory.read_bytes(object + 0x130, &mut flags);
    system.memory.write_bytes(object + 0x130, &[(flags[0] & !2) | 1]);
    Some(vec![(LEAVE_PART, [object + 0x90, found.name, 0]), (QUEUE_PART, [object + 0xF8, found.name, 0])])
}

/// Solo's Move Out, Arms Altar, Practice Range, Idol Toss, Gear,
/// Treasure Hunt and Back: keys queue the name at +0xFC and set +0x150
/// bit 0. Its update posts the outline, sound, hint and camera together,
/// then copies the name to +0x5C; A uses it through 0x00370300.
fn outline_solo(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    // The opening guide owns input while +0x144 is 1.
    if read_word(system, object + 0x144) == 1 {
        return None;
    }
    if read_word(system, object + 0x5C) == found.hash {
        return Some(Vec::new());
    }
    let mut flags = [0u8];
    system.memory.read_bytes(object + 0x150, &mut flags);
    system.memory.write_bytes(object + 0x150, &[flags[0] | 1]);
    Some(vec![(LEAVE_PART, [object + 0x4C, found.name, 0]), (QUEUE_PART, [object + 0xFC, found.name, 0])])
}
const SOLO_CAMERA: u32 = 0x00321D28;
const SOLO_CAMERA_RET1: u32 = 0x002ECE08;
const SOLO_CAMERA_RET2: u32 = 0x002EDEC0;
const HASH_PRACTICE_RANGE: u32 = 0x94CE_5E14;
const HASH_IDOL_TOSS: u32 = 0x4F73_A4C0;


/// Arms Altar's buttons: keys and touches both move the outline, sound
/// and animations by 0x00322DB0(object, &name, repeat), keeping the
/// current name at +0x44. A uses it through 0x00322C34.
const OUTLINE_ALTAR: u32 = 0x00322DB0;

fn outline_altar(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    let outlined = read_word(system, object + BUTTONS_OUTLINED) == found.hash;
    Some(if outlined { Vec::new() } else { vec![(OUTLINE_ALTAR, [object, found.name, 0])] })
}

/// Armory lists share the game's scroll control: a row at +0xE4,
/// viewport at +0xEC, row height at +0xFC, and cursor refresh 0x0031AED8.
const GOODS_PANEL: u32 = 0x569F4534;
const POWER_LIST_HASH: u32 = 0x104FFC79;
const REFRESH_LIST: u32 = 0x0031AED8;

fn armory_list(system: &mut System, object: u32) -> Option<u32> {
    match read_code(system, object) {
        0x00CEEBFC => Some(read_word(system, object + 0x58)),
        0x00CEE1E8 => Some(read_word(system, object + 0x80)),
        0x00CEC2E0 => Some(object + 0x1B74),
        _ => None,
    }.filter(|&list| list != 0)
}

fn list_row(system: &mut System, list: u32, y: f32) -> Option<u32> {
    let top = f32::from_bits(read_word(system, list + 4));
    let height = f32::from_bits(read_word(system, list + 0xFC)) * 10.0;
    let offset = f32::from_bits(read_word(system, list + 0x11C)) * 10.0;
    if !height.is_finite() || height <= 0.0 { return None; }
    let visible = ((y - top + offset) / height).floor();
    let row = read_word(system, list + 0xEC).checked_add(visible as u32)?;
    (visible >= 0.0 && row < read_word(system, list + 0xD0)).then_some(row)
}

/// A weapon category tile, 0 (All) to 9, or 10 (Back), the game lets the
/// cursor reach: a category's weapon counts are in the save at +0x6474.
fn category_unlocked(system: &mut System, category: u32) -> bool {
    if !(1..10).contains(&category) { return true; }
    let singleton = read_fixed(system, 0x001FC76C);
    let save = read_word(system, singleton);
    let counts = save + 0x6474 + (category - 1) * 0x30;
    save != 0 && (0..12).any(|item| read_word(system, counts + item * 4) != 0)
}

fn outline_armory(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    let vtable = read_code(system, object);
    if vtable == 0x00CEC2B8 {
        let outlined = read_word(system, object + 0x2E4) == found.hash;
        return Some(if outlined { vec![] } else { vec![(0x00334D3C, [object, found.name, 0])] });
    }
    let pointer = system.aim_mouse.as_ref()?.pointer?;
    if vtable == 0x00CEE1C0 {
        let actor = kept_of_kind(system, found.part, 0x00D7681C);
        let category = actor.checked_sub(3)?;
        if category > 10 || !category_unlocked(system, category) { return None; }
        let old = read_word(system, object + 0xDC);
        if old == category { return Some(vec![]); }
        system.memory.write_bytes(object + 0xE0, &old.to_le_bytes());
        system.memory.write_bytes(object + 0xDC, &category.to_le_bytes());
        return Some(vec![(0x001FA9EC, [object, 0, 0])]);
    }
    if let Some(list) = armory_list(system, object) {
        if !matches!(found.hash, GOODS_PANEL | POWER_LIST_HASH | 0x2352A1DA) { return None; }
        let mut calls = Vec::new();
        if vtable == 0x00CEEBFC {
            match read_word(system, object + 0x45AC) {
                1 => {},
                2 => calls.push((0x00235F98, [object, 0, 0])),
                _ => return None,
            }
        }
        if vtable == 0x00CEE1E8 {
            match read_word(system, object + 0x2794) {
                0 => {},
                6..=8 => calls.push((0x001FAE48, [object, 0, 1])),
                _ => return None,
            }
        }
        let row = list_row(system, list, pointer.1)?;
        let old = read_word(system, list + 0xE4);
        if vtable == 0x00CEC2E0 && read_word(system, object + 0x48) != found.part {
            system.memory.write_bytes(object + 0x4C, &found.part.to_le_bytes());
            calls.push((0x002FEA08, [object, 0, 0]));
        }
        if old != row {
            let first = read_word(system, list + 0xEC);
            system.memory.write_bytes(list + 0xE4, &row.to_le_bytes());
            system.memory.write_bytes(list + 0xDC, &row.saturating_sub(first).to_le_bytes());
            calls.push((REFRESH_LIST, [list, 0, 0]));
            if vtable == 0x00CEC2E0 {
                system.memory.write_bytes(object + 0x1C58, &row.to_le_bytes());
                calls.push((0x002FF834, [object, u32::MAX, 0]));
            }
        }
        return Some(calls);
    }
    if vtable == 0x00CEFCA8 && found.hash == GOODS_PANEL {
        let row = ((pointer.1 - 38.0) / 23.0).floor();
        if row < 0.0 || row >= read_word(system, object + 0x5C4) as f32 { return None; }
        let row = row as u32;
        let mut calls = Vec::new();
        if read_word(system, object + 0x5A8) != 3 {
            calls.push((0x002CC0AC, [object, 0, 0]));
        }
        if read_word(system, object + 0x5C0) != row {
            system.memory.write_bytes(object + 0x5C0, &row.to_le_bytes());
            calls.extend([(0x002CC3B0, [object, 0, 0]), (0x0027F2E4, [object, 0, 0]), (0x0027EED4, [object, 0, 0])]);
        }
        return Some(calls);
    }
    if vtable == 0x00CEE148 && matches!(found.hash, 0x6166CB9B | 0x6166CBAD) {
        if read_word(system, object + 0x2B20) != 0 { return None; }
        let count = read_word(system, object + 0x2B40);
        let horizontal = found.hash == 0x6166CB9B;
        let visible = if horizontal { ((pointer.0 - 84.0) / 32.0).floor() } else { ((pointer.1 - 60.0) / 22.0).floor() };
        if visible < 0.0 || visible >= 7.0 { return None; }
        let scroll = if horizontal { 0x2B28 } else { 0x2B30 };
        let selected = if horizontal { 0x2B38 } else { 0x2B3C };
        if read_word(system, object + scroll) + visible as u32 >= count { return None; }
        if read_word(system, object + selected) == visible as u32 { return Some(vec![]); }
        system.memory.write_bytes(object + selected, &(visible as u32).to_le_bytes());
        return Some(vec![(0x002C5588, [object, 0, 1]), (0x002C5398, [object, 0, 0])]);
    }
    None
}

/// the Idols Screen's vtable, its List (the generic list class) and that
/// class's one-Row scroll.
const IDOLS: u32 = 0x00CF93D8;
const IDOLS_LIST: u32 = 0x330;
const LIST_SCROLL: u32 = 0x0031AA88;
/// the Music Gallery's vtable and its keys' Cursor step, (object, Â±1).
const MUSIC_GALLERY: u32 = 0x00CF_B010;
const MUSIC_GALLERY_STEP: u32 = 0x002576C4;
/// the Offering's vtable and its key handler, (object, buttons, direction):
/// 0 rolls the outlined reel down a digit, 1 up, 2 and 3 move the outline.
const OFFERING: u32 = 0x00CF_8AC0;
/// the Records Screen's vtable and its List (the generic list class).
const RECORDS: u32 = 0x00CF_93B0;
const RECORDS_LIST: u32 = 0x34;
/// redraws the Records Rows from the List, as its update does after the
/// keys move it.
const RECORDS_REFRESH: u32 = 0x00297A58;
const OFFERING_KEYS: u32 = 0x00245624;

fn scroll_armory(system: &mut System, object: u32, steps: [i32; 2], scratch: u32) -> Vec<MenuCall> {
    let vtable = read_code(system, object);
    // the Music Gallery's keys move its Cursor a Row through its own step,
    // which scrolls the Track List to keep it shown (FINDINGS.md)
    // the Offering's keys roll the outlined reel a digit (0 down, 1 up)
    // through its key handler, given a buttons word with bit 0 set
    if vtable == OFFERING {
        system.memory.write_bytes(scratch + 0x30, &1u32.to_le_bytes());
        return (0..steps[1].unsigned_abs()).map(|_| (OFFERING_KEYS, [object, scratch + 0x30, u32::from(steps[1] < 0)])).collect();
    }
    // Records: its List is the generic list class, scrolled a Row a notch
    // as Idols' is
    if vtable == RECORDS {
        let mut calls: Vec<MenuCall> = (0..steps[1].unsigned_abs()).map(|_| (LIST_SCROLL, [object + RECORDS_LIST, u32::from(steps[1] > 0), 1])).collect();
        calls.push((RECORDS_REFRESH, [object, 0, 0]));
        return calls;
    }
    if vtable == MUSIC_GALLERY {
        return (0..steps[1].unsigned_abs()).map(|_| (MUSIC_GALLERY_STEP, [object, if steps[1] > 0 { 1 } else { u32::MAX }, 0])).collect();
    }
    if let Some(list) = armory_list(system, object) {
        if vtable == 0x00CEEBFC && read_word(system, object + 0x45AC) != 1 { return vec![]; }
        if vtable == 0x00CEE1E8 && read_word(system, object + 0x2794) != 0 { return vec![]; }
        let mut calls = Vec::new();
        if vtable == 0x00CEE1E8 {
            system.memory.write_bytes(scratch + 0x30, &1u32.to_le_bytes());
            calls.extend((0..steps[0].unsigned_abs()).map(|_| (if steps[0] > 0 { 0x001C7E64 } else { 0x001C706C }, [object, scratch + 0x30, 0])));
        }
        let scrolls = if vtable == 0x00CF_B010 {
            read_word(system, list + 0xC8) > read_word(system, list + 0xD0)
        } else {
            read_word(system, list + 0xD0) > read_word(system, list + 0xC8) + 1
        };
        if scrolls {
            calls.extend((0..steps[1].unsigned_abs()).map(|_| (0x0031AA88, [list, u32::from(steps[1] > 0), 0])));
        }
        return calls;
    }
    if vtable == 0x00CEE1C0 {
        let axis = if steps[0] != 0 { 0 } else { 1 };
        let literal = match (axis, steps[axis] > 0) {
            (0, false) => 0x0019CA54, (0, true) => 0x0019CA58,
            (_, false) => 0x0019CA5C, (_, true) => 0x0019CA60,
        };
        let table = read_fixed(system, literal);
        return (0..steps[axis].unsigned_abs()).flat_map(|_| [(0x001C66BC, [object, table, 0]), (0x001FA9EC, [object, 0, 0])]).collect();
    }
    if read_code(system, object) == 0x00CEE148 && read_word(system, object + 0x2B20) == 0 {
        let max = read_word(system, object + 0x2B40).saturating_sub(7);
        for (axis, offset) in [0x2B28, 0x2B30].into_iter().enumerate() {
            let value = (i64::from(read_word(system, object + offset)) + i64::from(steps[axis])).clamp(0, i64::from(max)) as u32;
            system.memory.write_bytes(object + offset, &value.to_le_bytes());
        }
        return vec![(0x002C5588, [object, 0, 1]), (0x002C5398, [object, 0, 0])];
    }
    // Idols: the List's keys move the Cursor a Row at a time through the
    // list class's scroll, with its third and fourth words 1 (FINDINGS.md).
    if vtable == IDOLS && system.aim_mouse.as_ref().is_some_and(|mouse| mouse.idols_list_shown()) {
        return (0..steps[1].unsigned_abs()).map(|_| (LIST_SCROLL, [object + IDOLS_LIST, u32::from(steps[1] > 0), 1])).collect();
    }
    if read_code(system, object) == 0x00CEFCA8 && read_word(system, object + 0x5A8) == 3 {
        return (0..steps[1].unsigned_abs()).map(|_| (0x002CC320, [object, u32::from(steps[1] < 0), 0])).collect();
    }
    vec![]
}

/// These input handlers consume their own A/B event records. Posting the
/// press there uses precisely the same action and validation as the keys.
fn activate_armory(system: &mut System, object: u32) {
    let Some(found) = system.aim_mouse.as_ref().and_then(|mouse| mouse.menu_part) else { return };
    let base = match read_code(system, object) {
        0x00CEC2B8 => 0x514,
        0x00CEFCA8 => 0x930,
        0x00CEEBFC => 0x47DC,
        0x00CEE148 => 0x2DEC,
        0x00CEC2E0 => 0x180,
        0x00CEE1E8 => 0x2A64,
        0x00CEE1C0 => 0x2E4,
        _ => return,
    };
    let event = object + base + if found.hash == CHAPTER_BACK { 0x24 } else { 0 };
    let mut flags = [0u8; 2];
    system.memory.read_bytes(event, &mut flags);
    system.memory.write_bytes(event, &(u16::from_le_bytes(flags) | 1).to_le_bytes());
}

/// Other's rows (Profile, Subtitles, SpotPass and Back): queued as
/// Options' are, outlined by its own copy, 0x00289244, but its keys go
/// through one function, 0x002D5430(object, &{hash, name}, direction),
/// which queues the part and, for SpotPass, marks the move as a key's
/// (+0xC8, +0xCC 2). left 0, SpotPass's switch takes it for a touch on it
/// and keeps the touches for itself (the touch object's +0x654), so none
/// finds Profile after. A is 0x002D50FC(object).
const OUTLINE_OTHER_PART: u32 = 0x002D5430;

fn outline_other(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    let outlined = read_word(system, object + BUTTONS_OUTLINED) == found.hash;
    Some(if outlined { Vec::new() } else { vec![(OUTLINE_OTHER_PART, [object, found.name, 0])] })
}

/// Controls' rows (Control Configuration, Reticle/Camera, More Controls
/// and Back): queued at +0x9C as Options' are, but flagged by +0x118 (1),
/// +0x108 -1 and +0x11D's bit 3 the direction, then 0x00318DD0(object,
/// &{hash, name}) sets the rows' animations for it. 0x002E1CF8, early in
/// the update, outlines it. A is 0x003186E8(object).
const CONTROLS_QUEUED: u32 = 0x118;
const CONTROLS_DIRECTION: u32 = 0x11D;
const CONTROLS_HELD: u32 = 0x108;
const CONTROLS_ROWS: u32 = 0x00318DD0;
/// the menus' global (*0x00D636B4) keeps the Controls Row last used, an
/// index 0..3 at +0x2B554; 3 is Try It!'s, which Controls' setup opens on
/// More Controls for and then puts back to 0.
const CONTROLS_MEMORY: u32 = 0x00D6_36B4;
const CONTROLS_REMEMBERED: u32 = 0x2B554;
const CONTROLS_TRY_IT: u32 = 3;

fn outline_controls(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    if read_word(system, object + BUTTONS_OUTLINED) == found.hash {
        return Some(Vec::new());
    }
    let mut direction = [0u8];
    system.memory.read_bytes(object + CONTROLS_DIRECTION, &mut direction);
    system.memory.write_bytes(object + CONTROLS_DIRECTION, &[direction[0] & !8]);
    system.memory.write_bytes(object + CONTROLS_QUEUED, &[1]);
    system.memory.write_bytes(object + CONTROLS_HELD, &u32::MAX.to_le_bytes());
    Some(vec![(QUEUE_PART, [object + QUEUED_PART, found.name, 0]), (CONTROLS_ROWS, [object, found.name, 0])])
}

/// Volume's rows (Music, SFX, Voice, To Music Gallery and Back): queued at
/// +0x9C as Options' are, by 0x002D5B40(object, &keys), which also zeroes
/// the held slider's +0xE4 and +0xE8 and, onto or off Back and the
/// gallery, plays their animations (not here). 0x002D562C outlines it;
/// A is 0x002D56CC(object), To Music Gallery opening it.
const VOLUME_HELD: u32 = 0xE4;

fn outline_volume(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    if read_word(system, object + BUTTONS_OUTLINED) == found.hash {
        return Some(Vec::new());
    }
    let mut queued = [0u8];
    system.memory.read_bytes(object + QUEUED, &mut queued);
    system.memory.write_bytes(object + QUEUED, &[queued[0] & !2 | 1]);
    system.memory.write_bytes(object + VOLUME_HELD, &[0; 8]);
    Some(vec![(QUEUE_PART, [object + QUEUED_PART, found.name, 0])])
}

/// Profile's (Player and Back): queued as Options' are but further on, the
/// hash at +0xA4, its name (a string) at +0xA8, +0xDC's bit 0 set (bit 1
/// a move back); 0x002952F4 outlines it. A is 0x002E2F4C(object).
const PROFILE_QUEUED_PART: u32 = 0xA4;
const PROFILE_QUEUED: u32 = 0xDC;

fn outline_profile(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    queue_hash_and_name(system, object, found, PROFILE_QUEUED_PART, PROFILE_QUEUED)
}

/// the Yes/No a choice asks (Profile's Player): queued as Profile's, the
/// hash at +0x9C, its name at +0xA0, +0xF0's bit 0; 0x00172A50, its
/// update, outlines it. A is 0x001C16D4(object).
const YES_NO_QUEUED_PART: u32 = 0x9C;
const YES_NO_QUEUED: u32 = 0xF0;

fn outline_yes_no(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    queue_hash_and_name(system, object, found, YES_NO_QUEUED_PART, YES_NO_QUEUED)
}

/// queues the part for the menu to outline, as its keys do: its hash at
/// part, then its name (a string), and bit 0 of the byte at flags (bit 1,
/// a move back, cleared).
fn queue_hash_and_name(system: &mut System, object: u32, found: Found, part: u32, flags: u32) -> Option<Vec<MenuCall>> {
    if read_word(system, object + BUTTONS_OUTLINED) == found.hash {
        return Some(Vec::new());
    }
    system.memory.write_bytes(object + part, &found.hash.to_le_bytes());
    let mut queued = [0u8];
    system.memory.read_bytes(object + flags, &mut queued);
    system.memory.write_bytes(object + flags, &[queued[0] & !2 | 1]);
    Some(vec![(COPY_NAME, [object + part + 4, found.name + 4, 0])])
}

/// the hub's choices in a box (SpotPass's No and Yes): the one picked an
/// index at +0x44, each button an element of one part named fnt_02 on,
/// for 0 on. its keys set it, then light it with 0x0028F8EC(object) and
/// 0x002DC68C(object); A, and a touch, use it with 0x00314DF8(object).
const DIALOG_PICKED: u32 = 0x44;
const LIGHT_DIALOG_PICKED: [u32; 2] = [0x0028F8EC, 0x002DC68C];

fn outline_dialog(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    let at = read_word(system, found.element);
    let mut name = [0u8; 7];
    system.memory.read_bytes(at, &mut name);
    let picked = match name {
        [b'f', b'n', b't', b'_', b'0', digit @ b'2'..=b'4', 0] => u32::from(digit - b'2'),
        _ => return None,
    };
    if read_word(system, object + DIALOG_PICKED) == picked {
        return Some(Vec::new());
    }
    system.memory.write_bytes(object + DIALOG_PICKED, &picked.to_le_bytes());
    Some(LIGHT_DIALOG_PICKED.iter().map(|&light| (light, [object, 0, 0])).collect())
}

/// what a part (its +0x30) keeps of a kind, as 0x00326D74(part, &kind)
/// +0x1C finds it: a sorted tree at +0x1A8 (its head) and +0x1AC (its
/// root), each node's left at +8, right at +0xC, ending at the head,
/// its kind at +0x14 and what it keeps at +0. 0 for none.
fn kept_of_kind(system: &mut System, part: u32, kind: u32) -> u32 {
    // a kind is the address of a static of the game's, keyed by the running build's
    let kind = region::game(system, kind);
    let head = part + 0x1A8;
    let (mut found, mut node) = (head, read_word(system, part + 0x1AC));
    for _ in 0..64 {
        if node == 0 || node == head {
            break;
        }
        if read_word(system, node + 0x14) < kind {
            node = read_word(system, node + 0xC);
        } else {
            found = node;
            node = read_word(system, node + 8);
        }
    }
    if found == head || kind < read_word(system, found + 0x14) {
        return 0;
    }
    let kept = read_word(system, found);
    if kept == 0 || kept == read_word(system, head) { 0 } else { read_word(system, kept + 0x1C) }
}

/// Subtitles' choices (Upper, Lower, Off): the outlined one an index,
/// +0x60's byte, into its parts, each a hash at +0x18 of 0x2C bytes from
/// what its +0x30 keeps of kind 0x00D70E54. its keys outline one with
/// 0x002E5608(object, &{hash, name}, direction); A is 0x002E5448(object).
const SUBTITLES_OUTLINED: u32 = 0x60;
const SUBTITLES_KIND: u32 = 0x00D7_0E54;
const SUBTITLES_PARTS: u32 = 0x18;
const SUBTITLES_PART_SIZE: u32 = 0x2C;
const OUTLINE_SUBTITLES_PART: u32 = 0x002E5608;

fn outline_subtitles(system: &mut System, object: u32, found: Found) -> Option<Vec<MenuCall>> {
    let owner = read_word(system, object + BUTTONS_SOUND_OWNER);
    let parts = kept_of_kind(system, owner, SUBTITLES_KIND);
    if parts != 0 {
        let mut index = [0u8];
        system.memory.read_bytes(object + SUBTITLES_OUTLINED, &mut index);
        if read_word(system, parts + SUBTITLES_PARTS + u32::from(index[0]) * SUBTITLES_PART_SIZE) == found.hash {
            return Some(Vec::new());
        }
    }
    Some(vec![(OUTLINE_SUBTITLES_PART, [object, found.name, 0])])
}

/// a scene's top screen drawing (0x0072A034, vtable 0x00CEF1A0), the
/// drawing in r4, its scene at +0x40 and its viewport at +0x44, x, y,
/// width and height in pixels: about to set the viewport and the top
/// camera (0x00727804), which go on to the top's 2D too, then draw the
/// scene's 3D (0x00727C24) when its layers 0xB to 0xD have models in them,
/// and just after that.
const TOP_SCENE_3D: u32 = 0x0072A07C;
const TOP_SCENE_DRAWN: u32 = 0x0072A09C;
const TOP_LAYER: u32 = 0xB;

/// in the top's 3D (0x00727C24), which goes through the layers from 0xB
/// drawing each one's models, then its text (0x00718120, the layer in r1,
/// r0 the text's manager): the call for the text, and just after it. the
/// Fiend's Cauldron's hint is layer 0xB's.
const TOP_TEXT: u32 = 0x00727F10;
const TOP_TEXT_DRAWN: u32 = 0x00727F14;

/// in the top's 3D (0x00727C24), each layer drawn for the left eye: where it
/// turns to the right eye (target 2) to draw the layer again, and where it
/// turns back to the left. the right eye is never shown (its draws are
/// dropped as RIGHT_EYE), so in Single View the game skips building it:
/// each menu replay built every layer twice. the other Right Eye Passes are
/// in single_view.
const RIGHT_EYE_LAYER: u32 = 0x00727E88;
const LEFT_EYE_AGAIN: u32 = 0x00727ED0;

/// in the text's drawing (the loop at 0x00A35750), each line's camera call,
/// 0x0090A5B4 with the projection in r1: the Fiend's Cauldron's hint gets
/// its Hint placement in that projection.
const HINT_CAMERA: [u32; 2] = [0x00A35AF4, 0x00A35BBC];
/// the camera call itself, hooked instead of the loop so the loop, which
/// draws every menu's text, stays compiled: its entry (a HINT_CAMERA return
/// address in lr), and where 0x0090A56C has copied the projection.
const CAMERA_CALL: u32 = 0x0090A5B4;
const CAMERA_CALL_COPIED: u32 = 0x0090A5C8;

/// a scene's bottom screen drawing, 0x007C8ECC(drawing), and its vtable.
/// with the scene at +0x40 and the viewport at +0x44 as for the top's, it
/// sets the viewport, the camera +0x54 says (1, the bottom's), and when
/// +0x5D is set draws four of the scene's layers, BOTTOM_LAYERS, then the
/// bottom screen's 2D. everything on the Fiend's Cauldron's bottom screen
/// is in those layers, as models, so it can be drawn on the top screen
/// too, wherever the viewport puts it.
const BOTTOM_SCENE_DRAW: u32 = 0x007C8ECC;
const BOTTOM_SCENE: u32 = 0x00CF6D6C;
/// where it is done with the layers, about to draw the 2D, and where it
/// returns from, past that.
const BOTTOM_SCENE_3D_DRAWN: u32 = 0x007C91C4;
const BOTTOM_SCENE_RETURN: u32 = 0x007C9220;

/// a scene's layers, 0x28 bytes each from the pointer at scene+0xEC, each
/// with its models' list at +4: a pointer to them at +0x18, past them at
/// +0x1C. a model's +8 is its CGFX model (CMDL), named by the offset at
/// +0xC from there.
const SCENE_LAYERS: u32 = 0xEC;
const LAYER_SIZE: u32 = 0x28;
const BOTTOM_LAYERS: std::ops::Range<u32> = 0xF..0x13;

/// the Fiend's Cauldron's bottom screen background, the ring, drawn in a
/// place of its own before the top's 3D, so everything else covers it.
const CAULDRON_RING: &str = "MenBetHeartBt0010";

/// the pot's task's value on the bar, the intensity, a float.
const CAULDRON_VALUE: u32 = 0x6C;

/// the top screen's shown eye's colour buffer, which the game clears each
/// frame with a fill (RGBA8, 4 bytes a pixel).
const CAULDRON_TOP_COLOUR: u32 = 0x1808_0000;
/// the intensity from which the Cauldron's backdrop is red, the one a
/// chapter costs nothing at, and how many refreshes (at 60 a second) its
/// fade from blue to red, or back, takes.
const CAULDRON_RED: f32 = 2.0;
const CAULDRON_FADE: f32 = 18.0;
/// the backdrop's cool blue and red, R, G, B.
const CAULDRON_BLUE_RGB: [f32; 3] = [16.0, 30.0, 64.0];
const CAULDRON_RED_RGB: [f32; 3] = [64.0, 10.0, 12.0];

/// the fill value of the backdrop mix of the way from blue to red, packed
/// as the GPU's RGBA8 fills are, red in the top byte, opaque.
fn cauldron_backdrop_colour(mix: f32) -> u32 {
    let channel = |i: usize| (CAULDRON_BLUE_RGB[i] + (CAULDRON_RED_RGB[i] - CAULDRON_BLUE_RGB[i]) * mix).round() as u32;
    channel(0) << 24 | channel(1) << 16 | channel(2) << 8 | 0xFF
}

/// its models drawn in places of their own: the bar's, the bar with the
/// dial on it, the "Try This?" tag and the crown marking the intensity
/// tried last, Back's and Move Out's. the rest, the pot, the pan and the
/// hearts bet, go in a fourth.
const CAULDRON_PARTS: [&[&str]; 3] = [&["MenBetHeartBt0002", "MenBetHeartBt0005", "MenBetHeartBt0006"], &["MenBetHeartBt9999"], &["MenBetHeartBt0000"]];
/// the groups past CAULDRON_PARTS: the rest, then the ring.
const CAULDRON_REST: usize = CAULDRON_PARTS.len();
const CAULDRON_RING_GROUP: usize = CAULDRON_PARTS.len() + 1;

/// the bar's model and its mesh nodes that are the dial: the dial and its
/// stem (`ber`), its lit outline, and the "Not enough hearts" tag's banner,
/// shown while the intensity costs more hearts than there are (its text
/// is drawn by the bottom pass's own text, after the layers). the rest,
/// the bar and its numbers, is the bar's.
const CAULDRON_DIAL: (&str, [&str; 3]) = ("MenBetHeartBt0002", ["ber", "cursor", "noheart"]);

/// the pan's model, in the rest, and its node the native screen never shows:
/// a white box with the dial's skull off the bottom screen's right edge.
const CAULDRON_PAN: (&str, &str) = ("MenBetHeartBt0004", "HNKD");

/// which group a model of the Cauldron's bottom screen is drawn with.
fn cauldron_group(name: &str) -> usize {
    if name == CAULDRON_RING {
        return CAULDRON_RING_GROUP;
    }
    CAULDRON_PARTS.iter().position(|part| part.contains(&name)).unwrap_or(CAULDRON_REST)
}

/// the top screen's picture, a model, and its background, two of its mesh
/// nodes: the dark frame around the board and the hearts' box, with a
/// hole where the board shows, and the shading over it. the board is one
/// of a strip of them, the one for each intensity, which the frame hides
/// the rest of.
const TOP_PICTURE: &str = "MenBetheartUp0000";
/// the top picture's three visual layers: parchment paper, shading/border,
/// and the intensity mural (ghosts, chests and angels). `polySurface45` and
/// `polySurface51` are the hidden outer dark frame/shading.
const TOP_PICTURE_PAPER: &str = "polySurface50";
const TOP_PICTURE_SHADING: &str = "polySurface49";
const TOP_PICTURE_ART: &str = "polySurface44";
/// and its intensity's panel, the name and the number, another node,
/// drawn in a place of its own.
const TOP_PANEL: &str = "polySurface47";
/// the top screen's fade to black when Move Out is pressed: a model in a
/// layer of its own, after the picture's, its one node a quad over the
/// whole screen. drawn with the rest of the top's 3D it would take the
/// picture's smaller viewport and cropped camera, a dark box offset from
/// the picture, and the bottom's parts drawn after would stay unfaded; it
/// is drawn last instead, over everything, through the whole screen.
const TOP_FADE: (&str, &str) = ("MenBetheartUp0003", "fade");
const TOP_FADE_LAYER: u32 = 0xC;
/// the steps of top_screen_cauldron that draw the fade, its setup then its
/// 3D, past the bottom's parts.
const CAULDRON_FADE_SETUP: usize = 8;
const CAULDRON_FADE_DRAW: usize = 9;
/// the top's hearts box, the hearts there are with the number under them:
/// models of the picture's layer of their own, drawn in the Hearts
/// placement and left out of the picture, where the pot and the panel
/// cover it. and the steps of top_screen_cauldron that draw it.
const TOP_HEARTS: [&str; 3] = ["MenBetheartUp0001", "MenBetheartUp0002", "MenBetheartUp0004"];
const TOP_HEARTS_NODES: [&str; 1] = ["NN_U0000"];
const CAULDRON_HEARTS_SETUP: usize = 10;
const CAULDRON_HEARTS_DRAW: usize = 11;
const CAULDRON_SHADING_SETUP: usize = 12;
const CAULDRON_SHADING_DRAW: usize = 13;
const CAULDRON_PICTURE_SETUP: usize = 14;
const CAULDRON_PICTURE_DRAW: usize = 15;

/// the top's scene drawing's own parts, called again for the panel: the
/// viewport and the camera, then the 3D, the drawing in r0 and the scene
/// in r1.
const TOP_SCENE_SETUP: u32 = 0x00727804;
const TOP_SCENE_3D_DRAW: u32 = 0x00727C24;

/// a model's mesh nodes' visibility as drawn, 8 bytes each from the
/// pointer at +0x17C, whether it shows at +4. its CGFX model's dictionary
/// of them, at +0xD0 from there, has them in the same order.
const MODEL_NODES: u32 = 0x17C;
/// The vtable of a particle model, a scene model with no mesh nodes that
/// draws whatever its node or +0x1F6 flags say.
pub(super) const PARTICLE_MODEL: u32 = 0x00D14A8C;

/// a scene's cameras, pointers from +0xC8, by screen. a camera's
/// projection is kept at +0x6C while bit 2 of +8 is set, turned for the
/// screen, see cropped_projection.
const SCENE_CAMERAS: u32 = 0xC8;

/// sets the GPU's viewport, 0x0012BC68(vsync manager, x, y, width, height
/// on the stack), and where the manager is kept.
const SET_VIEWPORT: u32 = 0x0012BC68;
const VSYNC_MANAGER: u32 = 0x00D63824;

/// where 0x006D269C goes on after 0x00B12218 summed the aim delta, which it
/// left at sp+8 as reticle pixels a second, with the aim object in r4 and
/// the time the step covers in s16.
const AFTER_AIM_DELTA: u32 = 0x006D26C4;

/// Before the camera can override +0xD5: r0 is zero for the local
/// controller, r4 is its aim object. Vehicles disable the ordinary camera
/// without making their controller remote.
const AIM_OWNERSHIP: u32 = 0x006D2E18;

/// where 0x006D2D8C calls 0x006D2ABC, with the box the reticle moves in
/// before the camera turns loaded in s0 to s3 (right, left, bottom, top
/// edges), the aim object in r4. on the ground the camera turns by how far
/// the reticle goes past the box.
const BEFORE_CAMERA_TURN: u32 = 0x006D2ED4;

/// in the ground camera's pitch update (0x007462A4), its limits worked out
/// and not yet used: s18 how far down it may look, s19 how far up (less
/// than 0), in radians from level, 15 and 12 degrees as the game has them,
/// capped at 80; r6 the aim object. the camera turns up or down, and stops
/// at them, the rest of the way the reticle went.
const PITCH_LIMITS: u32 = 0x0074651C;

/// how much further the camera may look up and down while the mouse aims
/// on the ground: the reticle stays in the middle there, so the camera
/// takes the reach the reticle's box gave it, its 50 of 120 pixels above
/// and below the middle of a 45 degree view, atan(50/120 tan 22.5),
/// measured 9.8 either way.
const CAPTURED_PITCH_REACH: f32 = 10.0 * std::f32::consts::PI / 180.0;

/// in the game camera's distance update (0x007EF350, called only from the
/// camera update 0x00703B68), the distance from the target worked out
/// afresh this frame and not yet stored: s0, about to go to the camera's
/// matrix object (r4) at +0x30, from which the eye is placed here and
/// whenever the yaw or pitch turns (0x006063E8). r10 is still the caller's
/// aim object, +0x81 set on the ground. 34 on the ground as the game has it.
const CAMERA_DISTANCE: u32 = 0x007EF464;

/// after the ground camera's collision has drawn the eye in (0x0060634C,
/// called from 0x00772490), the game keeps how far in as a zoom for the
/// next frame: s1 = the distance it stored at matrix (r4) +0x30, divided by
/// s2, the distance 0x007EF350 worked out before its zoom ([r6+0x28]).
/// the zoom multiplies the distance the next frame, before CAMERA_DISTANCE.
const CAMERA_ZOOM_RATIO: u32 = 0x007724B4;

/// the aim objects' vtables: stub input, and the players' (0x0076E854,
/// 0x0076EBF0), the last Pit's on the ground.
const AIM_VTABLES: [u32; 3] = [0x00CEDA50, 0x00CF1B40, 0x00CF1B94];

/// the 2D sprite batch's flush, entered with the batch in r0: it draws the
/// quads added since the last one, which end at [batch+0x38], count
/// [batch+0x3C] - [batch+0x40], 0x60 bytes each, four corners of 0x18 bytes
/// with x and y first, in pixels of the screen drawn to.
const SPRITE_FLUSH: u32 = 0x0092F408;

/// a camera's projection, 0x003901C4(camera), built from the lens at
/// camera+4 the first time and kept at camera+0x6C while bit 2 of camera+8
/// stays set. the 3D, the culling and the aim's ray all take it.
const PROJECTION: u32 = 0x003901C4;

/// the lenses that make a perspective one, their vtable, with the aspect,
/// width over height, at lens+0x14 (5:3 in battle), the vertical field
/// of view at +0x10 (45 degrees).
const PERSPECTIVE_LENS: u32 = 0x00D20080;
const LENS_FOVY: u32 = 0x10;
const LENS_ASPECT: u32 = 0x14;
/// the aspect the game gives the top screen's perspective lenses, 400:240.
/// none of its own is wider, so a wider one in a state saved before
/// save_state put the game's aspects back was widened already.
const TOP_ASPECT: f32 = 5.0 / 3.0;
/// how many frames after a state loads a lens not seen yet that is wider
/// than TOP_ASPECT is taken as one such a state left widened.
const LENS_REPAIR_FRAMES: u64 = 30;

/// a 2D context starting a pass, 0x0092E4F8(context, screen): 0 the top
/// screen, 1 the bottom one. the context is the sprite batch the pass's
/// flushes get.
const PASS_BEGIN: u32 = 0x0092E4F8;

/// In the top screen's battle UI pass, after every HUD branch, including
/// boss reveals without a score. The narration is drawn here too.
const TOP_UI_AFTER_HUD: u32 = 0x0060D66C;

/// a bottom screen call the top screen makes too, in the same frame's top
/// pass of the 2D context it draws through, with what the last bottom pass
/// gave it.
#[derive(Clone, Copy, Debug)]
struct ToTop {
    /// the call's bl in the bottom pass.
    site: u32,
    /// where in the top pass it is made again, just after a call there.
    place: u32,
    /// r1 points at a 4x4 projection and r2 at a 3x4 view the call takes,
    /// which are on the bottom pass's stack, so they are kept, the
    /// projection made the top screen's.
    projection: bool,
}

/// the pause menu and the dialogs over it, Retreat's for one, in the
/// middle of the top screen.
const PAUSE_MENU: [ToTop; 9] = [
    // the bottom battle UI pass, 0x0060D93C, calling 0x00A01A1C while
    // paused: the dimming, Resume and Retreat, Options, the loot and Remove
    // Display, with the pause screen in r0, the 2D context in r1 and in r2
    // whether to show it. made again after the top pass, 0x0060D3EC, drew
    // the pause screen's label, which it does only while paused
    ToTop { site: 0x0060DBB4, place: 0x0060D68C, projection: false },
    // the dialogs' bottom pass, 0x00722A50, calling 0x00721C64, the
    // dimming and the box, with the dialogs' 2D context in r0 and how far
    // they are shown in s0, then 0x00721484, the buttons. made again after
    // their top pass, 0x007255AC, drew the corner icon it draws every frame
    ToTop { site: 0x00722AF4, place: 0x00725828, projection: false },
    ToTop { site: 0x00722B0C, place: 0x00725828, projection: false },
    // and once their 2D is done, the text, drawn through the 3D renderer
    // (r0) with a projection for the bottom screen: the lights (0x00909D54),
    // the camera (0x0090A5B4), the start (0x0090FFA0), the message and the
    // buttons' text (0x00909ACC, the text in r0), the end (0x0090A6A4).
    // made again once the top pass's 2D is done and it went back to the
    // shown (left) eye's buffer; the right eye's is never shown
    ToTop { site: 0x00722BA4, place: DIALOG_TEXT, projection: false },
    ToTop { site: 0x00722C30, place: DIALOG_TEXT, projection: true },
    ToTop { site: 0x00722C3C, place: DIALOG_TEXT, projection: false },
    ToTop { site: 0x00722D14, place: DIALOG_TEXT, projection: false },
    ToTop { site: 0x00722DAC, place: DIALOG_TEXT, projection: false },
    ToTop { site: 0x00722DB8, place: DIALOG_TEXT, projection: false },
];

/// where the dialogs' words are made again in the top pass.
const DIALOG_TEXT: u32 = 0x007258C0;

/// the Midstage Loading, between an air and a land battle, is the dialogs'
/// 2D context with bit 26 of +0x270 set. Their top pass, 0x007255AC, keeps
/// that bit in r7 and tests it here, just before the tip bar's rectangle
/// (0x0092EDA8, s0..s3 x, y, width, height) and its flush, which returns to
/// TIP_BAR_FLUSHED; the Loading orb, 0x00724AE0, follows, its flush
/// returning to LOADING_ORB_FLUSHED as the battery's does every frame.
const LOADING_PASS: u32 = 0x00725784;
const TIP_BAR_FLUSHED: u32 = 0x00725818;
const LOADING_ORB_FLUSHED: u32 = 0x00725828;
/// and with r7 set, the tip: its words drawn through the 3D renderer (r0)
/// with the top screen's projection (r1, on the stack, built afresh each
/// pass) and a view (r2), here the camera call. The text, 0x00909ACC(r5 +
/// 0x19C), follows for each eye.
const TIP_CAMERA: u32 = 0x00725970;

/// how far right the pause menu goes on the top screen, its 320 pixels in
/// the middle of the top's 400, and so how far left a touch there goes.
const PAUSE_MENU_OFFSET: f32 = 40.0;

/// where the pause screen's sprite flushes come back to for Resume and
/// Retreat, their buttons, icons and words, one quad each a flush, which go
/// to the top screen's left and right edges.
const PAUSE_BUTTONS: [u32; 4] = [0x00A0D788, 0x00A0D88C, 0x00A0D9F8, 0x00A0DB00];

/// the rows Resume and Retreat are in, Resume from the left edge to 148,
/// Retreat from 172 to the right edge, bottom screen pixels.
const PAUSE_BUTTON_ROWS: std::ops::Range<f32> = 55.0..111.0;
const RESUME_RIGHT: f32 = 148.0;
const RETREAT_LEFT: f32 = 172.0;

/// where the first page's dimming and band are flushed from, and an
/// Options page's dimming.
const PAUSE_FIRST_PAGE: u32 = 0x00A0D22C;
const PAUSE_OPTIONS_DIMMING: u32 = 0x00A01FC8;
/// a row of buttons' frame, icon, words and end caps (the Options button on
/// the first page, the Options page's rows), its Back arrow and the loot.
const PAUSE_ROW: [u32; 4] = [0x00A04710, 0x00A04B34, 0x00A04D14, 0x00A04F00];
const PAUSE_BACK: u32 = 0x00A05C70;
const PAUSE_LOOT: [u32; 3] = [0x00A0E290, 0x00A0E338, 0x00A01A4C];
/// the top screen's own pause parts, by where their flushes return to: the
/// Hint's bar and its words (Options pages), and the Paused label, flushed
/// straight from the top battle pass.
const PAUSE_HINT_BAR: u32 = 0x00A0CA34;
const PAUSE_HINT: u32 = 0x00A0CC04;
const PAUSED_LABEL: u32 = 0x0060D68C;

/// and for Remove Display, in the bottom right corner from 193 and 204 on,
/// which goes to the top screen's.
const REMOVE_DISPLAY: [u32; 2] = [0x00A0D524, 0x00A0D5DC];
const REMOVE_DISPLAY_CORNER: [f32; 2] = [193.0, 204.0];

/// draws a message's line, shadow then text, from where the message says,
/// x at +0x14, y at +0x18, its size at +0x1C, +0x20: r0 the message, r1 the
/// 2D context.
const DRAW_MESSAGE_LINE: u32 = 0x009E9A14;

/// the same line placed on the top screen (+38, +183), large, where the
/// game draws it for its Upper option, over the pause menu's layers too:
/// r0 the message, r1 the 2D context.
const DRAW_MESSAGE_LINE_TOP: u32 = 0x009E9B94;

/// the top HUD's score, flushed from the 2D context the narration's message
/// is part of.
const SCORE_FLUSH_CALLER: u32 = 0x009F2F90;

/// the narration's message in the 2D context, shown when its first byte
/// and its line at +4 are set.
const NARRATION: u32 = 0x3124;

/// draws the speakers' portraits, up to four 256-pixel squares placed for
/// the bottom screen: r0 the portraits, r1 the 2D context.
const DRAW_PORTRAITS: u32 = 0x009E2BB4;

/// where in the 2D context the bottom screen's portraits are kept, a pointer.
const PORTRAITS: u32 = 0xC3C;

/// how far the bottom screen's UI has faded out, 0 when fully shown: the
/// bottom pass hands it on (0x0060DA48), and the portraits are drawn at one
/// less it, and not at all once it is 1 (0x00A182C4).
const BOTTOM_FADE: u32 = 0x2454;

/// a bottom screen element drawn on the top screen too: the call the bottom
/// pass makes to draw it, which the top pass makes again with what the
/// bottom pass gave it, and where its sprites go.
struct Mirrored {
    /// the call's bl, in the bottom screen's background drawing (0x00A17F70),
    /// with the bottom UI in r0, the 2D context in r1 and floats in s0..s2.
    site: u32,
    /// the bottom screen's corner the element is drawn by.
    from: [f32; 2],
    /// the top screen's corner it goes by, and how far down from it in HUD
    /// pixels, the height of what is above it there.
    to: [f32; 2],
    below: f32,
    /// its size against the rest of the HUD.
    size: f32,
    /// two rows swapped, bottom screen pixels: quads centred above the first
    /// go down by the second, the rest up by the third.
    swap_rows: Option<[f32; 3]>,
    /// where its sprite flushes come back to that draw something left off
    /// the top screen.
    hidden: &'static [u32],
    /// the sprites of the call's last flush, which comes back where the call
    /// does, placed on their own.
    last: Option<Apart>,
}

/// where a mirrored element's last flush goes instead, as for Mirrored.
struct Apart {
    from: [f32; 2],
    to: [f32; 2],
    below: f32,
    size: f32,
}

/// the chapter title and hearts, under the score, their rows as on the
/// bottom screen: the intensity and the chapter's hearts, then the hearts
/// held;
/// the item box and power icon, under the health bar; what was just picked
/// up ("You got treasure!", 0x009EA06C with the bottom UI's +0xDC) at the
/// top's middle, and the item held, which the same call draws in the bottom
/// right corner, bigger under the power icon, without the tab behind it
/// (0x009EAC80). the chapter title is left off.
const BOTTOM_BATTLE_UI: u32 = 0x00A17F70;
const CHAPTER_STRIP: usize = 0;
const POWERS_LIST: usize = 1;
const SPECIAL_ORB: usize = 2;
const ILLUSTRATION: usize = 3;
const BOSS_CARD: usize = 4;
const BOSS_EFFECT: usize = 5;
const BOSS_STATUS: usize = 6;
const PICKUP: usize = 7;
/// the controls video's "QUIT (START)": while bit 0x20 of the bottom UI's
/// first word is set (the whole How to Play stage), 0x00A18440 is reached
/// with the bottom UI in r4 and the 2D context in r6, and the game draws it
/// by 0x00A150F4 only while its fade, +0x1160, is above 0: about five
/// seconds, and a touch while it is faded only brings it back. The fade is
/// held at 1 so it stays, on both screens, and the first touch of it quits;
/// on the top screen it is drawn in the top right corner, where a click is
/// a touch of it.
const QUIT: usize = 8;
const QUIT_SITE: u32 = 0x00A18440;
const DRAW_QUIT: u32 = 0x00A150F4;
const QUIT_FADE: u32 = 0x1160;
/// what the bottom screen's Quit covers, and the point a click touches.
const QUIT_BOX: UiBox = UiBox { min: [96.0, 201.0], max: [224.0, 240.0] };
const QUIT_TOUCH: (f32, f32) = (160.0, 222.0);

const MIRRORED: [Mirrored; 9] = [
    Mirrored { site: 0x00A181CC, from: [320.0, 0.0], to: [400.0, 0.0], below: 40.0, size: 1.0, swap_rows: None, hidden: &[0x00A192E4], last: None },
    Mirrored { site: 0x00A18400, from: [0.0, 194.0], to: [0.0, 0.0], below: 36.0, size: 0.75, swap_rows: None, hidden: &[], last: None },
    Mirrored { site: 0x00A18430, from: [0.0, 194.0], to: [0.0, 0.0], below: 36.0, size: 0.75, swap_rows: None, hidden: &[], last: None },
    // The illustration call also draws the bottom screen's black bands.
    // Only its image flush (0x00A0F9E8) belongs on top.
    Mirrored { site: 0x00A18244, from: [0.0; 2], to: [0.0; 2], below: 0.0, size: 1.0, swap_rows: None, hidden: &[], last: None },
    Mirrored { site: 0x00A18204, from: [0.0; 2], to: [0.0; 2], below: 0.0, size: 1.0, swap_rows: None, hidden: &[], last: None },
    Mirrored { site: 0x00A18224, from: [0.0; 2], to: [0.0; 2], below: 0.0, size: 1.0, swap_rows: None, hidden: &[], last: None },
    Mirrored { site: 0x00A18130, from: [0.0; 2], to: [0.0; 2], below: 0.0, size: 1.0, swap_rows: None, hidden: &[], last: None },
    Mirrored { site: 0x00A18368, from: [162.0, 118.0], to: [200.0, 0.0], below: 8.0, size: 0.75, swap_rows: None, hidden: &[0x009EAC80],
        last: Some(Apart { from: [289.0, 209.0], to: [4.0, 0.0], below: 76.0, size: 1.5 }) },
    Mirrored { site: QUIT_SITE, from: [224.0, 201.0], to: [400.0, 0.0], below: 4.0, size: 0.75, swap_rows: None, hidden: &[], last: None },
];

/// A rectangle in native UI pixels, before the widescreen correction.
#[derive(Clone, Copy, Debug)]
struct UiBox {
    min: [f32; 2],
    max: [f32; 2],
}

impl UiBox {
    fn valid(self) -> bool {
        (0..2).all(|axis| self.min[axis].is_finite() && self.max[axis].is_finite() && self.max[axis] > self.min[axis])
    }
}

#[derive(Clone, Copy)]
struct MirroredCall {
    call: Recorded,
    pass: u64,
    bounds: Option<UiBox>,
    material: [u32; 4],
}

impl MirroredCall {
    fn for_pass(self, pass: u64) -> bool {
        // Count UI passes, not vblanks: heavy scenes can take several
        // refreshes to render. A missing bottom pass expires on the next
        // top pass, independently of the game's frame rate.
        self.pass.checked_add(1) == Some(pass)
    }
}

/// what a mirrored element's call was given in the bottom pass, made again
/// in the next frame's top pass.
#[derive(Clone, Copy)]
struct Recorded {
    target: u32,
    regs: [u32; 4],
    floats: [u32; 8],
    /// the projection and the view a call takes, see ToTop::projection.
    matrices: Option<[u32; 28]>,
}

/// what the game's code is drawing on the top screen for us.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drawing {
    Portraits,
    Mirrored(usize),
    Narration,
    PauseMenu(usize),
    /// the Fiend's Cauldron's top picture's panel, its setup then its 3D,
    /// then the bottom screen, its bar, the bar's dial, Back, then the rest.
    Cauldron(usize),
    /// the Fiend's Cauldron's ring, drawn before the top's 3D.
    CauldronRing,
    /// A scripted menu part, its camera setup and drawing.
    MenuTop(usize),
    BottomControls(usize),
    MenuClip(u32),
    /// the Fiend's Cauldron's cursor, lit where the mouse went as an arrow
    /// key would: set, then moved.
    CauldronCursor(usize),
    /// the viewport, set for what is drawn from the place on.
    Viewport(u32),
    /// a menu of MENU_SCREENS, the second, outlining what is under the
    /// mouse by its own code before its update: what is there found, its
    /// part's descriptor, then each of the menu's calls.
    Menu(usize, usize),
}

impl Drawing {
    /// where in the top pass it is drawn, and comes back to.
    fn place(self) -> u32 {
        match self {
            Drawing::PauseMenu(index) => ScreenTransform::pause_call(index).place,
            Drawing::Cauldron(_) => TOP_SCENE_DRAWN,
            Drawing::CauldronRing => TOP_SCENE_3D,
            Drawing::MenuTop(_) => menu_top::FINISHED,
            Drawing::BottomControls(_) => BOTTOM_SCENE_3D_DRAWN,
            Drawing::CauldronCursor(_) => CAULDRON_CURSOR_KEYS_DONE,
            Drawing::Viewport(place) | Drawing::MenuClip(place) => place,
            Drawing::Menu(_, screen) => ScreenTransform::scripted(screen).update().expect("a Scripted Menu has an update"),
            _ => TOP_UI_AFTER_HUD,
        }
    }
}

/// what the CPU held where the call was made in the game's place, put back
/// when the call returns there, and the memory changed for the call, where
/// and what it held, put back too.
struct Saved {
    regs: [u32; 16],
    cpsr: zakuro_cpu::psr::Psr,
    vfp: [u32; 32],
    drawing: Drawing,
    moved: Vec<(u32, Vec<u8>)>,
}

/// where placing the reticle, 0x007C4854, hands each of its two parts the
/// size and place to draw it at: r1 points at them, the size first, r4
/// counts the parts. the size it keeps (reticle+0x5C) goes on into what the
/// reticle takes in, so only this copy is made smaller.
const RETICLE_DRAW: u32 = 0x007C4DC0;

/// the battle UI's handling of what its touches asked for, the UI object
/// in r0 and r1 0 while a battle is played. its power panel's command word
/// asks it to use a power: bit 0, the power's place in the panel's list
/// from bit 17, its id from bit 23, the box touched from bit 15. it uses
/// it through 0x003636F8, which checks the player can and has uses left,
/// and clears the word after.
const UI_COMMANDS: u32 = 0x00A30D00;

/// the power panel in the 2D context at the UI object's +0x140, the strip
/// of three power boxes in the bottom screen's lower left corner, the
/// current power in the middle one. what 0x00A129F0, its touch handling,
/// and 0x00A17A10, its update, look at before they ask for a power.
const POWER_PANEL: u32 = 0xB64;
/// bit 0x800000 of its first word: no power can be used now.
const POWERS_LOCKED: u32 = 0x0080_0000;
/// bits of its second word that keep a touch from asking for one.
const POWER_PANEL_BUSY: u32 = 0x2800_0000;
const POWER_COMMAND: u32 = 8;
/// the current power's place in the list, the list's length, the list,
/// each a byte naming one of the panel's entries of 8 bytes: uses left at
/// +0x11C, id at +0x11E, 1 at +0x121 while it can't be used.
const CURRENT_POWER: u32 = 0x118;
const POWER_COUNT: u32 = 0x184;
const POWER_LIST: u32 = 0x188;
/// what of the command word 0x00A17A10 keeps when it writes one.
const POWER_COMMAND_KEPT: u32 = 0x007E_7FEE;
/// the Air Battle's special attack orbs, a float count at +0x1B4, the
/// lower left of the panel. 0x00A171B4 finds no orb while the panel is off
/// (first word 0x100000) or its second word has 0x06000000; a touch of the
/// first orb writes 2 into the command word, the next ones 2 | n << 15.
const SPECIAL_ORBS: u32 = 0x1B4;
const PANEL_OFF: u32 = 0x0010_0000;
const ORBS_HIDDEN: u32 = 0x0600_0000;
const SPECIAL_COMMAND: u32 = 2;

/// the battle UI's input while paused, 0x0060DC7C, with the pause screen
/// in r9: where it hands the key pressed, r5, to 0x00A0C5A8, its keys'
/// handling, a code from 0x00A3115C, -1 for none.
const PAUSE_KEY: u32 = 0x0060DD04;
/// then the touch to 0x00A01DA0, its touches': whether touching in r8,
/// whether that began now in r6, the pixel in r7 and s16. the touch picks
/// the option under it, and only one that began now uses it.
const PAUSE_TOUCH: u32 = 0x0060DD10;
/// applies Control Configuration's scheme, from the save's choices, to the
/// controls (0x002EEF10(controls)): at the page's OK and when a save loads.
/// the save singleton is *0x00D636C4; +0x163EC bit 0 is Step 1, set for
/// the Circle Pad and clear for the face buttons, and +0x163E8 bits 21-23
/// Step 2, 0 for the touch screen.
const APPLY_CONTROLS: u32 = 0x002EEF10;
const SAVE: u32 = 0x00D636C4;
const MOVE_WITH: u32 = 0x163EC;
const MOVE_WITH_CIRCLE_PAD: u8 = 1;
const AIM_WITH: u32 = 0x163E8;
const AIM_WITH_BITS: u32 = 0x00E0_0000;
/// the page of Options that is Control Configuration's Step 1, "Choose how
/// to move Pit": option 1 the Circle Pad, 2 the face buttons, the right
/// half of the page.
const MOVE_CHOICE_PAGE: u32 = 3;
const FACE_BUTTONS_CHOICE: u32 = 2;
const FACE_BUTTONS_FROM_X: i32 = 160;
/// the main menu's Control Configuration picks a Step 1 card, a key or a
/// touch, with 0x0021C86C(page, card, ...): card 0 the Circle Pad, 1 the
/// face buttons, kept at page +0x7B.
const MOVE_CHOICE_PICK: u32 = 0x0021C86C;
/// the input manager folding the frame's samples (0x00A4245C(manager)),
/// once a frame, where the game is made to apply its controls again. the
/// controls object is in the global at *0x0029BCAC.
const INPUT_FRAME: u32 = 0x00A4245C;
const CONTROLS: u32 = 0x0029BCAC;
/// and where it goes on, after both.
const PAUSE_INPUT_DONE: u32 = 0x0060DD28;
/// where the main page's touches, 0x00A0867C, and an Options page's,
/// 0x00A06188, entered with the pause screen in r0, found the option under
/// the touch: r1 on the main page, with the pause screen in r0, r4 on a
/// page of Options, with it in r6. off every option they return before.
const PAUSE_TOUCHES: u32 = 0x00A0867C;
const OPTIONS_TOUCHES: u32 = 0x00A06188;
const PAUSE_OPTION_FOUND: u32 = 0x00A08820;
const OPTIONS_OPTION_FOUND: u32 = 0x00A06384;
/// the pause screen's state, 2 its main page, 7 Options, the page of
/// Options shown and the one being gone to, and the option picked, which
/// is drawn lit, -1 for none.
const PAUSE_STATE: u32 = 4;
const OPTIONS_PAGE: u32 = 0x678;
const OPTIONS_PAGE_NEXT: u32 = 0x6EC;
const PAUSE_CURSOR: u32 = 0x67C;
/// the page of Options whose touches drag what they hold, Control
/// Configuration.
const OPTIONS_DRAG_PAGE: u32 = 5;
/// pages of Options whose sliders a held touch sets, where the page looks
/// for an option: Reticle/Camera's, in the rows above 70, and Volume's,
/// from 121 to 288 across each row, its name left of that.
const CAMERA_PAGE: u32 = 6;
const CAMERA_SLIDERS_BELOW: i32 = 70;
const VOLUME_PAGE: u32 = 7;
const VOLUME_SLIDERS: std::ops::RangeInclusive<i32> = 121..=288;
/// the keys that move or use the pause screen's option: the directions,
/// then the codes 0x00A0C5A8 uses it on.
const CURSOR_KEYS: [i32; 7] = [0, 1, 2, 3, 4, 6, 9];

/// a dialog's input, 0x007226C4, the dialog in r4, the option picked before
/// in r6, just after it read 0x00A3115C's input onto the stack: the pixel
/// touched at sp, whether that began now at sp+9, the key at sp+0xA. only a
/// touch that began now picks a button, which uses it.
const DIALOG_INPUT: u32 = 0x00722758;
/// and where it plays the cursor's sound for an option picked by a key, r5
/// -1, after it lit the one picked.
const DIALOG_CURSOR_SOUND: u32 = 0x007229E4;
/// the dialog's buttons: how many, their boxes, 4 shorts each, left, right,
/// top, bottom, inclusive, and the one picked, -1 for none.
const DIALOG_BUTTON_COUNT: u32 = 0x28C;
const DIALOG_BUTTONS: u32 = 0x2A8;
const DIALOG_CURSOR: u32 = 0x294;

/// a pause screen's touch given a hover in place of the real one's.
struct Hovering {
    /// r6, r7, r8 and s16, as they were.
    touch: [u32; 4],
    /// whether the page's touches looked, and found an option.
    looked: bool,
    found: bool,
}

/// how fast a full lean of the aiming stick turns the aim at sensitivity 1,
/// in degrees a second: in an Air Battle, of the view the reticle crosses,
/// and in a Land Battle, of the camera's turn. Play-testing found 80 and
/// 150 too slow at 1, and 1.5 right.
pub const STICK_TURN: [f32; 2] = [120.0, 225.0];

/// how fast Stick Aim and Gyro Aim turn the camera up and down in a Land
/// Battle, against side to side: play-testing found the same speed too
/// quick, the pitch's narrow reach crossed in a moment.
pub const LAND_PITCH: f32 = 2.0 / 3.0;

/// Stick Aim and Gyro Aim, as the frontend has them this frame. They are
/// speeds, set again every frame, not movements to add up: a frame run
/// twice or a controller let go of turns nothing extra.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AnalogAim {
    /// the aiming stick's lean, right and down positive, -1 to 1, past its
    /// dead zone and through its response curve.
    pub stick: [f32; 2],
    /// how fast a full lean turns, times STICK_TURN, in an Air Battle and
    /// a Land Battle.
    pub stick_sensitivity: [f32; 2],
    /// how fast the controller turns, degrees a second, right and down
    /// positive, its sensitivity and inversion already in.
    pub gyro: [f32; 2],
}

impl AnalogAim {
    /// the degrees a second it turns the aim by, right and down, in a
    /// Land Battle when ground.
    pub fn turning(&self, ground: bool) -> [f32; 2] {
        let stick = STICK_TURN[ground as usize] * self.stick_sensitivity[ground as usize];
        let [x, y] = [0, 1].map(|axis| self.stick[axis] * stick + self.gyro[axis]);
        [x, if ground { y * LAND_PITCH } else { y }]
    }
}

/// reticle pixels a degree of turning moves, at the middle of a view
/// whose half width has tangent half_width over the top screen's 200
/// pixels. The game points the reticle where it aims and, on the ground,
/// turns the camera by the reticle's share of the view, so a degree is
/// these many pixels in both kinds of battle.
fn pixels_per_degree(half_width: f32) -> f32 {
    200.0 / half_width * std::f32::consts::PI / 180.0
}

pub struct AimMouse {
    /// the Debug window's cheats and warp (Developer tools)
    pub debug: debug_tool::DebugTool,
    /// reticle pixels moved since the game last took them.
    pub pending: [f32; 2],
    /// how fast Stick Aim and Gyro Aim turn the aim now, which the game
    /// takes beside the mouse's movement.
    pub analog: AnalogAim,
    /// how far a pending pixel moves, in the air and on the ground: the
    /// PC Preferences' Air and Land Battle mouse sensitivity.
    pub sensitivity: [f32; 2],
    /// whether the mouse is aiming, which on the ground keeps the reticle
    /// in the middle and turns the camera by all of the mouse's movement.
    pub captured: bool,
    /// Local ownership before the game's camera-disable override.
    local_aim: Option<u32>,
    /// how big the top screen's HUD and reticle are drawn, 1 as the game
    /// draws them.
    pub hud_scale: f32,
    /// whether the narration is drawn on the top screen too.
    pub narration_on_top: bool,
    /// how big the portraits are drawn on the top screen, 0 for not at all.
    pub portrait_scale: f32,
    /// the 2D context the top HUD was last drawn through.
    context: Option<u32>,
    /// the CPU while the game draws the portraits or the narration on the
    /// top screen.
    saved: Option<Saved>,
    /// whether the bottom screen's hearts, powers, pickups, dialogue images
    /// and boss information are drawn on the top screen too.
    pub mirror_bottom: bool,
    /// the mirrored elements' calls from the last bottom pass, by MIRRORED's
    /// order.
    recorded: [Option<MirroredCall>; MIRRORED.len()],
    extras_pass: u64,
    /// the constant colour the mirrored call under way last drew with,
    /// faded, and what the game had set, see fade_constant.
    faded_constant: Option<(u32, u32)>,
    /// how far the top screen's portraits are dimmed.
    portrait_dim: portrait_dim::PortraitDim,
    /// the frame the bottom pass last had the controls video's Quit to
    /// draw, see QUIT.
    quit_seen: Option<u64>,
    /// whether the pause menu and the dialogs over it are drawn on the top
    /// screen too.
    pub pause_on_top: bool,
    /// KIU `MemoryCenter` partitions observed at boot, for memory diagnostics.
    pub partitions: Vec<PartitionInfo>,
    /// the Screen Transform process: captured calls and drawn frames.
    transform: ScreenTransform,
    /// whether the dialogs' top pass under way draws the Midstage Loading.
    loading_pass: bool,
    /// and the last one Resume, Retreat or Remove Display was drawn by the
    /// top screen's edges in.
    edges_drawn: Option<u64>,
    /// each Pause part's last frame drawn and the box it was drawn in then,
    /// in its own screen's pixels (the bottom's, or the top's for the Hint
    /// and the Paused label): what the editor outlines and a click hits.
    pause_drawn: [Option<(u64, [f32; 4])>; PAUSE_PARTS],
    /// whether the pause screen drawing now is its first page, with Resume
    /// and Retreat, rather than an Options page: its dimming says which.
    pause_first_page: bool,
    pause_settings: pause_settings::PauseSettings,
    /// the frame the top screen's battle UI was last drawn in, which it is
    /// in every frame of a battle and in no menu's.
    battle_drawn: Option<u64>,
    /// whether the Fiend's Cauldron's bottom screen is drawn on the top
    /// screen too, where its seated placements put each part.
    pub cauldron_on_top: bool,
    /// the Cauldron's backdrop colour, 0 the cool blue and 1 the red, as
    /// it fades toward the intensity's, and the refresh it was last moved.
    cauldron_backdrop: Option<(f32, u64)>,
    /// the Control of CAULDRON_CONTROLS a press of the mouse began in,
    /// which it stays with until let go, a drag going on past it.
    touched_part: Option<usize>,
    /// the Control the mouse was last over, and the cursor's name to light
    /// for it, once, when it went there.
    hovered_part: Option<usize>,
    cursor_wanted: Option<usize>,
    /// the bottom screen's scene drawing the last bottom pass made.
    bottom_scene: Option<u32>,
    /// the Cauldron's bottom text ("Not enough hearts") as the last native
    /// bottom pass drew it, each call's size and anchor in order, and
    /// whether that pass is drawing now.
    cauldron_text: Vec<[f32; 4]>,
    cauldron_text_native: bool,
    /// the window of the replay that draws that text again, the dial's,
    /// and the next of its calls; none for the other parts, which skip it.
    cauldron_text_place: Option<(Placement, usize)>,
    /// the projection the Cauldron's hint line was placed in, and what it
    /// was, put back after the call (see cauldron_hint).
    hint_back: Option<(u32, [u8; 64])>,
    /// the top screen's viewport while the top's picture is drawn smaller,
    /// put back before its 2D, and the one it is drawn in.
    top_viewport: Option<([u8; 16], [u8; 16])>,
    /// what was changed in memory for the top's picture, put back after
    /// its 3D.
    top_moved: Vec<(u32, Vec<u8>)>,
    /// the top camera's projection while it shows a part of the picture,
    /// where it is kept, and the game's and the one that shows that part:
    /// the text's place on the screen comes from it, so it gets the game's.
    top_projection: Option<(u32, [u8; 64], [u8; 64])>,
    /// projections placed in cameras and not yet put back: where, and what
    /// was written there. one the game has built again since, for a new
    /// width, stays rather than the old width's being put back.
    placed: Vec<(u32, [u8; 64])>,
    /// the frame the power key was pressed in, for the battle UI's next
    /// update to use the current power, unless that is long after.
    power_requested: Option<u64>,
    dodge: dodge::Dodge,
    pub flick_to_dash: bool,
    /// the frame keyboard Delete was pressed in, to open File Select's native
    /// Delete Data confirmation Dialog when a populated book is outlined.
    file_delete_requested: Option<u64>,
    /// skip File Select's 5-button chord after a keyboard Delete trigger.
    file_delete_skip_chord: bool,
    vehicle_available: Option<u64>,
    vehicle_requested: Option<(u64, u32)>,
    /// whether the mouse over a menu's options lights the one under it, as
    /// on a PC, without using it, and over none lights none. keys bring the
    /// game's own cursor back until the mouse moves again.
    pub menu_hover: bool,
    /// the Action Bindings are made for Control Configuration's Circle Pad
    /// scheme: Pit moved with the Circle Pad, the reticle with the touch
    /// screen. while set, the game applies that scheme whatever the save
    /// says, and Step 1's face buttons card cannot be chosen.
    pub circle_pad_only: bool,
    /// the port's settings the generated Rows show (`generated_rows`)
    pub row_settings: RowSettings,
    /// whether the game changed `row_settings` since the frontend took them
    row_settings_changed: bool,
    /// each generated Row's body in the shown menu, by its hash
    generated_bodies: Vec<(u32, u32, u32)>,
    row_call: Option<generated_rows::RowCall>,
    /// Options > Controls' submenus and what their Rows show
    submenus: generated_rows::submenus::Submenus,
    /// r0 and lr of the frame's input fold, kept while the game applies its
    /// controls from there, see reapply_circle_pad.
    controls_call: Option<[u32; 2]>,
    /// Scripted menus also draw their controls on the top screen.
    pub menus_on_top: bool,
    /// Leave editor-only Scripted Menus on their native screens.
    pub native_unfinished_menus: bool,
    menu_top: MenuTop,
    /// the Orbit of the Idols Screen's Idol View and its momentum.
    idol_view: idol_view::IdolView,
    /// degrees an Orbit turns the Idol View for each top-screen pixel the
    /// pointer moves (the frontend scales it by the window's size).
    pub idol_orbit_gain: f32,
    /// the bottom screen pixel the mouse is over, none off it.
    pointer: Option<(f32, f32)>,
    /// whether the mouse moved since a key was last pressed in a menu.
    mouse_mode: bool,
    /// the frame the pause screen last took input in.
    paused: Option<u64>,
    /// the pause screen's option a hover over nothing took the light off,
    /// for the next key to light it again.
    cleared: Option<u32>,
    /// the pause screen's touch while a hover takes its place.
    hovering: Option<Hovering>,
    /// the menus' touch object, from where it last had no touch, and the
    /// frame.
    menu_touch: Option<(u32, u64)>,
    /// the menu of MENU_SCREENS last updated, its object and the frame.
    menu_screen: Option<(usize, u32, u64)>,
    /// Birthday Entry's taps from the mouse, keys and controller
    birthday: BirthdayInput,
    /// the menus of MENU_SCREENS updating, each object with the frame it
    /// was first seen and last: of two at once (a choice over Other), the
    /// mouse is the newer one's.
    menus_open: Vec<(u32, u64, u64)>,
    /// where the mouse was when what is under it was first looked for there,
    /// and the frame, and what was found there that its menu outlines.
    menu_looked: Option<((f32, f32), u64)>,
    menu_part: Option<Found>,
    /// the menu's calls still to make to outline it.
    menu_calls: Vec<MenuCall>,
    /// whether a click is to use the part under the mouse once it is
    /// outlined.
    menu_click: bool,
    menu_button_down: bool,
    menu_press: Option<MenuPress>,
    /// Keep hover out of a native drag's release handling too.
    menu_touched: Option<u64>,
    /// Wheel fractions, kept with the menu that received them.
    menu_wheel: Option<(u32, u64, [f32; 2])>,
    solo_camera_back: Option<u32>,
    /// the callers (USA) seen switching to the right eye in Single View
    /// that no Right Eye Pass skips, each logged once.
    right_eye_callers: Vec<u32>,
    /// whether the game's last top frames drew the right eye, for the
    /// presenter (single_view::right_eye_shown).
    right_eye_drawn: single_view::RightEyeDrawn,
    /// how many times wider than the console's 5:3 the top screen shows,
    /// 1 for its own shape: the view is that much wider and the top
    /// screen's 2D that much narrower, so it shows the right shape stretched.
    pub widen: f32,
    /// how many times further from Pit the camera stays in a Land Battle,
    /// 1 as the game has it.
    pub land_camera_distance: f32,
    /// how many times wider the top screen's 3D view is than the game's
    /// (on the tangent of half its field of view), 1 as the game has it.
    pub field_of_view: f32,
    /// the camera matrix object CAMERA_DISTANCE pulled back this frame and
    /// by how much, for CAMERA_ZOOM_RATIO.
    pulled_back: Option<(u32, f32)>,
    /// the 2D contexts seen starting a pass, and the screen each draws.
    screens: Vec<(u32, u32)>,
    /// the lenses widened: where, the aspect the game gave each and the one
    /// written over it, then the same for the vertical field of view.
    lenses: Vec<(u32, f32, f32, f32, f32)>,
    /// the frame up to which lenses a loaded state left widened are put
    /// back to the game's aspect, 0 when no state has loaded.
    repair_lenses_until: u64,
    /// tan of half the view's width at the aspect the game gave, 0.69 in
    /// battle.
    half_width: f32,
    /// explicit directional links set through the editor, by screen and
    /// from part. when one matches a key's direction on its screen, the
    /// game's own navigation is told to go to its target instead.
    pub navigation_links: Vec<NavigationLink>,
}

impl Default for AimMouse {
    fn default() -> AimMouse {
        AimMouse {
            pending: [0.0; 2],
            analog: AnalogAim::default(),
            sensitivity: [1.0; 2],
            captured: false,
            local_aim: None,
            hud_scale: 1.0,
            narration_on_top: false,
            portrait_scale: 0.0,
            context: None,
            saved: None,
            mirror_bottom: false,
            recorded: [None; MIRRORED.len()],
            faded_constant: None,
            portrait_dim: Default::default(),
            quit_seen: None,
            extras_pass: 0,
            pause_on_top: false,
            partitions: Vec::new(),
            transform: ScreenTransform::default(),
            loading_pass: false,
            edges_drawn: None,
            pause_drawn: [None; PAUSE_PARTS],
            pause_first_page: true,
            pause_settings: pause_settings::PauseSettings::default(),
            battle_drawn: None,
            cauldron_on_top: false,
            cauldron_backdrop: None,
            touched_part: None,
            hovered_part: None,
            cursor_wanted: None,
            bottom_scene: None,
            cauldron_text: Vec::new(),
            cauldron_text_native: false,
            cauldron_text_place: None,
            hint_back: None,
            top_viewport: None,
            top_moved: Vec::new(),
            top_projection: None,
            placed: Vec::new(),
            power_requested: None,
            dodge: dodge::Dodge::default(),
            flick_to_dash: true,
            file_delete_requested: None,
            file_delete_skip_chord: false,
            vehicle_available: None,
            vehicle_requested: None,
            menu_hover: false,
            circle_pad_only: true,
            row_settings: RowSettings::default(),
            row_settings_changed: false,
            generated_bodies: Vec::new(),
            submenus: Default::default(),
            row_call: None,
            controls_call: None,
            menus_on_top: true,
            native_unfinished_menus: false,
            menu_top: MenuTop::default(),
            idol_view: idol_view::IdolView::default(),
            idol_orbit_gain: 0.3,
            pointer: None,
            mouse_mode: false,
            paused: None,
            cleared: None,
            hovering: None,
            menu_touch: None,
            menu_screen: None,
            birthday: BirthdayInput::default(),
            menus_open: Vec::new(),
            menu_looked: None,
            menu_part: None,
            menu_calls: Vec::new(),
            menu_click: false,
            menu_button_down: false,
            menu_press: None,
            menu_touched: None,
            menu_wheel: None,
            widen: 1.0,
            land_camera_distance: 1.0,
            field_of_view: 1.0,
            pulled_back: None,
            solo_camera_back: None,
            right_eye_callers: Vec::new(),
            right_eye_drawn: single_view::RightEyeDrawn::default(),
            screens: Vec::new(),
            lenses: Vec::new(),
            repair_lenses_until: 0,
            half_width: (std::f32::consts::FRAC_PI_8).tan() * 5.0 / 3.0,
            navigation_links: Vec::new(),
            debug: debug_tool::DebugTool::default(),
        }
    }
}

impl AimMouse {
    /// for the game, drawing the HUD at hud_scale, the narration on the top
    /// screen too when narration_on_top, the portraits there at
    /// portrait_scale, 0 for not, the hearts, item box and power icon there
    /// when mirror_bottom, the pause menu when pause_on_top, and menus lit
    /// by the mouse over them when menu_hover.
    pub fn new(hud_scale: f32, narration_on_top: bool, portrait_scale: f32, mirror_bottom: bool, pause_on_top: bool, menu_hover: bool) -> AimMouse {
        AimMouse { hud_scale, narration_on_top, portrait_scale, mirror_bottom, pause_on_top, menu_hover, ..AimMouse::default() }
    }

    /// the explicit directional links set through the editor, by screen
    /// and from part. when one matches a key's direction on its screen,
    /// the game's own navigation is told to go to its target instead.
    pub fn editor_navigation(&self) -> Vec<NavigationLink> {
        self.navigation_links.clone()
    }

    pub fn set_editor_navigation(&mut self, links: Vec<NavigationLink>) {
        self.navigation_links = links;
    }

    /// the mouse moved to the bottom screen's pixel, or off it: menus light
    /// what is under it from now on, until a key is pressed in one.
    pub fn hover(&mut self, pointer: Option<(f32, f32)>) {
        self.pointer = pointer;
        self.mouse_mode = true;
    }

    /// a click of the mouse where it is, which the menu shown takes when it
    /// is over a part the menu outlines: that part is outlined and used, as
    /// A uses it, and nothing is touched. frame as for pause_menu_shown.
    pub fn menu_click(&mut self, frame: u64) -> bool {
        let taken = self.menu_clickable(frame);
        self.menu_click |= taken;
        taken
    }

    fn menu_clickable(&self, frame: u64) -> bool {
        if self.native_menu_on_top(frame) { return false; }
        let shown = self.menu_screen.is_some_and(|(screen, _, seen)| {
            frame <= seen + self.menu_age() && ScreenTransform::scripted(screen).activate != Activate::Touch
        });
        self.menu_hover && shown && self.menu_part.is_some() && self.pointer.is_some() && self.pointer == self.menu_looked.map(|(pointer, _)| pointer)
    }

    /// The native touch for a physical mouse button, polled each frame
    /// while held. Unmapped controls touch immediately, as before.
    pub fn menu_touch(&mut self, frame: u64, pressed: bool) -> Option<(f32, f32)> {
        if self.menu_top.blocked {
            self.menu_top.blocked = pressed;
            self.menu_button_down = pressed;
            return None;
        }
        let age = self.menu_age();
        let was_down = std::mem::replace(&mut self.menu_button_down, pressed);
        if !pressed {
            if let Some(press) = self.menu_press.take() {
                if press.dragging.is_none() && (press.eighth || frame < press.since + 12) && self.menu_screen.is_some_and(|(_, object, seen)| object == press.object && frame <= seen + age) {
                    self.menu_click(frame);
                } else {
                    self.menu_looked = None;
                    self.menu_part = None;
                }
            }
            return None;
        }
        // The first mouse event after pad navigation can be the press
        // itself. Generated buttons have no native hit box to fall back to.
        if !was_down && self.menu_hover && self.menu_screen.is_some_and(|(index, _, seen)| index == 5 && frame <= seen + age) {
            if let (Some(pointer), Some(found)) = (self.pointer, generated_rows::hovered(self)) {
                self.menu_looked = Some((pointer, frame));
                self.menu_part = Some(found);
            }
        }
        let eighth = self.over_eighth_weapon();
        if !was_down && (self.menu_clickable(frame) || eighth && self.menu_screen.is_some()) {
            self.menu_press = Some(MenuPress {
                pointer: self.pointer.unwrap(),
                object: self.menu_screen.unwrap().1,
                since: frame,
                dragging: None,
                eighth,
            });
        }
        let Some(press) = &mut self.menu_press else {
            if self.pointer.is_some() {
                self.menu_touched = Some(frame);
            }
            return self.pointer;
        };
        // A transition or leaving the screen cancels this gesture.
        if self.pointer.is_none() || !self.menu_screen.is_some_and(|(_, object, seen)| object == press.object && frame <= seen + age) {
            press.object = 0;
            return None;
        }
        let pointer = self.pointer.unwrap();
        let moved = (pointer.0 - press.pointer.0).hypot(pointer.1 - press.pointer.1) >= 4.0;
        if press.dragging.is_none() && (moved || !press.eighth && frame >= press.since + 12) {
            press.dragging = Some(frame);
        }
        // Keep the initial point through a native input poll, including
        // the extra drawing time of a top-screen menu.
        press.dragging.map(|started| {
            self.menu_touched = Some(frame);
            let (x, y) = if frame <= started + age.saturating_sub(1).max(2) { press.pointer } else { pointer };
            (x, if press.eighth { y - EIGHTH_ROW } else { y })
        })
    }

    /// Losing focus or capturing the mouse cancels without clicking.
    pub fn cancel_menu_touch(&mut self) {
        self.menu_top.blocked |= self.menu_button_down;
        self.menu_top.grab = None;
        self.cancel_controls_scroll();
        self.menu_button_down = false;
        self.pointer = None;
        self.menu_looked = None;
        self.menu_part = None;
        self.menu_press = None;
        self.menu_click = false;
        self.menu_wheel = None;
    }

    /// Wheel amounts in rows/columns, positive down/right. Never touch
    /// or activate an item, and never carry a wheel gesture into a battle.
    pub fn scroll_menu(&mut self, frame: u64, delta: [f32; 2]) -> bool {
        if !self.captured && !self.menu_button_down && self.pause_settings.scrollable(frame) {
            let point = self.pointer.and_then(|(x, y)| self.pause_menu_touch(frame, x, y));
            if self.pause_settings.scroll(point, delta[1]) {
                return true;
            }
        }
        let Some((index, object, seen)) = self.menu_screen else { return false };
        if delta[1].is_finite() && delta[1] != 0.0 && !self.captured && self.idol_view_wheel(frame, delta[1]) { return true; }
        if index == 5 && !self.captured && !self.menu_button_down && self.menu_hover && self.scroll_controls(frame, delta[1]) {
            return true;
        }
        // Chapter Select's row scrolls by itself, with no game call
        if menu_top::chapter_select(index) && frame <= seen + self.menu_age() && self.menu_hover && !self.captured
            && delta.iter().all(|value| value.is_finite()) {
            self.scroll_chapters(delta[0] + delta[1]);
            return true;
        }
        if index < 14 || frame > seen + self.menu_age() || !self.menu_hover || self.captured || self.pointer.is_none() || self.menu_button_down
            || delta.iter().any(|value| !value.is_finite()) {
            return false;
        }
        let mut pending = self.menu_wheel.filter(|&(owner, last, _)| owner == object && frame <= last + 30).map_or([0.0; 2], |(_, _, pending)| pending);
        for axis in 0..2 { pending[axis] = (pending[axis] + delta[axis]).clamp(-32.0, 32.0); }
        self.menu_wheel = Some((object, frame, pending));
        true
    }

    pub fn add(&mut self, dx: f32, dy: f32) {
        self.pending[0] += dx;
        self.pending[1] += dy;
    }

    /// whether the pause menu or a dialog over it was drawn on the top
    /// screen lately, by frame, the frames the System counts: at 30 FPS the
    /// game draws in every other one, and in a slow one a little less.
    pub fn pause_menu_shown(&self, frame: u64) -> bool {
        self.transform.shown(frame)
    }

    /// Birthday Entry's input, as `input` goes to the game: the picker steps
    /// once a frame while its arrows are touched, so a mouse click (several
    /// frames down) jumped several months. A press touches for
    /// BIRTHDAY_TAP frames, one step, and steps on only once held past
    /// BIRTHDAY_REPEAT, as the console's stylus does. The picker takes no
    /// buttons, so Up/Down step the month, Left/Right the day, A is Confirm
    /// and B Cancel, each a tap on the game's own button.
    pub fn birthday_input(&mut self, frame: u64, input: &mut crate::services::hid::InputState) {
        use crate::services::hid::PadState;
        let shown = self.menus_on_top && self.menu_screen.is_some_and(|(index, _, at)|
            frame <= at + 3 && index < ScreenTransform::scripted_len() && ScreenTransform::scripted(index).id == Screen::BirthdayEntry);
        let state = &mut self.birthday;
        if !shown {
            *state = BirthdayInput { last: input.buttons, ..BirthdayInput::default() };
            return;
        }
        match input.touch {
            Some(_) => {
                let held = frame - *state.touched.get_or_insert(frame);
                if (BIRTHDAY_TAP..BIRTHDAY_REPEAT).contains(&held) { input.touch = None; }
            }
            None => state.touched = None,
        }
        let keys = [
            (PadState::UP, BIRTHDAY_MONTH_UP), (PadState::DOWN, BIRTHDAY_MONTH_DOWN),
            (PadState::RIGHT, BIRTHDAY_DAY_UP), (PadState::LEFT, BIRTHDAY_DAY_DOWN),
            (PadState::A, BIRTHDAY_CONFIRM), (PadState::B, BIRTHDAY_CANCEL),
        ];
        let pressed = input.buttons & !state.last;
        state.last = input.buttons;
        if state.tap.is_none() {
            if let Some(&(_, point)) = keys.iter().find(|&&(key, _)| pressed.contains(key)) {
                state.tap = Some((point, frame));
            }
        }
        for (key, _) in keys { input.buttons.remove(key); }
        if let Some((point, at)) = state.tap {
            // a tap, then a frame up, so the next one is a new touch
            if frame < at + BIRTHDAY_TAP { input.touch = Some(point); }
            else if frame > at + BIRTHDAY_TAP { state.tap = None; }
        }
    }

    /// the transformed Screen shown at `frame`, if any
    pub fn active_screen(&self, frame: u64) -> Option<Screen> {
        self.transform.active(frame)
    }

    /// Requests the vehicle's native touch action once, only while its
    /// controls are available. `exit` selects dismount rather than ability.
    /// the scripted Screen the mod last took input for, as an index.
    pub fn menu_screen_index(&self) -> Option<usize> {
        self.menu_screen.map(|(index, ..)| index)
    }

    pub fn use_vehicle(&mut self, frame: u64, exit: bool) -> bool {
        if !self.in_battle(frame) || !self.vehicle_available.is_some_and(|seen| frame <= seen + 3) {
            return false;
        }
        self.vehicle_requested = Some((frame, if exit { 8 } else { 4 }));
        true
    }

    /// the pause screen's editable placement rules.
    pub fn pause_rules(&self) -> PauseRules {
        self.transform.pause_rules()
    }

    pub fn set_pause_rules(&mut self, rules: PauseRules) {
        self.transform.set_pause_rules(rules);
    }

    /// the generated Rows' settings, when the game changed them since the
    /// last call: the frontend saves them, and otherwise sets
    /// `row_settings` from its own.
    pub fn take_changed_row_settings(&mut self) -> Option<RowSettings> {
        std::mem::take(&mut self.row_settings_changed).then_some(self.row_settings)
    }

    /// each generated Row's hash, body and name record, as setup or a
    /// loaded state's walk found them
    pub fn generated_row_bodies(&self) -> &[(u32, u32, u32)] {
        &self.generated_bodies
    }

    /// keeps that a Pause part was drawn in `frame`, over `bounds`, with
    /// what else it drew in that frame.
    fn pause_seen(&mut self, role: QuadRole, frame: u64, bounds: [f32; 4]) {
        let seen = &mut self.pause_drawn[role as usize];
        *seen = Some(match *seen {
            Some((at, kept)) if at == frame => (frame, [kept[0].min(bounds[0]), kept[1].min(bounds[1]), kept[2].max(bounds[2]), kept[3].max(bounds[3])]),
            _ => (frame, bounds),
        });
    }

    /// the box a Pause part was drawn over in the newest frame Pause drew,
    /// as x, y, width and height of its own screen; none for a part that
    /// frame left out, such as Resume on an Options page.
    fn pause_part_box(&self, role: QuadRole) -> Option<[f32; 4]> {
        let newest = self.pause_drawn.iter().flatten().map(|&(at, _)| at).max()?;
        let (at, [left, top, right, bottom]) = self.pause_drawn[role as usize]?;
        // the top screen's parts are drawn in the top pass, a frame's other
        // parts in its bottom pass, so allow a frame between them
        (at + 1 >= newest).then_some([left, top, right - left, bottom - top])
    }

    /// whether the layout editor edits Pause's parts.
    pub(crate) fn editing_pause(&self) -> bool {
        self.pause_on_top && self.editor_screen() == Some(Screen::Pause)
    }

    pub fn dialog_rules(&self) -> DialogRules {
        self.transform.dialog_rules()
    }

    pub fn set_dialog_rules(&mut self, rules: DialogRules) {
        self.transform.set_dialog_rules(rules);
    }

    /// the Midstage Loading's editable placement rules.
    pub fn loading_rules(&self) -> LoadingRules {
        self.transform.loading_rules()
    }

    /// takes effect from the loading's next frame.
    pub fn set_loading_rules(&mut self, rules: LoadingRules) {
        self.transform.set_loading_rules(rules);
    }

    /// whether the Midstage Loading is shown on the top screen, frame as
    /// for pause_menu_shown.
    pub fn loading_shown(&self, frame: u64) -> bool {
        self.transform.loading_shown(frame)
    }

    /// whether the layout editor edits the Midstage Loading's rules.
    fn editing_loading(&self) -> bool {
        self.pause_on_top && self.editor_screen() == Some(Screen::MidstageLoading)
    }

    /// whether the layout editor edits the Retreat Dialog's Layers.
    fn editing_dialog(&self) -> bool {
        self.pause_on_top && self.editor_screen() == Some(Screen::RetreatDialog)
    }

    /// the Rust-placed Screen whose Layer rules the layout editor edits
    /// in the Menu editor window (ADR 0019, step 5), if it edits one.
    pub(crate) fn editing_ruled(&self) -> Option<Ruled> {
        if self.editing_loading() {
            Some(Ruled::Loading)
        } else if self.editing_dialog() {
            Some(Ruled::Dialog)
        } else if self.editing_pause() {
            Some(Ruled::Pause)
        } else if self.editing_cauldron() {
            Some(Ruled::Cauldron)
        } else {
            None
        }
    }

    /// the name of the Rust-placed Screen the layout editor edits as
    /// Layers with rules, in the Menu editor window, if it edits one.
    pub fn editor_ruled_screen(&self) -> Option<&'static str> {
        self.editing_ruled().map(Self::ruled_name)
    }

    fn ruled_name(which: Ruled) -> &'static str {
        match which {
            Ruled::Loading => LoadingRules::SCREEN,
            Ruled::Dialog => DialogRules::SCREEN,
            Ruled::Pause => PauseRules::SCREEN,
            Ruled::Cauldron => CauldronRules::SCREEN,
        }
    }

    /// a Rust-placed Screen's Layer's rule, by the Screen's GLOSSARY.md
    /// name and the Layer's key.
    pub fn ruled_rule_named(&self, screen: &str, key: &str) -> Option<LayerRule> {
        let which = Ruled::named(screen)?;
        let index = Self::ruled_layers(which).iter().position(|&(kept, _)| kept == key)?;
        self.ruled_rules(which).get(index).copied()
    }

    /// sets a Rust-placed Screen's Layer's rule by names; whether it has it.
    pub fn set_ruled_rule_named(&mut self, screen: &str, key: &str, rule: LayerRule) -> bool {
        let Some(which) = Ruled::named(screen) else { return false };
        let Some(index) = Self::ruled_layers(which).iter().position(|&(kept, _)| kept == key) else { return false };
        self.set_ruled_rule(which, index, rule);
        true
    }

    /// a Rust-placed Screen's Layers: key and label, by index.
    pub(crate) fn ruled_layers(which: Ruled) -> &'static [(&'static str, &'static str)] {
        match which {
            Ruled::Loading => LoadingRules::LAYERS,
            Ruled::Dialog => DialogRules::LAYERS,
            Ruled::Pause => PauseRules::LAYERS,
            Ruled::Cauldron => CauldronRules::LAYERS,
        }
    }

    /// Check all widths over a Rust-placed Screen's Layers.
    pub(crate) fn check_ruled(&self, which: Ruled) -> Vec<layout_check::Problem> {
        use layout_check::check_rules;
        match which {
            Ruled::Loading => check_rules(&self.loading_rules()),
            Ruled::Dialog => check_rules(&self.dialog_rules()),
            Ruled::Pause => check_rules(&self.pause_rules()),
            Ruled::Cauldron => check_rules(&self.cauldron_rules()),
        }
    }

    pub fn set_top_size(&mut self, size: zakuro_gpu::TopSize) {
        // Compare in stored units. At 16:9, converting widen back to pixels
        // rounds the width down and would cancel menu input every frame.
        let widen = size.width / 400.0;
        if widen != self.widen || size.height != self.top_size().height {
            self.invalidate_scripted_placement();
            self.cancel_menu_touch();
        }
        self.widen = widen;
        self.transform.set_top_height(size.height);
    }

    fn top_size(&self) -> zakuro_gpu::TopSize {
        self.transform.top_size(self.widen)
    }

    /// the window a Rust-placed Screen's rules are laid out for.
    fn ruled_design(which: Ruled) -> [f32; 2] {
        match which {
            Ruled::Loading => LoadingRules::DESIGN,
            Ruled::Dialog => DialogRules::DESIGN,
            Ruled::Pause => PauseRules::DESIGN,
            Ruled::Cauldron => CauldronRules::DESIGN,
        }
    }

    /// every Layer's box on a top screen `width` wide, as drawn now: the
    /// Cauldron's panel and dial on the bar at the pot's value.
    fn ruled_placed(&self, which: Ruled, size: zakuro_gpu::TopSize) -> Vec<[f32; 4]> {
        if which == Ruled::Cauldron {
            return self.cauldron_rules().placed_on(size, self.transform.cauldron_seat().1.unwrap_or(0.0));
        }
        self.ruled_rules(which).iter().map(|rule| rule.resolve_in(size.bounds(), Self::ruled_design(which))).collect()
    }

    /// a Rust-placed Screen's rules, by index.
    pub(crate) fn ruled_rules(&self, which: Ruled) -> Vec<LayerRule> {
        match which {
            Ruled::Loading => self.loading_rules().rules(),
            Ruled::Dialog => self.dialog_rules().rules(),
            Ruled::Pause => self.pause_rules().rules(),
            Ruled::Cauldron => self.cauldron_rules().rules(),
        }
    }

    pub(crate) fn set_ruled_rule(&mut self, which: Ruled, index: usize, rule: LayerRule) {
        if index >= Self::ruled_layers(which).len() { return; }
        match which {
            Ruled::Loading => { let mut rules = self.loading_rules(); rules.set_rule(index, rule); self.set_loading_rules(rules); }
            Ruled::Dialog => { let mut rules = self.dialog_rules(); rules.set_rule(index, rule); self.set_dialog_rules(rules); }
            Ruled::Pause => { let mut rules = self.pause_rules(); rules.set_rule(index, rule); self.set_pause_rules(rules); }
            Ruled::Cauldron => { let mut rules = self.cauldron_rules(); rules.set_rule(index, rule); self.set_cauldron_rules(rules); }
        }
    }

    /// what of a Rust-placed Screen's Layer is drawn, in the box the game
    /// draws it from: Pause's parts by what the page now shown drew of
    /// them (none for a part it leaves out); the others whole.
    fn ruled_drawn(&self, which: Ruled, index: usize) -> RuledDrawn {
        match which {
            Ruled::Pause => {
                let Some(&role) = QuadRole::ALL.get(index) else { return RuledDrawn::Absent };
                match self.pause_part_box(role) {
                    Some(part) => RuledDrawn::Part(role.from(), part),
                    None => RuledDrawn::Absent,
                }
            }
            Ruled::Loading | Ruled::Dialog | Ruled::Cauldron => RuledDrawn::Whole,
        }
    }

    /// where a Rust-placed Screen's Layer `index` shows what it draws, its
    /// rule placing it at `to`.
    fn ruled_shown(&self, which: Ruled, index: usize, to: [f32; 4]) -> [f32; 4] {
        match self.ruled_drawn(which, index) {
            RuledDrawn::Whole => to,
            RuledDrawn::Part(from, part) => Placement { from, to }.to_box(part),
            RuledDrawn::Absent => [-10000.0, -10000.0, 1.0, 1.0],
        }
    }

    /// a Rust-placed Screen's Layers as editor layers: label and the box of
    /// what each draws, in pixels as shown, hidden ones too. A part the
    /// page now drawn leaves out lies off the canvas, so it covers nothing
    /// there.
    pub(crate) fn ruled_editor_layers(&self, which: Ruled) -> Vec<(String, [f32; 4])> {
        let placed = self.ruled_placed(which, self.top_size());
        Self::ruled_layers(which).iter().zip(placed).enumerate().map(|(index, (&(_, label), to))| {
            let absent = if self.ruled_drawn(which, index) == RuledDrawn::Absent { " (not on this page)" } else { "" };
            (format!("{label} #{index}{absent}"), self.ruled_shown(which, index, to))
        }).collect()
    }

    /// where a Rust-placed Screen's Layer `index` shows what it draws at
    /// each of `widths`, for the onion skin.
    pub(crate) fn ruled_at_widths(&self, which: Ruled, index: usize, widths: &[f32]) -> Vec<(f32, [f32; 4])> {
        if index >= Self::ruled_layers(which).len() || self.ruled_drawn(which, index) == RuledDrawn::Absent { return Vec::new(); }
        widths.iter().map(|&width| (width, self.ruled_shown(which, index, self.ruled_placed(which, width.into())[index]))).collect()
    }

    /// moves one of a Rust-placed Screen's Layers so what it draws lies at
    /// `to`, in pixels as shown, its Anchor and Scale Mode kept.
    pub(crate) fn set_ruled_editor_layer(&mut self, which: Ruled, index: usize, to: [f32; 4]) {
        let Some(rule) = self.ruled_rules(which).get(index).copied() else { return };
        if !(to[2] > 0.0 && to[3] > 0.0) { return; }
        let placed = match self.ruled_drawn(which, index) {
            RuledDrawn::Whole => to,
            RuledDrawn::Part(from, part) if part[2] > 0.0 && part[3] > 0.0 => Placement { from: part, to }.to_box(from),
            _ => return,
        };
        let mut moved = rule.moved_to_in(placed, self.top_size().bounds(), Self::ruled_design(which));
        if which == Ruled::Cauldron && CauldronRole::ALL.get(index).is_some_and(|&role| role.rides_the_bar()) {
            // the Driver keeps the panel and the dial on the bar across
            (moved.anchor.h, moved.offset[0]) = (rule.anchor.h, rule.offset[0]);
        }
        self.set_ruled_rule(which, index, moved);
    }

    pub(crate) fn set_ruled_editor_visible(&mut self, which: Ruled, index: usize, visible: bool) {
        let Some(rule) = self.ruled_rules(which).get(index).copied() else { return };
        self.set_ruled_rule(which, index, LayerRule { visible, ..rule });
        if which == Ruled::Cauldron {
            (self.touched_part, self.hovered_part, self.cursor_wanted) = (None, None, None);
        }
    }

    /// caps a Screen at 60, the title's own frames only, or returns it to
    /// the host's rate. Any Screen may be capped this way.
    pub fn set_screen_rate(&mut self, screen: Screen, rate: ScreenRate) {
        self.transform.set_rate(screen, rate);
    }

    /// the Screen's High Refresh Mode rate: its row's, unless overridden.
    pub fn screen_rate(&self, screen: Screen) -> ScreenRate {
        self.transform.rate(screen)
    }

    /// marks the Screen the top screen drew, on a completed frame.
    pub fn show_screen(&mut self, screen: Screen, frame: u64) {
        self.transform.mark_active(screen, frame);
    }

    /// whether the Screen at `frame` is capped at 60, so the presenter must
    /// show the title's own frames only.
    pub fn real_frames_only(&self, frame: u64) -> bool {
        self.transform.real_frames_only(frame)
    }

    /// the local player's aim controller, whose byte at +0x81 is set on the
    /// ground, None before a battle has set it
    pub fn local_aim(&self) -> Option<u32> {
        self.local_aim
    }

    /// whether a battle is being played, not paused, frame as for
    /// pause_menu_shown.
    pub fn in_battle(&self, frame: u64) -> bool {
        self.battle_drawn.is_some_and(|drawn| frame <= drawn + 3) && !self.pause_menu_shown(frame) && !self.quit_shown(frame)
    }

    /// whether the controls video before Chapter 1 is playing, with its
    /// Quit, which Start or a touch of it ends; frame as for in_battle.
    /// Nothing in it is played, so it is no battle: the mouse is let go to
    /// click Quit and the Screens' inputs act.
    pub fn quit_shown(&self, frame: u64) -> bool {
        self.quit_seen.is_some_and(|seen| frame <= seen + 3)
    }

    /// the bottom screen pixel a click of the top screen's pixel x, y
    /// touches, Quit's, when it is over Quit drawn there.
    fn quit_touch(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        if !self.mirror_bottom { return None; }
        let mirrored = &MIRRORED[QUIT];
        let place = |[x, y]: [f32; 2]| {
            let (x, y) = mirrored_point(mirrored.from, mirrored.to, mirrored.below, mirrored.size, self.hud_scale, self.widen, x, y);
            (x, edge_y(self.top_size(), y, mirrored.to[1]))
        };
        let (left, top) = place(QUIT_BOX.min);
        let (right, bottom) = place(QUIT_BOX.max);
        ((left..right).contains(&x) && (top..bottom).contains(&y)).then_some(QUIT_TOUCH)
    }

    /// whether a Screen the port draws on the top screen by its own
    /// replays is shown (a Scripted Menu, the pause menu and its dialogs,
    /// the Fiend's Cauldron, the Midstage Loading), frame as for
    /// pause_menu_shown. Its replays draw into the left eye only, so Stereo
    /// 3D keeps it flat (single_view::active).
    pub fn placed_screen_shown(&self, frame: u64) -> bool {
        (self.menus_on_top && self.active_screen(frame).is_some())
            || (self.pause_on_top && (self.pause_menu_shown(frame) || self.loading_shown(frame)))
            || self.cauldron_on_top_shown(frame)
    }

    /// whether the Fiend's Cauldron is shown, frame as for pause_menu_shown.
    pub fn cauldron_shown(&self, frame: u64) -> bool {
        self.transform.cauldron_shown(frame)
    }

    /// the Fiend's Cauldron's editable placement rules.
    pub fn cauldron_rules(&self) -> CauldronRules {
        self.transform.cauldron_rules()
    }

    /// takes effect from the Cauldron's next frame.
    pub fn set_cauldron_rules(&mut self, rules: CauldronRules) {
        self.transform.set_cauldron_rules(rules);
    }

    /// the Screen the layout editor edits: the one last drawn on the top
    /// screen.
    pub fn editor_screen(&self) -> Option<Screen> {
        self.transform.last_active()
    }

    /// whether the layout editor edits the Fiend's Cauldron's rules.
    fn editing_cauldron(&self) -> bool {
        self.cauldron_on_top && self.editor_screen() == Some(Screen::FiendsCauldron)
    }

    /// whether the layout editor edits a Scripted Menu's layers: neither
    /// Pause nor the Cauldron was drawn on the top screen since one was.
    fn editing_scripted(&self) -> bool {
        !matches!(self.editor_screen(), Some(Screen::Pause | Screen::RetreatDialog | Screen::FiendsCauldron | Screen::MidstageLoading))
    }

    /// whether the Fiend's Cauldron is shown on the top screen, frame as
    /// for pause_menu_shown.
    pub fn cauldron_on_top_shown(&self, frame: u64) -> bool {
        self.cauldron_on_top && self.cauldron_shown(frame)
    }

    /// the value a fill of the GPU's memory writes, given the game's: while
    /// the Fiend's Cauldron is on the top screen, the shown eye's clear is
    /// its backdrop, cool blue below CAULDRON_RED and red from it, fading
    /// between them over CAULDRON_FADE refreshes. Every other fill is the
    /// game's own.
    pub fn memory_fill_value(&mut self, frame: u64, start: u32, width: u32, value: u32) -> u32 {
        if start != CAULDRON_TOP_COLOUR || width != 4 || !self.cauldron_on_top_shown(frame) {
            if !self.cauldron_on_top_shown(frame) {
                self.cauldron_backdrop = None;
            }
            return value;
        }
        let red = self.transform.cauldron_seat().1.map_or(1.0, |value| if value < CAULDRON_RED { 0.0 } else { 1.0 });
        let mix = match self.cauldron_backdrop {
            Some((mix, last)) => {
                let step = frame.saturating_sub(last) as f32 / CAULDRON_FADE;
                if red > mix { (mix + step).min(red) } else { (mix - step).max(red) }
            }
            None => red,
        };
        self.cauldron_backdrop = Some((mix, frame));
        cauldron_backdrop_colour(mix)
    }

    /// the bottom screen pixel a touch of the top screen's pixel x, y, x of
    /// its 400, touches on the Screen shown there, frame as for
    /// pause_menu_shown, pressed whether the mouse's button is held. none
    /// off the Screen's Controls.
    pub fn top_screen_touch(&mut self, frame: u64, x: f32, y: f32, pressed: bool) -> Option<(f32, f32)> {
        // Placed Scripted Menus use layout pixels. Pause and the Cauldron
        // use the guest-space Placements shared by their drawing and input.
        if self.quit_shown(frame) {
            self.quit_touch(x, y)
        } else if self.pause_menu_shown(frame) && !self.pause_on_top {
            // the pause menu left below has nothing on the top screen to touch
            None
        } else if self.pause_menu_shown(frame) {
            self.pause_menu_touch(frame, x, y)
        } else if self.cauldron_on_top_shown(frame) {
            self.cauldron_touch(frame, x, y, pressed)
        } else {
            self.menus_top_touch(frame, x, self.top_size().layout_y(y), pressed)
        }
    }

    /// as top_screen_touch, while the Fiend's Cauldron is shown: in the box
    /// of a Control drawn there, by CAULDRON_CONTROLS' order, or while
    /// pressed, the Control the press began in. a Control that grabs, the
    /// dial, goes along the bar.
    fn cauldron_touch(&mut self, frame: u64, x: f32, y: f32, pressed: bool) -> Option<(f32, f32)> {
        let layout = self.transform.cauldron_layout(frame).filter(|_| self.cauldron_on_top)?;
        let over = CAULDRON_CONTROLS.iter().position(|control| {
            layout.place(control.role).is_some_and(|place| {
                let [left, top, width, height] = control.hit.map_or(place.to, |hit| place.to_box(hit));
                (left..left + width).contains(&x) && (top..top + height).contains(&y)
            })
        });
        if over != self.hovered_part {
            self.cursor_wanted = over.and_then(|part| CAULDRON_CONTROLS[part].cursor);
            self.hovered_part = over;
        }
        let part = match self.touched_part.filter(|_| pressed) {
            Some(part) => part,
            None => over?,
        };
        self.touched_part = pressed.then_some(part);
        let control = &CAULDRON_CONTROLS[part];
        let place = layout.place(if control.grab.is_some() { CauldronRole::Bar } else { control.role })?;
        let [bottom_x, bottom_y] = place.unmap_point([x, y]);
        let bottom_y = control.grab.unwrap_or(bottom_y);
        Some((bottom_x.clamp(0.0, 319.0), bottom_y.clamp(0.0, 239.0)))
    }

    /// whether the Fiend's Cauldron's pot pours, after Move Out, the bar
    /// gone and the pan lifted, frame as for pause_menu_shown.
    pub fn cauldron_pouring(&self, frame: u64) -> bool {
        self.transform.cauldron_pouring(frame)
    }

    /// uses the current power, as touching its box does, in the battle UI's
    /// next update, frame as for pause_menu_shown. the game checks it can be
    /// used, as for a touch.
    pub fn use_power(&mut self, frame: u64) {
        self.power_requested = Some(frame);
    }

    /// Requests Dodge for the next game update.
    pub fn dodge(&mut self, frame: u64) {
        self.dodge.queue(frame);
    }

    /// the bottom screen pixel a touch of the top screen's pixel x, y
    /// touches while the pause menu is shown there, frame as for
    /// pause_menu_shown. none off the bottom screen, beside Resume,
    /// Retreat or Remove Display by the top screen's edges, where the
    /// bottom screen has them but the top screen does not, or where a rule
    /// hidden from the top screen's drawing keeps its group.
    pub fn pause_menu_touch(&self, frame: u64, x: f32, y: f32) -> Option<(f32, f32)> {
        self.pause_menu_touch_shown(frame, x, y, crate::PictureKind::Real)
    }

    /// as pause_menu_touch, for a presenter showing `shown`: the placements
    /// are seated from the newest completed frame, so a picture in between
    /// its t changes and hit-testing reads the same Controls either way.
    pub fn pause_menu_touch_shown(&self, frame: u64, x: f32, y: f32, shown: crate::PictureKind) -> Option<(f32, f32)> {
        // the same placements drawing uses, read backwards, see
        // place_pause_menu
        let layout = self.transform.layout_for(frame, self.widen, shown);
        debug_assert_eq!(layout.frame(), frame, "placements are seated on a completed frame");
        if self.transform.active(frame) == Some(Screen::RetreatDialog) {
            // the dialog is all in its panel, placed both ways
            let [x, y] = layout.place(QuadRole::Center)?.unmap_point([x, y]);
            return ((0.0..320.0).contains(&x) && (0.0..240.0).contains(&y)).then_some((x, y));
        }
        let inside = |point: [f32; 2]| (0.0..320.0).contains(&point[0]) && (0.0..240.0).contains(&point[1]);
        let drawn = |role: QuadRole| {
            self.pause_drawn[role as usize].filter(|&(at, _)| frame <= at + 3)
                .map(|(_, [left, top, right, bottom])| [left, top, right - left, bottom - top])
        };
        let within = |part: [f32; 4], [x, y]: [f32; 2]| x >= part[0] && x < part[0] + part[2] && y >= part[1] && y < part[1] + part[3];
        if QuadRole::ALL.iter().any(|&role| drawn(role).is_some()) {
            // the Controls where they are drawn, front-most first
            for &role in QuadRole::ALL.iter().rev().filter(|role| role.control()) {
                let (Some(part), Some(place)) = (drawn(role), layout.place(role)) else { continue };
                if within(place.to_box(part), [x, y]) {
                    let point = place.unmap_point([x, y]);
                    return inside(point).then_some((point[0], point[1]));
                }
            }
            // then the Panel, but not where a part of its own was drawn
            // before it was moved or hidden
            let point = layout.place(QuadRole::Center)?.unmap_point([x, y]);
            let owned = QuadRole::ALL.iter()
                .filter(|&&role| !matches!(role, QuadRole::Span | QuadRole::Band | QuadRole::Center) && !role.top())
                .any(|&role| drawn(role).is_some_and(|part| within(part, point)));
            return (!owned && inside(point)).then_some((point[0], point[1]));
        }
        let edges = self.edges_drawn.is_some_and(|drawn| frame <= drawn + 3);
        let (left, right, middle, corner) = (
            layout.place(QuadRole::LeftButton),
            layout.place(QuadRole::RightButton),
            layout.place(QuadRole::Center),
            layout.place(QuadRole::Corner),
        );
        let x = if edges && PAUSE_BUTTON_ROWS.contains(&y) {
            match (left.map(|place| place.unmap_x(x)), right.map(|place| place.unmap_x(x))) {
                (Some(left), _) if left < RESUME_RIGHT => left,
                (_, Some(right)) if right >= RETREAT_LEFT => right,
                _ => return None,
            }
        } else if edges && y >= REMOVE_DISPLAY_CORNER[1] {
            let corner = corner?.unmap_x(x);
            if corner < REMOVE_DISPLAY_CORNER[0] {
                return None;
            }
            corner
        } else {
            middle?.unmap_x(x)
        };
        ((0.0..320.0).contains(&x) && (0.0..240.0).contains(&y)).then_some((x, y))
    }
}

/// does what the instruction about to run calls for: the mouse's movement
/// where the game has just summed the aim delta, the camera box on the
/// ground, the HUD's and the reticle's size where they are drawn.
pub(crate) fn apply(system: &mut System, pc: u32) {
    let pc = region::usa(system, pc);
    if pause_settings::apply(system, pc) {
        return;
    }
    dodge::apply(system, pc);
    menu_top::physics(system, pc);
    menu_top::navigate(system, pc);
    generated_rows::apply(system, pc);
    hud_display::apply(system, pc);
    portrait_dim::apply(system, pc);
    idol_award::apply(system, pc);
    menu_memory::apply(system, pc);
    weapon_rows::apply(system, pc);
    port_arena::apply(system, pc);
    variable_step::apply_usa(system, pc);
    match pc {
        SOLO_CAMERA => {
            let object = system.cpu.regs[0];
            if read_word(system, object + 0x5C) == HASH_IDOL_TOSS {
                system.memory.write_bytes(object + 0x5C, &HASH_PRACTICE_RANGE.to_le_bytes());
                if let Some(mouse) = &mut system.aim_mouse {
                    mouse.solo_camera_back = Some(object);
                }
            }
        }
        SOLO_CAMERA_RET1 | SOLO_CAMERA_RET2 => {
            if let Some(object) = system.aim_mouse.as_mut().and_then(|m| m.solo_camera_back.take()) {
                system.memory.write_bytes(object + 0x5C, &HASH_IDOL_TOSS.to_le_bytes());
            }
        }
        AIM_OWNERSHIP => {
            let aim = system.cpu.regs[4];
            let local = system.cpu.regs[0] == 0
                || chapter_18_camera_aim(system, aim, system.cpu.regs[5]);
            if let Some(mouse) = &mut system.aim_mouse {
                mouse.local_aim = local.then_some(aim);
            }
        }
        PITCH_LIMITS => widen_pitch(system),
        CAMERA_DISTANCE => pull_back_land_camera(system),
        CAMERA_ZOOM_RATIO => keep_zoom_unscaled(system),
        AFTER_AIM_DELTA => add_delta(system),
        BEFORE_CAMERA_TURN => close_box(system),
        PROJECTION => widen_view(system),
        PASS_BEGIN => {
            let (context, screen) = (system.cpu.regs[0], system.cpu.regs[1]);
            if let Some(aim_mouse) = &mut system.aim_mouse {
                if screen == 1 && aim_mouse.context == Some(context) {
                    aim_mouse.recorded.fill(None);
                }
                match aim_mouse.screens.iter_mut().find(|(seen, _)| *seen == context) {
                    Some(seen) => seen.1 = screen,
                    None => aim_mouse.screens.push((context, screen)),
                }
            }
        }
        SPRITE_FLUSH => {
            let caller = region::usa(system, system.cpu.regs[14]);
            if caller == pause_settings::BAND_FLUSH {
                pause_settings::draw_scrollbar(system);
            }
            if caller == SCORE_FLUSH_CALLER {
                let context = system.cpu.regs[0];
                if let Some(aim_mouse) = &mut system.aim_mouse {
                    aim_mouse.context = Some(context);
                }
            }
            shrink_hud(system);
        }
        RETICLE_DRAW => shrink_reticle(system),
        TOP_UI_AFTER_HUD => top_screen_extras(system),
        DRAW_MESSAGE_LINE => hide_subtitles(system),
        DRAW_MESSAGE_LINE_TOP => hide_top_subtitles(system),
        BOTTOM_BATTLE_UI => {
            if drawing(system).is_some() { return; }
            // A skipped call must not survive a fade, pause or scene change.
            if let Some(aim_mouse) = &mut system.aim_mouse {
                aim_mouse.recorded.fill(None);
                aim_mouse.context = Some(system.cpu.regs[1]);
            }
        }
        UI_COMMANDS => {
            vehicle_command(system);
            power_command(system);
        }
        PAUSE_KEY => pause_key(system),
        PAUSE_TOUCH => {
            if let Some(mouse) = system.aim_mouse.as_mut() {
                let regs = &mut system.cpu.regs;
                let touching = regs[8] != 0;
                if !touching {
                    mouse.pause_settings.release_scrollbar();
                }
                if mouse.pause_settings.ignore_touch(touching, regs[6] != 0) {
                    let touch = [regs[6], regs[7], regs[8], system.cpu.vfp.regs[16]];
                    // a Row waiting for a new value stays lit, wherever the mouse is
                    let found = mouse.pause_settings.waiting();
                    mouse.hovering = Some(Hovering { touch, looked: false, found });
                    regs[8] = 0;
                    return;
                }
            }
            keep_circle_pad_choice(system);
            hover_pause(system);
        }
        APPLY_CONTROLS => apply_circle_pad(system),
        INPUT_FRAME => reapply_circle_pad(system),
        MOVE_CHOICE_PICK => {
            if system.aim_mouse.as_ref().is_some_and(|aim_mouse| aim_mouse.circle_pad_only) && system.cpu.regs[1] == 1 {
                system.cpu.regs[1] = 0;
            }
        }
        PAUSE_INPUT_DONE => {
            hovered_pause(system);
            // The early exits reach here without putting the Pause object in r9.
            let pause = system.cpu.regs[4] + 0x243C;
            pause_settings::update(system, pause);
        }
        PAUSE_TOUCHES | OPTIONS_TOUCHES | PAUSE_OPTION_FOUND | OPTIONS_OPTION_FOUND => {
            if let Some(hovering) = system.aim_mouse.as_mut().and_then(|aim_mouse| aim_mouse.hovering.as_mut()) {
                hovering.looked = true;
                hovering.found |= matches!(pc, PAUSE_OPTION_FOUND | OPTIONS_OPTION_FOUND);
            }
        }
        DIALOG_INPUT => hover_dialog(system),
        TOP_SCENE_3D => top_scene_ring(system),
        LOADING_PASS => {
            let (frame, loading) = (system.frames, system.cpu.regs[7] != 0);
            if let Some(aim_mouse) = &mut system.aim_mouse {
                aim_mouse.loading_pass = loading && aim_mouse.pause_on_top;
                if aim_mouse.loading_pass {
                    aim_mouse.transform.mark_loading(frame);
                }
            }
        }
        TIP_CAMERA => place_tip(system),
        menu_top::START => { menu_top::begin(system); }
        menu_top::CIRCLE_SHADOW_DRAW => menu_top::circle_shadow(system),
        menu_top::FINISHED => { menu_top::draw(system); }
        CAULDRON_CURSOR_KEYS_DONE => light_cauldron_cursor(system),
        TOP_TEXT | TOP_TEXT_DRAWN => {
            if !menu_top::text(system, pc) { top_text_viewport(system, pc); }
        }
        CAMERA_CALL | CAMERA_CALL_COPIED => cauldron_hint(system, pc),
        RIGHT_EYE_LAYER => {
            if single_view::active(system) {
                system.cpu.regs[15] = region::game(system, LEFT_EYE_AGAIN);
            }
        }
        single_view::EYE_SWITCH => single_view::switch(system),
        menu_top::SCISSOR => menu_top::scissor(system),
        menu_top::SCISSOR_DONE => menu_top::scissor_done(system),
        menu_top::BOTTOM_TEXT => menu_top::bottom_text(system),
        menu_top::BOTTOM_TRANSLUCENT => menu_top::bottom_translucent(system),
        command_lists::CLEAR_COMMAND_LIST => command_lists::make_room(system),
        script_fades::CLEAR_WORKS => script_fades::finish_fade(system),
        PROFILE_NOTICE => skip_profile_notices(system),
        FILE_DELETE_CHECK => check_file_delete(system),
        FILE_DELETE_CHORD_DONE => finish_file_delete_chord(system),
        menu_top::FONT_DRAW => menu_top::font_draw(system),
        menu_top::FONT_DRAWN => menu_top::font_done(system),
        TOP_SCENE_DRAWN => top_screen_cauldron(system),
        BOTTOM_SCENE_DRAW => {
            if matches!(drawing(system), Some(Drawing::BottomControls(_))) { return; }
            if !matches!(drawing(system), Some(Drawing::Cauldron(_) | Drawing::CauldronRing | Drawing::MenuTop(_))) {
                let scene = system.cpu.regs[0];
                let frame = system.frames;
                if let Some(aim_mouse) = &mut system.aim_mouse {
                    aim_mouse.bottom_scene = Some(scene);
                    aim_mouse.cauldron_text_native = aim_mouse.cauldron_on_top_shown(frame);
                    if aim_mouse.cauldron_text_native {
                        aim_mouse.cauldron_text.clear();
                    }
                }
                menu_top::begin_bottom_controls(system, scene);
            }
        }
        BOTTOM_SCENE_3D_DRAWN => {
            if menu_top::draw_bottom_controls(system) { return; }
            if let Some(aim_mouse) = &mut system.aim_mouse {
                aim_mouse.cauldron_text_native = false;
            }
            cauldron_drawn(system);
        }
        MENU_NO_TOUCH => {
            let (frame, touch) = (system.frames, system.cpu.regs[0]);
            if read_code(system, touch) == MENU_TOUCH {
                if let Some(aim_mouse) = &mut system.aim_mouse {
                    aim_mouse.menu_touch = Some((touch, frame));
                }
            }
        }
        _ if ScreenTransform::scripted_at_update(pc).is_some() => outline_menu(system, pc),
        _ if ScreenTransform::cauldron_site(pc).is_some() => {
            let (frame, task) = (system.frames, system.cpu.regs[0]);
            let pouring = ScreenTransform::cauldron_site(pc).unwrap_or(false);
            let value = f32::from_bits(read_word(system, task + CAULDRON_VALUE));
            let value = (0.0..=10.0).contains(&value).then_some(value);
            if let Some(aim_mouse) = &mut system.aim_mouse {
                let widen = aim_mouse.widen;
                aim_mouse.transform.mark_cauldron(frame, task, pouring, widen, value);
            }
        }
        DIALOG_CURSOR_SOUND => {
            if system.aim_mouse.as_mut().is_some_and(|aim_mouse| aim_mouse.transform.take_dialog_cleared()) {
                system.cpu.regs[5] = 0;
            }
        }
        _ if ScreenTransform::pause_site(pc) => {
            if let Some(index) = ScreenTransform::pause_call_at(pc) {
                let mut recorded = recorded_call(system, pc);
                if let Some(recorded) = recorded.as_mut().filter(|_| ScreenTransform::pause_call(index).projection) {
                    let mut bytes = [0u8; 0x70];
                    system.memory.read_bytes(system.cpu.regs[1], &mut bytes[..0x40]);
                    system.memory.read_bytes(system.cpu.regs[2], &mut bytes[0x40..]);
                    let words = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word));
                    let mut matrices = [0u32; 28];
                    matrices.iter_mut().zip(words).for_each(|(matrix, word)| *matrix = word);
                    recorded.matrices = Some(matrices);
                }
                if let Some(aim_mouse) = &mut system.aim_mouse {
                    aim_mouse.transform.record(index, recorded);
                }
            }
            if ScreenTransform::pause_place_at(pc).is_some() {
                top_screen_pause_menu(system, pc);
            }
        }
        _ if MIRRORED.iter().any(|mirrored| mirrored.site == pc) => record(system, pc),
        _ => {}
    }
}

/// puts back the aspect the game gave each lens widen_view widened, so a
/// state saved now holds the game's own; the widened aspects it returns go
/// back with rewiden_lenses once the state is written.
pub(crate) fn unwiden_lenses(system: &mut System) -> Vec<(u32, u32, f32)> {
    let Some(aim_mouse) = &system.aim_mouse else { return Vec::new() };
    let lenses = aim_mouse.lenses.clone();
    let mut widened = Vec::new();
    for (lens, given, written, given_fovy, written_fovy) in lenses {
        if read_code(system, lens) != PERSPECTIVE_LENS {
            continue;
        }
        for (at, given, written) in [(LENS_ASPECT, given, written), (LENS_FOVY, given_fovy, written_fovy)] {
            if read_word(system, lens + at) == written.to_bits() && given != written {
                system.memory.write_bytes(lens + at, &given.to_le_bytes());
                widened.push((lens, at, written));
            }
        }
    }
    widened
}

/// widens again the lenses unwiden_lenses put back.
pub(crate) fn rewiden_lenses(system: &mut System, widened: &[(u32, u32, f32)]) {
    for &(lens, at, written) in widened {
        system.memory.write_bytes(lens + at, &written.to_le_bytes());
    }
}

impl AimMouse {
    pub(crate) fn reset_dodge_after_load(&mut self) {
        self.dodge = dodge::Dodge::default();
    }

    /// a state loaded: the portraits it shows are not dimmed yet.
    pub(crate) fn reset_portraits_after_load(&mut self) {
        self.portrait_dim = Default::default();
    }

    /// a state loaded: the lenses widened before are not known any more,
    /// and for a while one it left widened is put back first.
    pub(crate) fn forget_lenses_after_load(&mut self, frames: u64) {
        self.lenses.clear();
        self.repair_lenses_until = frames + LENS_REPAIR_FRAMES;
    }
}

fn read_word(system: &mut System, at: u32) -> u32 {
    let mut word = [0u8; 4];
    system.memory.read_bytes(at, &mut word);
    u32::from_le_bytes(word)
}

/// the word the running build keeps at a USA image address, a literal or a patched word
fn read_fixed(system: &mut System, usa: u32) -> u32 {
    let at = region::game(system, usa);
    read_word(system, at)
}

/// the vtable or code pointer the game keeps at `at`, as the USA address
fn read_code(system: &mut System, at: u32) -> u32 {
    let word = read_word(system, at);
    region::usa(system, word)
}

/// makes the view widen times wider, before a camera's projection is
/// taken: its perspective lens gets the aspect the game gave it times
/// widen, and the projection is built again whenever that changes.
fn widen_view(system: &mut System) {
    let camera = system.cpu.regs[0];
    let lens = read_word(system, camera + 4);
    if lens == 0 || read_code(system, lens) != PERSPECTIVE_LENS {
        return;
    }
    let aspect = f32::from_bits(read_word(system, lens + LENS_ASPECT));
    let fovy = f32::from_bits(read_word(system, lens + LENS_FOVY));
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    // an aspect other than the one written last is the game's own
    let kept = aim_mouse.lenses.iter().position(|&(at, ..)| at == lens);
    let given_fovy = match kept.map(|index| aim_mouse.lenses[index]) {
        Some((.., given, written)) if written == fovy => given,
        _ => fovy,
    };
    let given = match kept.map(|index| aim_mouse.lenses[index]) {
        Some((_, given, written, ..)) if written == aspect => given,
        // a state saved by an older build holds the lens widened
        None if system.frames <= aim_mouse.repair_lenses_until && aspect > TOP_ASPECT * 1.001 => TOP_ASPECT,
        _ => aspect,
    };
    if !(given.is_finite() && given > 0.0) {
        return;
    }
    let bottom_lens = (given - 4.0 / 3.0).abs() < 0.01;
    let top_lens = (given - TOP_ASPECT).abs() < 0.01;
    let stretch = if top_lens { aim_mouse.top_size().stretch() } else { 1.0 };
    let wanted = if bottom_lens { given } else { given * aim_mouse.widen / stretch };
    // Chapter 9's false credits roll over a plane as wide as 5:3 (see zakuro_gpu::backdrop)
    zakuro_gpu::backdrop::set_widen(aim_mouse.widen);
    // the field of view applies to the top screen's lenses in a battle
    // alone (paused too, so the view stays put behind the pause menu): the
    // bottom screen's (4:3) and the menus' keep the game's. A flight's
    // opening camera is a hair narrower than 5:3 (1.6656), hence the
    // tolerance: missing it left the opening at the game's view until the
    // HUD's camera took over.
    let battle = aim_mouse.battle_drawn.is_some_and(|drawn| system.frames <= drawn + 3);
    let scale = if battle { aim_mouse.field_of_view } else { 1.0 } * stretch;
    let wanted_fovy = match top_lens && scale != 1.0 && scale.is_finite() && scale > 0.0 {
        true => 2.0 * ((given_fovy * 0.5).tan() * scale).atan(),
        false => given_fovy,
    };
    let wanted_fovy = if wanted_fovy.is_finite() && wanted_fovy > 0.0 { wanted_fovy } else { given_fovy };
    let half_width = (given_fovy * 0.5).tan() * given;
    if half_width.is_finite() && half_width > 0.0 {
        aim_mouse.half_width = half_width;
    }
    match kept {
        Some(index) => aim_mouse.lenses[index] = (lens, given, wanted, given_fovy, wanted_fovy),
        None => aim_mouse.lenses.push((lens, given, wanted, given_fovy, wanted_fovy)),
    }
    // a lens first seen has its projection built again too: one a state
    // loaded may hold a projection built at another width
    if wanted != aspect || wanted_fovy != fovy || kept.is_none() {
        system.memory.write_bytes(lens + LENS_ASPECT, &wanted.to_le_bytes());
        system.memory.write_bytes(lens + LENS_FOVY, &wanted_fovy.to_le_bytes());
        let flags = read_word(system, camera + 8) & !4;
        system.memory.write_bytes(camera + 8, &flags.to_le_bytes());
    }
}

/// how many times narrower the sprite batch about to be flushed is drawn,
/// so it shows the right shape on a top screen widen times wider: widen for
/// a context drawing the top screen, 1 for the bottom or one not seen
/// starting a pass.
fn widening(system: &System) -> f32 {
    let Some(aim_mouse) = &system.aim_mouse else { return 1.0 };
    let batch = system.cpu.regs[0];
    match aim_mouse.screens.iter().find(|&&(context, _)| context == batch) {
        Some(&(_, 0)) => aim_mouse.widen,
        _ => 1.0,
    }
}

/// The Chapter 18 characters' camera aim takes native touch input even
/// when the ordinary player-aim check rejects it. Use the camera's current
/// target to pick its aim object, including when the player changes bodies.
fn chapter_18_camera_aim(system: &mut System, aim: u32, camera: u32) -> bool {
    if camera == 0 {
        return false;
    }
    let target_kind = read_word(system, camera + 0x9C);
    if target_kind == 0 || !matches!(read_word(system, target_kind + 0x20) as u16, 0x320..=0x322) {
        return false;
    }
    let target = read_word(system, camera + 0xA0);
    target != 0 && read_word(system, target + 0x28) == aim
}

/// Whether the captured mouse controls this ground controller. Ownership
/// is recorded before the game folds camera availability into +0xD5.
fn mouse_on_ground(system: &mut System, aim: u32) -> bool {
    if !system.aim_mouse.as_ref().is_some_and(|mouse| mouse.captured && mouse.local_aim == Some(aim)) {
        return false;
    }
    let mut ground = [0u8];
    system.memory.read_bytes(aim + 0x81, &mut ground);
    ground[0] != 0
}

/// on the ground, shrinks the box to its middle point, so that any movement
/// of the reticle is past it and turns the camera.
fn close_box(system: &mut System) {
    if !mouse_on_ground(system, system.cpu.regs[4]) {
        return;
    }
    let regs = &mut system.cpu.vfp.regs;
    let x = (f32::from_bits(regs[0]) + f32::from_bits(regs[1])) * 0.5;
    let y = (f32::from_bits(regs[2]) + f32::from_bits(regs[3])) * 0.5;
    regs[0] = x.to_bits();
    regs[1] = x.to_bits();
    regs[2] = y.to_bits();
    regs[3] = y.to_bits();
}

/// with the reticle held in the middle, lets the ground camera look as far
/// up and down as the reticle reached in its box, see CAPTURED_PITCH_REACH.
fn widen_pitch(system: &mut System) {
    if !mouse_on_ground(system, system.cpu.regs[6]) {
        return;
    }
    let regs = &mut system.cpu.vfp.regs;
    let down = f32::from_bits(regs[18]) + CAPTURED_PITCH_REACH;
    let up = f32::from_bits(regs[19]) - CAPTURED_PITCH_REACH;
    regs[18] = down.to_bits();
    regs[19] = up.to_bits();
}

/// on the ground, puts the camera land_camera_distance times as far from
/// Pit as the game would: the distance is worked out again every frame,
/// so scaling it here never builds up, and the game's own easing of it
/// (for a dash or a zoom) carries on around the new length.
fn pull_back_land_camera(system: &mut System) {
    let Some(scale) = system.aim_mouse.as_mut().map(|mouse| {
        mouse.pulled_back = None;
        mouse.land_camera_distance
    }) else {
        return;
    };
    if scale == 1.0 || !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let aim = system.cpu.regs[10];
    if aim == 0 || !AIM_VTABLES.contains(&read_code(system, aim)) {
        return;
    }
    let mut ground = [0u8];
    system.memory.read_bytes(aim + 0x81, &mut ground);
    if ground[0] == 0 {
        return;
    }
    let distance = f32::from_bits(system.cpu.vfp.regs[0]) * scale;
    system.cpu.vfp.regs[0] = distance.to_bits();
    if let Some(mouse) = &mut system.aim_mouse {
        mouse.pulled_back = Some((system.cpu.regs[4], scale));
    }
}

/// when collision drew in a camera CAMERA_DISTANCE pulled back, divides by
/// the distance pulled back to, so the zoom the game keeps is the share
/// the collision left of it. Divided by the game's own distance, the zoom
/// carries the scale, which CAMERA_DISTANCE multiplies in again: every
/// frame against a wall, the camera went land_camera_distance times further.
fn keep_zoom_unscaled(system: &mut System) {
    let Some(mouse) = &mut system.aim_mouse else { return };
    let Some((matrix, scale)) = mouse.pulled_back.take() else { return };
    if matrix != system.cpu.regs[4] {
        return;
    }
    let distance = f32::from_bits(system.cpu.vfp.regs[2]) * scale;
    system.cpu.vfp.regs[2] = distance.to_bits();
}

/// adds what the mouse moved to the local player's aim delta, divided by
/// the time the step covers since the delta is a speed, and Stick Aim's
/// and Gyro Aim's speed as it is.
fn add_delta(system: &mut System) {
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    let aim = system.cpu.regs[4];
    if aim_mouse.local_aim != Some(aim) {
        return;
    }
    let [dx, dy] = std::mem::take(&mut aim_mouse.pending);
    let (widen, half_width) = (aim_mouse.widen, aim_mouse.half_width);
    let stretch = aim_mouse.top_size().stretch();
    let mut ground = [0u8];
    system.memory.read_bytes(aim + 0x81, &mut ground);
    let ground = ground[0] != 0;
    let sensitivity = aim_mouse.sensitivity[ground as usize];
    // Stick Aim and Gyro Aim are already a speed, in reticle pixels a second
    let [turn_x, turn_y] = aim_mouse.analog.turning(ground).map(|degrees| degrees * pixels_per_degree(half_width));
    // on a wider top screen the mouse moves as far: in the air the reticle
    // as far across the window, on the ground the camera by as many degrees,
    // where the game turns by the reticle's share of the view's width
    let widened = |dx: f32| match (widen == 1.0, ground) {
        (true, _) => dx,
        (false, true) => dx * half_width.atan() / (half_width * widen).atan(),
        (false, false) => dx / widen,
    };
    let vertical = |dy: f32| match (stretch == 1.0, ground) {
        (true, _) => dy,
        (false, true) => {
            let half_height = half_width / TOP_ASPECT;
            dy * half_height.atan() / (half_height * stretch).atan()
        }
        (false, false) => dy / stretch,
    };
    let (dx, dy) = (widened(dx * sensitivity), vertical(dy * sensitivity));
    let dt = f32::from_bits(system.cpu.vfp.regs[16]);
    if dt <= 0.0 {
        return;
    }
    let out = system.cpu.regs[13] + 8;
    let mut delta = [0u8; 8];
    system.memory.read_bytes(out, &mut delta);
    let x = f32::from_le_bytes(delta[0..4].try_into().unwrap()) + dx / dt + widened(turn_x);
    let y = f32::from_le_bytes(delta[4..8].try_into().unwrap()) + dy / dt + vertical(turn_y);
    delta[0..4].copy_from_slice(&x.to_le_bytes());
    delta[4..8].copy_from_slice(&y.to_le_bytes());
    system.memory.write_bytes(out, &delta);
}

/// Uses the same command bits as releasing the vehicle touch controls.
/// The native panel hit-test enables these when +0xF0 has finished showing
/// the vehicle controls and the panel's input-disable flag is clear.
fn vehicle_command(system: &mut System) {
    let object = system.cpu.regs[0];
    let panel = read_word(system, object + 0x140) + POWER_PANEL;
    let flags = read_word(system, panel);
    let shown = f32::from_bits(read_word(system, panel + 0xF0));
    let available = system.cpu.regs[1] == 0 && flags & 0x0010_0000 == 0 && shown >= f32::from_bits(0x3F7E_FEFF);
    let Some(mouse) = &mut system.aim_mouse else { return };
    mouse.vehicle_available = available.then_some(system.frames);
    let requested = mouse.vehicle_requested.take().filter(|&(frame, _)| system.frames <= frame + 3);
    if let Some((_, command)) = requested.filter(|_| available) {
        let command = read_word(system, panel + POWER_COMMAND) | command;
        system.memory.write_bytes(panel + POWER_COMMAND, &command.to_le_bytes());
    }
}

/// asks the battle UI to use the current power, when the power key was
/// pressed, with the word its update, 0x00A17A10, writes for a touch of the
/// middle box, and only when a touch would ask for it.
fn power_command(system: &mut System) {
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    let requested = aim_mouse.power_requested.take().is_some_and(|pressed| system.frames <= pressed + 3);
    if !requested || system.cpu.regs[1] != 0 {
        return;
    }
    let object = system.cpu.regs[0];
    let panel = read_word(system, object + 0x140) + POWER_PANEL;
    if special_command(system, panel) {
        return;
    }
    let (locked, busy) = (read_word(system, panel), read_word(system, panel + 4));
    let (current, count) = (read_word(system, panel + CURRENT_POWER), read_word(system, panel + POWER_COUNT));
    if locked & POWERS_LOCKED != 0 || busy & POWER_PANEL_BUSY != 0 || current >= count {
        return;
    }
    let mut entry = [0u8];
    system.memory.read_bytes(panel + POWER_LIST + current, &mut entry);
    let mut power = [0u8; 6];
    system.memory.read_bytes(panel + entry[0] as u32 * 8 + 0x11C, &mut power);
    let (uses, id, unusable) = (power[0] as i8, u16::from_le_bytes([power[2], power[3]]), power[5]);
    if uses <= 0 || unusable != 0 {
        return;
    }
    let kept = read_word(system, panel + POWER_COMMAND) & POWER_COMMAND_KEPT;
    let command = kept | (id as u32) << 23 | (current & 0x3F) << 17 | 1 << 15 | 1;
    system.memory.write_bytes(panel + POWER_COMMAND, &command.to_le_bytes());
}

/// in an Air Battle, uses the first special attack orb as touching it does,
/// when one is shown; false when there is none and a power may be asked for.
fn special_command(system: &mut System, panel: u32) -> bool {
    let orbs = f32::from_bits(read_word(system, panel + SPECIAL_ORBS)) as i32;
    let (flags, held) = (read_word(system, panel), read_word(system, panel + 4));
    if orbs <= 0 || flags & PANEL_OFF != 0 || held & ORBS_HIDDEN != 0 {
        return false;
    }
    let command = read_word(system, panel + POWER_COMMAND) | SPECIAL_COMMAND;
    system.memory.write_bytes(panel + POWER_COMMAND, &command.to_le_bytes());
    true
}

/// a key pressed on the pause screen gives the keys the menu back, and
/// lights the option a hover took the light off, using the key up if it
/// would move or use the option. the screen opening does as well, before
/// the mouse moves over it.
fn pause_key(system: &mut System) {
    let pause = system.cpu.regs[9];
    pause_settings::update(system, pause);
    if system.aim_mouse.as_ref().is_some_and(|aim_mouse| aim_mouse.pause_settings.waiting()) {
        // the key is not the menu's while a Row waits for a new value
        system.cpu.regs[5] = u32::MAX;
    }
    let key = system.cpu.regs[5] as i32;
    let cursor = read_word(system, pause + PAUSE_CURSOR) as i32;
    let frame = system.frames;
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    if !aim_mouse.paused.is_some_and(|paused| frame <= paused + 3) {
        aim_mouse.mouse_mode = false;
        aim_mouse.cleared = None;
    }
    aim_mouse.paused = Some(frame);
    if key == -1 {
        return;
    }
    aim_mouse.mouse_mode = false;
    let Some(option) = aim_mouse.cleared.take() else { return };
    if cursor == -1 {
        system.memory.write_bytes(pause + PAUSE_CURSOR, &option.to_le_bytes());
        if CURSOR_KEYS.contains(&key) {
            system.cpu.regs[5] = u32::MAX;
        }
    }
}

/// Control Configuration's scheme as the Action Bindings need it, in the
/// save before the game applies it: an older save's face buttons, or any
/// chosen since, become the Circle Pad and the touch screen.
fn apply_circle_pad(system: &mut System) {
    if !system.aim_mouse.as_ref().is_some_and(|aim_mouse| aim_mouse.circle_pad_only) {
        return;
    }
    let save = read_fixed(system, SAVE);
    if save == 0 || !system.memory.is_writable(save + MOVE_WITH, 1) {
        return;
    }
    let mut moving = [0u8];
    system.memory.read_bytes(save + MOVE_WITH, &mut moving);
    system.memory.write_bytes(save + MOVE_WITH, &[moving[0] | MOVE_WITH_CIRCLE_PAD]);
    let aiming = read_word(system, save + AIM_WITH) & !AIM_WITH_BITS;
    system.memory.write_bytes(save + AIM_WITH, &aiming.to_le_bytes());
}

/// a save that already moves Pit with the face buttons, or aims some other
/// way than the touch screen, has its controls applied again in a battle:
/// the frame's input fold first calls 0x002EEF10(controls), which comes
/// back here, where the fold's own r0 and lr are put back. apply_circle_pad
/// turns the save's choice into the Circle Pad's as it starts, so this
/// happens once.
fn reapply_circle_pad(system: &mut System) {
    let frame = system.frames;
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    if let Some([r0, lr]) = aim_mouse.controls_call.take() {
        (system.cpu.regs[0], system.cpu.regs[14]) = (r0, lr);
        return;
    }
    if !aim_mouse.circle_pad_only || !aim_mouse.in_battle(frame) {
        return;
    }
    let save = read_fixed(system, SAVE);
    if save == 0 || !system.memory.is_readable(save + MOVE_WITH, 1) {
        return;
    }
    let mut moving = [0u8];
    system.memory.read_bytes(save + MOVE_WITH, &mut moving);
    let circle_pad = moving[0] & MOVE_WITH_CIRCLE_PAD != 0 && read_word(system, save + AIM_WITH) & AIM_WITH_BITS == 0;
    let global = read_fixed(system, CONTROLS);
    let controls = if global == 0 { 0 } else { read_word(system, global) };
    if circle_pad || controls == 0 {
        return;
    }
    // the save made the Circle Pad's here, a hook on the call's first
    // instruction not running for a pc a hook set
    apply_circle_pad(system);
    let regs = &mut system.cpu.regs;
    if let Some(aim_mouse) = &mut system.aim_mouse {
        aim_mouse.controls_call = Some([regs[0], regs[14]]);
    }
    let (back, to) = (region::game(system, INPUT_FRAME), region::game(system, APPLY_CONTROLS));
    let regs = &mut system.cpu.regs;
    regs[0] = controls;
    regs[14] = back;
    regs[15] = to;
}

/// on Step 1 of the pause screen's Control Configuration, the face buttons
/// card is not picked: keys or a touch that pick it find the Circle Pad
/// picked again before the page next looks, so it is never used.
fn keep_circle_pad_choice(system: &mut System) {
    if !system.aim_mouse.as_ref().is_some_and(|aim_mouse| aim_mouse.circle_pad_only) {
        return;
    }
    let pause = system.cpu.regs[9];
    let (state, page, next) = (read_word(system, pause + PAUSE_STATE), read_word(system, pause + OPTIONS_PAGE), read_word(system, pause + OPTIONS_PAGE_NEXT));
    if state == 7 && page == MOVE_CHOICE_PAGE && next == page && read_word(system, pause + PAUSE_CURSOR) == FACE_BUTTONS_CHOICE {
        system.memory.write_bytes(pause + PAUSE_CURSOR, &1u32.to_le_bytes());
    }
}

/// gives the pause screen's main page or a page of Options the mouse over
/// it as a touch that is held there, not one that began now, which lights
/// the option under it without using it. off the menu, nothing is lit. a
/// real touch, a key last, or the page of Options whose touches drag what
/// they hold, it gets as it is, and a slider is not set: Volume's row is
/// lit from left of it, Reticle/Camera's are as off the menu.
fn hover_pause(system: &mut System) {
    let pause = system.cpu.regs[9];
    let (state, page, next) = (read_word(system, pause + PAUSE_STATE), read_word(system, pause + OPTIONS_PAGE), read_word(system, pause + OPTIONS_PAGE_NEXT));
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    let options = state == 7 && page == next;
    if !aim_mouse.menu_hover || !aim_mouse.mouse_mode || system.cpu.regs[8] != 0 || !(state == 2 || options && page != OPTIONS_DRAG_PAGE) {
        return;
    }
    let pointer = aim_mouse.pointer.map(|(x, y)| (x as i32, y as i32));
    let pointer = match pointer {
        Some((_, y)) if options && page == CAMERA_PAGE && y < CAMERA_SLIDERS_BELOW => None,
        Some((x, _)) if options && page == MOVE_CHOICE_PAGE && aim_mouse.circle_pad_only && x >= FACE_BUTTONS_FROM_X => None,
        Some((x, y)) if options && page == VOLUME_PAGE && VOLUME_SLIDERS.contains(&x) => Some((VOLUME_SLIDERS.start() - 1, y)),
        pointer => pointer,
    };
    let Some((x, y)) = pointer else {
        clear_pause_cursor(system, pause);
        return;
    };
    let regs = &mut system.cpu.regs;
    let touch = [regs[6], regs[7], regs[8], system.cpu.vfp.regs[16]];
    aim_mouse.hovering = Some(Hovering { touch, looked: false, found: false });
    regs[6] = 0;
    regs[7] = x as u32;
    regs[8] = 1;
    system.cpu.vfp.regs[16] = y as u32;
}

/// after the pause screen took a hover: the real touch back for what comes
/// after, and the light off if the page looked for an option under the
/// mouse and found none.
fn hovered_pause(system: &mut System) {
    let Some(hovering) = system.aim_mouse.as_mut().and_then(|aim_mouse| aim_mouse.hovering.take()) else { return };
    let [r6, r7, r8, s16] = hovering.touch;
    (system.cpu.regs[6], system.cpu.regs[7], system.cpu.regs[8]) = (r6, r7, r8);
    system.cpu.vfp.regs[16] = s16;
    if hovering.looked && !hovering.found {
        clear_pause_cursor(system, system.cpu.regs[9]);
    }
}

/// lights none of the pause screen's options, keeping the one lit for a key.
fn clear_pause_cursor(system: &mut System, pause: u32) {
    let cursor = read_word(system, pause + PAUSE_CURSOR);
    if cursor as i32 == -1 {
        return;
    }
    system.memory.write_bytes(pause + PAUSE_CURSOR, &u32::MAX.to_le_bytes());
    if let Some(aim_mouse) = &mut system.aim_mouse {
        aim_mouse.cleared = Some(cursor);
    }
}

/// lights the dialog's button under the mouse, none off them, as a key
/// moving to it would, but for the sound when it is none. a touch that began
/// now, or a key, it gets as it is, and a key gives the keys the dialog back.
fn hover_dialog(system: &mut System) {
    let (dialog, sp) = (system.cpu.regs[4], system.cpu.regs[13]);
    let mut input = [0u8; 0xB];
    system.memory.read_bytes(sp, &mut input);
    let (began, key) = (input[9] != 0, input[10] as i8);
    let count = (read_word(system, dialog + DIALOG_BUTTON_COUNT) as i32).clamp(0, 8) as u32;
    let mut boxes = [0u8; 8 * 8];
    system.memory.read_bytes(dialog + DIALOG_BUTTONS, &mut boxes[..count as usize * 8]);
    let cursor = read_word(system, dialog + DIALOG_CURSOR) as i32;
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    aim_mouse.transform.set_dialog_cleared(false);
    if key != -1 {
        aim_mouse.mouse_mode = false;
    }
    if !aim_mouse.menu_hover || !aim_mouse.mouse_mode || began || count == 0 {
        return;
    }
    let under = aim_mouse.pointer.and_then(|(x, y)| {
        let (x, y) = (x as i32, y as i32);
        boxes.as_chunks::<8>().0[..count as usize].iter().position(|button| {
            let edge = |at: usize| i16::from_le_bytes([button[at], button[at + 1]]) as i32;
            (edge(0)..=edge(2)).contains(&x) && (edge(4)..=edge(6)).contains(&y)
        })
    });
    let option = under.map_or(-1, |under| under as i32);
    if option != cursor {
        aim_mouse.transform.set_dialog_cleared(option == -1);
        system.memory.write_bytes(dialog + DIALOG_CURSOR, &option.to_le_bytes());
    }
}

/// draws the portraits and then the narration's line on the top screen as
/// well: the game's own drawing of them, each called here as if the pass
/// called it. back here after each, everything is put back, and once both
/// are drawn the pass goes on.
fn top_screen_extras(system: &mut System) {
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    aim_mouse.battle_drawn = Some(system.frames);
    if aim_mouse.saved.is_none() {
        aim_mouse.extras_pass = aim_mouse.extras_pass.wrapping_add(1);
        log::trace!("battle extras pass {} frame {} context {:08X}, recordings {:?}", aim_mouse.extras_pass, system.frames, system.cpu.regs[4], aim_mouse.recorded.map(|kept| kept.map(|kept| (kept.pass, kept.call.regs[1]))));
        // This pass keeps its own UI context in r4, even without a score.
        // Do not reuse a context from another scene or a loaded state.
        aim_mouse.context = Some(system.cpu.regs[4]);
    }
    if let Some(back) = aim_mouse.saved.take() {
        system.cpu.regs = back.regs;
        system.cpu.cpsr = back.cpsr;
        system.cpu.vfp.regs = back.vfp;
        put_back(system, &back.moved);
        if matches!(back.drawing, Drawing::Mirrored(_)) {
            if let Some(context) = context(system) {
                dirty_material(system, context);
                if system.aim_mouse.as_mut().is_some_and(|aim_mouse| aim_mouse.faded_constant.take().is_some()) {
                    let flags = read_word(system, context + 0x50) | CONSTANT_CHANGED;
                    system.memory.write_bytes(context + 0x50, &flags.to_le_bytes());
                }
            }
        }
        let next = match back.drawing {
            Drawing::Portraits => 0,
            Drawing::Mirrored(index) => index + 1,
            Drawing::Narration
            | Drawing::PauseMenu(_)
            | Drawing::Cauldron(_)
            | Drawing::CauldronRing
            | Drawing::MenuTop(_)
            | Drawing::BottomControls(_)
            | Drawing::MenuClip(_)
            | Drawing::CauldronCursor(_)
            | Drawing::Viewport(_)
            | Drawing::Menu(..) => return,
        };
        if !start_mirrored(system, next) {
            start_narration(system);
        }
        return;
    }
    if !start_portraits(system) && !start_mirrored(system, 0) {
        start_narration(system);
    }
}

/// keeps what the bottom pass gives a mirrored element's call, for the top
/// pass to make it again.
fn record(system: &mut System, site: u32) {
    if drawing(system).is_some() { return; }
    let Some(index) = MIRRORED.iter().position(|mirrored| mirrored.site == site) else { return };
    let recorded = if index == QUIT { Some(quit_call(system)) } else { recorded_call(system, site) };
    let Some(recorded) = recorded else { return };
    let bounds = if index == ILLUSTRATION { illustration_bounds(system, recorded.regs[0]) } else { None };
    let material = [0, 1, 2, 3].map(|word| read_word(system, recorded.regs[1] + 0xEC + word * 4));
    if let Some(aim_mouse) = &mut system.aim_mouse {
        if index == QUIT { aim_mouse.quit_seen = Some(system.frames); }
        aim_mouse.recorded[index] = Some(MirroredCall { call: recorded, pass: aim_mouse.extras_pass, bounds, material });
    }
}

/// Up to four illustration slots: image id/flags, x/y, UV offset, width/
/// height, scale and alpha. Fit their union, rather than the 320-pixel band,
/// so a narrow picture such as the blue Hewdraw stays legible.
fn illustration_bounds(system: &mut System, ui: u32) -> Option<UiBox> {
    let mask = read_word(system, ui + 0x200);
    let mut bounds = UiBox { min: [f32::MAX; 2], max: [f32::MIN; 2] };
    for slot in 0..4 {
        if mask & (1 << slot) == 0 { continue; }
        let at = ui + 0x204 + slot * 0x24;
        let x = f32::from_bits(read_word(system, at + 4));
        let y = f32::from_bits(read_word(system, at + 8));
        let scale = f32::from_bits(read_word(system, at + 0x1C));
        let width = f32::from_bits(read_word(system, at + 0x14)) * scale;
        let height = f32::from_bits(read_word(system, at + 0x18)) * scale;
        let image = UiBox { min: [x, y], max: [x + width, y + height] };
        if !image.valid() { return None; }
        for axis in 0..2 {
            bounds.min[axis] = bounds.min[axis].min(image.min[axis]);
            bounds.max[axis] = bounds.max[axis].max(image.max[axis]);
        }
    }
    bounds.valid().then_some(bounds)
}

/// the call that draws Quit, made from QUIT_SITE: the bottom UI and the
/// 2D context, fully faded in.
fn quit_call(system: &mut System) -> Recorded {
    let ui = system.cpu.regs[4];
    system.memory.write_bytes(ui + QUIT_FADE, &1.0f32.to_le_bytes());
    let regs = &system.cpu.regs;
    let mut floats = [0; 8];
    floats[0] = 1.0f32.to_bits();
    Recorded { target: DRAW_QUIT, regs: [regs[4], regs[6], 0, 0], floats, matrices: None }
}

/// the call the bl at site is about to make, and what it is given.
fn recorded_call(system: &mut System, site: u32) -> Option<Recorded> {
    let site = region::game(system, site);
    let mut word = [0u8; 4];
    system.memory.read_bytes(site, &mut word);
    let word = u32::from_le_bytes(word);
    // a bl: its target is 8 past it and the offset in words. one whose
    // condition fails makes no call, what the registers hold is not for it
    if word >> 24 & 0x0F != 0x0B || !zakuro_cpu::psr::check_condition(word >> 28, &system.cpu.cpsr) {
        return None;
    }
    let offset = ((word << 8) as i32 >> 6) as u32;
    let target = region::usa(system, site.wrapping_add(8).wrapping_add(offset));
    let cpu = &system.cpu;
    Some(Recorded {
        target,
        regs: [cpu.regs[0], cpu.regs[1], cpu.regs[2], cpu.regs[3]],
        floats: cpu.vfp.regs[..8].try_into().unwrap(),
        matrices: None,
    })
}

/// draws the pause menu, or a dialog over it, on the top screen as well,
/// each call the last bottom pass made that comes here made again in turn,
/// everything put back after each.
fn top_screen_pause_menu(system: &mut System, place: u32) {
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    let mut next = 0;
    if let Some(back) = aim_mouse.saved.take() {
        system.cpu.regs = back.regs;
        system.cpu.cpsr = back.cpsr;
        system.cpu.vfp.regs = back.vfp;
        let Drawing::PauseMenu(index) = back.drawing else { return };
        next = index + 1;
    }
    let Some(index) = (next..ScreenTransform::pause_calls().len())
        .find(|&index| ScreenTransform::pause_call(index).place == place && aim_mouse.transform.has(index))
    else {
        return;
    };
    let Some(recorded) = aim_mouse.transform.take(index) else { return };
    aim_mouse.transform.mark_drawn(system.frames, index);
    // left on the bottom screen, Dual Screen Mode's or ZAKURO_PAUSE_TOP=0's, it is
    // still shown: the battle is paused and the mouse let go to touch it there
    if !aim_mouse.pause_on_top {
        return;
    }
    // the Midstage Loading's words come through the dialogs' text calls,
    // placed by its own Midstage Progress rule; the bottom pass draws them
    // once more after the top's last loading pass, still the loading's
    let loading = place == DIALOG_TEXT && (aim_mouse.loading_pass || aim_mouse.transform.loading_shown(system.frames));
    let screen = if loading { Screen::MidstageLoading } else { ScreenTransform::pause_screen(index) };
    if loading {
        aim_mouse.transform.mark_active(Screen::MidstageLoading, system.frames);
    }
    let layout = aim_mouse.transform.screen_layout(screen, system.frames, aim_mouse.widen);
    let panel = if loading { layout.place(LoadingRole::Progress) } else { layout.place(QuadRole::Center) };
    // a hidden panel takes the dialog's words with it
    if matches!(screen, Screen::RetreatDialog | Screen::MidstageLoading) && place == DIALOG_TEXT && panel.is_none() {
        return top_screen_pause_menu(system, place);
    }
    call_here(system, recorded.target, recorded.regs[0], recorded.regs[1], Drawing::PauseMenu(index), Vec::new());
    system.cpu.regs[2] = recorded.regs[2];
    system.cpu.regs[3] = recorded.regs[3];
    system.cpu.vfp.regs[..8].copy_from_slice(&recorded.floats);
    if let (Some(mut matrices), Some(panel)) = (recorded.matrices, panel) {
        place_projection(&mut matrices, panel, 320.0);
        // below the stack the call starts with, put back after it
        let at = system.cpu.regs[13] - 0x70;
        let bytes: Vec<u8> = matrices.iter().flat_map(|word| word.to_le_bytes()).collect();
        system.memory.write_bytes(at, &bytes);
        system.cpu.regs[1] = at;
        system.cpu.regs[2] = at + 0x40;
        system.cpu.regs[13] = at;
    }
}

/// makes a screen's projection, source_width across (320 the bottom's,
/// the dialogs' words', 400 the top's), draw where a placement puts it on
/// the top screen. its first row turns the screen's y into -y/120 + 1 and
/// its second its x into -x/(source_width/2) + 1 (the screens lie on their
/// side); the top's 400 across are -x/200 + 1. for a placement x' = a x +
/// b, y' = c y + d, each row becomes itself scaled, plus the w row's part
/// that moves it.
fn place_projection(matrices: &mut [u32], place: Placement, source_width: f32) {
    let [b, d] = place.map_point([0.0, 0.0]);
    let [one_x, one_y] = place.map_point([1.0, 1.0]);
    let (a, c) = (one_x - b, one_y - d);
    let half = source_width * 0.5;
    let w: [f32; 4] = std::array::from_fn(|column| f32::from_bits(matrices[12 + column]));
    for (row, scale, shift) in [(0, c, 1.0 - c - d / 120.0), (1, a * half / 200.0, 1.0 - (half * a + b) / 200.0)] {
        for column in 0..4 {
            let value = f32::from_bits(matrices[row * 4 + column]) * scale + w[column] * shift;
            matrices[row * 4 + column] = value.to_bits();
        }
    }
}

/// at a camera call of the top's text (HINT_CAMERA) while the Fiend's
/// Cauldron's hint is drawn: the projection in r1 gets the Hint placement
/// (none, hidden, draws it nowhere), put back once the call has copied it. the
/// text is in the top screen's 400 as drawn, the game's own screen
/// squeezed into its middle when it is shown wider.
fn cauldron_hint(system: &mut System, pc: u32) {
    let caller = region::usa(system, system.cpu.regs[14]);
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    if let Some((at, old)) = aim_mouse.hint_back.take() {
        system.memory.write_bytes(at, &old);
    }
    let from_text = HINT_CAMERA.iter().any(|&site| caller == site + 4);
    if pc != CAMERA_CALL || !from_text || !aim_mouse.menu_top.cauldron_font {
        return;
    }
    let widen = aim_mouse.widen;
    let hint = aim_mouse.transform.cauldron_layout(system.frames).and_then(|layout| layout.place(CauldronRole::Hint));
    let place = match hint {
        Some(hint) => {
            let [x, y, width, height] = hint.from;
            Placement { from: [200.0 + (x - 200.0) / widen, y, width / widen, height], to: hint.to }
        }
        None => Placement { from: [0.0, 0.0, 400.0, 240.0], to: [-1000.0, -1000.0, 0.001, 0.001] },
    };
    let at = system.cpu.regs[1];
    let mut old = [0u8; 64];
    system.memory.read_bytes(at, &mut old);
    let mut matrix: Vec<u32> = old.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    place_projection(&mut matrix, place, 400.0);
    let bytes: Vec<u8> = matrix.iter().flat_map(|word| word.to_le_bytes()).collect();
    system.memory.write_bytes(at, &bytes);
    system.aim_mouse.as_mut().unwrap().hint_back = Some((at, old));
}

/// draws the Fiend's Cauldron's bottom screen on the top screen as well,
/// over the top's 3D and under its 2D: the bottom's scene drawing the last
/// bottom pass made, called here for its bar, the bar's dial, Back and then
/// the rest, each in its place (the ring was drawn before the top's 3D),
/// then the top picture's intensity panel, over the pot, and its hearts
/// box, and last the top's fade over all of it (see top_fade), each
/// stopped once its layers are drawn (see cauldron_drawn). back here
/// after each, everything is put back, as it is for the top's picture first.
fn top_screen_cauldron(system: &mut System) {
    let top = system.cpu.regs[4];
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    let next = match aim_mouse.saved.take_if(|saved| matches!(saved.drawing, Drawing::Cauldron(_))) {
        Some(back) => {
            system.cpu.regs = back.regs;
            system.cpu.cpsr = back.cpsr;
            system.cpu.vfp.regs = back.vfp;
            let Drawing::Cauldron(part) = back.drawing else { return };
            if part == 0 {
                // the panel's viewport and camera are set: its 3D, with
                // the same changes
                let scene = read_word(system, top + 0x40);
                call_here(system, TOP_SCENE_3D_DRAW, top, scene, Drawing::Cauldron(1), back.moved);
                return;
            }
            if matches!(part, CAULDRON_FADE_SETUP | CAULDRON_HEARTS_SETUP | CAULDRON_SHADING_SETUP | CAULDRON_PICTURE_SETUP) {
                let scene = read_word(system, top + 0x40);
                call_here(system, TOP_SCENE_3D_DRAW, top, scene, Drawing::Cauldron(part + 1), back.moved);
                return;
            }
            put_back(system, &back.moved);
            if part == CAULDRON_SHADING_DRAW {
                if let Some((layout, _)) = cauldron_scenes(system, top) {
                    if let Some(place) = layout.place(CauldronRole::Top) {
                        if top_part(system, top, place, false, |name| name == TOP_PICTURE_ART, &[], Drawing::Cauldron(CAULDRON_PICTURE_SETUP)) {
                            return;
                        }
                    }
                }
                2
            } else if part == CAULDRON_PICTURE_DRAW {
                2
            } else if part == 1 {
                // the panel over the pot, then the hearts box
                top_hearts(system, top);
                return;
            } else if part == CAULDRON_HEARTS_DRAW {
                // then the fade over everything
                top_fade(system, top);
                return;
            } else if part == CAULDRON_FADE_DRAW {
                return;
            } else {
                part + 1
            }
        }
        None => {
            let top_moved = std::mem::take(&mut aim_mouse.top_moved);
            let top_projection = aim_mouse.top_projection.take();
            if let Some((viewport, _)) = aim_mouse.top_viewport.take() {
                system.memory.write_bytes(top + 0x44, &viewport);
            }
            put_back(system, &top_moved);
            if let Some((at, projection, _)) = top_projection {
                system.memory.write_bytes(at, &projection);
            }
            if let Some((layout, _)) = cauldron_scenes(system, top) {
                if let Some(place) = layout.place(CauldronRole::PictureShading) {
                    if top_part(system, top, place, false, |name| name == TOP_PICTURE_SHADING, &[], Drawing::Cauldron(CAULDRON_SHADING_SETUP)) {
                        return;
                    }
                }
                if let Some(place) = layout.place(CauldronRole::Top) {
                    if top_part(system, top, place, false, |name| name == TOP_PICTURE_ART, &[], Drawing::Cauldron(CAULDRON_PICTURE_SETUP)) {
                        return;
                    }
                }
            }
            2
        }
    };
    let Some((layout, bottom)) = cauldron_scenes(system, top) else { return };
    // each of the bottom's parts shown, from the bar on, with its group of
    // CAULDRON_PARTS
    const BOTTOM_PARTS: [(CauldronRole, usize); 5] = [
        (CauldronRole::Bar, 0),
        (CauldronRole::Dial, 0),
        (CauldronRole::Back, 1),
        (CauldronRole::MoveOut, 2),
        (CauldronRole::Rest, CAULDRON_REST),
    ];
    let Some((next, role, place, group)) = (next..BOTTOM_PARTS.len() + 2).find_map(|next| {
        let (role, group) = BOTTOM_PARTS[next - 2];
        layout.place(role).map(|place| (next, role, place, group))
    }) else {
        // the panel last, so the intensity it names shows over the pot,
        // then the hearts box and the fade
        match layout.place(CauldronRole::Panel) {
            Some(panel) => top_panel(system, top, panel),
            None => top_hearts(system, top),
        }
        return;
    };
    // the "Not enough hearts" tag hangs under the dial and goes with it
    replay_cauldron_part(system, top, bottom, place, group, role, Drawing::Cauldron(next));
}

/// before the top's scene drawing, r4, sets its viewport and draws its 3D:
/// the Cauldron's ring in its place first, then, back here, the picture's
/// viewport (top_scene_viewport).
fn top_scene_ring(system: &mut System) {
    let top = system.cpu.regs[4];
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    if let Some(back) = aim_mouse.saved.take_if(|saved| saved.drawing == Drawing::CauldronRing) {
        system.cpu.regs = back.regs;
        system.cpu.cpsr = back.cpsr;
        system.cpu.vfp.regs = back.vfp;
        put_back(system, &back.moved);
    } else if let Some((layout, bottom)) = cauldron_scenes(system, top).filter(|_| top_layer_drawn(system, top)) {
        if let Some(place) = layout.place(CauldronRole::Ring) {
            replay_cauldron_part(system, top, bottom, place, CAULDRON_RING_GROUP, CauldronRole::Ring, Drawing::CauldronRing);
            return;
        }
    }
    top_scene_viewport(system);
}

/// draws the Cauldron's bottom scene, bottom, in place on the top screen,
/// top, with only the models of group, coming back as drawing: through the
/// whole screen, moved and scaled as placed, so nothing is cut at the box's
/// edges. the rest hides the pan's model's HNKD node, which sits off the
/// bottom screen's right edge where the 3DS never shows it; cutting the rest
/// there instead clipped the hearts counter, flush with that edge. the bar
/// and the dial share their models: each draws only its own
/// mesh nodes, and the dial alone its "Not enough hearts" tag, the banner
/// and the text (see cauldron_text).
fn replay_cauldron_part(system: &mut System, top: u32, bottom: u32, place: Placement, group: usize, role: CauldronRole, drawing: Drawing) {
    let dial = role == CauldronRole::Dial;
    let place = place.whole();
    let scene = read_word(system, top + 0x40);
    let viewport = cauldron_viewport(system, top, place.to);
    let mut moved = Vec::new();
    change(system, &mut moved, bottom + 0x44, &viewport);
    // no dialog over it, the bottom pass draws those. it sets the scene's
    // camera and screen and its renderer's +0x58, which the top's 2D may
    // look at after
    change(system, &mut moved, bottom + 0x60, &[0; 4]);
    let renderer = read_word(system, scene + 4);
    for (at, len) in [(scene + 0xF4, 8), (renderer + 0x58, 4)] {
        let mut bytes = vec![0u8; len];
        system.memory.read_bytes(at, &mut bytes);
        moved.push((at, bytes));
    }
    // the part of the bottom screen shown
    let screen = read_word(system, bottom + 0x58);
    let camera = read_word(system, scene + SCENE_CAMERAS + screen * 4);
    crop_camera(system, camera, place.from, [320.0, 240.0], false, &mut moved);
    let layers = read_word(system, scene + SCENE_LAYERS);
    for layer in BOTTOM_LAYERS {
        let list = read_word(system, layers + layer * LAYER_SIZE + 4);
        if list == 0 {
            continue;
        }
        let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
        if end < start || end - start > 0x400 {
            continue;
        }
        let models: Vec<u32> = (start..end).step_by(4).map(|at| read_word(system, at)).collect();
        let kept: Vec<u32> = models
            .iter()
            .copied()
            .filter(|&model| {
                let name = model_name(system, model);
                cauldron_group(&name) == group && (!dial || name == CAULDRON_DIAL.0)
            })
            .collect();
        if kept.len() < models.len() {
            let bytes: Vec<u8> = kept.iter().flat_map(|model| model.to_le_bytes()).collect();
            change(system, &mut moved, start, &bytes);
            change(system, &mut moved, list + 0x1C, &(start + bytes.len() as u32).to_le_bytes());
        }
        for &model in &kept {
            if group == CAULDRON_REST && model_name(system, model) == CAULDRON_PAN.0 {
                show_nodes(system, &mut moved, model, |node| node != CAULDRON_PAN.1);
            }
            if model_name(system, model) == CAULDRON_DIAL.0 {
                show_nodes(system, &mut moved, model, |node| CAULDRON_DIAL.1.contains(&node) == dial);
            }
        }
    }
    if let Some(aim_mouse) = &mut system.aim_mouse {
        aim_mouse.cauldron_text_place = dial.then_some((place, 0));
    }
    call_here(system, BOTTOM_SCENE_DRAW, bottom, 0, drawing, moved);
}

/// a line of text the Fiend's Cauldron's bottom screen draws (only the
/// "Not enough hearts" tag's), its manager in r0 with the size and the
/// anchor at +0x24, in the bottom screen's pixels. the native pass keeps
/// them; a part's replay projects the anchor through its own crop, which
/// puts it on any part's box, so only the replay with the tag draws them,
/// moved and scaled by its window as its models are. whether the call was
/// taken care of here, skipped or changed.
fn cauldron_text(system: &mut System) -> bool {
    let replaying = matches!(drawing(system), Some(Drawing::Cauldron(2..CAULDRON_FADE_SETUP) | Drawing::CauldronRing));
    let at = system.cpu.regs[0] + 0x24;
    let values: [f32; 4] = std::array::from_fn(|i| f32::from_bits(read_word(system, at + i as u32 * 4)));
    let Some(aim_mouse) = &mut system.aim_mouse else { return false };
    if !replaying {
        if aim_mouse.cauldron_text_native {
            aim_mouse.cauldron_text.push(values);
        }
        return false;
    }
    let texts = &aim_mouse.cauldron_text;
    let kept = aim_mouse.cauldron_text_place.as_mut().and_then(|(place, next)| {
        *next += 1;
        texts.get(*next - 1).map(|&values| (*place, values))
    });
    let Some((place, [width, height, x, y])) = kept else {
        system.cpu.regs[15] += 4;
        return true;
    };
    let [from_x, from_y, from_width, from_height] = place.from;
    let (across, down) = (320.0 / from_width, 240.0 / from_height);
    let placed = [width * across, height * down, (x - from_x) * across, (y - from_y) * down];
    let old = values.map(f32::to_le_bytes).concat().try_into().unwrap();
    aim_mouse.menu_top.font_back = Some((at, old));
    let bytes: Vec<u8> = placed.into_iter().flat_map(f32::to_le_bytes).collect();
    system.memory.write_bytes(at, &bytes);
    true
}

/// once the Fiend's Cauldron's cursor's update, r4, has handled the keys,
/// lights what the mouse went over, as an arrow key does there: the game's
/// own setting of it, with the name below the stack, then its moving of
/// the light, back here after each.
fn light_cauldron_cursor(system: &mut System) {
    let frame = system.frames;
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    if let Some(back) = aim_mouse.saved.take_if(|saved| matches!(saved.drawing, Drawing::CauldronCursor(_))) {
        system.cpu.regs = back.regs;
        system.cpu.cpsr = back.cpsr;
        system.cpu.vfp.regs = back.vfp;
        if back.drawing == Drawing::CauldronCursor(0) {
            let cursor = system.cpu.regs[4];
            let flags = read_word(system, cursor + CAULDRON_CURSOR_FLAGS) as u8 | 0x10;
            system.memory.write_bytes(cursor + CAULDRON_CURSOR_FLAGS, &[flags]);
            call_here(system, CAULDRON_CURSOR_MOVED, cursor, 1, Drawing::CauldronCursor(1), Vec::new());
        }
        return;
    }
    if !aim_mouse.cauldron_on_top_shown(frame) || aim_mouse.saved.is_some() {
        return;
    }
    let Some(wanted) = aim_mouse.cursor_wanted.take() else { return };
    let cursor = system.cpu.regs[4];
    if read_code(system, cursor) != CAULDRON_CURSOR {
        return;
    }
    let (name, hash) = CAULDRON_CURSOR_NAMES[wanted];
    if read_word(system, cursor + CAULDRON_CURSOR_LIT) == hash {
        return;
    }
    call_here(system, SET_CAULDRON_CURSOR, cursor, 0, Drawing::CauldronCursor(0), Vec::new());
    let at = (system.cpu.regs[13] - 0x40) & !7;
    let mut record = [0u8; 0x2C];
    record[..4].copy_from_slice(&hash.to_le_bytes());
    record[4..8].copy_from_slice(&(at + 0xC).to_le_bytes());
    record[8..12].copy_from_slice(&0x20u32.to_le_bytes());
    record[12..12 + name.len()].copy_from_slice(name.as_bytes());
    system.memory.write_bytes(at, &record);
    system.cpu.regs[1] = at;
    system.cpu.regs[2] = 0;
    system.cpu.regs[3] = 0;
    system.cpu.regs[13] = at;
}

/// before a menu of MENU_SCREENS updates, the object in r0, outlines what
/// is under the mouse when it moved there, by the menu's own code as its
/// keys do, and after a click uses it as A does. the game finds what is
/// under the mouse (MENU_HIT) and its part (PART_LOOKUP), then the menu's
/// calls that outline it are made, and after a click its A. each call
/// comes back here, the CPU put back between them. off its parts what is
/// outlined stays, and keys move it from there.
fn outline_menu(system: &mut System, pc: u32) {
    let Some(index) = ScreenTransform::scripted_at_update(pc).map(menu_top::screen_of_row) else { return };
    let screen = ScreenTransform::scripted(index);
    let frame = system.frames;
    let back = system.aim_mouse.as_mut().and_then(|aim_mouse| aim_mouse.saved.take_if(|saved| matches!(saved.drawing, Drawing::Menu(..))));
    if let Some(back) = back {
        let returned = system.cpu.regs[0];
        system.cpu.regs = back.regs;
        system.cpu.cpsr = back.cpsr;
        system.cpu.vfp.regs = back.vfp;
        let Drawing::Menu(step, _) = back.drawing else { return };
        let object = system.cpu.regs[0];
        let at = (system.cpu.regs[13] - 0x40) & !7;
        match step {
            // what is under the mouse: a layer, the element's index, and
            // the element
            0 => {
                let (layer, element) = (read_word(system, at), read_word(system, at + 4));
                let part = if layer != 0 && element != u32::MAX { read_word(system, layer + LAYER_PART) } else { 0 };
                if part != 0 {
                    let key = region::game(system, PART_KEY);
                    system.memory.write_bytes(at + 0x18, &key.to_le_bytes());
                    call_here(system, PART_LOOKUP, part, at + 0x18, Drawing::Menu(1, index), Vec::new());
                    system.cpu.regs[13] = at;
                    return;
                }
                if !menu_top::accept_hit(system, None) { outline_menu(system, pc); return; }
            }
            // its part's descriptor, and the menu's calls to outline it
            1 => {
                let descriptor = if returned != 0 { read_word(system, returned + PART_DESCRIPTOR) } else { 0 };
                if descriptor != 0 {
                    let layer = read_word(system, at);
                    let found = Found { hash: read_word(system, descriptor + DESCRIPTOR_NAME), name: descriptor + DESCRIPTOR_NAME, element: read_word(system, at + 0xC), part: read_word(system, layer + LAYER_PART) };
                    if !menu_top::accept_hit(system, Some(found.hash)) { outline_menu(system, pc); return; }
                    if let Some(calls) = screen.outline.expect("a Scripted Menu has an outline")(system, object, found) {
                        if let Some(aim_mouse) = &mut system.aim_mouse {
                            aim_mouse.menu_part = Some(found);
                            aim_mouse.menu_calls = calls;
                        }
                    }
                }
            }
            _ => {}
        }
        // Queued menus apply the new outline in their update. Let that
        // run before A, especially when keys changed the hovered choice.
        if step == 2 && system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menu_calls.is_empty() && mouse.menu_click) {
            return;
        }
        next_menu_call(system, index, object, at);
        return;
    }
    let object = system.cpu.regs[0];
    if Some(read_code(system, object)) != screen.vtable() {
        return;
    }
    if screen.id == screen_transform::Screen::Idols {
        let gain = system.aim_mouse.as_ref().map_or(0.0, |mouse| mouse.idol_orbit_gain);
        idol_view::update(system, object, gain);
    }
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    let age = aim_mouse.menu_age();
    if aim_mouse.pointer.is_some() {
        log::debug!("menu update {index} frame {frame}, previous {:?}, touch {:?}, pointer {:?}, age {age}, looked {:?}, saved {}", aim_mouse.menu_screen, aim_mouse.menu_touch, aim_mouse.pointer, aim_mouse.menu_looked, aim_mouse.saved.is_some());
    }
    aim_mouse.menus_open.retain(|&(_, _, last)| frame <= last + age);
    match aim_mouse.menus_open.iter_mut().find(|(open, _, _)| *open == object) {
        Some(open) => open.2 = frame,
        None => aim_mouse.menus_open.push((object, frame, frame)),
    }
    let newest = aim_mouse.menus_open.iter().max_by_key(|&&(_, first, _)| first).map(|&(open, _, _)| open);
    if newest != Some(object) {
        return;
    }
    // what was found on another menu, or before this one went, is not here,
    // and a menu opens with its own outline, until the mouse moves
    if !aim_mouse.menu_screen.is_some_and(|(_, seen, last)| seen == object && frame <= last + age) {
        aim_mouse.menu_looked = aim_mouse.pointer.map(|pointer| (pointer, 0));
        aim_mouse.menu_part = None;
        aim_mouse.menu_click = false;
    }
    aim_mouse.menu_screen = Some((index, object, frame));
    if matches!(screen.id, Screen::Options | Screen::Controls | Screen::ReticleCamera | Screen::Other | Screen::Volume | Screen::Subtitles) {
        aim_mouse.options_navigation(system.services.hid.previous);
    }
    let at = (system.cpu.regs[13] - 0x40) & !7;
    if screen.id == screen_transform::Screen::Controls && (aim_mouse.menus_on_top || aim_mouse.bottom_controls_shown(frame)) && aim_mouse.saved.is_none() {
        let calls = generated_rows::submenus::settle(system, object);
        if !calls.is_empty() {
            let aim_mouse = system.aim_mouse.as_mut().unwrap();
            aim_mouse.menu_click = false;
            aim_mouse.menu_calls = calls;
            next_menu_call(system, index, object, at);
            return;
        }
    }
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    menu_top::refresh_hover(aim_mouse, frame);
    if !aim_mouse.menu_hover || aim_mouse.saved.is_some() || system.services.hid.input.touch.is_some()
        || aim_mouse.menu_touched.is_some_and(|last| frame <= last + age) {
        return;
    }
    if let Some((owner, last, mut wheel)) = aim_mouse.menu_wheel.take() {
        if owner == object && frame <= last + 30 {
            let steps = wheel.map(|value| value.trunc() as i32);
            for axis in 0..2 { wheel[axis] -= steps[axis] as f32; }
            aim_mouse.menu_wheel = Some((owner, last, wheel));
            if steps != [0, 0] {
                if !matches!(screen.vtable(), Some(0x00CEE1C0 | 0x00CEFCA8)) {
                    aim_mouse.menu_looked = None;
                    aim_mouse.menu_part = None;
                }
                let calls = scroll_armory(system, object, steps, at);
                system.aim_mouse.as_mut().unwrap().menu_calls = calls;
                next_menu_call(system, index, object, at);
                return;
            }
        }
    }
    if aim_mouse.menu_click {
        // what was found last, outlined first when it is not
        let Some(found) = aim_mouse.menu_part else {
            aim_mouse.menu_click = false;
            return;
        };
        let calls = screen.outline.expect("a Scripted Menu has an outline")(system, object, found).unwrap_or_default();
        if let Some(aim_mouse) = &mut system.aim_mouse {
            aim_mouse.menu_calls = calls;
        }
        next_menu_call(system, index, object, at);
        return;
    }
    // looked again while nothing was found, for a second: a part can be
    // gone from under the mouse while it moves, as a book turning
    let touch = aim_mouse.menu_touch.filter(|&(_, seen)| frame <= seen + age).map(|(touch, _)| touch);
    let (Some(touch), Some((x, y))) = (touch, aim_mouse.pointer) else { return };
    let looked = aim_mouse.menu_looked.filter(|&(pointer, _)| Some(pointer) == aim_mouse.pointer);
    if looked.is_some_and(|(_, since)| aim_mouse.menu_part.is_some() || frame > since + 60) {
        return;
    }
    if looked.is_none() {
        aim_mouse.menu_looked = Some(((x, y), frame));
    }
    // a Chapter Select Row can show a chapter the game scrolled off its
    // screen, out of its own hit test's reach: pick the Row's chapter
    if let Some(chapter) = aim_mouse.hovered_chapter_row().filter(|_| menu_top::chapter_select(index)) {
        let found = Found { hash: CHAPTER_LIST, name: chapter - 1, element: 0, part: 0 };
        aim_mouse.menu_part = Some(found);
        let calls = outline_chapter(system, object, found).unwrap_or_default();
        system.aim_mouse.as_mut().unwrap().menu_calls = calls;
        next_menu_call(system, index, object, at);
        return;
    }
    // a generated Row has no place of its own on the bottom screen, where
    // the hit test looks: the Row the pointer is over on top is it
    if let Some(found) = generated_rows::hovered(aim_mouse).filter(|_| screen.id == screen_transform::Screen::Controls) {
        aim_mouse.menu_part = Some(found);
        let calls = outline_controls(system, object, found).unwrap_or_default();
        system.aim_mouse.as_mut().unwrap().menu_calls = calls;
        next_menu_call(system, index, object, at);
        return;
    }
    aim_mouse.menu_part = None;
    // the list's hit box ends at its seventh Row, which answers for the
    // eighth: the Row outlined goes by the pointer
    let y = if aim_mouse.over_eighth_weapon() { y - EIGHTH_ROW } else { y };
    let mut record = [0u8; 0x18];
    record[0x10..0x14].copy_from_slice(&x.to_le_bytes());
    record[0x14..].copy_from_slice(&y.to_le_bytes());
    system.memory.write_bytes(at, &record);
    call_here(system, MENU_HIT, at, touch, Drawing::Menu(0, index), Vec::new());
    system.cpu.regs[2] = at + 0x10;
    system.cpu.regs[13] = at;
}

/// makes the menu's next call of those outlining what is under the mouse,
/// then, after a click, its A, coming back to its update.
fn next_menu_call(system: &mut System, index: usize, object: u32, at: u32) {
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    let activate = ScreenTransform::scripted(index).activate;
    if aim_mouse.menu_calls.is_empty() && aim_mouse.menu_click && activate == Activate::Touch {
        aim_mouse.menu_click = false;
        return;
    }
    if aim_mouse.menu_calls.is_empty() && aim_mouse.menu_click && activate == Activate::None {
        aim_mouse.menu_click = false;
        activate_armory(system, object);
        return;
    }
    let call = match aim_mouse.menu_calls.is_empty() {
        true => {
            if !std::mem::take(&mut aim_mouse.menu_click) { return; }
            let Activate::Call(function) = activate else { return };
            Some((function, [object, 0, 0]))
        }
        false => Some(aim_mouse.menu_calls.remove(0)),
    };
    let Some((function, [r0, r1, r2])) = call else { return };
    call_here(system, function, r0, r1, Drawing::Menu(2, index), Vec::new());
    system.cpu.regs[2] = r2;
    if index >= 14 { system.cpu.regs[3] = 0; }
    // the Idols and Records Lists' keys pass 1 for the scroll's fourth word
    // too, which moves the Cursor's row in view and scrolls at the edge
    if function == LIST_SCROLL && (read_code(system, r0.wrapping_sub(IDOLS_LIST)) == IDOLS || read_code(system, r0.wrapping_sub(RECORDS_LIST)) == RECORDS) { system.cpu.regs[3] = 1; }
    system.cpu.regs[13] = at;
}

/// how much wider than a screen of size pixels the camera's perspective
/// lens now is (1 for any other lens): the across share a placed drawing
/// undoes.
fn lens_widen(system: &mut System, camera: u32, size: [f32; 2]) -> f32 {
    let lens = read_word(system, camera + 4);
    let widen = match lens != 0 && read_code(system, lens) == PERSPECTIVE_LENS {
        true => f32::from_bits(read_word(system, lens + LENS_ASPECT)) * size[1] / size[0],
        false => 1.0,
    };
    if widen.is_finite() && widen > 0.0 { widen } else { 1.0 }
}

/// a camera's projection, as it is and turned to show only the part from of
/// a screen of size pixels in the whole view, when it has one kept. a lens
/// made wider than the screen's own shape (by widen_view, or saved so) has
/// a view that much wider. top is the top screen's camera, whose rows the
/// game's camera submit turns round.
fn cropped_projection(system: &mut System, camera: u32, from: [f32; 4], size: [f32; 2], top: bool) -> Option<([u8; 64], [u8; 64])> {
    if camera == 0 || read_word(system, camera + 8) & 4 == 0 {
        return None;
    }
    let widen = lens_widen(system, camera, size);
    let mut matrix = [0u8; 64];
    system.memory.read_bytes(camera + 0x6C, &mut matrix);
    let mut m: Vec<f32> = matrix.as_chunks::<4>().0.iter().map(|word| f32::from_le_bytes(*word)).collect();
    let [x, y, width, height] = from;
    let [screen_width, screen_height] = size;
    // the first row gives the view's -1..1 from the bottom of the screen
    // up, the second from its right edge to its left: each gets the
    // middle of the part and its share of the view. the top's camera
    // submit (0x00916234) builds the projection it draws with from it
    // turned back: each row's shift lands, as it is in the row, on the
    // other row, the second's going across the screen from the left and
    // the first's up it, so each middle is given scaled by its own row's
    // share over the other's (measured with crops of a known part)
    let across = 1.0 - (x + width * 0.5) * 2.0 / screen_width;
    let up = 1.0 - (y + height * 0.5) * 2.0 / screen_height;
    let lens = read_word(system, camera + 4);
    let stretch = if top {
        system.aim_mouse.as_ref().filter(|mouse| mouse.lenses.iter().any(|&(address, original, ..)| {
            lens == address && (original - TOP_ASPECT).abs() < 0.01
        })).map_or(1.0, |mouse| mouse.top_size().stretch())
    } else {
        1.0
    };
    let widen = widen * stretch;
    let (high, wide) = (height / screen_height / stretch, width / screen_width / widen);
    let up = up / stretch;
    let rows = match top {
        false => [(up, high), (across / widen, wide)],
        true => [(-across / widen * high / wide, high), (up * wide / high, wide)],
    };
    for (row, (middle, half)) in rows.into_iter().enumerate() {
        for column in 0..4 {
            m[row * 4 + column] = (m[row * 4 + column] - middle * m[12 + column]) / half;
        }
    }
    let mut part = [0u8; 64];
    part.iter_mut().zip(m.iter().flat_map(|value| value.to_le_bytes())).for_each(|(byte, value)| *byte = value);
    Some((matrix, part))
}

/// shows only the part from of a screen of size pixels through camera, its
/// projection kept in moved for put_back.
fn crop_camera(system: &mut System, camera: u32, from: [f32; 4], size: [f32; 2], top: bool, moved: &mut Vec<(u32, Vec<u8>)>) {
    let Some((matrix, part)) = cropped_projection(system, camera, from, size, top) else { return };
    moved.push((camera + 0x6C, matrix.to_vec()));
    system.memory.write_bytes(camera + 0x6C, &part);
    if let Some(aim_mouse) = &mut system.aim_mouse {
        aim_mouse.placed.push((camera + 0x6C, part));
    }
}

/// starts drawing the top picture's panel in its place: the top's scene
/// drawing's own setup called again, through the whole screen with its
/// camera moving and scaling the panel as placed, nothing of it cut, and
/// only the panel's node of the picture's models shown, then (see
/// top_screen_cauldron) its 3D, without the hint (see top_text_viewport).
fn top_panel(system: &mut System, top: u32, place: Placement) {
    top_part(system, top, place, true, |name| name == TOP_PANEL, &[], Drawing::Cauldron(0));
}

/// starts drawing the top's hearts box (TOP_HEARTS) in its Hearts
/// placement as the panel is drawn in its own, then (see
/// top_screen_cauldron) the fade; straight to the fade with none.
fn top_hearts(system: &mut System, top: u32) {
    let place = cauldron_scenes(system, top).and_then(|(layout, _)| layout.place(CauldronRole::Hearts));
    let started = place.is_some_and(|place| top_part(system, top, place, true, |name| TOP_HEARTS_NODES.contains(&name), &TOP_HEARTS, Drawing::Cauldron(CAULDRON_HEARTS_SETUP)));
    if !started {
        top_fade(system, top);
    }
}

/// starts drawing a part of the top's picture in place: the top's scene
/// drawing's own setup with the whole screen's viewport (when `whole`) or
/// the box's own clipped viewport (for pieces of the scrolling intensity
/// strip) and its camera moved and scaled as placed, the picture's nodes
/// that shown says, and of the layer's other models only those named in
/// models, all their nodes.
fn top_part(system: &mut System, top: u32, place: Placement, whole: bool, shown: fn(&str) -> bool, models: &[&str], drawing: Drawing) -> bool {
    let place = if whole { place.whole() } else { place };
    let scene = read_word(system, top + 0x40);
    let layers = read_word(system, scene + SCENE_LAYERS);
    let list = read_word(system, layers + TOP_LAYER * LAYER_SIZE + 4);
    if list == 0 {
        return false;
    }
    let mut moved = Vec::new();
    let viewport = cauldron_viewport(system, top, place.to);
    change(system, &mut moved, top + 0x44, &viewport);
    let renderer = read_word(system, scene + 4);
    for (at, len) in [(scene + 0xF4, 8), (renderer + 0x58, 4)] {
        let mut bytes = vec![0u8; len];
        system.memory.read_bytes(at, &mut bytes);
        moved.push((at, bytes));
    }
    let screen = read_word(system, top + 0x58);
    let camera = read_word(system, scene + SCENE_CAMERAS + screen * 4);
    crop_camera(system, camera, place.from, [400.0, 240.0], true, &mut moved);
    let mut kept = top_pictures(system, list);
    for &model in &kept {
        show_nodes(system, &mut moved, model, shown);
    }
    for model in top_fades(system, scene) {
        show_nodes(system, &mut moved, model, |name| name != TOP_FADE.1);
    }
    kept.extend(top_models(system, list, models));
    // the layer's other models left off
    let start = read_word(system, list + 0x18);
    let bytes: Vec<u8> = kept.iter().flat_map(|model| model.to_le_bytes()).collect();
    change(system, &mut moved, start, &bytes);
    change(system, &mut moved, list + 0x1C, &(start + bytes.len() as u32).to_le_bytes());
    call_here(system, TOP_SCENE_SETUP, top, scene, drawing, moved);
    true
}

/// starts drawing the top's fade (TOP_FADE) over all the Cauldron's parts:
/// the top's scene drawing's own setup again, with the whole screen's
/// viewport and the game's own camera, the picture's models there with all
/// their nodes hidden and the layer's others left off, then (see
/// top_screen_cauldron) its 3D, without the hint.
fn top_fade(system: &mut System, top: u32) {
    let scene = read_word(system, top + 0x40);
    if top_fades(system, scene).is_empty() {
        return;
    }
    let layers = read_word(system, scene + SCENE_LAYERS);
    let list = read_word(system, layers + TOP_LAYER * LAYER_SIZE + 4);
    let mut moved = Vec::new();
    let renderer = read_word(system, scene + 4);
    for (at, len) in [(scene + 0xF4, 8), (renderer + 0x58, 4)] {
        let mut bytes = vec![0u8; len];
        system.memory.read_bytes(at, &mut bytes);
        moved.push((at, bytes));
    }
    if list != 0 {
        let pictures = top_pictures(system, list);
        for &model in &pictures {
            show_nodes(system, &mut moved, model, |_| false);
        }
        let start = read_word(system, list + 0x18);
        let bytes: Vec<u8> = pictures.iter().flat_map(|model| model.to_le_bytes()).collect();
        change(system, &mut moved, start, &bytes);
        change(system, &mut moved, list + 0x1C, &(start + bytes.len() as u32).to_le_bytes());
    }
    call_here(system, TOP_SCENE_SETUP, top, scene, Drawing::Cauldron(CAULDRON_FADE_SETUP), moved);
}

/// the top's fade models (TOP_FADE) in the scene's fade layer.
fn top_fades(system: &mut System, scene: u32) -> Vec<u32> {
    let layers = read_word(system, scene + SCENE_LAYERS);
    let list = read_word(system, layers + TOP_FADE_LAYER * LAYER_SIZE + 4);
    if list == 0 {
        return Vec::new();
    }
    let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
    let models: Vec<u32> = (start..end.min(start + 0x400)).step_by(4).map(|at| read_word(system, at)).collect();
    models.into_iter().filter(|&model| model_name(system, model) == TOP_FADE.0).collect()
}

/// the Fiend's Cauldron's seated placements, and the bottom screen's scene
/// drawing, when it is shown on the top screen and the top's scene
/// drawing, top, is of the same scene.
fn cauldron_scenes(system: &mut System, top: u32) -> Option<(ScreenLayout, u32)> {
    let aim_mouse = system.aim_mouse.as_ref()?;
    let layout = aim_mouse.transform.cauldron_layout(system.frames).filter(|_| aim_mouse.cauldron_on_top)?;
    let bottom = aim_mouse.bottom_scene?;
    let scene = read_word(system, top + 0x40);
    (read_code(system, bottom) == BOTTOM_SCENE && read_word(system, bottom + 0x40) == scene).then_some((layout, bottom))
}

/// the top screen's viewport for a box of it, x, y, width and height in
/// pixels as shown, as the top's scene drawing, top, takes it, from its
/// own. the buffer is the screen turned, so a viewport's x and y count
/// from the screen's right and bottom edges, and a wider top screen is
/// squeezed into it.
fn viewport_bytes(system: &mut System, top: u32, view: [f32; 4]) -> Vec<u8> {
    let size = system.aim_mouse.as_ref().map_or(zakuro_gpu::TopSize::NATIVE, AimMouse::top_size);
    let [x, y, width, height] = size.guest_rect(view);
    scene_viewport_bytes(system, top, [x, y, width, height])
}

fn scene_viewport_bytes(system: &mut System, top: u32, [x, y, width, height]: [f32; 4]) -> Vec<u8> {
    let screen = [0x44, 0x48, 0x4C, 0x50].map(|at| read_word(system, top + at) as i32 as f32);
    let viewport = [screen[0] + screen[2] - x - width, screen[1] + screen[3] - y - height, width, height];
    viewport.iter().flat_map(|value| (value.round() as i32).to_le_bytes()).collect()
}

/// viewport_bytes for a box of the Cauldron's placements, which are in
/// the top screen's 400 pixels across rather than as shown.
fn cauldron_viewport(system: &mut System, top: u32, view: [f32; 4]) -> Vec<u8> {
    scene_viewport_bytes(system, top, view)
}

/// before the top's scene drawing, r4, sets its viewport and draws its 3D:
/// while the Fiend's Cauldron is shown on the top screen, the top's
/// picture goes in its box. top_screen_cauldron puts the viewport back.
fn top_scene_viewport(system: &mut System) {
    let top = system.cpu.regs[4];
    let Some((layout, _)) = cauldron_scenes(system, top) else { return };
    // the board is one of a strip of them, one for each intensity, which
    // the frame (hidden here) masks: its window is that mask, not a crop.
    // The native pass draws the parchment paper; shading and mural replay
    // in top_screen_cauldron right after.
    let picture = layout.place(CauldronRole::PicturePaper);
    // with no models in the layer it does not reach its 3D, nor
    // top_screen_cauldron
    if !top_layer_drawn(system, top) {
        return;
    }
    let scene = read_word(system, top + 0x40);
    let layers = read_word(system, scene + SCENE_LAYERS);
    let list = read_word(system, layers + TOP_LAYER * LAYER_SIZE + 4);
    let mut viewport = [0u8; 16];
    system.memory.read_bytes(top + 0x44, &mut viewport);
    // hidden, the picture keeps the whole viewport and shows none of it
    let smaller: [u8; 16] = match picture {
        Some(place) => cauldron_viewport(system, top, place.to).try_into().unwrap(),
        None => viewport,
    };
    system.memory.write_bytes(top + 0x44, &smaller);
    let mut moved = Vec::new();
    // the picture's paper alone; shading and mural replay after
    for model in top_pictures(system, list) {
        show_nodes(system, &mut moved, model, |name| picture.is_some() && name == TOP_PICTURE_PAPER);
    }
    // the fade is drawn last, through the whole screen (see top_fade), and
    // the hearts box in a place of its own (see top_hearts)
    for model in top_fades(system, scene) {
        show_nodes(system, &mut moved, model, |name| name != TOP_FADE.1);
    }
    for model in top_models(system, list, &TOP_HEARTS) {
        show_nodes(system, &mut moved, model, |_| false);
    }
    // and the part of it shown, while the viewport is the box's
    let screen = read_word(system, top + 0x58);
    let camera = read_word(system, scene + SCENE_CAMERAS + screen * 4);
    let projection = picture.and_then(|place| cropped_projection(system, camera, place.from, [400.0, 240.0], true)).map(|(matrix, part)| {
        system.memory.write_bytes(camera + 0x6C, &part);
        (camera + 0x6C, matrix, part)
    });
    if let Some(aim_mouse) = &mut system.aim_mouse {
        aim_mouse.top_viewport = Some((viewport, smaller));
        aim_mouse.top_moved = moved;
        aim_mouse.top_projection = projection;
    }
}

/// whether the top's scene drawing, top, reaches its 3D: its layer 0xB
/// has models in it.
fn top_layer_drawn(system: &mut System, top: u32) -> bool {
    let scene = read_word(system, top + 0x40);
    let layers = read_word(system, scene + SCENE_LAYERS);
    let list = read_word(system, layers + TOP_LAYER * LAYER_SIZE + 4);
    list != 0 && read_word(system, list + 0x18) != read_word(system, list + 0x1C)
}

/// the models named one of names in a layer's list of them, in its order.
fn top_models(system: &mut System, list: u32, names: &[&str]) -> Vec<u32> {
    if list == 0 || names.is_empty() {
        return Vec::new();
    }
    let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
    let models: Vec<u32> = (start..end.min(start + 0x400)).step_by(4).map(|at| read_word(system, at)).collect();
    models.into_iter().filter(|&model| names.contains(&model_name(system, model).as_str())).collect()
}

/// the top picture's models in a layer's list of them.
fn top_pictures(system: &mut System, list: u32) -> Vec<u32> {
    let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
    let models: Vec<u32> = (start..end.min(start + 0x400)).step_by(4).map(|at| read_word(system, at)).collect();
    models.into_iter().filter(|&model| model_name(system, model) == TOP_PICTURE).collect()
}

/// hides a model's mesh nodes but those shown says to show, what was there
/// kept in moved.
fn show_nodes(system: &mut System, moved: &mut Vec<(u32, Vec<u8>)>, model: u32, shown: impl Fn(&str) -> bool) {
    let cmdl = read_word(system, model + 8);
    let dictionary = read_word(system, cmdl + 0xD0);
    if dictionary == 0 {
        return;
    }
    let dictionary = cmdl + 0xD0 + dictionary;
    let nodes = read_word(system, model + MODEL_NODES);
    let count = read_word(system, dictionary + 8).min(read_word(system, model + MODEL_NODES + 4).wrapping_sub(nodes) / 8);
    for node in 0..count {
        let name = dictionary + 0x24 + node * 0x10;
        let name = name.wrapping_add(read_word(system, name));
        if !shown(&c_string(system, name)) {
            change(system, moved, nodes + node * 8 + 4, &[0]);
        }
    }
}

/// a model's CGFX meshes (ResMesh), from the CMDL's +0xB4 count and +0xB8
/// table of self-relative offsets. 0x008F5FB4 draws a mesh only while its
/// +0x24 byte is set, besides its node (+0x26) being shown.
fn model_meshes(system: &mut System, model: u32) -> Vec<u32> {
    meshes_up_to(system, model, 128)
}

/// model_meshes, for a model of up to limit meshes (none past that).
fn meshes_up_to(system: &mut System, model: u32, limit: u32) -> Vec<u32> {
    let (start, end) = (read_word(system, model + 0x170), read_word(system, model + 0x174));
    if start != end {
        if end < start || end - start > limit * 4 { return Vec::new(); }
        return (start..end).step_by(4).map(|at| at.wrapping_add(read_word(system, at))).collect();
    }
    let cmdl = read_word(system, model + 8);
    let (count, table) = (read_word(system, cmdl + 0xB4), read_word(system, cmdl + 0xB8));
    if cmdl == 0 || table == 0 || count > limit { return Vec::new(); }
    let table = cmdl + 0xB8 + table;
    (0..count).map(|mesh| table + mesh * 4).map(|at| at.wrapping_add(read_word(system, at))).collect()
}

/// the name a layer table gives mesh index of a model without mesh nodes,
/// so that each of its meshes can be a layer of its own.
fn mesh_label(index: usize) -> String {
    format!("mesh{index}")
}

/// whether a model's meshes, all of them, belong to no node.
fn nodeless(system: &mut System, meshes: &[u32]) -> bool {
    !meshes.is_empty() && meshes.iter().all(|&mesh| (read_word(system, mesh + 0x26) as i16) < 0)
}

/// show_nodes, and the same for a model whose meshes belong to no node
/// (such as `maru_kage`, the Idols' shadow), which go by mesh_label. They
/// ignore node visibility: a refused mesh is hidden by its own +0x24 byte.
/// With all of them refused the model is, by its +0x1F6 byte: the draw loop
/// (0x00BA67A4) does not take it from the layer lists, but skips a model
/// whose byte is clear.
fn show_parts(system: &mut System, moved: &mut Vec<(u32, Vec<u8>)>, model: u32, shown: impl Fn(&str) -> bool) {
    show_nodes(system, moved, model, &shown);
    let meshes = model_meshes(system, model);
    if !nodeless(system, &meshes) { return; }
    let refused: Vec<u32> = meshes.iter().enumerate().filter(|&(index, _)| !shown(&mesh_label(index))).map(|(_, &mesh)| mesh).collect();
    if refused.len() == meshes.len() {
        change(system, moved, model + 0x1F6, &[0]);
        return;
    }
    for mesh in refused { change(system, moved, mesh + 0x24, &[0]); }
}

/// whether a model shows any of its meshes now.
fn draws_any(system: &mut System, model: u32) -> bool {
    let mut drawn = [0u8];
    system.memory.read_bytes(model + 0x1F6, &mut drawn);
    let flags = read_word(system, model + MODEL_NODES);
    let count = read_word(system, model + MODEL_NODES + 4).wrapping_sub(flags) / 8;
    drawn[0] != 0 && model_meshes(system, model).into_iter().any(|mesh| {
        let node = read_word(system, mesh + 0x26) as i16;
        read_word(system, mesh + 0x24) & 0xFF != 0
            && (node < 0 || node as u32 >= count || read_word(system, flags + node as u32 * 8 + 4) & 0xFF != 0)
    })
}

/// the scene models the menus' bottom drawing has, for the harness: each
/// layer's models by address and name, with their mesh nodes (mesh_label's
/// names where it has none) and whether each shows.
pub fn scene_models(system: &mut System) -> Vec<(u32, u32, String, Vec<(String, bool)>)> {
    let Some(bottom) = system.aim_mouse.as_ref().and_then(|mouse| mouse.bottom_scene) else { return Vec::new() };
    let scene = read_word(system, bottom + 0x40);
    if scene == 0 { return Vec::new(); }
    let layers = read_word(system, scene + SCENE_LAYERS);
    let mut models = Vec::new();
    for layer in 0..0x14 {
        let list = read_word(system, layers + layer * LAYER_SIZE + 4);
        if list == 0 { continue; }
        let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
        if end < start || end - start > 0x1000 { continue; }
        for at in (start..end).step_by(4) {
            let model = read_word(system, at);
            let cmdl = read_word(system, model + 8);
            let mut nodes = Vec::new();
            let dictionary = read_word(system, cmdl + 0xD0);
            if dictionary != 0 {
                let dictionary = cmdl + 0xD0 + dictionary;
                let flags = read_word(system, model + MODEL_NODES);
                let count = read_word(system, dictionary + 8).min(read_word(system, model + MODEL_NODES + 4).wrapping_sub(flags) / 8);
                for node in 0..count {
                    let name = dictionary + 0x24 + node * 0x10;
                    let name = name.wrapping_add(read_word(system, name));
                    nodes.push((c_string(system, name), read_word(system, flags + node * 8 + 4) & 0xFF != 0));
                }
            }
            let meshes = model_meshes(system, model);
            if nodeless(system, &meshes) {
                let mut drawn = [0u8];
                system.memory.read_bytes(model + 0x1F6, &mut drawn);
                for (index, mesh) in meshes.into_iter().enumerate() {
                    nodes.push((mesh_label(index), drawn[0] != 0 && read_word(system, mesh + 0x24) & 0xFF != 0));
                }
            }
            models.push((layer, model, model_name(system, model), nodes));
        }
    }
    models
}

/// the string at at, up to 32 bytes.
fn c_string(system: &mut System, at: u32) -> String {
    let mut bytes = [0u8; 32];
    system.memory.read_bytes(at, &mut bytes);
    let len = bytes.iter().position(|&byte| byte == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..len]).into_owned()
}

/// while the top's picture is drawn smaller, its text is drawn with the
/// whole screen's viewport and the game's projection, and what is drawn
/// after with the smaller one and the part's again.
fn top_text_viewport(system: &mut System, place: u32) {
    if place == TOP_TEXT && matches!(drawing(system), Some(Drawing::Cauldron(1 | CAULDRON_HEARTS_DRAW | CAULDRON_FADE_DRAW | CAULDRON_SHADING_DRAW | CAULDRON_PICTURE_DRAW))) {
        // the panel's, the hearts box's and the fade's, past the text
        system.cpu.regs[15] = region::game(system, TOP_TEXT_DRAWN);
        return;
    }
    let Some(aim_mouse) = &mut system.aim_mouse else { return };
    if let Some(back) = aim_mouse.saved.take_if(|saved| saved.drawing == Drawing::Viewport(place)) {
        system.cpu.regs = back.regs;
        system.cpu.cpsr = back.cpsr;
        system.cpu.vfp.regs = back.vfp;
        return;
    }
    let Some((whole, smaller)) = aim_mouse.top_viewport else { return };
    if let Some((at, game, part)) = aim_mouse.top_projection {
        system.memory.write_bytes(at, if place == TOP_TEXT { &game } else { &part });
    }
    let viewport = if place == TOP_TEXT { whole } else { smaller };
    let manager = read_fixed(system, VSYNC_MANAGER);
    if manager == 0 {
        return;
    }
    let word = |i: usize| u32::from_le_bytes(viewport[i * 4..i * 4 + 4].try_into().unwrap());
    call_here(system, SET_VIEWPORT, manager, word(0), Drawing::Viewport(place), Vec::new());
    // the height goes on the stack, below what the place's function keeps
    // there; the stack is put back with the rest
    let sp = system.cpu.regs[13] - 8;
    system.cpu.regs[2] = word(1);
    system.cpu.regs[3] = word(2);
    system.cpu.regs[13] = sp;
    system.memory.write_bytes(sp, &word(3).to_le_bytes());
}

/// once the bottom's scene drawing has drawn its layers on the top screen
/// for top_screen_cauldron, sets the top's viewport back, and goes on past
/// the bottom's 2D to return.
fn cauldron_drawn(system: &mut System) {
    let Some(top) = system
        .aim_mouse
        .as_ref()
        .and_then(|aim_mouse| aim_mouse.saved.as_ref())
        .filter(|saved| matches!(saved.drawing, Drawing::Cauldron(_) | Drawing::CauldronRing | Drawing::MenuTop(_)))
        .map(|saved| saved.regs[4])
    else {
        return;
    };
    let manager = read_fixed(system, VSYNC_MANAGER);
    if manager == 0 {
        return;
    }
    let viewport: Vec<u32> = (0..4).map(|i| read_word(system, top + 0x44 + i * 4)).collect();
    let (back, to) = (region::game(system, BOTTOM_SCENE_RETURN), region::game(system, SET_VIEWPORT));
    let cpu = &mut system.cpu;
    let sp = cpu.regs[13];
    cpu.regs[0] = manager;
    cpu.regs[1..4].copy_from_slice(&viewport[..3]);
    cpu.regs[14] = back;
    cpu.regs[15] = to;
    cpu.cpsr.thumb = false;
    system.memory.write_bytes(sp, &viewport[3].to_le_bytes());
}

/// writes bytes at at, keeping what was there in moved.
fn change(system: &mut System, moved: &mut Vec<(u32, Vec<u8>)>, at: u32, bytes: &[u8]) {
    let mut was = vec![0u8; bytes.len()];
    system.memory.read_bytes(at, &mut was);
    moved.push((at, was));
    system.memory.write_bytes(at, bytes);
}

/// the name of a scene model's CGFX model, empty for none.
fn model_name(system: &mut System, model: u32) -> String {
    let cmdl = read_word(system, model + 8);
    if cmdl == 0 || !system.memory.is_readable(cmdl, 0xD4) || read_word(system, cmdl + 4) != u32::from_le_bytes(*b"CMDL") {
        return String::new();
    }
    let at = cmdl.wrapping_add(0xC).wrapping_add(read_word(system, cmdl + 0xC));
    c_string(system, at)
}

/// starts drawing the first mirrored element from index on that the last
/// bottom pass drew, whether there was one. Keep the calls for both eyes;
/// the next bottom pass clears them before recording its visible elements.
fn start_mirrored(system: &mut System, from: usize) -> bool {
    let Some(aim_mouse) = &system.aim_mouse else { return false };
    if !aim_mouse.mirror_bottom {
        return false;
    }
    let pass = aim_mouse.extras_pass;
    let context = aim_mouse.context;
    let recorded_calls = aim_mouse.recorded;
    for (index, kept) in recorded_calls.into_iter().enumerate().skip(from) {
        let Some(kept) = kept.filter(|kept| kept.for_pass(pass) && Some(kept.call.regs[1]) == context) else { continue };
        let recorded = kept.call;
        if !hud_display::replay_visible(system, recorded) {
            continue;
        }
        log::trace!("battle extras replay {} pass {}", index, pass);
        // These draw routines inherit the bottom pass's material selectors.
        // Restore them around each call and explicitly bind them on top.
        let mut moved = Vec::new();
        for (word, value) in kept.material.into_iter().enumerate() {
            change(system, &mut moved, recorded.regs[1] + 0xEC + word as u32 * 4, &value.to_le_bytes());
        }
        dirty_material(system, recorded.regs[1]);
        call_here(system, recorded.target, recorded.regs[0], recorded.regs[1], Drawing::Mirrored(index), moved);
        system.cpu.regs[2] = recorded.regs[2];
        system.cpu.regs[3] = recorded.regs[3];
        system.cpu.vfp.regs[..8].copy_from_slice(&recorded.floats);
        return true;
    }
    false
}

fn dirty_material(system: &mut System, context: u32) {
    let flags = read_word(system, context + 0x50) | 0x1F00;
    system.memory.write_bytes(context + 0x50, &flags.to_le_bytes());
}

/// has the game's code run function as if called from here with r0 and r1,
/// coming back here, the CPU kept to be put back then.
fn call_here(system: &mut System, function: u32, r0: u32, r1: u32, drawing: Drawing, moved: Vec<(u32, Vec<u8>)>) {
    let (back, function) = (region::game(system, drawing.place()), region::game(system, function));
    let cpu = &mut system.cpu;
    let saved = Saved { regs: cpu.regs, cpsr: cpu.cpsr, vfp: cpu.vfp.regs, drawing, moved };
    cpu.regs[0] = r0;
    cpu.regs[1] = r1;
    cpu.regs[14] = back;
    cpu.regs[15] = function;
    cpu.cpsr.thumb = false;
    if let Some(aim_mouse) = &mut system.aim_mouse {
        aim_mouse.saved = Some(saved);
    }
}

/// the 2D context the top HUD was drawn through, when there is one.
fn context(system: &System) -> Option<u32> {
    system.aim_mouse.as_ref().and_then(|aim_mouse| aim_mouse.context)
}

/// starts drawing the portraits on the top screen, whether it did.
fn start_portraits(system: &mut System) -> bool {
    if let Some(aim_mouse) = &mut system.aim_mouse {
        aim_mouse.portrait_dim.start_pass();
    }
    // hidden (the Portraits Row), as on the bottom screen
    let scale = system.aim_mouse.as_ref()
        .filter(|aim_mouse| aim_mouse.row_settings.portraits)
        .map_or(0.0, |aim_mouse| aim_mouse.portrait_scale);
    let Some(context) = context(system).filter(|_| scale > 0.0) else { return false };
    let mut pointer = [0u8; 4];
    system.memory.read_bytes(context + PORTRAITS, &mut pointer);
    let portraits = u32::from_le_bytes(pointer);
    if portraits == 0 {
        return false;
    }
    let mut fade = [0u8; 4];
    system.memory.read_bytes(context + BOTTOM_FADE, &mut fade);
    let fade = f32::from_le_bytes(fade);
    if !(fade < 1.0) {
        return false;
    }
    call_here(system, DRAW_PORTRAITS, portraits, context, Drawing::Portraits, Vec::new());
    system.cpu.vfp.regs[0] = (1.0 - fade.max(0.0)).to_bits();
    true
}

/// the game's own Subtitles option (Options > Other, and Pause in battle):
/// Upper, Lower or Off, kept in the save's flags at
/// `[0x00D636C4] + 0x16278 + 0x170`, bit 0x400 Upper (the game draws the
/// line on the top screen), 0x800 Lower (on the bottom screen), both clear
/// for Off (its A, 0x002E5448, writes them). Without a save yet, Lower.
const SAVE_SUBTITLES: u32 = 0x16278 + 0x170;
const SUBTITLES_UPPER: u32 = 0x400;
const SUBTITLES_LOWER: u32 = 0x800;

fn subtitles_flags(system: &mut System) -> u32 {
    let save = read_fixed(system, SAVE);
    if save == 0 || !system.memory.is_readable(save + SAVE_SUBTITLES, 4) { return SUBTITLES_LOWER; }
    read_word(system, save + SAVE_SUBTITLES) & (SUBTITLES_UPPER | SUBTITLES_LOWER)
}

/// whether the game's own drawing of the narration's line is kept. Upper
/// is the port's smaller copy on the top screen (`start_narration`) in
/// either mode, never the game's large top-screen line. Lower is the
/// game's own on the bottom screen in Dual Screen Mode, and nothing on one
/// screen. Off is nothing.
fn native_subtitles(flags: u32, one_screen: bool) -> bool {
    flags & SUBTITLES_LOWER != 0 && !one_screen
}

/// returns from the game's drawing of the narration's line, the message at
/// NARRATION in the 2D context it is drawn through, unless
/// `native_subtitles` keeps it; every other message, and the port's copy,
/// is drawn.
fn hide_subtitles(system: &mut System) {
    let (message, context) = (system.cpu.regs[0], system.cpu.regs[1]);
    if message != context.wrapping_add(NARRATION) || drawing(system) == Some(Drawing::Narration) {
        return;
    }
    let one_screen = system.aim_mouse.as_ref().is_some_and(|aim_mouse| aim_mouse.narration_on_top);
    if native_subtitles(subtitles_flags(system), one_screen) {
        return;
    }
    system.cpu.regs[15] = system.cpu.regs[14];
}

/// returns from the game's own top-screen narration line (its Upper
/// option): Upper is always the port's smaller copy, `start_narration`,
/// which draws through `DRAW_MESSAGE_LINE`.
fn hide_top_subtitles(system: &mut System) {
    let (message, context) = (system.cpu.regs[0], system.cpu.regs[1]);
    if message != context.wrapping_add(NARRATION) {
        return;
    }
    system.cpu.regs[15] = system.cpu.regs[14];
}

/// starts drawing the narration's line on the top screen, centred at its
/// bottom, when a line is shown.
fn start_narration(system: &mut System) {
    // Upper's line, in either mode: the game's own is hidden (hide_subtitles)
    let on = system.aim_mouse.is_some() && subtitles_flags(system) & SUBTITLES_UPPER != 0;
    let Some(context) = context(system).filter(|_| on) else { return };
    let message = context + NARRATION;
    let mut head = [0u8; 0x24];
    system.memory.read_bytes(message, &mut head);
    let word = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap());
    if head[0] == 0 || word(4) == 0 {
        return;
    }
    let (width, height) = (f32::from_bits(word(0x1C)), f32::from_bits(word(0x20)));
    if !(0.0..=400.0).contains(&width) || !(0.0..=240.0).contains(&height) {
        return;
    }
    let position = head[0x14..0x1C].to_vec();
    let mut moved = [0u8; 8];
    moved[..4].copy_from_slice(&((400.0 - width) * 0.5).to_le_bytes());
    moved[4..].copy_from_slice(&(240.0 - height - 8.0).to_le_bytes());
    system.memory.write_bytes(message + 0x14, &moved);
    call_here(system, DRAW_MESSAGE_LINE, message, context, Drawing::Narration, vec![(message + 0x14, position)]);
}

/// writes back what memory held before a call changed it, the last change
/// first. a placed projection the game has since built again, for a new
/// width, is left: the one kept is the old width's, and the camera would
/// keep it for good.
fn put_back(system: &mut System, moved: &[(u32, Vec<u8>)]) {
    for (at, bytes) in moved.iter().rev() {
        if let Some(aim_mouse) = &mut system.aim_mouse {
            if let Some(index) = aim_mouse.placed.iter().rposition(|(placed, _)| placed == at) {
                let (_, part) = aim_mouse.placed.remove(index);
                let mut now = [0u8; 64];
                system.memory.read_bytes(*at, &mut now);
                if now != part {
                    continue;
                }
            }
        }
        system.memory.write_bytes(*at, bytes);
    }
}

/// what the game's code is drawing on the top screen for us now, if anything.
fn drawing(system: &System) -> Option<Drawing> {
    system.aim_mouse.as_ref().and_then(|aim_mouse| aim_mouse.saved.as_ref()).map(|saved| saved.drawing)
}

/// the quads a flush is about to draw, where they are and what they hold.
fn flushed_quads(system: &mut System) -> Option<(u32, Vec<u8>)> {
    let batch = system.cpu.regs[0];
    let mut header = [0u8; 12];
    system.memory.read_bytes(batch + 0x38, &mut header);
    let word = |i: usize| u32::from_le_bytes(header[i * 4..i * 4 + 4].try_into().unwrap());
    let (end, count) = (word(0), word(1).wrapping_sub(word(2)));
    if count == 0 || count > 0x400 || end < count * 0x60 {
        return None;
    }
    let mut quads = vec![0u8; (count * 0x60) as usize];
    system.memory.read_bytes(end - count * 0x60, &mut quads);
    Some((end - count * 0x60, quads))
}

fn get(quads: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(quads[at..at + 4].try_into().unwrap())
}

fn set(quads: &mut [u8], at: usize, value: f32) {
    quads[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// Fit an element as a group, keeping its shape and the gaps between its
/// sprites. Widescreen correction is applied after placement, about anchor.
fn fit_ui(quads: &mut [u8], source: UiBox, area: UiBox, anchor: f32, widen: f32, right: bool) {
    if !source.valid() || !area.valid() { hide_ui(quads); return; }
    let scale = ((area.max[0] - area.min[0]) / (source.max[0] - source.min[0]))
        .min((area.max[1] - area.min[1]) / (source.max[1] - source.min[1]));
    let width = (source.max[0] - source.min[0]) * scale;
    let left = if right { area.max[0] - width } else { (area.min[0] + area.max[0] - width) * 0.5 };
    for at in (0..quads.len()).step_by(0x18) {
        let x = left + (get(quads, at) - source.min[0]) * scale;
        let y = area.min[1] + (get(quads, at + 4) - source.min[1]) * scale;
        set(quads, at, anchor + (x - anchor) / widen);
        set(quads, at + 4, y);
    }
}

fn hide_ui(quads: &mut [u8]) {
    for at in (0..quads.len()).step_by(0x18) {
        set(quads, at, -10000.0);
        set(quads, at + 4, -10000.0);
    }
}

/// Clip the native boss card to its title during combat. Its two texture
/// tiles must share the same transform and UV clipping, including the seam.
fn clip_ui(quads: &mut [u8], source: UiBox) {
    for quad in quads.chunks_exact_mut(0x60) {
        let old = quad.to_vec();
        let min = [0, 1].map(|axis| (0..4).map(|i| get(&old, i * 0x18 + axis * 4)).fold(f32::MAX, f32::min));
        let max = [0, 1].map(|axis| (0..4).map(|i| get(&old, i * 0x18 + axis * 4)).fold(f32::MIN, f32::max));
        if (0..2).any(|axis| max[axis] <= source.min[axis] || min[axis] >= source.max[axis]) {
            hide_ui(quad);
            continue;
        }
        for axis in 0..2 {
            let coord = axis * 4;
            let uv = 0x10 + axis * 4;
            let start = get(&old, coord);
            let slope = (1..4).find_map(|i| {
                let distance = get(&old, i * 0x18 + coord) - start;
                (distance.abs() > 0.001).then(|| (get(&old, i * 0x18 + uv) - get(&old, uv)) / distance)
            }).unwrap_or(0.0);
            for at in (0..0x60).step_by(0x18) {
                let was = get(&old, at + coord);
                let clipped = was.clamp(source.min[axis], source.max[axis]);
                set(quad, at + coord, clipped);
                set(quad, at + uv, get(&old, at + uv) + (clipped - was) * slope);
            }
        }
    }
}

fn illustration_area(hud: f32, portrait: f32) -> UiBox {
    // Hearts end at (40 + 50) * hud. Portrait artwork starts about 64
    // pixels into its 256-pixel tile, above Pit's visible head.
    let bottom = if portrait > 0.0 { 240.0 - 192.0 * portrait } else { 240.0 - 48.0 * hud };
    UiBox { min: [400.0 - 136.0 * hud, 98.0 * hud], max: [400.0 - 8.0 * hud, bottom - 8.0 * hud] }
}

fn boss_area(hud: f32, combat: bool) -> UiBox {
    let (width, top, height) = if combat { (160.0, 8.0, 32.0) } else { (128.0, 40.0, 96.0) };
    UiBox { min: [200.0 - width * hud * 0.5, top * hud], max: [200.0 + width * hud * 0.5, (top + height) * hud] }
}

fn pickup_below_boss(hud: f32, portrait: f32, combat: bool) -> UiBox {
    let width = (216.0 * hud).min((400.0 - 512.0 * portrait - 16.0 * hud).max(16.0 * hud));
    UiBox { min: [200.0 - width * 0.5, boss_area(hud, combat).max[1] + 8.0 * hud],
        max: [200.0 + width * 0.5, 240.0 - 48.0 * hud] }
}

/// Special layouts use the original native draw calls, without the bottom
/// screen's full-screen bands. No gameplay state is changed to place them.
fn place_battle_panel(system: &mut System, index: usize, widen: f32) -> bool {
    let Some(mouse) = &system.aim_mouse else { return false };
    let (hud, portrait) = (mouse.hud_scale, mouse.portrait_scale);
    let kept = mouse.recorded[index];
    let boss = mouse.recorded[BOSS_CARD].or(mouse.recorded[BOSS_STATUS])
        .filter(|kept| kept.for_pass(mouse.extras_pass) && Some(kept.call.regs[1]) == mouse.context);
    let boss_context = boss.map(|kept| kept.call.regs[1]);
    // The normal player's health HUD is enabled once the reveal ends.
    let combat = boss_context.is_some_and(|context| read_word(system, context + 0x31BC) & 1 != 0);
    let caller = region::usa(system, system.cpu.regs[14]);
    let (source, area, anchor, right, hidden, clip) = match index {
        ILLUSTRATION => (kept.and_then(|kept| kept.bounds).unwrap_or(UiBox { min: [0.0; 2], max: [0.0; 2] }),
            illustration_area(hud, portrait), 400.0, true, caller != 0x00A0F9E8, false),
        BOSS_CARD | BOSS_EFFECT | BOSS_STATUS => (
            UiBox { min: [0.0; 2], max: [320.0, if combat && index == BOSS_CARD { 64.0 } else { 240.0 }] },
            boss_area(hud, combat), 200.0, false,
            // The boss artwork and its baked-in title stay off the top screen.
            index == BOSS_CARD || (index == BOSS_STATUS && caller == 0x00A15D3C), false),
        PICKUP if boss.is_some() && caller != TOP_UI_AFTER_HUD => (
            UiBox { min: [23.0, 118.0], max: [301.0, 191.0] },
            pickup_below_boss(hud, portrait, combat), 200.0, false, caller == 0x009EAC80, false),
        _ => return false,
    };
    let Some((at, mut quads)) = flushed_quads(system) else { return true };
    if hidden {
        // Omit decorative bands rather than submitting degenerate quads.
        // Leave material changes dirty for the next visible sprite.
        let batch = system.cpu.regs[0];
        let first = read_word(system, batch + 0x40);
        system.memory.write_bytes(batch + 0x38, &at.to_le_bytes());
        system.memory.write_bytes(batch + 0x3C, &first.to_le_bytes());
        return true;
    } else {
        if clip { clip_ui(&mut quads, source); }
        fit_ui(&mut quads, source, area, anchor, widen, right);
    }
    system.memory.write_bytes(at, &quads);
    true
}

/// puts a mirrored element's sprites, drawn for the bottom screen, by its
/// corner of the top screen, at the HUD's scale, below what is there; those
/// it leaves off go far off the screen.
fn place_mirrored(system: &mut System, mirrored: &Mirrored, widen: f32) {
    let scale = system.aim_mouse.as_ref().map_or(1.0, |aim_mouse| aim_mouse.hud_scale);
    let caller = region::usa(system, system.cpu.regs[14]);
    let hide = mirrored.hidden.contains(&caller);
    let Some((at, mut quads)) = flushed_quads(system) else { return };
    let apart = mirrored.last.as_ref().filter(|_| caller == TOP_UI_AFTER_HUD);
    let (from, to) = apart.map_or((mirrored.from, mirrored.to), |apart| (apart.from, apart.to));
    let (below, size) = apart.map_or((mirrored.below, mirrored.size), |apart| (apart.below, apart.size));
    let top = system.aim_mouse.as_ref().map_or(zakuro_gpu::TopSize::NATIVE, AimMouse::top_size);
    let place = |x: f32, y: f32| {
        let (x, y) = mirrored_point(from, to, below, size, scale, widen, x, y);
        (x, edge_y(top, y, to[1]))
    };
    for quad in (0..quads.len()).step_by(0x60) {
        let middle = (0..4).map(|corner| get(&quads, quad + corner * 0x18 + 4)).sum::<f32>() / 4.0;
        let moved = match mirrored.swap_rows {
            Some([split, down, up]) => if middle < split { down } else { -up },
            None => 0.0,
        };
        for corner in (quad..quad + 0x60).step_by(0x18) {
            let (x, y) = if hide { (-10000.0, -10000.0) } else { place(get(&quads, corner), get(&quads, corner + 4) + moved) };
            set(&mut quads, corner, x);
            set(&mut quads, corner + 4, y);
        }
    }
    system.memory.write_bytes(at, &quads);
    if !hide {
        place_scissor(system, place);
    }
}

/// the corner of the top screen's own HUD a mirrored element's flush is in,
/// which it fades with. Dialogue, its pictures and boss cards have none, as
/// the game keeps them on through such a fade, nor has the pickup's box in
/// the middle, which goes by itself, or Quit, which must stay to be clicked.
fn mirrored_corner(index: usize, caller: u32) -> Option<hud_display::HudCorner> {
    match index {
        CHAPTER_STRIP => Some(hud_display::HudCorner::Score),
        POWERS_LIST | SPECIAL_ORB => Some(hud_display::HudCorner::Health),
        // the item held, the call's last flush, is under the power icon
        PICKUP if caller == TOP_UI_AFTER_HUD => Some(hud_display::HudCorner::Health),
        _ => None,
    }
}

/// fades a mirrored element's sprites as the game fades its own HUD element
/// in that corner, on top of the fade they were drawn with.
fn fade_mirrored(system: &mut System, index: usize) {
    let caller = region::usa(system, system.cpu.regs[14]);
    let Some(corner) = mirrored_corner(index, caller) else { return };
    let Some(context) = context(system) else { return };
    let alpha = hud_display::native_alpha(system, context, corner);
    if alpha >= 1.0 {
        return;
    }
    let batch = system.cpu.regs[0];
    // where the flush's material takes its alpha from (0x00CB19A4): the
    // texture times the constant colour for 3, as the Powers' icons are
    // drawn, a blend of the constant and the vertices for 4, else the
    // vertices.
    let selector = read_word(system, batch + ALPHA_SELECTOR) & 0x3F;
    if selector != 3 {
        if let Some((at, mut quads)) = flushed_quads(system) {
            hud_display::fade(&mut quads, alpha);
            system.memory.write_bytes(at, &quads);
        }
    }
    if matches!(selector, 3 | 4) {
        fade_constant(system, batch, alpha);
    }
}

/// a 2D context's alpha selector, its constant colour and the bit of its
/// flags (+0x50) that has the next flush set the constant.
const ALPHA_SELECTOR: u32 = 0xF0;
const CONSTANT_COLOUR: u32 = 0xE8;
const CONSTANT_CHANGED: u32 = 0x40;

/// fades the constant colour a flush is about to draw with. a call sets it
/// once for several flushes, so one still faded is faded from what it was;
/// it is put back, for the GPU too, when the call returns.
fn fade_constant(system: &mut System, batch: u32, alpha: f32) {
    let now = read_word(system, batch + CONSTANT_COLOUR);
    let was = match system.aim_mouse.as_ref().and_then(|aim_mouse| aim_mouse.faded_constant) {
        Some((faded, was)) if faded == now => was,
        _ => now,
    };
    let faded = was & 0x00FF_FFFF | (((was >> 24) as f32 * alpha.clamp(0.0, 1.0)) as u32) << 24;
    let mut moved = Vec::new();
    change(system, &mut moved, batch + CONSTANT_COLOUR, &faded.to_le_bytes());
    let flags = read_word(system, batch + 0x50) | CONSTANT_CHANGED;
    system.memory.write_bytes(batch + 0x50, &flags.to_le_bytes());
    if let Some(aim_mouse) = &mut system.aim_mouse {
        aim_mouse.faded_constant = Some((faded, was));
        if let Some(saved) = aim_mouse.saved.as_mut() { saved.moved.extend(moved); }
    }
}

/// Map a native HUD point to the framebuffer, following a top or bottom edge.
fn edge_y(size: zakuro_gpu::TopSize, y: f32, anchor: f32) -> f32 {
    anchor + (y - anchor) / size.stretch()
}

/// where a mirrored element's bottom screen point goes on the top screen,
/// by its corner, below what is there, at the HUD's scale and its own size.
#[allow(clippy::too_many_arguments)]
fn mirrored_point(from: [f32; 2], to: [f32; 2], below: f32, size: f32, hud: f32, widen: f32, x: f32, y: f32) -> (f32, f32) {
    let down = if to[1] == 0.0 { below * hud } else { -below * hud };
    let scale = hud * size;
    (to[0] + (x - from[0]) * scale / widen, to[1] + down + (y - from[1]) * scale)
}

/// A flush with flag 0x08 also sets the GPU scissor from context +0xFC/+0x100,
/// a rectangle the game computed in bottom-screen coordinates. Left as is it
/// clips the moved sprites away, so it is moved with them; the original goes
/// back when the replayed call returns.
fn place_scissor(system: &mut System, place: impl Fn(f32, f32) -> (f32, f32)) {
    let context = system.cpu.regs[0];
    if read_word(system, context + 0x50) & 0x08 == 0 {
        return;
    }
    let (low, high) = (read_word(system, context + 0xFC), read_word(system, context + 0x100));
    if low == 0 && high == 0 {
        return;
    }
    // The framebuffer is the screen turned: its x runs up the screen's y,
    // its y down the screen's x, both inclusive.
    let width = read_word(system, context + 0x104) as f32;
    let field = |word: u32, shift: u32| (word >> shift & 0x3FF) as f32;
    let (left, right) = (width - 1.0 - field(high, 16), width - field(low, 16));
    let (top, bottom) = (239.0 - field(high, 0), 240.0 - field(low, 0));
    let (left, top) = place(left, top);
    let (right, bottom) = place(right, bottom);
    let along = |value: f32, limit: f32| value.clamp(0.0, limit) as u32;
    let low_placed = along(width - right.ceil(), width - 1.0) << 16 | along(240.0 - bottom.ceil(), 239.0);
    let high_placed = along(width - 1.0 - left.floor(), width - 1.0) << 16 | along(239.0 - top.floor(), 239.0);
    let mut moved = Vec::new();
    change(system, &mut moved, context + 0xFC, &low_placed.to_le_bytes());
    change(system, &mut moved, context + 0x100, &high_placed.to_le_bytes());
    if let Some(saved) = system.aim_mouse.as_mut().and_then(|aim_mouse| aim_mouse.saved.as_mut()) {
        saved.moved.extend(moved);
    }
}

/// moves the Midstage Loading's tip bar or Loading orb, a flush of the
/// dialogs' top pass while it draws the loading, to its rule's place; a
/// hidden one draws nowhere. Whether it was one of them.
fn place_loading(system: &mut System, widen: f32) -> bool {
    let Some(aim_mouse) = &system.aim_mouse else { return false };
    if !aim_mouse.loading_pass {
        return false;
    }
    let role = match region::usa(system, system.cpu.regs[14]) {
        TIP_BAR_FLUSHED => LoadingRole::TipBar,
        LOADING_ORB_FLUSHED => LoadingRole::Orb,
        _ => return false,
    };
    let layout = aim_mouse.transform.screen_layout(Screen::MidstageLoading, system.frames, widen);
    let Some((at, mut quads)) = flushed_quads(system) else { return true };
    match layout.place(role) {
        Some(place) => {
            for corner in (0..quads.len()).step_by(0x18) {
                let [x, y] = place.map_point([get(&quads, corner), get(&quads, corner + 4)]);
                set(&mut quads, corner, x);
                set(&mut quads, corner + 4, y);
            }
        }
        None => hide_ui(&mut quads),
    }
    system.memory.write_bytes(at, &quads);
    true
}

/// at the tip's camera call while the Midstage Loading is drawn: its
/// projection, on the stack and built again each pass, gets the Tip rule's
/// placement, or one far off the screen when the rule is hidden.
fn place_tip(system: &mut System) {
    let Some(aim_mouse) = &system.aim_mouse else { return };
    if !aim_mouse.loading_pass || drawing(system).is_some() {
        return;
    }
    let layout = aim_mouse.transform.screen_layout(Screen::MidstageLoading, system.frames, aim_mouse.widen);
    let place = layout.place(LoadingRole::Tip).unwrap_or(Placement { from: [0.0, 0.0, 400.0, 240.0], to: [-10000.0, -10000.0, 1.0, 1.0] });
    let at = system.cpu.regs[1];
    let mut bytes = [0u8; 0x40];
    system.memory.read_bytes(at, &mut bytes);
    let mut matrix: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    place_projection(&mut matrix, place, 400.0);
    let bytes: Vec<u8> = matrix.iter().flat_map(|word| word.to_le_bytes()).collect();
    system.memory.write_bytes(at, &bytes);
}

/// puts the pause menu or a dialog, drawn for the bottom screen, in the
/// middle of the top screen as big as it is drawn, so a touch there is the
/// same one moved left, see pause_menu_touch. what spans the bottom screen,
/// the dimming and the band behind Options, spans the top screen, and
/// Resume, Retreat and Remove Display go by its edges as they are by the
/// bottom screen's.
fn place_pause_menu(system: &mut System, widen: f32, index: usize) {
    let caller = region::usa(system, system.cpu.regs[14]);
    let (buttons, corner) = (PAUSE_BUTTONS.contains(&caller), REMOVE_DISPLAY.contains(&caller));
    let Some((at, mut quads)) = flushed_quads(system) else { return };
    let frame = system.frames;
    let screen = ScreenTransform::pause_screen(index);
    let dialog = screen == Screen::RetreatDialog;
    let Some(aim_mouse) = system.aim_mouse.as_mut() else { return };
    // the dimming comes first, and says which page the rest is on
    if caller == PAUSE_FIRST_PAGE {
        aim_mouse.pause_first_page = true;
    } else if caller == PAUSE_OPTIONS_DIMMING {
        aim_mouse.pause_first_page = false;
    }
    let first_page = aim_mouse.pause_first_page;
    let layout = aim_mouse.transform.screen_layout(screen, frame, widen);
    for quad in (0..quads.len()).step_by(0x60) {
        let bounds = quad_bounds(&quads[quad..quad + 0x60]);
        let [left, top, right, bottom] = bounds;
        let across = left <= 0.5 && right >= 319.5;
        let whole = across && top <= 0.5 && bottom >= 239.5;
        // Resume on the left, Retreat on the right
        let by_right = corner || (buttons && left + right >= 320.0);
        let role = if dialog {
            // the dialog has its dimming and its panel only
            if across { QuadRole::Span } else { QuadRole::Center }
        } else if whole {
            QuadRole::Span
        } else if across {
            QuadRole::Band
        } else if corner {
            QuadRole::Corner
        } else if buttons {
            if by_right { QuadRole::RightButton } else { QuadRole::LeftButton }
        } else if caller == pause_settings::BAND_FLUSH && left >= pause_settings::SCROLLBAR_LEFT {
            QuadRole::Scrollbar
        } else if caller == PAUSE_BACK {
            QuadRole::Back
        } else if PAUSE_LOOT.contains(&caller) {
            QuadRole::Loot
        } else if let Some(slot) = aim_mouse.pause_settings.drawing_slot {
            QuadRole::ROWS[slot]
        } else if PAUSE_ROW.contains(&caller) {
            if first_page {
                QuadRole::OptionsButton
            } else {
                let row = ((top + bottom) * 0.5 - OPTIONS_ROWS_TOP) / ROW_STEP;
                QuadRole::ROWS[(row.max(0.0) as usize).min(3)]
            }
        } else {
            QuadRole::Center
        };
        if !dialog {
            aim_mouse.pause_seen(role, frame, bounds);
        }
        let Some(place) = layout.place(role) else {
            // a hidden part is drawn nowhere, and pause_menu_touch finds
            // nothing there either
            hide_ui(&mut quads[quad..quad + 0x60]);
            continue;
        };
        for corner in (quad..quad + 0x60).step_by(0x18) {
            let [x, y] = place.map_point([get(&quads, corner), get(&quads, corner + 4)]);
            set(&mut quads, corner, x);
            set(&mut quads, corner + 4, y);
        }
    }
    system.memory.write_bytes(at, &quads);
    if buttons || corner {
        if let Some(aim_mouse) = &mut system.aim_mouse {
            aim_mouse.edges_drawn = Some(frame);
        }
    }
}

/// the top of the Options page's first row, bottom screen pixels; the next
/// rows are ROW_STEP lower.
const OPTIONS_ROWS_TOP: f32 = 47.0;
use screen_transform::ROW_STEP;

/// a quad's left, top, right and bottom.
fn quad_bounds(quad: &[u8]) -> [f32; 4] {
    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for corner in (0..0x60).step_by(0x18) {
        let (x, y) = (get(quad, corner), get(quad, corner + 4));
        bounds = [bounds[0].min(x), bounds[1].min(y), bounds[2].max(x), bounds[3].max(y)];
    }
    bounds
}

/// moves the top screen's own pause parts, the Hint's bar and words and the
/// Paused label, to their rules' places while Pause is shown on the top
/// screen; a hidden one draws nowhere. Whether the flush was one of them.
fn place_pause_top(system: &mut System, widen: f32) -> bool {
    let role = match region::usa(system, system.cpu.regs[14]) {
        PAUSE_HINT_BAR => QuadRole::HintBar,
        PAUSE_HINT => QuadRole::Hint,
        PAUSED_LABEL => QuadRole::PausedLabel,
        _ => return false,
    };
    let frame = system.frames;
    let Some(aim_mouse) = &system.aim_mouse else { return false };
    if !aim_mouse.pause_on_top || !aim_mouse.transform.shown(frame) || aim_mouse.transform.active(frame) == Some(Screen::RetreatDialog) {
        return false;
    }
    let layout = aim_mouse.transform.screen_layout(Screen::Pause, frame, widen);
    let Some((at, mut quads)) = flushed_quads(system) else { return true };
    for quad in (0..quads.len()).step_by(0x60) {
        let bounds = quad_bounds(&quads[quad..quad + 0x60]);
        if let Some(aim_mouse) = system.aim_mouse.as_mut() {
            aim_mouse.pause_seen(role, frame, bounds);
        }
        match layout.place(role) {
            Some(place) => {
                for corner in (quad..quad + 0x60).step_by(0x18) {
                    let [x, y] = place.map_point([get(&quads, corner), get(&quads, corner + 4)]);
                    set(&mut quads, corner, x);
                    set(&mut quads, corner + 4, y);
                }
            }
            None => hide_ui(&mut quads[quad..quad + 0x60]),
        }
    }
    system.memory.write_bytes(at, &quads);
    true
}

/// puts the portraits, drawn for the bottom screen, in the top screen's
/// bottom corners, smaller: a speaker on the left half of the bottom screen
/// in the bottom left corner, one on the right in the bottom right. each
/// side is dimmed while someone is behind it, except in Together, whose
/// HUD the game does not dim.
fn place_portraits(system: &mut System, widen: f32) {
    let versus = context(system).is_some_and(|context| read_word(system, context + hud_display::VERSUS_HUD) & 1 != 0);
    let mut dim = system.aim_mouse.as_ref().map(|aim_mouse| aim_mouse.portrait_dim).unwrap_or_default();
    let scale = system.aim_mouse.as_ref().map_or(1.0, |aim_mouse| aim_mouse.portrait_scale);
    let top = system.aim_mouse.as_ref().map_or(zakuro_gpu::TopSize::NATIVE, AimMouse::top_size);
    let Some((at, mut quads)) = flushed_quads(system) else { return };
    for quad in (0..quads.len()).step_by(0x60) {
        let middle = (0..4).map(|corner| get(&quads, quad + corner * 0x18)).sum::<f32>() / 4.0;
        if !middle.is_finite() {
            return;
        }
        // the bottom screen's edge the speaker is by, and the top screen's
        let (side, from, to) = if middle < 160.0 { (0, 0.0, 0.0) } else { (1, 320.0, 400.0) };
        for corner in (quad..quad + 0x60).step_by(0x18) {
            let x = to + (get(&quads, corner) - from) * scale / widen;
            let y = edge_y(top, 240.0 + (get(&quads, corner + 4) - 240.0) * scale, 240.0);
            set(&mut quads, corner, x);
            set(&mut quads, corner + 4, y);
        }
        let placed = &mut quads[quad..quad + 0x60];
        dim.placed(side, placed);
        if !versus {
            hud_display::fade(placed, dim.alpha(side));
        }
    }
    system.memory.write_bytes(at, &quads);
    if let Some(aim_mouse) = &mut system.aim_mouse {
        aim_mouse.portrait_dim = dim;
    }
}

/// the top screen's battle HUD, by where its sprite flushes return to:
/// score, health bar, wings, status icon. found in the USA build's air and
/// ground battles, other HUD stays the size the game draws it.
const TOP_HUD: [u32; 7] = [0x009F2F90, 0x009F45FC, 0x009F4800, 0x009F4BD4, 0x009F52C8, 0x009F557C, 0x00725828];

/// Training's defeat and distance counters share one flush across both
/// bottom corners. Keep each panel's slices and digits on the same anchor.
const TRAINING_HUD: u32 = 0x0060D66C;

fn place_training_hud(quads: &mut [u8], scale: f32, widen: f32) {
    for quad in (0..quads.len()).step_by(0x60) {
        let middle = (0..4).map(|corner| get(quads, quad + corner * 0x18)).sum::<f32>() * 0.25;
        let anchor = if middle < 200.0 { 0.0 } else { 400.0 };
        for corner in (quad..quad + 0x60).step_by(0x18) {
            let x = anchor + (get(quads, corner) - anchor) * scale / widen;
            let y = 240.0 + (get(quads, corner + 4) - 240.0) * scale;
            set(quads, corner, x);
            set(quads, corner + 4, y);
        }
    }
}

/// whether a sprite batch flushed from caller draws the top screen's HUD,
/// which the narration's line is part of while it is drawn there.
fn top_hud(system: &System, caller: u32) -> bool {
    TOP_HUD.contains(&caller) || drawing(system) == Some(Drawing::Narration)
}

/// draws a top screen HUD element smaller: the quads the flush is about to
/// draw, scaled together toward the edge or corner they sit by, or their
/// own middle when they are by none, like a marker on an enemy.
fn shrink_hud(system: &mut System) {
    // The console status pass flushes the battery sprite separately from
    // the scene's menu models. Remove it before any widescreen transform,
    // unless Battery Display shows it (`hud_display`).
    let battery = system.aim_mouse.as_ref().is_some_and(|mouse| mouse.row_settings.battery);
    if !battery && region::usa(system, system.cpu.regs[14]) == 0x00725828 {
        if let Some((at, quads)) = flushed_quads(system) {
            let kept: Vec<u8> = quads.chunks_exact(0x60).filter(|quad| {
                !(0..4).all(|corner| {
                    let at = corner * 0x18;
                    (382.0..=400.0).contains(&get(quad, at))
                        && (0.0..=13.0).contains(&get(quad, at + 4))
                })
            }).flatten().copied().collect();
            if kept.len() != quads.len() {
                let batch = system.cpu.regs[0];
                let first = read_word(system, batch + 0x40);
                system.memory.write_bytes(at, &kept);
                system.memory.write_bytes(batch + 0x38, &(at + kept.len() as u32).to_le_bytes());
                system.memory.write_bytes(batch + 0x3C, &(first + (kept.len() / 0x60) as u32).to_le_bytes());
            }
        }
    }
    let widen = widening(system);
    let recorded = drawing(system);
    let batch = system.cpu.regs[0];
    let size = system.aim_mouse.as_ref().filter(|mouse| {
        mouse.screens.contains(&(batch, 0)) || recorded == Some(Drawing::Narration)
    }).map_or(zakuro_gpu::TopSize::NATIVE, AimMouse::top_size);
    let stretch = if matches!(recorded, Some(Drawing::MenuTop(_) | Drawing::Cauldron(_))) {
        1.0
    } else {
        size.stretch()
    };
    if drawing(system).is_none() && (place_loading(system, widen) || place_pause_top(system, widen)) {
        return;
    }
    match drawing(system) {
        Some(Drawing::Portraits) => return place_portraits(system, widen),
        Some(Drawing::Mirrored(index)) => {
            if !place_battle_panel(system, index, widen) {
                place_mirrored(system, &MIRRORED[index], widen);
            }
            fade_mirrored(system, index);
            return;
        }
        Some(Drawing::PauseMenu(index)) => return place_pause_menu(system, widen, index),
        _ => {}
    }
    if drawing(system).is_none() && region::usa(system, system.cpu.regs[14]) == TRAINING_HUD {
        let scale = system.aim_mouse.as_ref().map_or(1.0, |aim_mouse| aim_mouse.hud_scale);
        if let Some((at, mut quads)) = flushed_quads(system) {
            place_training_hud(&mut quads, scale, widen);
            system.memory.write_bytes(at, &quads);
        }
        return;
    }
    // the rest of the top screen's 2D only narrower, on a wider one
    let hud = top_hud(system, region::usa(system, system.cpu.regs[14]));
    let scale = if hud { system.aim_mouse.as_ref().map_or(1.0, |aim_mouse| aim_mouse.hud_scale) } else { 1.0 };
    if scale == 1.0 && widen == 1.0 && stretch == 1.0 {
        return;
    }
    let batch = system.cpu.regs[0];
    let mut header = [0u8; 12];
    system.memory.read_bytes(batch + 0x38, &mut header);
    let word = |i: usize| u32::from_le_bytes(header[i * 4..i * 4 + 4].try_into().unwrap());
    let (end, count) = (word(0), word(1).wrapping_sub(word(2)));
    if count == 0 || count > 0x400 || end < count * 0x60 {
        return;
    }
    let mut quads = vec![0u8; (count * 0x60) as usize];
    system.memory.read_bytes(end - count * 0x60, &mut quads);
    let get = |quads: &[u8], at: usize| f32::from_le_bytes(quads[at..at + 4].try_into().unwrap());
    let corners = (0..quads.len()).step_by(0x18);
    let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
    for at in corners.clone() {
        for axis in 0..2 {
            let value = get(&quads, at + axis * 4);
            if !value.is_finite() {
                return;
            }
            min[axis] = min[axis].min(value);
            max[axis] = max[axis].max(value);
        }
    }
    // the whole screen, a fade or a flash, stays as it is, the narration's
    // line, as wide as it may be, doesn't. sprites spread over it, markers
    // on enemies say, each get narrower about their own middle
    let narration = drawing(system) == Some(Drawing::Narration);
    if !narration && (max[0] - min[0] > 300.0 || max[1] - min[1] > 200.0) {
        if widen == 1.0 && stretch == 1.0 {
            return;
        }
        for quad in quads.chunks_exact_mut(0x60) {
            let [left, top, right, bottom] = quad_bounds(quad);
            if right - left >= 390.0 && bottom - top >= 230.0 {
                continue;
            }
            let middle = [(left + right) * 0.5, (top + bottom) * 0.5];
            for corner in (0..0x60).step_by(0x18) {
                let x = get(quad, corner);
                let y = get(quad, corner + 4);
                if right - left < 390.0 {
                    set(quad, corner, middle[0] + (x - middle[0]) / widen);
                }
                set(quad, corner + 4, middle[1] + (y - middle[1]) / stretch);
            }
        }
        system.memory.write_bytes(end - count * 0x60, &quads);
        return;
    }
    let anchor = |min: f32, max: f32, size: f32| {
        if min < size * 0.12 {
            0.0
        } else if max > size * 0.88 {
            size
        } else {
            (min + max) * 0.5
        }
    };
    // the narration's line shrinks toward the middle of the bottom edge,
    // where it is put
    let anchor = if narration { [200.0, 240.0] } else { [anchor(min[0], max[0], 400.0), anchor(min[1], max[1], 240.0)] };
    let scales = [scale / widen, scale / stretch];
    for at in corners {
        for axis in 0..2 {
            let value = get(&quads, at + axis * 4);
            let pivot = if axis == 1 && !hud && !narration { 120.0 } else { anchor[axis] };
            let scaled = if axis == 1 && !hud && !narration && stretch == 1.0 {
                value
            } else {
                pivot + (value - pivot) * scales[axis]
            };
            quads[at + axis * 4..at + axis * 4 + 4].copy_from_slice(&scaled.to_le_bytes());
        }
    }
    system.memory.write_bytes(end - count * 0x60, &quads);
}

/// draws the reticle at the HUD's scale: its parts' size, made smaller once
/// before the first is drawn.
fn shrink_reticle(system: &mut System) {
    let scale = system.aim_mouse.as_ref().map_or(1.0, |aim_mouse| aim_mouse.hud_scale);
    if scale == 1.0 || system.cpu.regs[4] != 0 {
        return;
    }
    let at = system.cpu.regs[1];
    let mut size = [0u8; 4];
    system.memory.read_bytes(at, &mut size);
    let size = f32::from_le_bytes(size) * scale;
    system.memory.write_bytes(at, &size.to_le_bytes());
}

/// the Rust-placed Screens whose Layers have rules the Menu editor edits
/// (ADR 0019, step 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ruled {
    Loading,
    Dialog,
    Pause,
    Cauldron,
}

/// what of a Rust-placed Screen's Layer is drawn: all of its source box,
/// a part of it (the source box, then the part), or nothing now.
#[derive(Clone, Copy, Debug, PartialEq)]
enum RuledDrawn {
    Whole,
    Part([f32; 4], [f32; 4]),
    Absent,
}

impl Ruled {
    const ALL: [Ruled; 4] = [Ruled::Loading, Ruled::Dialog, Ruled::Pause, Ruled::Cauldron];

    fn named(name: &str) -> Option<Ruled> {
        Ruled::ALL.into_iter().find(|&which| AimMouse::ruled_name(which) == name)
    }
}

/// `ldrb r1, [r0, #0xf9]` in Profile Yes/No's notice sequencer (`0x001726E4`),
/// which drives the StreetPass / personal-info / "no Mii characters" notices
/// and transitions into the Mii Selector (`+0xf5 = 1`) after Birthday Entry.
const PROFILE_NOTICE: u32 = 0x0017_26F0;

/// Skip the StreetPass/personal-info notices (`+0xf9 == 0 -> 1 -> 2`) and the
/// post-birthday "no Mii characters" notice + Mii Selector (`+0xf9 == 3 -> 4`):
/// - On `+0xf9 == 0` (after Make changes? Yes/No), jump straight to `+0xf9 = 2`,
///   which opens Name Entry on Yes or saves and enters the Main Menu on No.
/// - On `+0xf9 == 3` (after Birthday Confirm), clear the Yes flag (`+0xf1` bit
///   `0x40`) and jump to `+0xf9 = 2`, saving Name and Birthday and entering the
///   Main Menu without launching the Mii Selector.
fn skip_profile_notices(system: &mut System) {
    let obj = system.cpu.regs[0];
    let mut state = [0u8];
    system.memory.read_bytes(obj + 0xF9, &mut state);
    match state[0] {
        0 => system.memory.write_bytes(obj + 0xF9, &[2]),
        3 => {
            let mut flags = [0u8];
            system.memory.read_bytes(obj + 0xF1, &mut flags);
            system.memory.write_bytes(obj + 0xF1, &[flags[0] & !0x40]);
            system.memory.write_bytes(obj + 0xF9, &[2]);
        }
        _ => {}
    }
}

/// `tst r0, #0x4000` in File Select's update (`0x002BBDE8`), where `r5` is the
/// File Select object, `r4` is 1 iff a book is outlined, and `r7` is non-zero
/// iff that book has save data.
const FILE_DELETE_CHECK: u32 = 0x002B_C480;
/// right after `bl #0x337fd0` in File Select's Delete Data State 2 (`0x003012B8`),
/// where `r4` is the File Select object.
const FILE_DELETE_CHORD_DONE: u32 = 0x0030_12C0;

impl AimMouse {
    /// Request opening File Select's native Delete Data confirmation Dialog for
    /// the currently outlined save slot (keyboard Delete).
    pub fn request_file_delete(&mut self, frame: u64) {
        self.file_delete_requested = Some(frame);
    }
}

fn check_file_delete(system: &mut System) {
    let frame = system.frames;
    let requested = system.aim_mouse.as_mut().and_then(|m| m.file_delete_requested.take());
    if !requested.is_some_and(|at| frame.saturating_sub(at) <= 6) {
        return;
    }
    let (obj, is_book, has_save) = (system.cpu.regs[5], system.cpu.regs[4], system.cpu.regs[7]);
    if is_book == 0 || has_save == 0 || read_word(system, obj + 0x270) != 0 {
        return;
    }
    system.memory.write_bytes(obj + 0x270, &1u32.to_le_bytes());
    if let Some(mouse) = system.aim_mouse.as_mut() {
        mouse.file_delete_skip_chord = true;
    }
}

fn finish_file_delete_chord(system: &mut System) {
    let skip = system.aim_mouse.as_mut().is_some_and(|m| std::mem::take(&mut m.file_delete_skip_chord));
    if !skip {
        return;
    }
    let obj = system.cpu.regs[4];
    // Undo the State 10 cancel from L not being held and satisfy State 2's 6-frame chord check
    // so the game's own State 2 exit runs and opens the native "Delete this file?" Dialog (State 3).
    system.memory.write_bytes(obj + 0x270, &2u32.to_le_bytes());
    let mut flags = [0u8];
    system.memory.read_bytes(obj + 0x278, &mut flags);
    system.memory.write_bytes(obj + 0x278, &[flags[0] | 4]);
    system.memory.write_bytes(obj + 0xD5, &[6u8]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mirrored_flush_fades_the_colour_its_alpha_comes_from() {
        use crate::memory::{MemoryState, Permission};
        let mut system = System::new(crate::Config::default());
        let context = 0x1400_0000u32;
        let quad = context + 0x3000 + 0x400;
        system.memory.map(context, 0x2000_0000, 0x4000, Permission::RW, MemoryState::Private);
        fn put(system: &mut System, at: u32, value: u32) { system.memory.write_bytes(0x1400_0000 + at, &value.to_le_bytes()); }
        let one = 1.0f32.to_bits();
        // the score's corner shown, the health bar's faded to a fifth
        for (at, value) in [(0x31B8, 1), (0x31BC, 3), (0x138, 0x38000), (0x150, one), (0x918, one), (0x38, quad + 0x60), (0x3C, 1)] {
            put(&mut system, at, value);
        }
        system.aim_mouse = Some(AimMouse { context: Some(context), ..AimMouse::default() });
        system.cpu.regs[0] = context;
        call_here(&mut system, 0, context, context, Drawing::Mirrored(POWERS_LIST), Vec::new());
        system.cpu.regs[14] = 0x00A1_1954;
        for (selector, vertex, constant) in [(2, 40, 200), (3, 200, 40), (4, 40, 40)] {
            for corner in 0..4 { system.memory.write_bytes(quad + corner * 0x18 + 0xC, &0xC8FF_FFFFu32.to_le_bytes()); }
            put(&mut system, CONSTANT_COLOUR, 0xC812_3456);
            put(&mut system, ALPHA_SELECTOR, selector);
            fade_mirrored(&mut system, POWERS_LIST);
            if selector != 2 {
                // the next flush of the call, with the same constant
                put(&mut system, ALPHA_SELECTOR, 3);
                fade_mirrored(&mut system, POWERS_LIST);
                assert_ne!(read_word(&mut system, context + 0x50) & CONSTANT_CHANGED, 0);
            }
            assert_eq!(read_word(&mut system, quad + 0xC), vertex << 24 | 0x00FF_FFFF);
            assert_eq!(read_word(&mut system, context + CONSTANT_COLOUR), constant << 24 | 0x0012_3456);
            let moved = std::mem::take(&mut system.aim_mouse.as_mut().unwrap().saved.as_mut().unwrap().moved);
            put_back(&mut system, &moved);
            assert_eq!(read_word(&mut system, context + CONSTANT_COLOUR), 0xC812_3456);
            system.aim_mouse.as_mut().unwrap().faded_constant = None;
        }
        // the hearts are in the other corner
        fade_mirrored(&mut system, CHAPTER_STRIP);
        assert_eq!(read_word(&mut system, context + CONSTANT_COLOUR), 0xC812_3456);
    }

    #[test]
    fn only_the_mirrored_hud_beside_native_elements_fades_with_them() {
        use hud_display::HudCorner::{Health, Score};
        let corners = |caller| [0, 1, 2, 3, 4, 5, 6, 7, 8].map(|index| mirrored_corner(index, caller));
        let elsewhere = [Some(Score), Some(Health), Some(Health), None, None, None, None, None, None];
        assert_eq!(corners(0x009E_A550), elsewhere, "the pickup's box, dialogue, bosses and Quit stay");
        let mut held = elsewhere;
        held[PICKUP] = Some(Health);
        assert_eq!(corners(TOP_UI_AFTER_HUD), held, "the item held goes with the health bar");
        assert_eq!(MIRRORED[CHAPTER_STRIP].site, 0x00A1_81CC);
        assert_eq!(MIRRORED[POWERS_LIST].site, 0x00A1_8400);
        assert_eq!(MIRRORED[SPECIAL_ORB].site, 0x00A1_8430);
    }

    #[test]
    fn every_region_boots_and_is_hooked() {
        for id in PROGRAM_IDS {
            assert!(kid_icarus(id) && ported(id));
        }
        assert!(!kid_icarus(0x0004_0000_0003_0700));
    }

    // The text loop draws every menu's words; interpreted, each File Select
    // replay of it cost about as much as the whole frame's compiled code.
    #[test]
    fn the_text_loop_stays_compiled() {
        const TEXT_LOOP: std::ops::Range<u32> = 0x00A35638..0x00A35C38;
        assert!(HINT_CAMERA.iter().all(|site| TEXT_LOOP.contains(site)));
        assert!(PLACES.iter().all(|place| !TEXT_LOOP.contains(place)), "a stop in the text loop interprets all of it");
    }

    #[test]
    fn the_font_calls_caller_stays_compiled() {
        const WORDS: std::ops::Range<u32> = 0x00A36AF8..0x00A36FB8;
        assert!(menu_top::FONT_CALL.iter().all(|site| WORDS.contains(site)));
        assert!(PLACES.iter().all(|place| !WORDS.contains(place)), "a stop in 0x00A36AF8 interprets all of it");
    }

    #[test]
    fn the_top_3d_builds_only_the_shown_eye() {
        let mut system = System::new(crate::Config::default());
        system.aim_mouse = Some(AimMouse::default());
        system.cpu.regs[15] = RIGHT_EYE_LAYER;
        apply(&mut system, RIGHT_EYE_LAYER);
        assert_eq!(system.cpu.regs[15], LEFT_EYE_AGAIN, "the right eye's switch, draw and flush are skipped");
    }

    #[test]
    fn cauldron_hint_is_placed_at_its_camera_call_and_put_back_once_copied() {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x14000000, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let projection = 0x14000000;
        let native: Vec<u8> = (0..16).flat_map(|i| (i as f32 + 1.0).to_bits().to_le_bytes()).collect();
        system.memory.write_bytes(projection, &native);
        let read = |system: &mut System| { let mut bytes = vec![0; 64]; system.memory.read_bytes(projection, &mut bytes); bytes };
        for (lr, placed) in [(HINT_CAMERA[0] + 4, true), (HINT_CAMERA[1] + 4, true), (0x00A36000, false)] {
            let mut mouse = AimMouse::default();
            mouse.menu_top.cauldron_font = true;
            system.aim_mouse = Some(mouse);
            system.cpu.regs[1] = projection;
            system.cpu.regs[14] = lr;
            cauldron_hint(&mut system, CAMERA_CALL);
            assert_eq!(read(&mut system) != native, placed, "lr {lr:08X}");
            cauldron_hint(&mut system, CAMERA_CALL_COPIED);
            assert_eq!(read(&mut system), native, "lr {lr:08X}");
        }
    }

    #[test]
    fn vehicle_actions_expire_and_follow_native_control_availability() {
        let mut system = armory_test_system();
        let object = 0x1400_0000;
        let context: u32 = 0x1400_1000;
        let panel = context + POWER_PANEL;
        system.memory.write_bytes(object + 0x140, &context.to_le_bytes());
        system.cpu.regs[0] = object;
        system.cpu.regs[1] = 0;
        system.aim_mouse = Some(AimMouse { battle_drawn: Some(0), ..AimMouse::default() });
        system.memory.write_bytes(panel + 0xF0, &1.0f32.to_le_bytes());
        vehicle_command(&mut system);
        assert!(system.aim_mouse.as_mut().unwrap().use_vehicle(0, false));
        system.memory.write_bytes(panel + POWER_COMMAND, &0x10u32.to_le_bytes());
        vehicle_command(&mut system);
        assert_eq!(read_word(&mut system, panel + POWER_COMMAND), 0x14);
        system.memory.write_bytes(panel + POWER_COMMAND, &0u32.to_le_bytes());
        vehicle_command(&mut system);
        assert_eq!(read_word(&mut system, panel + POWER_COMMAND), 0, "one activation per request");
        assert!(system.aim_mouse.as_mut().unwrap().use_vehicle(0, true));
        vehicle_command(&mut system);
        assert_eq!(read_word(&mut system, panel + POWER_COMMAND), 8);
        for disabled in [true, false] {
            system.memory.write_bytes(panel + POWER_COMMAND, &0u32.to_le_bytes());
            assert!(system.aim_mouse.as_mut().unwrap().use_vehicle(0, false));
            if disabled {
                system.memory.write_bytes(panel, &0x0010_0000u32.to_le_bytes());
            } else {
                system.memory.write_bytes(panel + 0xF0, &0.0f32.to_le_bytes());
            }
            vehicle_command(&mut system);
            assert_eq!(read_word(&mut system, panel + POWER_COMMAND), 0);
            assert!(!system.aim_mouse.as_mut().unwrap().use_vehicle(0, false));
            system.memory.write_bytes(panel, &0u32.to_le_bytes());
            system.memory.write_bytes(panel + 0xF0, &1.0f32.to_le_bytes());
            vehicle_command(&mut system);
        }
        assert!(system.aim_mouse.as_mut().unwrap().use_vehicle(0, false));
        system.frames = 4;
        vehicle_command(&mut system);
        assert_eq!(read_word(&mut system, panel + POWER_COMMAND), 0, "stale requests must not activate later");
        assert!(!system.aim_mouse.as_mut().unwrap().use_vehicle(4, false), "stale battle state must not accept input");
    }

    #[test]
    fn vehicle_camera_disable_does_not_discard_local_mouse_input() {
        let mut system = armory_test_system();
        let aim = 0x1400_0000;
        let stack = 0x1400_1000;
        system.aim_mouse = Some(AimMouse { captured: true, pending: [20.0, -4.0], ..AimMouse::default() });
        system.cpu.regs[4] = aim;
        system.cpu.regs[0] = 0;
        apply(&mut system, AIM_OWNERSHIP);
        // The vehicle's camera subsequently sets the combined disable flag.
        system.memory.write_bytes(aim + 0xD5, &[1]);
        system.memory.write_bytes(aim + 0x81, &[1]);
        assert!(mouse_on_ground(&mut system, aim));
        system.cpu.regs[13] = stack;
        system.cpu.vfp.regs[16] = 0.5f32.to_bits();
        apply(&mut system, AFTER_AIM_DELTA);
        assert_eq!(f32::from_bits(read_word(&mut system, stack + 8)), 40.0);
        assert_eq!(f32::from_bits(read_word(&mut system, stack + 12)), -8.0);

        system.aim_mouse.as_mut().unwrap().pending = [6.0, 2.0];
        system.cpu.regs[0] = 1;
        apply(&mut system, AIM_OWNERSHIP);
        assert!(!mouse_on_ground(&mut system, aim));
        apply(&mut system, AFTER_AIM_DELTA);
        assert_eq!(f32::from_bits(read_word(&mut system, stack + 8)), 40.0);
        assert_eq!(system.aim_mouse.as_ref().unwrap().pending, [6.0, 2.0]);
    }

    /// the mouse moves by the Air Battle sensitivity in the air and the
    /// Land Battle one on the ground.
    #[test]
    fn air_and_ground_take_their_own_sensitivity() {
        let mut system = armory_test_system();
        let aim = 0x1400_0000;
        let stack = 0x1400_1000;
        system.cpu.regs[4] = aim;
        system.cpu.regs[0] = 0;
        system.cpu.regs[13] = stack;
        system.cpu.vfp.regs[16] = 1.0f32.to_bits();
        for (ground, expected) in [(0u8, [20.0, -4.0]), (1, [5.0, -1.0])] {
            system.aim_mouse = Some(AimMouse { captured: true, pending: [10.0, -2.0], sensitivity: [2.0, 0.5], ..AimMouse::default() });
            apply(&mut system, AIM_OWNERSHIP);
            system.memory.write_bytes(aim + 0x81, &[ground]);
            system.memory.write_bytes(stack + 8, &[0; 8]);
            apply(&mut system, AFTER_AIM_DELTA);
            let delta = [read_word(&mut system, stack + 8), read_word(&mut system, stack + 12)].map(f32::from_bits);
            assert_eq!(delta, expected, "ground flag {ground}");
        }
    }

    /// Stick Aim and Gyro Aim reach the aim delta as a speed: the step's
    /// time does not divide them, a full lean turns STICK_TURN degrees a
    /// second times its sensitivity, a degree of gyro one degree, and on a
    /// wider top screen the air reticle moves as many degrees across it.
    #[test]
    fn stick_and_gyro_aim_add_a_speed() {
        let mut system = armory_test_system();
        let aim = 0x1400_0000;
        let stack = 0x1400_1000;
        system.cpu.regs[4] = aim;
        system.cpu.regs[0] = 0;
        system.cpu.regs[13] = stack;
        system.cpu.vfp.regs[16] = (1.0f32 / 30.0).to_bits();
        let per_degree = pixels_per_degree(AimMouse::default().half_width);
        let analog = AnalogAim { stick: [1.0, -0.5], stick_sensitivity: [1.0, 2.0], gyro: [10.0, 4.0] };
        for (ground, widen, expected) in [
            (0u8, 1.0, [STICK_TURN[0] + 10.0, -STICK_TURN[0] * 0.5 + 4.0]),
            (1, 1.0, [STICK_TURN[1] * 2.0 + 10.0, (-STICK_TURN[1] + 4.0) * LAND_PITCH]),
            (0, 2.0, [(STICK_TURN[0] + 10.0) / 2.0, -STICK_TURN[0] * 0.5 + 4.0]),
        ] {
            system.aim_mouse = Some(AimMouse { analog, widen, ..AimMouse::default() });
            apply(&mut system, AIM_OWNERSHIP);
            system.memory.write_bytes(aim + 0x81, &[ground]);
            system.memory.write_bytes(stack + 8, &[0; 8]);
            apply(&mut system, AFTER_AIM_DELTA);
            let delta = [read_word(&mut system, stack + 8), read_word(&mut system, stack + 12)].map(f32::from_bits);
            for axis in 0..2 {
                let wanted = expected[axis] * per_degree;
                assert!((delta[axis] - wanted).abs() < 1e-3 * wanted.abs().max(1.0), "ground {ground} widen {widen}: {delta:?}, wanted {wanted}");
            }
        }
        // a remote aim takes none of it
        system.aim_mouse = Some(AimMouse { analog, ..AimMouse::default() });
        system.cpu.regs[0] = 1;
        apply(&mut system, AIM_OWNERSHIP);
        system.memory.write_bytes(stack + 8, &[0; 8]);
        apply(&mut system, AFTER_AIM_DELTA);
        assert_eq!([read_word(&mut system, stack + 8), read_word(&mut system, stack + 12)], [0, 0]);
    }

    /// whatever the save says, the game applies the Circle Pad scheme, and
    /// leaves the rest of those words as they were; with circle_pad_only off
    /// it applies the save's own.
    #[test]
    fn controls_apply_the_circle_pad_scheme() {
        let mut system = armory_test_system();
        system.memory.map(0x1410_0000, 0x2010_0000, 0x20000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.memory.map(0x00D6_3000, 0x2030_0000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let save: u32 = 0x1410_0000;
        system.memory.write_bytes(SAVE, &save.to_le_bytes());
        for (circle_pad_only, moving, aiming) in [(true, 0x41u8, 0x5201_1801u32), (false, 0x40, 0x5241_1801)] {
            system.aim_mouse = Some(AimMouse { circle_pad_only, ..AimMouse::default() });
            system.memory.write_bytes(save + MOVE_WITH, &[0x40]);
            system.memory.write_bytes(save + AIM_WITH, &0x5241_1801u32.to_le_bytes());
            apply(&mut system, APPLY_CONTROLS);
            let mut byte = [0u8];
            system.memory.read_bytes(save + MOVE_WITH, &mut byte);
            assert_eq!((byte[0], read_word(&mut system, save + AIM_WITH)), (moving, aiming), "circle_pad_only {circle_pad_only}");
        }
    }

    /// the main menu's Step 1 picks the Circle Pad for the face buttons card.
    #[test]
    fn the_main_menus_step_one_picks_the_circle_pad() {
        let mut system = armory_test_system();
        system.aim_mouse = Some(AimMouse::default());
        for (card, picked) in [(0, 0), (1, 0)] {
            system.cpu.regs[1] = card;
            apply(&mut system, MOVE_CHOICE_PICK);
            assert_eq!(system.cpu.regs[1], picked);
        }
        system.aim_mouse = Some(AimMouse { circle_pad_only: false, ..AimMouse::default() });
        system.cpu.regs[1] = 1;
        apply(&mut system, MOVE_CHOICE_PICK);
        assert_eq!(system.cpu.regs[1], 1);
    }

    /// on Step 1 the face buttons card picked by keys or a touch is put
    /// back to the Circle Pad; on other pages the cursor is left alone.
    #[test]
    fn step_one_keeps_the_circle_pad_picked() {
        let mut system = armory_test_system();
        let pause = 0x1400_0000;
        system.aim_mouse = Some(AimMouse::default());
        system.cpu.regs[9] = pause;
        for (page, expected) in [(MOVE_CHOICE_PAGE, 1u32), (4, FACE_BUTTONS_CHOICE)] {
            system.memory.write_bytes(pause + PAUSE_STATE, &7u32.to_le_bytes());
            system.memory.write_bytes(pause + OPTIONS_PAGE, &page.to_le_bytes());
            system.memory.write_bytes(pause + OPTIONS_PAGE_NEXT, &page.to_le_bytes());
            system.memory.write_bytes(pause + PAUSE_CURSOR, &FACE_BUTTONS_CHOICE.to_le_bytes());
            keep_circle_pad_choice(&mut system);
            assert_eq!(read_word(&mut system, pause + PAUSE_CURSOR), expected, "page {page}");
        }
    }

    /// in a battle, a save on the face buttons has the game apply its
    /// controls from the frame's input fold, the save made the Circle
    /// Pad's first, and the fold goes on with its own r0 and lr after.
    #[test]
    fn a_face_buttons_save_is_applied_again_in_a_battle() {
        let mut system = armory_test_system();
        system.memory.map(0x1410_0000, 0x2010_0000, 0x20000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.memory.map(0x00D6_3000, 0x2030_0000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.memory.map(0x0029_B000, 0x2031_0000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let (save, global, controls): (u32, u32, u32) = (0x1410_0000, 0x1400_0100, 0x1400_0200);
        system.memory.write_bytes(SAVE, &save.to_le_bytes());
        system.memory.write_bytes(CONTROLS, &global.to_le_bytes());
        system.memory.write_bytes(global, &controls.to_le_bytes());
        system.memory.write_bytes(save + MOVE_WITH, &[0x40]);
        system.aim_mouse = Some(AimMouse { battle_drawn: Some(0), ..AimMouse::default() });
        system.frames = 1;
        (system.cpu.regs[0], system.cpu.regs[14], system.cpu.regs[15]) = (0x1400_0300, 0x0012_3456, INPUT_FRAME);
        apply(&mut system, INPUT_FRAME);
        assert_eq!((system.cpu.regs[0], system.cpu.regs[14], system.cpu.regs[15]), (controls, INPUT_FRAME, APPLY_CONTROLS));
        let mut byte = [0u8];
        system.memory.read_bytes(save + MOVE_WITH, &mut byte);
        assert_eq!(byte[0], 0x41, "the save is the Circle Pad's before the game reads it");
        // back from the call: the fold's own registers, and no second call
        system.cpu.regs[15] = INPUT_FRAME;
        apply(&mut system, INPUT_FRAME);
        assert_eq!((system.cpu.regs[0], system.cpu.regs[14], system.cpu.regs[15]), (0x1400_0300, 0x0012_3456, INPUT_FRAME));
        apply(&mut system, INPUT_FRAME);
        assert_eq!(system.cpu.regs[15], INPUT_FRAME, "a Circle Pad save is left alone");
    }

    fn panel_quad(bounds: UiBox) -> Vec<u8> {
        let mut quad = vec![0; 0x60];
        for (i, (x, y, u, v)) in [
            (bounds.min[0], bounds.min[1], 0.0, 1.0),
            (bounds.max[0], bounds.min[1], 1.0, 1.0),
            (bounds.min[0], bounds.max[1], 0.0, 0.0),
            (bounds.max[0], bounds.max[1], 1.0, 0.0),
        ].into_iter().enumerate() {
            for (offset, value) in [(0, x), (4, y), (0x10, u), (0x14, v)] {
                set(&mut quad, i * 0x18 + offset, value);
            }
            quad[i * 0x18 + 0xC..i * 0x18 + 0x10].copy_from_slice(&0x80FFFFFFu32.to_le_bytes());
        }
        quad
    }

    #[test]
    fn dialogue_images_fit_above_pits_head_without_stretching() {
        for hud in [0.5, 0.7, 1.0] {
            for widen in [1.0, 16.0 / 9.0 / (5.0 / 3.0), 21.0 / 9.0 / (5.0 / 3.0)] {
                for source in [UiBox { min: [112.0, 60.0], max: [208.0, 184.0] },
                    UiBox { min: [53.0, 56.0], max: [273.0, 184.0] }] {
                    let mut quad = panel_quad(source);
                    let original = quad.clone();
                    let area = illustration_area(hud, 0.5);
                    fit_ui(&mut quad, source, area, 400.0, widen, true);
                    let physical_x = |at| 400.0 + (get(&quad, at) - 400.0) * widen;
                    assert!(physical_x(0) >= area.min[0] - 0.001);
                    assert!((physical_x(0x18) - area.max[0]).abs() < 0.001);
                    assert!((get(&quad, 4) - 98.0 * hud).abs() < 0.001);
                    assert!(get(&quad, 0x34) <= 240.0 - 192.0 * 0.5 - 8.0 * hud + 0.001);
                    let ratio = (physical_x(0x18) - physical_x(0)) / (get(&quad, 0x34) - get(&quad, 4));
                    assert!((ratio - (source.max[0] - source.min[0]) / (source.max[1] - source.min[1])).abs() < 0.001);
                    for at in (0..0x60).step_by(0x18) {
                        assert_eq!(&quad[at + 8..at + 0x18], &original[at + 8..at + 0x18]);
                    }
                }
            }
        }
    }

    #[test]
    fn boss_title_tiles_keep_their_seam_and_uvs_when_clipped() {
        let source = UiBox { min: [0.0; 2], max: [320.0, 64.0] };
        let mut left = panel_quad(UiBox { min: [0.0; 2], max: [256.0, 240.0] });
        let mut right = panel_quad(UiBox { min: [256.0, 0.0], max: [320.0, 240.0] });
        for tile in [&mut left, &mut right] {
            clip_ui(tile, source);
            assert_eq!(get(tile, 0x34), 64.0);
            assert!((get(tile, 0x44) - (1.0 - 64.0 / 240.0)).abs() < 0.001);
            fit_ui(tile, source, boss_area(0.7, true), 200.0, 1.4, false);
        }
        assert_eq!(get(&left, 0x18), get(&right, 0));
        assert_eq!(get(&left, 0x4C), get(&right, 0x34));
    }

    #[test]
    fn boss_pickups_fit_between_the_card_portraits_and_subtitles() {
        for hud in [0.5, 0.7, 1.0] {
            for combat in [false, true] {
                let boss = boss_area(hud, combat);
                let pickup = pickup_below_boss(hud, 0.5, combat);
                assert!(pickup.valid());
                assert!(pickup.min[1] >= boss.max[1] + 8.0 * hud);
                assert!(pickup.min[0] >= 128.0 && pickup.max[0] <= 272.0);
                assert!(pickup.max[1] <= 240.0 - 48.0 * hud);
                let image = illustration_area(hud, 0.5);
                assert!(boss.max[0] <= image.min[0] || boss.max[1] <= image.min[1]);
            }
        }
    }

    #[test]
    fn mirrored_calls_expire_by_ui_pass_instead_of_vblank_time() {
        let kept = MirroredCall { call: Recorded { target: 0, regs: [0; 4], floats: [0; 8], matrices: None }, pass: 10, bounds: None, material: [0; 4] };
        assert!(kept.for_pass(11));
        assert!(kept.for_pass(11)); // the shared list serves both eyes
        assert!(!kept.for_pass(12)); // no intervening bottom recording
        assert!(!kept.for_pass(10));
        assert!(!kept.for_pass(9));
    }

    #[test]
    fn subtitles_follow_the_games_option_and_the_screen_mode() {
        let mut system = armory_test_system();
        system.memory.map(0x00D6_3000, 0x2030_0000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.memory.map(0x1410_0000, 0x2040_0000, 0x20000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let (context, back, save) = (0x1400_0000, 0x0060_0000, 0x1410_0000u32);
        system.memory.write_bytes(SAVE, &save.to_le_bytes());
        // (flags, one screen, message, the game's drawing skipped)
        for (flags, one_screen, message, skipped) in [
            // Upper: the port's copy instead, in either mode
            (0x400, true, context + NARRATION, true), (0x400, false, context + NARRATION, true),
            // Lower: the game's own on the bottom with two screens, nothing on one
            (0x800, false, context + NARRATION, false), (0x800, true, context + NARRATION, true),
            // Off: nothing
            (0, false, context + NARRATION, true), (0, true, context + NARRATION, true),
            // any other message is drawn
            (0, true, context + 0x100, false),
        ] {
            system.memory.write_bytes(save + SAVE_SUBTITLES, &(0x1234_0000u32 | flags).to_le_bytes());
            system.aim_mouse = Some(AimMouse { narration_on_top: one_screen, ..AimMouse::default() });
            system.cpu.regs[0] = message;
            system.cpu.regs[1] = context;
            system.cpu.regs[14] = back;
            system.cpu.regs[15] = DRAW_MESSAGE_LINE;
            hide_subtitles(&mut system);
            assert_eq!(system.cpu.regs[15] == back, skipped, "flags {flags:X}, one screen {one_screen}, message {message:08X}");
        }
        // The native Upper draw must reach the subtitle hook in either Score Display state.
        for score in [true, false] {
            system.aim_mouse.as_mut().unwrap().row_settings.score = score;
            for (message, skipped) in [(context + NARRATION, true), (context + 0x100, false)] {
                system.cpu.regs[0] = message;
                system.cpu.regs[1] = context;
                system.cpu.regs[14] = back;
                system.cpu.regs[15] = DRAW_MESSAGE_LINE_TOP;
                apply(&mut system, DRAW_MESSAGE_LINE_TOP);
                assert_eq!(system.cpu.regs[15] == back, skipped, "top, score {score}, message {message:08X}");
            }
        }
        // the port's own copy is never skipped
        system.memory.write_bytes(save + SAVE_SUBTITLES, &0x400u32.to_le_bytes());
        system.aim_mouse = Some(AimMouse { narration_on_top: true, saved: Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32],
            drawing: Drawing::Narration, moved: Vec::new() }), ..AimMouse::default() });
        system.cpu.regs[0] = context + NARRATION;
        system.cpu.regs[15] = DRAW_MESSAGE_LINE;
        hide_subtitles(&mut system);
        assert_eq!(system.cpu.regs[15], DRAW_MESSAGE_LINE);
    }

    #[test]
    fn narration_stays_centered_at_the_shared_training_return_address() {
        let mut system = armory_test_system();
        let batch = 0x1400_0000;
        let vertices = batch + 0x1000;
        system.cpu.regs[0] = batch;
        system.cpu.regs[14] = TOP_UI_AFTER_HUD;
        for (offset, value) in [(0x38, vertices + 0x60), (0x3C, 1), (0x40, 0)] {
            system.memory.write_bytes(batch + offset, &value.to_le_bytes());
        }
        for hud in [0.5, 0.7, 1.0] {
            for widen in [1.0, 16.0 / 9.0 / (5.0 / 3.0), 21.0 / 9.0 / (5.0 / 3.0)] {
                let mut quad = panel_quad(UiBox { min: [100.0, 202.0], max: [300.0, 232.0] });
                system.memory.write_bytes(vertices, &quad);
                system.aim_mouse = Some(AimMouse { hud_scale: hud, widen, screens: vec![(batch, 0)],
                    saved: Some(Saved { regs: system.cpu.regs, cpsr: system.cpu.cpsr, vfp: system.cpu.vfp.regs,
                        drawing: Drawing::Narration, moved: Vec::new() }), ..AimMouse::default() });
                shrink_hud(&mut system);
                system.memory.read_bytes(vertices, &mut quad);
                assert!(((get(&quad, 0) + get(&quad, 0x18)) * 0.5 - 200.0).abs() < 0.001);
                assert!((get(&quad, 0x18) - get(&quad, 0) - 200.0 * hud / widen).abs() < 0.001);
                assert!((get(&quad, 0x34) - (240.0 - 8.0 * hud)).abs() < 0.001);
            }
        }
    }

    #[test]
    fn training_panels_keep_their_slices_joined() {
        // Adjacent slices in each corner, as submitted in the shared batch.
        let boxes = [(2.0, 39.0), (39.0, 87.0), (233.0, 269.0), (269.0, 383.0)];
        for widen in [1.0, 16.0 / 10.0, 21.0 / 10.0] {
            let mut quads = vec![0; boxes.len() * 0x60];
            for (index, (left, right)) in boxes.into_iter().enumerate() {
                for (corner, (x, y)) in [(left, 200.0), (right, 200.0), (right, 242.0), (left, 242.0)].into_iter().enumerate() {
                    set(&mut quads, index * 0x60 + corner * 0x18, x);
                    set(&mut quads, index * 0x60 + corner * 0x18 + 4, y);
                }
            }
            place_training_hud(&mut quads, 0.7, widen);
            assert_eq!(get(&quads, 0x18), get(&quads, 0x60));
            assert_eq!(get(&quads, 2 * 0x60 + 0x18), get(&quads, 3 * 0x60));
            assert!((get(&quads, 4) - 212.0).abs() < 0.001);
            assert!((get(&quads, 0x18) - 39.0 * 0.7 / widen).abs() < 0.001);
            assert!((get(&quads, 3 * 0x60 + 0x18) - (400.0 - 17.0 * 0.7 / widen)).abs() < 0.001);
        }
    }

    /// a screen's projection placed on the top screen takes each pixel of
    /// it where the placement puts it, at the top's width and the bottom's.
    #[test]
    fn a_placed_projection_moves_each_pixel_as_placed() {
        for source_width in [400.0_f32, 320.0] {
            let half = source_width * 0.5;
            // a pixel (x, y) in, -y/120 + 1 and -x/half + 1 out
            let rows: [f32; 16] = [0.0, -1.0 / 120.0, 0.0, 1.0, -1.0 / half, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
            let mut matrix: Vec<u32> = rows.iter().map(|value| value.to_bits()).collect();
            let place = Placement { from: [20.0, 10.0, 200.0, 100.0], to: [150.0, 30.0, 100.0, 70.0] };
            place_projection(&mut matrix, place, source_width);
            let m: Vec<f32> = matrix.iter().map(|word| f32::from_bits(*word)).collect();
            for point in [[20.0, 10.0], [120.0, 60.0], [220.0, 110.0]] {
                let [x, y] = place.map_point(point);
                let row = |r: usize| m[r * 4] * point[0] + m[r * 4 + 1] * point[1] + m[r * 4 + 3];
                assert!((row(0) - (1.0 - y / 120.0)).abs() < 1e-4 && (row(1) - (1.0 - x / 200.0)).abs() < 1e-4, "{source_width} {point:?}");
            }
        }
    }

    /// the Cauldron's touches read the placements its drawing does: the
    /// dial over the bar, lighting the bar's cursor name, a press of it
    /// going along the bar at the dial's height and staying with it past
    /// every Control, and Move Out only on its button.
    /// the Cauldron's backdrop: the top's clear while it is shown, cool
    /// blue below 2.0, red from it, fading over 0.3 s; every other fill, and
    /// every fill with it off, is the game's.
    #[test]
    fn the_cauldron_backdrop_fades_between_blue_and_red() {
        let mut aim_mouse = AimMouse { cauldron_on_top: true, ..AimMouse::default() };
        let (blue, red) = (cauldron_backdrop_colour(0.0), cauldron_backdrop_colour(1.0));
        assert_eq!(aim_mouse.memory_fill_value(5, CAULDRON_TOP_COLOUR, 4, 0), 0, "not shown");
        aim_mouse.transform.mark_cauldron(10, 0x1400_0000, false, 1.0, Some(1.5));
        assert_eq!(aim_mouse.memory_fill_value(10, CAULDRON_TOP_COLOUR, 4, 0), blue);
        assert_eq!(aim_mouse.memory_fill_value(10, 0x1808_0000 + 0x80000 * 2, 4, 0), 0, "another buffer");
        let mut last = blue;
        for frame in 11..=10 + CAULDRON_FADE as u64 {
            aim_mouse.transform.mark_cauldron(frame, 0x1400_0000, false, 1.0, Some(5.0));
            let colour = aim_mouse.memory_fill_value(frame, CAULDRON_TOP_COLOUR, 4, 0);
            let (r, b) = (colour >> 24, (colour >> 8) & 0xFF);
            assert!(r >= last >> 24 && b <= (last >> 8) & 0xFF, "no hard cut: {colour:08X} after {last:08X}");
            if frame < 10 + CAULDRON_FADE as u64 {
                assert!(colour != blue && colour != red, "between them at {frame}");
            }
            last = colour;
        }
        assert_eq!(last, red);
        aim_mouse.cauldron_on_top = false;
        assert_eq!(aim_mouse.memory_fill_value(31, CAULDRON_TOP_COLOUR, 4, 7), 7, "the flag off is the game's");
    }

    #[test]
    fn cauldron_touches_follow_its_placements() {
        let mut transform = ScreenTransform::default();
        transform.mark_cauldron(10, 0, false, 1.0, Some(4.0));
        let mut aim_mouse = AimMouse { transform, cauldron_on_top: true, ..AimMouse::default() };
        let layout = aim_mouse.transform.cauldron_layout(11).unwrap();
        let (bar, dial, move_out) =
            (layout.place(CauldronRole::Bar).unwrap(), layout.place(CauldronRole::Dial).unwrap(), layout.place(CauldronRole::MoveOut).unwrap());
        let middle = |place: Placement| [place.to[0] + place.to[2] * 0.5, place.to[1] + place.to[3] * 0.5];
        let [x, y] = middle(dial);
        let bottom_x = bar.unmap_x(x);
        assert_eq!(aim_mouse.top_screen_touch(11, x, y, false), Some((bottom_x, 60.0)));
        assert_eq!(aim_mouse.hovered_part, Some(0));
        assert_eq!(aim_mouse.cursor_wanted, Some(0));
        // held, off every Control, it still drags along the bar
        aim_mouse.top_screen_touch(11, x, y, true);
        let off = bar.map_x(bottom_x + 40.0);
        assert_eq!(aim_mouse.top_screen_touch(11, off, 5.0, true), Some(((bottom_x + 40.0).clamp(0.0, 319.0), 60.0)));
        aim_mouse.top_screen_touch(11, off, 5.0, false);
        // the bar beside the dial is the bar's, the bottom screen's point under it
        let [bar_x, bar_y] = [bar.to[0] + 2.0, middle(bar)[1]];
        assert_eq!(aim_mouse.top_screen_touch(11, bar_x, bar_y, false), Some((bar.unmap_x(bar_x), bar.unmap_point([bar_x, bar_y])[1])));
        // Move Out's place has room around its button that is not touched
        let [left, top, _, _] = move_out.to;
        aim_mouse.top_screen_touch(11, left + 0.5, top + 0.5, false);
        assert_ne!(aim_mouse.hovered_part, Some(3));
        let button = move_out.to_box([55.0, 182.0, 210.0, 58.0]);
        aim_mouse.top_screen_touch(11, button[0] + button[2] * 0.5, button[1] + button[3] * 0.5, false);
        assert_eq!((aim_mouse.hovered_part, aim_mouse.cursor_wanted), (Some(3), Some(1)));
        // shown no more, nothing is touched
        assert_eq!(aim_mouse.top_screen_touch(20, x, y, false), None);
    }

    /// a touch of the top screen's pause menu touches the bottom screen
    /// where the same thing is, by the edges too, and nothing beside what
    /// went to them.
    #[test]
    fn pause_menu_touches_follow_the_edges() {
        let mut transform = ScreenTransform::default();
        transform.mark_drawn(10, 0);
        let mut aim_mouse = AimMouse { transform, ..AimMouse::default() };
        // the main page drawn by the edges, Resume, Retreat, Options, Remove Display
        aim_mouse.edges_drawn = Some(10);
        assert_eq!(aim_mouse.pause_menu_touch(11, 60.0, 83.0), Some((60.0, 83.0)));
        assert_eq!(aim_mouse.pause_menu_touch(11, 330.0, 83.0), Some((250.0, 83.0)));
        assert_eq!(aim_mouse.pause_menu_touch(11, 200.0, 134.0), Some((160.0, 134.0)));
        assert_eq!(aim_mouse.pause_menu_touch(11, 340.0, 222.0), Some((260.0, 222.0)));
        // between Resume and Retreat, and left of Remove Display
        assert_eq!(aim_mouse.pause_menu_touch(11, 200.0, 83.0), None);
        assert_eq!(aim_mouse.pause_menu_touch(11, 250.0, 222.0), None);
        // a page of Options, all of it in the middle
        assert_eq!(aim_mouse.pause_menu_touch(20, 60.0, 83.0), Some((20.0, 83.0)));
        assert_eq!(aim_mouse.pause_menu_touch(20, 20.0, 83.0), None);
    }

    /// the Retreat Dialog's touches follow its own panel rule: where its
    /// No is drawn, in the panel's box, a touch reaches No on the bottom
    /// screen; the Pause rules under it do not move it, and a hidden panel
    /// takes no touches.
    #[test]
    fn retreat_dialog_touches_follow_its_own_panel_rule() {
        let mut transform = ScreenTransform::default();
        transform.mark_drawn(10, 0);
        transform.mark_drawn(10, 1);
        let mut aim_mouse = AimMouse { transform, edges_drawn: Some(10), ..AimMouse::default() };
        // No, 36..155 by 154..188 on the bottom screen, in the middle by default
        assert_eq!(aim_mouse.pause_menu_touch(11, 135.0, 170.0), Some((95.0, 170.0)));

        let mut dialog = DialogRules::default();
        dialog.panel = LayerRule::new(Role::Board, Anchor::TOP_LEFT, [100.0, 20.0], [160.0, 120.0], ScaleMode::Fixed, true);
        aim_mouse.set_dialog_rules(dialog);
        assert_eq!(aim_mouse.pause_menu_touch(11, 147.5, 105.0), Some((95.0, 170.0)));
        assert_eq!(aim_mouse.pause_menu_touch(11, 135.0, 170.0), None, "outside the moved panel");

        let mut pause = aim_mouse.pause_rules();
        pause.rule_mut(QuadRole::Center).offset[0] = 0.0;
        pause.rule_mut(QuadRole::Center).visible = false;
        aim_mouse.set_pause_rules(pause);
        assert_eq!(aim_mouse.pause_menu_touch(11, 147.5, 105.0), Some((95.0, 170.0)), "Pause's rules leave the dialog alone");

        dialog.panel.visible = false;
        aim_mouse.set_dialog_rules(dialog);
        assert_eq!(aim_mouse.pause_menu_touch(11, 147.5, 105.0), None);
    }

    /// the layout editor edits the Midstage Loading's parts while it is the
    /// Screen last drawn, and only with Pause on the top screen.
    #[test]
    fn the_editor_edits_the_midstage_loading() {
        let mut transform = ScreenTransform::default();
        transform.mark_loading(10);
        let mut aim_mouse = AimMouse { transform, pause_on_top: true, ..AimMouse::default() };
        let names: Vec<String> = aim_mouse.editor_layers().into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["Tip bar #0", "Tip #1", "Loading orb #2", "Midstage Progress #3"]);
        assert!(aim_mouse.editor_ruled_screen() == Some("Midstage Loading") && aim_mouse.editor_scripted_index().is_none());
        aim_mouse.set_editor_layer(2, [10.0, 20.0, 30.0, 40.0]);
        let moved = aim_mouse.editor_layers()[2].1;
        assert!(moved.iter().zip([10.0, 20.0, 30.0, 40.0]).all(|(a, b)| (a - b).abs() < 1e-3), "{moved:?}");
        aim_mouse.set_editor_layer_visible(3, false);
        assert_eq!(aim_mouse.editor_layer_visibility(), [true, true, true, false]);
        assert!(!aim_mouse.loading_rules().rule(LoadingRole::Progress).visible);
        aim_mouse.pause_on_top = false;
        assert!(aim_mouse.editor_layers().is_empty() && aim_mouse.editor_ruled_screen().is_none());
    }

    /// the pause menu left on the bottom screen still pauses the battle, for
    /// the mouse to be let go, but the top screen has nothing of it to touch.
    #[test]
    fn a_pause_menu_left_below_is_shown_but_not_touched_above() {
        let mut transform = ScreenTransform::default();
        transform.mark_drawn(10, 0);
        let mut aim_mouse = AimMouse { transform, battle_drawn: Some(10), pause_on_top: false, menus_on_top: false, ..AimMouse::default() };
        assert!(aim_mouse.pause_menu_shown(11) && !aim_mouse.in_battle(11));
        assert_eq!(aim_mouse.top_screen_touch(11, 200.0, 120.0, true), None);
    }

    /// and the dialog's rules leave Pause alone once it is gone.
    #[test]
    fn retreat_dialog_rules_leave_pause_touches_alone() {
        let mut transform = ScreenTransform::default();
        transform.mark_drawn(10, 0);
        let mut aim_mouse = AimMouse { transform, edges_drawn: Some(10), ..AimMouse::default() };
        let mut dialog = DialogRules::default();
        dialog.panel.visible = false;
        aim_mouse.set_dialog_rules(dialog);
        assert_eq!(aim_mouse.pause_menu_touch(11, 200.0, 134.0), Some((160.0, 134.0)));
    }

    /// a rule hidden from the top screen's drawing takes no touches there,
    /// and showing it puts its Control back.
    #[test]
    fn hidden_pause_rules_take_no_touches() {
        let mut transform = ScreenTransform::default();
        transform.mark_drawn(10, 0);
        let mut aim_mouse = AimMouse { transform, edges_drawn: Some(10), ..AimMouse::default() };
        let mut rules = aim_mouse.pause_rules();
        rules.rule_mut(QuadRole::LeftButton).visible = false;
        rules.rule_mut(QuadRole::RightButton).visible = false;
        rules.rule_mut(QuadRole::Corner).visible = false;
        aim_mouse.set_pause_rules(rules);
        // Resume, Retreat and Remove Display are drawn nowhere, so a touch
        // where they show touches nothing, while Options' page keeps its own.
        assert_eq!(aim_mouse.pause_menu_touch(11, 60.0, 83.0), None);
        assert_eq!(aim_mouse.pause_menu_touch(11, 330.0, 83.0), None);
        assert_eq!(aim_mouse.pause_menu_touch(11, 340.0, 222.0), None);
        assert_eq!(aim_mouse.pause_menu_touch(11, 200.0, 134.0), Some((160.0, 134.0)));

        let mut rules = aim_mouse.pause_rules();
        rules.rule_mut(QuadRole::LeftButton).visible = true;
        rules.rule_mut(QuadRole::RightButton).visible = true;
        rules.rule_mut(QuadRole::Corner).visible = true;
        aim_mouse.set_pause_rules(rules);
        assert_eq!(aim_mouse.pause_menu_touch(11, 60.0, 83.0), Some((60.0, 83.0)));
        assert_eq!(aim_mouse.pause_menu_touch(11, 330.0, 83.0), Some((250.0, 83.0)));
        assert_eq!(aim_mouse.pause_menu_touch(11, 340.0, 222.0), Some((260.0, 222.0)));

        // hiding one edge Control leaves the other one touchable.
        let mut rules = aim_mouse.pause_rules();
        rules.rule_mut(QuadRole::LeftButton).visible = false;
        aim_mouse.set_pause_rules(rules);
        assert_eq!(aim_mouse.pause_menu_touch(11, 60.0, 83.0), None);
        assert_eq!(aim_mouse.pause_menu_touch(11, 330.0, 83.0), Some((250.0, 83.0)));

        // and a hidden middle takes the page's touches away.
        let mut rules = aim_mouse.pause_rules();
        rules.rule_mut(QuadRole::Center).visible = false;
        aim_mouse.set_pause_rules(rules);
        assert_eq!(aim_mouse.pause_menu_touch(11, 200.0, 134.0), None);
    }

    /// a menu takes a click while it is shown, over a part it outlines that
    /// was found where the mouse still is, and not otherwise.
    #[test]
    fn menus_take_clicks_over_their_parts() {
        let mut aim_mouse = AimMouse { menu_hover: true, ..AimMouse::default() };
        aim_mouse.hover(Some((160.0, 80.0)));
        aim_mouse.menu_screen = Some((0, 0x1404_E918, 10));
        aim_mouse.menu_looked = Some(((160.0, 80.0), 10));
        // nothing found there yet
        assert!(!aim_mouse.menu_click(11));
        aim_mouse.menu_part = Some(Found { hash: 0xA70D_5C64, name: 0x14B9_51A0, element: 0x1406_D9D0, part: 0 });
        assert!(aim_mouse.menu_click(11));
        // the menu gone, or the mouse moved since
        assert!(!aim_mouse.menu_click(20));
        aim_mouse.hover(Some((161.0, 80.0)));
        assert!(!aim_mouse.menu_click(11));
        // or the mouse's menus off
        aim_mouse.hover(Some((160.0, 80.0)));
        aim_mouse.menu_hover = false;
        assert!(!aim_mouse.menu_click(11));
    }

    fn clickable_menu() -> AimMouse {
        let mut mouse = AimMouse { menu_hover: true, ..AimMouse::default() };
        mouse.hover(Some((160.0, 80.0)));
        mouse.menu_screen = Some((0, 0x1404_E918, 10));
        mouse.menu_looked = Some(((160.0, 80.0), 10));
        mouse.menu_part = Some(Found { hash: FILE_PARTS[0], name: 0x14B9_51A0, element: 0x1406_D9D0, part: 0 });
        mouse
    }

    #[test]
    fn short_menu_press_clicks_only_on_release() {
        let mut mouse = clickable_menu();
        assert_eq!(mouse.menu_touch(10, true), None);
        assert!(!mouse.menu_click);
        assert_eq!(mouse.menu_touch(11, true), None);
        assert_eq!(mouse.menu_touch(12, false), None);
        assert!(std::mem::take(&mut mouse.menu_click));
        mouse.menu_touch(13, false);
        assert!(!mouse.menu_click);
    }

    #[test]
    fn wheel_fractions_stay_with_the_menu_and_never_click() {
        let mut mouse = clickable_menu();
        mouse.menu_screen.as_mut().unwrap().0 = 18;
        assert!(mouse.scroll_menu(10, [0.0, 0.25]));
        assert!(mouse.scroll_menu(11, [0.0, 0.75]));
        assert_eq!(mouse.menu_wheel.unwrap().2, [0.0, 1.0]);
        assert!(!mouse.menu_click);
        mouse.menu_screen = Some((18, 0x1405_0000, 12));
        assert!(mouse.scroll_menu(12, [1.0, 0.0]));
        assert_eq!(mouse.menu_wheel.unwrap().2, [1.0, 0.0]);
        assert!(!mouse.scroll_menu(16, [0.0, 1.0]));
        mouse.captured = true;
        assert!(!mouse.scroll_menu(12, [0.0, 1.0]));
        mouse.captured = false;
        mouse.menu_button_down = true;
        assert!(!mouse.scroll_menu(12, [0.0, 1.0]));
        mouse.menu_button_down = false;
        assert!(!mouse.scroll_menu(12, [f32::NAN, 0.0]));
    }

    fn armory_test_system() -> System {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x1400_0000, 0x2000_0000, 0x10000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system
    }

    #[test]
    fn a_projection_rebuilt_for_a_new_width_is_not_put_back_over() {
        let mut system = armory_test_system();
        let (camera, lens) = (0x1400_0000, 0x1400_0100);
        let projection = |system: &mut System| {
            let mut bytes = [0u8; 64];
            system.memory.read_bytes(camera + 0x6C, &mut bytes);
            bytes
        };
        // what the game's lens virtual builds, at the aspect it is given
        let build = |system: &mut System, aspect: f32| {
            let mut m = [0.0f32; 16];
            (m[1], m[4], m[10], m[11], m[14]) = (3.33, -3.33 / aspect, 1.0, 1.0, -1.0);
            let bytes: Vec<u8> = m.iter().flat_map(|value| value.to_le_bytes()).collect();
            system.memory.write_bytes(camera + 0x6C, &bytes);
            let flags = read_word(system, camera + 8) | 4;
            system.memory.write_bytes(camera + 8, &flags.to_le_bytes());
        };
        for (at, value) in [(camera + 4, lens), (camera + 8, 0x73), (lens, PERSPECTIVE_LENS),
            (lens + LENS_FOVY, 0.785f32.to_bits()), (lens + LENS_ASPECT, (5.0f32 / 3.0).to_bits())] {
            system.memory.write_bytes(at, &value.to_le_bytes());
        }
        system.aim_mouse = Some(AimMouse::default());
        system.cpu.regs[0] = camera;
        widen_view(&mut system);
        build(&mut system, 5.0 / 3.0);
        let native = projection(&mut system);
        // a placed part leaves the game's projection as it was
        let mut moved = Vec::new();
        crop_camera(&mut system, camera, [0.0, 0.0, 100.0, 60.0], [400.0, 240.0], true, &mut moved);
        assert_ne!(projection(&mut system), native);
        put_back(&mut system, &moved);
        assert_eq!(projection(&mut system), native);
        // the window widens while a part is placed: the game builds the
        // projection again when asked, and the part's end must keep that one
        let mut moved = Vec::new();
        crop_camera(&mut system, camera, [0.0, 0.0, 100.0, 60.0], [400.0, 240.0], true, &mut moved);
        system.aim_mouse.as_mut().unwrap().widen = 1.8;
        widen_view(&mut system);
        assert_eq!(read_word(&mut system, camera + 8) & 4, 0);
        build(&mut system, 3.0);
        let wider = projection(&mut system);
        put_back(&mut system, &moved);
        assert_eq!(projection(&mut system), wider, "the camera keeps the projection built for the new width");
    }

    #[test]
    fn the_field_of_view_scales_top_lenses_and_saves_the_games() {
        let mut system = armory_test_system();
        let (camera, lens) = (0x1400_0000, 0x1400_0100);
        let fovy = |system: &mut System| f32::from_bits(read_word(system, lens + LENS_FOVY));
        for (at, value) in [(camera + 4, lens), (camera + 8, 0x77), (lens, PERSPECTIVE_LENS),
            (lens + LENS_FOVY, 0.785f32.to_bits()), (lens + LENS_ASPECT, TOP_ASPECT.to_bits())] {
            system.memory.write_bytes(at, &value.to_le_bytes());
        }
        // out of a battle, the menus keep the game's
        system.aim_mouse = Some(AimMouse { field_of_view: 1.2, ..AimMouse::default() });
        system.cpu.regs[0] = camera;
        widen_view(&mut system);
        assert_eq!(fovy(&mut system), 0.785);
        system.aim_mouse = Some(AimMouse { field_of_view: 1.2, battle_drawn: Some(system.frames), ..AimMouse::default() });
        widen_view(&mut system);
        let wide = 2.0 * ((0.785f32 * 0.5).tan() * 1.2).atan();
        assert_eq!(fovy(&mut system), wide);
        widen_view(&mut system);
        assert_eq!(fovy(&mut system), wide, "scaled once");
        let widened = unwiden_lenses(&mut system);
        assert_eq!(fovy(&mut system), 0.785);
        rewiden_lenses(&mut system, &widened);
        assert_eq!(fovy(&mut system), wide);
        // the game zooms: its new field of view is scaled in turn
        system.memory.write_bytes(lens + LENS_FOVY, &0.5f32.to_le_bytes());
        widen_view(&mut system);
        assert_eq!(fovy(&mut system), 2.0 * ((0.5f32 * 0.5).tan() * 1.2).atan());
        // a flight's opening lens, a hair narrower than 5:3, is scaled too
        system.memory.write_bytes(lens + LENS_ASPECT, &1.66561f32.to_le_bytes());
        system.memory.write_bytes(lens + LENS_FOVY, &0.785f32.to_le_bytes());
        system.aim_mouse = Some(AimMouse { field_of_view: 1.2, battle_drawn: Some(system.frames), ..AimMouse::default() });
        widen_view(&mut system);
        assert_eq!(fovy(&mut system), 2.0 * ((0.785f32 * 0.5).tan() * 1.2).atan());
        // the bottom screen's lens keeps the game's
        system.memory.write_bytes(lens + LENS_ASPECT, &(4.0f32 / 3.0).to_le_bytes());
        system.memory.write_bytes(lens + LENS_FOVY, &0.785f32.to_le_bytes());
        system.aim_mouse = Some(AimMouse { field_of_view: 1.2, battle_drawn: Some(system.frames), ..AimMouse::default() });
        widen_view(&mut system);
        assert_eq!(fovy(&mut system), 0.785);
    }

    #[test]
    fn four_three_lens_preserves_horizontal_field_of_view() {
        let mut system = armory_test_system();
        let (camera, lens) = (0x1400_0000, 0x1400_0100);
        let native_fovy = 0.785_f32;
        for (at, value) in [(camera + 4, lens), (camera + 8, 0x77), (lens, PERSPECTIVE_LENS),
            (lens + LENS_FOVY, native_fovy.to_bits()), (lens + LENS_ASPECT, TOP_ASPECT.to_bits())] {
            system.memory.write_bytes(at, &value.to_le_bytes());
        }
        system.aim_mouse = Some(AimMouse::default());
        system.cpu.regs[0] = camera;
        system.aim_mouse.as_mut().unwrap().set_top_size(zakuro_gpu::TopSize::FOUR_THREE);
        widen_view(&mut system);
        widen_view(&mut system);
        let aspect = f32::from_bits(read_word(&mut system, lens + LENS_ASPECT));
        let fovy = f32::from_bits(read_word(&mut system, lens + LENS_FOVY));
        assert!((aspect - 4.0 / 3.0).abs() < 0.00001);
        assert!(fovy > native_fovy);
        assert!(((fovy * 0.5).tan() * aspect - (native_fovy * 0.5).tan() * TOP_ASPECT).abs() < 0.00001);

        system.aim_mouse.as_mut().unwrap().set_top_size(zakuro_gpu::TopSize::NATIVE);
        widen_view(&mut system);
        assert_eq!(read_word(&mut system, lens + LENS_FOVY), native_fovy.to_bits());
        assert_eq!(read_word(&mut system, lens + LENS_ASPECT), TOP_ASPECT.to_bits());
    }

    #[test]
    fn a_saved_or_loaded_lens_is_widened_once() {
        let mut system = armory_test_system();
        let (camera, lens) = (0x1400_0000, 0x1400_0100);
        let aspect = |system: &mut System| f32::from_bits(read_word(system, lens + LENS_ASPECT));
        for (at, value) in [(camera + 4, lens), (camera + 8, 0x77), (lens, PERSPECTIVE_LENS),
            (lens + LENS_FOVY, 0.785f32.to_bits()), (lens + LENS_ASPECT, TOP_ASPECT.to_bits())] {
            system.memory.write_bytes(at, &value.to_le_bytes());
        }
        system.aim_mouse = Some(AimMouse { widen: 1.6, ..AimMouse::default() });
        system.cpu.regs[0] = camera;
        widen_view(&mut system);
        assert_eq!(aspect(&mut system), TOP_ASPECT * 1.6);
        // a state holds the game's own aspect, the running game keeps the wide one
        let widened = unwiden_lenses(&mut system);
        assert_eq!(aspect(&mut system), TOP_ASPECT);
        rewiden_lenses(&mut system, &widened);
        assert_eq!(aspect(&mut system), TOP_ASPECT * 1.6);
        // a state an older build saved widened at 1.4, loaded into a fresh session
        system.memory.write_bytes(lens + LENS_ASPECT, &(TOP_ASPECT * 1.4).to_le_bytes());
        system.memory.write_bytes(camera + 8, &0x77u32.to_le_bytes());
        system.aim_mouse = Some(AimMouse { widen: 1.6, ..AimMouse::default() });
        system.aim_mouse.as_mut().unwrap().forget_lenses_after_load(system.frames);
        widen_view(&mut system);
        assert_eq!(aspect(&mut system), TOP_ASPECT * 1.6);
        assert_eq!(read_word(&mut system, camera + 8) & 4, 0, "the projection is built again");
        // a state saved by this build at another width, its projection built again
        system.memory.write_bytes(lens + LENS_ASPECT, &TOP_ASPECT.to_le_bytes());
        system.memory.write_bytes(camera + 8, &0x77u32.to_le_bytes());
        system.aim_mouse = Some(AimMouse::default());
        system.aim_mouse.as_mut().unwrap().forget_lenses_after_load(system.frames);
        widen_view(&mut system);
        assert_eq!(aspect(&mut system), TOP_ASPECT);
        assert_eq!(read_word(&mut system, camera + 8) & 4, 0, "the projection is built again");
        // a 4:3 bottom-screen lens keeps its native aspect so MENU_HIT stays aligned with placed controls
        let bottom_aspect = 4.0f32 / 3.0;
        system.memory.write_bytes(lens + LENS_ASPECT, &bottom_aspect.to_le_bytes());
        system.memory.write_bytes(camera + 8, &0x77u32.to_le_bytes());
        system.aim_mouse = Some(AimMouse { widen: 1.6, ..AimMouse::default() });
        widen_view(&mut system);
        assert_eq!(aspect(&mut system), bottom_aspect);
    }

    #[test]
    fn armory_rows_follow_the_viewport_and_reject_empty_space() {
        let mut system = armory_test_system();
        let list = 0x1400_0000;
        for (offset, value) in [(4, 30.0f32.to_bits()), (0xFC, 2.3f32.to_bits()), (0xD0, 4)] {
            system.memory.write_bytes(list + offset, &value.to_le_bytes());
        }
        assert_eq!(list_row(&mut system, list, 29.0), None);
        assert_eq!(list_row(&mut system, list, 31.0), Some(0));
        assert_eq!(list_row(&mut system, list, 54.0), Some(1));
        assert_eq!(list_row(&mut system, list, 123.0), None);
        system.memory.write_bytes(list + 0xEC, &2u32.to_le_bytes());
        assert_eq!(list_row(&mut system, list, 31.0), Some(2));
        assert_eq!(list_row(&mut system, list, 77.0), None);
    }

    #[test]
    fn fusion_wheel_axes_are_independent_and_clamped_without_activating() {
        let mut system = armory_test_system();
        let object = 0x1400_0000;
        system.memory.write_bytes(object, &0x00CEE148u32.to_le_bytes());
        system.memory.write_bytes(object + 0x2B40, &20u32.to_le_bytes());
        scroll_armory(&mut system, object, [3, 0], object + 0x5000);
        assert_eq!(read_word(&mut system, object + 0x2B28), 3);
        assert_eq!(read_word(&mut system, object + 0x2B30), 0);
        scroll_armory(&mut system, object, [0, 2], object + 0x5000);
        assert_eq!(read_word(&mut system, object + 0x2B28), 3);
        assert_eq!(read_word(&mut system, object + 0x2B30), 2);
        scroll_armory(&mut system, object, [-99, 99], object + 0x5000);
        assert_eq!(read_word(&mut system, object + 0x2B28), 0);
        assert_eq!(read_word(&mut system, object + 0x2B30), 13);
        assert_eq!(read_word(&mut system, object + 0x2DEC), 0);
    }

    #[test]
    fn part_lookup_ends_at_the_head_instead_of_interpreting_node_colours() {
        let mut system = armory_test_system();
        let part = 0x1400_0000;
        let head = part + 0x1A8;
        let node = part + 0x300;
        let component = part + 0x500;
        for (at, value) in [(head, head), (head + 4, node), (node, component), (node + 8, head),
            (node + 12, head), (node + 16, 2), (node + 20, 0x00D7681C), (component + 0x1C, 8)] {
            system.memory.write_bytes(at, &value.to_le_bytes());
        }
        assert_eq!(kept_of_kind(&mut system, part, 0x00D7681C), 8);
        assert_eq!(kept_of_kind(&mut system, part, 0x00D7681D), 0);
        assert_eq!(kept_of_kind(&mut system, part, 0x00D7681B), 0);
    }

    // the Japanese game keys its parts by its own statics, 0x68 lower: the
    // hooks' USA kind finds the part there, and as it is finds nothing
    #[test]
    fn a_kind_is_the_running_builds_static() {
        let mut system = armory_test_system();
        system.build = region::Build::Jpn;
        let part = 0x1400_0000;
        let head = part + 0x1A8;
        let node = part + 0x300;
        let component = part + 0x500;
        for (at, value) in [(head, head), (head + 4, node), (node, component), (node + 8, head),
            (node + 12, head), (node + 16, 2), (node + 20, 0x00D767B4), (component + 0x1C, 8)] {
            system.memory.write_bytes(at, &value.to_le_bytes());
        }
        assert_eq!(kept_of_kind(&mut system, part, 0x00D7681C), 8);
        system.build = region::Build::Usa;
        assert_eq!(kept_of_kind(&mut system, part, 0x00D7681C), 0);
    }

    // where the Japanese game keeps the save singleton, the hooks read it
    #[test]
    fn a_static_is_read_where_the_running_build_has_it() {
        let mut system = armory_test_system();
        system.memory.map(0x00D6_3000, 0x2030_0000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.memory.write_bytes(0x00D6_365C, &0x1410_0000u32.to_le_bytes());
        system.memory.write_bytes(SAVE, &0x1420_0000u32.to_le_bytes());
        system.build = region::Build::Jpn;
        assert_eq!(read_fixed(&mut system, SAVE), 0x1410_0000);
        system.build = region::Build::Usa;
        assert_eq!(read_fixed(&mut system, SAVE), 0x1420_0000);
    }

    #[test]
    fn held_menu_press_becomes_a_continuous_touch_without_a_click() {
        let mut mouse = clickable_menu();
        assert_eq!(mouse.menu_touch(10, true), None);
        mouse.menu_screen.as_mut().unwrap().2 = 21;
        assert_eq!(mouse.menu_touch(21, true), None);
        assert_eq!(mouse.menu_touch(22, true), Some((160.0, 80.0)));
        mouse.hover(Some((180.0, 100.0)));
        assert_eq!(mouse.menu_touch(23, true), Some((160.0, 80.0)));
        mouse.menu_screen.as_mut().unwrap().2 = 25;
        assert_eq!(mouse.menu_touch(25, true), Some((180.0, 100.0)));
        assert_eq!(mouse.menu_touch(26, false), None);
        assert!(!mouse.menu_click);
        assert!(mouse.menu_looked.is_none());
    }

    #[test]
    fn moving_a_menu_press_starts_at_the_grabbed_item() {
        let mut mouse = clickable_menu();
        mouse.menu_touch(10, true);
        mouse.hover(Some((200.0, 120.0)));
        assert_eq!(mouse.menu_touch(11, true), Some((160.0, 80.0)));
        mouse.menu_screen.as_mut().unwrap().2 = 14;
        assert_eq!(mouse.menu_touch(14, true), Some((200.0, 120.0)));
        mouse.menu_touch(15, false);
        assert!(!mouse.menu_click);
    }

    #[test]
    fn native_controls_touch_immediately_and_cancelled_presses_do_not_click() {
        let mut mouse = clickable_menu();
        mouse.menu_part = None;
        assert_eq!(mouse.menu_touch(10, true), Some((160.0, 80.0)));
        mouse.menu_part = Some(Found { hash: FILE_PARTS[0], name: 0, element: 0, part: 0 });
        assert_eq!(mouse.menu_touch(11, true), Some((160.0, 80.0)));
        mouse.menu_touch(12, false);
        assert!(!mouse.menu_click);
        mouse.menu_touch(12, true);
        mouse.cancel_menu_touch();
        mouse.menu_touch(13, false);
        assert!(!mouse.menu_click);
        mouse.menu_touch(13, true);
        mouse.menu_screen = Some((1, 0x1405_0000, 14));
        assert_eq!(mouse.menu_touch(14, true), None);
        mouse.menu_touch(15, false);
        assert!(!mouse.menu_click);
    }

    #[test]
    fn menu_click_waits_for_the_queued_outline_to_update() {
        let mut system = System::new(crate::Config::default());
        let screen = 12;
        system.cpu.regs[0] = 0x1234;
        system.cpu.regs[13] = 0x1000;
        let update = ScreenTransform::scripted(screen).update().expect("a Scripted Menu update");
        system.cpu.regs[15] = update;
        system.aim_mouse = Some(AimMouse {
            menu_click: true,
            menu_calls: vec![(QUEUE_PART, [0x1330, 0x2000, 0])],
            ..AimMouse::default()
        });
        next_menu_call(&mut system, screen, 0x1234, 0xFC0);
        // Return from the last queueing call, before the game's update.
        outline_menu(&mut system, update);
        assert_eq!(system.cpu.regs[15], update);
        assert!(system.aim_mouse.as_ref().unwrap().saved.is_none());
        assert!(system.aim_mouse.as_ref().unwrap().menu_click);
        // Once the update has applied it, A can use the new choice.
        next_menu_call(&mut system, screen, 0x1234, 0xFC0);
        let Activate::Call(activate) = ScreenTransform::scripted(screen).activate else { panic!("a Scripted Menu with A") };
        assert_eq!(system.cpu.regs[15], activate);
        assert!(!system.aim_mouse.as_ref().unwrap().menu_click);
    }

    /// a screen whose parts act on touches and not on A takes no click of
    /// its own: the press over a part touches it there instead.
    #[test]
    fn a_touching_screen_is_not_clickable_and_still_outlines() {
        let idols = (0..ScreenTransform::scripted_len())
            .find(|&screen| ScreenTransform::scripted(screen).activate == Activate::Touch)
            .expect("a screen that touches");
        let mut mouse = clickable_menu();
        mouse.menu_screen = Some((idols, 0x1405_0000, 10));
        assert!(!mouse.menu_clickable(11));
        assert!(mouse.menu_touch(11, true).is_some(), "the press touches where it is");
        assert!(!mouse.menu_click);
        // a screen with A stays clickable
        mouse.menu_screen = Some((12, 0x1405_0000, 10));
        assert!(mouse.menu_clickable(11));
    }

    /// a practice screen's part queues the new one and applies it as a key
    /// does: its name at +0x33C and +0x374's bit 0, then the update's own
    /// step; one already outlined is left alone.
    #[test]
    fn practice_outlines_by_queueing_and_applying_it() {
        let mut system = System::new(crate::Config::default());
        let object = 0x0800_1000;
        let found = Found { hash: 0xADD1_FD65, name: 0x14B8_E528, element: 0, part: 0 };
        let calls = outline_practice(&mut system, object, found).expect("the queue and its step");
        assert_eq!(calls, vec![
            (OUTLINE_PRACTICE_PART, [object + PRACTICE_QUEUE, found.name, 0]),
            (APPLY_PRACTICE_QUEUE, [object, 0, 0]),
        ]);
        // the queue's slot holds what the update's step copies from
        assert_eq!(calls[0].1[0], object + PRACTICE_QUEUE);
        assert_eq!(calls[1].1[0], object);
    }

    /// the vault outlines the part a pointer finds with the same call the
    /// screen's own pointer handler makes, and A presses the hash it set.
    #[test]
    fn the_vault_outlines_with_its_pointer_call() {
        let mut system = System::new(crate::Config::default());
        let object = 0x0800_1000;
        let found = Found { hash: 0x0A9F_A648, name: 0x14B8_E528, element: 0, part: 0 };
        let calls = outline_vault(&mut system, object, found).expect("its outline call");
        assert_eq!(calls, vec![(OUTLINE_VAULT, [object, found.name, 1])]);
    }

    /// on a top screen 1.4 times wider, what is by an edge is that much
    /// narrower toward it, the rest toward the middle, and a touch finds it
    /// there.
    #[test]
    fn pause_menu_touches_follow_a_wider_top_screen() {
        let mut transform = ScreenTransform::default();
        transform.mark_drawn(10, 0);
        let mut aim_mouse = AimMouse { transform, edges_drawn: Some(10), widen: 1.4, ..AimMouse::default() };
        let near = |touch: Option<(f32, f32)>, x: f32| touch.is_some_and(|(at, _)| (at - x).abs() < 0.01);
        // Resume's 70 by the left edge drawn at 50, Retreat's 330 at 350
        assert!(near(aim_mouse.pause_menu_touch(11, 50.0, 83.0), 70.0));
        assert!(near(aim_mouse.pause_menu_touch(11, 350.0, 83.0), 250.0));
        // Options' middle stays in the middle
        assert!(near(aim_mouse.pause_menu_touch(11, 200.0, 134.0), 160.0));
        // and the gap between Resume and Retreat grew
        assert_eq!(aim_mouse.pause_menu_touch(11, 120.0, 83.0), None);
        aim_mouse.widen = 1.0;
        assert!(near(aim_mouse.pause_menu_touch(11, 120.0, 83.0), 120.0));
    }

    #[test]
    fn repeated_fullscreen_size_preserves_menu_hover_and_press() {
        let mut mouse = AimMouse::new(1.0, false, 0.0, false, false, true);
        let size = zakuro_gpu::TopSize::from(240.0 * (1920.0_f32 / 1080.0));
        mouse.set_top_size(size);
        mouse.hover(Some((120.0, 80.0)));
        mouse.menu_button_down = true;
        mouse.set_top_size(size);
        assert_eq!(mouse.pointer, Some((120.0, 80.0)));
        assert!(mouse.menu_button_down);
        mouse.set_top_size(zakuro_gpu::TopSize::NATIVE);
        assert_eq!(mouse.pointer, None);
        assert!(!mouse.menu_button_down);
    }

    /// the mouse moving, onto a menu or off it, gives menus the mouse back
    /// from keys.
    #[test]
    fn hovering_gives_menus_the_mouse() {
        let mut aim_mouse = AimMouse::new(1.0, false, 0.0, false, false, true);
        assert!(!aim_mouse.mouse_mode);
        aim_mouse.hover(Some((90.0, 170.0)));
        assert!(aim_mouse.mouse_mode);
        assert_eq!(aim_mouse.pointer, Some((90.0, 170.0)));
        aim_mouse.mouse_mode = false;
        aim_mouse.hover(None);
        assert!(aim_mouse.mouse_mode);
        assert_eq!(aim_mouse.pointer, None);
    }

    /// in a battle until its UI stops being drawn, and not while paused.
    #[test]
    fn in_battle_while_its_ui_is_drawn() {
        let mut aim_mouse = AimMouse::default();
        assert!(!aim_mouse.in_battle(10));
        aim_mouse.battle_drawn = Some(10);
        assert!(aim_mouse.in_battle(13));
        assert!(!aim_mouse.in_battle(14));
        aim_mouse.transform.mark_drawn(10, 0);
        assert!(!aim_mouse.in_battle(11));
    }

    /// the controls video draws the battle's UI but is no battle, and a
    /// click on its Quit, top right, touches the bottom screen's Quit.
    #[test]
    fn the_controls_video_is_no_battle_and_its_quit_is_clicked() {
        let mut aim_mouse = AimMouse { battle_drawn: Some(10), quit_seen: Some(10), mirror_bottom: true, widen: 16.0 / 9.0 / (5.0 / 3.0), ..AimMouse::default() };
        assert!(aim_mouse.quit_shown(13) && !aim_mouse.in_battle(13));
        assert_eq!(aim_mouse.top_screen_touch(13, 395.0, 10.0, true), Some(QUIT_TOUCH));
        assert_eq!(aim_mouse.top_screen_touch(13, 300.0, 10.0, true), None);
        assert_eq!(aim_mouse.top_screen_touch(13, 395.0, 60.0, true), None);
        aim_mouse.battle_drawn = Some(20);
        assert!(!aim_mouse.quit_shown(20) && aim_mouse.in_battle(20));
    }

    /// a title drawing every other refresh, as the pacer has it while it
    /// decides a picture in between, and the console's frame time.
    fn showing_a_picture_in_between(system: &mut System) -> std::time::Duration {
        use std::time::Duration;
        let frame = Duration::from_secs_f64(2.0 / 59.83);
        system.pacing.on = true;
        system.pacing.refreshes = 10;
        system.pacing.new_at = 9;
        system.pacing.between = true;
        system.pacing.older_host_time = Some(Duration::ZERO);
        system.pacing.newer_host_time = Some(frame);
        frame
    }

    /// the Pause screen's clicks and Hovers find the same Controls with High
    /// Refresh Mode on and off, because hit-testing reads the newest real
    /// frame's Placements and never the picture in between.
    #[test]
    fn pause_clicks_and_hovers_read_the_same_real_placements_with_the_mode_on_and_off() {
        use crate::PictureKind;

        let mut on = System::new(crate::Config::default());
        let mut off = System::new(crate::Config::default());
        for system in [&mut on, &mut off] {
            let mut transform = ScreenTransform::default();
            transform.mark_drawn(10, 0);
            system.aim_mouse = Some(AimMouse { transform, edges_drawn: Some(10), ..AimMouse::default() });
        }
        let frame = showing_a_picture_in_between(&mut on);
        assert_eq!(off.picture_kind_at_host_time(frame / 2), PictureKind::Real);
        assert!(matches!(on.picture_kind_at_host_time(frame / 2), PictureKind::InBetween(t) if (t - 0.5).abs() < 1e-5));

        // Resume, Retreat, Options and Remove Display, by the edges and in
        // the middle; the gap between Resume and Retreat is no Control.
        for (x, y, expected) in [
            (60.0, 83.0, Some((60.0, 83.0))),
            (330.0, 83.0, Some((250.0, 83.0))),
            (200.0, 134.0, Some((160.0, 134.0))),
            (340.0, 222.0, Some((260.0, 222.0))),
            (200.0, 83.0, None),
        ] {
            let off_hit = off.aim_mouse.as_ref().unwrap().pause_menu_touch(11, x, y);
            assert_eq!(off_hit, expected, "off at {x}, {y}");
            assert_eq!(on.aim_mouse.as_ref().unwrap().pause_menu_touch(11, x, y), off_hit, "the mode must not move a hit at {x}, {y}");
            // and no t of the picture in between moves it either
            for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
                assert_eq!(
                    on.aim_mouse.as_ref().unwrap().pause_menu_touch_shown(11, x, y, PictureKind::InBetween(t)),
                    off_hit,
                    "t {t} at {x}, {y}",
                );
            }
        }
    }

    /// the placements a hit test reads are seated from a completed frame,
    /// and the frame is the one the title is on; no picture in between seats
    /// a Placement of its own.
    #[test]
    fn pause_hit_testing_reads_a_real_frames_placement() {
        use crate::PictureKind;

        let mut transform = ScreenTransform::default();
        transform.mark_drawn(10, 0);
        let mouse = AimMouse { transform, edges_drawn: Some(10), ..AimMouse::default() };
        let layout = mouse.transform.layout(11, mouse.widen);
        assert_eq!(layout.frame(), 11);
        let place = layout.place(QuadRole::LeftButton).unwrap();
        let top = place.map_x(70.0);
        assert_eq!(mouse.pause_menu_touch(11, top, 83.0), Some((70.0, 83.0)));
        for t in [0.0, 0.5, 1.0] {
            assert_eq!(mouse.pause_menu_touch_shown(11, top, 83.0, PictureKind::InBetween(t)), Some((70.0, 83.0)));
        }
    }
}
