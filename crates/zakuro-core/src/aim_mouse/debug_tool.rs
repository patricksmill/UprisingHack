//! The Debug window's game side (Developer tools): warping to any part of a
//! chapter, invincibility, full health and the hearts. Only data is read and
//! written, no code is hooked, and every static goes through `region::game`
//! so the European and Japanese builds work too. Addresses and how each was
//! found are in kiu/analysis/DEBUG_TOOL.md.

use super::region;
use crate::System;

/// where the game keeps its GameData pointer
const GAME_DATA: u32 = 0x00D6_36B4;
/// where the game keeps its stage manager pointer
const STAGE_MANAGER: u32 = 0x00D6_35E0;
/// where the game keeps its save data pointer
const SAVE_DATA: u32 = 0x00D6_36C4;
/// the object handle table, 8-byte entries {object, generation}
const HANDLES: u32 = 0x00E1_1614;
/// each chapter's parts in play order, {entries, count} by chapter index
const PART_TABLE: u32 = 0x00D4_C400;

/// GameData + this: the stage being played
const CURRENT_STAGE: u32 = 0x1EFC;
/// GameData + these: the chapter the Fiend's Cauldron will start (s8 and
/// s32) and its first part (s8), set by Chapter Select's A (0x0038B214)
const CAULDRON_CHAPTER: u32 = 0x2B54C;
const CAULDRON_PART: u32 = 0x2B54D;
const CAULDRON_CHAPTER_WORD: u32 = 0x2B5A4;
/// stage manager + this: the stage-end request (s8, -1 none) and its step (s32)
const END_REQUEST: u32 = 0xE8;
const END_STEP: u32 = 0xEC;
/// the request that moves `step` parts on from the current one and loads it
const ADVANCE_PART: u8 = 1;
/// stage manager + this: the player's handle
const PLAYER_HANDLE: u32 = 0xB278;
/// stage manager + this: the hearts picked up in this chapter so far
const CHAPTER_HEARTS: u32 = 0xA68;
/// save data + this: the hearts banked
const TOTAL_HEARTS: u32 = 0x6460;
/// the most hearts the game keeps
pub const MOST_HEARTS: u32 = 9_999_999;
/// the player + this: the health component
const HEALTH: u32 = 0x208;
/// health component + these: current and max health, the damage multiplier (all f32)
const CURRENT_HEALTH: u32 = 0x178;
const MAX_HEALTH: u32 = 0x17C;
const DAMAGE_TAKEN: u32 = 0x1C4;

/// story chapters are indices 0..CHAPTERS
pub const CHAPTERS: u8 = 25;
/// more parts than any chapter has, so a bad table can't run on
const MOST_PARTS: u32 = 16;

/// a place in a chapter as the game names it: the chapter (Chapter 1 is 0),
/// Air (0) or Land (1), and the area and sub-area in that part
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage {
    pub chapter: u8,
    pub part: u8,
    pub area: i32,
    pub sub: i32,
}

impl Stage {
    /// "Air", "Land", "Land · area 0" and so on
    pub fn label(&self) -> String {
        let mut label = match self.part {
            0 => "Air".to_owned(),
            1 => "Land".to_owned(),
            part => format!("Part {part}"),
        };
        if self.area >= 0 {
            label += &format!(" · area {}", self.area);
        }
        if self.sub != 0 {
            label += &format!(" · {}", self.sub + 1);
        }
        label
    }
}

/// what the Debug window keeps on and asks for
#[derive(Debug, Default)]
pub struct DebugTool {
    /// the player takes no damage
    pub invincible: bool,
    /// the player's health stays full
    pub full_health: bool,
    /// the damage multiplier invincibility replaced, and whose it was
    replaced: Option<(u32, u32)>,
    /// a warp waiting for the next frame
    warp: Option<Stage>,
}

/// what the Debug window shows of the game
#[derive(Debug, Clone, Default)]
pub struct Live {
    /// the stage being played, in a story chapter
    pub stage: Option<Stage>,
    /// the player's current and max health, in a battle
    pub health: Option<(f32, f32)>,
    pub chapter_hearts: Option<u32>,
    pub total_hearts: Option<u32>,
}

