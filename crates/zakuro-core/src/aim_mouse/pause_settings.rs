//! The Solo Pause → More Controls List. Native rows retain their save and
//! input handlers. The same viewport selects the rows to draw and touch.

use super::region::game;
use super::{
    AimMouse, OPTIONS_PAGE, PAUSE_CURSOR, PAUSE_STATE, ROW_STEP, System, flushed_quads, get,
    read_word, set,
};

const MORE_CONTROLS: u32 = 1;
const ROW_COUNT: u32 = 0x680;
const VISIBLE: usize = 6;

pub(super) const BAND_FLUSH: u32 = 0x00A01B40;
pub(super) const SCROLLBAR_LEFT: f32 = 302.0;
pub(super) const SCROLLBAR: [f32; 4] = [SCROLLBAR_LEFT, 20.0, 14.0, ROW_STEP * VISIBLE as f32];
const LIST_BACKGROUND: u32 = 0x00A01EF4;
const LIST_DRAW: u32 = 0x00A03078;
const ROW_DRAW: u32 = 0x00A031A0;
const ROW_DRAWN: u32 = 0x00A031A4;
const LIST_TOUCH: u32 = 0x00A0621C;
const LIST_MISS: u32 = 0x00A06378;
const ROW_TOUCHED: u32 = 0x00A06384;
const ROW_MAP: u32 = 0x00B52608;
const ROW_ACTIVATE: u32 = 0x00A02364;
const ACTIVATE_ALLOWED: u32 = 0x00A0236C;
const ROW_APPLY: u32 = 0x00A03DEC;
/// More Controls' Back, in the Options activation (r4 the pause object):
/// it would open Options' first page
const MORE_CONTROLS_BACK: u32 = 0x00A02390;
/// the activation's epilogue
const ACTIVATED: u32 = 0x00A02A80;
const ROW_HELP: u32 = 0x00A05798;
const FONT: u32 = 0x005138EC;
const FONT_TEXT: u32 = 0x00513940;
const FONT_LENGTH: u32 = 0x00513988;
const FONT_QUEUE: u32 = 0x00513A78;

const HELP_SLOT: u32 = 76;
/// the native atlas: 81 slots, each a message at `+0x24` and its box at
/// `ATLAS`, in a 512 by 128 texture
const SLOTS: u32 = 81;
const ATLAS_SIZE: (f32, f32) = (512.0, 128.0);
/// the box the help line may fill, two lines of the widest help
const HELP_BAND: [f32; 4] = [0.0, 0.0, 366.0, 32.0];
/// an added title's box in the atlas
const TITLE_SIZE: (f32, f32) = (106.0, 19.0);
const LABEL_SLOT: u32 = 9;
const ATLAS: u32 = 0x168;

pub(super) const PLACES: [u32; 13] = [
    LIST_BACKGROUND,
    LIST_DRAW,
    ROW_DRAW,
    ROW_DRAWN,
    LIST_TOUCH,
    ROW_MAP,
    ROW_ACTIVATE,
    ROW_APPLY,
    MORE_CONTROLS_BACK,
    ROW_HELP,
    FONT_TEXT,
    FONT_LENGTH,
    FONT_QUEUE,
];

/// What an added Row does: an On/Off setting, the generated More Controls
/// Row (`RowSettings`) of this body, or a button opening a submenu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Toggle(&'static str),
    Group(usize),
}

/// An added Row: its title, drawn with the game's font (an index into
/// `TITLES`), and what it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    title: usize,
    kind: Kind,
}

/// Every added title, each drawn once into the atlas as the List opens.
const TITLES: [&str; 10] = [
    "Motion Control",
    "Display Visibility",
    "Health Display",
    "Score Display",
    "Battery Display",
    "View Display",
    "Portraits",
    "Special Orb",
    "Powers",
    "Hearts",
];

/// More Controls' own added Rows, after the native ones. Show FPS and
/// Autosave Display stay in the title's Options only.
const TOP: &[Row] = &[
    Row { title: 0, kind: Kind::Toggle("motion") },
    Row { title: 1, kind: Kind::Group(0) },
];

