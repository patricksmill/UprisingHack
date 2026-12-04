# Stereo eye census: where the top screen switches to the right eye

Research for skipping the right eye's drawing when 3D is off, and (under
[Single View, done](#single-view-done-4-december-2026)) the hooks that do it.

## Method

- kiutrace from the `uh-dodge` worktree (release binary built 12:15 from the
  uncommitted `calls` command), dump `Downloads/kiu.cci` (USA).
- Script per state: `load`, `checkcode`, `run 2`, then
  `calls 0x00916588,0x008D11B0 10 64` (10 frames, max 64 per frame, never hit).
- Code read from a memory dump of the loaded game (`dump 0x00600000 0x00500000`),
  disassembled with capstone. The `nop`s in the listings below are in the
  original code (a fresh load has them too), not port patches.

States (all loaded):

| Key | State | Scene |
|---|---|---|
| L | RecompLauncher slot 4 | land battle |
| A | RecompLauncher slot 1 | Ch8 air, scripted |
| C | RecompLauncher slot 3 | Fiend's Cauldron |
| D | RecompLauncher slot 2 | dialogue |
| F | `%APPDATA%\UprisingHack\states\...\8.state` | free-flight air |

`0x00916588(ctx, target)`: target 0 left eye, 1 bottom, 2 right eye. The
context keeps the bound target at `ctx+0x210`; every caller except two writes
it after the switch and most test it first (`ldr r0,[ctx,#0x210]; cmp r0,#N;
beq past`). The context is always `0x00F2E918`.

## Census (calls per frame, 10 frames each)

| Caller lr | Containing function (called from) | Target | L | A | C | D | F | Right-eye span to skip |
|---|---|---|---|---|---|---|---|---|
| `0x0099F4C4` / `0x0099F50C` | `0x0099F46C` per-scene 3D draw (from `0x007279A8` in the top scene setup `0x00727804`) | 2 / 0 | 1 | 1 | – | – | **2** | hook `0x0099F4A8` (after the left eye's `bl 0x916664`) → `0x0099F4F0` (or the function's return `0x0099F510`) |
| `0x00727EA4` / `0x00727EEC` | `0x00727C24` top layers (menus) | 2 / 0 | – | – | 2 | – | – | already done: `RIGHT_EYE_LAYER 0x00727E88` → `LEFT_EYE_AGAIN 0x00727ED0` |
| `0x0060D748` / `0x0060D79C` | `0x0060D39C` top HUD 2D batch (from `0x00A33CF4`) | 2 / 0 | 1 | 1 | – | 1 | 1 | `0x0060D72C` → `0x0060D774` (keep `bl 0x92EA90`, the batch's end) |
| `0x00725868` / `0x007258BC` | `0x007255AC` top 2D batch (from `0x0072A118`) | 2 / 0 | 1 | 1 | 1 | 1 | 1 | `0x0072584C` → `0x00725894` (keep `bl 0x92EA90`) |
| `0x00A35A68` / `0x00A35B20` | text loop, function `0x00A35684` (functions.txt mislabels it `0x00A359DA thumb`; it is ARM) | 2 / 0 | – | – | 1 | – | – | `0x00A35A4C` → `0x00A35B28` (skips the right eye's `0x909D54` lights, `0x0090A5B4` camera at `0x00A35AF4`, `0x909ACC` text) |
| `0x006F2BB4` / `0x006F2E18` | `0x006F21B4` battle raw-command pass, a 17-slot loop (from `0x007CD3A4`) | 2 / 0 | 1 | **2** | – | – | 1 | `0x006F2B98` → `0x006F2E1C` (right half writes and flushes its own commands; r4–r7 untouched, r8 rewritten at `0x006F2E4C`) |
| `0x0098E9A8` (×2) | `0x0098E1B0` per-target loop 1, over `{r5, [obj+0x20]}` = {0, 2} (from `0x009909FC` in `0x009909B8`) | 0, then 2 | 1+1 | 1+1 | – | – | – | loop `0x0098E998..0x0098EA54`: binds each target's framebuffer (`0x9167AC`, 256×512) and writes commands (`0x91A55C`). End after the first iteration: hook `0x0098EA48` (r4 0, second target 2) → `0x0098EA58` |
| `0x0098FC00` (×2) | `0x0098E1B0` per-target loop 2 | 0, then 2 | 1+1 | 1+1 | – | – | – | loop `0x0098FBD4..0x0098FCB8`; hook `0x0098FCAC` → `0x0098FCBC` the same way |
| `0x00990A0C` | `0x009909B8`, back to target r5 after `0x0098E1B0` | 0 | 1 | 1 | – | – | – | none (switch back) |
| `0x007EE610` / `0x007EE7A0` | `0x007EE378` dialogue (from `0x0072A1B0`) | 2 / 0 | – | – | – | 1 | – | unconditional switch to the right eye, a 12-slot raw-command block (GPU registers 0x203+3i/0x205+3i), flush, back to 0. No left-eye twin. Possible skip `0x007EE5E8` → `0x007EE7A4` (the code's own `bne` target), **unverified**: it may set GPU state that later draws rely on |
| `0x00916854` | `0x009167C0` render-pass start | 0 (top), 1 (bottom) | 1+1 | 1+1 | 1+1 | 1+1 | 1+1 | not a right-eye switch. But for the top pass it also clears the right eye: `0x00916830 bl 0x9165D8(ctx, 2)` (a clear by `0x1506A8` when the target's clear flags are set). Skip `0x00916830` → `0x00916838`; keep `0x00916820..0x0091682C`, which points target 2's slot (`ctx+0x30`) at its framebuffer |
| `0x00916320` | `0x00916234` stereo camera submit (calls `0x008D11B0`) | – | 1 | 1 | 1 | 1 | **2** | see below |

Order in one land-battle frame (L, frame 5):
`916854:0` (top pass) → camera → `99F46C` R/L → `6F21B4` R/L → `98E1B0` 0,2,0,2 → `990A0C:0` → HUD R/L → `7255AC` R/L → `916854:1` (bottom pass).

Dialogue (D): `916854:0` → `7EE378` R/L → camera → HUD R/L → `7255AC` R/L → bottom.
Cauldron (C): `916854:0` → camera → layers R/L → text R/L → layers R/L → `7255AC` R/L → bottom.

## Patterns for the hooks

Every per-eye pair has the same shape, the left eye first:

```
<left eye draw>; [flush 0x916664 / batch end later]
ldr r0,[ctx,#0x210]; mov rX,#2; cmp r0,#2; beq +; bl 0x916588(ctx,2); str rX,[ctx,#0x210]
<right eye draw>
ldr r0,[ctx,#0x210]; mov rY,#0; cmp r0,#0; beq +; bl 0x916588(ctx,0); str rY,[ctx,#0x210]
```

Jumping from the right switch's `ldr` to the left switch's `ldr` (as
`RIGHT_EYE_LAYER`/`LEFT_EYE_AGAIN` do) leaves `ctx+0x210` at 0, so the back
test falls through harmlessly. Caveats:

- 2D batches (`0x0060D39C`, `0x007255AC`): `0x92F9A0(batch, 0, s0..s2)` begins
  the right eye's 2D (sets 400×240 and an eye offset at `batch+0xD4`), and
  `0x92EA90` after the right draw ends the batch for both eyes. Skip only to
  the `mov r0, batch; nop; bl 0x92EA90` (`0x0060D774`, `0x00725894`). Check
  that the left eye's begin re-sets `batch+0xD4` each frame.
- Biggest win: `0x0099F46C` draws the whole battle scene once per eye
  (`0x8DEC14` sets the eye camera `[obj+0x70]` left / `[obj+0x74]` right,
  `0x8DE9AC` draws the scene, `0x916664` flushes), twice a frame in free
  flight. It is the battle counterpart of the `0x00727C24` layer pair.
- `0x0098E1B0`'s loops come from the target list `{0, 2}`; stopping after the
  first iteration drops target 2 without touching the left.
- The hint camera hook `HINT_CAMERA[0] = 0x00A35AF4` is inside the text loop's
  right-eye span; skipping that span means only `0x00A35BBC` fires.

## Stereo camera 0x008D11B0

- Called once per frame from `0x00916320` in `0x00916234` (the per-frame
  camera submit, from `0x00911468` in `0x00911288`); twice in free flight (two
  cameras, `0x14999A44` and `0x14999AD4`). One call builds both eyes: outputs
  `r1/r2` = left eye (`[cam+0x70]+0x1A8/+0x148`), `r3/[sp]` = right eye
  (`[cam+0x74]+0x1A8/+0x148`). Inside, the two eyes are two
  `0x8D108C` + `0x8D0C38` pairs (`0x008D13A0/0x008D13AC` and
  `0x008D13CC/0x008D13D8`), then `0x8D1588`.
- Skipping the right eye's half is possible (skip the second pair) but saves
  only matrix math, and the right camera is read only by right-eye passes
  (`[obj+0x74]` in `0x0099F46C`/`0x00727C24`). With those skipped it is dead
  but cheap; not worth a hook unless profiling says otherwise. If done, copy
  the left outputs over the right instead of leaving them stale.

## Not covered

- Other scenes (on-rails ground, cutscenes, Vs., the Idol Toss, the map)
  may have more callers; rerun the same script on their states.
- ~~The skips are read from the code, not tried~~: done, see below.

## Single View, done (4 December 2026)

`crates/zakuro-core/src/aim_mouse/single_view.rs`. One predicate,
`single_view::active` (hooks attached and the 3D slider at 0), gates every skip,
`RIGHT_EYE_LAYER` and the `RIGHT_EYE` GPU drop, so Stereo 3D can turn them all
off at runtime.

**Where the stop is.** Not at each span's start, as the census table puts
it: that would interpret each containing function (the text loop must stay
compiled, `the_text_loop_stays_compiled`, and `0x006F21B4`/`0x0098E1B0` are
large). The stop is on `EYE_SWITCH` (`0x00916588`, 18 instructions) itself.
At its entry, with r1 = 2 and lr one of the passes' return addresses, pc goes
to where that pass switches back. Every caller stays recompiled; only the
switch runs in the interpreter. Jumping from the `bl` rather
than from the `ldr [ctx,#0x210]` before it differs only in r0, r1 and the
pass's own "2" register, each checked dead below.

| Pass | Switch returns | Resume | Change from the census |
|---|---|---|---|
| battle scene `0x0099F46C` | `0x0099F4C4` | `0x0099F4F0` | none (r6 dead) |
| top HUD `0x0060D39C` | `0x0060D748` | `0x0060D774` | none (r6 restored by the pop) |
| top 2D `0x007255AC` | `0x00725868` | `0x00725894` | none (r4 rewritten at `0x007258A4`) |
| text loop `0x00A35684` | `0x00A35A68` | `0x00A35B04` | resumes at the switch back's `ldr r5,[sp,#0x2c]` instead of past it; same result |
| battle commands `0x006F21B4` | `0x006F2BB4` | `0x006F2E1C` | none. The right half writes only r0–r3, ip, r8 and sb: r8 is set at `0x006F2E4C` before it is read, sb at `0x006F2530`, and the code after the loop reads neither |
| targets loop 1 `0x0098E1B0` | `0x0098E9A8` | `0x0098EA58` | **changed**: the census span (`0x0098EA48` → `0x0098EA58`) skips the `str r0,[sp,#0x164]` of the first turn. The hook fires in the second turn instead (r4 = 1 only), and sets r4 = 2 and r5 = 0x100 as the loop leaves them |
| targets loop 2 `0x0098E1B0` | `0x0098FC00` | `0x0098FCBC` | the same way, r4 = 2; the resume is the epilogue |
| dialogue `0x007EE378` | `0x007EE610` | `0x007EE7A4` | kept: the dialogue's captures are byte-identical (below) |

The 2D batches' right-eye begin (`0x0092F9A0`) writes the eye offset at
`batch+0xD4`; nothing begins the left eye in those functions, but with the
slider at 0 the offset is 0 for both, and the captures do not change.

**Dropped: the right eye's clear** (`0x00916830` in `0x009167C0`). Tried as a
stop on the clear `0x009165D8` (r1 = 2, returning to `0x00916838`): captures
stayed identical, but on the hardware renderer at 3× the Fiend's Cauldron ran
2–3 times slower (1.7–2.7 s against 0.8–1.05 s per 300 frames; with the clear
kept, 1.07 s). The bottom screen draws into the right eye's VRAM, so the clear
is likely what keeps that memory on the GPU. It costs little on the
CPU, so it stays.

Any other switch to target 2 in Single View is logged once per caller
(`RUST_LOG=stereo=info`: "the right eye is still switched to from lr ..."),
and its draws are still dropped by `RIGHT_EYE`.

### Results

kiutrace (release, `KIUTRACE_LIB` the installed recompiled DLL, software
renderer), `Downloads/kiu.cci`, the hooks of the benchmark script (`wide`,
`hud`, `narrtop`, `portraits`, `mirror`, `pausetop`), against `origin/main`
(`e56786f`'s code) built the same way. Each state: `checkcode`, 2 frames,
`calls 0x0091658C 4 24` (the switch's second instruction, which runs only
when no hook skipped the call), then shots at frames 30 and 60.

| State | Scene | Right-eye switches per 4 frames, main | Single View |
|---|---|---|---|
| RecompLauncher 1 | Ch8 air, scripted | `0099F4C4`×4, `006F2BB4`×8, `0098E9A8`×4, `0098FC00`×4, `0060D748`×4, `00725868`×4 | 0 |
| RecompLauncher 2 | dialogue | `007EE610`×4, `0060D748`×4, `00725868`×4 | 0 |
| RecompLauncher 3 | Fiend's Cauldron | `00A35A68`×4, `00725868`×4 | 0 |
| RecompLauncher 3, `cauldron` (on top) | Cauldron, hint shown and hidden | `00A35A68`, `00725868` | 0 |
| RecompLauncher 4 | land battle; then Pause, then the Retreat Dialog | as slot 1 (`006F2BB4`×4) | 0 |
| UprisingHack 1 | as RecompLauncher 1 | as slot 1 | 0 |
| UprisingHack 2, 3 | as RecompLauncher 2, 3 | as 2, 3 | 0 |
| UprisingHack 4 | (no top 3D) | none | 0 |
| UprisingHack 5 | battle | `0099F4C4`, `0098E9A8`, `0098FC00`, `0060D748`, `00725868` | 0 |
| UprisingHack 8 | free-flight air | `0099F4C4`×8, `006F2BB4`×4, `0060D748`×4, `00725868`×4 | 0 |
| UprisingHack 9 | menu | `00A35A68`×4, `00725868`×4 | 0 |

No new caller was logged in any state. RecompLauncher 5–9 and UprisingHack
6–7 were saved by Zakuro 0.2.30/0.2.32 and no longer load, in either build.

Captures: all 56 (top and bottom, frames 30 and 60 of every state, Pause, the
Retreat Dialog twice, the Cauldron with and without its hint) are
byte-identical to main's. The hint does draw (hiding it changes the top), so
`HINT_CAMERA[1]` alone places it. The bottom is identical too.
