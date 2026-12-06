//! Single View: with Stereo 3D off the game builds only the left Eye
//! (docs/adr/0020-stereo-3d-draws-the-right-eye-only-when-on.md). Kid
//! Icarus draws every top-screen pass twice, the left eye then the right,
//! switching the bound target with EYE_SWITCH. Each Right Eye Pass below is
//! skipped where it switches to the right eye: the stop is on the switch's
//! entry, so every caller stays recompiled, and a switch to the right eye
//! from a known return address goes on where that pass switches back
//! (kiu/analysis/STEREO_CENSUS.md has each span).

use super::region;
use crate::System;

/// 0x00916588(context, target), which binds the target the context's
/// commands go to next: 0 the left eye, 1 the bottom screen, 2 the right
/// eye. the context keeps it at +0x210, and its callers write that after.
pub(super) const EYE_SWITCH: u32 = 0x00916588;

// the top pass's start also clears the right eye. that clear stays: the
// bottom screen draws into the same VRAM, and on the hardware renderer the
// Fiend's Cauldron ran 2 to 3 times slower without it (STEREO_CENSUS.md).

/// the right eye's target.
const RIGHT: u32 = 2;

/// a Right Eye Pass: where its switch to the right eye returns, and where
/// the pass goes on once it has switched back.
pub(super) struct RightEyePass {
    pub switched: u32,
    pub resume: u32,
    /// a loop over the targets {0, 2}, its counter in r4: the right eye is
    /// its last turn, and the loop's end gets r4 and r5 as the loop leaves
    /// them.
    pub last_turn: Option<LastTurn>,
}

/// r4 at the right eye's turn, then r4 and r5 as the loop leaves them.
#[derive(Clone, Copy)]
pub(super) struct LastTurn {
    pub turn: u32,
    pub r4: u32,
    pub r5: Option<u32>,
}

/// every Right Eye Pass the hooks skip, by the switch's return address
/// (USA). r0 to r3 and ip are dead after the switch's call; each span keeps
/// r4 to r11 and the stack as the right eye's draw would leave them, or
/// they are written before they are read.
pub(super) const RIGHT_EYE_PASSES: [RightEyePass; 8] = [
    // 0x0099F46C: the battle scene's 3D, once per eye: camera +0x74, the
    // scene, a flush. on to the switch back to the left (r6 is dead).
    RightEyePass { switched: 0x0099F4C4, resume: 0x0099F4F0, last_turn: None },
    // 0x0060D39C: the top HUD's 2D batch. the right eye begins its 2D
    // (0x0092F9A0) and draws it; on to the batch's end, which ends both.
    RightEyePass { switched: 0x0060D748, resume: 0x0060D774, last_turn: None },
    // 0x007255AC: the top's 2D batch, as the HUD's.
    RightEyePass { switched: 0x00725868, resume: 0x00725894, last_turn: None },
    // 0x00A35684: the top text loop's right eye: its lights, its camera
    // (HINT_CAMERA[0]) and its text. on to the switch back, r5 reloaded.
    RightEyePass { switched: 0x00A35A68, resume: 0x00A35B04, last_turn: None },
    // 0x006F21B4: the battle's raw commands, in one slot of 17: the right
    // half writes and flushes its own. on past the switch back; r8 is
    // written before it is read, sb in the next slot.
    RightEyePass { switched: 0x006F2BB4, resume: 0x006F2E1C, last_turn: None },
    // 0x0098E1B0: the first loop over the targets {0, 2}, each bound and
    // given commands. the right eye is the second turn; r5 is 0x100 when
    // a turn ends.
    RightEyePass { switched: 0x0098E9A8, resume: 0x0098EA58, last_turn: Some(LastTurn { turn: 1, r4: 2, r5: Some(0x100) }) },
    // 0x0098E1B0's second loop, which ends the function.
    RightEyePass { switched: 0x0098FC00, resume: 0x0098FCBC, last_turn: Some(LastTurn { turn: 1, r4: 2, r5: None }) },
    // 0x007EE378: the dialogue's 12 raw vertex buffer slots for the right
    // eye, then back to the left. on to the function's end.
    RightEyePass { switched: 0x007EE610, resume: 0x007EE7A4, last_turn: None },
];

