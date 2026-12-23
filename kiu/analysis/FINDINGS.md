# Findings: Kid Icarus: Uprising (USA, CTR-P-AKDE, 0004000000030100)

Addresses are for this dump's `code.bin`, loaded at 0x00100000. Internal
title name "apollo". No CRO modules: all code is in the executable.

## Chapter 25 Continue at high refresh

Continue sets the checkpoint flag at `0x006E28CC` (manager + `0xAC4`) after
the initial script dispatch. The next dispatch reads it at `0x00756ED4`,
compares it with zero at `0x00756ED8`, then skips actions with bit 0 set in
the action table at `0x00756EFC`. In the Chapter 25 Game Over replay, rows
70 and 71 both have timestamp 38.0. Row 70 calls `0x00757CA4` through
`0x00756FC8` on the original cadence. At high refresh the flag suppresses
row 70 while row 71 runs, leaving the boss HUD over an empty sky.

The variable-step hooks keep the filter open for the initial two console
frames, accounting for each completed step once. They leave the stored
flag and script clock untouched. This also covers other checkpoints using
the same dispatcher. See `crates/zakuro-core/src/aim_mouse/variable_step.rs`.

Replay the state saved at frame 44123 with the boot example, setting
`ZAKURO_LOAD` to the state path, `ZAKURO_REFRESH_HZ` and `ZAKURO_HOST_HZ`
to 120, and `ZAKURO_INPUT=44155:A,44220:A,44310:A,44410:A,44500:A`.
At frame 45925 Hades should be visible during combat. At 144 Hz check
frame 46285. The host clock in the log is simulated.

## Layout

| Segment | Address | Size |
| --- | --- | --- |
| text | 0x00100000 | 0xB950F0 |
| rodata | 0x00C96000 | 0x9B990 |
| data | 0x00D32000 | 0x31C78 |
| bss | after data | 0x1D20B0 |

3dsrecomp: 49,236 functions, 93.6% of text is code, 2.2% unreached.
Ghidra's own analysis found 28,208; `ghidra/ImportFunctions.java` adds the
rest from `analysis/functions.txt` (exported by `tools/funclist`).

## Projection path (widescreen)

| Address | What | Confidence |
| --- | --- | --- |
| 0x003901C4 | Camera projection getter. Lazily builds the pivoted (screen-rotated) projection at `camera+0x6C` (16 floats), sets flags `0x44` at `camera+8`. With no lens object at `camera+4` it uses the default block at 0x00D4E248 {near 0.1, far 1000, fovy 60°, aspect 4/3}; otherwise calls the lens's virtual at vtable+8 to fill the matrix. | high |
| 0x00474BB8 | Trig routine (sin/cos/tan family, 2/π range reduction). Called as tan(fovy/2). | high |
| 0x008D108C | `Frustum(m, l, r, b, t, n, f)` in s0..s5: builds a 4×4 frustum, m[14] = -1. | high |
| 0x008D0C38 | Pivot a projection for the rotated LCD (modes 0–4). | high |
| 0x008D11B0 | Stereo camera: from a base projection and the 3D slider, builds left/right eye projections with Frustum + Pivot. Matches the SDK's ulcd StereoCamera. | high |
| 0x00916234 | Per-frame camera submit: copies view (3×4) and projection (4×4), un-pivots the projection and passes it to 0x008D11B0. | high |
| 0x00911288 | Calls 0x00916234 with the camera's view and `FUN_003901C4(cam)`. | high |

The pivoted projection has the horizontal (400 px) axis in row 1:
`m[1] = cot(fovy/2)`, `m[4] = -cot(fovy/2) / aspect`. Widening the view
means lowering |m[4]| (or raising aspect) before the stereo code runs.

The literal 400/240 (5 copies) is **not** the projection: the three
functions that read it are animation timers (t × 1/0.6 s).

Battle camera, from state 1: 0x00E14BEC, its lens at +4 0x00E14BB4
(perspective, vtable 0x00D20080): near 3.5 (+8), far 40000 (+0xC), fovy
0.785 (+0x10), aspect 1.6667 (+0x14). Two orthographic lenses (vtable
0x00D200B0) sit at 0x00E14BCC (top, -200..200 x -120..120) and 0x00E14DAC
(bottom, -160..160). Nothing writes the aspect during play; writing it and
clearing bit 2 of camera+8 rebuilds the projection with it, and the view
widens (culling and the aim ray with it). Callers of 0x003901C4 each
frame: 0x00360168 (aim ray, twice), 0x007C48EC (reticle), 0x00911698 and
0x00911304 (render submit). The ground turn from the reticle scales with
atan(tan(fovy/2) x aspect).

## Game camera fields

`FUN_0042F534(mgr, 0, 1)` returns the active game camera. Seen in
0x00756754 (visibility bounds): fovy at `+0x3C`, aspect at `+0x40`.
That function expands a box by tan(fovy/2) × dist × aspect, so it is
culling-related and needs widening along with the projection.

## Input services present

`hid:USER` (touch, buttons), `ir:USER` (Circle Pad Pro), `cam:u` (AR
cards). The last two are possible gaps in Zakuro.

## Darkshade's C-Stick & Gyro patch (USA v172), as a map

`patch/` holds it. It replaces code.bin outright and appends 0x1F2000 bytes
of new code at 0x00D64000+ (exheader enlarged). `scripts/diff_code.py`
diffs; `analysis/mod/` has the diffs and a disassembly of the widescreen
code (`w169_disasm.txt`). 16:9 vs 21:9 differ only in the scale constant
(0.9375 vs 0.714 = native 5:3 ÷ target aspect) at 0xF52168 / 0xF52410.

Widescreen hooks (on top of the base patch):

| Hook | Original | Mod code | What it does |
| --- | --- | --- | --- |
| 0x003901EC | `pop {r4,r5,pc}` at end of projection getter | 0xF52000 | If the returned matrix is a sane perspective (m[14] = -1, m[15] = 0, all finite), copy it to a 32-slot ring and scale row 1 (m[4..7], horizontal) by the constant; return the copy. Confirms 0x003901C4 is *the* projection hook. |
| 0x0092F408 | entry of 2D sprite-batch flush | 0xF52430 → 0xF52174 | Only for 14 whitelisted callers (table at 0xF52424; six stubs 0xF52468.. pass the call site): squeezes each quad's x (stride 0x60 per quad, 4 verts × 0x18) about the centre so HUD isn't stretched; edge-anchored elements handled separately (160.0 constant). |
| 0x006D15B4, 0x006D1764 | returns of 0x006D14F0 (reticle bounds) | 0xF52568 → 0xF524C8 | Re-centres reticle bounds on the wider screen using aim+0xE0/+0xE8. |
| 0x006D26C0 | `bl 0x00B12218` in 0x006D269C | 0xF526F8 → 0xF525BC | Corrects the turn amount from reticle x for the wider view. |

Base-patch hooks worth knowing (all in `analysis/mod/base_hooks.txt`):
0x006D2E30–0x006D2F3C wrap the aim update calls; 0x006D1E20/0x006D2050 in
0x006D1FF0; 0x006D27DC; 0x006D2B5C–0x006D2BE4 in 0x006D2ABC; 0x006CF460,
0x006CF7DC; 0x001DCE2C–0x00214834 and 0x0024C270–0x00257F50 (input and
control-settings code, to be read).

## Aim (player reticle) controller

Per-frame update `0x006D2D8C(aim)`:
1. vtable+0x2C(aim): likely the input read (touch/stick → reticle). **To identify.**
2. `0x006D14F0`: reticle free-movement box from aim+0xE4 (half width?),
   +0xEC (half height?) and the state at +0x81 (ground/air?).
3. `0x006D1FF0(aim, out, cam)`: auto-centre / lock-on modes 1–4 at aim+0x208.
4. `0x006D269C(aim, out, cam)`: applies camera turn.
5. `0x006D2ABC`, `0x006D2820`.

Reticle position: aim+0xA4 (x), aim+0xA8 (y). aim+0xD5 combines non-local
ownership with camera disable; it is not an ownership-only flag. At
`0x006D2E18`, r0 is zero for a local controller and r4 is the aim object.
`0x006D2E2C` then forces +0xD5 to one when camera+0x179 is zero. State 2's
Exo Tank takes that path, so checking +0xD5 discarded its mouse motion.
The mouse hooks now retain the ownership decision before the camera override.
State 2 replay verified horizontal/vertical mouse response and Circle Pad
movement; the regression covers local vehicle input and remote rejection.
Game camera (`aim+0x8C → +0x2C`): fovy at +0x2B8, aspect at +0x2BC.

Chapter 18, save slots 4–6: the girl, dog and Magnus reach the ownership
hook from `0x006D2E04` with r0 set to one, but native touch still drives
their camera through `0x006D2BE4` and `0x006D2BE8`. At the hook, r5 holds
the game camera. Its `+0x9C → +0x20` halfword identifies the camera's
target kind (girl `0x322`, dog `0x321`, Magnus `0x320`). The current
target's aim object is `camera+0xA0 → +0x28`, also returned by
`0x006D6D18(camera+0x98)`. The PC aim hook accepts these kinds when the
target's aim object is the one being updated. Slot 5 keeps the girl's old
aim object in memory while the dog is active. Replaying all three slots
with `kiutrace` and the recompiled game confirmed that mouse motion, Stick
Aim and Gyro Aim each change both camera axes compared with idle.

Vehicle actions share the battle power panel (`UI+0x140 → context+0xB64`).
Fresh State 2 touch/release at (30,220) writes command bit `0x4` at panel+8
from `0x00A12F88`; (85,220) writes `0x8` from `0x00A12FA0`. The battle
command consumer `0x00A30D00` routes them to `0x006E88C8` (ability) and
`0x006E7DF8` (exit). The native hit-test `0x00A171B4` requires panel input
enabled (first word bit `0x100000` clear) and vehicle-control animation
panel+0xF0 at least float bits `0x3F7EFEFF`. The binding request expires
after three frames and is consumed once, preserving other command bits.
State 2 smoke reached the native ability request store at `0x006E891C`
and showed the activated effect and completed dismount after 40 frames.
`kiutrace` commands `vehicle ability` / `vehicle exit` exercise this path.

Stick Aim and Gyro Aim (30 November, a Chapter 8 air state saved in format
1): `AimMouse::analog` adds a speed, reticle pixels a second, at
`AFTER_AIM_DELTA` without dividing by the step's time. At 5:3 a degree is
200 / tan(half width) × π/180 = 5.06 reticle pixels. kiutrace `stick 0.5 0
30` moved the reticle at +0xA4 by 99.8 px, `gyro 20 0 30` by 51.3 and
`gyro 0 20 30` down by 50.6, against an idle drift of about 4 px; `aim 2 0
30` moved it 60. So 30 System frames are 0.5 s of aim. The States in
`trace/` were saved by Zakuro 0.2.30 and no longer load.

Ground camera pitch (`trace/s8.state`, found 5 November by tracing writes and
disassembling with capstone): the game camera's matrix object is at
camera+0x278 with yaw at +0x34 and pitch at +0x38 (camera+0x2B0, radians,
negative up). `0x007462A4` (called once, from the camera update 0x00703B68)
turns the pitch and clamps it: s18 (down) and s19 (up) are loaded from a
parameter block (`[sl]+8`, `+0x14`), adjusted by the ground's slope, capped
at ±80° (0x00746650/54) and final at 0x0074651C, where r6 is the aim object.
Here they are 15° down and 12° up. With the reticle in its box, aim reach is
+26°/−20.8°; with it held in the middle, +16.2°/−10.9°, the box's 50 of 120
pixels being 9.8° of a 45° view. The port widens both limits by 10° while
the mouse aims on the ground (`PITCH_LIMITS`, `CAPTURED_PITCH_REACH`).
`0x0034C210` is clamp(s0, s1, s2); `0x0034C248` wraps an angle.

Ground camera distance (`trace/s8.state`, found 20 November by poking and
watching writes): the camera update `0x00703B68` stores its camera in
`*0x00D3A18C` (0x141FDE68 there). The matrix object at camera+0x278 holds the eye at
+0, the direction at +0xC, the target at +0x24, the distance at +0x30 (34 on
the ground), the yaw at +0x34, the pitch at +0x38, the fovy at +0x40 and the aspect at +0x44.
`0x006063E8(matrix, yaw, pitch)` places the eye at target − direction ×
distance. `0x007EF350` (called only at 0x00703FAC) works the distance out
again each frame from a base at camera+0x6AC times a zoom at camera+0x6D8
(1, eased back after a poke by 0x0090AECC), floored at 0.01, and stores it
at `0x007EF464` (`vstr s0, [r4, #0x30]`, r4 the matrix object). r10 there is still the
caller's aim object (vtable 0x00CF1B94, +0x81 = 1 on the ground). A poke
of +0x30 lasts one frame. The port scales s0 at that store
(`CAMERA_DISTANCE`, the PC Preference "Land Battle camera distance",
default 1.25): 42.5 held steady through 175 frames of running.
Against a wall the collision (`0x0060634C`, from 0x00772490) draws the eye
in and writes +0x30 again; then `0x007724B4` divides that by the distance
before the zoom (`[r6+0x28]`) and eases the zoom at r6+0x2C to the ratio, which
multiplies the next frame's distance. Divided by the game's own distance,
that ratio carried the port's scale, so the scale compounded every frame
against a wall (state 1 of 23 November at 1.6: 54, 83, 128 ... 6470 in 17
frames). The port divides by the scaled distance there
(`CAMERA_ZOOM_RATIO`): the same pan now draws in to 14 and eases back to 54.

Pit's ground movement (`trace/s8.state`, measured 19 November by stepping
the Circle Pad and reading Pit's position each frame): his position is the
vec3 at `0x141FBEA0` (x, y, z; many matrix copies nearby). The game's input
manager reads the stick through the SDK pad reader (`0x0012D150`: clamp 40
to 145, then -100..100 and floats ×0.01), so host lean is not the game's.
Speeds below are units a frame, host lean as Zakuro sends it (×150 raw):

| Stick | Settles at |
| --- | --- |
| 0.3 / 0.5 / 0.6 / 0.7 / 0.8 / 0.85 held from rest | 0.19 / 0.34 / 0.42 / 0.49 / 0.78 / 0.87, gaining 0.05 a frame |
| 1.0 reached in 6 frames or more | 1.00 (run) |
| 0.88 or more reached within 5 frames of rest | dash: 2.72, easing to a 1.60 sprint held at full lean |
| from a held 0.5 or 0.7 straight to 1.0 | 1.00 (run), no dash |

A movement key's instant full lean always dashes; diagonals lean per
axis, so 0.6/0.6 (length 0.85) behaves as 0.85. The Walk action
shortens the keys' vector to the Walk speed preference
(`Movement::walk_lean`, default 0.5, kept within 0.3..0.8 so Pit moves past
the dead zone and stays short of a dash).
`trace/` states are Zakuro 0.2.30 and do not load in 0.2.32; these runs
used a probe built against the 0.2.30 tree.

## Dash and Dodge (issue #39, 4 December 2026)

Found on PAT-PC with kiutrace on launcher states (8c32792): state 4 a Land
Battle (Pit's position at 0x14216514), state 1 the Chapter 8 Air Battle.

- **The flick decision is 0x0060F94C**, called through 0x0060FDA0 by the
  input manager 0x00A41898 for each pad every update. It keeps the last 15
  stick values and returns bit 0x800 when the lean passes 0.95 and, within
  the last 3 updates, the stick was at rest (under 0.25) or pointed more
  than 45 degrees away, so a quick reversal dashes too. It ages the history
  by a fixed 1/60 from its caller: it counts updates, not time. A second set
  of limits (0.925, 0.35, 2 updates) applies when 0x00B499D8 returns 0
  (unknown switch).
- 0x00A275BC copies the bit into the global pad at 0x00EFD4AC; 0x00A27674
  clears it when no stick direction is held; 0x00610468 writes it into Pit's
  input ring as byte +0x12.
- The ground states' update (e.g. 0x004BD65C) calls 0x004E928C, which reads
  +0x12, takes the direction (0x004EAF0C), sorts it into one of 6
  (0x004EB284) and calls the dash starter 0x004E6EE8(ctrl, &params, &dir,
  ...). That queues the dash state at actor+0x16C (0x0036BFF8); the state
  switches on the next update (0x00920898). Dash state: enter 0x004B7CC8,
  update 0x004B7748 and 0x004B7F4C, then the sprint.
- Forcing 0x800 for one update (patching 0x0060F9F8 to `mov r8,#0x800`)
  dashed while running at full lean (speed 1.18 to 3.8-4.3), while walking
  at 0.5 and from a 0.3 lean, in the lean's direction (sideways gives the
  side dash). With no lean nothing happens.
- The local caller at 0x00A41B40 identifies the virtual pad for Pit and
  passes the input ring format in r2. The hook uses the pad from this call
  only when r2 selects the land format. At 0x0060FEF0, immediately after the
  flick decision, it adds 0x800 to the return value and, when needed, writes
  the processed lean and direction bits. Positive processed y is backward.

Air (free-flight training state, Patrick's `%APPDATA%` slot 8): a flick
only changes Pit's speed gradually. 0x0060F94C still returns 0x800, but the
ring push takes r2 = byte +0x1EFD of 0x00EB7858 (1 on land, 0 in the air),
and with 0 the record writer stores held bit 0x1000000 at +0x12 instead.
Setting that byte to 1 in the air freezes Pit.

- **The air dodge is a quick reversal**, decided at 0x004E3AE4-0x004E3C34
  in the air message handler 0x004E376C (once per input record), with its
  own history: sectors split at 45 degrees, a stick under 0.8 counts as
  neutral, time in the current sector and the last angle. It fires when the
  sector changes, the old one was held under 0.2 s, the angle changed by
  more than 120 degrees, fire (L) isn't held and [r5+0x80] <= 0; the strb at
  0x004E3C20 sets flight state +0x28 to 1 or 2. Measured: left 3 to 14
  frames then right dodges, 15 or more doesn't; up/down works; 135 degrees
  works, 90 doesn't; a 0.7 stick doesn't count; holding fire blocks it.
- The flight state update 0x004E31B8 reads the request at 0x004E36AC
  (`ldrb r0,[r5,#0x28]`); if set it calls 0x004C34D4, then 0x0036BFF8 on
  the actor, which switches to the dodge state (enter 0x004E3E10, about 54
  updates). Pit moves about 4.5 a frame instead of at most 2.4 for about 11
  frames, in the normalised wanted velocity's direction (ctrl+0x48).
- Forcing 0x004E36AC to `mov r0,#2` or `#1` for one update dodged left at
  full left lean, right at 0.3 right, up at 0.3 up. With no lean the
  normalise divides 0 by 0 and Pit snaps to the screen edge. 1 or 2 only
  picks the parameter block (+0x88 or +0xA4); the direction is the stick's.
- Open (air): whether the dodge gives invincibility; what [r5+0x80] is (a
  cooldown?); how long before a second dodge, and why a reversal 60 updates
  after one set no request; what +0x88 and +0xA4 change; EUR/JPN addresses
  for 0x004E3C20.
- The flight hook checks the same controller field at +0x80 as the reversal
  handler. The controller is r5 in the handler and r4 at the request read.
  The hook reads the native fire byte and remembers the last nonzero lean
  after 0x004E3AE0. At 0x004E375C it restores the request byte and any
  temporarily substituted wanted velocity after the game has copied it.

The installed hook was traced from the on-foot Land Battle and free-flight
training saves at 60 and 144 Hz. At each rate, 100 independent presses per
case reached the native request once each while standing, walking and
running on land, and while moving or neutral in the air. The directional
traces include a simultaneous Movement press, both neutral fallbacks,
held fire and a positive air reversal block. In the land trace, seeding
the reserve at controller +0xCC near zero let both a natural flick and
Dodge exhaust it and enter the game's StTired state, requested at
0x005167F0. A further tap in that state produced no dash.

## Still to find

- the lens virtual that fills the projection (camera+4, vtable+8)
- where the game camera's aspect (+0x40) is set
- touch → reticle / camera handler
- HUD 2D projection

## Frame rate (60 FPS patch: `dist/60fps/code.ips`, `scripts/make_60fps_ips.py`)

- Vsync manager singleton (`FUN_003B6FE4`, global 0x00D63824): +0x50 frame
  rate (30), +0x54 swap interval (2), set once in 0x0048A794. Present/wait in
  0x0091038C: waits until interval + leftover vblanks passed; leftover
  (+0xA8) kept as parity `& 1` at 0x0091041C, which at interval 1 forces a
  2-1-1 pattern (40 FPS). +0xB0 = vblanks the last present covered.
- Update pacing 0x00828E34: updates = leftover + vblanks >> 1
  (0x00828E8C); 0x00828D68 sets the frame-count singleton's (0x00E174E4)
  base frames +0x20 to the literal 2.0 at 0x00828E30 each update.
- `ActorTaskUpdate` (0x00A3DB84) turns frames into the frame info object
  (+0xC dt = frames/60, +0x18 frames) that every actor tick receives.
- Patched: 60/60 frames drawn on the old-3DS cycle budget (no overclock
  needed); strafing and firing for 1.5 s matches the unpatched game frame
  for frame.

### Script fades and the 60 FPS patch (26 November)

Chapter 7's Seafloor Palace elevator (user's slot 1: walk forward onto it)
went black for good at the top under the patch, the HUD still drawn. Not
the renderer: the game draws its full-screen fade (blend 0x10610000, TEV
constant 0) over a scene that carries on behind it.

- Gimmicks run scripts of anime commands through a runner
  (`0x0048CB3C`: +0x28 time, +0x2C frames a step, +0x30 command list,
  +0x34 current command; +0xC its works map, a tree `0x004C5E44` searches
  by type key). Commands link at +8 to the next command's node, whose first
  word is the command. `WaitFrame` (vtable 0x00D0C9D0, frames +0x10) keeps
  what is left in its work (key 0x00D66E20, +0x24, NaN once done). The
  screen fade (vtable 0x00D0C8E0, run `0x00AEAD80`): +0x10 kind (0 white, 1
  black, 2-4 colour fades elsewhere), +0x11 slot, +0x12 screen, +0x14
  frames, +0x18 fade in. It goes through `0x00538B34` → `0x00461060` →
  `0x004641E0`: singleton at [0x00D63620], fader [+0xB8 + 4·screen], slot
  fader + 0x48·slot + 4: +0x1C colour, +0x4C change a frame (1/frames, less
  than 0 to fade in), +0x3C target (1.0, or [0x00464210] 0.0 to fade in).
  The fader (vtable 0x00D20244) steps +0x30 to the target at `0x0098D304`.
- The elevator floor `GIMID_YAK_G07_YUKA_TOKU_00` (vtable 0x00CA046C)
  runs: wait 80, fade out black 30, wait 30, an effect (vtable 0x00D0B864,
  run `0x00AE0090`), wait 4, fade in 30. At the top the stage's area change
  (`0x006E3D38`) deletes the floor; the task list (`0x0098DB74`) destroys it
  the next update (`0x0099EA58` → `0x009259FC` → `0x00475D48` →
  `0x0048C578`), its scripts too. Unpatched, the fade-in lands in the same
  two-frame update as the arrival; patched, the floor goes with 2 frames of
  its last wait left (script time 113 of 114).
- The port's hook at `0x0048C578` (`crates/zakuro-core/src/aim_mouse/script_fades.rs`)
  applies a fade-in that one unpatched update (2 frames) would still have
  reached, only while the step literal at 0x00828E30 is below 2.0. Slot 1
  then fades back in at the top as the unpatched game does. A state saved
  after the floor was deleted has no script left to finish.
- High Refresh Mode (3 December): the variable step tears the floor down
  sooner still, with the wait's 4 frames at 1.0 left at 60 Hz, 2.5 at
  120, 2.75 at 144 and 3.25 at 240 (kiutrace, `refresh`/`variable 1`),
  so the 2-frame bound missed it and the screen stayed black again. The
  bound is now two unpatched updates, 4 frames.

### Sound and the update rate (30 November)

The sound library does not step per game update. It runs on its own thread,
clocked by the DSP's audio frames (one every 4.9 ms, about 3.4 a refresh).

- Sound thread: thread11, stack around 0x149EA3xx, loop `0x001E80C4`. Each
  pass waits for the DSP (`nn::snd` WaitForDspSync, waiting at `0x00259480`),
  runs the app's frame callback, then sends parameters to the DSP (`0x0021F620`
  → `0x002590A8`, which also writes the DSP frame counter at `0x0025918C`).
- Frame callback `0x00166728` (object +0x1C8 and +0x1D4: lists of registered
  players, vtable +8 before and +0xC after the voice update) updates the
  `nn::snd` voices (`0x00189594`, `0x001893D4`, `0x001894A0` →
  `0x001B3F54`/`0x001B3FBC`/`0x001B4280`). In the Chapter 6 dialogue state it
  ran two stream players, vtable entries `0x00906D74` (block loading through
  `0x00B42D98`) and `0x009077F4`. The library's file magics (CSAR, CSTM, CWAV,
  CSEQ, CWAR, CBNK, CWSD, CGRP) sit in literal pools around 0x00903600–0x00905500.
- The main loop `0x00B6CCB0` runs each update through `0x009100A8(system, 1
  or 2)`, which calls a list of update callbacks. In that state they were
  `0x00BA9A50` (15 task lists), `0x00BA9C80`, `0x00BA9CB8` and `0x00BA9AF8` (7
  lists). Each task's update opens a profiler scope `0x00916FAC(buf, name)`. One
  update's scopes are InputTaskUpdate, SequenceTaskUpdate, ActorTaskUpdate,
  ActorTaskEvCalc, UpdateWorld, ActorTaskPostUpdate, StageTaskPostUpdate,
  CameraTaskUpdate, EffectTaskUpdate, psl::effect::Manager and the render
  passes. None of them is a sound update.
- In 4 refreshes the main thread never wrote the voice objects (0x149F2960,
  0x149F29C0, 0x149F2B40) or the stream players (0x14A52F78, 0x14A57898). The
  game starts sounds and sets their parameters; the sound thread plays them on
  DSP time.
- Acceptance (kiutrace `audio`, the user's slot 1 of 28 November, Chapter 6
  dialogue in flight): 600 refreshes with the 60 FPS patch, then the same with
  its words undone and the vsync manager (`0x00F2E918`) set to rate 30,
  interval 2. `ActorTaskUpdate` then ran every other refresh. Both WAVs hold
  328,160 samples and are bit-identical for the first 82,975 (2.54 s). After
  that the envelopes match at 0 ms lag in every 10 ms window, correlation
  0.92–1.00 a second. The differences are sound effects that gameplay
  triggered differently at the other step.

The 3 November spike's "sound advances once per update" was a reading of its
WAV diverging from sample 483, not a measured step. That early divergence fits
the changed refresh length moving when sounds started, and the dialogue desync
seen on Windows fits frame drops: the game fell behind real time and the
DSP-clocked voice did not. Neither has been re-run to confirm.

### Variable step hooks (30 November)

High Refresh Mode by a variable step (`crates/zakuro-core/src/aim_mouse/variable_step.rs`, research prototype; see
docs/research/uncapped-frame-rate.md "Variable step prototype").

- `0x00828E90`, `cmp r6,#1` in the update pacing `0x00828E34`: r6 holds the updates to run (leftover + vblanks
  under the 60 FPS patch). The hook sets it to 1.
- `0x00828E14`, `vstr s0,[r0,#0x20]` in the update `0x00828D68`: s0 is the step literal from `0x00828E30`, going into
  the frame-count singleton (`0x00E174E4` in the 28 November states; `[8]` at `0x00E17504`). The hook writes the
  guest time between vblanks in console frames.
- `0x0082905C`, `bl 0x00A31530` at the end of the update pacing: s0 is the seconds since the last present, the
  vblanks it covered (vsync manager +0xB0, plus the carry at pacing +0xC) times 1/60 (literal `0x008290AC`). Battle
  subtitles run on it. `0x00A31530` reaches `0x007472BC(0x00EE3174, s0)`, which subtracts s0 from the narration
  line timer at +0x34 and clears the line (`0x009E9B70`, the message at UI context +0x3124) once the timer reaches 0.
  With a vblank per host refresh this ran at the host's rate: the subtitles ran 2.4× fast at 144 Hz. The hook writes
  the guest time since the last present / 60.
- Acceptance (subtitles, the user's slot 1 of 1 December: Chapter 8, "You've arrived at the Galactic Sea!", UI
  context 0x14151E60): `variable 1`, `watch 0x14154F84 0x60`, `trace 400` clears the line (+4 = 0) after 131 refreshes
  (2.19 s). With `refresh 144` it clears after 312 (2.17 s); without the hook it clears after 131 (0.91 s).
- Other update counters: an equal-time diff at 59.83, 90 and 144 Hz (dumps of 0x00D00000 and 0x14000000) shows
  `0x00DBC64C` (a global update count) and one integer a battle actor (around 0x141E8000–0x14247xxx) going up by one
  per update. They need checking for whether anything times by them.
- The 60 FPS patch's words are written by the variable step itself (`write_sixty_fps`) when the game holds the
  originals, and the functions they are in (`0x0048A794`, `0x0091038C`, `0x00828E34`, `0x00579F80`) go to the
  interpreter. Their share of guest instructions (kiutrace `profile`, interpreter only, 1 December slots): 0.03% in
  the slot 1 air battle, 0.10% in the slot 4 Land Battle, where the character controller `0x00579F80` is 0.07%.
- Acceptance (kiutrace, the user's slot 1 of 28 November): `variable 1` then `audio 300` is bit-identical to `audio 300`
  without it. `variable 1`, `refresh 120`, then `peek 0x00E174E4 1` reads 0.4986 two frames later.

### One-way lips and the 60 FPS patch (26 November)

Chapter 8's Land Battle jump pad (user's slot 1 of 26 November: hold the
Circle Pad forward) launched Pit up beside the upper floor's lip and he fell
back to the floor below under the patch. Unpatched he landed on top at
y 65.9. Pit's physics position was `0x14216E14` in that state (the vec3 at
`0x142164F4` is a scene-graph copy, composed at `0x00923038`). His velocity
in units a second was at `0x142276BC`, in a component whose vtable is
0x00CEF148: gravity 588 at +0x28, last contact normal at +0xC. The arc
matched unpatched: about 46 u/s across, launch about 400 u/s up.

- The character controller `0x00579F80(collider, motion, new position)`
  sweeps a move from the collider's last position (+0x48, radius +0x40 7,
  height +0x3C 15.5) in step-up fashion. It lifts the start by
  max(+0x38, 5), clamps the lift under ceilings (`0x0048C0C0`) and rays
  (`0x00510B2C`). It then slides the lifted target (`0x005A0530`), probes
  5 down for ground and puts the feet 5 under the clamped lift when the
  probe finds none.
- `0x005A0530` accepts the raw move (+0xB0 bit 2, and the controller
  returns early) when the target touches a polygon whose flags (+0x30)
  have 0x100 and the actor's kind allows it: a one-way platform, passed
  from below.
- The lip's underside clamps the lift at y 65.49. The target touches the
  lip, so the move passes, only if the second clamp (`0x0057A9A4`) ran.
  `0x0057A98C` skips that clamp when the last update passed. The update
  after a pass then misses the lip and gets the step-down: y 65.49 − 5 =
  60.49, x and z kept.
- Unpatched, one pass (60.49 → 65.78, two frames) already ends above the
  underside. At 1/60 a pass reaches only about 63, so Pit went 60.49 →
  63.05 → 60.49 ... until he fell.
- The 60 FPS patch's sixth word makes `0x0057A98C` `movs r0, r8` (clamp
  whenever he moved). Pit passes on consecutive updates and lands at
  65.9, peak 85.9 (unpatched 84.5). Running, dashing, dodging and firing
  through 260 frames in four other Land Battle states, and in slot 1 away
  from the pad, end bit-identical with and without it.