/// The submenus: Display Visibility holds the battle display toggles, in
/// the title screen's More Controls order.
const GROUPS: [&[Row]; 1] = [&[
    Row { title: 2, kind: Kind::Toggle("health") },
    Row { title: 3, kind: Kind::Toggle("score") },
    Row { title: 4, kind: Kind::Toggle("battery") },
    Row { title: 5, kind: Kind::Toggle("view") },
    Row { title: 6, kind: Kind::Toggle("portraits") },
    Row { title: 7, kind: Kind::Toggle("specialorb") },
    Row { title: 8, kind: Kind::Toggle("powers") },
    Row { title: 9, kind: Kind::Toggle("hearts") },
]];

fn shown(mouse: &AimMouse, body: &str) -> bool {
    mouse.row_settings.value(body).unwrap_or(true)
}

fn set_shown(mouse: &mut AimMouse, body: &str, on: bool) {
    if shown(mouse, body) != on {
        mouse.row_settings.set_value(body, on);
        mouse.row_settings_changed = true;
    }
}

#[derive(Default)]
pub(super) struct PauseSettings {
    owner: u32,
    count: usize,
    /// the submenu open, and the List index of the Row that opened it
    group: Option<(usize, usize)>,
    /// the first List index shown: 0, or past the native Rows in a submenu
    base: usize,
    seen: Option<u64>,
    first: usize,
    selected: i32,
    wheel: f32,
    drag: Option<f32>,
    draw_scrollbar: bool,
    pub(super) drawing_slot: Option<usize>,
    titles: [[u8; 16]; TITLES.len()],
    titles_ready: bool,
    /// where each title is drawn in the atlas, found as the List opens
    places: [(f32, f32); TITLES.len()],
    font: Option<FontCall>,
    restored_label: Option<(u32, [u8; 16])>,
}

struct FontCall {
    index: usize,
    registers: [u32; 16],
    floats: [u32; 32],
    flags: zakuro_cpu::psr::Psr,
    fpscr: u32,
    owner: u32,
    message: u32,
    uv: [u8; 16],
    text: u32,
    length: u32,
}

impl PauseSettings {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    /// the Rows the List shows: all of them, or a submenu's
    fn len(&self) -> usize {
        self.count.saturating_sub(self.base)
    }

    fn last_start(&self) -> usize {
        self.base + self.len().saturating_sub(VISIBLE)
    }

    pub(super) fn scrollable(&self, frame: u64) -> bool {
        self.len() > VISIBLE && self.seen.is_some_and(|seen| frame <= seen + 3)
    }

    pub(super) fn scroll(&mut self, point: Option<(f32, f32)>, dy: f32) -> bool {
        if !dy.is_finite()
            || dy == 0.0
            || !point.is_some_and(|(x, y)| (26.0..320.0).contains(&x) && (20.0..185.0).contains(&y))
        {
            return false;
        }
        self.wheel = (self.wheel + dy).clamp(-(self.len() as f32), self.len() as f32);
        let steps = self.wheel.trunc();
        self.wheel -= steps;
        self.first = self
            .first
            .saturating_add_signed(steps as isize)
            .clamp(self.base, self.last_start());
        true
    }

    fn thumb(&self) -> (f32, f32) {
        let len = self.len().max(VISIBLE);
        let step = SCROLLBAR[3] / len as f32;
        (
            SCROLLBAR[1] + (self.first.saturating_sub(self.base)).min(len - VISIBLE) as f32 * step,
            VISIBLE as f32 * step,
        )
    }

    fn touch_scrollbar(&mut self, x: i32, y: i32, began: bool) -> bool {
        let y = y as f32;
        let [left, top, width, height] = SCROLLBAR;
        if self.len() <= VISIBLE
            || (self.drag.is_none()
                && !((left..left + width).contains(&(x as f32))
                    && (top..top + height).contains(&y)))
        {
            return false;
        }
        if began {
            let (thumb_y, thumb_height) = self.thumb();
            self.drag = Some(if (thumb_y..thumb_y + thumb_height).contains(&y) {
                y - thumb_y
            } else {
                thumb_height / 2.0
            });
        }
        if let Some(grab) = self.drag {
            self.first = (self.base + ((y - grab - top) / (height / self.len() as f32)).round().max(0.0) as usize)
                .min(self.last_start());
        }
        true
    }

