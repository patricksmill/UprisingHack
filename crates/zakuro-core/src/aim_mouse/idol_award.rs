//! Together post-match idol-award readiness guard (Darkshade v387).
//!
//! `MenuOnlineRsltte` (`0x002DBFA8`) used to publish the idol model pointer at
//! `controller + 0xD34` before validating the required actor parameter payload,
//! and could dereference null work/parameter pointers when data was not ready
//! yet. Animation attachment (`0x002D8DCC`) could also insert a missing owner
//! into the model's intrusive list.
//!
//! These hooks keep partial publication cleared and return not-ready so the
//! native results controller retries cleanly on a later frame.

use super::{read_word, region, System};

/// `ldr r0, [r4, #0x7DC]` — check the bound `UpGetDoll` body pointer first.
const AWARD_WORK: u32 = 0x002D_BFC4;
/// `ldr r6, [r0, #0x24]` right after `bl 0x002F2DE0` (`native_work387`).
const AWARD_CHECK: u32 = 0x002D_BFCC;
/// `str r6, [r4, #0xD34]` — deferred until parameter lookup succeeds.
const AWARD_PUBLISH: u32 = 0x002D_BFD8;
/// `add r6, r4, #0xC00` — `r0` is the resolved parameter payload, `r6` the model.
const AWARD_PARAMS: u32 = 0x002D_BFFC;
/// Epilogue of `0x002DBFA8` returning `r0` (0 = not ready, retry).
const AWARD_RETURN: u32 = 0x002D_C0B8;

/// Inside `0x002D8DCC`: `r2` is the owner (`*(r9 + 0xD34)`). Skip intrusive
/// list attachment when `r2 == 0`.
const ATTACH_GUARD: u32 = 0x002D_8EB4;
const ATTACH_EXIT: u32 = 0x002D_8EF8;

pub(super) const PLACES: [u32; 5] = [
    AWARD_WORK,
    AWARD_CHECK,
    AWARD_PUBLISH,
    AWARD_PARAMS,
    ATTACH_GUARD,
];

pub(super) const TARGETS: [u32; 2] = [AWARD_RETURN, ATTACH_EXIT];

fn retry(system: &mut System) {
    let r4 = system.cpu.regs[4];
    let zero = 0u32.to_le_bytes();
    system.memory.write_bytes(r4.wrapping_add(0xD34), &zero);
    system.memory.write_bytes(r4.wrapping_add(0xD38), &zero);
    system.cpu.regs[0] = 0;
    system.cpu.regs[15] = region::game(system, AWARD_RETURN);
}

pub(super) fn apply(system: &mut System, pc: u32) {
    match pc {
        AWARD_WORK => {
            let r4 = system.cpu.regs[4];
            if read_word(system, r4.wrapping_add(0x7DC)) == 0 {
                retry(system);
            }
        }
        AWARD_CHECK => {
            let work = system.cpu.regs[0];
            if work == 0 || read_word(system, work.wrapping_add(0x24)) == 0 {
                retry(system);
            }
        }
        AWARD_PUBLISH => {
            // Defer publishing `[r4 + 0xD34] = r6` until `AWARD_PARAMS` verifies `r0 != 0`.
            system.cpu.regs[15] = system.cpu.regs[15].wrapping_add(4);
        }
        AWARD_PARAMS => {
            if system.cpu.regs[0] == 0 {
                retry(system);
            } else {
                let r4 = system.cpu.regs[4];
                let model = system.cpu.regs[6];
                system.memory.write_bytes(r4.wrapping_add(0xD34), &model.to_le_bytes());
            }
        }
        ATTACH_GUARD => {
            if system.cpu.regs[2] == 0 {
                system.cpu.regs[15] = region::game(system, ATTACH_EXIT);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{MemoryState, Permission};

    fn setup() -> (System, u32, u32) {
        let mut system = System::new(crate::Config::default());
        let controller = 0x1400_0000u32;
        let work = 0x1400_1000u32;
        system.memory.map(controller, 0x2000_0000, 0x2000, Permission::RW, MemoryState::Private);
        system.cpu.regs[4] = controller;
        (system, controller, work)
    }

    #[test]
    fn missing_body_work_or_params_clears_cache_and_retries() {
        let (mut system, controller, work) = setup();
        // Pre-seed stale cache pointers
        system.memory.write_bytes(controller + 0xD34, &0x1111u32.to_le_bytes());
        system.memory.write_bytes(controller + 0xD38, &0x2222u32.to_le_bytes());

        // Missing body at [r4 + 0x7DC]
        system.cpu.regs[15] = AWARD_WORK;
        apply(&mut system, AWARD_WORK);
        assert_eq!(system.cpu.regs[15], AWARD_RETURN);
        assert_eq!(system.cpu.regs[0], 0);
        assert_eq!(read_word(&mut system, controller + 0xD34), 0);
        assert_eq!(read_word(&mut system, controller + 0xD38), 0);

        // Missing work or model at [work + 0x24]
        system.cpu.regs[0] = work;
        system.cpu.regs[15] = AWARD_CHECK;
        apply(&mut system, AWARD_CHECK);
        assert_eq!(system.cpu.regs[15], AWARD_RETURN);

        // Premature publish is skipped, then published once params are non-null
        system.cpu.regs[6] = 0x1400_1234;
        system.cpu.regs[15] = AWARD_PUBLISH;
        apply(&mut system, AWARD_PUBLISH);
        assert_eq!(system.cpu.regs[15], AWARD_PUBLISH + 4);
        assert_eq!(read_word(&mut system, controller + 0xD34), 0);

        system.cpu.regs[0] = 0;
        system.cpu.regs[15] = AWARD_PARAMS;
        apply(&mut system, AWARD_PARAMS);
        assert_eq!(system.cpu.regs[15], AWARD_RETURN);
        assert_eq!(read_word(&mut system, controller + 0xD34), 0);

        system.cpu.regs[0] = 0x1400_1800;
        system.cpu.regs[15] = AWARD_PARAMS;
        apply(&mut system, AWARD_PARAMS);
        assert_eq!(system.cpu.regs[15], AWARD_PARAMS);
        assert_eq!(read_word(&mut system, controller + 0xD34), 0x1400_1234);
    }

    #[test]
    fn missing_owner_skips_animation_attachment() {
        let (mut system, _, _) = setup();
        system.cpu.regs[2] = 0;
        system.cpu.regs[15] = ATTACH_GUARD;
        apply(&mut system, ATTACH_GUARD);
        assert_eq!(system.cpu.regs[15], ATTACH_EXIT);

        system.cpu.regs[2] = 0x1400_1234;
        system.cpu.regs[15] = ATTACH_GUARD;
        apply(&mut system, ATTACH_GUARD);
        assert_eq!(system.cpu.regs[15], ATTACH_GUARD);
    }
}
