//! The hooks name the USA cartridge's addresses. Another build's code is laid
//! out apart from it, so every address that crosses between the hooks and the
//! running game goes through here, one way or the other: what the game hands
//! the hooks (the pc, the lr, a vtable read from memory) by `usa`, what the
//! hooks hand the game (a jump, a call, a word read or written at a fixed
//! address) by `game`. That goes for data and bss too: the European build has
//! them where the USA one does, but the Japanese one lays a table of its data
//! out apart, and every static from it to a page-aligned one in bss
//! (USA 0x00D49DE4 to 0x00DC5000) is 0x68 bytes lower. A static's address the
//! game keys something by (a kind, a work's key) goes by `game` as well.
//!
//! The tables are generated (`kiu/scripts/region_map.py rust`, `--build jpn`
//! for the Japanese one), each address in them checked in
//! kiu/analysis/eur-hooks.md and jpn-hooks.md.

mod eur;
mod jpn;

use super::{EUR_PROGRAM_ID, JPN_PROGRAM_ID, PROGRAM_ID, UNDUB_PROGRAM_ID};
use crate::System;

/// whose code is running, as far as the hooks' addresses go
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Build {
    /// the USA cartridge's code, the addresses the hooks name; the Undub's is the same
    #[default]
    Usa,
    /// the European cartridge's
    Eur,
    /// the Japanese cartridge's
    Jpn,
}

/// a USA address with none in the running build: a hook never stops, jumps, calls, reads or writes there
const NOWHERE: u32 = u32::MAX;

/// the game image, which each build lays out its own way; past it the heap and the rest, which no build moves
const IMAGE: std::ops::Range<u32> = 0x0010_0000..0x00F3_6000;

impl Build {
    /// the build of a title the hooks run on, none for one they don't know
    pub fn of(program_id: u64) -> Option<Build> {
        match program_id {
            PROGRAM_ID | UNDUB_PROGRAM_ID => Some(Build::Usa),
            EUR_PROGRAM_ID => Some(Build::Eur),
            JPN_PROGRAM_ID => Some(Build::Jpn),
            _ => None,
        }
    }

    /// the running game's address of the USA address
    pub fn game(self, usa: u32) -> u32 {
        match self {
            Build::Usa => usa,
            Build::Eur => translate(eur::USA_TO_EUR, usa),
            Build::Jpn => translate(jpn::USA_TO_JPN, usa),
        }
    }

    /// the USA address of the running game's address
    pub fn usa(self, game: u32) -> u32 {
        match self {
            Build::Usa => game,
            Build::Eur => translate(eur::EUR_TO_USA, game),
            Build::Jpn => translate(jpn::JPN_TO_USA, game),
        }
    }
}

/// by the range the address is in; one outside the image stays as it is, one
/// in it but in no range goes nowhere, so it can't pass for another address
fn translate(ranges: &[(u32, u32, i32)], address: u32) -> u32 {
    if !IMAGE.contains(&address) {
        return address;
    }
    let index = ranges.partition_point(|&(start, _, _)| start <= address);
    match index.checked_sub(1).map(|index| ranges[index]) {
        Some((_, end, delta)) if address < end => address.wrapping_add_signed(delta),
        _ => NOWHERE,
    }
}

/// the running game's address of a USA one
pub(crate) fn game(system: &System, usa: u32) -> u32 {
    system.build.game(usa)
}

