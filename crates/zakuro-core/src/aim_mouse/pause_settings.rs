//! The Solo Pause → More Controls pages. Native rows retain their save and
//! input handlers. Drawing and touch share the active page and viewport.

use super::region::game;
use super::{
    AimMouse, OPTIONS_PAGE, PAUSE_CURSOR, PAUSE_STATE, ROW_STEP, System,
    flushed_quads, get, read_word, set,
};

const OPTIONS: u32 = 0;
const NATIVE_OPTIONS_ROWS: u32 = 4;
const OPTIONS_ROWS: u32 = 2;
const HIDDEN_OPTIONS_ROWS: u32 = NATIVE_OPTIONS_ROWS - OPTIONS_ROWS;
const MORE_CONTROLS: u32 = 1;
const CAMERA: u32 = super::CAMERA_PAGE;
const VOLUME: u32 = super::VOLUME_PAGE;
const ROW_COUNT: u32 = 0x680;
const HELP_SELECTION: u32 = 0x6E4;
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
const OPTIONS_ACTIVATE: u32 = 0x00A022C8;
const CHANGE_PAGE: u32 = 0x00A02B64;
const ROW_ACTIVATE: u32 = 0x00A02364;
const ACTIVATE_ALLOWED: u32 = 0x00A0236C;
const ROW_APPLY: u32 = 0x00A03DEC;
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
const TITLE_HEIGHT: f32 = 17.0;
const LABEL_SLOT: u32 = 9;
const ATLAS: u32 = 0x168;

pub(super) const PLACES: [u32; 14] = [
    LIST_BACKGROUND,
    LIST_DRAW,
    ROW_DRAW,
    ROW_DRAWN,
    LIST_TOUCH,
    ROW_MAP,
    OPTIONS_ACTIVATE,
    CHANGE_PAGE,
    ROW_ACTIVATE,
    ROW_APPLY,
    ROW_HELP,
    FONT_TEXT,
    FONT_LENGTH,
    FONT_QUEUE,
];

pub(super) const TARGETS: [u32; 3] = [LIST_MISS, ROW_TOUCHED, ACTIVATE_ALLOWED];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Categories,
    Accessibility,
    Commentary,
    Controls,
    Hud,
}

#[derive(Clone, Copy)]
struct Row {
    title: &'static str,
    action: Action,
}

#[derive(Clone, Copy)]
enum Action {
    Open(Page),
    NativePage(u32),
    Toggle(&'static str),
    FlickToDash,
}

impl Page {
    const fn rows(self) -> &'static [Row] {
        match self {
            Self::Categories => &[
                Row {
                    title: "Volume",
                    action: Action::NativePage(VOLUME),
                },
                Row {
                    title: "Accessibility",
                    action: Action::Open(Self::Accessibility),
                },
                Row {
                    title: "Commentary",
                    action: Action::Open(Self::Commentary),
                },
                Row {
                    title: "Controls",
                    action: Action::Open(Self::Controls),
                },
                Row {
                    title: "HUD",
                    action: Action::Open(Self::Hud),
                },
            ],
            Self::Accessibility | Self::Commentary => &[],
            Self::Controls => &[
                Row {
                    title: "Motion Control",
                    action: Action::Toggle("motion"),
                },
                Row {
                    title: "Flick to Dash",
                    action: Action::FlickToDash,
                },
                Row {
                    title: "Reticle/Camera",
                    action: Action::NativePage(CAMERA),
                },
            ],
            Self::Hud => &[
                Row {
                    title: "Health Display",
                    action: Action::Toggle("health"),
                },
                Row {
                    title: "Score Display",
                    action: Action::Toggle("score"),
                },
                Row {
                    title: "Battery Display",
                    action: Action::Toggle("battery"),
                },
                Row {
                    title: "View Display",
                    action: Action::Toggle("view"),
                },
                Row {
                    title: "Portraits",
                    action: Action::Toggle("portraits"),
                },
                Row {
                    title: "Special Orb",
                    action: Action::Toggle("specialorb"),
                },
                Row {
                    title: "Powers",
                    action: Action::Toggle("powers"),
                },
                Row {
                    title: "Hearts",
                    action: Action::Toggle("hearts"),
                },
            ],
        }
    }