- Acceptance (kiutrace, slot 1 with the IPS's words applied by `code`):
  hold `circle 0 1` for 100 frames, then `peek 0x14216E18 1` reads 65.9;
  the five-word patch leaves -39.5.

## Training HUD

Air and land Practice Range both flush the defeat and distance counters at
`0x0060D66C`: one batch of 11 quads spanning both bottom corners. It is
separate from the normal battle HUD callers. The generic widescreen fallback
shrunk each background slice around its own centre, opening gaps, and did
not apply the HUD scale. `place_training_hud` now scales every slice and
digit around its panel's bottom corner (0,240 or 400,240), with widescreen
correction on x. Headless screenshots checked in both modes at 16:9 and
21:9 with HUD scale 0.7; a unit test checks shared slice edges stay joined.

## Upper subtitles and Score Display

Slot 1 on December 6 (Chapter 17) reproduces two copies of the subtitle
after enabling Dialogue with Subtitles set to Upper. The Score Display
hook claimed `0x009E9B94`, the native Upper draw called at `0x0060D6E4`.
This kept the subtitle hook from suppressing the native copy while the
port drew its own. Score Display uses the score draw at `0x009F0038`.
The subtitle hook owns `0x009E9B94` in both Score Display states.
Darkshade's score-text gate at the same address is left out of
`hud_display`. No call reaches it during a battle without a subtitle
(`calls 0x009e9b94`, slot 1, 20 frames), and gated it hid the Upper
subtitles with the score.

## Dialogue illustrations and boss panels (October 31)

The current desktop slot 1 is the Chapter 3 air scene from the Hewdraw
screenshot. Run 60 refreshes from it to reach "Like, this guy?" and the blue
sprite. The saved fixture is `trace/ui-probe/hewdraw-blue.state`.

- `0x00A17F70` draws the battle's bottom UI. The illustration branch calls
  `0x00A0F734` at `0x00A18244`, handing it the bottom UI, 2D context, pass
  number and fade. It draws a black center band (`0x00A0F814`), zero to four
  illustration sprites (`0x00A0F9E8`), then black bands/borders (return to
  `0x00A18248`). Only the illustration flush is mirrored.
- The bottom UI's `+0x200` is the image-slot mask. Four `0x24`-byte slots
  start at `+0x204`: image id/flags, x/y at +4/+8, UV offsets at +0xC/+0x10,
  width/height at +0x14/+0x18, scale at +0x1C, alpha at +0x20. Hewdraw's slot
  is x 112, y 60, width 24, height 31, scale 4: its quad is 96 x 124, not
  the entire 320 x 130 band. Fit the union of active image rectangles to
  retain multi-sprite arrangements and the original aspect ratio.
- Hearts occupy y `(40..90) * hud_scale` on top. Images start at
  `98 * hud_scale`, end eight HUD pixels above the visible portrait artwork,
  and sit eight HUD pixels from the right edge. Pit's visible head starts
  about 64 pixels into the portrait's 256-pixel tile. Transparent tile
  padding is excluded from the reserved portrait height.
- `0x00A18204` calls `0x00A0E744`, drawing the boss artwork and baked-in
  title in two tiles, x 0..256 and 256..320, y 0..240. Reveal placement is
  128 x 96 HUD pixels, centered at y 40. Player-health visibility
  (`context+0x31BC & 1`) selects the combat layout: clip both tiles and UVs
  to y 0..64, then place the title at y 8, 160 x 32 HUD pixels. Preserve
  their common x transform so the texture seam stays joined.
- `0x00A18224` calls the boss overlay/effect drawing `0x00A14320`.
  `0x00A18130` calls the alternate text drawing `0x00A15C90`; its first
  full-screen black flush (`0x00A15D3C`) is omitted on top. Those paths use
  the boss region. No separate boss-health draw appeared in the inspected
  Twinbellows introduction/combat fixtures. Other bosses and natural defeat
  still need coverage.
- Extras now replay at `0x0060D66C`, after all top battle-HUD branches.
  `0x0060D60C` can be skipped during a reveal. The pass keeps its current
  context in r4; capture that rather than relying on a previously drawn
  score, especially across state loads. Bottom passes clear missing calls;
  recordings are valid for the next top UI pass, independently of the number
  of intervening vblanks. Retain calls for both eyes: the game submits the
  shared UI list to each. Replays made at `0x0060D66C` go into that list, so
  with Stereo 3D on they are in the right eye too (its 2D begins at
  `0x0092F9A0` after the switch at `0x0060D748`), at the same place. Allow twelve refreshes after loading a fixture so
  captures include a completed replay, not only the initial cold frame.
- `0x0060D66C` is also the native training-HUD flush return. Restrict its
  corner placement to native draws; otherwise a replayed narration line
  takes that branch and shifts right. A regression test exercises the real
  sprite hook with narration at this address across HUD scales/aspect ratios.
- Restore the recorded native material selectors around each replay and
  mark their bindings dirty. Suppress decorative bands by discarding their
  pending sprite batch, leaving dirty material state for the next visible
  draw, rather than submitting off-screen degenerate quads.
- Sprite flush flag `0x08` (context +0x50) also writes the GPU scissor
  (registers 0x65-0x67) from context +0xFC/+0x100, packed in framebuffer
  coordinates computed for the bottom screen. The power panel's highlight
  flush (`0x00A116B0`) sets one around the cards, so on the top screen the
  icons and counters after it were clipped away. Mirrored replays move that
  rectangle with the quads (`place_scissor`) and restore it on return.
- Chapter 4's rail (texture `0x04518780`, ETC1A4) is a geometry-shader tube:
  28 centreline vertices become 360 triangles. Its setemit instructions use
  the winding bit (22), which swaps a completed triangle's first two
  vertices; ignoring it culled half the outer faces and drew inner ones,
  giving the opaque, thorny look. The stage-4 combiner then gives
  `tex0.a * 0.898` alpha, i.e. the translucent tube seen on hardware.

Validation artifacts are under `trace/ui-probe`: twenty-four software layouts
(four scenes, three aspect ratios, two HUD scales), 2x hardware captures,
both stereo eyes, and isolated image/boss removal fixtures. All 23
`aim_mouse::tests` pass. After 180 identical firing refreshes per variant in
Hewdraw and Twinbellows combat, the player-health and score objects match
byte-for-byte; all top pixels outside the mirrored UI match. The bottom
screen's decorative background animation can drift, as with earlier replay
hooks. `kiutrace` supports `mirror 0/1`, `stereo 0..1`, and right-eye output
from `shotscaled` for these checks.

## Battle HUD visibility in the mirrored layout

The top-screen replay redirects the current instruction into the native
draw, bypassing the entry hook used by the normal bottom pass. Apply the
same display settings before replaying the recorded target. The Air Battle
Special Attack orb and Land Battle Powers use the same entry gates in
both layouts.

The Hearts Row shares the native chapter strip's draw gate
(`0x00A192E4` to `0x00A1994C`), after the chapter title flushes. For the
mirrored strip and the native hearts draw, use the top battle pass's
visibility: the display flags at context +0x31B8, the health and score
bits at +0x31BC, and the Remove Display check on the pause flags at
+0x243C (native helper `0x00A0E6B4`). Remove Display can leave the health
and score bits set, so testing those bits alone leaks the hearts. The
individual PC display settings never change those game flags.

The USA Air and Land Battle replays with all tested HUD Rows off produced
identical top-screen captures with mirroring on and off. The Chapter 3
intro and the native Remove Display control left the hearts hidden, and
the Hearts Row in Solo Pause changed the same setting used by the title's
More Controls.

## Battle HUD fade

The game dims its top HUD by what is behind it on screen, not by an action
or a button. USA addresses; the 2D context is the top battle pass's r4.

- The UI object (0x00EE3098) keeps a list of regions at +0x134/+0x138. A
  region has its box at +0xC (x, y, width, height), its level at +0x1C and
  its speed at +0x20. There are two: the health bar's at context +0x8AC
  (10, 6, 123 x 24) and the score's at +0x8FC (332, 0, 68 x 40), both at
  3.3333 a second. The context's constructor (0x0060E234) sets both levels
  to 1.
- 0x00A321A0 (from 0x00B6FB88, s0 the game time step, so slow motion slows
  it) projects the player's position, a box 4 units each way, and that of a
  second object found through the player's component at +0x1EC, taken to be
  the current target. While either box overlaps a region its level falls to
  0, else it rises to 1: 0.3 seconds each way. It writes at 0x00A32614.
  Versus play is left out.
- The health draw (0x009F438C) uses the level at context +0x8C8 and the
  score draw (0x009F0038) the one at +0x918, each as `0.2 + 0.8 * level`, so
  the HUD never goes below a fifth. They fade separately.
- The health bar's alpha is also multiplied by its own (+0x150; 0.6 seconds
  to appear, 0x009F55F8) and by one less the pause level 0x00A018AC works out
  from the pause object (+0x243C): opening and closing take 1/6 second. The
  score stays while paused. In the Practice Range +0x150 is 0 and the
  bar's flags (+0x138) have 0x1000: no bar is drawn.
- In a cutscene the HUD flags (+0x31BC) hide health and score at once.

`hud_display::native_alpha` reads those values in the existing flush hook,
so those need no hook of their own. The Powers, the Special Attack orb and the
held item take the health bar's; the hearts box takes the score's. The
illustrations, boss cards, pickup box, narration and Quit keep their own
fades: they have no top HUD element beside them, and Quit must stay clickable.

The top screen's portraits have boxes and levels of their own
(`portrait_dim`), left and right apart. The hook at 0x00A3250C is past
0x00A321A0's projections and before its loop over the regions: r5 is the
number of boxes (0 when the game tests nobody), the boxes are at sp + 0x18
(left, top, right, bottom in 400x240) and s16 is the time step. A portrait's
box is its tile as the last top pass placed it, less the empty top quarter.
The projection already covers a widened view; the game uses an object's half
height as its half width, so on a wider screen the port narrows that. The
levels are the port's, so no region is added to the game's list and a saved
state holds nothing new. The portraits' flush takes its alpha from the
vertices (selector 9), so the dimming multiplies their own fade.

A flush's alpha comes from its alpha selector (context +0xF0; stages in the
table at 0x00CB19A4): 3 is texture times the constant colour at +0xE8, 4
blends the constant and the vertices, the rest use the vertices (+0xC of
each, alpha in the top byte, not premultiplied). The Powers' icons use 3, so
fading vertices alone leaves them opaque. Flag 0x40 of +0x50 has the next
flush send the constant.

Checked with kiutrace: Chapter 1's Air Battle, flying up-left and up-right
(natural fades); Chapter 8's Land Battle with the levels poked, and pausing
there naturally. With mirroring off both screens match the previous build
exactly, and so does the bottom screen with it on (Land Battle). A natural
overlap in a Land Battle, the held item and Together were not reproduced.

## Bottom-screen UI inventory (from your save states, PLAN phase 1)

Sprite flush callers (return addresses into 0x0092F408), by element:

| Caller | Element | Screen | Notes |
| --- | --- | --- | --- |
| 0x0060DB64 | narration band, 0..320 x 0..56 | bottom | dark strip behind the text |
| 0x0060DB98 | **narration text**, 2 quads | bottom | shadow (colour BF000000, +1,+1), then text (FFFFFFFF), same texture region: one texture holds the whole rendered line |
| 0x009E3068 | **portrait**, one 256x256 quad | bottom | inside 0x009E0000.. which `top_hud` treats as top HUD; only skipped by the height check, tighten it |
| 0x00A192E4 | chapter title text | bottom | not the narration |
| 0x00A1950C, 0x00A196C0, 0x00A19748, 0x00A181D0 | hearts counter and icons | bottom | |
| 0x00A11128-0x00A11CE8 | power panel (was listed as the item box) | bottom | three boxes, the current power in the middle one, 49..87 x 202..240 |
| 0x00A13A74, 0x00A13B68 | power / special weapon icon | bottom | |
| 0x009EA550, 0x009EA800, 0x009EAB24 | "You got treasure!" popup: 9-slice box, the item's icon, the two text lines | bottom | 23..301 x 118..191, slides in from the left, about 200 frames, fades out |
| 0x00A17E70-0x00A181C0, 0x00A0F3xx-0x00A0F6xx | background, frame | bottom | |
| 0x0060D68C, 0x00A0D22C-0x00A0E338, 0x00A04710-0x00A04F00, 0x00A01A4C | pause screen | top label, bottom menu | |
| 0x00A0F9E8 | dialogue illustration sprites | bottom | 0x00A0F734, called at 0x00A18244; omit its black bands/borders on top |
| 0x00A0E9D8, 0x00A0EA60 | boss artwork and baked-in title | bottom | two texture tiles, 0..256 and 256..320, both 0..240 vertically; draw call at 0x00A18204 |
| 0x00A182E4 | speakers during boss/background drawing | bottom | call to the normal portrait renderer, not boss artwork |

Pause screen, from state 5: the bottom battle pass 0x0060D93C calls
0x00A01A1C(ctx+0x243C, ctx, shown) at 0x0060DBB4 when 0x00B52774() says
paused; it draws the dimming (0x00A0D22C, 0..320 x 0..240), Resume
(0..148 x 55..111), Retreat (172..320), Options (35..285 x 124..144), loot
and Remove Display, and Options' pages. The top pass 0x0060D3EC calls
0x00A0E6D8(ctx+0x243C, ctx), the "PAUSED" label, at 0x0060D688 only while
paused. The battle bottom elements (hearts, item box) are still drawn under
it. The pause object's state is at +4 (0 closed).

Pause parts by flush caller (from the user's desktop slot 9, the Options
page, and the first page): first page dimming and band 0x00A0D22C (band
0..320 x 119..149), Options page dimming 0x00A01FC8 and band 0x00A01B40
(0..320 x 47..158; a sub-page's sliders and boxes also come from
0x00A01B40, not across). A row of buttons is frame 0x00A04710, icon
0x00A04B34, words 0x00A04D14 and end caps 0x00A04F00 (three quads), the
Outline's states in the same calls: the first page's Options 26..294 x
119..149, the Options page's four rows from 47 every 27 down. Back arrow
0x00A05C70 (2..49 x 197..238), loot 0x00A0E290, 0x00A0E338 and 0x00A01A4C
(3..74 x 157..193). The Options page's Hint is on the top screen, its bar
0x00A0CA34 (0..400 x 186..240) and words 0x00A0CC04 (shadow then text,
90..310 x 205..221); the first page's Paused label is flushed straight from
the top pass, returning to 0x0060D68C (0..172 x 5..39).

Dialogs (Retreat's "Quit and return to the goddess?") are their own 2D
context (0x14A1340C in state 5). Bottom pass 0x00722A50: 0x00721C64 dimming
and box, 0x00721484 buttons, then the text through the 3D renderer (pointer
at 0x00F2DC9C): 0x00909D54 lights, 0x0090A5B4(renderer, projection 4x4, view
3x4), 0x0090FFA0, 0x00909ACC(text) twice, 0x0090A6A4. The bottom projection
is rows (0, -1/120, 0, 1), (-1/160, 0, 0, 1), (0, 0, 1, 0), (0, 0, 0, 1);
the top pass 0x007255AC uses -1/200 for its own. Top passes draw into both
eyes' buffers: 0x00916588(.., 2) switches to the right eye's (0x1F000000),
(.., 0) back to the left (0x1F080000, the one shown with the slider at 0).
2D sprites go to both through the batch, 3D-renderer text is drawn once in
each. The right eye's target is physical 0x18000000 at 256×512 (dimensions
register 0x011FF100); the bottom screen draws into the same VRAM at 240×320
(0x0113F0F0). The port drops the right eye's draws on the GPU and replays
into the left eye only (see screen-transform.md, One view).

Quad positions are in the element's own space (the narration's text starts at
0,0), placed on screen by a transform elsewhere, not baked into the vertices.

Stacked narration: in your state 1 the line's texture region holds two lines'
glyphs, drawn over each other, so the line texture was not cleared before the
new line was rendered into it. Same with the 60 FPS patch undone afterwards
(the texture was already drawn). Cause to find in the text rendering path
(PLAN phase 2, question 4).

Pickup popup, from your state 8 (6.state of 29 Oct, the Sagittarius Bow):
the popup is its own object at the bottom UI's +0xDC, drawn by
0x009EA06C(popup, ctx), which only reads it (no timers advanced in the
draw). The background drawing 0x00A17F70 calls it at 0x00A18368 in a
normal battle frame, after the portraits, once 0x00B524D8() says so; two
other paths (0x00A18094, and a tail call at 0x00A18030) are for the
bottom UI's other states (+0 bits 0x1000, 0x100000), not seen yet.
The same call draws the item held (used with L, the reticle yellow while
one is): a tab at 286..320 x 206..240 (flush 0x009EAC80), then the icon,
289..321 x 209..241, flushed by a tail call, so the flush returns where
0x009EA06C's call does (0x00A1836C, or the top pass when replayed).

## Powers (miracles, `MRCL` in the game's names)

Found by tapping the power panel in state 1 (Health Recovery, 3 uses) and
tracing what changed.