/// whether the game builds only the left eye: the hooks are on and either
/// the 3D is off (the slider down, depth 0 included) or a Screen the port
/// places on the top screen is shown. Those replay into the left eye only,
/// so they stay flat in Stereo 3D for now (ADR 0020): the presenter shows
/// the left eye's picture to both eyes. Stereo 3D draws both otherwise.
pub fn active(system: &System) -> bool {
    let Some(aim_mouse) = &system.aim_mouse else { return false };
    system.config.slider_3d <= 0.0 || aim_mouse.placed_screen_shown(system.frames)
}

/// at EYE_SWITCH's entry: a switch to the right eye from a Right Eye Pass
/// goes on where the pass switches back. any other is logged once per
/// caller, and the GPU still drops its draws (RIGHT_EYE).
pub(super) fn switch(system: &mut System) {
    if system.cpu.regs[1] != RIGHT || !active(system) {
        return;
    }
    let lr = system.cpu.regs[14];
    let caller = region::usa(system, lr);
    let pass = RIGHT_EYE_PASSES.iter().find(|pass| pass.switched == caller);
    let Some(pass) = pass.filter(|pass| pass.last_turn.is_none_or(|last| system.cpu.regs[4] == last.turn)) else {
        if let Some(aim_mouse) = &mut system.aim_mouse {
            if !aim_mouse.right_eye_callers.contains(&caller) {
                aim_mouse.right_eye_callers.push(caller);
                log::info!(target: "stereo", "Single View: the right eye is still switched to from lr {caller:#010X}");
            }
        }
        return;
    };
    if let Some(last) = pass.last_turn {
        system.cpu.regs[4] = last.r4;
        if let Some(r5) = last.r5 {
            system.cpu.regs[5] = r5;
        }
    }
    system.cpu.regs[15] = region::game(system, pass.resume);
}

#[cfg(test)]
mod tests {
    use super::super::{apply, AimMouse, PLACES};
    use super::*;

    fn at_switch(lr: u32, target: u32) -> System {
        let mut system = System::new(crate::Config::default());
        system.aim_mouse = Some(AimMouse::default());
        system.cpu.regs[0] = 0x1400_0000;
        system.cpu.regs[1] = target;
        system.cpu.regs[14] = lr;
        system.cpu.regs[15] = EYE_SWITCH;
        system
    }

    #[test]
    fn the_switch_is_a_stop() {
        assert!(PLACES.contains(&EYE_SWITCH));
    }

    #[test]
    fn the_battle_scene_builds_only_the_left_eye() {
        let mut system = at_switch(0x0099F4C4, RIGHT);
        apply(&mut system, EYE_SWITCH);
        assert_eq!(system.cpu.regs[15], 0x0099F4F0, "the right eye's camera, scene and flush are skipped");
    }

    #[test]
    fn the_top_2d_batches_end_for_the_left_eye() {
        for (lr, end) in [(0x0060D748, 0x0060D774), (0x00725868, 0x00725894)] {
            let mut system = at_switch(lr, RIGHT);
            apply(&mut system, EYE_SWITCH);
            assert_eq!(system.cpu.regs[15], end, "on to the batch's end");
        }
    }

    #[test]
    fn the_text_loop_draws_the_left_eye_and_goes_on() {
        let mut system = at_switch(0x00A35A68, RIGHT);
        apply(&mut system, EYE_SWITCH);
        assert_eq!(system.cpu.regs[15], 0x00A35B04);
    }

    #[test]
    fn the_battle_commands_skip_the_right_half_of_a_slot() {
        let mut system = at_switch(0x006F2BB4, RIGHT);
        apply(&mut system, EYE_SWITCH);
        assert_eq!(system.cpu.regs[15], 0x006F2E1C);
    }