    pub(super) fn release_scrollbar(&mut self) {
        self.drag = None;
    }

    fn reveal(&mut self, cursor: i32) {
        if cursor > 0 {
            let index = cursor as usize - 1;
            self.first = self
                .first
                .clamp(index.saturating_sub(VISIBLE - 1), index)
                .clamp(self.base, self.last_start());
        }
    }

    fn observe(&mut self, owner: u32, count: usize, cursor: i32, frame: u64) {
        if self.owner != owner || !self.seen.is_some_and(|seen| frame <= seen + 3) {
            self.first = 0;
            self.group = None;
            self.base = 0;
            self.wheel = 0.0;
            self.selected = -1;
            self.drag = None;
            self.titles_ready = false;
        }
        self.owner = owner;
        self.count = count;
        self.seen = Some(frame);
        if cursor != self.selected {
            self.selected = cursor;
            self.reveal(cursor);
        }
    }
}

fn write(system: &mut System, addr: u32, word: u32) {
    system.memory.write_bytes(addr, &word.to_le_bytes());
}

fn viewport_top(count: usize) -> i32 {
    (101.5 - count.min(VISIBLE) as f32 * ROW_STEP / 2.0) as i32
}

fn native_rows(system: &mut System, owner: u32) -> usize {
    let flags = read_word(system, owner);
    if flags & 0x20000 != 0 {
        4
    } else if flags & 0x10000 != 0 {
        6
    } else {
        5
    }
}

/// the added Rows the List holds after the native ones: More Controls'
/// own, or the open submenu's
fn rows(system: &System) -> &'static [Row] {
    match system.aim_mouse.as_ref().and_then(|mouse| mouse.pause_settings.group) {
        Some((group, _)) => GROUPS[group],
        None => TOP,
    }
}

fn custom_row(system: &mut System, owner: u32, index: usize) -> Option<Row> {
    let native = native_rows(system, owner);
    let index = index.checked_sub(native)?;
    if native < 5 {
        return None;
    }
    rows(system).get(index).copied()
}

fn count(system: &mut System, owner: u32) -> usize {
    let native = native_rows(system, owner);
    native + if native >= 5 { rows(system).len() } else { 0 }
}

/// Open a submenu from the Row at List index `from`, or close it (`None`),
/// putting the Cursor on its first Row or back on the Row that opened it.
fn open_group(system: &mut System, owner: u32, group: Option<(usize, usize)>) {
    let native = native_rows(system, owner);
    let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
    let cursor = match group {
        Some(_) => native + 1,
        None => state.group.map_or(native + 1, |(_, from)| from + 1),
    };
    state.group = group;
    state.base = if group.is_some() { native } else { 0 };
    state.first = state.base;
    state.wheel = 0.0;
    state.drag = None;
    state.selected = -1;
    let count = count(system, owner);
    write(system, owner + ROW_COUNT, count as u32);
    write(system, owner + PAUSE_CURSOR, cursor as u32);
    let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
    state.count = count;
}

pub(super) fn update(system: &mut System, owner: u32) {
    if system.aim_mouse.is_none() {
        return;
    }
    let page = read_word(system, owner + OPTIONS_PAGE);
    if read_word(system, owner + PAUSE_STATE) != 7 || page != MORE_CONTROLS {
        if let Some(mouse) = system.aim_mouse.as_mut() {
            mouse.pause_settings.seen = None;
        }
        return;
    }
    let count = count(system, owner);
    write(system, owner + ROW_COUNT, count as u32);
    let mut cursor = read_word(system, owner + PAUSE_CURSOR) as i32;
    // in a submenu the native Rows are not there: the Cursor never stops on one
    let native = native_rows(system, owner) as i32;
    if system.aim_mouse.as_ref().unwrap().pause_settings.group.is_some() && (1..=native).contains(&cursor) {
        cursor = native + 1;
        write(system, owner + PAUSE_CURSOR, cursor as u32);
    }
    let frame = system.frames;
    if let Some(mouse) = system.aim_mouse.as_mut() {
        mouse.pause_settings.observe(owner, count, cursor, frame);
    }
}

fn atlas_uv(owner: u32, slot: u32) -> u32 {
    owner + ATLAS + slot * 16
}