fn read_word(system: &mut System, at: u32) -> u32 {
    let mut word = [0u8; 4];
    system.memory.read_bytes(at, &mut word);
    u32::from_le_bytes(word)
}

fn write_word(system: &mut System, at: u32, value: u32) {
    system.memory.write_bytes(at, &value.to_le_bytes());
}

/// a pointer the game keeps at a USA static, none while it's unset
fn pointer(system: &mut System, usa: u32) -> Option<u32> {
    let at = region::game(system, usa);
    if at == u32::MAX {
        return None;
    }
    Some(read_word(system, at)).filter(|&pointer| pointer >= 0x0010_0000 && pointer % 4 == 0)
}

fn read_stage(system: &mut System, at: u32) -> Stage {
    let head = read_word(system, at);
    Stage { chapter: head as u8, part: (head >> 8) as u8, area: read_word(system, at + 4) as i32, sub: read_word(system, at + 8) as i32 }
}

/// the player object, in a battle
fn player(system: &mut System) -> Option<u32> {
    let manager = pointer(system, STAGE_MANAGER)?;
    let handle = read_word(system, manager + PLAYER_HANDLE);
    let entry = region::game(system, HANDLES) + (handle & 0x1FF) * 8;
    let generation = handle >> 9;
    if generation == 0 || generation == 0x7F_FFFF || read_word(system, entry + 4) != generation {
        return None;
    }
    Some(read_word(system, entry)).filter(|&object| object >= 0x0010_0000)
}

/// the player's health component, in a battle
fn health(system: &mut System) -> Option<u32> {
    let player = player(system)?;
    Some(read_word(system, player + HEALTH)).filter(|&component| component >= 0x0010_0000)
}

/// the stage being played, while a story chapter is. The hub and the
/// Armory keep chapter -1 there and the Practice Range 0x60, so a story
/// chapter is told by the chapter alone: the mode flags at GameData + 0x1F18
/// are 0 in a chapter freshly started from the Fiend's Cauldron and 0x800 in
/// one resumed, so they can't tell it
pub fn current_stage(system: &mut System) -> Option<Stage> {
    let data = pointer(system, GAME_DATA)?;
    Some(read_stage(system, data + CURRENT_STAGE)).filter(|stage| stage.chapter < CHAPTERS && stage.part <= 1)
}

/// a chapter's parts in play order (Chapter 1 is 0), the places a warp can go
pub fn chapter_parts(system: &mut System, chapter: u8) -> Vec<Stage> {
    if chapter >= CHAPTERS {
        return Vec::new();
    }
    let at = region::game(system, PART_TABLE);
    if at == u32::MAX {
        return Vec::new();
    }
    let row = at + u32::from(chapter) * 8;
    let (entries, count) = (read_word(system, row), read_word(system, row + 4));
    if entries < 0x0010_0000 || count > MOST_PARTS {
        return Vec::new();
    }
    (0..count).map(|index| read_stage(system, entries + index * 12)).filter(|stage| stage.chapter == chapter).collect()
}

/// what the Debug window shows
pub fn live(system: &mut System) -> Live {
    let manager = pointer(system, STAGE_MANAGER);
    let health = health(system).map(|component| {
        (f32::from_bits(read_word(system, component + CURRENT_HEALTH)), f32::from_bits(read_word(system, component + MAX_HEALTH)))
    });
    let stage = current_stage(system);
    Live {
        chapter_hearts: manager.filter(|_| stage.is_some()).map(|manager| read_word(system, manager + CHAPTER_HEARTS)),
        total_hearts: pointer(system, SAVE_DATA).map(|save| read_word(system, save + TOTAL_HEARTS)),
        stage,
        health,
    }
}

/// why a warp can't go now, none when it can: the game has to be playing a
/// story chapter's battle, as the stage-end request it rides on is
pub fn warp_refused(system: &mut System) -> Option<&'static str> {
    if current_stage(system).is_none() {
        return Some("Warp works during a chapter. Start any chapter first.");
    }
    if player(system).is_none() {
        return Some("Warp works once Pit is in the battle.");
    }
    None
}