    #[test]
    fn the_target_loops_end_after_the_left_eye() {
        let mut system = at_switch(0x0098E9A8, RIGHT);
        system.cpu.regs[4] = 1;
        system.cpu.regs[5] = RIGHT;
        apply(&mut system, EYE_SWITCH);
        assert_eq!((system.cpu.regs[15], system.cpu.regs[4], system.cpu.regs[5]), (0x0098EA58, 2, 0x100), "the loop leaves as after its last turn");

        let mut system = at_switch(0x0098FC00, RIGHT);
        system.cpu.regs[4] = 1;
        apply(&mut system, EYE_SWITCH);
        assert_eq!((system.cpu.regs[15], system.cpu.regs[4]), (0x0098FCBC, 2));

        // a right eye first in the list would be the left's turn too: left alone
        let mut system = at_switch(0x0098E9A8, RIGHT);
        system.cpu.regs[4] = 0;
        apply(&mut system, EYE_SWITCH);
        assert_eq!(system.cpu.regs[15], EYE_SWITCH);
    }

    #[test]
    fn the_dialogue_skips_its_right_eye_slots() {
        let mut system = at_switch(0x007EE610, RIGHT);
        apply(&mut system, EYE_SWITCH);
        assert_eq!(system.cpu.regs[15], 0x007EE7A4);
    }

    #[test]
    fn the_left_eye_the_bottom_and_unknown_callers_switch() {
        for (lr, target) in [(0x0099F50C, 0), (0x00916854, 1), (0x0099F4C4, 0), (0x0800_0000, RIGHT)] {
            let mut system = at_switch(lr, target);
            apply(&mut system, EYE_SWITCH);
            assert_eq!(system.cpu.regs[15], EYE_SWITCH, "lr {lr:08X} target {target}");
        }
        let mut system = at_switch(0x0800_0000, RIGHT);
        apply(&mut system, EYE_SWITCH);
        apply(&mut system, EYE_SWITCH);
        assert_eq!(system.aim_mouse.as_ref().unwrap().right_eye_callers, [0x0800_0000], "logged once");
    }

    #[test]
    fn stereo_3d_builds_both_eyes() {
        let mut system = at_switch(0x0099F4C4, RIGHT);
        system.config.slider_3d = 0.5;
        apply(&mut system, EYE_SWITCH);
        assert_eq!(system.cpu.regs[15], EYE_SWITCH);
        system.config.slider_3d = 0.0;
        apply(&mut system, EYE_SWITCH);
        assert_eq!(system.cpu.regs[15], 0x0099F4F0, "the setting switches at runtime");
    }

    /// Screens the port places on the top screen replay into the left eye
    /// only, so they stay flat in Stereo 3D: Single View stays on while one
    /// is shown, and the right eye is drawn again a few frames after.
    #[test]
    fn placed_screens_stay_flat_in_stereo_3d() {
        let mut system = at_switch(0x0099F4C4, RIGHT);
        system.config.slider_3d = 0.5;
        system.frames = 100;
        let aim_mouse = system.aim_mouse.as_mut().unwrap();
        aim_mouse.pause_on_top = true;
        aim_mouse.transform.mark_drawn(100, 0);
        assert!(active(&system), "the pause menu is shown");
        apply(&mut system, EYE_SWITCH);
        assert_eq!(system.cpu.regs[15], 0x0099F4F0);
        system.frames = 110;
        system.cpu.regs[15] = EYE_SWITCH;
        apply(&mut system, EYE_SWITCH);
        assert_eq!(system.cpu.regs[15], EYE_SWITCH, "back in the battle, both eyes");
    }

    #[test]
    fn every_pass_is_in_each_build() {
        use super::super::region::Build;
        let addresses = RIGHT_EYE_PASSES.iter().flat_map(|pass| [pass.switched, pass.resume]).chain([EYE_SWITCH]);
        for build in [Build::Eur, Build::Jpn] {
            for address in addresses.clone() {
                let game = build.game(address);
                assert_eq!(build.usa(game), address, "{build:?} {address:#010X} -> {game:#010X}");
            }
        }
    }
}