/// Draw a host string into the native atlas using its normal glyph renderer.
/// Borrow the native help metadata only for this call and keep the title UVs
/// by value. The UTF-16 buffer lives above the callee's stack.
fn draw_title(system: &mut System, owner: u32, index: usize) {
    let back = system.cpu.regs[15];
    let stack = system.cpu.regs[13] - 64;
    let text = stack + 4;
    let utf16: Vec<u8> = TITLES[index]
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    debug_assert!(utf16.len() <= 60);
    let mut uv = [0; 16];
    system
        .memory
        .read_bytes(atlas_uv(owner, HELP_SLOT), &mut uv);
    let message_addr = owner + 0x24 + HELP_SLOT * 4;
    let message = read_word(system, message_addr);
    let call = FontCall {
        index,
        registers: system.cpu.regs,
        floats: system.cpu.vfp.regs,
        flags: system.cpu.cpsr,
        fpscr: system.cpu.vfp.fpscr,
        owner,
        message,
        uv,
        text,
        length: utf16.len() as u32,
    };
    system.aim_mouse.as_mut().unwrap().pause_settings.font = Some(call);
    system.memory.write_bytes(text, &utf16);
    write(system, stack, 0);
    write(system, message_addr, 0);
    let font = game(system, FONT);
    let cpu = &mut system.cpu;
    cpu.regs[0..4].copy_from_slice(&[owner, HELP_SLOT, 1, 0]);
    cpu.regs[13..16].copy_from_slice(&[stack, back, font]);
    // Use the gaps between the native atlas bands. The first band also
    // contains the Options label at x = 401, so keep both titles below it.
    let (x, y) = system.aim_mouse.as_ref().unwrap().pause_settings.places[index];
    cpu.vfp.regs[..7].copy_from_slice(&[0.6, 0.6, x, y, 106.0, 19.0, 0.0].map(f32::to_bits));
}

/// Free boxes for the titles: first fit, top to bottom, around every box
/// the native slots hold now and the help band.
fn free_places(used: &[[f32; 4]]) -> Option<[(f32, f32); TITLES.len()]> {
    let (width, height) = TITLE_SIZE;
    let mut taken: Vec<[f32; 4]> = used.to_vec();
    taken.push(HELP_BAND);
    let mut places = [(0.0, 0.0); TITLES.len()];
    for place in &mut places {
        let found = (0..=(ATLAS_SIZE.1 - height) as u32).find_map(|y| {
            (0..=(ATLAS_SIZE.0 - width) as u32).step_by(2).find_map(|x| {
                let (x, y) = (x as f32, y as f32);
                let clear = taken.iter().all(|&[left, top, w, h]| {
                    x + width + 1.0 <= left || left + w + 1.0 <= x || y + height + 1.0 <= top || top + h + 1.0 <= y
                });
                clear.then_some((x, y))
            })
        })?;
        taken.push([found.0, found.1, width, height]);
        *place = found;
    }
    Some(places)
}

fn used_boxes(system: &mut System, owner: u32) -> Vec<[f32; 4]> {
    (0..SLOTS)
        .map(|slot| std::array::from_fn(|i| f32::from_bits(read_word(system, atlas_uv(owner, slot) + i as u32 * 4))))
        .filter(|uv: &[f32; 4]| uv.iter().all(|v| v.is_finite()) && uv[2] > 0.0 && uv[3] > 0.0)
        .collect()
}

fn draw_list(system: &mut System) {
    if let Some(call) = system
        .aim_mouse
        .as_mut()
        .and_then(|mouse| mouse.pause_settings.font.take())
    {
        let mut uv = [0; 16];
        system
            .memory
            .read_bytes(atlas_uv(call.owner, HELP_SLOT), &mut uv);
        system
            .memory
            .write_bytes(atlas_uv(call.owner, HELP_SLOT), &call.uv);
        write(system, call.owner + 0x24 + HELP_SLOT * 4, call.message);
        system.cpu.regs = call.registers;
        system.cpu.vfp.regs = call.floats;
        system.cpu.cpsr = call.flags;
        system.cpu.vfp.fpscr = call.fpscr;
        let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
        state.titles[call.index] = uv;
        if call.index + 1 < TITLES.len() {
            draw_title(system, call.owner, call.index + 1);
            return;
        }
        state.titles_ready = true;
    }
    let [owner, _, page, _] = system.cpu.regs[..4].try_into().unwrap();
    if page != MORE_CONTROLS {
        return;
    }
    let count = count(system, owner);
    system.cpu.regs[3] = count as u32;
    if native_rows(system, owner) >= 5
        && !system
            .aim_mouse
            .as_ref()
            .unwrap()
            .pause_settings
            .titles_ready
        && read_word(system, owner + 0x20) != 0
    {
        let used = used_boxes(system, owner);
        let Some(places) = free_places(&used) else {
            log::warn!("Pause More Controls: no room in the atlas for the added titles");
            return;
        };
        system.aim_mouse.as_mut().unwrap().pause_settings.places = places;
        draw_title(system, owner, 0);
    }
}