    fn native_range(self, native: usize) -> std::ops::Range<usize> {
        if native < 5 {
            return 0..native;
        }
        match self {
            Self::Accessibility => 0..4,
            Self::Commentary => 4..native,
            _ => 0..0,
        }
    }

    fn added_rows(self, native: usize) -> &'static [Row] {
        if native < 5 { &[] } else { self.rows() }
    }

    fn category_cursor(self) -> u32 {
        Self::Categories
            .rows()
            .iter()
            .position(|row| matches!(row.action, Action::Open(page) if page == self))
            .map_or(1, |index| index as u32 + 1)
    }
}

const TITLE_PAGES: [Page; 3] = [Page::Categories, Page::Controls, Page::Hud];
const TITLE_COUNT: usize = Page::Categories.rows().len() + Page::Controls.rows().len() + Page::Hud.rows().len();

fn titles() -> impl Iterator<Item = &'static Row> {
    TITLE_PAGES.into_iter().flat_map(Page::rows)
}

fn title_index(page: Page, index: usize) -> usize {
    TITLE_PAGES.into_iter().take_while(|&earlier| earlier != page).map(|earlier| earlier.rows().len()).sum::<usize>() + index
}

fn title_width(row: &Row) -> f32 {
    (row.title.len() as f32 * 6.5 + 10.0).ceil()
}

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
    seen: Option<u64>,
    page: Page,
    flick_to_dash_changed: bool,
    ignore_held_touch: bool,
    return_cursor: Option<u32>,
    first: usize,
    selected: i32,
    wheel: f32,
    drag: Option<f32>,
    draw_scrollbar: bool,
    pub(super) drawing_slot: Option<usize>,
    titles: [[u8; 16]; TITLE_COUNT],
    titles_ready: bool,
    /// where each title is drawn in the atlas, found as the List opens
    places: [(f32, f32); TITLE_COUNT],
    /// remaining title indices queued for drawing into the atlas
    pending_titles: Vec<usize>,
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
        *self = Self {
            flick_to_dash_changed: self.flick_to_dash_changed,
            ..Self::default()
        };
    }

    fn reset_viewport(&mut self) {
        self.first = 0;
        self.wheel = 0.0;
        self.selected = -1;
        self.drag = None;
        self.draw_scrollbar = false;
    }

    fn last_start(&self) -> usize {
        self.count.saturating_sub(VISIBLE)
    }

    pub(super) fn scrollable(&self, frame: u64) -> bool {
        self.last_start() > 0 && self.seen.is_some_and(|seen| frame <= seen + 3)
    }

    pub(super) fn scroll(&mut self, point: Option<(f32, f32)>, dy: f32) -> bool {
        if !dy.is_finite()
            || dy == 0.0
            || !point.is_some_and(|(x, y)| (26.0..320.0).contains(&x) && (20.0..185.0).contains(&y))
        {
            return false;
        }
        self.wheel = (self.wheel + dy).clamp(-(self.count as f32), self.count as f32);
        let steps = self.wheel.trunc();
        self.wheel -= steps;
        self.first = self
            .first
            .saturating_add_signed(steps as isize)
            .min(self.last_start());
        true
    }

    fn thumb(&self, count: usize) -> (f32, f32) {
        let step = SCROLLBAR[3] / count as f32;
        (
            SCROLLBAR[1] + self.first.min(count - VISIBLE) as f32 * step,
            VISIBLE as f32 * step,
        )
    }

    fn touch_scrollbar(&mut self, x: i32, y: i32, began: bool) -> bool {
        let y = y as f32;
        let [left, top, width, height] = SCROLLBAR;
        if self.last_start() == 0
            || (self.drag.is_none()
                && !((left..left + width).contains(&(x as f32))
                    && (top..top + height).contains(&y)))
        {
            return false;
        }
        if began {
            let (thumb_y, thumb_height) = self.thumb(self.count);
            self.drag = Some(if (thumb_y..thumb_y + thumb_height).contains(&y) {
                y - thumb_y
            } else {
                thumb_height / 2.0
            });
        }
        if let Some(grab) = self.drag {
            self.first = (((y - grab - top) / (height / self.count as f32)).round() as usize)
                .min(self.last_start());
        }
        true
    }

    pub(super) fn release_scrollbar(&mut self) {
        self.drag = None;
    }

    pub(super) fn ignore_touch(&mut self, touching: bool, began: bool) -> bool {
        if !touching || began {
            self.ignore_held_touch = false;
        }
        self.ignore_held_touch
    }

    fn reveal(&mut self, cursor: i32) {
        if cursor > 0 {
            let index = cursor as usize - 1;
            self.first = self
                .first
                .clamp(index.saturating_sub(VISIBLE - 1), index)
                .min(self.last_start());
        }
    }

    fn observe(&mut self, owner: u32, count: usize, cursor: i32, frame: u64) {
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

fn list_page(system: &System, owner: u32, native_page: u32) -> Page {
    let state = &system.aim_mouse.as_ref().unwrap().pause_settings;
    if native_page == OPTIONS {
        Page::Categories
    } else if state.owner == owner && state.page != Page::Categories {
        state.page
    } else {
        Page::Accessibility
    }
}

fn custom_row(system: &mut System, owner: u32, native_page: u32, index: usize) -> Option<(usize, Row)> {
    let page = list_page(system, owner, native_page);
    let native = native_rows(system, owner);
    let index = index.checked_sub(page.native_range(native).len())?;
    page.added_rows(native).get(index).copied().map(|row| (index, row))
}

fn count(system: &mut System, owner: u32, native_page: u32) -> usize {
    let native = native_rows(system, owner);
    if native_page == OPTIONS && native < 5 {
        return OPTIONS_ROWS as usize;
    }
    let page = list_page(system, owner, native_page);
    page.native_range(native).len() + page.added_rows(native).len()
}

fn custom_list(system: &mut System, owner: u32, page: u32) -> bool {
    page == MORE_CONTROLS || (page == OPTIONS && native_rows(system, owner) >= 5)
}

/// Translate a displayed zero-based index at the native label/value lookup.
fn native_row(system: &mut System, owner: u32, index: u32) -> Option<u32> {
    let page = list_page(system, owner, MORE_CONTROLS);
    let native = native_rows(system, owner);
    page.native_range(native).nth(index as usize).map(|row| row as u32)
}

pub(super) fn update(system: &mut System, owner: u32) {
    if system.aim_mouse.is_none() {
        return;
    }
    let page = read_word(system, owner + OPTIONS_PAGE);
    let options_open = read_word(system, owner + PAUSE_STATE) == 7;
    if !options_open || !matches!(page, OPTIONS | MORE_CONTROLS) {
        let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
        state.seen = None;
        if !options_open {
            state.titles_ready = false;
            state.pending_titles.clear();
        }
        return;
    }
    let frame = system.frames;
    let native = native_rows(system, owner);
    let count = count(system, owner, page);
    let previous_count = read_word(system, owner + ROW_COUNT);
    let cursor = read_word(system, owner + PAUSE_CURSOR) as i32;
    let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
    if state.owner != owner {
        state.owner = owner;
        state.titles_ready = false;
        state.pending_titles.clear();
        state.page = Page::Categories;
        state.return_cursor = None;
        state.reset_viewport();
    }
    let cursor_override = state.return_cursor.take().or_else(|| {
        if page == OPTIONS && native < 5 && (3..=NATIVE_OPTIONS_ROWS).contains(&previous_count) && cursor > 0 {
            Some((cursor as u32).saturating_sub(previous_count - OPTIONS_ROWS).max(1))
        } else if cursor > count as i32 {
            Some(1)
        } else {
            None
        }
    });
    write(system, owner + ROW_COUNT, count as u32);
    if page == OPTIONS && native >= 5 && previous_count != count as u32 {
        write(system, owner + HELP_SELECTION, u32::MAX);
    }
    let cursor = if let Some(cursor) = cursor_override {
        write(system, owner + PAUSE_CURSOR, cursor);
        write(system, owner + HELP_SELECTION, u32::MAX);
        cursor as i32
    } else {
        cursor
    };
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
    let row = titles().nth(index).unwrap();
    let utf16: Vec<u8> = row.title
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
    // Keep the title in its assigned box between the native atlas bands.
    let (x, y) = system.aim_mouse.as_ref().unwrap().pause_settings.places[index];
    cpu.vfp.regs[..7].copy_from_slice(&[0.6, 0.6, x, y, title_width(row), TITLE_HEIGHT, 0.0].map(f32::to_bits));
}

fn title_box(index: usize, place: (f32, f32)) -> [f32; 4] {
    let row = titles().nth(index).unwrap();
    [place.0, place.1, title_width(row), TITLE_HEIGHT]
}

fn boxes_overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

fn pack_titles(taken: &mut Vec<[f32; 4]>, indices: &[usize]) -> Option<Vec<(usize, (f32, f32))>> {
    let mut ordered: Vec<(usize, f32)> = indices
        .iter()
        .map(|&index| (index, title_width(titles().nth(index).unwrap())))
        .collect();
    ordered.sort_by_key(|&(_, width)| std::cmp::Reverse(width as u32));
    let height = TITLE_HEIGHT;
    let mut placed = Vec::with_capacity(ordered.len());
    for (index, width) in ordered {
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
        placed.push((index, found));
    }
    Some(placed)
}

/// Free boxes for the titles: first fit, top to bottom, around every box
/// the native slots hold now and the help band.
fn free_places(used: &[[f32; 4]]) -> Option<[(f32, f32); TITLE_COUNT]> {
    // The font queue blends into the existing atlas, so titles on different
    // pages also need their own boxes. Place the widest ones first.
    let mut taken: Vec<[f32; 4]> = used.to_vec();
    taken.push(HELP_BAND);
    let all: Vec<usize> = (0..TITLE_COUNT).collect();
    let placed = pack_titles(&mut taken, &all)?;
    let mut places = [(0.0, 0.0); TITLE_COUNT];
    for (index, pos) in placed {
        places[index] = pos;
    }
    Some(places)
}

/// Indices of placed titles that overlap any currently populated native atlas box.
fn colliding_titles(used: &[[f32; 4]], places: &[(f32, f32); TITLE_COUNT]) -> Vec<usize> {
    (0..TITLE_COUNT)
        .filter(|&index| {
            let title = title_box(index, places[index]);
            used.iter().any(|&native| boxes_overlap(title, native))
        })
        .collect()
}

/// Repacks only the titles that collided with newly populated native atlas boxes,
/// keeping non-colliding titles in place so they are never blended over themselves.
fn repack_colliding(
    used: &[[f32; 4]],
    places: &[(f32, f32); TITLE_COUNT],
    colliding: &[usize],
) -> Option<[(f32, f32); TITLE_COUNT]> {
    let mut taken: Vec<[f32; 4]> = used.to_vec();
    taken.push(HELP_BAND);
    for index in 0..TITLE_COUNT {
        if !colliding.contains(&index) {
            taken.push(title_box(index, places[index]));
        }
    }
    let placed = pack_titles(&mut taken, colliding)?;
    let mut updated = *places;
    for (index, pos) in placed {
        updated[index] = pos;
    }
    Some(updated)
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
        if let Some(next) = state.pending_titles.pop() {
            draw_title(system, call.owner, next);
            return;
        }
        state.titles_ready = true;
    }
    let [owner, _, page, _] = system.cpu.regs[..4].try_into().unwrap();
    if !matches!(page, OPTIONS | MORE_CONTROLS) {
        return;
    }
    system.cpu.regs[3] = count(system, owner, page) as u32;
    if native_rows(system, owner) >= 5 && read_word(system, owner + 0x20) != 0 {
        let titles_ready = system.aim_mouse.as_ref().unwrap().pause_settings.titles_ready;
        if !titles_ready {
            let used = used_boxes(system, owner);
            let Some(places) = free_places(&used) else {
                log::warn!("Pause More Controls: no room in the atlas for the added titles");
                return;
            };
            let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
            state.places = places;
            state.pending_titles = (1..TITLE_COUNT).rev().collect();
            draw_title(system, owner, 0);
        } else {
            // Opening More Controls populates native atlas slots (y=89, y=109) that were
            // empty when Categories first packed its titles. Repack and redraw any titles
            // whose boxes were overwritten.
            let used = used_boxes(system, owner);
            let places = system.aim_mouse.as_ref().unwrap().pause_settings.places;
            let colliding = colliding_titles(&used, &places);
            if !colliding.is_empty() {
                let (next_places, to_draw) = match repack_colliding(&used, &places, &colliding) {
                    Some(updated) => (updated, colliding),
                    None => match free_places(&used) {
                        Some(updated) => (updated, (0..TITLE_COUNT).collect()),
                        None => {
                            log::warn!("Pause More Controls: no room in the atlas to repack collided titles");
                            return;
                        }
                    },
                };
                let first = to_draw[0];
                let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
                state.places = next_places;
                state.titles_ready = false;
                state.pending_titles = to_draw[1..].iter().copied().rev().collect();
                draw_title(system, owner, first);
            }
        }
    }
}