/// the USA address of one the running game has
pub(crate) fn usa(system: &System, game: u32) -> u32 {
    system.build.usa(game)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usa_code_is_its_own() {
        for address in [0x0010_0000, 0x0060_D66C, 0x00CE_C2B8, 0x00D6_36C4, 0x1400_0000] {
            assert_eq!(Build::Usa.game(address), address);
            assert_eq!(Build::Usa.usa(address), address);
        }
    }

    // rows of kiu/analysis/eur-hooks.md across the image: text in a segment,
    // text in a block the linker moved, a jump table, rodata at both its
    // shifts, data and bss
    #[test]
    fn european_addresses_are_the_mapped_ones_and_go_back() {
        for (usa, eur) in [
            (0x0060_D66C, 0x0060_D7B8),
            (0x0092_F408, 0x0092_F5A0),
            (0x0035_06C4, 0x0035_075C),
            (0x00A0_1FC8, 0x00A0_224C),
            (0x0048_A7E4, 0x0048_A87C),
            (0x00CA_2730, 0x00CA_2730),
            (0x00CE_C2B8, 0x00CE_C358),
            (0x00D2_0080, 0x00D2_0120),
            (0x00D6_36C4, 0x00D6_36C4),
            (0x00E6_F98C, 0x00E6_F98C),
        ] {
            assert_eq!(Build::Eur.game(usa), eur, "{usa:#010x}");
            assert_eq!(Build::Eur.usa(eur), usa, "{eur:#010x}");
        }
        // a return address after a mapped call goes along with it
        assert_eq!(Build::Eur.game(0x00A3_5AF4 + 4), Build::Eur.game(0x00A3_5AF4) + 4);
    }

    // rows of kiu/analysis/jpn-hooks.md the same way
    #[test]
    fn japanese_addresses_are_the_mapped_ones_and_go_back() {
        for (usa, jpn) in [
            (0x0060_D66C, 0x0060_D56C),
            (0x0092_F408, 0x0092_F26C),
            (0x0035_06C4, 0x0035_05BC),
            (0x00A0_1FC8, 0x00A0_1D64),
            (0x0048_A7E4, 0x0048_A6DC),
            (0x00CA_2730, 0x00CA_2730),
            (0x00CE_C2B8, 0x00CE_C198),
            (0x00D2_0080, 0x00D1_FF60),
        ] {
            assert_eq!(Build::Jpn.game(usa), jpn, "{usa:#010x}");
            assert_eq!(Build::Jpn.usa(jpn), usa, "{jpn:#010x}");
        }
        assert_eq!(Build::Jpn.game(0x00A3_5AF4 + 4), Build::Jpn.game(0x00A3_5AF4) + 4);
    }

    // every static of data and bss a hook names (jpn-hooks.md, Data and
    // bss): the ones the Japanese build moves are 0x68 lower in it, so one
    // used as it is would read another static there
    #[test]
    fn the_statics_the_hooks_name_are_the_running_builds() {
        for (usa, jpn) in [
            (0x00D6_3620, 0x00D6_35B8),
            (0x00D6_36B4, 0x00D6_364C),
            (0x00D6_36C4, 0x00D6_365C),
            (0x00D6_3824, 0x00D6_37BC),
            (0x00D6_6E20, 0x00D6_6DB8),
            (0x00D7_0E54, 0x00D7_0DEC),
            (0x00D7_0ED8, 0x00D7_0E70),
            (0x00D7_1458, 0x00D7_13F0),
            (0x00D7_1744, 0x00D7_16DC),
            (0x00D7_681B, 0x00D7_67B3),
            (0x00D7_681C, 0x00D7_67B4),
            (0x00D7_681D, 0x00D7_67B5),
            (0x00DB_C4F8, 0x00DB_C490),
            (0x00E6_F98C, 0x00E6_F98C),
            (0x00F2_E918, 0x00F2_E918),
        ] {
            assert_eq!(Build::Jpn.game(usa), jpn, "{usa:#010x}");
            assert_eq!(Build::Jpn.usa(jpn), usa, "{jpn:#010x}");
            assert_eq!(Build::Eur.game(usa), usa, "{usa:#010x}");
            assert_eq!(Build::Eur.usa(usa), usa, "{usa:#010x}");
        }
        // where the shift starts and ends, and the table laid out apart
        assert_eq!(Build::Jpn.game(0x00D4_9A44), 0x00D4_9A44);
        assert_eq!(Build::Jpn.game(0x00D4_9DE4), 0x00D4_9D7C);
        assert_eq!(Build::Jpn.game(0x00DC_4FFC), 0x00DC_4F94);
        assert_eq!(Build::Jpn.game(0x00DC_5000), 0x00DC_5000);
        assert_eq!(Build::Jpn.game(0x00D4_9B00), NOWHERE);
    }

    #[test]
    fn the_heap_is_left_alone_and_the_unmapped_goes_nowhere() {
        assert_eq!(Build::Eur.usa(0x1400_0000), 0x1400_0000);
        assert_eq!(Build::Eur.game(0x0800_1234), 0x0800_1234);
        assert_eq!(Build::Eur.game(0x0010_0000), NOWHERE);
        assert_eq!(Build::Jpn.usa(0x1400_0000), 0x1400_0000);
        assert_eq!(Build::of(JPN_PROGRAM_ID), Some(Build::Jpn));
    }

    // a stop the running build has no address for leaves the recompiled code
    // without the function it is in, and the frontend then interprets all
    // of it: every place, Scripted Menu update and Screen vtable must have
    // one in each build, and come back from it
    #[test]
    fn every_place_and_screen_is_in_each_build() {
        use super::super::screen_transform::{SCREENS, SCRIPTED_UPDATES};
        let addresses = super::super::PLACES.iter().chain(&SCRIPTED_UPDATES).copied().chain(SCREENS.iter().filter_map(|spec| spec.vtable()));
        for build in [Build::Eur, Build::Jpn] {
            let missing: Vec<String> = addresses
                .clone()
                .filter(|&address| build.game(address) == NOWHERE || build.usa(build.game(address)) != address)
                .map(|address| format!("{address:#010X} -> {:#010X}", build.game(address)))
                .collect();
            assert!(missing.is_empty(), "{build:?} lacks {missing:?}");
        }
    }

    #[test]
    fn the_ranges_are_sorted_and_apart() {
        for ranges in [eur::USA_TO_EUR, eur::EUR_TO_USA, jpn::USA_TO_JPN, jpn::JPN_TO_USA] {
            for pair in ranges.windows(2) {
                assert!(pair[0].0 < pair[0].1 && pair[0].1 <= pair[1].0, "{:x?}", pair);
            }
        }
    }
}