pub(super) fn apply(system: &mut System, pc: u32) -> bool {
    let [r0, r1, r2, r3] = system.cpu.regs[..4].try_into().unwrap();
    let Some(mouse) = system.aim_mouse.as_ref() else {
        return false;
    };
    match pc {
        LIST_BACKGROUND => {
            let count = if r2 == MORE_CONTROLS {
                count(system, r0)
            } else {
                r3 as usize
            };
            let base = system.aim_mouse.as_ref().unwrap().pause_settings.base;
            let len = count - if r2 == MORE_CONTROLS { base.min(count) } else { 0 };
            if r2 == MORE_CONTROLS {
                system.cpu.regs[3] = len.min(VISIBLE) as u32;
            }
            let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
            state.draw_scrollbar = r2 == MORE_CONTROLS && len > VISIBLE;
        }
        LIST_DRAW => draw_list(system),
        ROW_DRAW => {
            if system.cpu.regs[9] != MORE_CONTROLS {
                return true;
            } // sb holds the page
            let owner = r0;
            let index = system.cpu.regs[4] as usize;
            let count = system.cpu.regs[5] as usize;
            let base = mouse.pause_settings.base.min(count);
            let len = count - base;
            let first = mouse
                .pause_settings
                .first
                .clamp(base, base + len.saturating_sub(VISIBLE));
            let Some(slot) = index.checked_sub(first).filter(|&slot| slot < VISIBLE) else {
                system.cpu.regs[15] = game(system, ROW_DRAWN);
                return true;
            };
            let y = viewport_top(len) as f32 + slot as f32 * ROW_STEP;
            system.cpu.vfp.regs[1] = y.to_bits();
            system.cpu.vfp.regs[2] = (y + 15.0).to_bits();
            let custom = custom_row(system, owner, index);
            let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
            state.drawing_slot = Some(slot);
            if let Some(row) = custom {
                let addr = atlas_uv(owner, LABEL_SLOT);
                let mut old = [0; 16];
                system.memory.read_bytes(addr, &mut old);
                system.memory.write_bytes(addr, &state.titles[row.title]);
                state.restored_label = Some((addr, old));
                system.cpu.regs[2] = LABEL_SLOT;
            }
        }
        ROW_DRAWN => {
            let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
            state.drawing_slot = None;
            if let Some((addr, old)) = state.restored_label.take() {
                system.memory.write_bytes(addr, &old);
            }
        }
        LIST_TOUCH => {
            let owner = system.cpu.regs[6];
            if read_word(system, owner + OPTIONS_PAGE) != MORE_CONTROLS {
                return true;
            }
            let x = system.cpu.regs[9] as i32;
            let y = system.cpu.regs[8] as i32;
            let count = count(system, owner);
            let began = system.cpu.regs[10] != 0;
            let mouse = system.aim_mouse.as_mut().unwrap();
            if mouse.pause_settings.touch_scrollbar(x, y, began) {
                if let Some(hovering) = mouse.hovering.as_mut() {
                    hovering.looked = true;
                    hovering.found = true;
                }
                system.cpu.regs[15] = game(system, LIST_MISS);
                return true;
            }
            let first = mouse.pause_settings.first;
            let len = count - mouse.pause_settings.base.min(count);
            let row = (26..=294)
                .contains(&x)
                .then_some(y - viewport_top(len))
                .filter(|&y| y >= 0)
                .map(|y| y as usize / ROW_STEP as usize)
                .filter(|&slot| slot < VISIBLE && slot + first < count);
            if let Some(row) = row {
                system.cpu.regs[4] = (row + first + 1) as u32;
                system.cpu.regs[5] = 0;
                system.cpu.regs[15] = game(system, ROW_TOUCHED);
                if let Some(hovering) = system.aim_mouse.as_mut().unwrap().hovering.as_mut() {
                    hovering.looked = true;
                    hovering.found = true;
                }
            } else {
                system.cpu.regs[15] = game(system, LIST_MISS);
            }
        }
        ROW_MAP => {
            if r1 == MORE_CONTROLS {
                if let Some(row) = custom_row(system, r0, r2 as usize) {
                    // a toggle is an On/Off Row (2, its value 0 for On); a
                    // submenu a button, as Options' first page has (-1)
                    let (kind, value) = match row.kind {
                        Kind::Toggle(body) => (2, u32::from(!shown(system.aim_mouse.as_ref().unwrap(), body))),
                        Kind::Group(_) => (u32::MAX, 0),
                    };
                    let result = read_word(system, system.cpu.regs[13]);
                    write(system, r3, kind);
                    write(system, result, value);
                    system.cpu.regs[0] = LABEL_SLOT;
                    return_to_caller(system);
                }
            }
        }
        ROW_ACTIVATE => {
            if custom_row(system, system.cpu.regs[4], r1.wrapping_sub(1) as usize).is_some() {
                system.cpu.regs[15] = game(system, ACTIVATE_ALLOWED);
            }
        }
        ROW_APPLY => {
            if r1 == MORE_CONTROLS {
                if let Some(row) = custom_row(system, r0, r2.wrapping_sub(1) as usize) {
                    let pressed = matches!(r3, 4 | 6 | 9 | u32::MAX);
                    match row.kind {
                        Kind::Toggle(body) => {
                            let enabled = shown(system.aim_mouse.as_ref().unwrap(), body);
                            let next = match r3 {
                                0 => true,
                                1 => false,
                                _ if pressed => !enabled,
                                _ => enabled,
                            };
                            set_shown(system.aim_mouse.as_mut().unwrap(), body, next);
                        }
                        Kind::Group(group) if pressed => {
                            open_group(system, r0, Some((group, r2.wrapping_sub(1) as usize)));
                        }
                        Kind::Group(_) => {}
                    }
                    system.cpu.regs[0] = u32::MAX;
                    return_to_caller(system);
                }
            }
        }
        MORE_CONTROLS_BACK => {
            // Back in a submenu goes back to More Controls, not to Options
            let owner = system.cpu.regs[4];
            if mouse.pause_settings.group.is_some() {
                open_group(system, owner, None);
                system.cpu.regs[15] = game(system, ACTIVATED);
            }
        }
        ROW_HELP => {
            if read_word(system, r0 + OPTIONS_PAGE) == MORE_CONTROLS
                && custom_row(system, r0, r1.wrapping_sub(1) as usize).is_some()
            {
                system.cpu.regs[1] = u32::MAX;
            }
        }
        FONT_TEXT | FONT_LENGTH => {
            if let Some(call) = mouse.pause_settings.font.as_ref() {
                system.cpu.regs[0] = if pc == FONT_TEXT {
                    call.text
                } else {
                    call.length
                };
                system.cpu.regs[15] = game(system, pc) + 4;
            }
        }
        FONT_QUEUE => {
            if mouse.pause_settings.font.is_some() {
                // The draw is deferred. Copy the UTF-16 into the font queue
                // before the guest stack area is used again.
                write(system, system.cpu.regs[13], 1);
            }
        }
        _ => return false,
    }
    true
}