- Power panel: ctx+0xB64, in the bottom battle 2D context (0x14155330 in
  state 1, the battle UI object 0x00EE3098's +0x140). Words: +0 flags
  (0x800000: no power can be used now), +4 touch state (0x40000000: a power
  asked for, 0x80000000 with it; 0x28000000 busy), +8 command, +0x118 the
  current power's place in the list, +0x184 the list's length, +0x188 the
  list (bytes naming entries). Entry e, 8 bytes at +0x11C + e*8: uses left
  (byte), +1 a byte 0x006DFF2C checks, +2 id (u16, Health Recovery 0x95),
  +5 1 while it can't be used now (Health Recovery at full health).
- Touch: 0x00A129F0 (from the bottom pass at 0x0060DCD8) on a short tap of
  a box (left, middle, right: current - 1, current, current + 1), if it has
  uses and the panel isn't busy, sets +4 |= 0xC0000000, +0x19A = the place,
  +0x19B = the box, +0x1A0 = 0.1, and plays sound 0xB.
- Update: 0x00A17A10(panel), from 0x003EF664. Refreshes +0x121 for the three
  shown, then, if +4 has 0x40000000, the panel isn't locked and the place's
  power can be used, writes the command (keeping `& 0x007E7FEE`):
  `id << 23 | place << 17 | box << 15 | 1` (0x4A808001 for Health Recovery
  in the middle box), clears +4's top two bits and sets +0x19A to 0xFF. If
  it can't, the request stays set.
- Command: 0x00A30D00(UI object, 0 while playing) handles bit 0 with
  0x003636F8(0x00E3F728, player, id) (player able, flags 0x44 clear, uses
  left), then 0x00A17828 for the panel's feedback; the word is cleared after
  (0x00A317A0). Below: 0x0038A3BC(0x00E40978, player, id) ->
  0x003A4CE4 (refuses while running) -> 0x003CC344 -> 0x005A734C, the
  inventory count (0x00E40984 for Health Recovery: 3 -> 2).
- The fork's power key writes that command at 0x00A30D00's entry, when a
  touch of the middle box would ask for it (not locked, not busy, uses
  left, usable now).
- A battle is shown by the top battle pass (0x0060D39C; the fork's hook at
  0x0060D60C inside it): every frame in states 1-5, never on the title
  screen or file select. Paused, it still runs.


## Solo Pause → Options categories

Darkshade's v355 handoff extends the in-battle List. The port uses the
USA game's pause object, with page 1 at `+0x678`, Cursor at `+0x67C`, and
row count at `+0x680`. The List draws at `0x00A03078` and calls the native
Row renderer from `0x00A031A0`. The touch path at `0x00A0621C` receives
bottom-screen x in r9 and y in r8. Back has its own hit test before the
List, so it stays fixed when the List scrolls.

The native Options List presents Volume, Accessibility, Commentary, Controls
and HUD. Volume opens its native page. The other four categories use the
native More Controls page. Accessibility and Commentary route displayed
indices to the original native Rows, including their help and save behavior.
Controls opens Behavior, Aim, Camera and Bindings. HUD
holds the eight display settings. The same page chooses the row count,
labels and hit targets. Back and B restore the parent List's selection.

The activation entry is `0x00A022C8` on USA,
`0x00A0254C` on EUR and `0x00A02064` on JPN. Reticle/Camera opens native page 6 from Controls.
The page transition at `0x00A02B64` (EUR `0x00A02DE8`, JPN `0x00A02900`)
returns it to page 1 with Reticle/Camera selected. Volume returns to the
first Row on page 0. Together retains its native More Controls Rows.

### A Row's value

`0x00A031A0` calls the Row renderer, `0x00A045A4(owner, context, label
slot, lit)`, with the choices and the value `0x00B52608` gave on the stack.

- Choices above 0 draw the value plate, x + 167 to x + 234 (flush
  `0x00A048D4`; lit, red, with the arrows in `0x00A04A90`). The left arrow
  shows when the value is above 0, the right one when it is below
  choices - 1. So one choice of value 0 draws the plate with no arrows.
- The value's text is one quad, in the label's flush, from atlas slot
  `12 + value` with two choices (On and Off's boxes, read at
  `0x00A04C40`) and `14 + value` with any other count. It is centred on
  x + 200.5 at its box's own width and rests on the label's base line, its
  top rounded to a pixel.
- Nothing ties the box to the choice: the port lends slot 14 a box of its
  own for the call (`lend_slot`), as it does slot 9 for the label, and puts
  the native one back at `0x00A031A4`.

The Bindings Rows are the first with such a value: a text from the frontend
(`set_row_text`), drawn at 0.5 by 0.52 in a fixed 60 by 15 box, so one can
change without moving another. Fifteen pixels fit between the help band and
the label band at y=49, where a 17-pixel title does not. A changed value is
drawn in a spare box and shows its old text for the frame until the font
queue runs.

The font call (`0x005138EC`) clears the text's own size and one pixel
around it, and narrows a text wider than the box it is given. Its queue
(`0x0057FC54`) copies at most 0x200 characters a frame and drops the
texts past that without a word; Bindings queues 20 texts at once.

The atlas cannot hold Options' titles, Controls' and Bindings' together. A
settled page keeps its own texts and those of the page Back goes to. While
one slides (`+0x678` is not `+0x6EC`) only the two pages shown are kept, so
nothing is drawn over a page still sliding out.

The Rows of `SETTING_ROWS` have more than two values. Three choices with
value 0, 1 or 2 draw the arrows for the first, a middle and the last value,
whatever the real count, and read the text from slot 14, 15 or 16, so the
port lends its box to that slot. `ROW_APPLY` gets 0 in r3 for Left, 1 for
Right and 4 for A. The game repeats a held Left or Right itself, about eight
times a second; A it does not. Each is queued for the frontend
(`take_row_steps`), which owns the value (`row_settings.rs`), saves it and
sends the new text.

The label starts at x + 37 and the left arrow at x + 148. A title is held to
a 110-pixel box, which narrows the longest ones to end before the arrow.
Options' titles go where HUD, its longest page, fits around them: a page
opens while the one before still shows, so that one's titles can't move.

In the interpreter a hook that jumps to another hook's address skips that
hook, so `CHANGE_PAGE` does not run after `OPTIONS_ACTIVATE` and a page
opened from Controls appears without sliding in. Recompiled code runs both:
check the slide with `KIUTRACE_LIB`.

### Labels

The setting Rows use the native On/Off renderer. The category Rows have
zero choices, so they use the same renderer without On/Off Controls.
Both submit English titles to the native font queue. The queue call at
`0x00513A78` copies the temporary UTF-16 when its first stack argument
is 1.

The atlas is 512 by 128. Its 81 slots each hold a message at `+0x24`
and a box at `+0x168`. On More Controls (Chapter 17, slot 1) the help
line fills x 9 to 363 from y=1, two lines tall at most. The Options
label sits at x=401, y=1, and the Row labels pack bands at y=49, 89
and 109. All added titles take separate 17-pixel-high boxes, clear of every
box the native slots hold and of the help band. The widest titles are
placed first so the font queue can blend into the atlas without
overprinting a title from another page.

Motion Control and the HUD Rows share the generated More Controls
Rows' settings by body. Flick to Dash updates the live movement setting and
the existing PC preference. On these pages START acts as A.

The List's places map to the European and Japanese code at 16 or 17 of
17 (`region_map.py map`, rows in eur-hooks.md and jpn-hooks.md). The
Japanese table needed one more block, around the font calls. Neither
build has been run with the Rows.

## Menu input (pause screen, Options, dialogs)

Found on state 5 with call logging and disassembly (PLAN phase 4c).

- Input record: 0x00A3115C(record, ...) from the input singleton
  (0x002625B8(): +0x2E touching, +0x24/+0x28 the pixel, +8/+0x14 buttons):
  x, y, touching (byte +8), began now (byte +9), key (signed byte +0xA, -1
  none). Keys, from the harness: 2 UP, 3 DOWN, 5 B, 6 SELECT, 8 X, 9 Y,
  10 L and ZR, 11 ZL; 0 and 1 are the other two direction bits (LEFT and
  RIGHT gave none on the main page), 4 button bit 0x100 (A, not seen: B
  had closed the menu). "Began
  now" is set on the touch's first frame only, and that is when an option
  is used (the stylus's press, not its release).
- 0x00A31788 -> 0x0060DC7C(ctx, playing, key, touching, began, x, y): while
  paused (0x00B52774), the key goes to 0x00A0C5A8(pause, key) at
  0x0060DD0C (r5), then the touch to 0x00A01DA0(pause, touching, began, x,
  y) at 0x0060DD24 (r8, r6, r7, y in s16 as an int), the pause screen in
  r9. 0x0060DD28 is after both.
- Pause screen (ctx+0x243C): +4 state (2 main page, 7 Options, 4 closing),
  +0x678 Options' page, +0x6EC the page being gone to, +0x67C the option
  picked, drawn lit; -1 draws none lit (main page, Options' pages, both
  screens), and keys handle it only on pages where the game uses it.
  Main page options: 0 Resume, 1 Retreat, 2 Options, 3 Remove Display.
- 0x00A01DA0 hands a touch to 0x00A0867C (main page) or 0x00A06188
  (Options, when +0x678 == +0x6EC). Both hit test, then at 0x00A08820 (r1)
  and 0x00A06384 (r4) have the option; off every option they return before.
  A different option is picked and plays 0x0075D420(1), the cursor's sound;
  only a touch that began now uses it (on Options' lists, one already
  picked: the first tap picks, the second uses).
- Options' pages: 0-2 lists (0 the back arrow, 1.. the rows), 3-4 choices,
  5 Control Configuration (0x00A0ACF0, drags what it holds), 6
  Reticle/Camera (0x00A0B50C; sliders in the rows above y 70 set by a held
  touch, values at +0x698; starts with -1 picked), 7 Volume (0x00A0C2DC; a
  held touch at x 121..288 of a row sets its slider, values at +0x6AC).
- Dialogs, 0x007226C4(dialog), called from 0x00724738 (Retreat's: 0x14A1340C
  in state 5): only a touch that began now picks a button, which uses it.
  +0x28C how many buttons, +0x2A8 their boxes (4 shorts: left, right, top,
  bottom, inclusive; Retreat's No 36..155, Yes 173..292, 154..188), +0x290
  which cancel, +0x294 the one picked (-1 none; a direction then picks 0).
  The picked one read into r6 at 0x00722754; a change after lights it and,
  at 0x007229E4, plays the cursor's sound unless a touch picked it (r5).

## Menus outside battle (started)

File select (`trace/s1.state`, the three books): RIGHT moves to the next
book and plays sound 0x11 through 0x0036C438, from 0x00BB9C34 (a UI
element's sound) via 0x00AB9810, called through a vtable from 0x0048CB3C,
which runs a list of commands (vtable +0x20, +0x24). So these menus are
scripted, not the battle UI's code, and 0x0075D420 is not used.

Their touch input is one class, vtable 0x00CFC340, on file select (object
0x1403A380 in s1), chapter select and the Fiend's Cauldron (0x14012690 in
s11 and s12). Found by the functions that run only with a touch held, from
`ran` with and without one: 22 in all three states.

- Its touch listener (secondary vtable, slots from 0x00CFC348): press
  0x00A390EC, release 0x00A38D84, held 0x00A38858. Each turns the touch
  into an event and sends it to the object's vtable +0x24: 1 press
  (0x00A38728), 0x40 held (0x00A38650, every frame), 0x10 drag with its
  movement (0x00A38510), 2 release or flick with its speed (0x00A388F8).
  0x00A38858 also draws the blue ring at the touch (0x002FB790).
- Hit test 0x00A38324(out, object, &xy): walks the layers (+0x1EC the
  first, +0x28 child, +0x2C next), each an array of elements (+0x40, 0x110
  bytes each, +0x20 how many), skips those with +0xC0 & 6 or in another
  group (+0xC8, the object's +0x644), tests the point against the
  element's triangles (0x0025F278, +0x9C) and keeps the frontmost (+0x80).
  Out: layer, index (-1 none), the element in r3 on return. On s1: book I
  0x1406D150, II 0x1406D9D0, III 0x1406E2D8, Back 0x1406E938, How to Play
  0x1406EE00, nothing at 300,20 or on ?HOME.
- The screens act on the press only. With press and release returned at
  once (`code 0xa390ec 0xE12FFF1E`, the same at 0xa38d84), a held touch
  on book II, Chapter 2 or Back does nothing. A press on a book or chapter
  lights it (the second press opens it); a press on Back uses it. So a
  held touch cannot light anything here, unlike the pause screen.
- 0x0071C420 reads the touch each frame (the input singleton, +0x2C..)
  and calls the listener: +0xC press, +0x18 held still, +0x10 moved, +0x14
  release (a tap if under 40 px), +0x1C no touch (0x00A391E4 here, empty).
- A press needs no touch: 0x00A38728(object, &xy) called where 0x00A391E4
  runs lights book II, and a second opens it, with no ring; on chapter
  select it lights Chapter 2 without the list scrolling (a real tap
  scrolls it, on its release). A press on what is already lit uses it:
  one on book I, lit as file select opens, opens the file.
- The event's vtable +0x24 is empty (0x00B6F668); 0x0036C198 posts it as
  a message (0x002F3464's queue), and each screen's own class handles it.
  File select's (0x003025B8, run only on file select) compares the
  element's id with its parts (+0x9C, +0xC8, +0xF4 of its table the
  books) and the picked one, +0x34: the same opens it (0x003374D0),
  another is picked and its book turns (RotObj0000). The lit book's index
  is at 0x1404E9EC in s1 (0, 1, 2). Chapter select's (0x0031164C) only
  stores the flags and position (+0x5B8.., file select's at +0x508) for
  its update and 0x00344400. What a press does, and what is lit, is each
  screen's.
- The element's +0 points at its part's first name (Book01, ML_B0002,
  BL_B0000 for Back, Move Out, the pot and the bar alike) and +4 is 2 or 3
  on chapters: neither tells a picking part from a button.
- Parts are named and known by a hash of the name. The hit test's layer
  +0x38 is the part's object; 0x00326D74(it, &0x00275C18()) +0x1C is its
  descriptor (vtable 0x00CFEB2C): +0x18 the hash, +0x1C the name (a
  string object). Book II's layer leads to 0xA70D5C64 "book_02".
- File select (object 0x1404E918 in s1, vtable 0x00CEC3F4): the part with
  the outline at +0x34 (hash) and +0x38 (name), the book at +0xD4. Its
  update (0x002BBDE8) finds the part's entry in its navigation table
  (0x003023F0: +0xC the part, +0x38 right, +0x64 left, +0x90/+0xBC
  return, +0x140 guide, each a hash and a name; book_01, book_02,
  book_03, return, guide) and moves the outline with 0x00302488(screen,
  &{hash, name}), or LEFT/RIGHT through 0x003381AC(screen, -1/1); A is
  0x003374D0(screen). Called where 0x00A391E4 runs (the harness copy's
  `callf`), 0x00302488 with book_02 outlines book II, the panel follows
  and sound 0x11 plays (0x00BB9C34, 0x0036C438) as for RIGHT, and nothing
  opens; 0x003374D0 then opens it. A descriptor's +0x18 is the {hash,
  name} 0x00302488 takes.
- File Select replay/editor (3 Nov): the 2D foreground-material override
  removes the 3D book covers while leaving their numerals and names. In
  `s1`, the red Book II sample has zero artwork pixels with that override,
  versus 322 after retaining native materials/depth; the native bottom
  sample remains 1,918 pixels. `MenSelfileBt0000/1/2` are Book I/II/III,
  `MenSelfileBt0003` is Back, `MenSelfileBt0004` is How to Play.
  Their hashes are `A70D5C65/A70D5C64/A70D5C67/928BEAA4/8D79D12E`.
  `MenDemoBt0000` is the bottom background; HOME text is a separate font
  draw, not an activatable Control. `MenSelFileUp0001` in layer B contains
  both the information Board and the entire upper backdrop. Its `Bg0007`,
  `FileNum*`, `MiiDynamic0000` and `ClrMarkN` nodes belong to the Board.
  `NN_U0000/1/2` are paper/lines/shading; `NN_U0004/0010` are coloured
  ribbons. `NN_U0005`, `NN_U0003`, `NN_U0006`, `NN_U0007_1` are top-left,
  bottom-left, bottom-right and right-edge decorations respectively;
  `NN_U0007` is the feather and `NN_U0009` the coloured crest.
- The File Select editor indices are 0..2 books, 3 Back, 4 How to Play,
  5 HOME hint, 6 information Board, 7 bottom background; 8..15 expose the
  upper backdrop's mesh groups independently. Its explicit replay order
  must include those appended layers before the Board and Controls.
  Native book-name font
  anchors remain in their respective thirds of the 320px bottom screen,
  above y190; HOME anchors are around (102,207) and (68,226). Select a
  book's name by that native column, preserving all native shadow draws,
  and let its 3D cover turn outside the nominal Placement source box.
  The native hit test validates those extensions, not a second hit layout.
  Retain the original full-Board viewport/projection and expand only the
  book's scissor. A full-canvas isolated projection displaces the native
  font draws and reveals book faces normally clipped off-screen. The
  corrected capture has zero unexpected pixels to the left of the placed
  Boards, with names attached to their books at normal and wide aspects.
- File Select's black cross-screen connectors are the `RotObj*` mesh
  nodes: `RotObj0000` on Book I and the information Board, `RotObj0004`
  on Book II and `RotObj0005` on Book III. Hide those nodes only in
  transformed File Select replay; retain `Book01/02/03` and `Book04/05`
  cover/page meshes, native materials, and the original bottom pass.
  Suppressing `Book04/05` did not remove the connectors and was reverted.
  The capture strip above the covers changed from 76/51/34 black pixels
  for selected I/II/III to 0/0/0 after suppressing `RotObj*`.
- Editor visibility is stored separately from geometry as hidden
  `(screen, part)` pairs. Hidden entries retain their editor indices and
  source boxes but leave draw order, pointer candidates and explicit
  navigation destination lists. An empty draw order for an active Screen
  must not fall back to its unfiltered parts. File Select HOME is index 5;
  a moved HOME rectangle changes from 4,800 visible pixels to zero when
  hidden, survives a console-state reload, and returns when shown.
- Cardinal File Select seams, after native repeat checks and accessor
  `003023F0`: Left `002BC5A4`, Right `002BC618`, Up `002BC688`, Down
  `002BC6CC`. r0 is the current graph node, r5 the Screen object. A linked
  action calls native `00302488(r5, target_node+0xC)`, which sets both the
  selected hash/name and book index before calling `003381AC(...,0)`.
  Resume at `002BC66C` after Left/Right or `002BC6E8` after Up/Down so
  the remaining native input handling stays intact. A self-link resumes
  without calling the Outline helper. A plain directional-slot bias is
  insufficient: native Left/Right also performs its adjacent book step.
  Live checks cover all four directions to Back, I→III and III→I with
  matching `+0xD4` indices, a held self-link, native-default restoration,
  circle-pad input, and native A opening How to Play.
- Chapter select (object 0x1403E7A0 in s11, vtable 0x00CF243C): the part
  with the outline at +0x6C/+0x70 (BtThumbnail on the chapters; DOWN
  moves it to Return through 0x003668E8, which posts it). The chapter is
  +0x12C (and +0x130), the last one open +0x128. 0x00343FF8(screen,
  chapter, 1) picks one as LEFT/RIGHT do (0x003441F8): called with 1 it
  outlines Chapter 2 and scrolls the list, but without RIGHT's sound 7,
  which comes another way.
- So the outline is each screen's own: a hash and name at its own offset,
  and its own function to move it and to use what has it. The part under
  the mouse is the same for all of them.
- The hit test's out: +0 the layer, +4 the element's index (-1 none), +0xC
  the element. The task loop runs a menu's update through a thunk, the
  object in r0: file select's 0x002A3EC4 (to 0x002BBDE8), chapter
  select's 0x002A3FCC (to 0x002D7404, then 0x00310880 for its keys).
- Chapter select's list is one layer (0x140511D8 in s11) of 33 elements:
  MenStageselectBt, ML_B0000, ML_B0001 to ML_B0026 (each chapter, named
  by its number; ML_B0009 and ML_B0023 also _0 and _1), NN_B0000. The
  chapters not open have +0xC0 0x2002 and are not found. The index stays
  with the chapter as the list scrolls (Chapter 1 is 2, Chapter 2 is 3).
  The element's +0 is its name here, so the chapter is the number less 1.
- Chapter select: 0x00367394(object) outlines the list (BtThumbnail) as
  UP does from Back, 0x003668E8(object) Back (Return), each posting it;
  0x00343FF8(object, chapter, 1) scrolls to the chapter and sound 7 plays
  as for RIGHT. 0x003675C0(object) is A: on the list, the chapter's
  Fiend's Cauldron (0x0038B214), on Back, back (0x003672BC); from s11 it
  goes on to the cauldron the same frames as A.

- Main menu (`trace/s14.state`, your 1.state of 30 Oct): object
  0x1403D640, vtable 0x00CFBD9C, updated through 0x002A3F9C (to
  0x002EBA60, which redraws the outline when +0x9C is set, then
  0x0034E28C). Its keys, 0x003201D8(object, input): directions step a
  table by 0x0034E1B8(object, direction; 5 RIGHT), which writes the
  outlined part's hash at +0x44 and its name (a string) at +0x48, copies
  them to +0x70/+0x74, calls 0x0036FB58(object, 0) (reads only +0x44 and
  +0x48, sets +0x9C) and plays the cursor's sound, 0x002B435C(+0x30, 7).
  A (input 0xF500) is 0x0036F59C(object); B 0x200 goes back. The hit
  test's parts carry the same hashes: Solo 2E49363F, StreetPass 5407F273
  ("Present"), Vault E250C577, Together E2DCC735, Options D929D345, Back
  9A07E025, AR 4A7AE3E3, guide FD90A21D. Functions of the 0x0034E/0x0036F
  family may be shared by the hub's other button menus.
  The shared directional-name resolver is `0x003506C4(record, direction)`.
  Cardinal codes observed with real pad input are Up 7, Down 1, Left 3,
  Right 5. A graph record contains its own hash/name at +0xC; linked records
  are reached through +4. Direction 9 takes the default/self-name path.
  Editor links redirect this resolver to the destination record with direction
  9, leaving native repeat, availability checks, name copying, sound and A
  activation in the original caller. The s14 replay confirms four cardinal
  overrides, circle-pad Right, a held self-link, and native fallback after
  removing a link. Diagonal codes are not overridden.
  Solo Hub inlines the directional record reads after `0x0034E870` returns:
  `0x00321720` Left (+0x64), `0x0032178C` Right (+0x38),
  `0x003217F8` Up (+0x90), `0x00321864` Down (+0xBC).
  These hooks bias the returned record so the caller reads the destination's
  self-name through its existing slot. Save-state checks redirect Move Out
  Right to Practice Range and Arms Altar Redeem Hearts Right to Back.

- Solo hub (`trace/solo.state`, from s14's Solo): object 0x1403A5E0,
  vtable 0x00CFC3D0. Its live update is 0x002ECCF4 (called directly by
  the task dispatcher, rather than through thunk 0x002A3EF8). The current
  hash/name is +0x5C/+0x60, pending +0xFC/+0x100. Directions in
  0x00320E7C call 0x002BFE50(object+0x4C, part), queue the pending name,
  and set +0x150 bit 0. The update posts its notification, copies pending
  to current, and moves the camera by 0x00321D28. A is 0x00370300(object),
  also used by the touch handler 0x0034E944. +0x144 == 1 is the opening
  guide, which owns input. Hit-test hashes: Move Out 79BCE02D, Arms Altar
  38C8C232, Practice Range 94CE5E14, Idol Toss 4F73A4C0, Gear 71966FCC,
  Treasure Hunt ED263933, Back 9A07E025.
  A click that needs to change the outline must let the update consume
  its queue before calling A: otherwise clicking Arms Altar after DOWN
  moved to Gear opens Gear. Shared menu call handling now waits for the
  next update after its final outlining call before using the choice.

- Arms Altar's button menu (`trace/altar.state`, from Solo's Arms Altar):
  object 0x1403E7C8, vtable 0x00CFCA28, input 0x002A1FD8 (called by
  active update 0x0025F940 and transition update 0x0025FAEC). Current
  hash/name +0x44/+0x48. Directions go through 0x002EF084 and touches
  through 0x002EF154; both call 0x00322DB0(object, &name, repeat), which
  moves the outline, posts its notifications, updates the animations and
  plays the cursor sound. A is 0x00322C34, Back 0x0032287C. Hit-test
  hashes: Redeem Hearts 1B80430F, Fuse Weapons C59BD435, Convert to Hearts
  E43D88E9, Gear 71966FCC, Back 9A07E025. The mouse calls 0x00322DB0 with
  repeat 0, then A after a click. RIGHT from Redeem Hearts selects Fuse
  Weapons; clicking with the pointer still over Redeem Hearts correctly
  returns there and opens the shop. Harness: `trace/menualtar.txt` and
  `trace/menualtar-{fuse,convert,gear,back}.txt`.

- Mouse gestures: the frontend no longer consumes a mapped menu button
  on mouse-down. `AimMouse::menu_touch` waits for release to call A, or
  passes a held native touch after 12 emulated frames or four pixels of
  movement. It begins at the original point for three frames, then
  follows the pointer, so fast movements still grab the original item
  through a 30 FPS input poll. Unmapped controls pass native touch
  immediately. `outline_menu` leaves native touch and its release alone;
  losing focus cancels the pending click. The frontend polls held input
  even without cursor events. Harness `press <frames>` / `release` uses
  the same routing; power-board pickup, drag and release match native
  touch on both screens (`trace/powerdrag-{mouse,native}.txt`).

Armory mouse support uses seven native input updates: Gear 0x002B6DB8,
Redeem 0x00238CBC, Convert 0x001C9734, Fuse 0x00230B5C, Powers
0x002BB14C, weapon list 0x0019CDC8, categories 0x0019BDC4. Their A/B
event records preserve native validation and confirmations. Generic lists
keep absolute selection at +0xE4, first visible row at +0xEC, row height
at +0xFC and animated offset at +0x11C; 0x0031AA88 scrolls their viewport
and 0x0031AED8 refreshes the cursor. Fusion uses independent horizontal
and vertical offsets +0x2B28/+0x2B30, bounded by count +0x2B40 minus
seven visible items. Category navigation uses native direction tables and
skips unavailable categories. Part-component tree lookup terminates at
its head sentinel; +0x10 is node color, not a leaf marker.

The Weapons Screen (vtable 0x00CEE1E8) lists its weapons through a view at
+0x5C, made at 0x0017B254 with eight Rows; the view's list is at +0x80 of
the Screen. The view's setup 0x0023EEB4, shared with Convert to Hearts,
shows seven and leaves the eighth as the spare one a drag scrolls in. In
the list +0xC0 is the Rows kept, +0xC8 the last one shown, +0xD0 the
weapons, +0xDC the cursor's Row and +0xF4 the first Row past the kept
ones. The model MenEquipBt0120 has eight of each part, so eight is the
most without new art. On the top screen the port shows all eight
(`weapon_rows.rs`): the setup's count, the Screen's compares with seven,
its page numbers (0x001C6834) and the list class's page turn (0x0029C688)
and touch (0x0029BDEC, 0x0029C144) each take one more.

- Options and its submenus (states s15 Options, s16 Other, s17
  Controls, s18 Volume, s19 Profile, s20 Subtitles, s21 Reticle/Camera,
  s22 Control Configuration, s23 More Controls, s24 Music Gallery, s25
  Profile's Yes/No, s26 Air Battle's settings, s27 SpotPass's No/Yes; all
  made headless from s14). Each is its own class, most a copy of one
  pattern: the outlined part at +0x44 (hash) and +0x48 (name string); a
  key queues the next one and an early step of the update (a copy of
  0x002B4428) outlines it, posts it to the buttons' animations and plays
  the sound from a scripted element (0x00BB9C34). Per screen (vtable,
  update thunk, how a key queues, A):
  - Options 0x00CEAE98, 0x00224BA0: 0x002BFE50(+0x34, part), then
    0x002EA7A0(+0x9C, part), +0xD4 |= 1 (bit 1 back); A 0x002FB9E0.
  - Reticle/Camera 0x00CF9B60, 0x001B4C74: as Options; A 0x0029B26C.
  - Other 0x00CF2368, 0x001ECB4C: one function, 0x002D5430(object, part,
    direction), which also writes +0xC8/+0xCC 2 for SpotPass. Left 0
    (queueing by hand), SpotPass's switch (0x001CFF5C) takes the move for
    a touch on it and sets the touch object's group, +0x654, to its own
    (0x12): the hit test then skips every other layer, and no touch (real
    or the mouse's) finds Profile. A 0x002D50FC.
  - Controls and More Controls 0x00CF84DC, 0x00224C18: 0x002EA7A0(+0x9C),
    +0x118 = 1, +0x108 = -1, +0x11D bit 3 direction, then
    0x00318DD0(object, part) for the rows' animations; outlined by
    0x002E1CF8. A 0x003186E8 (toggles a More Controls row).
  - Volume 0x00CF2390, 0x00224BD4: 0x002D5B40 queues at +0x9C, zeroes
    +0xE4/+0xE8, +0xD4 |= 1; outlined by 0x002D562C. A 0x002D56CC.
  - Profile 0x00CF8E8C, 0x001ECBF4: hash +0xA4, name +0xA8, +0xDC bit 0;
    outlined by 0x002952F4. A 0x002E2F4C.
  - Profile's Yes/No 0x00CEC41C, 0x0016756C: hash +0x9C, name +0xA0, +0xF0
    bit 0; outlined in 0x00172A50. A 0x001C16D4.
  - A new file's Birthday Entry (MENUID_SELNAME, after the name): Profile's
    Yes/No object stays up and its update (from 0x00172AF8) runs
    0x001948A8, which updates the picker's own object, vtable 0x00CA046C,
    through 0x001ED480 (then 0x00174958). It draws in the scene's bottom
    pass, so the whole bottom replays as one panel. Touch only: A doesn't
    confirm. The notices around it ("Your Mii and name will be shared",
    "Don't include any personal information", "There are no Mii
    characters") are the Retreat Dialog's 2D context and already show on
    top with ZAKURO_PAUSE_TOP. The save writes `gamecoin.dat` in the play
    coins' shared extdata, so kiutrace needs KIUTRACE_DATA_DIR with
    `user/extdata/shared/00000000F000000B` made, or it faults with
    0xC8804471 once the name is typed after loading a state.
  - Subtitles 0x00CFA034, 0x001ECBBC: the outlined one an index, byte
    +0x60, into parts at +0x18 (0x2C each) of what +0x30 keeps of kind
    0x00D70E54 (the map 0x00326D74 walks: a sorted tree at +0x1A8/+0x1AC);
    0x002E5608(object, part, direction) outlines one. A 0x002E5448.
    A keeps the choice in the save flags at `[0x00D636C4] + 0x16278 + 0x170`:
    bit 0x400 Upper, 0x800 Lower, both clear Off (seen 4 December: 0x62011014
    Off, 0x62011414 Upper, 0x62011814 Lower). A chapter takes the value when it
    starts; changing the flag mid-chapter does not move the line, and Pause in
    battle has no Subtitles row.
  - The hub's choice box (SpotPass's No/Yes) 0x00CF8270, 0x002A4070: one
    part (BtDialog), each button an element fnt_02, fnt_03 (index 0, 1 at
    +0x44); keys set the index then 0x0028F8EC and 0x002DC68C light it;
    0x00314DF8(object) uses it (A and a touch).
  - Music Gallery: a scrolled list, its cursor moved by 0x002576C4(object,
    step) (0x0021E7C0 its keys); a tap picks a row. Control Configuration
    and Air/Land Battle's settings: no outline posted on keys; touch
    screens (sliders, a test pad).
- Two of these update at once while a choice box is over its menu (Other
  under SpotPass's box), so the mouse goes to the newer of the two.
- The choice box (0x00CF8270) also opens over Convert to Hearts
  ("Return to the previous screen without converting your selections?",
  B with weapons picked, MENUID still 37) and over Idol Toss ("You can't
  make any more eggs from Play Coins.", touching the coin box). Over
  Convert the window's hit part is AAB3C02B, over Other B1EBC922; No/Yes
  are elements `fnt_02`/`fnt_03` in both. `MenCmnWindowBt0000`'s `BG`
  node is the box: native [0, 9, 320, 222] over Convert, [11, 17, 298,
  206] over Idol Toss; `BG_1` spans [-40, -30, 400, 300], and
  `ML_B0003` and `zline05` sit at y 600. Menu words carry a draw priority
  at text record +0x5C: Convert's Row names 0, values 0x22, its header,
  Convert bar and the box's words 0x111. Glyphs are drawn after every
  layer's meshes, so a mesh in front never covers words behind it. All
  three draw as the general Dialog (`docs/agents/screen-transform.md`).
- Popups that slide in rather than open a class (24 Nov, harness from the
  Solo hub). Redeem Hearts' "Buy this weapon?" is `MenAlterbuyBt0130`
  (`MenAlterbuyBt8888` is not it: one node at y 100171): No `NN_B0001`
  [13, 138, 131, 65], Yes `NN_B0000` [175, 138, 131, 65], their `cursor8`
  and `cursor`, the line `base2` [23, 54, 274, 20], the dim `base`
  [-64, -48, 448, 336]; closed, all slid right by 2160. Its words: the
  question 0x111 at (160, 36), the Rows' names 0x100 and values 0x122.
  Treasure Hunt's "Use a feather and open this panel?" (pick a feather,
  then a hidden panel twice) is the choice box, `BG` [-2, 8, 324, 225],
  waiting at x -508. Fuse Weapons keeps the choice box at x -250 and its
  `MenAltermixBt0010` Fuse/Cancel and Equip? pairs at x 1828..2488. A
  double click on a valid grid cell natively opens the choice box ("You're
  trying to fuse a weapon you have equipped"); with menus on the top
  screen the bottom stops on the cell's flash and `begin` stops running
  (also at 7ca46b4, before Dialogs), no fault logged.
- The "drawing buffer" is the game's GPU command lists: two, each with a
  0x4B000-byte buffer from its own heap (sized at 0x001018E8, with 0x100
  requests). A list object (bound one at `0x00DBC4F8 + 0x9C`) keeps its
  buffer at +4, size +8, used +0xC, requests +0x18 (28 bytes each), count
  +0x20; `0x001688E0` clears it and takes buffer and size afresh. The game
  never checks the size: Fuse Weapons' 14 top layers with its question
  wrote 0x4B910 bytes, the list never finished, and the main thread spun
  in `0x00168EFC` on `0x00DBC4F8 + 0x11` (the list running) for good, the
  last frame's lists still resubmitted. Hiding any 4 of the 14 top layers
  avoided it, 3 did not. The heap has about 300 KB spare at boot: 0x96000
  each failed to allocate the second list, 0x70000 too. The port now moves
  both lists to 1 MiB buffers in the SYSTEM region, mapped in the linear
  window, at their first clear (`aim_mouse::command_lists`); save states
  keep the mapping. The equipped-weapon box, Fuse/Cancel and the fusion
  then ran by mouse. Earlier Screens' replay limits (17 bottom layers, 36
  top layers, Powers' entry) were this same overflow.
- A save state made on Windows keeps each open archive's Windows path;
  loaded here the game could not open gamecoin.dat (shared extdata) when
  Options opened and stopped (0xC8804471). Loading now moves each archive
  under this run's user directory.

- Practice Range (`trace/practice.state`, from Solo's Practice Range):
  object 0x1403E7C8, vtable 0x00CF0154, its update 0x0023A9FC (through its
  thunks 0x00224C50, 0x00224C54, 0x00224C58). The outlined part a hash at
  +0x2E4 with its name after it (+0x2E8, a string whose buffer is at +0x20).
  A key writes the next one's name into a queue at +0x33C and sets +0x374's
  bit 0; the update's step 0x00283DE0(object) copies it in with
  0x002EA7A0(+0x2E4, +0x33C), which computes the hash, plays the cursor's
  sound and marks the part. A is 0x0030B5B4(object): Air Battle and Land
  Battle start their practice with 0x00340FF4 and 0x00340ED4(object, 0 or
  1), Gear opens the armory with 0x0030B68C(object), Back (the return hash)
  goes back. The parts: AirTraining 0xE50FA312, GroundTraining 0xADD1FD65,
  Equipment 0x71966FCC, Return 0x9A07E025. On the bottom screen Air Battle
  is about (160, 50), Land Battle (160, 150), Gear (160, 215), Back (20,
  200 to 230); the left arrow and the top screens' titles and hints are the
  game's own for the key.
- Idol Toss (`trace/idols.state`): object 0x14040508, vtable 0x00CF9400,
  its update 0x001B4D58, a thunk of 0x001E05D4, which reads the pad into
  +0x2E0 and +0x2E4 and calls 0x00217A0C(object). The selected part an
  index at +0x3B8 into the scene's parts at +0x44, +0x254 and +0x1D0 (the
  scene is what its task, 0x1403D258, keeps of kind 0x00D71458), a hash at
  +0x48 and its name after it. Its keys step the index with
  0x0024E9F8(object, input) and copy both; a touch, 0x001E0B60(object),
  calls 0x0022CF38(object + 0x38, +0x48), which finds the part under it.
  The bowl's hash is 0x4F14908C, Back is 0x9A07E025. These parts act on
  touches and not on A: the bowl does nothing at this save's point, Back
  goes back on release.
- Treasure Hunt (`trace/treasure.state`): object 0x14040508 as well,
  vtable 0x00CEEDD8, its update 0x0018AF44, a thunk of 0x001A0C64, the
  pad's bits into its elements' flags; 0x001A0AE4 its other update. What
  is picked a hash at +0x34 (Back 0x3B8915AB) and its name after it;
  0x0020207C(object, part) sets both from a part, as its touch handler
  0x001CBFCC does. The board's tiles are not parts the hit test finds, so
  the mouse outlines none of them: its press touches where it is, and the
  tile under it is picked, its idol shown on the top screen.
- Vault (`trace/vault.state`, from the main menu's Vault): object
  0x1403A5E0, vtable 0x00CF8248, its update 0x00224B80, a thunk of
  0x00240164, which copies the pad into +0x2D8..+0x2E8 and then runs
  0x0028E6AC (the input's bits into the parts' flags at +0x194, +0x1B8
  and on, 0x24 apart) and 0x0028E5E4 (the hash at +0x44 to a part index,
  0..7, and its scene's data to +0x70's +0xC). The outlined part its hash
  at +0x44 and its name after it; 0x00345C18(object, part, 1) sets both
  from a part, as the class's pointer handler does (0 for a key), and A is
  0x00345FDC(object), which presses whatever hash +0x44 holds. The parts:
  Idols E1D05CA4, Music Gallery 0A9FA648, Power Portrait ABC93BCF,
  Offering 04E786EA, Idol Toss 84D28812, Records 9EC09AD0, AR BEA7E6CA,
  Back 9A07E025; on the bottom screen Idols is about (100, 60), Music
  Gallery (250, 60), Power Portrait (60, 145), Offering (160, 145), Idol
  Toss (240, 145), Records (160, 195), AR (285, 225), Back (40, 225).
  Vault's direction handler calls the shared resolver `0x003506C4` (return
  address `0x002DC4F4` in `f_002DC458`) with the current part's hash at
  record `+0xC`, so editor links redirect it exactly as the hubs do. Verified
  from `trace/vault.state`: Right from Idols with a link reaches Back
  (9A07E025), and removing the link restores Records (9EC09AD0).
- Options and its Scene child pages: Options' four parts are Options
  6C7DCDF1, Volume 53977FC2, Other FB57B10C and Back `928BEAA4` — Back is
  *not* the shared 9A07E025. Practice Range's are Air Battle E50FA312,
  Land Battle ADD1FD65, Gear 71966FCC and Back 9A07E025. Their key handlers
  inline the graph lookup rather than calling `0x003506C4`. Options gets
  its current node from `0x002B481C`, returning to Left `0x0026E0A0`,
  Right `0x0026E114`, Up `0x0026E18C`, Down `0x0026E204`. Practice gets
  it from `0x002CF954`, returning to `0x00284898`, `0x00284948`,
  `0x002849F8`, `0x00284AA8` respectively. Their name slots are +0x64,
  +0x38, +0x90, +0xBC, as Solo's. All eight cardinal redirects to Back
  passed native Cursor assertions. The earlier `0x003D4114` observation
  concerned graph rebuilding, not directional input; compiled callees
  were invisible to the old `calls` probe. `calls` now interprets its
  requested targets before stepping.
- The Options child Screens use the same circular navigation nodes
  (current hash +0xC, next +4) despite different current-node accessors.
  The editor hooks these accessor returns before the caller reads a name:

  | Screen | Left | Right | Up | Down |
  | --- | --- | --- | --- | --- |
  | Other | 0023C1AC | 0023C238 | 0023C2C8 | 0023C384 |
  | Controls/More Controls | 002E135C | 002E1854 | 00293848 | 002938CC |
  | Reticle/Camera | 00219A64 | 00219AD8 | 00219B50 | 00219BC8 |
  | Profile | 002474B0 | 0024751C | 00247588 | 002475F4 |
  | Profile Yes/No | 0019560C | 0019568C | 0019570C | 00195784 |
  | Subtitles | 002535C0 | 00253610 | 00253660 | 002536B0 |

  Their current-node accessors are 00289880, 00319228, 00252168,
  002958E8, 001C1DC0 and 0029B8BC respectively. All cardinal redirects
  passed native Cursor checks, including Subtitles' byte +0x60 (Off = 0).
- Armory — Gear (vtable 00CEC2B8) uses the same graph through its accessor
  `0x002FCD34`, from key handler `f_002B6DB8`, outlining with
  `0x00334D3C(object, name)` and keeping the hash at +0x2E4. The editor
  hooks its returns: Left `002B75E4` (+0x64), Right `002B7638` (+0x38), Up
  `002B7688` (+0x90), Down `002B76E0` (+0xBC). Parts: `MenEquipBt0001`
  Weapons/A754BFE8, 0002 Powers/CE77C7CF, 9999 Back/9A07E025, 0000 the
  backdrop. Verified from `trace/armory-gear.state`: Down reaches Powers
  natively, Back when linked, and Back's linked Right reaches Powers.
- Armory — Categories (00CEE1C0) steps an index, not names: tile at +0xDC
  (0 All to 9; 10 Back), previous at +0xE0. Its key handler (from `0x0019C470`) calls
  `0x001C66BC(object, table)` per direction, Left 00CA3180, Right 00CA2AA0,
  Up 00CA2730, Down 00CA2E10 (four more are diagonals); each table has 11
  rows of 0x28 bytes listing candidates, -1 terminated, the first with
  weapons (`0x001FC6C4(tile - 1) > 0`) taken at `0x001C670C` from r4. From
  Back the step returns to +0xE0 whatever the candidate. The editor hooks
  the loop head `0x001C66CC` (r6 = 0) to take a linked tile, writing +0xE0
  first when leaving Back; `0x001C66E4` returns 0 for a self-link. Tiles
  are `MenEquipBt0102`..`0111` in index order, Back `MenEquipBt9999`.
  Verified from `trace/armory-weapons.state`: All→Back, Back→Bow and Bow's
  self-link, with native Down from Bow reaching Club (6).
- Armory model roles: Weapons list `MenEquipBt0120` rows (0125 cursor),
  0121 order (X), 0122 page bar, 0123 Equipped (Y), 0100/0101 backdrop.
  Powers `MenEquipBt0203` grid and tabs (0206 pieces), 0211 list (0215
  cursor), 0204 Autofill, 0212 category header, 0205 OK, 0200 backdrop.
  Replaying the whole Board for each Control stops the top replay after a
  few frames (drawing buffer); each Control draws its own models, and only
  Controls that show text replay the text pass.
- Armory text replays must filter glyphs by the Control's native source
  rectangle in `menu_top::font`, before the game's glyph allocation. A
  scissor alone still allocates all of the dense bottom text pass for each
  text Control, exhausting the shared drawing buffer on Powers entry with
  larger inventories. This froze the game mid-transition (oversized grid,
  truncated words, Back unresponsive). Reproduced from the user's Chapter
  Select slot 3 through Solo Hub and Gear; omitting either the grid replay
  or the repeated text passes avoided it. Filtering text ownership allows
  the complete entry and Back to Gear without hiding any Control.
  Verified three entry/Back cycles on Windows at 6x using that save and
  the user's current game DLL; all 238 core tests pass.
- Idols node ownership (`trace/idols-viewer.state`, one idol's description;
  its List is Back from there, MENUID 46 for both, Screen 26). Top:
  `MenColViewerUp0000` backdrop, `maru_kage` shadow, the idol a `Dol*` model
  of its own name (`DolSnipe04` here). Bottom layer F: `MenColViewerBt0000`
  nodes `bg` background, `sousa`/`sousa_base` controls hint, `title`,
  `L_button`, `R_button` title bar, `bar` zoom bar, `pbase` page pill (the
  description page's), `base` the white panel (it reaches
  under the title bar's band) and `NN_B0002` the zoom bar's knob (moving
  the Description layer in your slot 2 took the knob with it; the words
  are text-pass glyphs, not a node); `MN_B0004` stays hidden. The List adds `MenColViewlistBt0000`
  (frame, its own page pill), eight `MenColViewlistBt0003` Rows,
  `MenColViewlistBt0004` the Cursor and `MenCmnScbar` the scroll bar. Layer
  0x10 holds `MenColViewlistBt0005` (the Rows' mask), layer 0x11
  `MenColViewerBt9999` (Back) and `MenColViewerBt0002` (AR: `base`,
  `cursor`). The model log walked layers 0..16 only and missed 0x10..0x12,
  which `BOTTOM_LAYERS` (0xF..0x13) covers. Bottom text anchors: Row names
  x 89 and counts x 262 every 25 from y 15; the List's "1/9" (160, 220); the
  title (150, 38), the description block (14, 64), its "1/9" (151, 211).
- The Idols floor shadow is not `maru_kage` and not part of the backdrop
  (`MenColViewerUp0000`: one mesh, one texture `MenColVwUp_Dynamic00NN`,
  the category emblem; the gradient is vertex colour). It is a
  `CircleShadow` (manager built by 0x00238B5C, 12 slots): a one-vertex
  geometry-shader sprite (stride 64) sampling the 16x16 radial texture
  hashed `519EDA1CAB804F1C` (Citra rows hash). It draws in every split-layer
  replay at that replay's Placement, so a moved Backdrop carries a copy.
  Mesh visibility (+0x24), model +0x1F6, `maru_kage`'s matrices and its
  material depth test all leave it drawn; `maru_kage`'s mesh has no node
  (+0x26 = -1). A texture pack blanking that hash removes every copy.
  The draw is 0x0080B100(this): count at +0x14 (returns at once when 0),
  positions (12 bytes each) at `*this`, offset by the camera at
  `r1[1]+0x28 -> +0x134`, written to 64-byte vertices at this+0x10; the
  texture bind goes through 0x00152714 (called at 0x0080B22C). Found by
  watching the command-list words that bind the shadow texture (GPU reg
  0x85 = 0x18142D80 >> 3) with `KIUTRACE_WATCH_REGS=1`. The Shadow layer
  owns `CIRCLE_SHADOW`; `menu_top::circle_shadow` returns from that
  function in every other replay, so the Backdrop stretches without a copy.
  Back and AR are no glyphs. A saved List state reloads with a black top;
  reach the List from the description state instead.
- Idols Emblem (`MenColViewerUp0000`'s only material, `Dynamic_00`, its
  texture a by-name reference that code binds per category from
  `MenColVwUp_Dynamic00%02d`, string at ROM 0x1534D0; the 20 emblems are
  ETC1 64x64 in `us/menu/460.zrc`, white for no emblem). The runtime
  material (vtable 0x00D1510C) points at the file's `MTOB` at +8, no copy
  at +0x14. Texture coordinator 0 at `MTOB`+0x16C: Scale U/V +0x10/+0x14,
  Rotate +0x18, Translate U/V +0x1C/+0x20, flags +0x24 (0x100; the engine
  rebuilds the matrix when bit 0 is set and clears it; writing the matrix
  at +0x28 alone does nothing). Texture unit 0's commands at `MTOB`+0x2F0:
  border colour, header 0x804F0081 (regs 0x81..0x84), size, sampler
  parameters 0x26 (ClampToEdge); writing them takes effect. Measured with
  a black border and the Backdrop at 0 0 400 240: identity fills
  (248, 25, 114x113); Scale divides that box about its lower left corner;
  Translate moves it right and up by its own size, independent of Scale.
  Outside that quad the mesh's UVs vary on one axis only, so a texture
  moved past it smears; ClampToBorder with a white border keeps a shrunk
  emblem clean.
- Idols view state (viewer object 0x14040508 in `trace/idols-viewer.state`,
  ticking at 30 Hz): zoom `+0x168` (0 out, 0.5 default, 1 in; X/Y and the
  zoom bar), tilt `+0x170` (game clamps to ±90, limits at +0x1C4/+0x1C8),
  angle `+0x174` (degrees, wraps at 360), position `+0x178`/`+0x17C` with
  twins `+0x184`/`+0x188` (re-clamped every tick to a zoom/tilt bound),
  camera offset `+0x194` from zoom. Writing angle, tilt and zoom sticks.
  Idle spin byte `+0x524` (the bytes after it are other state; 6 spinning, 0 stopped; first input clears it at
  0x0024CE78). Stylus momentum is a velocity at `+0x2D4`/`+0x2D8` that only
  the game's own release path sets; poking it does nothing, so the PC Orbit
  keeps its own. Writers: 0x00297E80 (zoom 0x00298030, tilt 0x00298264,
  angle 0x00298280), position in 0x0024C270. L/R and B restore the idol's
  own default view and spin. On the List page the view takes no input.
  Position x is right, y up; the picture is drawn from the twins (`+0x184`
  x, `+0x188` = y - 9), so a write must move both. Default zoom limits are
  x ±19.6, y 12 up to about 24. A position unit spans about
  1 / (0.147 - 0.098 * zoom) native top pixels (6.8 at zoom 0, 10.2 at
  0.5, about 20 at 1; measured from the idol's centroid). The game Orbits
  with the C-stick (the PC right stick) by itself: about 5°/frame at full
  tilt after a short ramp, stick right raising the angle, stick up lowering
  the tilt, nothing below about 0.2 of tilt.
  The PC's Idol View Orbit binding (`bindings::Action::IdolViewOrbit`,
  default the right stick, a `Source::Stick`) replaces that while the Idol
  View is shown (`menu_top::idol_view_shown`): the frontend zeroes the bound
  stick's native axes and feeds its lean, past the aim dead zone, to
  `idol_view::STICK_ORBIT` (6° a 30 Hz tick, 180°/s), with Land Battle's
  inversion.
  The Idols List is the generic list class at screen `+0x330`; its Cursor
  is screen `+0x40C` (list `+0xDC`). Its keys call 0x0031AA88(list, down,
  1, 1) from 0x00297E98 once per Row, stopping at the last Row. The wheel
  makes the same call per notch, on the List page only.
  The idol shown is screen `+0x414` (List Row's idol; L/R and the Cursor
  change it). On the frame it changes the game resets zoom, tilt and
  position but keeps the angle, which the idle spin then turns; the drawn
  y twin settles over the next frames.
- Reticle/Camera choices live in the save singleton `*0x00D636C4`
  (0x00EE33C0): flags byte `+0x163EC` (Land Invert Horizontal 0x02, Invert
  Vertical 0x04; Air Invert Horizontal 0x08, Invert Vertical 0x10, Invert
  Vertical Movement 0x20), Land speeds `+0x163D0` (horizontal) and
  `+0x163D4` (vertical), Land stop `+0x163C8`, Air speed `+0x163D8` and stop
  `+0x163CC`, each -1..1. 0x00B12218 applies the inversion bits after the
  aim delta each frame; written as soon as the Row is touched.
- Idol Toss bottom-screen node ownership (your slot 4 of 16 Nov, harness
  `models`, each node drawn alone). `MenColVisionBt0005` holds the
  counters and the scenery: `BL_B0000` the Play Coin box, `coin`,
  `NN_B00010`, `NN_B0006` the NEW bar (Counters); `NN_B0007` the gold
  pedestal (Fountain); `NN_B0005` the egg rail with its black right edge
  (Egg queue); `NN_B0002` the curtain, `NN_B0000` a hanging piece and
  `NN_B0004` the black ground, left off. `MenColVisionBt0006`: `MN_B0000`
  the water (Fountain), `MN_B0001` the mist, a band 20..304 across that
  ends at the screen's bottom, left off with the ground it lay on.
  `MenColVisionBt0002`, five of it: the queued eggs. `Bt0000` the bowl,
  `Bt0001` its egg and arrow, `Bt0007` the NEW tag. All of them draw in
  the opaque pass; the translucent pass (0x007C90F8) adds the bowl's
  orange shading, and is now drawn with the Launcher, the Fountain and
  the Egg queue only. The rail and the water end at the bottom screen's
  edges in the meshes themselves, not at a viewport. Node flags poked on
  the native bottom screen are rewritten each frame; hide nodes inside a
  replay instead. Windows release rebuilt as `dist/zakuro-kiu-mouse.exe`,
  SHA-256
  `bcd4ec2605adfb9eb3a68833c66a2c6670363710d02280c14635b06e3b071f98`; the
  previous build is `dist/zakuro-kiu-mouse-before-toss-scenery.exe`.
- Gear top-screen node ownership: `MenEquipUp0000` nodes `NN_U0000` and
  `NN_U0001` are Paper background, `NN_U0027` Silhouette, `NN_U0002` Crest,
  and its remaining nodes Ornaments. `MenEquipUp0001` nodes `NN_U0000`
  and `NN_U0001` are Page title, `NN_U0002` and `NN_U00022` Weapon.
  Other nodes stay in the native Details card, including the Powers grid.
  The layout row declares these groups; replays retain native node visibility
  and restore it afterward. The doubled camera guard band enlarged this
  artwork despite its Placement; these groups use the native viewport mapping.
- Armory — Fuse Weapons top-screen node ownership (Scripted Screen 17,
  MENUID 26; the user's desktop slot 4 of 20 Nov, a 0.2.32 state).
  `MenAltermixUp0000`: `NN_U0000` Paper background (with both weapons'
  coloured headers, one mesh), `NN_U01` Ornament, `NN_U0003` Weapon A,
  `NN_U0005` Weapon B, `NN_U0009` the yellow filled bonus slots of both
  weapons (one mesh, showing where a dark bar is hidden), `MN_U0001..0006`
  and `MN_U0007..0012` the dark bonus slots of A and B (`MN_U0001` and
  `MN_U0007` hidden where the first slot is filled), `NN_U0008` the Result
  bar under the hint's words, `cir`/`cir1` a faint ring, `light`/`light1`
  the orange and green rays, `light2`/`light3` the white rays of the
  fusion's flash, `NN_U0001` the result's shadow, `NN_U0002` the result
  weapon. `NN_U0006`, `NN_U0007`, `Seed1`, `Seed2`, `MenAltermixUp0001`
  and `MenAltermixUp0102` drew nothing before or during a fusion. The
  sparkles are `PtcCmnMenuAlterMix`, a particle model (vtable `0x00D14A8C`,
  CGFX models `0x00D14AF4`): no mesh nodes, and clearing its `+0x1F6` byte
  does not stop its draw, so it drew in every layer's replay (36 node
  layers exhausted the drawing buffer: the rows and weapon vanished).
  A replay that does not own it now takes it out of its layer list.
  The bonus slots' words are fitted to the slot width by the game; in the
  Details card's guard-band replay they come out narrower than native
  ("Melee defense +1" 68 px at full size, native 85, the unsplit layout
  107); without the guard band every word breaks. Not fixed.
  That build (top split, the bottom one whole Control) also broke mouse
  clicks on the Board: `mhover` + `press` on a weapon did nothing, where
  the Generic layout opened Fuse/Cancel. The bottom split below fixes it.
- Armory — Fuse Weapons bottom node ownership (21 Nov, same slot).
  `MenAltermixBt0000`: `NN_B0002` Weapon A's (green, top row) background,
  `NN_B0003` Weapon B's (peach, left column), `NN_U0000` a grey mask under
  the Frame that reaches past the screen's edges (drawn whole, it showed
  as grey blocks beside the Board). `MenAltermixBt0002`: `NN_B0000` the
  Frame (corner art, A and B tabs, bottom bar), `MN_B0000_` `NN_B0004`
  `MN_B0005` Weapon A's scroll bar (track, thumb, arrow), `MN_B0001_`
  `MN_B0003` Weapon B's, `NN_B0005` Back. `Bt0001` the grid, `Bt0004`
  and `Bt0005` the A and B lists (one dynamic-texture node each), `Bt0006`
  `Bt0007` `Bt0008` the column, row and grid Cursors, `Bt0009` the sort
  order bar (its words, such as "Order Used", come from the bottom text
  pass), `Bt0010` both questions (Fuse/Cancel, then "Equip?" No/Yes)
  with their words, `Bt0003` the fusion's flash. `MenCmnWindowBt0000`
  drew nothing in any phase seen.
- Fuse Weapons' phase is the word at Screen object `+0x2B20` (object
  vtable `0x00CEE148`, 0x1406C200 in that slot; written by `0x002C74DC`
  with r4 the object): 0 on entry and after Cancel, 2 after a sort-order
  touch, 3 after its direction arrow, 5 Fuse/Cancel, 6 fusing, 8 Equip?.
  The model and node flags do not change between phases; the questions
  appear by animation. A native touch on No does not answer Equip? (the
  Generic build too); Yes and A do.
- 17 bottom node layers replayed every frame froze the game in the
  loading after Yes (grey screen with the loading orb, for good); 16, any
  one fewer, did not. The question, flash and Window layers now draw only
  in phases 5..8, so the Board replays 14. With them, the 36 one-node top
  layers, and Powers' entry, this is the third time the replay count or
  size froze or blanked a Screen.
  Windows release rebuilt; `dist/zakuro-kiu-mouse.exe` and the Downloads
  copy have SHA-256
  `41d2dcb884bbc8b1b5a4bafb41fdd2b4eb30be61c18a5498609f135dcb479db8` and
  completed the five-frame Windows startup check.
- That gating still replayed 17 in phases 5..8, as the dialog's three
  layers joined the Board's 14. A mouse click on a grid cell (the second,
  as natively) set phase 5 and, on its first frame, the bottom pass's
  buffer bind 0x009166E0 called 0x00B8C030, which read guest `0x1C`
  through a null from 0x001ECC5C (the context's +8, then +0xC: no bound
  framebuffer); the bottom stopped updating, so Fuse/Cancel never showed
  (`access to unmapped guest address 0x0000001C`). Natively the game hides
  both scroll bars and Back then, so those layers now draw only outside
  phases 5..8 and every phase replays 14. Grid click, Fuse, Equip? and Yes
  by mouse on slot 4 (`trace/fuse-slot4.state`) then ran with no fault and
  no freeze. Windows release rebuilt; `dist/zakuro-kiu-mouse.exe` and the
  Downloads copy have SHA-256
  `72154f02c79ea4d1ac36d227769f4c34b0522fa63162127910089623f6b447e1` and
  completed 60 headless frames; the previous build is
  `dist/zakuro-kiu-mouse-before-fuse-dialog.exe`.
- Power Portrait (the Vault's, Scripted Screen 27, MENUID 47; slot-2 state
  `trace/powerportrait.state`): object 0x14057168 there, vtable 0x00CF9388,
  update 0x0018AEB8, a thunk of 0x001AD618 (0x0018AEC8, a thunk of
  0x001AD498, runs beside it). Found with `entered <object>`; `calls` on the
  0x001B4Cxx thunks caught nothing. Top-screen node ownership,
  `MenColPazUp0000`: `NN_U1101` Frame (with its green board), `NN_U1102`
  Checkerboard, `NN_U0001`..`NN_U0060` the 60 portrait pieces (hidden until
  earned). `MN_U1103`, `complete` and `flash` draw nothing at 15%. Owning
  each piece in its own layer lost the earned pieces' drawing; one rest
  layer keeps them. Bottom, `MenColPazBt0001`: `NN_B1000` the Current
  Completion banner and ring in one mesh, `NN_B1001` the digits; `comp`
  and `pPlane1` draw nothing. `MenCmnBg0000` is the bottom backdrop: left
  as a plain group model it drew across the whole top screen and covered
  the portrait, so it is a bottom node layer.
- Armory Weapons top-screen node ownership (found by moving one node at a
  time; hide-diffs were misleading): `MenEquipUp0100` is the paper with its
  crest, ornaments and ink frame in one mesh. `MenEquipUp0121`: `NN_U0005`
  and `NN_U0007` Description board and its lines, `NN_U0000` Category emblem,
  `NN_U0003` with `pPlane1` Stats card, `NN_U0002` Weapon shadow, `NN_U0001`
  the spinning Weapon; `NN_1111` and `pPlane2` draw nothing in
  `trace/armory-weaponlist.state`. `MenEquipUp0500` is the equip flash. Every
  drawing node must be owned: one left to the Details card draws after the
  layers and covers them. Split screens replay the Details card last for the
  words; `MenuTop::part` had dropped it (Powers lost its description too),
  and its native-viewport mapping halved the words' width, so it takes the
  guard-band projection.
- Chapter Results bottom on a weapon's reward page (Scripted Screen 28,
  MENUID 34, desktop slot 1): `MenOnlineRsltteBt0008` (`bace2`, `base2`) is
  the stats card, native x 19..300, y 0..118 (a Power's bar is shorter);
  `MenOnlineRsltteBt0010` `MN_B1010` its words; `MenOnlineRsltteBt0014`
  holds the heart chip (`base15`, `heart`; `fukuro` draws nothing) and
  Convert to Hearts (`base`, `cursor`). The chip's number (+270) is a glyph,
  so only a layer `board_text_now` lets replay words shows it.
  `Bt0004`, `Bt0005`, `Bt0011`, `Bt0015`..`Bt0018` drew nothing on this page.
- A menu mesh's bounds: mesh (`SOBJ`) `+0x18` shape index into the CMDL's
  shape list (`+0xC4` count, `+0xC8` table); shape `+0x1C` is a relative
  pointer to an oriented box: `+4` center, `+0x10` 3x3 axes, `+0x34` size
  (whole, not half). Shape `+0x30` points to the submesh list; a submesh's
  `+4` points to its bone indices, the first being the mesh's bone, whose
  matrix at skeleton `+0x40` (48 bytes each) carries the box. The skeleton
  also keeps 64-byte locals at `+0x30` and identity matrices at `+0x50`;
  the model's own world matrix is at `+0x8C`. Chapter Results' Take quad
  projects to native 173..303 x 198..243, wider than its art; the chip's
  `heart` and `fukuro` meshes are shown but invisible (y 104 and 187).
- Harvested child Control identities from native hits:
  Other: `MenOptionOtherBt0001` name/49C14849, 0002 caption/F28BAA60,
  0004 itunomani/9E610C53, 9999 return/928BEAA4.
  Controls: `MenOptionControlBt0001` button/DE4F96DF,
  0002 touch/56866028, 0006 opt/FB565F88, 9999 return/928BEAA4.
  More Controls: 0004 guide/8D79D12E, 0008 lead/4998C4E7,
  0007 asis/4A0C9579, 0003 auto/4A0F894B, 0005 test/49B8FADA.
  Its mode is bit 0 of object +0x11D: clear for Controls, set for More
  Controls (confirmed in states s17/s23 and 002E19F0..002E19F8).
  Reticle/Camera: `MenOptionCtlTpenBt0001` groundBtn/E84BA0DD,
  0002 airBtn/21E46FF0, 9999 return/928BEAA4.
  Profile: `MenOptionNameBt0001` Name/4A41C1D7, 9999 Return/9A07E025.
  Profile Yes/No: `MenSelnameBt0001` BtYes/3837AABD,
  0002 BtNo/4F14658D, 9999 BtReturn/3B8915AB.
  Subtitles: `MenOptionOtherCaptionBt0001` upperButton/6A1911BF,
  0002 lowerButton/E76D363A, 0003 offButton/DD5F933C.
- Volume: `MenOptionSoundBt0002` music/6AFB5539,
  0003 se/CD949985, 0004 voice/002A0EEA,
  0005 soundTest/1C05D789, 9999 return/928BEAA4.
  Models 0001 and 0006 contain shared labels/slider pieces; keep them
  with each slider, clipped by its Placement. Native directional helpers
  002D590C/002D5B40/002D5D74/002D699C handle Up/Down/Left/Right.
  Linked directions queue the chosen name from retained kind 00D70ED8,
  using the native key-repeat flags and 002EA7A0; unlinked directions
  retain the original slider adjustment. In s18 Music's float at +0xD8
  (1403EA08) is 79: a moved slider drag changed it to 10; holding a Left
  self-link for 40 frames left it at 79.
- SpotPass Dialog: native object 1404F4E0 in s27, choice at +0x44
  (1404F524): No = 0, Yes = 1. Both hit BtDialog/B1EBC922; distinct
  elements, not distinct model hashes. Split its caption and choices by
  native source rectangles and crop the shared MenCmnWindowBt0000 model.
  The store at 00241368 keeps native repeat/lighting/activation; LR
  002412A4 identifies Left and 0024130C Right. Native Up/Down do not
  select a choice, so the editor reports those axes unavailable.
  Both horizontal self-links passed Cursor assertions; a moved No at
  native (80,190) dismissed the Dialog without enabling SpotPass.
- The Vault's Idol Toss is the hub's screen again, its object at 0x14041518
  here and its update 0x001B4D4C, not the hub's 0x001B4D58: the same class
  dispatches by event, so both thunks are in MENU_SCREENS. Its Back is the
  whole strip below y 200.
- Its other screens are chrome over a viewer: the Idols viewer (object
  0x14040508 in its state, vtable 0x00CF93D8, update 0x001B4D70), the
  Music Gallery's list (object 0x1403E938, vtable 0x00CFB010, updates
  0x001B4D28 and 0x001B4CF8), Power Portrait, Records and AR. They have no
  outline state of their own: a tap selects (Music Gallery's rows and its
  play mark), a tap on Back leaves, and the pointer's press is that tap.
  Their `+0x44` is not a part's hash (the Idols viewer's is a constant
  0x928BEAA4) and 0x00345C18 does nothing on them.
- The Music Gallery's list is the screen's own, at +0x190 (0x1403EAC8 in
  that state): the track it has picked an index at +0xE4, the first row it
  shows at +0xEC, its rows at +0xD0 and the ones it shows at +0xC8. Its
  keys go through 0x0031AA88(list, down, move): with the third word 0 it
  moves the first row by one (0x002E5B80(list, rows)), with 1 it moves the
  picked track, down = 1 up = 0 - called by hand it took the pick 0 to 5
  and back - but the rows it shows did not come back with it and the probe
  left fewer of them showing, so the third and fourth words the keys pass
  are not known yet and the wheel is not wired to it.
- Music Gallery as Scripted Screen 29 (MENUID 38, `trace/musicgallery.state`,
  made from `powerportrait.state`: B, tap Music Gallery, A). Object
  0x14058748 there; `entered` shows 0x001B4D28 and 0x001B4CF8 entered with
  it from the dispatcher at lr 0x00417680, which is why `calls` on them
  caught nothing. The wheel uses the keys' own step, 0x002576C4(object,
  +1 or -1): 12 notches down take the List's first Row (+0x190 +0xEC) to 12
  and its pick (+0xE4, an index among the shown Rows) to 8, 12 up take both
  back to 0. 0x0031AA88 with a third word 1 (Idols') clamps the pick at 7
  without scrolling and drives it to -1 going up. Models: bottom
  `MenColSdtstMusicBt0100` the page (clef strip, x -57..454,
  so it is a node layer cut at its box), `Bt0103` one per Row (x 47..293,
  carries the Row words), `Bt0104` Cursor and play mark, `Bt0105` the List's
  top and bottom fades, `MenCmnScbar` x 294..320, `MenColViewerBt9999`
  Back (no named nodes); top `MenCollectionTopUp0000` (the Vault backdrop),
  `MenColSdtstMusicUp0001` and `Up0002`.
- Offering as Scripted Screen 30 (MENUID 48, `trace/offering.state`:
  from the Vault tap Offering, A, then A past its message). Object
  0x14040770 (vtable 0x00CF8AC0), entered at 0x001B4DC4 and 0x001B4DB8
  from the dispatcher. +0x394 the amount to offer (from the reels' angles,
  0x002949D8), +0x398 the outlined reel (0 the rightmost), +0x3E8 the hearts
  held, whose digit count bounds the outline. Seven reels of 0x34 from
  +0x1F8: target angle (400 when still), +0x1FC angle, +0x208 spin. The keys
  go through 0x00245624(object, buttons, direction) with buttons' bit 0 or
  2 set: direction 0 adds 36 to the outlined reel's target (one digit down),
  1 one digit up, 2 and 3 move the outline. Models: bottom `MenCmnBg0000`
  (reaches far past the screen), `MenColGifBt0002` the scale, reels and
  dial (`Plt_` the pan, `heart` the bag), `Bt0003` the digits, `Bt0004`,
  `CmnBack0000`; top `MenColGifUp0000` the sky, `BosPalu00` Palutena,
  `MenColGifUp0002` the heart bar. The Offering's Back reports hash
  0x928BEAA4 (the Options pages' Back), not CmnBack0000's 0x9A07E025.
- Records as Scripted Screen 31 (MENUID 36, `trace/records.state`: from
  the Vault tap Records, A). Object 0x14040770 (vtable 0x00CF93B0), entered
  at 0x001B4CB4 and 0x001B4CA8 from the dispatcher; its input update is
  0x00212628. The List is the generic list class at +0x34 (pick +0x118,
  first Row +0x120, Cursor's row in view +0x110). The keys scroll it through
  0x0031AA88(list, down, 1, 1), whose fourth word moves the Cursor's row in
  view; 0x00255190(list) then reports the change and 0x00297A58(object)
  redraws the Rows. Without that redraw the List's words match the keys'
  exactly but the Rows stay where they were. A click on a Row picks it and
  shows its description on the top screen. Models: bottom
  `MenColRecordBt0001` the page, `Bt0000` the List's frame (`MN_B0001`..`3`,
  the section bars, run from x -600 to 1200), `Bt0002` the section header,
  `Bt0003` one per Row, `Bt0004` the Cursor, `Bt0005` the fades (`mask_U`,
  `mask_B`), `Bt0006` the section marks by the Scroll bar, `CmnBack0000`;
  top `MenCollectionTopUp0000` the backdrop, `Up0003` the quill and paper,
  `Up0005` the emblem; `Up0004` draws nothing on this page.
- I'm Finished! as Scripted Screen 32 (MENUID 51, `trace/finished.state`:
  the user's desktop slot 2 of 26 November, after Pit fell at Intensity
  4.9). Object 0x1403B100 (vtable 0x00CEE198), entered from the dispatcher
  at 0x00167428 (copies the frame's pad words to +0x898..+0x8A8),
  0x00167410 (the update, 0x00176754, whose input is 0x00198D2C) and
  0x0016741C. +0x24C the state: 6 the tally, 8 the choices, 9 continuing,
  0xB returning to the menu, 0x11 an intensity choice with Left/Right
  (direction 2/3 adds -5/+5), 0x12 Change Gear. +0x630 the Cursor byte,
  +0x248 bit 0x40 Change Gear offered. 0x00198D2C turns the frame's input
  into button records from +0x634 (0x24 each): keys go to
  0x001C59B8(object, record, direction), 0 up 1 down, which wraps the
  Cursor modulo 2 or 3, redraws it (0x001F7C58) and plays the move; A to
  0x001F8228(object), which in state 8 continues (9), returns (0xB) or
  opens Gear (0x12) by the Cursor; a touch record to 0x001C5D2C, which
  compares the touched element's name (`BL_B4000`..`BL_B4002`) and sets
  the Cursor, or calls A when it is already there. The generic hit test
  finds part `sel` (hash 0xFB579843) for all three; the element's first
  word is its name. Models: bottom `MenContinueBt0001` (the pot `KamaM`,
  `OyuN`, `pPlane1` its glow; the tags `kama_heart`, `heart_base`,
  `lostheart_base`; the card `base`, `exe`, `honki`, `honkido`, `Left`,
  `Right`), `Bt0004` the choices and `cursor`, `Bt0005` a plane behind,
  `PtcCmnMenuKamaMizu` the water; top `MenContinueUp0000` the backdrop,
  `Up0001` the title (`yarare`, `yarare_base`) and the score card. The
  score, hearts acquired and loot are top-pass words; the hearts lost and
  held (`-671`, `1050`) are the bottom pass's only words; "Challenging" and
  the intensity number are textures. The pot keeps its depth test
  (`DEPTH_LAYERED`), or the water covers it.
- `kiutrace` resolves save data against `KIUTRACE_DATA_DIR` (its `user/`),
  else `./user`: run from `kiu/` with `KIUTRACE_DATA_DIR=.`, or leaving a
  Vault page faults (FS error 0xC8804471 at 0x0010D128).

- Screens whose parts act on touches, not on A (Idol Toss, Treasure Hunt),
  take no click of their own: `CLICK_TOUCHES` in their MENU_SCREENS entry
  keeps them out of `menu_clickable`, so a press over a part becomes the
  touch at the pointer, as for unmapped controls.

## Screen anchors

Canonical Screen names are in `GLOSSARY.md`; this table is the only place their code anchors live. Scripted Menu rows come from `MENU_SCREENS` in `crates/zakuro-core/src/aim_mouse.rs`; `vtable` is the object's first word.

| Screen | vtable | update | outline | A / use |
| --- | --- | --- | --- | --- |
| File Select | 0x00CEC3F4 | 0x002A3EC4 | outline_file | 0x003374D0 |
| Chapter Select | 0x00CF243C | 0x002A3FCC | outline_chapter | 0x003675C0 |
| Main Menu | 0x00CFBD9C | 0x002A3F9C | outline_buttons | 0x0036F59C |
| Options | 0x00CEAE98 | 0x00224BA0 | outline_queued | 0x002FB9E0 |
| Other | 0x00CF2368 | 0x001ECB4C | outline_other | 0x002D50FC |
| Controls | 0x00CF84DC | 0x00224C18 | outline_controls | 0x003186E8 |
| Reticle/Camera | 0x00CF9B60 | 0x001B4C74 | outline_queued | 0x0029B26C |
| Subtitles | 0x00CFA034 | 0x001ECBBC | outline_subtitles | 0x002E5448 |
| Volume | 0x00CF2390 | 0x00224BD4 | outline_volume | 0x002D56CC |
| Profile | 0x00CF8E8C | 0x001ECBF4 | outline_profile | 0x002E2F4C |
| Profile Yes/No | 0x00CEC41C | 0x0016756C | outline_yes_no | 0x001C16D4 |
| SpotPass Dialog | 0x00CF8270 | 0x002A4070 | outline_dialog | 0x00314DF8 |
| Solo Hub | 0x00CFC3D0 | 0x002ECCF4 | outline_solo | 0x00370300 |
| Arms Altar | 0x00CFCA28 | 0x002A1FD8 | outline_altar | 0x00322C34 |
| Armory — Gear | 0x00CEC2B8 | 0x002B6DB8 | outline_armory | none (list input) |
| Armory — Redeem Hearts | 0x00CEFCA8 | 0x00238CBC | outline_armory | none (list input) |
| Armory — Convert to Hearts | 0x00CEEBFC | 0x001C9734 | outline_armory | none (list input) |
| Armory — Fuse Weapons | 0x00CEE148 | 0x00230B5C | outline_armory | none (list input) |
| Armory — Powers | 0x00CEC2E0 | 0x002BB14C | outline_armory | none (list input) |
| Armory — Weapons | 0x00CEE1E8 | 0x0019CDC8 | outline_armory | none (list input) |
| Armory — Categories | 0x00CEE1C0 | 0x0019BDC4 | outline_armory | none (list input) |
| Practice Range | 0x00CF0154 | 0x0023A9FC | outline_practice | 0x0030B5B4 |
| Idol Toss (Solo Hub) | 0x00CF9400 | 0x001B4D58 | outline_idol | none (click is a touch) |
| Treasure Hunt | 0x00CEEDD8 | 0x0018AF44 | outline_treasure | none (click is a touch) |
| Vault | 0x00CF8248 | 0x00224B80 | outline_vault | 0x00345FDC |
| Idol Toss (Vault) | 0x00CF9400 | 0x001B4D4C | outline_idol | none (click is a touch) |
| Idols (Vault) | 0x00CF93D8 | 0x001B4D70 | outline_none | none (click is a touch) |
| Power Portrait (Vault) | 0x00CF9388 | 0x0018AEB8 | outline_none | none (click is a touch) |
| Control Configuration | in-game Options page 5 | 0x00A0ACF0 | none | drags what it holds |
| Pause | object at ctx+0x243C | 0x0060DC7C input | pause options page at +0x678 | touch: 0x00A0867C main page, 0x00A06188 Options |
| Retreat Dialog | dialog object | 0x007226C4 input | picked button at +0x294 | touch began now |
| Music Gallery | 0x00CFB010 | 0x001B4D28 (0x001B4CF8 beside it) | outline_none | none (click is a touch); wheel 0x002576C4 |
| Fiend's Cauldron | pot task 0x00CF9AEC | 0x00251624, 0x00251C40 | cursor class 0x00CEE170 | touch |

## The Fiend's Cauldron

States: `trace/s10.state` (your 9.state of 29 Oct, the bar), `s11` chapter
select just before it, `s12` the bar, `s13` just after Move Out (your 1-3
of 29 Oct, 19:06).

- Its 2D is not the battle UI's: nothing goes through the sprite batch
  flush (0x0092F408) or a 2D pass start (0x0092E4F8) but the dialog
  context's corner icon. It is drawn by the scripted layout system.
- Bottom screen boxes, from a screenshot (bottom pixels): "Try This?" tag
  y 0..12 above the bar, bar x 22..322 y 13..30, the skull dial y 40..80
  sliding along the bar with the value, pan and pot x 70..250 y 75..190,
  the bet counter x 218..310 y 143..170, Back x 10..45 y 205..238, Move Out
  x 60..250 y 185..240. The top screen's marker stem meets the bar at the
  same value 40 px to the right (top x = bottom x + 40), as for the pause
  menu.
- 0x0067E468 (vtable 0x00D00248, +0x10) binds a parameter table of the
  screen's parts by name (startBody_ "GO" = Move Out, returnBody_ "return"
  = Back, level_bar_ "Level_Bar", saturn_pot_ "Saturn_Pot", go_uranai_,
  saturn_dish_, ...): an object at 0x14B91158, nothing calls into it per
  frame. Animation entries naming the parts (vtables 0x00CFC4DC,
  0x00CEC7D0) sit at 0x14914668.. with an owner 0x14050A50, also not used
  per frame.
- Per frame, the screen runs as tasks from the task loop (lr 0x00417680).
  Only here, against states 1-9 (`ran` in the harness): tasks with vtables
  0x00CEE170, 0x00CF7344, 0x00CF9310, 0x00CF9338, 0x00CF9AEC, 0x00CF9FE4,
  0x00CFA00C, 0x00CFA330 (objects 0x14051270, 0x1406A950, 0x1406C358,
  0x14063858, 0x14045F68, 0x14051C30, 0x1404B0A8, 0x140554D8). Which of
  them are the cauldron's and which any menu between chapters has is
  still to tell, with a state on another menu (chapter select).
- Telling it's shown (the fork's `AimMouse::cauldron_shown`): the pot's
  task (vtable 0x00CF9AEC, 0x14045DB0 in s12) runs 0x00251624 every frame
  while the bar is up, and 0x00251C40 while it pours after Move Out (its
  update pointer moves on); neither runs on chapter select, after the
  pour (a black fade, then the battle loads) or in battle (states 1-9,
  11). Checked with the harness's `shown`: on in 10, 12, 13, off in 11, 4
  and 5, on for about 90 frames of the pour from 13, then off.
- While pouring, the pan lifts to the top of the bottom screen (y 10..70)
  and the bet counter with it; the bar is gone and the top screen fades.
- The loop at 0x00A35750..0x00A35C1C, which draws through the 3D renderer
  (0x00F2DC9C) with a projection for the top (0x00DB72D0, once for each
  eye at x +-18.3) or the bottom (0x00DB7290), draws only the text lines
  ("fnt_%02d"): with its draws (0x00909ACC at 0x00A35B00, 0x00A35BC8)
  skipped, only the hint line is gone. Everything else is models in the
  scene, below.
- Tried and dropped: composing the window from crops of the two screens'
  pictures in the presenter. It works but looks pasted together (cut
  edges, boxes of the bottom screen's background).

How the screens are drawn (all from `trace/s12.state`):

- A frame renders render passes (vtable 0x00D16058, run by 0x00BA9E14):
  "PreRenderPass", "TopRenderPass", "BottomRenderPass", each a list of
  drawings at +0x40, +0x50 how many, the screen at +0x58 (-1, 0 top, 1
  bottom), started by 0x009167C0 (0x00916588 picks the buffer: 0 the left
  eye, 1 the bottom, 2 the right eye). Top and bottom draw the same scene
  (0x149A6378) with different cameras.
- The scene: cameras by screen from +0xC8 (0x00E14BEC top, 0x00E14DCC
  bottom, both perspective lenses), layers 0x28 bytes each from +0xEC,
  each with a list (+4) of models at +0x18..+0x1C. A model (vtable
  0x00D14AF4) has its CGFX model (CMDL) at +8, its runtime meshes after
  it (0x88 each), and its mesh nodes' visibility at +0x17C (8 bytes each,
  shown at +4), in the CMDL's +0xD0 dictionary's order. 0x008F5FB4(model,
  mesh) is the visibility test; the CMDL's own flags are not read.
- The top's drawing (vtable 0x00CEF1A0, 0x0072A034): 0x00727804 sets the
  viewport from +0x44 (x, y, w, h, the buffer turned: x and y count from
  the screen's right and bottom) and the camera, then 0x00727C24 draws
  layers 0xB..0xE, each the right eye, the left eye, then its text
  (0x00718120 at 0x00727F10; the hint is layer 0xB's). Layer 0xB: the
  picture, one model `MenBetheartUp0000` (nodes: polySurface45 the dark
  frame around the board and the hearts' box, polySurface51 the shading,
  polySurface47 the intensity panel), the hearts' number and icon.
- The bottom's drawing (vtable 0x00CF6D6C, 0x007C8ECC): the viewport, the
  bottom camera, layers 0xF..0x12 when +0x5D is set (loop ends at
  0x007C91C4), then the bottom 2D. Layer 0xF: `MenBetHeartBt0003` pot,
  `Bt0004` pan and hearts bet, `Bt0002` bar and dial, `Bt0005` "Try
  This?", `Bt0006` crown, `Bt9999` Back, `Bt0010` the ring background,
  `Bt0007` glow, two particle models; layer 0x12: `Bt0000` Move Out
  (nodes `button`, `cursor`, the red outline).
- A camera's projection is kept at +0x6C while bit 2 of +8 is set: its
  first row gives the view up the screen, the second across it from the
  right. Scaling and shifting them shows a part of the screen in the
  viewport. The top's stereo camera (0x00916234) rebuilds each eye from
  it and swaps where the shifts land (see `cropped_projection`).
- Mirroring a model by the projection turns its triangles' winding, and
  the materials' face culling (GPU register 0x40, `00010040` after the
  value in the CMDL's commands) then drops them.
- The pot task's +0x6C is the intensity (float). The dial on the bottom
  screen is at x 33 + 28.3 per 1; the top's panel slides under the board,
  its middle at x 64 + 30 per 1.
- The cursor (what the arrow keys light): a task, vtable 0x00CEE170,
  updated by 0x0027B100. It names what is lit at +0xD8 (hash, string):
  `Level_Bar` 0x53D3F0F1, `GO` 0xCD94A288, `return` 0x928BEAA4. Up and
  down go between the dial and Move Out, Back to the dial; left and right
  between Move Out and Back, and move the dial when it is lit. A key
  lights another with 0x003062F0(cursor, name), 0x00305D44(cursor, 1),
  then +0x191 |= 0x10; done before the key handling (at the update's
  entry) the old one stays lit, done at 0x0027BBA0 (after it) it works.
- Move Out acts on the press, not the release, and grows when lit.
- Your cauldron states were saved with the 16:9 widening in both lenses
  (aspect 1.7778 and 1.4222, the game's are 1.6667 and 1.3333): harness
  scripts write the game's back after loading.
- "Not enough hearts": the bar model `MenBetHeartBt0002`'s `noheart` node
  (shown while the bet costs more than there is) and one text line drawn
  by the bottom pass's text call (0x007C912C, through the font hook at
  0x00A36FA4). The text's anchor is projected through whatever camera
  crop a replay uses, so before the fix it showed up in Rest's and Move
  Out's boxes. It is now drawn only with the dial.
  Windows release rebuilt as `dist/zakuro-kiu-mouse.exe`, SHA-256
  `06c6d27c7c16c68d520aebc1c5eddfb7f782b8090a19ce07a580f790c38fd098`; the
  previous build is `dist/zakuro-kiu-mouse-before-cauldron-tag.exe`.
- Top camera crops (`cropped_projection`, top): the stereo submit moves
  each projection row's shift, as written, onto the other axis. Shifts
  were therefore wrong whenever the source window was not the full height
  (vertical) or the screen was widened (horizontal): the panel lost its
  rounded bottom and drifted with the window's aspect. Each middle is now
  scaled by its own row's share over the other's. Checked with crops of
  the heart icon at 16:9 and 21:9 (`trace/s12.state`, lens aspects reset
  with `poke 0xE14BC8 1.6666666` / `poke 0xE14DA8 1.3333334`, since the
  state was saved widened): every box within 1 px of the expected one.
  The widening a crop divides by is now read from the camera's own lens.
  The 55 save states in `trace/` give identical top screens with the old
  and new top crop, so the Scripted Menus' top crops are unchanged.
  The default panel window is now the whole panel, `[-6, 170, 140, 72]`.
  Windows release rebuilt as `dist/zakuro-kiu-mouse.exe`, SHA-256
  `068a04db22ddedfed77e88aef11e63e08c043961d221373822cbf95445205126`; the
  previous build is `dist/zakuro-kiu-mouse-before-crop-shifts.exe`.
- Cauldron parts are no longer cropped: each is drawn through the whole
  top screen with its camera moving and scaling it (`Placement::whole`),
  isolated by models and, for the shared bar model `MenBetHeartBt0002`, by
  mesh node (rendered one at a time: `base` the bar, `num` its numbers,
  `ber` the dial and its stem, `cursor` its lit outline, `noheart` the
  tag). The board keeps its window, the mask its hidden frame gave: without
  it the strip's neighbouring boards show. Windows release rebuilt as
  `dist/zakuro-kiu-mouse.exe`, SHA-256
  `37fde4aa7345bc6aadeed34fc62f9536c1027daa02579eae9cdd33ed00ff27b2`; the
  previous build is `dist/zakuro-kiu-mouse-before-uncropped.exe`.
- The hint line ("Bet hearts to…") never went through the font hook the
  old 0.7 scaling sat in: it is drawn by the text loop at 0x00A35750,
  whose camera calls (0x00A35AF4, 0x00A35BBC, 0x0090A5B4 with the
  projection in r1, 0x00DB72D0 for the top) take a placement as the
  dialog's words do. It is now the ninth Cauldron part, Hint, placed
  there (`cauldron_hint`). The flag marking layer 0xB's text was being
  cleared when the game came back into `TOP_TEXT` after its viewport
  call; it is now set on the first entry only. Windows release rebuilt as
  `dist/zakuro-kiu-mouse.exe`, SHA-256
  `d9a5ada9476db4faef1ecec888502c53bd66921826d856332313b4d1ee723a5b`; the
  previous build is `dist/zakuro-kiu-mouse-before-hint.exe`.
- Menu editor: the arrow keys nudge the selection (1 pixel, 10 with
  Shift) while no text field is focused and no drag is active. Dragging
  prefers any already-selected item under the press over a covering one,
  so an item picked from the list pane can be dragged without moving what
  covers it. Windows release rebuilt as `dist/zakuro-kiu-mouse.exe`,
  SHA-256
  `bc9194fbfb58c5d844710a0563a407a6ac4d1771d237e8dd62a013b895fdf7b7`; the
  previous build is `dist/zakuro-kiu-mouse-before-nudge.exe`.

## Weapon effects: geometry shader mode 2

Reported with missing Sagittarius Bow and orbital effects and repeated
`geometry shader mode 2 is not implemented` warnings. In Zakuro's
`zakuro-gpu/src/raster.rs`, `geometry_stage` returned no vertices for every
nonzero mode, dropping those draws entirely.

Mode 2 is fixed-primitive input through float uniforms. Register 0x252
holds the mode in bits 0–7, vertex count minus one in bits 8–11, attribute
stride minus one in bits 12–15, and starting uniform index in bits 16–23.
Each complete group of vertex shader outputs fills that uniform range
and invokes the geometry shader. This differs from mode 0, which fills
input registers. Semantics cross-checked against Azahar's
[pipeline registers](https://github.com/azahar-emu/azahar/blob/master/src/video_core/pica/regs_pipeline.h)
and [geometry pipeline](https://github.com/azahar-emu/azahar/blob/master/src/video_core/pica/geometry_pipeline.cpp).

Implemented that path with bounds/stride validation and b15 set after each
invocation within the draw. A rendering regression sends three vertices
with two attributes each to c4–c9, twice with different colors, and checks
the final framebuffer. Both that test and the existing point-mode test
pass. The full Vulkan GPU suite passed 178 tests, with 2 existing benchmarks
ignored. Actual Sagittarius Bow/orbital effects still need an in-game check.

Windows release rebuilt as `dist/zakuro-kiu-mouse.exe`, SHA-256
`dcaa63994cfec8b4b4c9f02e4f1aba02b17d2a57065a0705003d418eedeaea09`.
The previous build is `dist/zakuro-kiu-mouse-before-geometry.exe`.

Follow-up (28 November): a bow's charged shot in Chapter 8 drew as
separate blue-and-pink segments with gaps. The trail's geometry shader
builds a strip across invocations: each one completes a triangle from
the two vertices the previous invocation emitted, with b15 saying it is
not the first. `fixed_geometry_stage` started every invocation with a
fresh emitter and reset temporaries, so the joining triangles were lost.
Now the emitter, temporaries and outputs last the whole draw, and b15 is
cleared at its start, as in Azahar's `GeometryPipeline`. Both renderers
draw the trail unbroken from the user's state 2.

## Scripted menus on the top screen

The top drawing's common entry after its profiling scope is `0x0072A050`;
`0x0072A0B4` joins its normal and special scene paths. Hooking only
`0x0072A09C` misses subtitles and several other pages. `aim_mouse/menu_top.rs`
uses that common pair to place the native top information, then replay the
bottom's model groups. Original model order determines overlay order, so a
selected hub button keeps its native foreground position. Lists and boards
use one transform, shared with the pointer inverse. Inverse coordinates snap
within 0.0001 of an integer before touch conversion, avoiding a row changing
from 84 to 83 through floating-point roundoff.

During menu entrance animations, hub models can appear before the menu's
input-update hook starts. The renderer recognizes the Solo, main, Arms Altar,
Practice Range, Vault and Options hub models during that interval and uses
their normal layout; input remains disabled until the menu update identifies
its owner. In the main-to-Solo trace, Solo models first appeared 21 frames
before its input update.

The existing bottom drawing stop at `0x007C91C4` avoids replaying native
bottom 2D/scenery. Individual hub controls use model-name allowlists; their
labels are baked into their meshes. Dense pages keep native text and controls
together. The text scissor call at `0x009164A8` and return at `0x00916580`
map clipping through the same transform. Font calls in `0x00A36E64`'s
function temporarily shrink the Cauldron's hint font and restore it afterward.

PICA registers `0x65..0x67` provide include scissoring. The GPU previously
ignored it; include rectangles now intersect the existing raster bounds for
both software and Vulkan. A shifted/oversized viewport must not enlarge the
framebuffer's tile stride: framebuffer dimensions remain authoritative.
Regression tests cover clip color/depth writes and offset viewport rendering.

Drawing dense bottom lists twice overflowed the game's command allocation;
only the left-eye replay is made. The 3D is always off now, so there is no
stereo fallback any more. The Cauldron's
existing drawing path remains separate. `ZAKURO_MENUS_TOP=0` disables this
feature without changing console state or the save-state format.

Headless captures: `trace/one-screen/{native,wide,ultra,narrow}/`. There are
29 scripted layouts plus the camera and generic dialog using existing pause
rendering. Tests include native/top hover, activation, keyboard handoff,
weapon/power scrolling, sliders, and held power dragging. Windows pointer
acceptance is still manual.

The final native/top input comparison matched all 112 recorded state words
and all 21 accepted clicks. The held power drag initially differed because
the fixed two-vblank initial touch could be missed during a replay. Keeping
that initial pixel through the measured drawing interval fixes pickup;
the resulting dropped-board screenshot is now byte-identical to native
input. Core tests cover that interval and exact native-pixel round trips.
The final core mouse suite passes 32 tests; the GPU suite passes 181 tests
with two existing benchmarks ignored. High-resolution Vulkan captures of
Solo, fusion, powers and a dialog are in `dist/one-screen-menu-screenshots/`.

Windows release rebuilt as `dist/zakuro-kiu-mouse.exe`, SHA-256
`4b61ca0642451256c3aa8378bd189693b6c6f1d6bf55d02c3f54ac48bfe089be`.
The previous executable is `dist/zakuro-kiu-mouse-before-one-screen-menus.exe`.
Screenshot gallery: `dist/one-screen-menu-screenshots/index.html`.

Validation limit: a single Vulkan process capturing Solo and then loading
fusion stalled during the second warmup. Fresh processes captured each of
Solo, fusion, powers and the dialog successfully at 3x. The four full layout
matrices and native/top input comparisons completed with software rendering.
Repeated state loading after high-resolution Vulkan rendering needs follow-up;
it is not covered by the passing single-state captures.

## Solo hub button collisions in the resized layout

The interactive buttons use their own 2D rigid-body system, not just the
menu hit-test triangles. `0x00D48E70` points to its body list (`+0xCC` next).
Each body points to its layout part at `+0x50` (part name at `+0x24`) and
native element at `+0x54`. Position is `+0x74`, vertices are linked from
`+0x58` (`+0x48` next, previous/current world points at `+0x1C/+0x28`),
and drag/spring joints are linked from `+0x64` (`+0x6C` next, world anchor
at `+0x58`). Restoring the joint anchors matters when borrowing coordinates.

`0x002F0770` resolves body pairs. Its calls at `0x002A3374/0x002A3470`
now borrow a common canvas coordinate space and restore native coordinates
on return, preserving solver changes. The common uniform scale cancels,
so each body needs the translation from its displayed placement divided by
that scale. The wall solver call at `0x002A34C8` receives expanded bounds.
The solver itself stays recompiled.

The drag joint is input-owner `+0x600`, selected body `+0x5FC`, target at
`+0x5D8`. Its old screen-to-world conversion and touch event filtering stop
long PC drags at the original screen. Touch callbacks and the physics update
(`0x0025EF84`, after its register push) maintain the virtual target from the
host pointer, with the physical HID touch kept in its valid 320x240 range.
This is scoped to Solo while one-screen menus are enabled.

Validation: a short Practice Range drag leaves the distant Arms Altar body
at x=9; a drag reaching its visible location moves it to approximately
x=12.33. The long drag reaches native target x=52.19, beyond the old screen,
and both contact and no-contact cases use physical host-pixel paths.

## Chapter select scene separation

Chapter select (menu index 1) keeps its native top scenery at full-window
size. `MenStageselectUp0000` contains both scenery and the chapter artwork:
`NL_U0000` is the backdrop, `PN_U0000`/`PN_U0001` the corner decorations,
and `PN_U0002` the chapter picture. `MenStageselectUp0001` supplies the
completion badges. Replay the picture, badges and top text proportionally
at the top, with scenery and its text pass omitted from that replay.

The bottom overlay retains `MenStageselectBt0000` (chapter thumbnails),
`Bt0002` (scrollbar), `Bt0003` (difficulty controls), `Bt0004` (completion
marks), and `Bt9999` (Back). Hide `Bt0000`'s `NN_B0000` mesh as well as
`Bt0001`; otherwise a white bottom-screen panel follows the controls.
The native chapter scrolling clips remain mapped with the control group;
background and details do not accept input. All visibility/material edits
are restored before native bottom rendering.

Chapter hover must preserve its last completed native hit until the host
pointer moves. The list scrolls when a thumbnail is outlined; repeatedly
refreshing the same hit every frame invalidated `menu_looked` at the time a
click arrived. The chapter-specific refresh exception preserves the native
menu's selection and leaves animated hub-model hit refreshes unchanged.

Checked headless on `trace/s11.state` at 5:3, 16:9 and 21:9
(`trace/chapter-layout-verify.txt`): the second thumbnail is outlined and the
list scrolled to it, Back takes the return hash `9A07E025`, and a click at
`mfrom 140 60`, inside the chapter picture, is taken and opens the Fiend's
Cauldron (`trace/chapter-click-verify.txt`).

Windows release rebuilt as `dist/zakuro-kiu-mouse.exe`, SHA-256
`072a802ccb0308459c6112b4580a16e5c19f4a7d97e3a7aad892fa9e643f7756`,
and copied to `%USERPROFILE%\Downloads\zakuro-kiu\zakuro-kiu.exe`.
The previous executable is `dist/zakuro-kiu-mouse-before-chapter-layout.exe`.
Manual Windows testing remains.

Entrance: while chapter select slides in, its update has not run yet, so
`menu_top::scene` found it only by model name. `MenStageselect*` fell to the
generic native fallback (kind 8): for about 20 frames after A on the Solo
hub, the top showed the two native screens side by side over black, then
snapped to the layout. `MenStageselectBt` now maps to index 1 the way
`MenSelfileBt` maps to File Select, so the slide-in plays inside the final
layout from its first frame (Solo hub from `trace/s11.state` + B, then A,
shot every 3 frames).
Windows release rebuilt as `dist/zakuro-kiu-mouse.exe`, SHA-256
`cba7c34a0c1116df7df93c20eb62abdd27e298b9af8c6cae0ed7fec53996ec58`; the
previous build is `dist/zakuro-kiu-mouse-before-chapter-entry.exe`.

## Chapter Select List as one row

The List (`MenStageselectBt0000`) is one model with a skeleton: model
`+0x22C` is the skeleton, its `+8` the CGFX SOBJ, whose bone DICT
(`SOBJ+0x1C`, relative) names the bones in the order of the world matrices
at skeleton `+0x40` (3x4, 48 bytes; locals at `+0x20`, 4x4 worlds at
`+0x30`). Bone 0 is the root, 1 `ML_B0000`, 2 `ML_B0001`, and so on, with
`ML_B0009_0/_1` and `ML_B0023_0/_1` as children. Translation is `+0xC`
(across) and `+0x1C` (up): each chapter is 8 units further along, the root
at -8 per chapter outlined, and the zig-zag is 6.4 / -2.6. Measured against
bottom-screen captures, a bone at (x, y) is drawn centred at
(163.75 + 8.75x, 123.9 - 10.22y). The game recomputes these every update,
so writes to them never reach a draw. Every open chapter's node stays shown
wherever it is scrolled; only the native List window cuts them.

The laurels are one `MenStageselectBt0004` model per chapter, each with its
world matrix at model `+0x8C` (translation `+0x98`, `+0xA8`) placed on its
chapter (uncleared ones at y 100). `MenStageselectBt0003` is the red cursor,
kept on the outlined chapter. The chapter object (0x14040DA8 in
`trace/chapters-many.state`) keeps the scroll target at `+0x178` (-8 per
chapter).

Each open chapter is a Row Part: its source is 144x90 around its bone's
centre, read every frame, and its slot is in one band above Back. A Row
replays only its own `ML_B` node, its own laurel and, when outlined, the
cursor, and no scissor at all: a cut to the slot cropped the laurel (which
overhangs the thumbnail's left edge) and the cursor, and the native List
window hides chapters scrolled off its screen. Rows skip the bottom text
pass (chapter labels are in the thumbnail textures); uncut, it drew the Gear
hint enlarged across the screen once per Row.
Replaying the whole List in every Row blacked out the frame by the fourth
Row (the drawing-buffer limit seen on Armory). The editor layers before the
Rows are cut from the two screens' drawings (`CHAPTER_LAYERS`): Title,
Picture and Stats from the top (the rainbow band, rule and grey board behind
them are the backdrop pass), Back and the Gear Hint strip from the bottom;
the native thumbnails, laurels and scrollbar are not drawn in them. Their
defaults reproduce the earlier whole-screen placement exactly. Layout files
saved before the split index Chapter Select's layers differently and need
re-editing. Hovering a Row picks its chapter by `PICK_CHAPTER` directly (the
native hit test cannot reach a chapter scrolled off the bottom screen);
native thumbnail hits are ignored. The wheel moves only the row's own scroll.

Checked headless on `trace/chapters-many.state`: at 16:9 all five chapters in
one row with laurels and the cursor on Chapter 5; `mhover 112.5 190` outlines
Chapter 2 (`+0x12C` = 1) and the details follow without the row moving; the
click is taken and opens the Fiend's Cauldron. At 1:1 two Rows fit:
Chapters 4–5 shown, `wheel -5` shows 1–2 with the Outline still on 5, and
LEFT outlines 4 and pulls the view to 3–4.

## Button prompts in the stand-in system font

Hint strips and dialogs write the console's button symbols as Private Use
characters of the shared system font: `U+E000` A, `E001` B, `E002` X,
`E003` Y, `E004/E005` L/R, `E006` +Control Pad, `E052..E055` L/R/ZL/ZR,
`E073` HOME, `E077` Circle Pad, `E079..E07E` pad directions. French text
also uses `E068..E06A` for the ordinal superscripts "er", "re", "e". Seen in
the game's data: `"\uE000 OK   \uE001 Cancel"`, `"\uE052/\uE053: Rotate"`,
`"\uE073HOME"`, and file select's `\uE073HOME / go to HOME Menu` strip.

Without a dump, Zakuro's generated stand-in font (`services/shared_font.rs`)
had only JIS, Latin and punctuation, so every one of those characters
missed its CMAP lookup and the prompt lost its button. The stand-in now
draws them (`services/prompts.rs`), each button as a `Label` set through
`System::set_prompts`: the console's look, a keycap, a mouse button, or a
controller's button (Xbox letters, or PlayStation shapes by controller
name). The frontend picks labels from the last-used device and current
bindings, and redraws on rebinding or device switch. A redraw rewrites the
mapped block in place, only when its headers match a fresh build, so a
dumped font or an older state's differently-sized stand-in is left alone.
Symbol advance is fixed at 24 so already laid-out lines stay valid.

Validation: fresh boot to file select shows the HOME symbol with the
stand-in, matching the dump's placement; loading that state then switching
to keyboard labels showed an `Esc` keycap in the same strip two frames later.

Windows release rebuilt as `dist/zakuro-kiu-mouse.exe`, SHA-256
`442ba2bdf5e0c8cb41f1952fe21ead02ef4739800ecb5de109d5818632ad5e75`.
The previous executable is `dist/zakuro-kiu-mouse-before-prompts.exe`.

## Resizing on a placed menu froze the old width's projection

Widening the window on Chapter Select (or any Screen whose parts are drawn
through a placed camera) left the top screen's 3D at the old width: the
backdrop, picture and title stretched past their Placements and were cut by
their scissors. Entering the Screen at the final width was fine.

The top camera (`0x00E14BEC`, lens `0x00E14BB4`) caches its projection at
`camera+0x6C`; bit 2 of `camera+8` marks it built. On a placed menu a
placed projection is in the camera whenever the getter `0x003901C4` runs
(the game's own pass is placed through `menu_top.native`, parts through
replays), so the game's matrix lives only in the copies kept for
`put_back`. A width change makes `widen_view` write the lens aspect and
clear bit 2; the game rebuilds `+0x6C` for the new width, then `put_back`
writes the kept old-width matrix over it. Bit 2 stays set and the lens
aspect matches what was written, so nothing rebuilds it again.

`crop_camera` now records each placed projection, and `put_back` leaves one
the game has since replaced. Deferring the lens change until no projection
is placed does not work: on these Screens one always is.

Validation: `trace/chapters-many.state`, `wide` 1.78→3.03, 3.03→1.78 and
1.0→2.33 each leave the lens following the width and `+0x6C` built from it
(before: built for the old width). Entering from `trace/solo.state` at 16:9
then widening to 3.03 now draws the title, picture and backdrop as an entry
at 3.03 does. Regression test
`a_projection_rebuilt_for_a_new_width_is_not_put_back_over`.

The previous executable is `dist/zakuro-kiu-mouse-before-resize-projection.exe`.

## Chapter Select's cuts were measured from a squeezed picture

Even entered at the window's width, Chapter Select cut the picture's torn
left edge, the tip of the Back arrow and Chapter 1's card. The Title,
Picture and Stats are not separate assets: each part replays the whole top
drawing (`MenStageselectUp0000` without its `PN_U0002` background, plus the
font text) and its `CHAPTER_LAYERS` rectangle is what keeps it from showing
the others. Back is a rectangle of the bottom drawing. Rows draw only their
thumbnail's nodes, unclipped, from a source centred on its bone (now `ListLens`).

Those rectangles and `chapter_center`'s scale were measured from renders
whose lenses were already widened: a state saved at one width and loaded in
a fresh process makes `widen_view` take the widened aspect as the game's own
(`trace/chapters-many.state` gives the top lens 1.90 rather than 5:3). The
art there is narrower than it really is, so its true extent overran its
rectangle, and the Rows' sources sat beside their art.

From a clean render (entered from `trace/solo.state` by navigation at 5:3):
picture x 57.7–355, Back arrow x 7–48, and the List's cards at x
`160.7 + 9.68 × bone x` (Chapter 1/2/3 at −1.0, 76.4, 153.9 for bones
−16.7, −8.7, −0.7), not `163.75 + 8.75 × x`. The top parts are now full-width
bands (Title y 18–66, Picture 66–166, Stats 166–240) and Back reaches x 0;
`cut` keeps each part's art where it was, so only the window grows.

Validation: a placed 5:3 render from that clean state, with the picture's
left border, the arrow's tip and Chapter 1's frame each found where the
clean art puts them; red with the old constants (picture border missing,
arrow from its box edge at 131.3, Chapter 1 from x 0), green after. At 3.03
with cleared Chapter 2 selected, its laurels, the picture, the three cards
and Back are whole.

Loading a state saved at another width still compounds the widening; not
fixed here.

Windows release rebuilt as `dist/zakuro-kiu-mouse.exe`, SHA-256
`3cbce89304341a358a1d3144f4a75a6565860cba24d591368376922911a6d05e`.
The previous executable is `dist/zakuro-kiu-mouse-before-resize-projection.exe`.

## Chapter Select Rows slid as the game scrolled its List

Hovering a Row picks its chapter, and the game then glides its own (hidden)
List to it, the root bone 8 units per chapter. Each Row's source follows its
bone, so the art should stay put in its slot, but `chapter_center`'s fixed
`160.7 + 9.68 × x` was not where a Row's placed drawing puts a bone: the art
slid 1.2 native top pixels per chapter scrolled (5 across Chapters 1–5 on
`states/5.state`, about 25 at 1080p), back and forth with every hover.

The bottom camera (`scene + SCENE_CAMERAS + screen × 4`) has its 3x4 view
at `+0x3C` (here only z − 40) and its projection at `+0x6C`, turned like
the top's: row 0 goes up the screen (3.33 × y), row 1 across from the right
(−2.051 × x, already widened). A Row's drawing goes through
`cropped_projection`, which undoes the lens's widening (`lens_widen`, 1.218
here), so a bone draws at `160 + 9.99 × x`. `ListLens` now reads the camera
each frame, before any Row crops it, and projects bones and laurels through
it. Rows at every outlined chapter and every frame of the game's glide are
then still within 0.01 px. There was no frame lag; the scale was all of it.

The wheel scrolled whole Rows, so each notch jumped. The row's scroll is now
fractional: the wheel and keys set a target and the shown scroll eases 30%
of the way each frame, so a Row glides about 10 frames. A Row part-way in at
either end is placed too, and every Row that starts inside the window is
shown: at 16:9 five fit whole and the sixth peeks in at the right edge. A chapter outlined by hovering its Row no longer
pulls the row, so a half-shown Row does not slide out from under the mouse.

## Native Options inventory (settings plan, slice 1)

Screenshots of the saved states with `menutop 0` (13 Nov), bottom screen:

| State | Screen | Controls |
| --- | --- | --- |
| `s15` | Options | Controls, Volume, Other, Back (artwork labels) |
| `s16` | Other | Profile, Subtitles, SpotPass On/Off |
| `s17` | Controls | Control Configuration, Reticle/Camera, More Controls |
| `s18` | Volume | Music, SFX, Voice sliders, To Music Gallery |
| `s19` / `s25` | Profile / Profile Yes/No | Player name and birthday |
| `s20` | Subtitles (Pause, in battle) | Upper, Lower, Off |
| `s21` | Reticle/Camera | Air Battle, Land Battle |
| `s22` | Control Configuration | "Step 1: Choose how to move Pit": Circle Pad (Default), and a second scheme drawn as `????` |
| `s23` | More Controls | Guide Arrow, Shot Homing, Aim Assist, Autofire (On/Off), Try It! |
| `s26` | Reticle/Camera — Air Battle (Pause) | speed Slow–Fast, Stop Quickly–Slowly, Invert Vertical Movement, Invert Vertical, Invert Horizontal, OK |
| `s27` | SpotPass Dialog | No, Yes |

So the game already owns vertical/horizontal inversion, aim assist, autofire
and the movement scheme; PC Preferences must not duplicate them. The
Options main page's category labels are artwork in their models, and so
are the Row labels on Other, Controls and More Controls (texture atlases;
see "Native text for new Controls" and "More Controls as a template
Screen" below). Only Control Configuration and the Air Battle page draw
their Row text with the system font (`Step 1: …`, `Invert Vertical
Movement`). Adding a category or a Row to an artwork-labelled page
therefore needs new label artwork or a font-drawn label over a cloned
button model; adding a Row to a font-labelled page needs the page's
string source.

Open questions recorded before any new native Control is built:

- Answered 19 Nov: the Air/Land Battle speed and Invert Horizontal reach
  the stylus only. Measured on `s8` (land, camera yaw from the matrix at
  `0x141F8AEC`) and `s5` (air, reticle x at aim `+0xA4`), poking the save
  fields `0x00EF9790` (Land horizontal speed), `0x00EF9798` (Air speed) and
  the flags byte `0x00EF97AC` (0x41 as saved): a stylus drag turned 9°,
  33° and 80° at Land speed -1, 0 and 1 and moved the air reticle 30, 60
  and 120 pixels; Invert Horizontal reversed it in both. The mouse (the
  `0x00B12218` return) turned 14.76° and moved 12 pixels in every case, and
  the right stick was unchanged too. The battle reads the save fields
  themselves; the copies at the singleton's `+0x50..+0x64` read 0 in battle.
  Vertical inversion and Stop were not measured.
- Control Configuration (answered 19 Nov, driven through the page from a
  Practice Range Land Battle's Pause → Options): Step 1 picks how Pit
  moves, Circle Pad (Default) or the face buttons (the `????` is their
  glyphs); the face buttons lead to Step 2, how the reticle moves (Touch
  Screen (Default), +Control Pad, Circle Pad), and Step 3, a button layout
  with Reset, Try It! and OK. Its default for the face buttons: L Align
  Camera, R Attack, Circle Pad up Change View and left, right and down
  Attack, +Control Pad up Attack, left and right Select Powers, down Use
  Power, A B X Y Move. OK writes flags bit 0 (`0x00EF97AC`, 1 Circle Pad,
  0 face buttons) and applies it at once; poking the bit alone, even before
  a battle starts, changes nothing. With the face buttons chosen, a held
  Circle Pad moved Pit 0 units in 30 frames (9.9 before) and A, B and Y
  moved him 33: the Action Bindings' Move, Attack (L) and Change View (X)
  no longer do what they say.
- How the scheme is applied, and the port's hold on it (19 Nov):
  `0x002EEF10(controls)` reads the save's two choices and table and writes
  the live mapping into the controls object (the global `*0x0029BCAC` =
  `0x00D636E4`, holding `0x00EF9ED0`; mapping at `+0x3208..+0x35D8`). Both
  pages' OK call it, as does `0x002BD154` (File Select's, probably at a
  book's load; not seen headless, the load stalls). Pit takes the mapping
  at a battle's start or a resume from Pause, not mid-battle. Step 1 in
  Pause is Options page 3, its card the Pause cursor `+0x67C` (1 Circle
  Pad, 2 face buttons); Step 2 is page 4 and the button layout page 5. The
  main menu's Step 1 picks with `0x0021C86C(page, card)`, the card at page
  `+0x7B`. With the Circle Pad, Step 2 offers Touch Screen, +Control Pad
  and the face buttons for the reticle. The port (`circle_pad_only`) makes
  the save the Circle Pad's and the touch screen's at `0x002EEF10`'s
  entry, puts the Pause cursor back to 1 on page 3, picks card 0 at
  `0x0021C86C`, and in a battle has the input fold `0x00A4245C` call
  `0x002EEF10` once for a save still on another scheme (effective from the
  next resume). Checked in the 0.2.30 probe: two taps or Right on the face
  buttons card leave Step 1 on the Circle Pad in both pages; face buttons
  chosen with the hold off and OK pressed with it on gives a Circle Pad
  that moves Pit 9.9 units; a face buttons battle moves after a resume.
- The `????` scheme label: a glyph missing from the stand-in font or the
  game's own text. Darkshade's patch extends this page (Step 1 movement,
  Step 2 aim source) and ships RomFS assets for it.
- Where Pause's Options (battle UI code, `ctx+0x243C`, pages above) and
  the Scripted Menu Options get their Row strings.

Darkshade base patch (USA v172, Emulator package) against our hooks,
measured 13 Nov by comparing every `0x00xxxxxx` address in
`aim_mouse*.rs` with the patched `exefs/code.bin`: of 344 referenced
addresses in the code image, 3 differ, each one word turned into a branch
to the patch's code past the original image (code.bin 12,992,512 →
15,032,320 bytes, 25,198 bytes changed in the original range):

| Address | Our use | Original | Patched |
| --- | --- | --- | --- |
| `0x003901C4` | `PROJECTION`, projection getter entry | `e92d4030` push | `ea26947d` b |
| `0x0060D68C` | Pause `ToTop` place | `e2845a03` | `ea1c9f32` b |
| `0x006D2ED4` | `BEFORE_CAMERA_TURN`, the `bl 0x006D2ABC` | `ebfffef8` | `eb21b449` bl |

None of the five 60 FPS IPS words are patched. The package's RomFS is
`us/0.arc` and 56 stage `.zrc` files. Zakuro already lays a mod's
`code.bin`/`exheader.bin`/RomFS (`zakuro-core/src/mods.rs`), but refuses a
recompiled library built from the unmodified code when a mod changes it.

Native text for new Controls (13 Nov, `trace/s16.state`, Other): the
font hook `0x00A36FA4` runs once a frame there, with `r1` a UTF-16 string
in the heap message table (`0x1573F112`, "Adjust name, birth date, and Mii
settings.", followed by the other Options hints). So the top screen's hint
line is drawn from a string pointer a hook can substitute. Other's Row
labels (Profile, Subtitles, SpotPass) make no font call per frame: they
are model textures, drawn once or baked, so a new Row needs either their
text texture rebuilt or a font call of our own over a cloned Row model.

In battle (`trace/s8.state`, held 20 frames): D-pad Down shows the power
list over the power box (Health Recovery ×3); Select opens Pause; A, B, Y,
ZR and D-pad Up each showed the same purple burst at Pit, and holding L
gives a top screen identical to Y's, so in this control scheme they
attack as L does.

Held 45 frames from `user_rail` (air) and `s8` (land), against holding
nothing (two such runs are pixel-identical): X changes the view in both,
in the air the camera leaves Pit for the reticle, on land Pit spins his
weapon in a sparkle; R and ZL change the same number of pixels as each
other with Pit unchanged, only the enemy in the reticle moving, so no role
of their own shows. X is Change View: a tap on land turns the camera away
from Pit, and the game then shows its own hint "X: Change View" at the top
screen's bottom left (`trace/s8.state`, tap then 30 frames). The other
battle-control text in the heap is the scheme pages' "Moving Pit: ABXY" and
"Reticle control: ABXY". Battle pickups take effect at once, and the "item box" in
the table above is the power panel, so there is no held-item input.

Entering Other from Options by keys (`trace/s15.state`, Down, Down, A,
then 90 frames) makes no font call but the hint's: `0x00A36FA4` draws only
Options' hint (`r1` `0x1573E0F4`) and then Other's (`0x1573F112`). Other's
Row labels ("PROFILE", "SUBTITLES" in small-capital serif, "SpotPass") are
artwork in the Row models' textures, not text drawn by the font.

Other's models (`trace/s16.state`, with the top-screen menus on): Rows
`MenOptionOtherBt0001` (Profile; nodes NN_B0001, NN_B0002, NN_B0003_1,
NN_B0003, NN_B0004), `Bt0002` (Subtitles; NN_B0001..NN_B0005), `Bt0004`
(SpotPass; with its On/Off nodes), Back `Bt9999`, `Bt0000`, the window
`MenCmnWindowBt0000`, and a fourth Row `MenOptionOtherBt0003`
(NN_B0001..NN_B0005, the same shape as Subtitles) loaded in layer 15 but
given no place on the page. Writing 0 to a Subtitles node's shown flag
(model `0x14047040`, node table `+0x17C` → `0x140475E8`, flag at `+4`)
before a frame changes nothing drawn: the flags are set again before the
draw, so a Row without its label must choose nodes during the replay, as
`show_nodes` does.

## Recompiled boot continuation discovery

The unmodified USA executable (`code.bin` SHA-256
`2718aa2077a29560208c4e499288e5fecc4446d7adec95efb91ebf1b19eda679`)
executes ARM code at `0x00C511F8`. It continues the boot routine whose
discovered entry is `0x00C50DF8`; the recompiler previously had no code pieces
covering `0x00C511F8` through `0x00C51498` (exclusive). This is an entry into
existing game instructions, not a replacement implementation or game patch.

The first words are `03A06001 13A06000 EA00001A`: the continuation consumes
the incoming ARM flags, so its instruction mode and live context matter.
The observed interpreter history has even PCs in this range. A hint at
`00C511F8`, under title `0004000000030100` and text hash
`D6E028C6175A2B07`, lets discovery follow it. The hint is in the local
3dsrecomp fork's `hints.txt`; unrelated game revisions do not consume it.

Controlled acceptance, using a fixed console clock and fresh isolated
save-data directories, with hook-owning functions marked for interpretation
but hook bodies disabled in both runs:

- Boot, 300 frames: interpreter steps in the gap went from 11,490 to 0.
  Total outer interpreter steps went from 175,761 to 164,053.
- Remaining interpreted instructions outside translated pieces fell from
  11,864 to 374. Scheduler-budget fallback and intentional hooks remain;
  they are not missing translations.
- `s5` and `s8`, 60 frames each: interpreter counters were unchanged.
- All three runs had identical snapshots of 39 MiB of guest memory, the
  executable-text snapshot, and both screen images. Single-instruction
  interpreter callbacks from generated code remained zero.

The scripts, snapshots, interval-counter logs and equality hashes are under
`trace/boot-gap-cutover/`; `receipt.json` records the comparison. This does
not establish coverage of unvisited modes or remove the interpreter.

The separate linked Linux executable was rebuilt with the verified archive
and completed 300 headless frames. The loader reported 448,263 linked entry
points rather than the baseline's 448,238.

Zakuro's workspace now patches its existing `recomp3ds` dependency to the
local checkout as well as `recomp-abi`, so its Recompile button gets the
same hint as the CLI. Existing game libraries must be recompiled; replacing
the frontend executable alone does not rewrite them.

## Controls Row facts (from the removed PC Settings Row work)

The PC Settings Row and PC page built on these were removed from Zakuro;
only the game facts are kept here.

- A Row's look, chosen or not, is its model's animation (the players at
  `0x1403E4D8`–`0x1403E684` in `trace/s17.state` change frame, clip and
  callback with the Row outlined), not node visibility and not its
  materials. In `MenOptionControlBt0006`, `NN_B0001`/`NN_B0004` are the
  panel and border, `NN_B0002`/`NN_B0003` the Outline, `NN_B0005` the icon
  and label.
- Controls' and More Controls' Rows slide by a bone, not their model's
  world position (which stays 0, 0): `BL_B0000` in the skeleton at model
  `+0x22C` (world matrices at `+0x40`, 48 bytes each, x at `+0xC`). It is
  0 at rest and -35 while the Row is away, about 10.3 bottom-screen pixels
  a unit, and each Row slides in its own time.
- Text drawn through the font call takes its height from `ctx+0x24`
  (`[x scale, y scale, x, y]`), unscaled by the projection.
- L4 texture pixels are Morton-swizzled 8×8 tiles, low nibble first.
  `MenOptionOthersBt_Lang0001` (256×128, Profile, Subtitles, Hidden
  Options) and `MenOptionSousaBt_Lang00000` are in LZ11 `/us/menu/220.zrc`
  and `/us/menu/190.zrc`.
- A `TXOB` has `'TXOB'` at `+4`, name at `+0xC`, format at `+0x34`, height
  `+0x3C`, width `+0x40`, size `+0x44`, pixel address `+0x54`.

## More Controls as a template Screen (spike, 14 November)

Headless in `kiutrace` (interpreter only) from `trace/s23.state` (More
Controls) and `trace/s17.state` (Controls), with pokes and `code` patches
standing in for hooks; nothing in Zakuro was changed. Scripts and
screenshots are under ignored `build/spike-s23/`. Heap and VRAM addresses
are those of these states, not constants.

- Controls and More Controls are pages of one object (`0x1403E930`, vtable
  `0x00CF84DC`). Other is a different class (vtable `0x00CF2368` at the
  same address in `trace/s16.state`), and Control Configuration replaces
  the object when entered.
- Page switch: `0x003181C0(object, page, 0)`, page 1 More Controls, page 0
  Controls. Native A on More Controls reaches it with `lr 0x00318A40`.
  Called directly from Controls (`call 0x003181C0 0x1403E930 1 0`) it
  opens More Controls with the native slide-in, and B returns to Controls.
  Entry from Other was not tested.
- The four On/Off values are bytes on the object, 1 for On: `+0x119`
  Autofire, `+0x11A` Guide Arrow, `+0x11B` Aim Assist, `+0x11C` Shot
  Homing.
- Load: `0x00242654`–`0x00242690`, inside the setup function `0x0024235C`
  (its only reference is a pointer at `0x001BFE7C`), copies them from the
  save flag byte at `[0x00D636C4] + 0x16278 + 0x173` (`0x00EF97AB` here):
  bit 2 → `+0x119`, bit 4 → `+0x11A`, bit 5 → `+0x11B`, bit 6 → `+0x11C`.
  It runs when the object is created, before Controls is shown, not on
  entry to the page.
- Toggle: `0x00318C74(object, name record)` picks the byte by comparing
  the Row's name hash with four table entries (`0x003270EC` result
  `+0x14C`, `+0x178`, `+0x254`, `+0x280`), sets or clears it by
  `object+0x108`, and redraws through `0x00318DD0`. The write is at
  `0x00318D24`. The Row set is therefore inline code, not a data table.
- Redraw: `0x00318DD0` shows each Row's On or Off highlight from those
  bytes alone (`0x00318E90` onwards, through `0x0030296C`).
- Commit: leaf `0x003491A0(object)` packs the four bytes back into the
  flag byte. Callers are `0x002E1A60`, `0x00318828`, `0x00318860`,
  `0x003188E0` and `0x003189F0`. Toggling writes nothing to the save; the
  observed write (`pc 0x003491F8`, `lr 0x002E1A64`) came while backing
  out towards the Main Menu, after the B that leaves More Controls.
- Host values in and out: with `+0x119..+0x11C` poked on Controls and
  `0x003491A0` patched to `bx lr`, native A opened More Controls showing
  the poked values, Left on Guide Arrow flipped `+0x11A` with the native
  animation, and after backing out to the Main Menu the flag byte was
  unchanged (`0x52`).
- Page switch: the A handler `0x003186E8` compares the selected part's hash
  (`r0`) with More Controls' (`[r5 + 0x228]`) at `0x00318A24` and calls
  `0x003181C0(object, 1, 0)`. The port's HUD and System buttons
  (`generated_rows/submenus.rs`) pass as it there. As the slide ends the
  game queues the page's first part at `+0x9C` with `+0x118`'s low byte
  set: `guide`, seen queued for one update; `opt` on the way back, queued
  and outlined in one update.
- Back: one part, `return`, on both pages. B (`0x002E19D0`) goes to the
  first page when `+0x11D` bit 0 is set. A leaves Controls from either
  (`0x00318830`); its other case, `returnAdd` at `0x00318888`, goes to the
  first page but no part has that name, so the port's stops there make it
  do as B does.
- `object + 0x11E` is not read or written by the Controls code
  (`0x0024235C`, `0x002E1300`-`0x002E1D00`, `0x003181C0`-`0x00319100`); the
  port keeps the open submenu there.
- Hint lookup: `0x002E1B00` copies the selected part's hash and string into
  a record (`r7`) and finds it in the menu's `helpMes_`; `0x002E1BE8` is
  where the record is whole. A `helpMes_` entry for a name no body has is
  kept and found by its hash.
- A Row's label: its material's runtime commands (`material + 0x14`,
  texture address at `+0x304`, physical / 8) draw; the file's
  (`material + 8`) keep the atlas' own address. Autofire's model samples
  only its atlas' band at y 96-128, Reticle/Camera's y 32-64, so moving the
  address by 4096 bytes a band draws another label.
- The archive is unpacked into a 0x160000 block (`menu_memory.rs`). With
  eleven Rows, two buttons and three shared atlases it is 0x123764.
- Hint: the one font call a frame (`0x00A36FA4`, then `0x005CB24C`) draws
  the hint from the heap message table (`0x1573E3B4`, "Display a green
  arrow directing you where to go."). Overwriting that string in place
  drew the replacement in the native font and position.
- Labels: no font call draws them. The Row labels, ON/OFF and Try It! are
  the 256×256 L4 atlas `MenOptionSousaBt_Lang00000` (`TXOB` at
  `0x15BA14C8`, pixels in VRAM at `0x1F416200`, `0x8000` bytes).
  Overwriting those pixels changed the drawn labels on the next frame, so
  the atlas can be repainted live.
- The top screen's preview (Pit, the `?` bubble, the arrows) follows the
  Rows' values; a page reusing this Screen for other settings needs that
  layer hidden or replaced.

## Lifted-code discrepancy probes (14 November)

These are experiments under ignored `build/re-next/`, not production
C Overrides or additions to the recovered-source count. The baseline is
`build/continue/lift-frame/`; verification counts belong in
`docs/decomp/LEDGER.md`.

- `0x00B66020`: the original instruction at `0x00B6610C` reads
  `[r0 + 0x88]` only after the preceding branch has found `r0 == 0`.
  Captured reference calls avoid that path. Ghidra also includes synthetic
  `COPY` operations from memory location `0x88` to itself at the function's
  exits. `LiftOverrides.statement`/`assign` emits these as a real read and
  write, causing an otherwise successful candidate to leave captured memory
  at `0x88`. Removing identical-address, identical-size literal-memory
  self-copies fixes those captured calls. It does not justify suppressing
  the original conditional read or mapping the null page.
- `0x00B421A4`: `bl 0x00B40F28` at `0x00B42204` produces `s0`, stored
  by `vstr s0, [r4, #0x14]` at `0x00B42208`. Ghidra instead treats `s0`
  as an incoming value surviving the call; the lift stores `lift_in_vfp[0]`.
  Refreshing that one local from `ctx->vfp[0]` after the call fixes the
  captured discrepancy. Call arguments and targets agreeing is insufficient
  to establish a correct call contract: results also need checking.
- `0x00A3F3F0`: `0x00A3F194` writes six words through the pointer to the
  first local bounds at entry `sp - 0x38`. The lift initializes locals from
  that memory before the call, then fails to refresh five of the words.
  At the first loop header, Ghidra's `MULTIEQUAL` joins stack values and
  register/unique values in the same `HighVariable`.
  `LiftOverrides.phiCopies` skips equal-`HighVariable` copies even when
  memory must supply the value. Refreshing those five locals after the
  first call fixes the captured calls. Recursive and child-iteration paths
  still need separate evidence before a general repair is accepted.
- `0x00637F5C`: parameters at the object behind `+0x78`, fields `+0x24`,
  `+0x28` and `+0x2C`, can contain quiet NaN `0x7FC00000` in actual calls.
  Self-comparisons at `0x00638274`, `0x006382A0` and `0x006382CC` detect
  unordered values and preserve fallback values. High p-code drops those
  self-comparisons. Restoring the three checks in the candidate fixes its
  captured discrepancies. Setting `DecompileOptions.NanIgnoreEnum.None`
  does **not** fix this case: the independently lifted candidate still has
  no `isnan` in this function and differs on the same three captures.
  The installed Ghidra 12.2 source explains a separate loss in
  `src/decompile/cpp/ruleaction.cc:2380`,
  `RuleTrivialArith::applyOp`: identical operands make `FLOAT_EQUAL` and
  `FLOAT_LESSEQUAL` constant true, and `FLOAT_NOTEQUAL`/`FLOAT_LESS`
  constant false, without consulting the NaN options. The ARM
  `data/languages/ARMneon.sinc:1619` comparison macro supplies Z from
  `op1 f== op2`, while NaN detection separately supplies V. Branches testing
  Z after a self-comparison can therefore lose the NaN case even with
  `NanIgnoreEnum.None`. This is upstream of the lifter and independent of
  C compiler optimization; the explicit-check probe is not a general fix.

Evidence: `build/re-next/pcode.txt`, per-function `.ref.c`/`.lift.c`,
`DecompileOptions.javap.txt`, `probes/`, `nan-preserved/`, replay logs and
`receipt.json`.
The focused capture directories retain copies of the original capture
headers and link to their original page stores; original captures are
unchanged. Probes establish causes on captured inputs, not general semantic
equivalence or valid high-level types.

## Lifter repairs and call-contract continuation (14 November)

`ghidra/LiftOverrides.java` now suppresses `COPY` when both operands name
the same memory address and size. Its phi transfers reload memory inputs
even when the destination shares their `HighVariable`. On the existing
capture sets this fixes `0x00B66020`, `0x00A3F3F0`, `0x0049B79C` and
`0x003B5B94`; the latter two are additional observed improvements from the
general repair, not hand-recovered functions.

Five further saved-state scenarios (`exo-tank`, `s5`, `s6`, `s7`, `s9`),
after 20 neutral frames then A and circle-pad input, supplied 21 new calls
of `0x00B66020` and 10 of `0x00A3F3F0`. Reference-self replay and the repaired
lift match all 31. Every captured bounds call still had zero parent and
child links, so these captures alone do not exercise the hierarchy paths.

Eight explicit hierarchy fixtures extend one captured machine state with
a separate scratch page. They cover a leaf, one child, two child orders,
an equal child, a parent, a parent with children and two parent links.
For the native sphere kind, `0x00A3F194` uses position at `+0..+8`, radius
at `+0xC` and kind bits at `+0x20`; a zero secondary length at `+0x5C`
disables the additional swept volume. The hierarchy links used by
`0x00A3F3F0` are parent at `+0x80`, first child at `+0x84`, and next sibling
at `+0x8C`. An independent mathematical union of the sphere bounds agrees
with the reference in all eight fixtures. The storage repair removes all
five ordinary baseline discrepancies; seven fixtures still differ only in
`r0`. These are constructed fixtures, not observed game-owned hierarchies,
and the remaining machine-return differences are unresolved.

NaN handling now sets `NanIgnoreEnum.None` **and** disables Ghidra's
`trivialarith` rule through the native `togglerule` option. The configuration
is reapplied in `SemanticDecompiler.initializeProcess`, including when the
native process is restarted; initialization failure aborts the lift.
Disabling the rule preserves the original float self-comparisons directly,
rather than adding address-specific NaN guards after lifting. The six
captured calls of `0x00637F5C` match with this configuration. The rule also
simplifies integer expressions, so full-batch measurements accompany this
change in the ledger.

The float-result experiment in
`build/repairs-20261114/return-scripts/LiftReturnProbe.java` gives two callees
custom `s0` return storage: `0x00B40F28` and `0x00B49860`. Both write `s0`
in the generated reference; `scripts/contracts.py` also identifies their
callers reading `s0`. Parameter inference is committed before adding return
storage, and an outer transaction rolls every signature edit back. The
eight targets are these callees and six lifted callers. This removes the
observed memory discrepancies in `0x00B421A4`, `0x00BAFB70`, `0x00BB04F0`,
`0x00BB08C8` and `0x00BB1070`. Only `0x00B421A4` becomes fully matching;
the other four now differ only in `r0`, and the two callees regress from
fully matching to `r0`-only. `0x00BB0C9C` remains matching. A single typed
float return does not preserve the independently observable core-register
effects. The prototype edits are experimental and are not installed in the
lifter or Ghidra database.

Evidence is under `build/repairs-20261114/`: generated variants,
`storage-summary.json`, replay receipts, `capture-topology.json`,
`make_bounds_fixtures.py`, `bounds-fixtures/`, `return-scripts/` and
`returns/`. New actual-entry captures are in
`trace/re-storage-20261114-a/`; previous captures and the game dump are
unchanged.

## Simultaneous core and float call results (14 November continuation)

The result contracts for `0x00B40F28` and `0x00B49860` now explicitly carry
both `r0` and `s0`. `ghidra/kiu-call-results.txt` binds these contracts to
the original executable SHA-256; the lifter rejects other images. Words
are listed least significant first (`r0,s0`), reversed for Ghidra's
high-to-low compound storage. The temporary unsigned 64-bit return is a
data-flow container, not a recovered C type or a claim about the game's
declared signature. Calls read the actual register storage, and returns
split the result back into both register banks. Treating an eight-byte
result as the ordinary `r0,r1` pair would still be incorrect.

- `0x00B40F28` counts enabled bits 0 through 3 at object `+4`. Without bit
  3 it leaves the count in `r0` and loads the default float into `s0`.
  With bit 3, it leaves the selected packed-field address in `r0` and loads
  that word into `s0`. Both outcomes are observable in the reference.
- `0x00B49860` leaves the list-anchor address (object `+0x14`) in `r0`.
  Starting from the default float, it multiplies the words at payload
  `+0x10`, following the node pointers from object `+0x18`; `s0` carries
  the product. This establishes the accesses and arithmetic, not ownership
  or a game-level meaning for the factor.

All eight functions in the previous float-return experiment now match all
59 recorded entries. The five callers whose memory discrepancies are
removed are `0x00B421A4`, `0x00BAFB70`, `0x00BB04F0`, `0x00BB08C8` and
`0x00BB1070`; both callees retain the correct `r0` as well as `s0`.
The negative-control caller `0x00BB0C9C` remains matching.

Replay previously did not compare `s0` at function exit: it is ordinarily
caller-saved, but is also a result register for these callees. The old
"same" results for their own entries therefore did not prove their float
outputs. `REPLAY_VFP_RESULTS=1`, together with `REPLAY_ONLY`, now checks
those known result contracts. The original lift differs in `s0` on nine
of the seventeen direct callee entries; the paired-result lift matches
all seventeen. The default comparison of other functions is unchanged.

Forty constructed result fixtures add coverage beyond the recorded calls:
32 packed-mask cases (all low-nibble combinations, with and without upper
bits) and eight list-product cases. They cover empty and multi-node lists,
raw NaN payload loads, signed zero, infinity and signed underflow. A
constant-result oracle independently specifies both register words and
matches the reference. The paired-result lift matches all forty. A mutant
that flips one bit of `s0` passes with float comparison disabled and fails
all forty cases with it enabled. These are deliberate fixtures, not
observations of game-owned object graphs.

### Signature lifetime and generation failures

Ghidra's `GhidraScript.executeNormal` starts a transaction through
`FlatProgramAPI.start`. `DomainObject.endTransaction` documents that nested
aborts only take effect when the final enclosing transaction ends. Thus
earlier references to per-function rollback describe the intended scope,
not the actual lifetime: inferred signatures can influence later lifts
until the script exits. The maintained result contracts are provisional
and roll back at script exit; general target-order independence is not
claimed.

The experiment in `build/multi-return-20261114/LiftOverrides.isolated.java.txt`
ends Ghidra's automatic transaction and reapplies contracts in separate,
truly reversible per-function transactions. The eight-function cohort is
stable in reversed order, but the full batch loses useful inferred
argument information in other functions. For example, `0x008DBBB8`'s
second call to `0x0018C7BC` loses its third argument; the latter's own code
reads `r0`, `r1` and `r2`. Other changed verdicts and witnesses are retained
in `isolation-real-changes.json` and `isolation-random-changes.json`.
This broader isolation change is **not** enabled in the maintained lifter.
Making the dependency contracts explicit is required before adopting it.

Headless Ghidra can also exit zero after a script exception. `scripts/lift.py`
now generates into a fresh temporary directory, retains `ghidra.log`,
checks that the complete ordered target report exists, and only then
replaces the previous candidate/report. Wrong hashes, invalid registers,
duplicate result registers and partial/failed generation cannot silently
compile a stale candidate. Three unit tests and actual contract-rejection
checks cover these paths.

The final generated batch and all receipts are under
`build/multi-return-20261114/`; `final-summary.json` compares the final
maintained configuration with the previous candidate. The forty fixture
headers and their separate pages are under `fixtures-v2/`. Experimental
isolation artifacts are retained separately. No generated candidate has
been installed in `overrides/` or the Windows game-library cache.

## Maintained scalar storage routines (14 November continuation)

`overrides/scalar.c` replaces `0x00B40F28` and `0x00B49860` with hand-written
C. The names describe observed storage only: packed mask, list anchor,
wrapper payload, next pointer and factor. No ownership or gameplay meaning
has been assigned to these fields.

The packed routine's mask is at object `+4`. Its low four bits select packed
words; bit 3 selects the last word as the scalar. The observable result pair
is a count/default without that bit, or the packed address/raw scalar bits
with it. Loading a NaN payload must preserve the original bits. The original
default literal is at `0x00B40F98`. Generated block charges are 9 on entry,
four visits each to blocks of 5 and 11, then 3 more on the default path:
73 instructions with the scalar, 76 without it.

The product routine returns object `+0x14` in `r0`, reads the first wrapper
from object `+0x18` and starts with the literal at `0x00B49890`. At each
wrapper, payload `+0` is compared with the anchor's first word; equality
terminates, independently of the next pointer. Otherwise factor bits are
loaded from payload `+0x10`, wrapper `+4` supplies the next pointer, and the
factor multiplies the accumulator. Each multiplication uses the runtime's
FPSCR-aware output flushing. The generated charge is 9 plus 8 per factor.

A deliberate list test with 20,000 valid graphs, lengths 0 through 32 and
arbitrary factor bits exposed 52 NaN-result discrepancies in the first C
version. Core outputs and charges already matched. GCC's generated reference
selected the factor's NaN payload when both operands were NaNs; compiling
the direct nested C expression selected the accumulator's payload instead.
The maintained implementation explicitly quiets and preserves a NaN factor
before ordinary multiplication. The same 20,000 cases then match, including
raw `s0` and charges. This is reference-library fidelity, not independent
proof of 3DS hardware NaN/default-NaN behavior. Directed regression checks
pin two distinct NaN payloads, the packed results and both charge formulas
under GCC `-O0` and `-O2`.

The full library's entry table and direct calls to these routines point to
the C Overrides. It was generated with all twelve maintained overrides;
525 objects were reused only for byte-identical source files, and four
changed files were recompiled. The ABI header is identical; the function
header adds only the two override declarations. Build and verification
artifacts are under `build/scalar-20261114/`. This Linux library is separate
from the Windows frontend and has not been installed in its game cache.

## Windows Recompile with pinned C Overrides (14 November continuation)

Anchors: `tools/3dsrecomp/src/overrides.rs` (`Pinned`),
`tools/3dsrecomp/src/build.rs` (`pinned_files`, duplicate checks),
`tools/3dsrecomp/src/compile.rs` (`common_folder`), and
`crates/zakuro/src/recompile.rs` (`PINNED`). The pinning key is
the FNV-1a hash of the executable's text after mods and updates, the same
key as the bundled hints; for this dump it is `D6E028C6175A2B07`.
Override seeds change function partitioning across nearly every generated
unit, so a same-tree no-override reference needs a full rebuild; it cannot be
derived by recompiling a few files. Results are in `docs/decomp/LEDGER.md`.

## Armory — Powers freeze: Windows delivery check (16 November)

`aim_mouse/menu_top.rs::font` filters the shared bottom text pass to the
native rectangle of the text-bearing Control being replayed. Scissoring
alone still allocates the other Controls' glyphs in the game's shared draw
buffer. The existing regression is
`armory_text_replay_omits_glyphs_owned_by_other_controls`.

The source already contained that filter, but `dist/zakuro-kiu-mouse.exe`
was an older build (`2e60f1b1deb70fa6ee61a25956305d78b3d86705305cad691488ff97306cf3d5`).
Rebuilt the Windows release and replaced it; the build and distributed file
both hash to `6402f46598d661722755672b2ebbf92f8fff105ba7340dfb5944e3eb0a6594b7`.
All 32 `aim_mouse::menu_top::tests` pass.

Validation uses a copy of the current Windows save files, booted afresh,
then File Select → Solo Hub → Gear → Powers. Its full board includes Sky
Jump, Idol Transformation, Land Mine and Quick Charge, matching the user's
reported inventory. The Windows shared-device GPU replay at 3x responds to
mapped touches and returns to Gear with Back after 112 frames. The sparse
historical Powers state was checked separately; it is insufficient by itself
for this report. Artifacts and scripts are in `build/powers-delivery/`.

While the earlier Zakuro instance was open, launching the replaced `dist`
path failed with `0xC0000139`; the identical build and fresh-copy paths
started successfully. After the user closed the earlier instance, the
distributed path completed its five-frame Windows headless startup check.
Interactive physical mouse acceptance remains unverified.

## Armory — Powers: independent top artwork layers

`screen_transform.rs::POWERS_TOP` appends five mesh-owned Placements to
Screen 18, preserving Controls 0–5 and Details card 6. `MenEquipUp0200`
owns Paper background (7); `MenEquipUp0202` owns Power set board (8).
`MenEquipUp0210` nodes `NN_U0000`, `ML_B0000`, and `Wbase` own Power
preview (9), Power shape (10), and Description background (11), respectively.
The preview's grid and icon frame share `NN_U0000`. The remaining
`MenEquipUp0211` decoration and text stay in Details card.

`menu_top.rs::text` skips `TOP_TEXT` (`00727F10` → `00727F14`) for
row-declared mesh-only top layers. Calling the text renderer and filtering
its glyph calls afterward was insufficient when adding Powers' artwork
replays: the Screen stopped responding after the first drawing interval.
The earlier glyph guard remains for calls that reach it outside this pass.
The new regression exercises the early skip for Gear and Powers artwork.
Isolation, geometry/visibility edits, and Back replays are under
`build/powers-top-layers/`; validation uses the current full save's Powers
board rather than only the sparse historical state.

## The game's menu identity (MENUID)

Menus are named by an enum whose names are in `.rodata` from `0x009511A8`
in enum order: `MENUID_START` 0, `STAGE_SELECT` 1, `SELFILE` 2, `HOME` 3,
`TOP` 4, `BET_HEART` 5, … up to `MENUID_MAX`. `0x00950E7C(hash*, u8* out)`
turns a name hash into that number (each name's hash cached in a static
block at `[0x00950E7C's pool +0x318] + 0xB4…`); no direct ARM or Thumb
call to it was found, so it is reached indirectly.

Each live menu is a task-tree node carrying its name inline at `+0x20`
(`MENUID_HOME`, `MENUID_STAGE_SELECT`); node `+4` is the node itself,
`+8` its child, the Screen's controller (vtable `0x00CFC3D0` for the hub,
`0x00CF243C` for Chapter Select), whose own `+8` points back at the named
node. From `/mnt/c/.../states/0004000000030100/2.state` (Chapter Select,
going back to the hub on load): the hub's named node and controller are
built during the 19th frame (after `run 18`), and Chapter Select's are
unlinked then. The name is not unique to one node: every object the menu
owns (constructor `0x00417734`, vtable `0x00CA046C`, 13 for the hub, 33 for
Chapter Select) carries the same `MENUID_…` name at `+0x1C4`.

### Current MENUID: static path

```
u8 MENUID = [[[0x00E6F98C] + 0xC] + 0x72C]
```

- `0x00E6F928` is a static singleton (vtable `0x00CEEA5C`; its address is
  cached at `0x00D63608`, filled lazily by `0x00BB79F4`). Its `+0x64`
  (`0x00E6F98C`) points at the current menu's 0x10-byte holder, vtable
  `0x00CFC5C0`. `+0x60` was 0 in both menus. `+0x68` bit 0 is "current menu
  is ending".
- Holder `+0xC` points at the menu body (0x848 bytes, vtable `0x00CFC314`).
  Holder `+8` (u8) is 1 once the menu has ended and is waiting to be
  replaced.
- Body `+0x72C` (u8) is the MENUID. Body `+0x724` points at a static record
  (`0x00EFD858` in Chapter Select, `0x00EFD8E0` in the hub), but not one per
  MENUID: MENUIDs 43 and 1 both hold `0x00EFD8E0`, so it does not identify
  the menu, and `0x00EFD814 + MENUID * 0x44`, claimed here before, is wrong.
  Body `+0x728` is `0x00EFD528`.
- The models a menu can load are listed by its MENUID in the dump's menu
  files; `scripts/menu_models.py <rom>` writes their names to
  `crates/zakuro-core/src/aim_mouse/menu_top/menu_models.txt`, and a test
  fails for a model no Layer of that menu's Screen owns.
- A hub's top screen loads one picture model per Control and draws only the
  outlined one's, over the shared `...Up0000` backdrop: Options
  `MenOptionTopUp0001`..`4` (Controls, Volume, Other, Back), Other
  `MenOptionOtherUp0001`..`5` (Profile, Subtitles, Hidden Options, Back,
  SpotPass), Controls `MenOptionControlUp0001`..`9` (Control Configuration,
  Reticle/Camera, Autofire, Guide Arrow, Back, Try It!, More Controls, Aim
  Assist, Shot Homing), Reticle/Camera `MenOptionCtlTpnUp0003` Back, Volume
  `MenOptionSoundUp0001`..`3` (the sliders, Music Gallery, Back), Profile
  `MenOptionNameUp0002` Back, Arms Altar `MenAlterUp0001`..`5` (Redeem
  Hearts, Fuse Weapons with the sparkles `PtcCmnMenuAlterMix`, Convert to
  Hearts, Gear, Back), Gear `MenEquipUp0003` Back, Practice Range
  `MenTrymissionUp0001` Air Battle, `0005` Back and `0003` Gear, Vault
  `MenCollectionTopUp0002`, `0003`, `0004`, `0007`..`0010` (Music Gallery,
  Records, Back, Power Portrait, Offering, Idol Toss, AR Cards).
- Nodes in those models that are things of their own: the Options pages'
  backdrop holds the page title with its flourish (`PN_U00035` in
  `MenOptionTopUp0000`, `PN_U0003` in the Controls, Reticle/Camera and
  Volume ones), its two small gears (`NN_U0009`, `NN_U00059`) and their belt
  (`NN_U00058`, `NN_U00060`), the big gear (`NN_U00010`, painted between
  the paper's shading `NN_U0002` and the leaves, so it stays with them);
  `MenOptionNameUp0001` the file's book (`Book01`) and the face emblem. The
  titles: `MenAlterUp0001` and `0003`, `0004` `NN_U0000`, `0002` `NN_U001`;
  `MenTrymissionUp0001` `NN_U0004`, `0002` and `0003` `NN_U0022`. The
  Vault's title, flourish and small chest are the one unnamed mesh of
  `MenCollectionTopUp0005`, so they can't be split by node.
- The bytes after `+0x72C` are not cleared (`+0x72D…` held stale text);
  read one byte. Check for a null slot and the two vtables before trusting
  the value: other game modes were not examined.

Setters, all in one frame:

1. `0x0071819C(0x00E6F928, 0, 0)` destroys the old holder and zeroes the
   slot (`0x007181F0`), and clears `+0x68` bit 0.
2. A per-menu factory calls `0x00A3B9AC(holder, MENUID, record,
   0x00EFD528)` with its MENUID as a constant: `0x00814EE8` for the hub
   (3), `0x008330AC` for Chapter Select (1); 57 call sites in all, reached
   through pointers (`0x00CF9614` holds the hub's). `0x00A3B9AC` builds the
   body (`0x00A377A4`) and calls `0x00A36260(body, MENUID)`, which stores
   the byte at `0x00A36298` and then builds the menu's objects through
   `0x002EC69C` → `0x003AF170` → `0x003F601C` → `0x00417734`.
3. `0x0071819C(0x00E6F928, 0, holder)` stores the new holder in the slot.

The slot is null only inside that frame; at every frame boundary it was
valid. Holder and body were reallocated at the same heap addresses
(`0x149A6930`, `0x14012688`) in both directions of this run; do not rely
on that.

Timing, both directions (Chapter Select → hub from the state; hub →
Chapter Select with A held three frames on Move Out at frame 150):

| | Chapter Select → hub | hub → Chapter Select |
|---|---|---|
| Holder `+8` = 1 and singleton `+0x68` bit 0 set (`0x00A3B984`, `0x00B6CAA4`) | frame 2 | frame 157 |
| MENUID changes (steps 1–3) | frame 19 | frame 165 |
| Both screens black | after frames 19–21 | after frames 165–167 |
| New menu first drawn | frame 22 | frame 168 |

So the MENUID changes in the first black frame, three frames before the
new menu's first drawn frame, and the old menu's fade-out is still
reported as the old MENUID. The "ending" byte leads the change by the
length of the fade (8 frames after a press, 17 here from the state). No
"next MENUID" value was found ahead of the change: the next menu exists
only as the constant in the factory that gets called. `0x00E11E0C`
(`[ptr, 0x100, ptr, 0x101, …]`) is a table of the menu's objects with
their handles, not a menu field. Words going 1 → 3 early (`0x15B1D88C` at
frame 8) sit in repeating 0x14-byte records and are not a menu field.

Used first for the hub's heart count: `menu_top::current_menu` reads this
path (checking both vtables), and `font` holds the native count back
whenever it is `MENUID_HOME` with menus on top, so the count no longer
waits on the hub's controller being recognised. Harness: 1 on Chapter
Select (frame 1 of `2.state`), 3 on the hub (frame 30).

MENUID for every scripted Screen (enum 0–58, read from `0x00950E7C`'s
table): FileSelect 2, ChapterSelect 1, MainMenu 4, Options 17, Other 22,
Controls 19, ReticleCamera 25, Subtitles 23, Volume 21, Profile 39,
ProfileYesNo 45, SoloHub 3, ArmsAltar 11, ArmoryGear/Powers 14, Redeem 12,
Convert 37, Fuse 26, ArmoryPowers 18, Weapons 43, Categories 42,
PracticeRange 10, both Idol Tosses 44, TreasureHunt 13, Vault 16 (its AR
and Records pages too). The SpotPass dialog shows under Other's 22, the
idol coin dialog under 44. No scripted Screen: BET_HEART 5 (Cauldron),
OPTION_CONTROL_BUTTON 20, Music Gallery 38, Vault Idols/Puzzle/Gift 46–48.
`menu_top::scene` now keeps the input-confirmed Screen only while it
agrees with the MENUID, then takes the MENUID's Screen, and guesses from
model names only for MENUIDs with no single Screen. Harness `menuid`
prints both.

## Idol Toss clipping and egg dragging (16 November)

Restyle Launcher, Fountain and Egg queue on Idol Toss: meshes cut at their
Placement rectangles → complete meshes drawn through the shown screen.
Rebind Egg queue on Idol Toss: no pointer input → held Synthetic Touch from
the queue into the bowl. Acceptance: the Windows GPU replay from slot 4
moves the first egg into the bowl, changes NEW to 86.4%, and keeps that egg
inside the bowl after moving and resizing Launcher.

`menu_top.rs` treated the node-isolated Idol groups as cropped Boards: both
the viewport/projection and the scissor could cut a moving bowl at its hit
box. Back, Launcher, Fountain and Eggs now use the same full-screen placed
projection and scissor as other isolated meshes. Counters and Dialog keep
their text cuts. Eggs remains behind Launcher in draw order, but now takes
pointer input; a held drag transfers from its Placement to Launcher's when
it enters that Control, without releasing the native touch. Fountain still
takes no touches.

A loaded egg remains `MenColVisionBt0002`, the same model as each queued
egg, so assigning that entire model name to the queue misplaced the loaded
egg even when the touch succeeded. Its root bone's world matrix (model
`+0x22C`, skeleton `+0x40`, translation `+0xC`) moves from x=13.5 in the
queue to about x=0.79 in the bowl. The native orthographic camera maps x to
`160 + 10*x`; the queue's source Placement starts at x=262. Each egg draws
only with the group containing its root: Eggs while on that rail, Launcher
once it leaves. The existing node visibility and native depth ordering
remain authoritative.

Artifacts: `build/toss-fix/`. The new drag and scissor regressions were
observed failing before the fix. The final Idol checks pass 9/9; the mouse
suite passes 97/97 with the pre-existing
`placed_scripted_text_omits_the_same_colour_offset_copy` failure excluded
(its test and `font` implementation are unchanged from HEAD). Linux and
Windows interpreter GPU replays and the Windows installed-library GPU
replay all consume the first queue egg and show it inside the bowl; image
assertions detect zero pale egg pixels in the vacated slot and over 1,100
inside the bowl. Windows uses the frontend's shared-device GPU path. The
edited Launcher replay also keeps its egg aligned. Physical mouse input
has not been exercised.

The Windows release was rebuilt and replaced at
`dist/zakuro-kiu-mouse.exe`; build and distribution SHA-256 both equal
`74b95da2f84ebbb78f80b8c27788f0042eb45e78846b3e12540ed38f02b467d0`.
The distributed executable completed its five-frame Windows startup smoke.
The release link succeeded outside the sandbox after two sandboxed build
processes were terminated; no delivery blocker remains.

## Hide Idol Toss Launcher and Fountain during the reveal (16 November)

Hide Launcher and Fountain on Idol Toss: both cover the revealed idol →
both disappear during the top-screen launch/reveal and return to their
existing placements when egg tossing resumes. Acceptance: saved-state
replays show both parts while tossing, neither over the revealed idol,
and both again after dismissing the reveal.

The native state byte at the Idol Toss object `+0x430` drives the timing:
0 idle, 1 pending launch, 2 launch, 3 waiting for the launch animation,
4 idol reveal, 5 returning to tossing. `0x0021546C` advances the launch
states; `0x002155F4` sets phase 5 and restores the tossing input flag.
Do not use `+0x35 & 0x40`: that means a newly obtained idol, so it would
miss duplicate idols. Slot 4's object is `0x140439D0`; a native pull and
release followed by 120 frames reaches phase 4, and A followed by 80
frames returns to phase 0.

The Idol layout strategy samples phases 2–4 once in `menu_top::begin`.
`MenuTop::available` excludes only Launcher and Fountain from drawing and
hit-testing during those phases. Saved editor geometry and visibility
are preserved. Other groups and Screens keep their existing behavior.
Artifacts and validation logs are in `build/toss-reveal/`.

Validation: 10 targeted Idol checks pass. The Windows shared-device GPU
replay with the installed game library passes idle → reveal → returned:
orange/yellow pixels in the bowl and pedestal probe rectangles are
[1480, 428] → [0, 0] → [1604, 428]. The distributed Windows executable
completed its five-frame startup check. Windows release and distribution
SHA-256 both equal
`6f6a794042b0727ecdf4de58ebc17410c4efabe39bb2d205944d1d8162419534`.
Physical mouse testing remains unperformed. The Linux interpreter replay
captured the corrected reveal but was terminated before its return capture;
Windows completed all three captures.

## Idol Toss pop-ins on entering, leaving and the play-coin Dialog (20 November)

Idol Toss is one Screen to the game, from the Solo Hub and from the Vault
alike. For either one's object the class runs 0x001B4D4C alone on its first
frame, then 0x001B4D58 and 0x001B4D4C every frame (harness `calls`, also
during a held egg drag), and only 0x001B4D58 while leaving. So the
registry's rows 22 (0x001B4D58) and 25 (0x001B4D4C) never told the two
apart: the Screen was 25 every steady frame, from the hub too, and the
saved edits are all under 25. It became 22 on the leaving frames and
under the play-coin Dialog (hard-coded 22), and those frames drew 22's
default Placements: everything jumped while the scene faded out, and
jumped when the Dialog opened and again when buying closed it.
`menu_top::screen_of_row` now draws and saves row 22 as 25, and the
Dialog uses 25.

Entering from the Vault, the first frame the Idol Toss models loaded drew
the native fallback layout (`scripted_len() + 6`: a Details card a third of
the screen wide and the whole bottom screen as one Board), because MENUID 44
names both rows and the model scan kept Idol Toss only when the last input
was already one. `MenColVision` models now draw Screen 25.

The frame after that still drew the Fountain where the bottom screen had
it. A new scene's bottom camera has no projection (camera `+8` bit 2
clear, flags 0x01; 0x45 once 0x003901C4 builds it, 0x77 after a draw)
until the first draw through it, and the replays run before the game's
own bottom pass: the first replay drew unplaced. Building the projection
first (calling 0x003901C4) was not enough; the rest of the camera is also
set by that first draw. Bottom parts whose camera is unset now wait for
the next frame (`menu_top::draw_part`). This fires on exactly one frame per
scene change (entering Idol Toss, Chapter Select, the Vault) and on none
while a Screen is steady.

Under the user's saved layout a dragged egg follows the pointer within
about 3 px across the hand-off from Egg queue to Launcher. Under the
default layout it shrinks from scale 1 to 0.68 and drops about 27 px where
it leaves the queue (native x 262), because the default Egg queue keeps
its native size down the right edge while the Launcher is at 0.68. The
native touch ring and sparkle trail are not drawn on the top screen. The
green leaves dropping off a dragged egg and the large Back arrow sweeping
the top screen while leaving are the game's own.

Harness: `kiutrace` `override <screen> <part> x y w h` loads a saved
`menu-layout.toml` layer, as the frontend does. `build/toss-popins/` holds
the replays (`enter`, `exit`, `coin`, `buy`, `drag`), the user's layout as
`override` lines, and 0.2.32 states reached from slot 2: the Vault, Idol
Toss, the Dialog, an egg ready to drag, a loaded egg and the Solo Hub.
0.2.30 states no longer load. The leaving, Dialog and buying replays keep
Counters at (0, 4) and the Launcher at y 102 throughout; entering goes
from 24 straight to 25.
Windows release rebuilt; `dist/zakuro-kiu-mouse.exe` and the Downloads
copy both have SHA-256
`36badbf624a9b186368cd6392dde5536bfd8a8a5185438d7b648610de05d84cc`, and
the distributed executable completed its five-frame Windows startup check.
Physical mouse testing remains unperformed.

Default Egg queue at the bowl's scale (20 November): Launcher, Fountain and
Egg queue now share `idol_toss` by default, bottom-anchored with the queue
flush right (at 16:9 the bowl's top moves from y 62 to 104, the queue
[387.2, 76.8, 39.4, 163.2]). Replaying `build/toss-popins/bought2.state`
with no saved layout, a dragged egg stays within 1.5 px of its previous
offset from the pointer every frame and keeps its size, where it used to
shrink from scale 1 to 0.68 and drop 27 px leaving the queue. Saved edits
still override the default.
Windows release rebuilt with it; `dist/zakuro-kiu-mouse.exe` and the
Downloads copy have SHA-256
`c71d3a0dadf07f79f6538d2f19b3ba7b4c6e14517bcf13631a8644e2b04f2013` and
completed the five-frame Windows startup check.

## Midstage Loading layers (22 November)

The loading between an air and a land battle (user's slot 3, Chapter 1's
mid-stage, loading from frame ~130 to ~435) is no Scripted Menu: no MENUID,
no scene models. Its pictures come from the dialogs' 2D context
(0x14A1340C, the Retreat Dialog's) with bit 26 of +0x270 set:

- Top pass 0x007255AC keeps that bit in r7 and tests it at 0x00725784.
  With it set: the tip bar, 0x0092EDA8 at 0x007257D0 (s0..s3 = 0, 181,
  400, 59) flushed at 0x00725814 (returns to 0x00725818); then 0x00724AE0,
  whose flush returns to 0x00725828 like the battery's every frame (the
  battery quad, 382..400 × 0..13, is already dropped there): one turning
  64-pixel quad, middle about (196.6, 105.3).
- The tip's words: the 3D renderer, camera call 0x0090A5B4 at 0x00725970
  with the top projection on the stack in r1 (rows -1/120 and -1/200),
  then 0x00909ACC(r5 + 0x19C) once per eye.
- Midstage Progress: the bottom pass 0x00722A50 draws one text, 0x00909ACC
  at 0x00722DAC (r0 = ctx + 0x204), through the same call sites the
  Retreat Dialog's words use; it draws no box (0x00722AF4/0x00722B0C are
  not reached). With Pause on the top screen these replayed at
  DIALOG_TEXT (0x007258C0) through the dialog's panel rule, so before this
  change they covered the orb and the tip bar.
- The bottom pass draws the words for three frames after the top's last
  loading pass; the next top passes have r7 clear.

The Midstage Loading is a Screen of its own with `LoadingRules` (Tip bar,
Tip, Loading orb, Midstage Progress); see screen-transform.md. Harness
`layers`, `layer`, `visible` reach it while it is the Screen last drawn.
Checked from slot 3 (`pausetop narrtop menutop`): default at 5:3 and 16:9
keeps the parts apart; moving the orb and Midstage Progress and hiding the
bar moves and hides each alone; entering and leaving frame by frame show no
part in another place; a Retreat Dialog later in that battle still draws in
its own panel.

## A Scripted Menu layer's textures (23 November)

Probed in `trace/fuse-slot4.state` (Fuse Weapons) from a 64 MiB heap and
VRAM dump; used by the menu editor's Open texture (`layer_textures`).

- A material's texture-unit-0 commands (file `MTOB` and runtime copy
  alike): `+0x2E8` format (register 0x8E, header `0x000F008E` at
  `+0x2EC`), `+0x2F0` border, header `0x804F0081` at `+0x2F4` writing
  0x81..0x85: `+0x2F8` size (width bits 16..26, height 0..10), `+0x2FC`
  sampler, `+0x300` LOD, `+0x304` physical address / 8. No unit 1 or 2
  commands in the first 0x500 bytes of the menus' materials.
- The runtime copy (material `+0x14`) is what draws, and it differs from
  the file `MTOB` (`+8`) where code rebinds: Fuse's `Dynamic_26` copy binds
  a 64×32 ETC1A4 at `0x03086010`, its file `MTOB` an 8×8. The copy's name
  offset at `+0xC` does not reach the file's strings; read the name from
  `+8`.
- A mesh (`SOBJ`) holds its material index at `+0x1C` and its node at
  `+0x26`, the index into the CMDL's node dictionary that `show_nodes`
  walks.
- `MenAltermixBt0001` (Fusion grid) has 65 materials and meshes, past
  `model_meshes`' cap of 64.
- Checked: every texture `textures 3`, `12`, `21` and `0` wrote (15) is one
  the renderer hashed that frame (`ZAKURO_TEXTURE_HASHES`), under the same
  row hash, so the texture pack finds the exported names.

## Input pictures in the game's textures (24 November)

Found from a RomFS dump of `us/info/` and `us/menu/`
(`scripts/kiu_textures.py`, which now writes each texture's `pack` name
through `kiutrace`'s `texname`). The offline names match what the renderer
hashes: `gm_00`, `gm_01`, `gm_02` and `gc_00` came out of
`ZAKURO_DUMP_TEXTURES` in `cam-zoom`, `pause-options`, `souflee` and
`fuse-slot4` under the same names. Regions are in texels of the dumped PNG,
`[left, top, right, bottom)`; the built-in config is
`kiu/dynamic_input_textures/kiu.json`, the list with names is in
`docs/dynamic-input-textures.md`.

- `gm_00` (`us/info/common.zrc`, LA4 256x256,
  `tex1_256x256_B76149565D0DDB15_9`): round A `157,157,181,181`, B
  `187,157,211,181`, X `217,158,241,182`, Y `194,188,218,212`; D-pad icon
  `66,212,82,228`; Circle Pad icon `65,229,83,247`; ABXY cluster
  `221,216,248,243`; small letters A B X Y L R at y `98..111`;
  `:Change View` `155,131,206,153`.
- `gm_02` (LA4, `tex1_256x256_964D19A6061EDBC1_9`): the white "R  L" bar
  `109,37,161,55`, R `116..126`, L `146..154`, both y `40..50`.
- `gc_01` (ETC1A4, `tex1_256x256_72981D8DE1C120AC_13`): the Control
  Configuration diagrams, 2x3 panels of about 74x72. Panel 1 (Circle Pad,
  the "Circle Pad (Default)" card): pad `14,8,36,29`, D-pad `12,34,37,59`,
  body grey `#B2B2B2`. Panel 2: face buttons, 5 px dots X `123,6`, Y
  `113,16`, A `133,16`, B `123,26`.
- `MenOptionButtonUp0000` (LA4 128x64, `tex1_128x64_45112B0A56091434_9`):
  A `77,1,101,25`, B `103,1,127,25`, X `77,27,101,51`, Y `103,27,127,51`;
  bar `1,1,75,25` with L at x `24..31`, R `40..50`, y `8..18`.
- Pills, dark discs with a light letter: `MenPresentSeedUp0010` X
  `6,13,19,26`; `MenPresentSeedUp0020` Y `20,13,33,26`;
  `MenOnlineTopBt0020` X `12,10,25,23` (disc `#203928`);
  `MenAltersoldBt0100` Y `1,16,16,31`.
- `(START)` is lettered into `MenBetheartBtLang0000` and
  `MenOnEq01Bt_Lang0022`/`0023` ("Move Out!"), `MenEquip02MrclBt_Lang0001`
  ("OK"), `MenAltersoldUp_Lang0000` ("Convert!").
- In `pause-options.state`, Control Configuration's first card draws
  `gc_01` panel 1; with keyboard prompts (`kiutrace` `prompts keyboard`,
  `KIUTRACE_SCALE=2`) it shows the WASD and 1234 key caps, and going back
  to `prompts console` restores the game's picture on the next frame.

## Fiend's Cauldron on one wide screen (1 December)

From a new file's Chapter 1, retreated (0 hearts; `/mnt/project-files/states/cauldron.state` in the project thread):

- The bottom scene's models by group: bar and dial `MenBetHeartBt0002`, `Bt0005`; Back `Bt9999`; Move Out `Bt0000`; the rest `Bt0003` (pot), `Bt0004` (pan and the hearts bet), `Bt0007`, `Bt0008`, `PtcCmnMenuKamaMizu`, `PtcCmnMenuKamaRestartB`; the ring `Bt0010`.
- `Bt0004`'s nodes: `HNKD`, `Ht000`–`Ht017`, `SaraM`, `effct`, `effct1`, `line`, `num`, `saracount1`. `HNKD` sits off the bottom screen's right edge, around (330..370, 0..30), a white box with the dial's skull; the native screen never shows it. The rest replay hides that node by name. Cutting the rest at the bottom screen's edges instead (as first done) clipped the hearts counter, whose right border is flush with x 320.
- The top screen's shown eye is cleared each frame by a GPU fill of `0x18080000..0x18100000` (RGBA8, width 4) with 0; the right eye's `0x18000000..` and the depth buffers `0x18300000..`/`0x18380000..` (0x00FFFFFF) follow. Everything outside the board is that clear once the dark frame (`polySurface45`) is hidden.
- The pot task's value (+0x6C, `0x1403E60C` in that state) can be poked; the dial's and panel's placements follow it, though the game's own dial and panel keep the value they had. With 0 hearts the dial does not move from 2.0, by keys or drag.


## Chapter Select's top screen for wide windows (1 December)

Issue #53. Measured on the headless Chapter 1 save (`chapters.state`, one
chapter, nothing cleared).

The top model `MenStageselectUp0000` has nodes `NL_U0000`, `PN_U0000`,
`PN_U0001` and `PN_U0002` and five meshes. Mesh 0 (node 0, material `lm03`,
a 512x256 texture) is the whole paper: corner decorations, rainbow band and
the grey board the picture sits on are all painted in it, so the board
cannot be hidden on its own. Mesh 1 (node 0) is the dark rule under the band.
Hiding `PN_U0000` or `PN_U0001` changed nothing visible on this save.
`PN_U0002` is the picture (`Dynamic_00`).

The native Details pass keeps the paper's baked picture shadow and the
picture under the same transform. The outer paper passes replay only
`NL_U0000` from strips outside the shadow and clip to the area outside
the native Details, with a one-pixel overlap for viewport rounding. The title's same-color offset copy is suppressed by
the placed Chapter Select font hook.


The title words are centred text. In the font hook, the record at `r0+0x24`
holds the scale (+0x24, +0x28), the anchor x and y (+0x2C, +0x30), and at
+0x5C the alignment: 0x111 centred, 0x122 right (the records' labels), 0x100
left (their values). "Chapter 1" is drawn at 0.65 with its anchor at
(61.6, 43.1), the chapter's name at 0.9 at (226.6, 44.1); each is drawn twice,
the first an offset copy 1 px to the right. Moving the anchors to x = 200 in
the Title's replay centres the words exactly, whatever their length; they
are stacked, "Chapter XX" above the name, on the band.

New layers (indices 5 and 6, after the existing five, so saved Back and Hint
overrides keep theirs): **Band**, the backdrop cut at [40, 27, 320, 41]
(rainbow and rule between the corner decorations) stretched to the window's
width at y 18..68, and **Board**, the backdrop cut at [52, 70, 320, 112]
widened from the window's left edge past the List's right edge and the
board's own stretched place. Both replay the backdrop's nodes and skip the
top text pass; both sort first among the top layers. A plain-paper patch
over the board was tried first: its tone and hard edges showed.

Picture and Stats share one scale, at most 1:1, from the room between the
List's edges (`fit * pitch`, the right edge of the last Row that fits) and
the room between the band and the List's top. 5:3 and 16:9 both fit five
Rows (right edge 394.4), so both get 0.75; 21:9 fits seven and gets 0.96, held by the room above the List.
Checked at 5:3, 16:9 and 21:9: the band touches both edges, the words'
middle is within 1 px of the window's middle, the picture's art starts at
x 4, and the records' box ends at the List's right edge. The records' words
end where the score ends, left of that edge, since their values are
left-aligned in the game.

## Armory across the window (1 December)

Issue #55, on the headless saves `armory-weapons.state` (Categories),
`armory-weaponlist.state` (Weapons, one Row) and `armory-powers.state`.

Native top-screen boxes, measured by overriding a layer to the whole frame
and hiding the rest (Categories' body is the top screen below its 30-row
hint, Weapons' above its 30-row hint): Categories' weapon with its shadow
(159, 72)–(345, 164), emblem (0, 93)–(136, 213); Weapons' weapon with its
shadow (1, 102)–(212, 205), stats card (0, 25)–(162, 92), description board
(214, 49)–(400, 158), emblem (272, 175)–(331, 210).

The words on the top screen are all drawn by the Details card (mesh-only
layers skip the text pass), so a card that carries words cannot move apart
from it: moving the Stats card alone left "Ranged/Melee/Value" behind, which
is what the earlier layout overrides showed. The Details card, stats card,
description board, emblem and the Powers artwork therefore share one
Placement; only the paper and the weapon, its shadow and the equip flash
move on their own.

Clicks: in the harness, on these list-input Screens `click` is not taken;
`mpress` then `mhover` at a Control is. Every Control on Weapons and Powers
was pressed on the old and the new layout from the same state and the
bottom screen compared: each changed the same way (Order Used, Equipped,
Autofill, the power tabs, OK back to Gear), and Weapons' Back returns to
Categories in the new layout. Powers' Back and the one-Row list's Row change
nothing on this save in either layout. On Categories All and Blade open the
Weapons list and Back returns to Gear; the other tiles are locked.

The paper is `MenEquipUp0100`/`MenEquipUp0200` stretched from the top
screen's body to the window. Its dark label strip (Categories) and ink band
(Weapons, Powers) are part of it and stretch along. Under a one-Row Weapons
List the paper shows; no black block, and no pink fringe on the List's left
edge.

## European build (EUR)

The code map from USA Rev 1 (CTR-P-AKDE, 0004000000030100, this port's build)
to the European build (0004000000030200). The text segment is 0xB950F0 bytes
in USA and 0xB95370 in EUR; both load at 0x00100000, and rodata starts at
0x00C96000 in both.

- Method: 4-word runs with no branch and at most one zero word that occur
  once in each build are anchors (809,184 of them). An anchor whose shift
  (USA address minus EUR address) no neighbour shares is dropped. Runs of
  one shift make 303 segments.
- Where the linker moved a block, an address between two segments is tried
  at every shift in the map and the best one taken (`by-shift`).
- Each address is checked on 17 words, 8 before and 8 after: equal, the same
  branch to a target that maps too, or a pointer into rodata, data or bss
  whose pair is known. 17/17 is certain; 14 to 16 is certain for the place,
  the misses are pointers with no known pair.
- In the data rows below, the two class pointers are 0xA0 higher in EUR;
  the battle UI object and the current menu are at the same address in both.
- Run `scripts/region_map.py` on the two `code.bin`:
  `build USA EUR -o segments.json` writes the 303 segments;
  `map USA EUR 0x92F408 ...` gives each EUR address, both words and the
  score; `check USA EUR` reads the table below and verifies every row.
- Every address the port's hooks use, mapped the same way, is in
  [eur-hooks.md](eur-hooks.md).
- The same for the Japanese build (CTR-P-AKDJ, 0004000000030000), whose
  code, data and bss are laid out further apart, is in
  [jpn-hooks.md](jpn-hooks.md) (`region_map.py --build jpn`).

The 60 FPS patch (`scripts/make_60fps_ips.py`) applies to EUR at the six
addresses in the last rows, which hold the same original words as USA.

| USA Rev 1 | EUR | Word (USA / EUR) | Context | What |
| --- | --- | --- | --- | --- |
| 0x92F408 | 0x92F5A0 | E92D0070 | 17/17 | 2D sprite batch flush (r0 the 2D context) |
| 0x92E4F8 | 0x92E690 | E92D41F0 | 17/17 | 2D pass begin (r1: 0 top, 1 bottom) |
| 0x92EDA8 | 0x92EF40 | E5901038 | 17/17 | adds one quad (x, y, w, h, z) |
| 0x92E214 | 0x92E3AC | E92D4FF0 | 17/17 | 2D list replay (context, from, to): makes the GPU draws |
| 0x60D39C | 0x60D4E8 | E92D4010 | 17/17 | top battle pass: buffer flip |
| 0x60D3EC | 0x60D538 | E92D47F0 | 17/17 | top battle pass |
| 0x60D93C | 0x60DA88 | E92D4FF0 | 17/17 | bottom battle pass |
| 0x60D66C | 0x60D7B8 | E1A00008 | 17/17 | top pass, after every HUD branch |
| 0x60D6B8 | 0x60D804 | 1A00000A | 17/17 | top pass: the message belongs to the bottom screen, skip it |
| 0x60D7E8 | 0x60D934 | E92D43F0 | 17/17 | battle UI, third function of the HUD |
| 0x9F2F90 | 0x9F3214 | E5940004 | 17/17 | score, flush return (the call is `bl 0x9F02BC` in EUR, which ends in `b` flush) |
| 0x9F45FC | 0x9F4880 | EDDF0A44 | 17/17 | health bar, flush return |
| 0x9F4800 | 0x9F4A84 | EEB00A4B | 17/17 | health bar, flush return |
| 0x9F4BD4 | 0x9F4E58 | E5940050 | 17/17 | wings, flush return |
| 0x9F52C8 | 0x9F554C | E5967078 | 17/17 | status icon, flush return |
| 0x9F557C | 0x9F5800 | E5960004 | 17/17 | status icon, flush return |
| 0x725828 | 0x7259C0 | E595103C | 17/17 | console battery, flush return |
| 0xB524B4 | 0xB52734 | E5900000 | 17/17 | test: page flag, bit 0 of [ctx+0x218C] (results page: a guess) |
| 0x9E500C | 0x9E51A4 | E92D47F0 | 17/17 | draws the page of [ctx+0x218C] (dim band, two columns) |
| 0x9E9A14 | 0x9E9BAC | E92D41F0 | 17/17 | narration line, bottom place |
| 0x9E9B94 | 0x9E9D2C | E92D41F0 | 17/17 | narration line, top place (+38, +183) |
| 0x9E2BB4 | 0x9E2D4C | E92D4FF0 | 17/17 | portraits |
| 0x9E3068 | 0x9E3200 | E2855001 | 17/17 | portraits, flush return |
| 0xA182C4 | 0xA18548 | E59400D8 | 17/17 | bottom battle UI: its portraits' object (+0xD8); the call after it is the only one to 0x9E2D4C (EUR) |
| 0xA18100 | 0xA18384 | ED948A7F | 17/17 | bottom battle UI: the illustration's share (+0x1FC) |
| 0xA17F70 | 0xA181F4 | E92D41F0 | 16/17 | bottom battle UI |
| 0xA01A1C | 0xA01CA0 | E92D4FF0 | 17/17 | pause screen (bottom) |
| 0xA0E6D8 | 0xA0E95C | E5902004 | 17/17 | PAUSED label (top) |
| 0xB52774 | 0xB529F4 | E5900000 | 17/17 | test: paused, [ctx+0x243C] & 0x801 |
| 0x722A50 | 0x722BE8 | E92D4FF0 | 17/17 | dialogs, bottom pass |
| 0x7255AC | 0x725744 | E92D43F0 | 17/17 | dialogs, top pass |
| 0x7226C4 | 0x72285C | E92D41F0 | 17/17 | dialogs, touch and keys |
| 0xA3B9AC | 0xA3BC30 | E92D41F0 | 17/17 | menu holder: builds a menu of MENUID r1 |
| 0xA377A4 | 0xA37A28 | E92D4070 | 14/17 | menu body constructor |
| 0xA36298 | 0xA3651C | E5C5072C | 17/17 | stores MENUID at body+0x72C |
| 0x71819C | 0x718334 | E92D4070 | 17/17 | sets the current menu holder |
| 0xBB79F4 | 0xBB7C74 | E59F0040 | 17/17 | current menu singleton |
| 0x950E7C | 0x951014 | E92D4070 | 17/17 | MENUID by name hash |
| 0x60DB64 | 0x60DCB0 | E5D40000 | 17/17 | narration band, flush return |
| 0x60DB98 | 0x60DCE4 | E3580000 | 17/17 | narration text, flush return |
| 0xA192E4 | 0xA19568 | EE180A10 | 17/17 | chapter title text, flush return |
| 0xA30D00 | 0xA30F84 | E92D47F0 | 17/17 | battle commands (power) |
| 0xA17A10 | 0xA17C94 | E92D5FF0 | 17/17 | power panel update |
| 0x6D26C0 | 0x6D280C | EB10FED4 / EB10FF21 | 17/17 | check point: a `bl` to a different target in each build (the words differ) |
| 0xEE3098 | 0xEE3098 | - | literal 1/1 | battle UI object; `[+0x140]` is its 2D context |
| 0xE6F928 | 0xE6F928 | - | literal 1/1 | current menu; `[+0x64]` is the holder |
| 0xCFC5C0 | 0xCFC660 | - | literal 2/2 | the holder's class (pool of 0xA3BC30 in EUR) |
| 0xCFC314 | 0xCFC3B4 | - | literal 3/3 | the menu body's class; MENUID is a byte at body+0x72C |
| 0x48A7E4 | 0x48A87C | E3A0001E | 17/17 | 60 FPS patch: `mov r0,#30` → `#60` |
| 0x48A7EC | 0x48A884 | E3A00002 | 17/17 | 60 FPS patch: `mov r0,#2` → `#1` |
| 0x91041C | 0x9105B4 | E2022001 | 17/17 | 60 FPS patch: `and r2,r2,#1` → `mov r2,#0` |
| 0x828E8C | 0x829024 | E08160A0 | 17/17 | 60 FPS patch: `add r6,r1,r0,lsr #1` → `add r6,r1,r0` |
| 0x828E30 | 0x828FC8 | 40000000 | 17/17 | 60 FPS patch: 2.0 → 1.0 (`3F800000`) |
| 0x57A98C | 0x57AA5C | E1D80FA0 | 17/17 | 60 FPS patch: `bics r0,r8,r0,lsr #31` → `movs r0,r8` (Chapter 8 jump-pad lip) |

## Fiend's Cauldron's hearts counter and Move Out fade (3 December)

From a Cauldron at 5.7 with 1583 hearts:

- `MenBetHeartBt0004`'s hearts counter on the bottom screen: `saracount1` (the red box) around (221, 144, 102, 28), `num` (the number) around (248, 149, 64, 18); `line` runs from the pan to it. The `HEARTS_COUNTER` source box is (218, 142, 104, 32).
- The top's hearts box (the hearts there are, 997178 here) is drawn from the top scene's layer 0xB: the pad, its two hearts and the dark swooshes behind are `MenBetheartUp0000`'s `NN_U0000` node, at around (162, 30, 76, 63) on the top screen with the swooshes out to (158, 21) and (245, 95); the number is `MenBetheartUp0004`'s `nm`. `MenBetheartUp0001` (`heart`) and `0002` (`heart00`, six of them) draw nothing at rest. The frame around the pad is part of `polySurface45`, the picture's background. `polySurface44` is the board's ghosts and chests, `49` its shading, `50` its paper. The `HEARTS_BOX` source box is (161, 29, 77, 64).
- The top scene's layer 0xC holds `MenBetheartUp0003`, one node `fade`: the full-screen quad the game fades to black after Move Out. Drawn in the picture's pass (its viewport and cropped camera) and again in the panel's (the whole viewport, the camera moved and scaled for the panel), it showed as a dark box offset from the picture, darker where the two overlapped, and the bottom's parts replayed after it stayed bright.

## Main Menu top-screen artwork by Cursor

`crates/zakuro-core/src/aim_mouse/screen_transform.rs::MAIN_TOP` groups the
headings and black icons into one Page title and one Silhouette Layer.
The first entry for each Layer keeps its saved key.

| Highlight | Model | Page title nodes | Silhouette nodes |
| --- | --- | --- | --- |
| Solo | `MenTopUp0000` | `NN_U0007` | `NN_U0009` |
| Together | `MenTopUp0001` | `NN_U0007` | `NN_U0300`, `NN_U0000_3` |
| Vault | `MenTopUp0002` | `NN_U0007` | `NN_U1005` |
| StreetPass | `MenTopUp0003` | `NN_U0000` | `NN_U0107`, `NN_U00063` |
| Options | `MenTopUp0004` | `NN_U0007` | `NN_U0009`, `NN_U00058`, `NN_U00059`, `NN_U00060` |
| Back | `MenTopUp0006` | `NN_U0006` | |

`MenTopUp0010:NN_U0008` supplies the shared Title flourish. The other
artwork in these models keeps its existing ownership.

## Headless shots without the port's layout (9 December)

Chapter Select shots from `kiutrace` showed the title's words on a
shrunken copy of the band, with its dark rule, over the full-width band,
and Back and the Gear Hint strip in places that changed with the aspect.
The game does not draw that: the frontend starts every launch from
`kiu/menu-layout.toml` (`crates/zakuro/src/lib.rs`, `default_layout`) and
passes its Layer rules to `set_editor_overrides`, but `kiutrace` never
read that file. Without rules the Band, Title, Label, Back and Hint strip
fall back to unruled boxes (the Band at about [136, 17, 154, 20] at 16:9);
the full-width band under them is the backdrop pass. `MenStageselectUp0000`
(`NL_U0000`, `PN_U0000`..`PN_U0002`) and `MenStageselectUp0001` (the
laurels, `MN_U0000`, `MN_U0003`) are the only top models; the Title and
Label replays already hide the backdrop's nodes. The harness command
`portlayout`, after `menutop`, applies the committed rules: the band spans
the window, and only the words and laurels sit on it.

## Memory & heap expansion anchors (9 December)

Kid Icarus: Uprising boots with `sys_mode = 0` (64 MiB Application FCRAM,
Old3DS `kernel_version = 0x220`, linear base `0x1400_0000`). At startup:

- `FUN_00100e9c`: reads `CONFIG_MEM + 0x40` (`app_bytes` via `FUN_00101e04`),
  subtracts committed memory (`FUN_00100e48` / `svc 0x3A`), allocates a
  `0xB4000` (720 KiB) regular heap at `0x0800_0000`, and allocates all
  remaining Application FCRAM into the linear heap at `0x1400_0000`.
- `FUN_0010452c`: creates the game's `MemoryCenter` partitions via
  `FUN_0010f4d0(center, name, size, align1, align2, is_linear)` (USA
  `0x0010_F4D0`, EUR `+28`, JPN `-36`), totaling 48.60 MiB on retail 64 MiB
  FCRAM (~300 KiB spare):
  - `InstancePartition`: `0x008F_FFFF` (9.00 MiB)
  - `ResourcePartition`: `0x01C6_6665` (28.40 MiB)
  - `VideoDevice`: `0x0039_1EB7` (3.57 MiB)
- `FUN_00463634(policy, quota)` (USA `0x0046_3634`, EUR `+152`, JPN `-264`):
  sets a child policy's byte quota (`policy + 0x8` points to the NUL-terminated
  policy name string at `policy + 0x10`). Under `VideoDevice`, `commandVideo`
  has a retail quota of `0x13_3333` (1.20 MiB).
- `0x0010_18E8`: `mov r5, #0x4B000` (`E3A05A4B`), stored to `[sp, #0x34]` at
  `0x0010_18F8` as the startup GPU command-list buffer size. Stopping at
  `0x0010_18EC` (EUR `+28`, JPN `-36`) sets `r5 = 0x20_0000` (2 MiB).
- `FUN_00102c50(manager)`: the only other reader of `app_bytes`, once at
  startup. It sets the applet manager's byte `+1` when the size is at most
  `0x500_0000` (80 MiB), so 112 MiB turned library applets off.

The applet manager is a static at `0x00D6_389C` (instance `FUN_00155284`,
pointer `0x00D6_3894`): `+0` checked, `+1` applets allowed, `+2` the applet
asked for, `+3` the last one that ran. Byte `+1` gates nothing but applets:
the software keyboard (`FUN_001eb7f0`, its result `FUN_001eca40`), the Mii
picker (`FUN_001eb6a4`), the two error screens (`FUN_00919d24`,
`FUN_00919da4`, their results `FUN_00b49968`, `FUN_00b499a0`), and the main
loop's launch of a requested one (`0x0010_3968`, `0x0010_39A8`; EUR `+28`,
JPN `-36`). The port stops at `0x0010_3968` (`r5` = manager) and sets the
byte on expanded boots.

Booting KIU with 128 MiB FCRAM redistributed as 112 MiB Application / 8 MiB
System / 8 MiB Base keeps all three regions (including `Base` / `SharedFont` at
`0x1B80_2000`) strictly inside the 128 MiB Old3DS linear window
(`0x1400_0000..0x1C00_0000`), so KIU's `osConvertVirtToPhys` and GSP linear
address translation resolve `SharedFont` glyph sheets cleanly. Expanding
`InstancePartition` (+4 MiB), `ResourcePartition` (+16 MiB), `VideoDevice`
(+8 MiB), and `commandVideo` (+6 MiB) in
`crates/zakuro-core/src/aim_mouse/port_arena.rs` allows both the enlarged
`menuResource` (`0x2C_0000`) and both 2 MiB GPU command lists to allocate
natively inside KIU's own heap with zero out-of-heap stand-in swapping.

## Top-screen pieces by node (22 December)

What each node (`meshN`: the Nth unnamed mesh) of a top model draws, back to
front, probed with `only` in kiutrace. The Layers are the `*_TOP` tables in
`screen_transform.rs`; `TOP_CUTS` holds the boxes of pieces that share a mesh,
`TOP_WORDS` the strings by where they are anchored.

| Screen | Layer | Model | Nodes |
| --- | --- | --- | --- |
| Together | Paper background | `MenOnlineTopUp0000` | the rest |
| Together | Paper left leaves | `MenOnlineTopUp0000` | `mesh1` |
| Together | Paper right leaves | `MenOnlineTopUp0000` | `mesh2` |
| Together | Paper sword | `MenOnlineTopUp0000` | `mesh2` |
| Together | Paper left ornament | `MenOnlineTopUp0000` | `mesh3` |
| Together | Paper wing | `MenOnlineTopUp0000` | `mesh4` |
| Together | Paper right ornament | `MenOnlineTopUp0000` | `mesh5` |
| Together | Paper black sword | `MenOnlineTopUp0000` | `mesh5` |
| Together | Paper emblem | `MenOnlineTopUp0000` | `mesh6` |
| Together | Far Away globe | `MenOnlineTopUp0001` | the rest |
| Together | Far Away fighter 1 | `MenOnlineTopUp0001` | `fighter_01`, `f01L`, `f01_ctr`, `f01R` |
| Together | Far Away fighter 2 | `MenOnlineTopUp0001` | `fighter_02`, `f02L`, `f01_ctr1`, `f02R` |
| Together | Far Away fighter 3 | `MenOnlineTopUp0001` | `fighter_03`, `f03L`, `f01_ctr2`, `f03R` |
| Together | Hint bar | `MenOnlineTopUp8888` | `mesh0` |
| Together | Title icon | `MenOnlineTopUp8888` | `mesh1` |
| Together | Title icon lines | `MenOnlineTopUp8888` | `mesh2` |
| Together | Corner decoration | `MenOnlineTopUp8888` | `mesh3` |
| Together | Title flourish | `MenOnlineTopUp8888` | `mesh4` |
| Together | Page title | `MenOnlineTopUp8888` | the rest |
| Together | Stats card | `MenOnlineTopUp9999` | the rest |
| Together | Stats bar 1 | `MenOnlineTopUp9999` | `subBase_99` |
| Together | Stats bar 2 | `MenOnlineTopUp9999` | `subBase_99` |
| Together | Stats bar 3 | `MenOnlineTopUp9999` | `subBase_99` |
| Together | Stats icon 1 | `MenOnlineTopUp9999` | `icon_99` |
| Together | Stats icon 2 | `MenOnlineTopUp9999` | `icon_99` |
| Together | Stats icon 3 | `MenOnlineTopUp9999` | `icon_99` |
| Together | Stats crown | `MenOnlineTopUp9999` | `king_99` |
| Together | Battle Stats title | `MenOnlineTopUp9999` | `lang_99` |
| Together | Nearby house | `MenOnlineTopUp0002` | the rest |
| Together | Nearby fighter 1 | `MenOnlineTopUp0002` | `fighter_04`, `cc4L`, `ctr6`, `cc4R` |
| Together | Nearby fighter 2 | `MenOnlineTopUp0002` | `fighter_05`, `cc5L`, `cc5R`, `ctr5` |
| Together | Gear fighter 1 | `MenOnlineTopUp0003` | `buki1`, `cc1`, `cc1L`, `cc1R`, `kiseki1` |
| Together | Gear fighter 2 | `MenOnlineTopUp0003` | `buki2`, `cc2`, `cc2L`, `cc2R`, `kiseki2` |
| Together | Gear fighter 3 | `MenOnlineTopUp0003` | `buki3`, `cc3`, `cc3L`, `cc3R`, `kiseki3` |
| Together | Back arrow | `MenOnlineTopUp0004` | the rest |
| Together | Stick tally | `MenOnlineTopUp9991` | the rest |
| Together | Knife tally | `MenOnlineTopUp9992` | the rest |
| Together | Sword tally | `MenOnlineTopUp9993` | the rest |
| Together | Medal tally | `MenOnlineTopUp9994` | the rest |
| Together | Gem tally | `MenOnlineTopUp9995` | the rest |
| Together | Crown tally | `MenOnlineTopUp9996` | the rest |
| Main Menu (split off the Ornaments) | Paper background | `MenTopUp0010` | `DN_U0000` |
| Main Menu (split off the Ornaments) | Ink wash | `MenTopUp0000` | `NN_U0006` |
| Main Menu (split off the Ornaments) | Ornaments | `MenTopUp00*` | the rest |
| Main Menu (split off the Ornaments) | Picture wash | `MenTopUp0001` | `NN_U0000` |
| Main Menu (split off the Ornaments) | Picture wash | `MenTopUp0002` | `NN_U0006` |
| Main Menu (split off the Ornaments) | Picture wash | `MenTopUp0003` | `NN_U0006` |
| Main Menu (split off the Ornaments) | Picture wash | `MenTopUp0004` | `NN_U0006` |
| Main Menu (split off the Ornaments) | Torn curtain | `MenTopUp0002` | `NN_U0003` |
| Main Menu (split off the Ornaments) | Right border | `MenTopUp0002` | `NN_U0002`, `NN_U00032` |
| Main Menu (split off the Ornaments) | Right border | `MenTopUp0004` | `NN_U0008` |
| Main Menu (split off the Ornaments) | Right border | `MenTopUp0007` | `NN_U0002_1` |
| Main Menu (split off the Ornaments) | Left border | `MenTopUp0002` | `NN_U0004`, `NN_U00042` |
| Main Menu (split off the Ornaments) | Corner flourish | `MenTopUp0000` | `NN_U0004`, `PN_U0004` |
| Main Menu (split off the Ornaments) | Corner flourish | `MenTopUp0001` | `NN_U0004`, `PN_U0004` |
| Main Menu (split off the Ornaments) | Corner flourish | `MenTopUp0004` | `NN_U0007_1` |
| Main Menu (split off the Ornaments) | Corner flourish | `MenTopUp0007` | `NN_U0007` |
| Main Menu (split off the Ornaments) | Winged laurel | `MenTopUp0000` | `NN_U0005` |
| Main Menu (split off the Ornaments) | Winged laurel | `MenTopUp0001` | `NN_U0005` |
| Main Menu (split off the Ornaments) | Winged laurel | `MenTopUp0002` | `NN_U0005`, `NN_U00052` |
| Main Menu (split off the Ornaments) | Winged laurel | `MenTopUp0003` | `NN_U0005` |
| Main Menu (split off the Ornaments) | Winged laurel | `MenTopUp0004` | `NN_U0005`, `PN_U0005` |
| Main Menu (split off the Ornaments) | Winged laurel | `MenTopUp0005` | `NN_U0005` |
| Main Menu (split off the Ornaments) | Wing | `MenTopUp0000` | `NN_U0003`, `PN_U0003` |
| Main Menu (split off the Ornaments) | Wing | `MenTopUp0001` | `NN_U0003`, `PN_U0003` |
| Main Menu (split off the Ornaments) | Wing | `MenTopUp0003` | `NN_U0003`, `PN_U0003` |
| Main Menu (split off the Ornaments) | Wing | `MenTopUp0005` | `NN_U0003`, `PN_U0003` |
| Main Menu (split off the Ornaments) | Thorn tree | `MenTopUp0000` | `NN_U0002`, `PN_U0002` |
| Main Menu (split off the Ornaments) | Thorn tree | `MenTopUp0001` | `NN_U0002`, `PN_U0002` |
| Main Menu (split off the Ornaments) | Thorn tree | `MenTopUp0003` | `NN_U0002`, `PN_U0002` |
| Main Menu (split off the Ornaments) | Thorn tree | `MenTopUp0004` | `NN_U0002`, `PN_U0002` |
| Main Menu (split off the Ornaments) | Thorn tree | `MenTopUp0007` | `NN_U0002`, `PN_U0002` |
| Main Menu (split off the Ornaments) | Garland | `MenTopUp0000` | `NN_U0000_2`, `PN_U0000_2` |
| Main Menu (split off the Ornaments) | Garland | `MenTopUp0001` | `NN_U0000_2`, `PN_U0000_2` |
| Main Menu (split off the Ornaments) | Garland | `MenTopUp0002` | `NN_U0000_2`, `PN_U0000_2` |
| Main Menu (split off the Ornaments) | Garland | `MenTopUp0003` | `NN_U0000_2`, `PN_U0000_2` |
| Main Menu (split off the Ornaments) | Garland | `MenTopUp0004` | `NN_U0000_2`, `PN_U0000_2` |
| Main Menu (split off the Ornaments) | Garland | `MenTopUp0005` | `NN_U0000_2`, `PN_U0000_2` |
| Main Menu (split off the Ornaments) | Leaf sprig | `MenTopUp0000` | `NN_U0000_1`, `PN_U0000_1` |
| Main Menu (split off the Ornaments) | Leaf sprig | `MenTopUp0001` | `NN_U0000_1`, `PN_U0000_1` |
| Main Menu (split off the Ornaments) | Leaf sprig | `MenTopUp0002` | `NN_U0000_1`, `PN_U0000_1` |
| Main Menu (split off the Ornaments) | Leaf sprig | `MenTopUp0003` | `NN_U0000_1`, `PN_U0000_1` |
| Main Menu (split off the Ornaments) | Leaf sprig | `MenTopUp0004` | `NN_U0000_1`, `PN_U0000_1` |
| Main Menu (split off the Ornaments) | Ground | `MenTopUp0010` | `NN_U0001` |
| Main Menu (split off the Ornaments) | AR card | `MenTopUp0007` | `NN_U0020` |
| Main Menu (split off the Ornaments) | AR figure | `MenTopUp0007` | `NN_U0001`, `NN_U00064` |
| Main Menu (split off the Ornaments) | How to Play book | `MenTopUp0005` | `NN_U0001` |
| Main Menu (split off the Ornaments) | How to Play title | `MenTopUp0005` | `NN_U0000` |
| Main Menu (split off the Ornaments) | AR title | `MenTopUp0007` | `NN_U0000` |
| Main Menu (split off the Ornaments) | Back arrow | `MenTopUp0006` | `NN_U0001` |
| Main Menu (split off the Ornaments) | Title flourish | `MenTopUp0010` | `NN_U0008` |
| Main Menu (split off the Ornaments) | Page title | `MenTopUp0000` | `NN_U0007` |
| Main Menu (split off the Ornaments) | Silhouette | `MenTopUp0000` | `NN_U0009` |
| Main Menu (split off the Ornaments) | Page title | `MenTopUp0001` | `NN_U0007` |
| Main Menu (split off the Ornaments) | Page title | `MenTopUp0002` | `NN_U0007` |
| Main Menu (split off the Ornaments) | Page title | `MenTopUp0003` | `NN_U0000` |
| Main Menu (split off the Ornaments) | Page title | `MenTopUp0004` | `NN_U0007` |
| Main Menu (split off the Ornaments) | Page title | `MenTopUp0006` | `NN_U0006` |
| Main Menu (split off the Ornaments) | Silhouette | `MenTopUp0001` | `NN_U0300`, `NN_U0000_3` |
| Main Menu (split off the Ornaments) | Silhouette | `MenTopUp0002` | `NN_U1005` |
| Main Menu (split off the Ornaments) | Silhouette | `MenTopUp0003` | `NN_U0107`, `NN_U00063` |
| Main Menu (split off the Ornaments) | Silhouette | `MenTopUp0004` | `NN_U0009`, `NN_U00058`, `NN_U00059`, `NN_U00060` |
| Armory — Redeem Hearts | Paper background | `MenAlterbuyUp0100` | the rest |
| Armory — Redeem Hearts | Showcase weapon shadow | `MenAlterbuyUp0101` | `NN_U0004` |
| Armory — Redeem Hearts | Weapon showcase | `MenAlterbuyUp0101` | the rest |
| Armory — Redeem Hearts | Showcase emblem | `MenAlterbuyUp0101` | `NN_U0000` |
| Armory — Redeem Hearts | Showcase board | `MenAlterbuyUp0101` | `NN_U0007`, `NN_U0008` |
| Armory — Redeem Hearts | Showcase stats card | `MenAlterbuyUp0101` | `NN_U0009` |
| Armory — Redeem Hearts | Hearts | `MenAlterbuyUp0102` | the rest |
| Armory — Redeem Hearts | Price tag | `MenAlterbuyUp0103` | the rest |
| Armory — Redeem Hearts | Back arrow | `MenAlterbuyUp0104` | the rest |
| Armory — Convert to Hearts | Paper background | `MenAltersoldUp0100` | the rest |
| Armory — Convert to Hearts | Shadow of the weapon | `MenAltersoldUp0101` | `NN_U0002` |
| Armory — Convert to Hearts | Weapon | `MenAltersoldUp0101` | the rest |
| Armory — Convert to Hearts | Category emblem | `MenAltersoldUp0101` | `NN_U0000` |
| Armory — Convert to Hearts | Description board | `MenAltersoldUp0101` | `NN_U0004`, `NN_U0009` |
| Armory — Convert to Hearts | Stats card | `MenAltersoldUp0101` | `NN_U0003` |
| Armory — Convert to Hearts | Value card | `MenAltersoldUp0103` | the rest |
| Armory — Convert to Hearts | Heart bar | `MenAltersoldUp0104` | the rest |
| Armory — Convert to Hearts | Arrow 1 | `MenAltersoldUp0104` | `NN_U0001` |
| Armory — Convert to Hearts | Arrow 2 | `MenAltersoldUp0104` | `NN_U0002` |
| Armory — Convert to Hearts | Arrow 3 | `MenAltersoldUp0104` | `NN_U0003` |
| Armory — Convert to Hearts | Heart value | `MenAltersoldUp0104` | `NN_U0004`, `NN_U00010` |
| Armory — Convert to Hearts | Heart cup | `MenAltersoldUp0104` | `HeartmakerM`, `IklsM`, `red` |
| Armory — Convert to Hearts | Heart total | `MenAltersoldUp0105` | the rest |
| Armory — Convert to Hearts | Bonus board | `MenAltersoldUp0106` | the rest |
| Armory — Categories | Paper background | `MenEquipUp0100` | the rest |
| Armory — Categories | Hint bar | `MenEquipUp0100` | `nn_b0001` |
| Armory — Categories | Category emblem | `MenEquipUp0101` | `NN_U0000` |
| Armory — Categories | Weapon shadow | `MenEquipUp0101` | `NN_U0002` |
| Armory — Categories | Weapon | `MenEquipUp0101` | `NN_U0001` |
| Armory — Categories | Back arrow | `MenEquipUp0003` | the rest |
| Armory — Fuse Weapons | Paper background | `MenAltermixUp0000` | `NN_U0000` |
| Armory — Fuse Weapons | Ornament | `MenAltermixUp0000` | `NN_U01` |
| Armory — Fuse Weapons | Weapon A | `MenAltermixUp0000` | `NN_U0003` |
| Armory — Fuse Weapons | Weapon B | `MenAltermixUp0000` | `NN_U0005` |
| Armory — Fuse Weapons | Filled bonus slots | `MenAltermixUp0000` | `NN_U0009` |
| Armory — Fuse Weapons | Weapon A bonus slots | `MenAltermixUp0000` | `MN_U0001`, `MN_U0002`, `MN_U0003`, `MN_U0004`, `MN_U0005`, `MN_U0006` |
| Armory — Fuse Weapons | Weapon B bonus slots | `MenAltermixUp0000` | `MN_U0007`, `MN_U0008`, `MN_U0009`, `MN_U0010`, `MN_U0011`, `MN_U0012` |
| Armory — Fuse Weapons | Result bar | `MenAltermixUp0000` | `NN_U0008` |
| Armory — Fuse Weapons | Result rings | `MenAltermixUp0000` | `cir`, `cir1` |
| Armory — Fuse Weapons | Result rays | `MenAltermixUp0000` | `light`, `light1`, `light2`, `light3` |
| Armory — Fuse Weapons | Result shadow | `MenAltermixUp0000` | `NN_U0001` |
| Armory — Fuse Weapons | Result weapon | `MenAltermixUp0000` | `NN_U0002` |
| Armory — Fuse Weapons | Sparkles | `PtcCmnMenuAlterMix` | the rest |
| Armory — Fuse Weapons | Weapon A shade | `MenAltermixUp0000` | `NN_U0006` |
| Armory — Fuse Weapons | Weapon B shade | `MenAltermixUp0000` | `NN_U0007` |
| Armory — Powers | Paper background | `MenEquipUp0200` | the rest |
| Armory — Powers | Power set board | `MenEquipUp0202` | the rest |
| Armory — Powers | Power preview | `MenEquipUp0210` | `NN_U0000` |
| Armory — Powers | Power grid | `MenEquipUp0210` | `NN_U0000` |
| Armory — Powers | Power shape | `MenEquipUp0210` | `ML_B0000` |
| Armory — Powers | Description background | `MenEquipUp0210` | `Wbase` |
| Armory — Powers | Rotate piece | `MenEquipUp0211` | the rest |
| Treasure Hunt | Frame | `MenStockroomUp0000` | the rest |
| Treasure Hunt | Reward icon | `MenStockroomUp0014` | `NN_U0000` |
| Treasure Hunt | Description paper | `MenStockroomUp0002` | the rest |
| Treasure Hunt | Power bar | `MenStockroomUp0001` | the rest |
| Treasure Hunt | Title frame | `MenStockroomUp0001` | `NN_U0000` |
| Treasure Hunt | Reward icon backing | `MenStockroomUp0014` | the rest |
| Music Gallery | Backdrop | `MenCollectionTopUp0000` | the rest |
| Music Gallery | Backdrop chest and key | `MenCollectionTopUp0000` | `box` |
| Music Gallery | Backdrop left leaves | `MenCollectionTopUp0000` | `Lkage` |
| Music Gallery | Backdrop right leaves | `MenCollectionTopUp0000` | `Rkage` |
| Music Gallery | Backdrop left vine | `MenCollectionTopUp0000` | `Lkazari` |
| Music Gallery | Backdrop right vine | `MenCollectionTopUp0000` | `Rkazari` |
| Music Gallery | Backdrop notes | `MenCollectionTopUp0000` | `onpu` |
| Music Gallery | Figure | `MenColSdtstMusicUp0001` | the rest |
| Music Gallery | Hint bar | `MenColSdtstMusicUp0002` | `mesh7` |
| Music Gallery | Track box | `MenColSdtstMusicUp0002` | the rest |
| Music Gallery | Title icon | `MenColSdtstMusicUp0002` | `mesh4`, `mesh5`, `mesh6` |
| Music Gallery | Title flourish | `MenColSdtstMusicUp0002` | `mesh8` |
| Music Gallery | Page title | `MenColSdtstMusicUp0002` | `mesh9` |
| Offering | Sky | `MenColGifUp0000` | the rest |
| Offering | Sky beams | `MenColGifUp0000` | `NN_U0001`, `NN_U0007` |
| Offering | Sky rainbow | `MenColGifUp0000` | `NN_U0004` |
| Offering | Sky halo | `MenColGifUp0000` | `cir`, `cir1` |
| Offering | Sky light | `MenColGifUp0000` | `NN_U0005`, `NN_U0006` |
| Offering | Palutena | `BosPalu00` | the rest |
| Offering | Heart bar | `MenColGifUp0002` | the rest |
| Records | Backdrop | `MenCollectionTopUp0000` | the rest |
| Records | Backdrop chest and key | `MenCollectionTopUp0000` | `box` |
| Records | Backdrop left leaves | `MenCollectionTopUp0000` | `Lkage` |
| Records | Backdrop right leaves | `MenCollectionTopUp0000` | `Rkage` |
| Records | Backdrop left vine | `MenCollectionTopUp0000` | `Lkazari` |
| Records | Backdrop right vine | `MenCollectionTopUp0000` | `Rkazari` |
| Records | Backdrop notes | `MenCollectionTopUp0000` | `onpu` |
| Records | Picture | `MenCollectionTopUp0003` | the rest |
| Records | Quill | `MenCollectionTopUp0003` | `mesh1` |
| Records | Up0004 | `MenCollectionTopUp0004` | the rest |
| Records | Emblem | `MenCollectionTopUp0005` | the rest |
| Records | Hint bar | `MenCollectionTopUp0005` | `mesh3` |
| Records | Title flourish | `MenCollectionTopUp0005` | `mesh4` |
| Records | Page title | `MenCollectionTopUp0005` | `mesh5` |
| I'm Finished! | Backdrop | `MenContinueUp0000` | the rest |
| I'm Finished! | Title plate | `MenContinueUp0001` | `yarare_base` |
| I'm Finished! | Title | `MenContinueUp0001` | `yarare`, `yarare_base` |
| I'm Finished! | Score card | `MenContinueUp0001` | the rest |
| I'm Finished! | Card lines | `MenContinueUp0001` | `sen` |
| I'm Finished! | Heart icon | `MenContinueUp0001` | `heart`, `heartFukuro` |
| I'm Finished! | Loot icon | `MenContinueUp0001` | `takaraBox` |
| Idol Toss | Backdrop | `MenColVisionUp0000` | the rest |
| Idol Toss | Light beam | `MenColVisionUp0000` | `pPlane1` |
| Idol Toss | Tower | `MenColVisionUp0000` | `NN_B0008` |
| Idol Toss | Hanging tower | `MenColVisionUp0000` | `NN_B0009` |
| Idol Toss | Left vine | `MenColVisionUp0000` | `polySurface1` |
| Idol Toss | Corner ivy | `MenColVisionUp0000` | `NN_B0007` |
| Idol Toss | Back arrow | `MenColVisionUp0003` | the rest |
| Idol Toss | Idol | `Dol*` | the rest |
| Profile Yes/No, Birthday Entry | Paper background | `MenSelFileUp0001` | `NN_U0000` |
| Profile Yes/No, Birthday Entry | Paper lines | `MenSelFileUp0001` | `NN_U0001` |
| Profile Yes/No, Birthday Entry | Paper wash | `MenSelFileUp0001` | `NN_U0002` |
| Profile Yes/No, Birthday Entry | Coloured ribbons | `MenSelFileUp0001` | `NN_U0004`, `NN_U0010` |
| Profile Yes/No, Birthday Entry | Coloured crest | `MenSelFileUp0001` | `NN_U0009` |
| Profile Yes/No, Birthday Entry | Feather decoration | `MenSelFileUp0001` | `NN_U0007` |
| Profile Yes/No, Birthday Entry | Ground | `MenSelFileUp0001` | `NN_U0003` |
| Profile Yes/No, Birthday Entry | Top-left decoration | `MenSelFileUp0001` | `NN_U0005` |
| Profile Yes/No, Birthday Entry | Bottom-right decoration | `MenSelFileUp0001` | `NN_U0006` |
| Profile Yes/No, Birthday Entry | Right-edge decoration | `MenSelFileUp0001` | `NN_U0007_1` |
| Profile Yes/No, Birthday Entry | Ornaments | `MenSelFileUp0001` | the rest: `Bg0007` the card, `FileNum01`-`03` the numeral, `MiiDynamic0000` (drew nothing) |
| Profile Yes/No, Birthday Entry | Zodiac sign | `MenSelFileUp0001` | `NN_B0004` |
| Profile Yes/No, Birthday Entry | Red box | `MenSelFileUp0002` | the rest |

Drawn as one, so they stay one Layer: each Together fighter with its weapon and
trail, the nine pictures of a tally row (`MenOnlineTopUp9991`..`6`, one mesh
each), Treasure Hunt's Palutena with the sky and frame (`MenStockroomUp0000`),
both filled bonus slots of Fuse Weapons, and Treasure Hunt's reward name with
its level (one string). `MenCollectionTopUp0004` on Records and Music Gallery drew
nothing where probed, nor did `MenEquipUp0003` on Armory — Weapons with Back outlined.

## Together's stats button and words (22 December)

Run in kiutrace from a state on Together (screen 34) with the USA dump.

- 3DS X shows and hides the stats, the same as a touch on `MenOnlineTopBt0004`
  (native box 146,0,174,32). Held for 90 frames it toggles once. The game does
  this itself: no address or patch is needed, only the Change View binding.
- The button's words ("Show/Hide Stats") are one font string on the bottom
  screen, not meshes, so a replay of the model draws a plate with only the prompt.
  `WORD_CONTROLS` names it, and its text goes through the guard band with the plate.
- The three labels and three numbers of the Stats card are font strings too, with
  their own Layers. In a layout saved before they were split off, or with only the
  card or bars edited, they had no edit and drew at the default place.
- At windows wider than 5:3 the default words are anchored to the window's span and
  the card to its top left, so the numbers already drift from the card at 21:9
  in the port's own layout.

## Options family top-screen node ownership (22 December)

Probed with `kiutrace` `only` from states navigated out of `N_main.state` on the USA dump.

Shared backdrop (`MenOptionTopUp0000` on Options, Other, Profile and SpotPass Dialog; `MenOptionControlUp0000` on Controls; `MenOptionCtlTpnUp0000` on Reticle/Camera; `MenOptionSoundUp0000` on Volume):

| Layer | Nodes |
| --- | --- |
| Paper background | `NN_U1000` |
| Paper lines | `NN_U0001` |
| Paper wash | `NN_U0002` |
| Big gear | `NN_U00010` |
| Corner flourish | `NN_U0100` |
| Top-right thorns | `NN_U0000` |
| Left leaves | `NN_U0004`, `PN_U0004` |
| Far-left leaves | `PN_U0005` |
| Right thorns | `PN_U0001` |
| Right leaves | `PN_U0000` |
| Lower ornaments | `NN_U0005` |
| Ornaments | the rest (`NN_U0003`, `NN_U0006`, `NN_U0010`, `L1` — drew nothing / off) |
| Page title | `PN_U00035` (`MenOptionTopUp0000`) / `PN_U0003` (`Control`, `CtlTpn`, `Sound`) |
| Title gears | `NN_U00058`, `NN_U00060`, `NN_U00059`, `NN_U0009` |

Button pictures:

| Screen | Layer | Model | Nodes |
| --- | --- | --- | --- |
| Options | Controls 3DS top | `MenOptionTopUp0001` | `pCube3` |
| Options | Controls screen target | `MenOptionTopUp0001` | `mark3` |
| Options | Controls screen Pit | `MenOptionTopUp0001` | `mark0`, `mark1`, `mark2` |
| Options | Controls picture | `MenOptionTopUp0001` | the rest (`pCube1`, 3DS bottom) |
| Options | Controls stylus | `MenOptionTopUp0001` | `pen_1` |
| Options | Volume picture | `MenOptionTopUp0002` | the rest (`mark00`, treble clef) |
| Options | Volume notes | `MenOptionTopUp0002` | `mark01`–`mark05` |
| Options | Other picture | `MenOptionTopUp0003` | the rest (`mark00`, `mark06`, `mark07`, layered wrench) |
| Options | Other sparkle | `MenOptionTopUp0003` | `mark_1` |
| Other | Profile left wing / right wing / torso / laurel | `MenOptionOtherUp0001` | `NN_U0001` / `NN_U0004` / `NN_U0003` / `NN_U0002` (`NN_U0000` head stays in Profile picture) |
| Other | Subtitles 3DS top / text | `MenOptionOtherUp0002` | `pCube3` / `NN_U00010`, `NN_U00011` (`pCube1` 3DS bottom stays in Subtitles picture) |
| Other, SpotPass Dialog | SpotPass seeds / sprout | `MenOptionOtherUp0005` | `tane`, `tane1`, `tane2` / `hkr000`, `hkr01` (`pit` stays in SpotPass picture / Picture) |
| Controls | Control Configuration B / Y / X button | `MenOptionControlUp0001` | `NN_U0002`+`21..23`+`26` / `NN_U0003`+`10..12`+`24` / `NN_U0004`+`17..20` (A button stays in Control Configuration picture) |
| Controls | Reticle/Camera arrows | `MenOptionControlUp0002` | `NN_U0003` (`NN_U0002` Pit stays in Reticle/Camera picture) |
| Controls | Autofire scythe / reticle | `MenOptionControlUp0003` | `NN_U0001` / `target`, `target_00`–`03` (Reaper body/eyes stay in Autofire picture) |
| Controls | Guide Arrow bubble / arrows | `MenOptionControlUp0004` | `Fukidasi`, `hatena`, `bikkuri`, `onpu`, `ppika` / `allow1`, `allow2`, `houkou` (`human` stays in Guide Arrow picture) |
| Controls | More Controls plus marks | `MenOptionControlUp0007` | `plus`, `plus1`, `NN_U00018` (`human1` stays in More Controls picture) |
| Controls | Aim Assist Reaper / reticle | `MenOptionControlUp0008` | `NN_U0000`, `NN_U0002` / `target`, `target1`, `targetSH`, `targetSH1`, `targetSH2` (`human3` stays in Aim Assist picture) |
| Controls | Shot Homing Reaper / effects | `MenOptionControlUp0009` | `NN_U0000`–`NN_U0003` / `NN_U00014`, `NN_U00015`, `edff`, `edff1`, `renge` (`human` stays in Shot Homing picture) |
| Reticle/Camera | Air and Land Battle arrows | `MenOptionCtlTpnUp0001` | `NN_U0003` (`NN_U0002` Pit stays in Air and Land Battle picture) |
| Volume | Gramophone horn / arm / record / notes | `MenOptionSoundUp0001` | `NN_U0003` / `NN_U0002` / `NN_U0006`–`NN_U0008` / `NN_U0004`, `NN_U0005` (`NN_U0001` base stays in Volume sliders picture) |
| Profile | Profile left wing / right wing / torso / laurel | `MenOptionNameUp0001` | `NN_U0001` / `NN_U0004` / `NN_U0003` / `NN_U0002` (`Book01` already split; `NN_U0000` stays in Profile picture) |

Left whole: `MenOptionControlUp0006` (Try It! — `NN_U0000`, `NN_U00016`, `NN_U00017` are three identical layered copies of the running-Pit doorway silhouette); `MenOptionOtherCaptionUp0001` (Subtitles — no named mesh nodes, only `fnt_00` for the sample subtitle preview line); `MenOptionOtherCaptionUp0000` (`NN_U0001`) is never loaded into the Subtitles scene; single-node Back, Hidden Options (`MenOptionOtherUp0003`, stays hidden) and Music Gallery (`MenOptionSoundUp0002`) pictures.

## Hubs top-screen node ownership (22 December)

Probed with `kiutrace` `only` from states navigated out of `N_main.state` on the USA dump.

| Screen | Layer | Model | Nodes |
| --- | --- | --- | --- |
| Solo Hub | Hall | `MenSgHomeUp0001` | the rest (`polySurface124` walls/floor/pillars/stairs/doors + empty nodes) |
| Solo Hub | Ceiling | `MenSgHomeUp0001` | `pCube63`, `pCylinder2`, `polySurface100` |
| Solo Hub | Torches | `MenSgHomeUp0001` | `polySurface107`, `polySurface74` |
| Solo Hub | Torch glows | `MenSgHomeUp0001` | `pCube74`–`pCube77`, `pCube80`–`pCube83` |
| Solo Hub | Light shafts | `MenSgHomeUp0001` | `pCube84`–`pCube86`, `pCube90` |
| Arms Altar | Side curtains / Top vines / Left leaves / Top-right leaves / Bottom-right leaves | `MenAlterUp0000` | `NN_U0000` / `NN_U0024` / `NN_U0018` / `NN_U0019` / `NN_U0020` (black ink frame stays in Ink frame) |
| Arms Altar | Redeem Hearts beam / ring / left blade / right blade | `MenAlterUp0001` | `NN_U0005` / `circl2` / `LswordN` / `RswordN1` (`BodyM`, `NN_U0004` stay in Redeem Hearts picture) |
| Arms Altar | Fuse Weapons outer swirl / inner swirl | `MenAlterUp0002` | `NN_U00013` / `NN_U00014` (`NN_U0000` stays in Fuse Weapons picture; `PtcCmnMenuAlterMix` keeps sparkles) |
| Arms Altar | Convert to Hearts rings / hearts | `MenAlterUp0003` | `circl`, `circl1` / `heart`–`heart2` (chalice stays in Convert to Hearts picture) |
| Arms Altar | Gear rings / left blade | `MenAlterUp0004` | `NN_U0003`, `NN_U00015`–`NN_U00017` / `LswordN` (`RswordN` stays in Gear picture) |
| Practice Range | Land Battle arrow / target | `MenTrymissionUp0002` | `NN_U0002` / `NN_U0003` (`NN_U0001` Pit stays in Land Battle picture) |
| Practice Range | Air Battle shot | `MenTrymissionUp0001` | `NN_U0001` (`NN_U0000` Pit stays in Air Battle picture) |
| Practice Range | Gear weapon / weapon 2 / weapon 3 | `MenTrymissionUp0003` | `NN_U0001` / `NN_U0002`, `NN_U0002a`, `NN_U0002b` / `NN_U0003`, `NN_U0004`, `NN_U0004a`, `NN_U0004b` (`NN_U0000` Pit stays in Gear picture) |
| Vault | Backdrop chest and key / left leaves / right leaves / left vine / right vine / notes | `MenCollectionTopUp0000` | `box` / `Lkage` / `Rkage` / `Lkazari` / `Rkazari` / `onpu` |
| Vault | Idols wing | `MenCollectionTopUp0001` | `NN_U0015` (`NN_U0014` figure stays in Idols picture) |
| Vault | Title chest / Hint bar / Title flourish | `MenCollectionTopUp0005` | `mesh0` / `mesh3` / `mesh4` (`mesh5` title letters stay in Page title) |
| Vault | Music Gallery note | `MenCollectionTopUp0002` | `mesh1` (`mesh0` harp stays in Music Gallery picture) |
| Vault | Records quill | `MenCollectionTopUp0003` | `mesh1` (`mesh0` paper stays in Records picture) |
| Vault | Power Portrait panel 2 / 3 / 4 | `MenCollectionTopUp0007` | `panel02` / `panel03` / `panel04` (`panel01` stays in Power Portrait picture) |
| Vault | Offering hearts | `MenCollectionTopUp0008` | `NN_U8002`–`NN_U8004` (`NN_U8001` Palutena stays in Offering picture) |
| Vault | Idol Toss top shell / sparks | `MenCollectionTopUp0009` | `NN_U9002` / `NN_U9003`, `NN_U9004` (`NN_U9001` bottom shell stays in Idol Toss picture) |
| Vault | AR Cards figure / wing | `MenCollectionTopUp0010` | `pit_10` / `hane_10` (`card_10` stays in AR Cards picture) |
| Armory — Gear | Top bar / Top wave / Top-left ornament / Top-right flourish / Right wing / Bottom-right leaves / Bottom-right ornament | `MenEquipUp0000` | `NN_U0016` / `NN_U0017` / `NN_U0003`, `NN_U0014` / `NN_U0008` / `NN_U0013` / `NN_U0012`, `NN_U0025` / `NN_U0029` (empty nodes stay in Ornaments) |
| Armory — Gear | Powers grid shadow / board | `MenEquipUp0002` | `NN_U0003` / `tabbase` (`ML_B0000` fitted pieces stay in Powers grid) |

`MenCmnUpFace0000` on Solo Hub has no mesh nodes and draws nothing. Armory — Gear's `Details card` and `Back picture` stay hidden by default.

## Remaining top screens (File Select, Chapter Select, Idols, Power Portrait, Chapter Results, Fiend's Cauldron) (22 December)

Probed with `kiutrace` from states navigated out of `N_main.state` on the USA dump.

- **File Select** (`MenSelFileUp0001`): `Player information Board` keeps `Bg0007` and the numeral/ring (`FileNum01`–`FileNum06`) together in one pass — separating `FileNum01`+`FileNum04` from `Bg0007` causes the green/red/blue fill to spill out as a solid block instead of being masked through the ring, matching `Profile Yes/No`. The four text lines on the card are split via `TOP_WORDS`: `Play time` (`[60, 28, 220, 32]`), `Player name` (`[60, 60, 220, 40]`), `Completion` (`[60, 100, 220, 30]`), and `Current chapter` (`[60, 130, 220, 35]`).
- **Chapter Select** (`CHAPTER_LAYERS`): Verified that `Title`, `Picture`, `Stats`, `Band`, `Board` and `Label` each move cleanly alone with no missing cuts; left un-rearranged in code.
- **Idols** (`MenColViewerUp0000`): `NN_U0000` is a single continuous dark-navy vertical gradient with one texture (the category `Emblem` is already a `TextureLayer`, and `Shadow`/`Idol` are separate layers), so `Backdrop` stays whole. `maru_kage` (`mesh0`) draws 0 pixels on Idols (the real floor shadow is `CircleShadow`). `EnmOctos00` is an unused enemy model in the menu archive; live idols load as `Dol*` models.
- **Power Portrait** (`MenColPazUp0000`): Has 65+ meshes (60 portrait pieces `NN_U0001`–`NN_U0060` plus `MN_U1103`, `NN_U1101`, `NN_U1102`, `complete`, `flash`), which exceeded `model_meshes`'s 64-mesh limit (`meshes_up_to` raised to 128). `NN_U1101` is cleanly cut via `TOP_CUTS` into four ornate border strips (`Frame` `[0, 0, 27, 240]`, `Frame right` `[373, 0, 27, 240]`, `Frame top` `[27, 0, 346, 13]`, `Frame bottom` `[27, 227, 346, 13]`) and the interior `Green board` (`[27, 13, 346, 214]`). All 60 portrait pieces remain in one `Portrait pieces` layer so earned pieces do not disappear.
- **Chapter Results** (MENUID 34, `MenOnlineRsltteUp*`): Probed live from save state 9 (`results_p3.state`, `results_r1.state`, `results_r2.state` — three weapon reward pages: Cursed Palm, Magnus Club, Palutena Bow). `MenOnlineRsltteUp0001` splits into `Paper background` (`bg_play`) and `Side ornaments` (`kazari`, gold left/right vines at x 0..27 and 371..399). `MenOnlineRsltteUp0003` (`NN_U3001`, `NN_U9003`) is the `Weapon picture` layer (previously lumped in `Results board`). `MenOnlineRsltteUp0006` (`Name bar`) carries three font strings split via `TOP_WORDS` (with `WORD_BASES` on `Name bar`): `Reward kind` (`[30, 190, 80, 35]`), `Reward name` (`[110, 190, 160, 35]`), and `Reward value` (`[270, 190, 100, 35]`). `MenOnlineRsltteUp0007` (`Seal`) draws `hanko` (`hanko2` is 0 px at rest). `MenOnlineRsltteUp0002` (`Special background`), `...0008` (`Team results board`), `...0009` (`Player results board`), and `...0010` (`Help bar`) draw 0 px on Solo weapon reward pages (shared with online results) and each now owns its nodes; `Results board` (`MenOnlineRsltteUp*`) keeps `...0011` and any unowned rest.
- **Fiend's Cauldron** (`MenBetheartUp0000`): Split `CauldronRole::Top` into three independently movable layers using cropped top-scene replays (`top_part(..., whole = false)` so the horizontal intensity strip stays clipped to each layer's box): `Picture paper` (`picture_paper`, `polySurface50`, drawn in the native top pass), `Picture shading` (`picture_shading`, `polySurface49`, ornate border and shading), and `Top picture` (`top`, `polySurface44`, ghosts/chests/angels intensity mural). `polySurface45` and `polySurface51` stay hidden as before; `polySurface47` (`Panel`) and `NN_U0000`+`MenBetheartUp0001/0002/0004` (`Hearts`) keep their existing roles.
