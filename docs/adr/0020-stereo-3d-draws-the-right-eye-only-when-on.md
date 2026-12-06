# Stereo 3D Draws the Right Eye Only When It Is On

Kid Icarus draws every top-screen pass twice, once per **Eye**, even with the console's 3D slider down. Since 5 November ("One view", `docs/agents/screen-transform.md`) the port has dropped the right eye's draws on the GPU and hidden the 3D settings, but the game still builds every **Right Eye Pass** on the CPU, and every replay the port added since draws into the left eye only. Issue #113 asks for the 3D back, for 3D TVs, 3D monitors and VR headsets. We decided that the game draws twice per frame only while **Stereo 3D** is on.

- **Single View** with Stereo 3D off: a hook per Right Eye Pass jumps from the switch to the right eye to the switch back, as `RIGHT_EYE_LAYER` already does for the top's 3D layers, so the right eye is never built. Depth 0 counts as off. The places are listed in `kiu/analysis/STEREO_CENSUS.md` (the battle scene `0x0099F46C`, the top HUD `0x0060D39C`, the top 2D `0x007255AC`, the text loop `0x00A35684`, the battle passes `0x006F21B4` and `0x0098E1B0`, and the dialogue's `0x007EE378`). The right eye's clear in `0x009167C0` stays: skipping it made the Fiend's Cauldron slower on the GPU, as the bottom screen draws into the same memory. The `RIGHT_EYE` GPU drop stays as a safety net, and any right-eye switch no hook skipped is logged once per caller (log target `stereo`).
- **Stereo 3D on**: the skip hooks and the drop are off and the game draws both eyes with its own stereo camera (`0x008D11B0`), at the **Depth** the player set. The setting switches at runtime.
- **Menus stay flat for now**: while 3D is on, Scripted Menus, Pause and its Dialogs, and the Fiend's Cauldron still draw once. A frame whose right eye was not drawn shows the left eye's picture to both eyes, so they sit at the screen's depth. Battles get real 3D. Depth for menus is a later phase, tracked per Screen in a Stereo column in `docs/screen-status.md`.
- **The port's own drawing in 3D** (the mirrored HUD, narration, subtitles, the reticle) draws once per eye, only while 3D is on. Flat 2D gets the same picture in both eyes; parts drawn through the game's 3D camera use each eye's camera, so they keep the game's depth.
- **Stereo Output**: the hidden presenter modes come back (anaglyph, side by side, half side by side, interlaced) with **top and bottom**, full and half, added. In side by side and top and bottom each eye gets the whole window layout; the bottom screen, the cursor and the port's overlays are the same in both eyes.
- **VR** works now through those outputs, in apps that show a 3D desktop or window (Virtual Desktop, Bigscreen, SteamVR's theater). A native OpenXR **VR Screen** is its own follow-up issue. A head-tracked game camera is out of scope: it changes the game.
- The command lists' buffers outside the game's memory (`aim_mouse::command_lists`) grow from 1 MiB to 2 MiB, so drawing twice can't run past them.

## Status

Accepted, 4 December 2026. Replaces One view's "the 3D settings are hidden and always off".

## Considered options

- **Keep building the right eye and dropping it on the GPU** (today). Rejected: the game still does the right eye's CPU work every frame, so 3D off is not a single draw.
- **Copy the left eye's replays into the right eye.** Rejected: every moved part would sit at the wrong depth against the game's own 3D.
- **Hold back 3D until every Screen draws both eyes.** Rejected: battles are where the 3D matters, and they need no menu work.
- **Native OpenXR in the first step.** Deferred: the output modes already reach headsets, and OpenXR needs its own presenter and swapchain.
- **Skip the right half of the stereo camera.** Rejected for now: it is matrix math only, and nothing reads the right camera once its passes are skipped.

## Consequences

- Every skip is a USA address that needs its rows in `kiu/analysis/eur-hooks.md` and `jpn-hooks.md`, and regenerated region tables, or the recompiled code is dropped.
- Scenes the census did not trace (on-rails ground, cutscenes, Vs., the map, the Idol Toss, title and credits) may switch to the right eye elsewhere; the debug log finds them.
- Acceptance for Single View: no switch to the right eye in any traced state, top captures byte-identical to today, and the headless kiutrace benchmark below today's 7.41 s.
- A placed Screen counts as shown for 3 frames after it was last drawn, so the first frame or two after one opens can still show both eyes, and the last two or three after it closes stay flat.
- In side by side and top and bottom the pointer over either eye's half maps to that eye's screens, but the Settings Window and other overlays are drawn once over the whole window, not once per eye.
- High Refresh Mode interpolates both eyes while 3D is on, so 3D costs about twice the GPU work, as it should, and nothing extra while off.