/// Extend the native solid-color Band batch while its material is active.
pub(super) fn draw_scrollbar(system: &mut System) {
    let Some(state) = system
        .aim_mouse
        .as_mut()
        .map(|mouse| &mut mouse.pause_settings)
    else {
        return;
    };
    if !std::mem::take(&mut state.draw_scrollbar) || state.last_start() == 0 {
        return;
    }
    let (thumb_y, thumb_height) = state.thumb();
    let batch = system.cpu.regs[0];
    let end = read_word(system, batch + 0x38);
    let count = read_word(system, batch + 0x3C);
    if count.saturating_add(2) > read_word(system, batch + 8)
        || !system.memory.is_writable(end, 0xC0)
    {
        return;
    }
    let Some((_, template)) = flushed_quads(system).filter(|(_, quads)| quads.len() == 0x60) else {
        return;
    };
    let [left, top, width, height] = SCROLLBAR;
    let band = super::quad_bounds(&template);
    if band[2] <= band[0] || band[3] <= band[1] {
        return;
    }
    let opacity = template[15];
    let mut quad = [0; 0x60];
    for (index, (y, height, color)) in [
        (top, height, 0x606060u32),
        (thumb_y, thumb_height, 0xC0C0C0),
    ]
    .into_iter()
    .enumerate()
    {
        quad.copy_from_slice(&template);
        for at in (0..0x60).step_by(0x18) {
            let right = get(&template, at) > band[0];
            let bottom = get(&template, at + 4) > band[1];
            set(&mut quad, at, left + if right { width } else { 0.0 });
            set(&mut quad, at + 4, y + if bottom { height } else { 0.0 });
            quad[at + 12..at + 16]
                .copy_from_slice(&(color | u32::from(opacity) << 24).to_le_bytes());
        }
        system.memory.write_bytes(end + index as u32 * 0x60, &quad);
    }
    write(system, batch + 0x38, end + 0xC0);
    write(system, batch + 0x3C, count + 2);
}