pub(super) fn apply(system: &mut System, pc: u32) -> bool {
    let [r0, r1, r2, r3] = system.cpu.regs[..4].try_into().unwrap();
    let Some(mouse) = system.aim_mouse.as_ref() else {
        return false;
    };
    match pc {
        LIST_BACKGROUND => {
            let count = match r2 {
                OPTIONS | MORE_CONTROLS => count(system, r0, r2),
                _ => r3 as usize,
            };
            if matches!(r2, OPTIONS | MORE_CONTROLS) {
                system.cpu.regs[3] = count.min(VISIBLE) as u32;
            }
            let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
            state.draw_scrollbar = r2 == MORE_CONTROLS && count > VISIBLE;
        }
        LIST_DRAW => draw_list(system),
        ROW_DRAW => {
            let page = system.cpu.regs[9];
            if !custom_list(system, r0, page) {
                return true;
            }
            let owner = r0;
            let index = system.cpu.regs[4] as usize;
            let count = system.cpu.regs[5] as usize;
            let first = system.aim_mouse.as_ref().unwrap()
                .pause_settings
                .first
                .min(count.saturating_sub(VISIBLE));
            let Some(slot) = index.checked_sub(first).filter(|&slot| slot < VISIBLE) else {
                system.cpu.regs[15] = game(system, ROW_DRAWN);
                return true;
            };
            let y = viewport_top(count) as f32 + slot as f32 * ROW_STEP;
            system.cpu.vfp.regs[1] = y.to_bits();
            system.cpu.vfp.regs[2] = (y + 15.0).to_bits();
            let custom = custom_row(system, owner, page, index);
            let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
            state.drawing_slot = Some(slot);
            if let Some((index, _)) = custom {
                let addr = atlas_uv(owner, LABEL_SLOT);
                let mut old = [0; 16];
                system.memory.read_bytes(addr, &mut old);
                let title = title_index(list_page(system, owner, page), index);
                let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
                system.memory.write_bytes(addr, &state.titles[title]);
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
            let page = read_word(system, owner + OPTIONS_PAGE);
            if !custom_list(system, owner, page) {
                if page == OPTIONS {
                    system.cpu.regs[7] = OPTIONS_ROWS;
                }
                return true;
            }
            let x = system.cpu.regs[9] as i32;
            let y = system.cpu.regs[8] as i32;
            let count = count(system, owner, page);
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
            let row = (26..=294)
                .contains(&x)
                .then_some(y - viewport_top(count))
                .filter(|&y| y >= 0)
                .map(|y| y as usize / ROW_STEP as usize)
                .filter(|&slot| slot < VISIBLE && slot + first < count);
            if let Some(row) = row {
                let index = row + first;
                let opens_page = custom_row(system, owner, page, index)
                    .is_some_and(|(_, row)| matches!(row.action, Action::Open(_) | Action::NativePage(_)));
                system.cpu.regs[4] = (index + 1) as u32;
                // A category opens on its first click, like the native Back Control.
                system.cpu.regs[5] = u32::from(opens_page);
                system.cpu.regs[15] = game(system, ROW_TOUCHED);
                let mouse = system.aim_mouse.as_mut().unwrap();
                if opens_page && began {
                    mouse.pause_settings.ignore_held_touch = true;
                }
                if let Some(hovering) = mouse.hovering.as_mut() {
                    hovering.looked = true;
                    hovering.found = true;
                }
            } else {
                system.cpu.regs[15] = game(system, LIST_MISS);
            }
        }
        ROW_MAP => {
            if custom_list(system, r0, r1) {
                if let Some((_, row)) = custom_row(system, r0, r1, r2 as usize) {
                    let mouse = system.aim_mouse.as_ref().unwrap();
                    let (choices, value) = match row.action {
                        Action::Open(_) | Action::NativePage(_) => (0, 0),
                        Action::Toggle(body) => (2, u32::from(!shown(mouse, body))),
                        Action::FlickToDash => (2, u32::from(!mouse.flick_to_dash)),
                    };
                    let result = read_word(system, system.cpu.regs[13]);
                    write(system, r3, choices);
                    write(system, result, value);
                    system.cpu.regs[0] = LABEL_SLOT;
                    return_to_caller(system);
                } else if r1 == MORE_CONTROLS {
                    if let Some(row) = native_row(system, r0, r2) {
                        system.cpu.regs[2] = row;
                    }
                }
            } else if r1 == OPTIONS && r2 < OPTIONS_ROWS {
                system.cpu.regs[2] = r2 + HIDDEN_OPTIONS_ROWS;
            }
        }
        OPTIONS_ACTIVATE => {
            let page = read_word(system, r0 + OPTIONS_PAGE);
            if custom_list(system, r0, page) {
                if let Some((_, row)) = custom_row(system, r0, page, r1.wrapping_sub(1) as usize) {
                    let target = match row.action {
                        Action::Open(category) => {
                            let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
                            state.owner = r0;
                            state.page = category;
                            MORE_CONTROLS
                        }
                        Action::NativePage(target) => target,
                        _ => return true,
                    };
                    system.cpu.regs[1] = target;
                    system.cpu.regs[2] = 1;
                    system.cpu.regs[15] = game(system, CHANGE_PAGE);
                }
            } else if page == OPTIONS && (1..=OPTIONS_ROWS).contains(&r1) {
                system.cpu.regs[1] = r1 + HIDDEN_OPTIONS_ROWS;
            }
        }
        CHANGE_PAGE => {
            let from = read_word(system, r0 + OPTIONS_PAGE);
            let native = native_rows(system, r0);
            let state = &mut system.aim_mouse.as_mut().unwrap().pause_settings;
            if native >= 5 {
                if r1 == OPTIONS {
                    state.return_cursor = match from {
                        MORE_CONTROLS => Some(state.page.category_cursor()),
                        VOLUME => Some(1),
                        CAMERA if state.owner == r0 && state.page == Page::Controls => {
                            system.cpu.regs[1] = MORE_CONTROLS;
                            Some(Page::Controls.rows().len() as u32)
                        }
                        _ => None,
                    };
                }
                state.reset_viewport();
            }
        }
        ROW_ACTIVATE => {
            if r0 == MORE_CONTROLS
                && custom_row(system, system.cpu.regs[4], r0, r1.wrapping_sub(1) as usize).is_some()
            {
                system.cpu.regs[15] = game(system, ACTIVATE_ALLOWED);
            }
        }
        ROW_APPLY => {
            if r1 == MORE_CONTROLS {
                let Some((_, row)) = custom_row(system, r0, r1, r2.wrapping_sub(1) as usize) else {
                    return true;
                };
                match row.action {
                    Action::Toggle(body) => {
                        let mouse = system.aim_mouse.as_mut().unwrap();
                        let next = toggle_value(shown(mouse, body), r3);
                        set_shown(mouse, body, next);
                    }
                    Action::FlickToDash => {
                        let mouse = system.aim_mouse.as_mut().unwrap();
                        let next = toggle_value(mouse.flick_to_dash, r3);
                        if mouse.flick_to_dash != next {
                            mouse.flick_to_dash = next;
                            mouse.pause_settings.flick_to_dash_changed = true;
                        }
                    }
                    Action::Open(_) | Action::NativePage(_) => return true,
                }
                system.cpu.regs[0] = u32::MAX;
                return_to_caller(system);
            }
        }
        ROW_HELP => {
            let page = read_word(system, r0 + OPTIONS_PAGE);
            if r1 != 0 && custom_list(system, r0, page) {
                if let Some((_, row)) = custom_row(system, r0, page, r1.wrapping_sub(1) as usize) {
                    system.cpu.regs[1] = if matches!(row.action, Action::NativePage(VOLUME)) { 3 } else { u32::MAX };
                } else if page == MORE_CONTROLS {
                    if let Some(row) = native_row(system, r0, r1.wrapping_sub(1)) {
                        system.cpu.regs[1] = row + 1;
                    }
                }
            } else if page == OPTIONS && (1..=OPTIONS_ROWS).contains(&r1) {
                system.cpu.regs[1] = r1 + HIDDEN_OPTIONS_ROWS;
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
    let (thumb_y, thumb_height) = state.thumb(state.count);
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

fn toggle_value(enabled: bool, input: u32) -> bool {
    match input {
        0 => true,
        1 => false,
        4 | 6 | 9 | u32::MAX => !enabled,
        _ => enabled,
    }
}

impl AimMouse {
    pub fn take_changed_flick_to_dash(&mut self) -> Option<bool> {
        std::mem::take(&mut self.pause_settings.flick_to_dash_changed)
            .then_some(self.flick_to_dash)
    }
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
        let boxes: Vec<[f32; 4]> = places.iter().zip(titles()).map(|(&(x, y), row)| [x, y, title_width(row), TITLE_HEIGHT]).collect();
        let apart = |a: [f32; 4], b: [f32; 4]| a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1];
        for (i, &title) in boxes.iter().enumerate() {
            assert!(title[0] + title[2] <= ATLAS_SIZE.0 && title[1] + title[3] <= ATLAS_SIZE.1, "{title:?} inside");
            assert!(NATIVE.iter().chain([&HELP_BAND]).all(|&native| apart(title, native)), "{title:?} clear of the native boxes");
            assert!(boxes[i + 1..].iter().all(|&other| apart(title, other)), "{title:?} clear of the other titles");
        }
    }

    #[test]
    fn late_more_controls_native_boxes_trigger_repack_of_only_colliding_titles() {
        // First visit to Options only has the y=1 and y=49 native slots populated; More Controls' y=89/y=109 slots are empty.
        let options_only: Vec<[f32; 4]> = NATIVE.iter().copied().filter(|b| b[1] < 80.0).collect();
        let initial = free_places(&options_only).expect("initial packing");

        // Opening HUD/More Controls populates the rest of NATIVE (y=89, y=109), colliding with titles placed there.
        let colliding = colliding_titles(&NATIVE, &initial);
        assert!(!colliding.is_empty(), "expected initial packing to collide with late More Controls slots");

        let repacked = repack_colliding(&NATIVE, &initial, &colliding).expect("repack colliding titles");
        assert!(colliding_titles(&NATIVE, &repacked).is_empty(), "repacked titles must not overlap any native box");

        // Non-colliding titles stay in their exact original boxes so they are never blended over themselves.
        for index in 0..TITLE_COUNT {
            if !colliding.contains(&index) {
                assert_eq!(repacked[index], initial[index], "non-colliding title {index} moved");
            }
        }
        let boxes: Vec<[f32; 4]> = repacked.iter().enumerate().map(|(i, &p)| title_box(i, p)).collect();
        let apart = |a: [f32; 4], b: [f32; 4]| a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1];
        for (i, &title) in boxes.iter().enumerate() {
            assert!(title[0] + title[2] <= ATLAS_SIZE.0 && title[1] + title[3] <= ATLAS_SIZE.1, "{title:?} inside");
            assert!(NATIVE.iter().chain([&HELP_BAND]).all(|&native| apart(title, native)), "{title:?} clear of native");
            assert!(boxes[i + 1..].iter().all(|&other| apart(title, other)), "{title:?} clear of other titles");
        }
    }

    #[test]
    fn options_keeps_the_native_actions_for_volume_and_more_controls() {
        let mut system = System::new(crate::Config::default());
        let owner = 0x1400_0000;
        system.memory.map(
            owner,
            0x2000_0000,
            0x1000,
            crate::memory::Permission::RW,
            crate::memory::MemoryState::Private,
        );
        system.aim_mouse = Some(AimMouse::default());
        write(&mut system, owner + PAUSE_STATE, 7);
        write(&mut system, owner + OPTIONS_PAGE, OPTIONS);
        write(&mut system, owner, 0x20000);

        for (count, cursor, expected) in [(4, 0, 0), (4, 1, 1), (4, 2, 1), (4, 3, 1), (4, 4, 2), (3, 2, 1), (3, 3, 2)] {
            write(&mut system, owner + ROW_COUNT, count);
            write(&mut system, owner + PAUSE_CURSOR, cursor);
            update(&mut system, owner);
            assert_eq!(read_word(&mut system, owner + ROW_COUNT), 2);
            assert_eq!(read_word(&mut system, owner + PAUSE_CURSOR), expected);
        }

        for (cursor, native) in [(0, 0), (1, 3), (2, 4)] {
            system.cpu.regs[..2].copy_from_slice(&[owner, cursor]);
            assert!(apply(&mut system, OPTIONS_ACTIVATE));
            assert_eq!(system.cpu.regs[1], native);
        }
    }

    #[test]
    fn native_submenus_keep_the_original_row_indices() {
        for native in [5, 6] {
            assert_eq!(Page::Accessibility.native_range(native), 0..4);
            assert_eq!(Page::Commentary.native_range(native), 4..native);
            assert_eq!(Page::Controls.native_range(native), 0..0);
        }
        assert_eq!(Page::Categories.native_range(4), 0..4);
        assert!(Page::Categories.added_rows(4).is_empty());
    }

    #[test]
    fn flick_to_dash_row_updates_the_live_setting_and_reports_the_change_once() {
        let mut system = System::new(crate::Config::default());
        let owner = 0x1400_0000;
        system.memory.map(
            owner,
            0x2000_0000,
            0x1000,
            crate::memory::Permission::RW,
            crate::memory::MemoryState::Private,
        );
        let mut mouse = AimMouse::default();
        mouse.pause_settings.owner = owner;
        mouse.pause_settings.page = Page::Controls;
        assert!(mouse.flick_to_dash);
        system.aim_mouse = Some(mouse);

        system.cpu.regs[..4].copy_from_slice(&[owner, MORE_CONTROLS, 2, 4]);
        assert!(apply(&mut system, ROW_APPLY));
        let mouse = system.aim_mouse.as_mut().unwrap();
        assert!(!mouse.flick_to_dash);
        assert_eq!(mouse.take_changed_flick_to_dash(), Some(false));
        assert_eq!(mouse.take_changed_flick_to_dash(), None);
    }

    #[test]
    fn each_row_shares_a_generated_rows_setting() {
        let mut settings = super::super::RowSettings::default();
        for row in Page::Controls.rows().iter().chain(Page::Hud.rows()) {
            if let Action::Toggle(body) = row.action {
                assert!(settings.value(body).is_some(), "{body}");
                settings.set_value(body, false);
            }
        }
        assert!(!settings.health && !settings.score && !settings.powers && settings.autosave && !settings.show_fps);
    }
}