/// makes the Fiend's Cauldron, while it's up, start chapter (Chapter 1 is 0)
/// at Move Out, with its intensity and bet, whichever chapter opened it.
/// false when the Cauldron isn't up or the chapter has no parts
pub fn set_cauldron_chapter(system: &mut System, chapter: u8) -> bool {
    let frame = system.frames;
    if !system.aim_mouse.as_ref().is_some_and(|mouse| mouse.cauldron_shown(frame)) {
        return false;
    }
    let Some(first) = chapter_parts(system, chapter).first().copied() else { return false };
    let Some(data) = pointer(system, GAME_DATA) else { return false };
    system.memory.write_bytes(data + CAULDRON_CHAPTER, &[chapter, first.part]);
    debug_assert_eq!(CAULDRON_PART, CAULDRON_CHAPTER + 1);
    write_word(system, data + CAULDRON_CHAPTER_WORD, u32::from(chapter));
    log::info!("debug: the Cauldron starts Chapter {}", chapter + 1);
    true
}

/// the chapter the Fiend's Cauldron will start, Chapter 1 being 0
pub fn cauldron_chapter(system: &mut System) -> Option<u8> {
    let frame = system.frames;
    if !system.aim_mouse.as_ref().is_some_and(|mouse| mouse.cauldron_shown(frame)) {
        return None;
    }
    let data = pointer(system, GAME_DATA)?;
    let mut chapter = [0u8];
    system.memory.read_bytes(data + CAULDRON_CHAPTER, &mut chapter);
    Some(chapter[0]).filter(|&chapter| chapter < CHAPTERS)
}

/// the banked hearts, set to hearts (up to the game's most)
pub fn set_total_hearts(system: &mut System, hearts: u32) {
    if let Some(save) = pointer(system, SAVE_DATA) {
        write_word(system, save + TOTAL_HEARTS, hearts.min(MOST_HEARTS));
    }
}

/// the player's health, filled up
pub fn fill_health(system: &mut System) {
    if let Some(component) = health(system) {
        let max = read_word(system, component + MAX_HEALTH);
        write_word(system, component + CURRENT_HEALTH, max);
    }
}

impl DebugTool {
    /// Keep the saved multiplier until the next frame can restore it safely.
    pub fn disable(&mut self) {
        self.invincible = false;
        self.full_health = false;
        self.warp = None;
    }

    /// warp to stage on the next frame, through the game's own Midstage Loading
    pub fn warp(&mut self, stage: Stage) {
        self.warp = Some(stage);
    }

    /// whether a warp is waiting
    pub fn warping(&self) -> bool {
        self.warp.is_some()
    }
}

/// once a frame, before the game runs: the warp asked for, and what's kept on
pub(crate) fn run(system: &mut System) {
    let Some(mouse) = system.aim_mouse.as_mut() else { return };
    let (invincible, full_health, warp) = (mouse.debug.invincible, mouse.debug.full_health, mouse.debug.warp.take());
    let replaced = mouse.debug.replaced;
    if let Some(stage) = warp {
        start_warp(system, stage);
    }
    // invincibility zeroes the damage multiplier; the player is rebuilt with
    // each stage, so it's kept zero rather than written once
    let component = if invincible || replaced.is_some() || full_health { health(system) } else { None };
    let mut now_replaced = replaced;
    match (invincible, component) {
        (true, Some(component)) => {
            let taken = read_word(system, component + DAMAGE_TAKEN);
            if taken != 0 {
                now_replaced = Some((component, taken));
                write_word(system, component + DAMAGE_TAKEN, 0);
            }
        }
        (false, _) => {
            if let Some((was, original)) = replaced {
                if component == Some(was) && read_word(system, was + DAMAGE_TAKEN) == 0 {
                    write_word(system, was + DAMAGE_TAKEN, original);
                }
                now_replaced = None;
            }
        }
        _ => {}
    }
    if full_health {
        fill_health(system);
    }
    if let Some(mouse) = system.aim_mouse.as_mut() {
        mouse.debug.replaced = now_replaced;
    }
}