fn return_to_caller(system: &mut System) {
    let return_address = system.cpu.regs[14];
    system.cpu.cpsr.thumb = return_address & 1 != 0;
    system.cpu.regs[15] = return_address & !1;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the boxes More Controls holds on the USA Solo Pause (Chapter 17)
    const NATIVE: [[f32; 4]; 16] = [
        [401.0, 1.0, 47.4, 15.0], [1.0, 49.0, 130.8, 15.0], [133.0, 49.0, 95.4, 15.0], [229.0, 49.0, 45.6, 15.0],
        [276.0, 49.0, 85.8, 15.0], [1.0, 89.0, 75.0, 15.0], [77.0, 89.0, 78.6, 15.0], [157.0, 89.0, 63.6, 15.0],
        [222.0, 89.0, 48.6, 15.0], [272.0, 89.0, 54.6, 15.0], [328.0, 89.0, 53.4, 15.0], [382.0, 89.0, 17.1, 14.75],
        [400.0, 89.0, 18.9, 14.75], [420.0, 89.0, 36.6, 14.75], [1.0, 109.0, 36.6, 14.75], [9.0, 1.0, 226.2, 29.4],
    ];

    #[test]
    fn every_title_has_its_own_free_box_in_the_atlas() {
        let places = free_places(&NATIVE).expect("room for every title");
        let boxes: Vec<[f32; 4]> = places.iter().map(|&(x, y)| [x, y, TITLE_SIZE.0, TITLE_SIZE.1]).collect();
        let apart = |a: [f32; 4], b: [f32; 4]| a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1];
        for (i, &title) in boxes.iter().enumerate() {
            assert!(title[0] + title[2] <= ATLAS_SIZE.0 && title[1] + title[3] <= ATLAS_SIZE.1, "{title:?} inside");
            assert!(NATIVE.iter().chain([&HELP_BAND]).all(|&native| apart(title, native)), "{title:?} clear of the native boxes");
            assert!(boxes[i + 1..].iter().all(|&other| apart(title, other)), "{title:?} clear of the other titles");
        }
    }

    #[test]
    fn each_row_shares_a_generated_rows_setting() {
        let mut settings = super::super::RowSettings::default();
        let rows = TOP.iter().chain(GROUPS.iter().flat_map(|group| group.iter()));
        let mut titles = Vec::new();
        for row in rows {
            titles.push(row.title);
            match row.kind {
                Kind::Toggle(body) => {
                    assert!(settings.value(body).is_some(), "{body}");
                    settings.set_value(body, false);
                }
                Kind::Group(group) => assert!(group < GROUPS.len()),
            }
        }
        titles.sort();
        assert_eq!(titles, (0..TITLES.len()).collect::<Vec<_>>(), "each title once");
        assert!(!settings.health && !settings.hearts && !settings.motion_control && settings.autosave && !settings.show_fps);
    }
}
