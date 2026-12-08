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

    // the Pause List's added Rows (pause_settings.rs): its stops, where it
    // jumps to and the font call it makes, mapped by region_map.py at 16 or
    // 17 of 17 (eur-hooks.md and jpn-hooks.md)
    #[test]
    fn the_pause_rows_addresses_are_in_each_build() {
        for (usa, eur, jpn) in [
            (0x0051_38EC, 0x0051_39BC, 0x0051_37E4),
            (0x0051_3940, 0x0051_3A10, 0x0051_3838),
            (0x0051_3988, 0x0051_3A58, 0x0051_3880),
            (0x0051_3A78, 0x0051_3B48, 0x0051_3970),
            (0x00A0_1B40, 0x00A0_1DC4, 0x00A0_18DC),
            (0x00A0_1EF4, 0x00A0_2178, 0x00A0_1C90),
            (0x00A0_2364, 0x00A0_25E8, 0x00A0_2100),
            (0x00A0_2390, 0x00A0_2614, 0x00A0_212C),
            (0x00A0_2A80, 0x00A0_2D04, 0x00A0_281C),
            (0x00A0_236C, 0x00A0_25F0, 0x00A0_2108),
            (0x00A0_3078, 0x00A0_32FC, 0x00A0_2E14),
            (0x00A0_31A0, 0x00A0_3424, 0x00A0_2F3C),
            (0x00A0_31A4, 0x00A0_3428, 0x00A0_2F40),
            (0x00A0_3DEC, 0x00A0_4070, 0x00A0_3B8C),
            (0x00A0_5798, 0x00A0_5A1C, 0x00A0_5528),
            (0x00A0_621C, 0x00A0_64A0, 0x00A0_5FAC),
            (0x00A0_6378, 0x00A0_65FC, 0x00A0_6108),
            (0x00A0_6384, 0x00A0_6608, 0x00A0_6114),
            (0x00B5_2608, 0x00B5_2888, 0x00B5_265C),
        ] {
            assert_eq!(Build::Eur.game(usa), eur, "{usa:#010x}");
            assert_eq!(Build::Eur.usa(eur), usa, "{eur:#010x}");
            assert_eq!(Build::Jpn.game(usa), jpn, "{usa:#010x}");
            assert_eq!(Build::Jpn.usa(jpn), usa, "{jpn:#010x}");
        }
    }

    // a generated Row's stops, where it returns to, the calls it makes and
    // the node names it passes (eur-hooks.md and jpn-hooks.md,
    // generated_rows.rs): the stops alone would leave a copied Row calling
    // the USA code's functions or naming its strings in another build
    #[test]
    fn a_generated_rows_addresses_are_in_each_build() {
        for (usa, eur, jpn) in [
            (0x0024_28F8, 0x0024_28FC, 0x0024_2848),
            (0x002E_1460, 0x002E_14F8, 0x002E_1364),
            (0x002E_1490, 0x002E_1528, 0x002E_1394),
            (0x002E_16C4, 0x002E_175C, 0x002E_15C8),
            (0x002E_16D4, 0x002E_176C, 0x002E_15D8),
            (0x002E_1958, 0x002E_19F0, 0x002E_185C),
            (0x002E_1984, 0x002E_1A1C, 0x002E_1888),
            (0x0030_296C, 0x0030_2A04, 0x0030_2870),
            (0x0031_8748, 0x0031_87E0, 0x0031_864C),
            (0x0031_8774, 0x0031_880C, 0x0031_8678),
            (0x0031_8C74, 0x0031_8D0C, 0x0031_8B78),
            (0x0031_8DD0, 0x0031_8E68, 0x0031_8CD4),
            (0x0031_9068, 0x0031_9100, 0x0031_8F6C),
            (0x0031_907C, 0x0031_9114, 0x0031_8F80),
            (0x0031_9084, 0x0031_911C, 0x0031_8F88),
            (0x0031_9090, 0x0031_9128, 0x0031_8F94),
            (0x0031_9098, 0x0031_9130, 0x0031_8F9C),
        ] {
            assert_eq!(Build::Eur.game(usa), eur, "{usa:#010x}");
            assert_eq!(Build::Eur.usa(eur), usa, "{eur:#010x}");
            assert_eq!(Build::Jpn.game(usa), jpn, "{usa:#010x}");
            assert_eq!(Build::Jpn.usa(jpn), usa, "{jpn:#010x}");
        }
    }

    // the battle HUD's display gates (hud_display.rs): its stops and the
    // two places a hidden battery or autosave indicator goes on at
    #[test]
    fn the_hud_display_gates_are_in_each_build() {
        for (usa, eur, jpn) in [
            (0x009F_438C, 0x009F_4610, 0x009F_40F4),
            (0x009F_60F8, 0x009F_637C, 0x009F_5E60),
            (0x009F_0038, 0x009F_02BC, 0x009E_F8D4),
            (0x009E_9B94, 0x009E_9D2C, 0x009E_99A4),
            (0x009F_2328, 0x009F_25AC, 0x009F_2108),
            (0x0072_4DD8, 0x0072_4F70, 0x0072_4C44),
            (0x0072_4E8C, 0x0072_5024, 0x0072_4CF8),
            (0x0072_4BE4, 0x0072_4D7C, 0x0072_4A50),
            (0x0072_4C5C, 0x0072_4DF4, 0x0072_4AC8),
            // the port's bottom screen gates: portraits, orb, Powers
            (0x009E_2BB4, 0x009E_2D4C, 0x009E_2A18),
            (0x00A1_3304, 0x00A1_3588, 0x00A1_3084),
            (0x00A1_00B0, 0x00A1_0334, 0x00A0_FE1C),
            // the hearts box, and the strip's epilogue it skips to
            (0x00A1_92E4, 0x00A1_9568, 0x00A1_93D0),
            (0x00A1_994C, 0x00A1_9BD0, 0x00A1_9A38),
        ] {
            assert_eq!(Build::Eur.game(usa), eur, "{usa:#010x}");
            assert_eq!(Build::Eur.usa(eur), usa, "{eur:#010x}");
            assert_eq!(Build::Jpn.game(usa), jpn, "{usa:#010x}");
            assert_eq!(Build::Jpn.usa(jpn), usa, "{jpn:#010x}");
        }
    }

    /// Darkshade's menu memory repair, ported (`menu_memory`): the startup's
    /// sizes, the reset descriptor, the allocator, the block size table,
    /// the resource manager and the menu policies' vtable
    #[test]
    fn the_menu_memory_places_are_in_each_build() {
        for (usa, eur, jpn) in [
            (0x0010_54A8, 0x0010_54C4, 0x0010_5484),
            (0x0010_54B8, 0x0010_54D4, 0x0010_5494),
            (0x0010_54BC, 0x0010_54D8, 0x0010_5498),
            (0x0010_93E8, 0x0010_9404, 0x0010_93C4),
            (0x0010_93EC, 0x0010_9408, 0x0010_93C8),
            (0x00A4_38E0, 0x00A4_3B60, 0x00A4_39C8),
            (0x00A4_38E4, 0x00A4_3B64, 0x00A4_39CC),
            (0x0091_4A74, 0x0091_4C0C, 0x0091_48EC),
            (0x0091_4A78, 0x0091_4C10, 0x0091_48F0),
            (0x0012_C6DC, 0x0012_C6F8, 0x0012_C6B8),
            (0x0012_C6E0, 0x0012_C6FC, 0x0012_C6BC),
            (0x0010_558C, 0x0010_55A8, 0x0010_5568),
            (0x0010_A474, 0x0010_A490, 0x0010_A450),
            (0x0010_A478, 0x0010_A494, 0x0010_A454),
            (0x0047_4774, 0x0047_480C, 0x0047_466C),
            (0x00D4_86E8, 0x00D4_86E8, 0x00D4_86E8),
            (0x00EF_D508, 0x00EF_D508, 0x00EF_D508),
            (0x00D1_63A8, 0x00D1_6448, 0x00D1_6288),
        ] {
            assert_eq!(Build::Eur.game(usa), eur, "{usa:#010x}");
            assert_eq!(Build::Eur.usa(eur), usa, "{eur:#010x}");
            assert_eq!(Build::Jpn.game(usa), jpn, "{usa:#010x}");
            assert_eq!(Build::Jpn.usa(jpn), usa, "{jpn:#010x}");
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