/// asks the game to load stage: it becomes the current stage and the
/// stage-end request moves no parts on from it, so the game's own loading
/// takes the player there (DEBUG_TOOL.md, verified warps)
fn start_warp(system: &mut System, stage: Stage) {
    if warp_refused(system).is_some() {
        return;
    }
    let (Some(data), Some(manager)) = (pointer(system, GAME_DATA), pointer(system, STAGE_MANAGER)) else { return };
    let head = read_word(system, data + CURRENT_STAGE);
    write_word(system, data + CURRENT_STAGE, (head & 0xFFFF_0000) | u32::from(stage.part) << 8 | u32::from(stage.chapter));
    write_word(system, data + CURRENT_STAGE + 4, stage.area as u32);
    write_word(system, data + CURRENT_STAGE + 8, stage.sub as u32);
    write_word(system, manager + END_STEP, 0);
    let request = read_word(system, manager + END_REQUEST);
    write_word(system, manager + END_REQUEST, (request & 0xFFFF_FF00) | u32::from(ADVANCE_PART));
    log::info!("debug warp to Chapter {} {}", stage.chapter + 1, stage.label());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{MemoryState, Permission};

    #[test]
    fn rejected_warp_and_disabling_tools_leave_the_stage_alone() {
        let mut system = System::new(crate::Config::default());
        system.aim_mouse = Some(Default::default());
        let data = 0x1400_0000;
        let manager = data + 0x4000;
        let player = data + 0x10000;
        let component = player + 0x1000;
        for (at, physical, size) in [
            (GAME_DATA & !0xfff, 0x2000_0000, 0x1000),
            (HANDLES & !0xfff, 0x2000_1000, 0x1000),
            (data, 0x2000_2000, 0x12000),
        ] {
            system.memory.map(at, physical, size, Permission::RW, MemoryState::Private);
        }
        write_word(&mut system, GAME_DATA, data);
        write_word(&mut system, STAGE_MANAGER, manager);
        let target = Stage { chapter: 2, part: 1, area: 0, sub: 0 };
        system.aim_mouse.as_mut().unwrap().debug.warp(target);
        run(&mut system);
        assert_eq!(read_word(&mut system, data + CURRENT_STAGE), 0);
        assert_eq!(read_word(&mut system, manager + END_REQUEST), 0);
        assert!(!system.aim_mouse.as_ref().unwrap().debug.warping());

        write_word(&mut system, manager + PLAYER_HANDLE, 1 << 9);
        write_word(&mut system, HANDLES, player);
        write_word(&mut system, HANDLES + 4, 1);
        write_word(&mut system, player + HEALTH, component);
        let original = 1.5f32.to_bits();
        write_word(&mut system, component + DAMAGE_TAKEN, original);
        write_word(&mut system, component + MAX_HEALTH, 10f32.to_bits());
        let debug = &mut system.aim_mouse.as_mut().unwrap().debug;
        debug.invincible = true;
        debug.full_health = true;
        run(&mut system);
        assert_eq!(read_word(&mut system, component + DAMAGE_TAKEN), 0);
        assert_eq!(read_word(&mut system, component + CURRENT_HEALTH), 10f32.to_bits());

        write_word(&mut system, component + CURRENT_HEALTH, 5f32.to_bits());
        let debug = &mut system.aim_mouse.as_mut().unwrap().debug;
        debug.warp(target);
        debug.disable();
        run(&mut system);
        assert_eq!(read_word(&mut system, component + DAMAGE_TAKEN), original);
        assert_eq!(read_word(&mut system, component + CURRENT_HEALTH), 5f32.to_bits());
        assert_eq!(read_word(&mut system, manager + END_REQUEST), 0);
        assert_eq!(read_word(&mut system, data + CURRENT_STAGE), 0);
    }

    #[test]
    fn stages_are_labelled_by_part_and_area() {
        assert_eq!(Stage { chapter: 2, part: 0, area: -1, sub: 0 }.label(), "Air");
        assert_eq!(Stage { chapter: 2, part: 1, area: 0, sub: 0 }.label(), "Land · area 0");
        assert_eq!(Stage { chapter: 20, part: 1, area: -1, sub: 1 }.label(), "Land · 2");
    }
}
