# Port hook addresses, USA to European build

Every game address the port's hooks use, mapped from Kid Icarus: Uprising USA Rev 1 (CTR-P-AKDE, 0004000000030100) to the European build (CTR-P-AKDP, 0004000000030200). What each address does is in the comment at its reference and in [FINDINGS.md](FINDINGS.md).

## Summary

- Hex values in the address range (0x00100000 up to 0x00F40000) in `crates/zakuro-core/src/aim_mouse.rs`, `crates/zakuro-core/src/aim_mouse/*.rs` (not `region.rs`, whose tests hold European and Japanese addresses) and `kiu/overrides/*.c`: **543**.
- Not game addresses (flags, masks, a hash, pages a test maps, Japanese addresses a test uses): **21**, under [Not addresses](#not-addresses).
- Mapped with confidence: **522**: text 451 (437 at 17/17, 14 below with every miss explained), rodata 54, data 5, bss 12. By use: 421 in code, 13 only in tests, 88 only in comments.
- Unresolved: **0**.
- `PINNED` in `crates/zakuro/src/recompile.rs` holds no addresses: it pins the C Overrides to the USA code's hash (0xD6E028C6175A2B07), so the European code gets generated functions in their place. The overrides' own addresses are in the text table.
- The [European build table](FINDINGS.md#european-build-eur) in FINDINGS.md checks out: `region_map.py check` (then `eur_map.py`) verifies 54/54 rows.

## Method

Both `code.bin` are the decompressed ExeFS `.code`; the USA one matches the SHA-256 in `docs/decomp/LEDGER.md`. Segments: text from 0x00100000 (USA 0xB950F0 bytes, EUR 0xB95370), rodata from 0x00C96000 (0x9B990, 0x9BA30), data from 0x00D32000 (0x31C78 in both), bss 0x1D20B0 in both.

- **Text**: `region_map.py` (then `eur_map.py`) `lookup` over `eur-segments.json` (`build`: 809,096 anchors, 303 segments). Score is the 17-word context. Below 17, each missed word must be one of: equal words in both builds that decode as a branch (a literal or float the scorer takes for `b`), a pointer into text whose own pair maps at 17/17 (a literal pool word, which the scorer pairs only for rodata and data), or a jump-table entry (after `ldrcc pc, [pc, rN, lsl #2]`) that falls inside an anchored segment and pairs by its shift. A row with any other miss would be unresolved.
- **Rodata**: the shift is not one number (0 near 0x00CA0000, 0x90 and 0xA0 higher up), so each address takes the shift of the nearest pointer pairs (literal pools in mapped code, and the data segment's pointers), then its own 17 words are compared: equal, or pointers whose pair is known. Every row also agrees with its literal pairs where it has any.
- **Data and bss**: the same address in both builds. The data segments are the same size and differ in 2,577 of 50,974 words, every one a pointer into text or rodata except one, 0x00D4AA40 (0x301 in USA, 0x302 in EUR). All 14,898 data and bss pointers read in mapped code pair with themselves. Each row gives its own literal count; the three without one follow a paired address.

## Text

| USA | EUR | Score | How | Use | Name | First reference |
| 0x001ED480 | 0x001ED460 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:953` |
| 0x00A150F4 | 0x00A15378 | 17/17 | in | code | DRAW_QUIT | `crates/zakuro-core/src/aim_mouse.rs:1384` (+1) |
| 0x00A18440 | 0x00A186C4 | 17/17 | in | code | QUIT_SITE | `crates/zakuro-core/src/aim_mouse.rs:1382` (+1) |
| --- | --- | --- | --- | --- | --- | --- |
| 0x001018E8 | 0x00101904 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/command_lists.rs:4` |
| 0x001054A8 | 0x001054C4 | 17/17 | in | code | MENU_BACKING | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:31` |
| 0x0010558C | 0x001055A8 | 17/17 | in | code | SHADER_BACKING | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:33` |
| 0x0010A474 | 0x0010A490 | 17/17 | in | code | RESET_SIZE | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:35` |
| 0x0012BC68 | 0x0012BC84 | 16/17, misses explained | in | code | SET_VIEWPORT | `crates/zakuro-core/src/aim_mouse.rs:1085` (+1) |
| 0x00167410 | 0x00167428 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:933` |
| 0x0016756C | 0x00167584 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x001688E0 | 0x001688F8 | 17/17 | in | code | CLEAR_COMMAND_LIST | `crates/zakuro-core/src/aim_mouse/command_lists.rs:20` |
| 0x00168EFC | 0x00168F14 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/command_lists.rs:9` |
| 0x00172A50 | 0x00172A68 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:851` |
| 0x0018AEB8 | 0x0018AED0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:933` |
| 0x0018AF44 | 0x0018AF5C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x0019560C | 0x00195624 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:173` (+1) |
| 0x0019568C | 0x001956A4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:173` (+1) |
| 0x0019570C | 0x00195724 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:173` (+1) |
| 0x00195784 | 0x0019579C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:173` (+1) |
| 0x0019BDC4 | 0x0019BDDC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x0019CA54 | 0x0019CA6C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:729` |
| 0x0019CA58 | 0x0019CA70 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:729` |
| 0x0019CA5C | 0x0019CA74 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:730` |
| 0x0019CA60 | 0x0019CA78 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:730` |
| 0x0019CDC8 | 0x0019CDE0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x001B4C74 | 0x001B4C54 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x001B4CB4 | 0x001B4C94 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:933` |
| 0x001B4D28 | 0x001B4D08 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:933` |
| 0x001B4D4C | 0x001B4D2C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x001B4D58 | 0x001B4D38 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x001B4D70 | 0x001B4D50 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x001B4DC4 | 0x001B4DA4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:933` |
| 0x001C16D4 | 0x001C16B4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:852` (+1) |
| 0x001C59B8 | 0x001C5998 | 17/17 | in | code | CONTINUE_KEYS | `crates/zakuro-core/src/aim_mouse.rs:301` (+1) |
| 0x001C5D2C | 0x001C5D0C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:304` |
| 0x001C66BC | 0x001C669C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:733` |
| 0x001C66CC | 0x001C66AC | 17/17 | in | code | CATEGORY_STEP | `crates/zakuro-core/src/aim_mouse.rs:179` (+1) |
| 0x001C66E4 | 0x001C66C4 | 17/17 | in | code | CATEGORY_NONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1756` |
| 0x001C670C | 0x001C66EC | 17/17 | in | code | CATEGORY_TAKE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1753` (+1) |
| 0x001C706C | 0x001C704C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:714` |
| 0x001C7E64 | 0x001C7E44 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:714` |
| 0x001C9734 | 0x001C9714 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x001CBFCC | 0x001CBFAC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:340` |
| 0x001ECB4C | 0x001ECB2C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x001ECBBC | 0x001ECB9C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x001ECBF4 | 0x001ECBD4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x001F8228 | 0x001F8208 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:303` (+1) |
| 0x001FA9EC | 0x001FA9CC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:602` (+1) |
| 0x001FAE48 | 0x001FAE28 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:617` |
| 0x001FC76C | 0x001FC74C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:581` |
| 0x0020207C | 0x0020205C | 17/17 | in | code | PICK_TREASURE_PART | `crates/zakuro-core/src/aim_mouse.rs:339` (+1) |
| 0x00219A64 | 0x00219A44 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:169` (+1) |
| 0x00219AD8 | 0x00219AB8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:169` (+1) |
| 0x00219B50 | 0x00219B30 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:169` (+1) |
| 0x00219BC8 | 0x00219BA8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:169` (+1) |
| 0x0021C86C | 0x0021C84C | 17/17 | in | code | MOVE_CHOICE_PICK | `crates/zakuro-core/src/aim_mouse.rs:1520` (+1) |
| 0x00224B80 | 0x00224B60 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x00224BA0 | 0x00224B80 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x00224BD4 | 0x00224BB4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x00224C18 | 0x00224BF8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x0022CF38 | 0x0022CF18 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:355` |
| 0x00230B5C | 0x00230B3C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x00235F98 | 0x00235F9C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:610` |
| 0x00238CBC | 0x00238CC0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x0023A9FC | 0x0023AA00 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x0023C1AC | 0x0023C1B0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:170` (+1) |
| 0x0023C238 | 0x0023C23C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:170` (+1) |
| 0x0023C2C8 | 0x0023C2CC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:170` (+1) |
| 0x0023C384 | 0x0023C388 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:170` (+1) |
| 0x002412A4 | 0x002412A8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1799` |
| 0x0024130C | 0x00241310 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1800` |
| 0x00241368 | 0x0024136C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:176` (+1) |
| 0x0024235C | 0x00242360 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:5` |
| 0x00242360 | 0x00242364 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:3781` |
| 0x0024270C | 0x00242710 | 17/17 | in | code | BODY_LIST | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:67` (+1) |
| 0x002428F8 | 0x002428FC | 17/17 | in | code | BODY_FOUND | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:24` |
| 0x00245624 | 0x00245628 | 17/17 | in | code | OFFERING_KEYS | `crates/zakuro-core/src/aim_mouse.rs:686` |
| 0x002474B0 | 0x002474B4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:172` (+1) |
| 0x0024751C | 0x00247520 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:172` (+1) |
| 0x00247588 | 0x0024758C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:172` (+1) |
| 0x002475F4 | 0x002475F8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:172` (+1) |
| 0x0024E9F8 | 0x0024E9FC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:354` |
| 0x00251624 | 0x00251628 | 17/17 | in | code | CAULDRON | `crates/zakuro-core/src/aim_mouse.rs:187` |
| 0x00251C40 | 0x00251C44 | 17/17 | in | code | CAULDRON | `crates/zakuro-core/src/aim_mouse.rs:187` |
| 0x00251D74 | 0x00251D78 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:493` |
| 0x002535C0 | 0x002535C4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:174` (+1) |
| 0x00253610 | 0x00253614 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:174` (+1) |
| 0x00253660 | 0x00253664 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:174` (+1) |
| 0x002536B0 | 0x002536B4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:174` (+1) |
| 0x002576C4 | 0x002576C8 | 17/17 | in | code | MUSIC_GALLERY_STEP | `crates/zakuro-core/src/aim_mouse.rs:676` |
| 0x0025EF84 | 0x0025EFC0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:76` (+3) |
| 0x00260868 | 0x002608A4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:933` |
| 0x0026E0A0 | 0x0026E0DC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:167` (+1) |
| 0x0026E114 | 0x0026E150 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:167` (+1) |
| 0x0026E18C | 0x0026E1C8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:167` (+1) |
| 0x0026E204 | 0x0026E240 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:167` (+1) |
| 0x00275CA0 | 0x00275D20 | 16/17, misses explained | in | code | DESCRIPTOR_KEY | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:68` (+1) |
| 0x0027B100 | 0x0027B180 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:190` |
| 0x0027BBA0 | 0x0027BC20 | 17/17 | in | code | CAULDRON_CURSOR_KEYS_DONE | `crates/zakuro-core/src/aim_mouse.rs:191` (+1) |
| 0x0027EED4 | 0x0027EF54 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:649` |
| 0x0027F2E4 | 0x0027F364 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:649` |
| 0x00283DE0 | 0x00283E60 | 17/17 | in | code | APPLY_PRACTICE_QUEUE | `crates/zakuro-core/src/aim_mouse.rs:380` (+1) |
| 0x00284898 | 0x00284918 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:168` (+1) |
| 0x00284948 | 0x002849C8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:168` (+1) |
| 0x002849F8 | 0x00284A78 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:168` (+1) |
| 0x00284AA8 | 0x00284B28 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:168` (+1) |
| 0x00289244 | 0x002892C4 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:775` |
| 0x0028F8EC | 0x0028F96C | 17/17 | in | code | LIGHT_DIALOG_PICKED | `crates/zakuro-core/src/aim_mouse.rs:876` (+1) |
| 0x00293848 | 0x002938C8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:171` (+1) |
| 0x002938CC | 0x0029394C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:171` (+1) |
| 0x002952F4 | 0x00295374 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:842` |
| 0x00297A58 | 0x00297AD8 | 17/17 | in | code | RECORDS_REFRESH | `crates/zakuro-core/src/aim_mouse.rs:685` |
| 0x0029B26C | 0x0029B2EC | 16/17, misses explained | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:494` (+1) |
| 0x0029BCAC | 0x0029BD2C | 17/17 | in | code | CONTROLS | `crates/zakuro-core/src/aim_mouse.rs:1525` (+1) |
| 0x002A1FD8 | 0x002A2058 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x002A3374 | 0x002A33F4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:78` (+3) |
| 0x002A3378 | 0x002A33F8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:78` (+2) |
| 0x002A3470 | 0x002A34F0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:78` (+2) |
| 0x002A3474 | 0x002A34F4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:78` |
| 0x002A34C8 | 0x002A3548 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:78` (+3) |
| 0x002A34CC | 0x002A354C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:78` (+2) |
| 0x002A3EC4 | 0x002A3F44 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x002A3F9C | 0x002A401C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x002A3FCC | 0x002A404C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x002A4070 | 0x002A40F0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x002B435C | 0x002B43DC | 16/17, misses explained | by-shift | code | BUTTONS_SOUND | `crates/zakuro-core/src/aim_mouse.rs:468` (+1) |
| 0x002B4428 | 0x002B44A8 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:499` |
| 0x002B6DB8 | 0x002B6E38 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x002B75E4 | 0x002B7664 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:178` (+1) |
| 0x002B7638 | 0x002B76B8 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:178` (+1) |
| 0x002B7688 | 0x002B7708 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:178` (+1) |
| 0x002B76E0 | 0x002B7760 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:178` (+1) |
| 0x002BB14C | 0x002BB1E4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x002BC5A4 | 0x002BC63C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:177` (+2) |
| 0x002BC618 | 0x002BC6B0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:177` (+2) |
| 0x002BC66C | 0x002BC704 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1895` |
| 0x002BC688 | 0x002BC720 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:177` (+2) |
| 0x002BC6CC | 0x002BC764 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:177` (+2) |
| 0x002BC6E8 | 0x002BC780 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1896` |
| 0x002BFE50 | 0x002BFEE8 | 17/17 | in | code | LEAVE_PART | `crates/zakuro-core/src/aim_mouse.rs:496` (+1) |
| 0x002C5398 | 0x002C5430 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:664` (+1) |
| 0x002C5588 | 0x002C5620 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:664` (+1) |
| 0x002C74DC | 0x002C7574 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:998` |
| 0x002CC0AC | 0x002CC144 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:645` |
| 0x002CC320 | 0x002CC3B8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:749` |
| 0x002CC3B0 | 0x002CC448 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:649` |
| 0x002D50FC | 0x002D5194 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:780` (+1) |
| 0x002D5430 | 0x002D54C8 | 17/17 | in | code | OUTLINE_OTHER_PART | `crates/zakuro-core/src/aim_mouse.rs:776` (+1) |
| 0x002D562C | 0x002D56C4 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:825` |
| 0x002D56CC | 0x002D5764 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:826` (+1) |
| 0x002D590C | 0x002D59A4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:175` (+2) |
| 0x002D5B40 | 0x002D5BD8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:175` (+3) |
| 0x002D5D74 | 0x002D5E0C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:175` (+2) |
| 0x002D699C | 0x002D6A34 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:175` (+1) |
| 0x002DC68C | 0x002DC724 | 17/17 | in | code | LIGHT_DIALOG_PICKED | `crates/zakuro-core/src/aim_mouse.rs:877` (+1) |
| 0x002E1328 | 0x002E13C0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:8` |
| 0x002E135C | 0x002E13F4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:171` (+1) |
| 0x002E1460 | 0x002E14F8 | 17/17 | in | code | LEFT_MISSED | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:25` |
| 0x002E1490 | 0x002E1528 | 17/17 | in | code | LEFT_REDRAWN | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:31` |
| 0x002E14DC | 0x002E1574 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:9` |
| 0x002E16C4 | 0x002E175C | 17/17 | in | code | TOUCH_MISSED | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:27` |
| 0x002E16D4 | 0x002E176C | 17/17 | in | code | TOUCH_TOGGLED | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:33` |
| 0x002E1820 | 0x002E18B8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:8` |
| 0x002E1854 | 0x002E18EC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:171` (+1) |
| 0x002E1958 | 0x002E19F0 | 17/17 | in | code | RIGHT_MISSED | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:26` |
| 0x002E1984 | 0x002E1A1C | 17/17 | in | code | RIGHT_REDRAWN | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:32` |
| 0x002E1CF8 | 0x002E1D90 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:791` |
| 0x002E2F4C | 0x002E2FE4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:842` (+1) |
| 0x002E5448 | 0x002E54E0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:924` (+1) |
| 0x002E5608 | 0x002E56A0 | 17/17 | in | code | OUTLINE_SUBTITLES_PART | `crates/zakuro-core/src/aim_mouse.rs:924` (+1) |
| 0x002EA7A0 | 0x002EA838 | 17/17 | in | code | OUTLINE_PRACTICE_PART, QUEUE_PART | `crates/zakuro-core/src/aim_mouse.rs:380` (+3) |
| 0x002ECCF4 | 0x002ECD8C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x002ECE08 | 0x002ECEA0 | 17/17 | in | code | SOLO_CAMERA_RET1 | `crates/zakuro-core/src/aim_mouse.rs:536` |
| 0x002EDEC0 | 0x002EDF58 | 17/17 | in | code | SOLO_CAMERA_RET2 | `crates/zakuro-core/src/aim_mouse.rs:537` |
| 0x002EEF10 | 0x002EEFA8 | 17/17 | in | code | APPLY_CONTROLS | `crates/zakuro-core/src/aim_mouse.rs:1503` (+2) |
| 0x002F0770 | 0x002F0808 | 17/17 | in | test |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:4738` (+3) |
| 0x002F0DEC | 0x002F0E84 | 17/17 | in | test |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:4739` (+2) |
| 0x002FB9E0 | 0x002FBA78 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:501` (+1) |
| 0x002FEA08 | 0x002FEAA0 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:625` |
| 0x002FF834 | 0x002FF8CC | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:634` |
| 0x00302488 | 0x00302520 | 17/17 | by-shift | code | OUTLINE_FILE_PART | `crates/zakuro-core/src/aim_mouse.rs:407` (+1) |
| 0x0030296C | 0x00302A04 | 17/17 | by-shift | code | SHOW_NODE | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:19` (+1) |
| 0x00305D44 | 0x00305DDC | 17/17 | by-shift | code | CAULDRON_CURSOR_MOVED | `crates/zakuro-core/src/aim_mouse.rs:193` (+1) |
| 0x003062F0 | 0x00306388 | 17/17 | by-shift | code | SET_CAULDRON_CURSOR | `crates/zakuro-core/src/aim_mouse.rs:193` (+1) |
| 0x0030B5B4 | 0x0030B64C | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:383` (+1) |
| 0x0030B68C | 0x0030B724 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:385` |
| 0x00314DF8 | 0x00314E90 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:877` (+1) |
| 0x003181C0 | 0x00318258 | 17/17 | by-shift | code | CONTROLS_PAGE | `crates/zakuro-core/src/aim_mouse.rs:797` (+1) |
| 0x003186E8 | 0x00318780 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:792` (+1) |
| 0x00318748 | 0x003187E0 | 17/17 | by-shift | code | A_MISSED | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:28` |
| 0x00318774 | 0x0031880C | 17/17 | by-shift | code | A_REDRAWN | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:36` |
| 0x00318C74 | 0x00318D0C | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:16` |
| 0x00318DD0 | 0x00318E68 | 17/17 | by-shift | code | CONTROLS_ROWS | `crates/zakuro-core/src/aim_mouse.rs:790` (+1) |
| 0x00319068 | 0x00319100 | 17/17 | by-shift | code | REDRAWN | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:29` |
| 0x0031907C | 0x00319114 | 17/17 | by-shift | code | MN_G_ON | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:43` |
| 0x00319084 | 0x0031911C | 17/17 | by-shift | code | MN_G_OFF | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:44` |
| 0x00319090 | 0x00319128 | 17/17 | by-shift | code | MN_R_ON | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:45` |
| 0x00319098 | 0x00319130 | 17/17 | by-shift | code | MN_R_OFF | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:46` |
| 0x003190A4 | 0x0031913C | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:17` |
| 0x0031AA88 | 0x0031AB20 | 17/17 | by-shift | code | LIST_SCROLL | `crates/zakuro-core/src/aim_mouse.rs:673` (+1) |
| 0x0031AED8 | 0x0031AF70 | 17/17 | by-shift | code | REFRESH_LIST | `crates/zakuro-core/src/aim_mouse.rs:553` (+1) |
| 0x00321720 | 0x003217B8 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:166` (+1) |
| 0x0032178C | 0x00321824 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:166` (+1) |
| 0x003217F8 | 0x00321890 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:166` (+1) |
| 0x00321864 | 0x003218FC | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:166` (+1) |
| 0x00321D28 | 0x00321DC0 | 17/17 | by-shift | code | SOLO_CAMERA | `crates/zakuro-core/src/aim_mouse.rs:535` |
| 0x00322C34 | 0x00322CCC | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:544` (+1) |
| 0x00322DB0 | 0x00322E48 | 17/17 | by-shift | code | OUTLINE_ALTAR | `crates/zakuro-core/src/aim_mouse.rs:543` (+1) |
| 0x00326D74 | 0x00326E0C | 17/17 | by-shift | code | PART_LOOKUP | `crates/zakuro-core/src/aim_mouse.rs:210` (+2) |
| 0x00334D3C | 0x00334DD4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:591` |
| 0x003374D0 | 0x00337568 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:409` (+1) |
| 0x00340ED4 | 0x00340F6C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:384` |
| 0x00343FF8 | 0x00344090 | 17/17 | in | code | PICK_CHAPTER | `crates/zakuro-core/src/aim_mouse.rs:426` (+1) |
| 0x00345C18 | 0x00345CB0 | 17/17 | in | code | OUTLINE_VAULT | `crates/zakuro-core/src/aim_mouse.rs:280` (+1) |
| 0x00345FDC | 0x00346074 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:282` (+1) |
| 0x0034E1B8 | 0x0034E250 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:465` |
| 0x003506C4 | 0x0035075C | 11/17, misses explained | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:165` (+4) |
| 0x00352A9C | 0x00352B34 | 17/17 | in | code | COPY_NAME | `crates/zakuro-core/src/aim_mouse.rs:473` |
| 0x003636F8 | 0x00363790 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1463` |
| 0x003668E8 | 0x00366980 | 17/17 | in | code | OUTLINE_CHAPTER_BACK | `crates/zakuro-core/src/aim_mouse.rs:425` (+1) |
| 0x00367394 | 0x0036742C | 17/17 | in | code | OUTLINE_CHAPTER_LIST | `crates/zakuro-core/src/aim_mouse.rs:424` (+1) |
| 0x003675C0 | 0x00367658 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:430` (+1) |
| 0x0036F59C | 0x0036F634 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:469` (+1) |
| 0x0036FB58 | 0x0036FBF0 | 17/17 | in | code | REFRESH_BUTTONS | `crates/zakuro-core/src/aim_mouse.rs:466` (+1) |
| 0x00370300 | 0x00370398 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:521` (+1) |
| 0x003901C4 | 0x0039025C | 17/17 | by-shift | code | PROJECTION | `crates/zakuro-core/src/aim_mouse.rs:1145` (+1) |
| 0x003B50EC | 0x003B5184 | 17/17 | by-shift | code |  | `kiu/overrides/string.c:94` (+1) |
| 0x00425DB4 | 0x00425E4C | 17/17 | in | code |  | `kiu/overrides/string.c:22` (+1) |
| 0x00425F00 | 0x00425F98 | 17/17 | in | code |  | `kiu/overrides/memory.c:19` (+1) |
| 0x00425F74 | 0x0042600C | 17/17 | in | code |  | `kiu/overrides/string.c:64` (+1) |
| 0x00448770 | 0x00448808 | 17/17 | in | code |  | `kiu/overrides/string.c:106` (+1) |
| 0x00463634 | 0x004636CC | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:21` |
| 0x004641E0 | 0x00464278 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse/script_fades.rs:49` |
| 0x00464210 | 0x004642A8 | 17/17 | by-shift | code | FADED_IN | `crates/zakuro-core/src/aim_mouse/script_fades.rs:53` |
| 0x00474774 | 0x0047480C | 17/17 | by-shift | code | ALLOCATE | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:36` |
| 0x0048A794 | 0x0048A82C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:79` |
| 0x0048A7E4 | 0x0048A87C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:48` |
| 0x0048A7EC | 0x0048A884 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:49` |
| 0x0048C578 | 0x0048C610 | 17/17 | in | code | CLEAR_WORKS | `crates/zakuro-core/src/aim_mouse/script_fades.rs:18` (+1) |
| 0x004C5E44 | 0x004C5EDC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/script_fades.rs:105` |
| 0x005138EC | 0x005139BC | 16/17, misses explained | in | code | FONT | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:34` |
| 0x00513940 | 0x00513A10 | 17/17 | in | code | FONT_TEXT | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:35` |
| 0x00513988 | 0x00513A58 | 17/17 | in | code | FONT_LENGTH | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:36` |
| 0x00513A78 | 0x00513B48 | 17/17 | in | code | FONT_QUEUE | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:37` |
| 0x00538B34 | 0x00538C04 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/script_fades.rs:42` |
| 0x0057A98C | 0x0057AA5C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:53` |
| 0x005CB24C | 0x005CB328 | 17/17 | in | code | FONT_DRAW | `crates/zakuro-core/src/aim_mouse/menu_top.rs:19` (+1) |
| 0x005CB2A8 | 0x005CB384 | 17/17 | in | code | FONT_DRAWN | `crates/zakuro-core/src/aim_mouse/menu_top.rs:24` |
| 0x0060634C | 0x00606498 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1128` |
| 0x006063E8 | 0x00606534 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1124` |
| 0x0060D3EC | 0x0060D538 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1194` |
| 0x0060D66C | 0x0060D7B8 | 17/17 | in | code | TOP_UI_AFTER_HUD, TRAINING_HUD | `crates/zakuro-core/src/aim_mouse.rs:1171` (+1) |
| 0x0060D68C | 0x0060D7D8 | 17/17 | in | code | PAUSED_LABEL | `crates/zakuro-core/src/aim_mouse.rs:1196` (+1) |
| 0x0060D93C | 0x0060DA88 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1191` |
| 0x0060DA48 | 0x0060DB94 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1292` |
| 0x0060DBB4 | 0x0060DD00 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1196` |
| 0x0060DC7C | 0x0060DDC8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1494` |
| 0x0060DD04 | 0x0060DE50 | 17/17 | in | code | PAUSE_KEY | `crates/zakuro-core/src/aim_mouse.rs:1497` |
| 0x0060DD10 | 0x0060DE5C | 17/17 | in | code | PAUSE_TOUCH | `crates/zakuro-core/src/aim_mouse.rs:1501` |
| 0x0060DD28 | 0x0060DE74 | 17/17 | in | code | PAUSE_INPUT_DONE | `crates/zakuro-core/src/aim_mouse.rs:1529` |
| 0x006D269C | 0x006D27E8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1090` |
| 0x006D26C4 | 0x006D2810 | 17/17 | in | code | AFTER_AIM_DELTA | `crates/zakuro-core/src/aim_mouse.rs:1093` |
| 0x006D2ABC | 0x006D2C08 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1100` |
| 0x006D2D8C | 0x006D2ED8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1100` |
| 0x006D2E18 | 0x006D2F64 | 17/17 | in | code | AIM_OWNERSHIP | `crates/zakuro-core/src/aim_mouse.rs:1098` |
| 0x006D2ED4 | 0x006D3020 | 17/17 | in | code | BEFORE_CAMERA_TURN | `crates/zakuro-core/src/aim_mouse.rs:1104` |
| 0x00703B68 | 0x00703D00 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1121` |
| 0x00718120 | 0x007182B8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:955` |
| 0x0071C420 | 0x0071C5B8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:207` |
| 0x00721484 | 0x0072161C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1199` |
| 0x00721C64 | 0x00721DFC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1197` |
| 0x007226C4 | 0x0072285C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1559` |
| 0x00722758 | 0x007228F0 | 17/17 | in | code | DIALOG_INPUT | `crates/zakuro-core/src/aim_mouse.rs:1563` |
| 0x007229E4 | 0x00722B7C | 17/17 | in | code | DIALOG_CURSOR_SOUND | `crates/zakuro-core/src/aim_mouse.rs:1566` |
| 0x00722A50 | 0x00722BE8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1197` |
| 0x00722AF4 | 0x00722C8C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1201` |
| 0x00722B0C | 0x00722CA4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1202` |
| 0x00722BA4 | 0x00722D3C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1209` |
| 0x00722C30 | 0x00722DC8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1210` |
| 0x00722C3C | 0x00722DD4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1211` |
| 0x00722D14 | 0x00722EAC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1212` |
| 0x00722DAC | 0x00722F44 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1213` |
| 0x00722DB8 | 0x00722F50 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1214` |
| 0x00724AE0 | 0x00724C78 | 16/17, misses explained | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1224` |
| 0x00724BE4 | 0x00724D7C | 17/17 | in | code | AUTOSAVE | `crates/zakuro-core/src/aim_mouse/hud_display.rs:26` |
| 0x00724C5C | 0x00724DF4 | 17/17 | in | code | AUTOSAVE_SKIPPED | `crates/zakuro-core/src/aim_mouse/hud_display.rs:27` |
| 0x00724DD8 | 0x00724F70 | 17/17 | in | code | BATTERY | `crates/zakuro-core/src/aim_mouse/hud_display.rs:24` |
| 0x00724E8C | 0x00725024 | 17/17 | in | code | BATTERY_END | `crates/zakuro-core/src/aim_mouse/hud_display.rs:25` |
| 0x007255AC | 0x00725744 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1200` (+1) |
| 0x00725784 | 0x0072591C | 17/17 | in | code | LOADING_PASS | `crates/zakuro-core/src/aim_mouse.rs:1226` |
| 0x00725818 | 0x007259B0 | 17/17 | in | code | TIP_BAR_FLUSHED | `crates/zakuro-core/src/aim_mouse.rs:1227` |
| 0x00725828 | 0x007259C0 | 17/17 | in | code | LOADING_ORB_FLUSHED, TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:1201` (+4) |
| 0x007258C0 | 0x00725A58 | 17/17 | in | code | DIALOG_TEXT | `crates/zakuro-core/src/aim_mouse.rs:1218` |
| 0x00725970 | 0x00725B08 | 17/17 | in | code | TIP_CAMERA | `crates/zakuro-core/src/aim_mouse.rs:1233` |
| 0x00727804 | 0x0072799C | 17/17 | in | code | TOP_SCENE_SETUP | `crates/zakuro-core/src/aim_mouse.rs:947` (+1) |
| 0x00727C24 | 0x00727DBC | 17/17 | in | code | TOP_SCENE_3D_DRAW | `crates/zakuro-core/src/aim_mouse.rs:948` (+3) |
| 0x00727E88 | 0x00728020 | 17/17 | in | code | RIGHT_EYE_LAYER | `crates/zakuro-core/src/aim_mouse.rs:966` |
| 0x00727ED0 | 0x00728068 | 17/17 | in | code | LEFT_EYE_AGAIN | `crates/zakuro-core/src/aim_mouse.rs:967` |
| 0x00727F10 | 0x007280A8 | 17/17 | in | code | TOP_TEXT | `crates/zakuro-core/src/aim_mouse.rs:958` |
| 0x00727F14 | 0x007280AC | 17/17 | in | code | TOP_TEXT_DRAWN | `crates/zakuro-core/src/aim_mouse.rs:959` |
| 0x0072A034 | 0x0072A1CC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:944` |
| 0x0072A050 | 0x0072A1E8 | 17/17 | in | code | START | `crates/zakuro-core/src/aim_mouse/menu_top.rs:11` |
| 0x0072A07C | 0x0072A214 | 17/17 | in | code | TOP_SCENE_3D | `crates/zakuro-core/src/aim_mouse.rs:950` |
| 0x0072A09C | 0x0072A234 | 17/17 | in | code | TOP_SCENE_DRAWN | `crates/zakuro-core/src/aim_mouse.rs:951` |
| 0x0072A0B4 | 0x0072A24C | 17/17 | in | code | FINISHED | `crates/zakuro-core/src/aim_mouse/menu_top.rs:12` |
| 0x007462A4 | 0x0074643C | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1106` |
| 0x0074651C | 0x007466B4 | 17/17 | by-shift | code | PITCH_LIMITS | `crates/zakuro-core/src/aim_mouse.rs:1111` |
| 0x007472BC | 0x00747454 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:32` |
| 0x0076E854 | 0x0076E9EC | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1135` |
| 0x0076EBF0 | 0x0076ED88 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1136` |
| 0x00772490 | 0x00772628 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1129` |
| 0x007724B4 | 0x0077264C | 17/17 | by-shift | code | CAMERA_ZOOM_RATIO | `crates/zakuro-core/src/aim_mouse.rs:1133` |
| 0x007C4854 | 0x007C49EC | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1453` |
| 0x007C4DC0 | 0x007C4F58 | 17/17 | by-shift | code | RETICLE_DRAW | `crates/zakuro-core/src/aim_mouse.rs:1457` |
| 0x007C8ECC | 0x007C9064 | 17/17 | by-shift | code | BOTTOM_SCENE_DRAW | `crates/zakuro-core/src/aim_mouse.rs:979` (+1) |
| 0x007C90F8 | 0x007C9290 | 17/17 | by-shift | code | BOTTOM_TRANSLUCENT | `crates/zakuro-core/src/aim_mouse/menu_top.rs:10` |
| 0x007C912C | 0x007C92C4 | 17/17 | by-shift | code | BOTTOM_TEXT | `crates/zakuro-core/src/aim_mouse/menu_top.rs:9` |
| 0x007C91C4 | 0x007C935C | 17/17 | by-shift | code | BOTTOM_SCENE_3D_DRAWN | `crates/zakuro-core/src/aim_mouse.rs:990` |
| 0x007C9220 | 0x007C93B8 | 17/17 | by-shift | code | BOTTOM_SCENE_RETURN | `crates/zakuro-core/src/aim_mouse.rs:991` |
| 0x007EF350 | 0x007EF4E8 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1120` (+1) |
| 0x007EF464 | 0x007EF5FC | 17/17 | by-shift | code | CAMERA_DISTANCE | `crates/zakuro-core/src/aim_mouse.rs:1126` |
| 0x0080B100 | 0x0080B298 | 17/17 | by-shift | code | CIRCLE_SHADOW_DRAW | `crates/zakuro-core/src/aim_mouse/menu_top.rs:15` (+1) |
| 0x00828E14 | 0x00828FAC | 17/17 | by-shift | code | STEP | `crates/zakuro-core/src/aim_mouse/variable_step.rs:7` (+1) |
| 0x00828E30 | 0x00828FC8 | 17/17 | by-shift | code | STEP_FRAMES | `crates/zakuro-core/src/aim_mouse/script_fades.rs:57` (+2) |
| 0x00828E34 | 0x00828FCC | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:3` |
| 0x00828E8C | 0x00829024 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:51` |
| 0x00828E90 | 0x00829028 | 17/17 | by-shift | code | UPDATES | `crates/zakuro-core/src/aim_mouse/variable_step.rs:25` |
| 0x0082905C | 0x008291F4 | 17/17 | by-shift | code | SECONDS | `crates/zakuro-core/src/aim_mouse/variable_step.rs:34` |
| 0x008F5FB4 | 0x008F614C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:4018` |
| 0x00909ACC | 0x00909C64 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1206` (+1) |
| 0x00909D54 | 0x00909EEC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1204` |
| 0x0090A56C | 0x0090A704 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:975` |
| 0x0090A5B4 | 0x0090A74C | 17/17 | in | code | CAMERA_CALL | `crates/zakuro-core/src/aim_mouse.rs:970` (+2) |
| 0x0090A5C8 | 0x0090A760 | 17/17 | in | code | CAMERA_CALL_COPIED | `crates/zakuro-core/src/aim_mouse.rs:977` |
| 0x0090A6A4 | 0x0090A83C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1206` |
| 0x0090FFA0 | 0x00910138 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1205` |
| 0x0091041C | 0x009105B4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:50` |
| 0x00916234 | 0x009163CC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:3834` |
| 0x009164A8 | 0x00916640 | 16/17, misses explained | in | code | SCISSOR | `crates/zakuro-core/src/aim_mouse/menu_top.rs:7` |
| 0x00916580 | 0x00916718 | 17/17 | in | code | SCISSOR_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:8` |
| 0x00916588 | 0x00916720 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:3286` |
| 0x009166E0 | 0x00916878 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1021` |
| 0x00919E90 | 0x0091A028 | 17/17 | in | code |  | `kiu/overrides/input_sample.c:36` (+1) |
| 0x00919ED0 | 0x0091A068 | 17/17 | in | code |  | `kiu/overrides/input_sample.c:51` (+1) |
| 0x00919EF4 | 0x0091A08C | 17/17 | in | code |  | `kiu/overrides/input_sample.c:66` (+1) |
| 0x00919F38 | 0x0091A0D0 | 17/17 | in | code |  | `kiu/overrides/input_sample.c:79` (+1) |
| 0x00919F7C | 0x0091A114 | 17/17 | in | code |  | `kiu/overrides/input_sample.c:90` (+1) |
| 0x0092E4F8 | 0x0092E690 | 17/17 | by-shift | code | PASS_BEGIN | `crates/zakuro-core/src/aim_mouse.rs:1164` (+1) |
| 0x0092EDA8 | 0x0092EF40 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1223` |
| 0x0092F408 | 0x0092F5A0 | 17/17 | by-shift | code | SPRITE_FLUSH | `crates/zakuro-core/src/aim_mouse.rs:1143` |
| 0x009E2BB4 | 0x009E2D4C | 17/17 | by-shift | code | DRAW_PORTRAITS | `crates/zakuro-core/src/aim_mouse.rs:1286` |
| 0x009E9A14 | 0x009E9BAC | 17/17 | by-shift | code | DRAW_MESSAGE_LINE | `crates/zakuro-core/src/aim_mouse.rs:1274` |
| 0x009E9B94 | 0x009E9D2C | 17/17 | by-shift | code | DRAW_MESSAGE_LINE_TOP | `crates/zakuro-core/src/aim_mouse.rs:1341` |
| 0x009EA06C | 0x009EA204 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1334` |
| 0x009EAC80 | 0x009EAE18 | 17/17 | by-shift | code |  | `crates/zakuro-core/src/aim_mouse.rs:1337` (+2) |
| 0x009F0038 | 0x009F02BC | 17/17 | in | code | SCORE | `crates/zakuro-core/src/aim_mouse/hud_display.rs:21` |
| 0x009F2328 | 0x009F25AC | 16/17, misses explained | in | code | VIEW_PROMPT | `crates/zakuro-core/src/aim_mouse/hud_display.rs:23` |
| 0x009F2F90 | 0x009F3214 | 17/17 | in | code | SCORE_FLUSH_CALLER, TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:1278` (+1) |
| 0x009F438C | 0x009F4610 | 17/17 | in | code | HEALTH | `crates/zakuro-core/src/aim_mouse/hud_display.rs:18` |
| 0x009F45FC | 0x009F4880 | 17/17 | in | code | TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:4701` |
| 0x009F4800 | 0x009F4A84 | 17/17 | in | code | TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:4701` |
| 0x009F4BD4 | 0x009F4E58 | 17/17 | in | code | TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:4701` |
| 0x009F52C8 | 0x009F554C | 17/17 | in | code | TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:4701` |
| 0x009F557C | 0x009F5800 | 17/17 | in | code | TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:4701` |
| 0x009F60F8 | 0x009F637C | 17/17 | in | code | TOGETHER_HEALTH | `crates/zakuro-core/src/aim_mouse/hud_display.rs:20` |
| 0x00A01A1C | 0x00A01CA0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1191` |
| 0x00A01A4C | 0x00A01CD0 | 17/17 | in | code | PAUSE_LOOT | `crates/zakuro-core/src/aim_mouse.rs:1258` |
| 0x00A01B40 | 0x00A01DC4 | 17/17 | in | code | BAND_FLUSH | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:14` |
| 0x00A01DA0 | 0x00A02024 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1498` |
| 0x00A01EF4 | 0x00A02178 | 17/17 | in | code | LIST_BACKGROUND | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:17` |
| 0x00A01FC8 | 0x00A0224C | 11/17, misses explained | in | code | PAUSE_OPTIONS_DIMMING | `crates/zakuro-core/src/aim_mouse.rs:1253` |
| 0x00A02364 | 0x00A025E8 | 17/17 | in | code | ROW_ACTIVATE | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:25` |
| 0x00A0236C | 0x00A025F0 | 17/17 | in | code | ACTIVATE_ALLOWED | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:26` |
| 0x00A02390 | 0x00A02614 | 17/17 | in | code | MORE_CONTROLS_BACK | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:30` |
| 0x00A02A80 | 0x00A02D04 | 17/17 | in | code | ACTIVATED | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:32` |
| 0x00A03078 | 0x00A032FC | 17/17 | in | code | LIST_DRAW | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:18` |
| 0x00A031A0 | 0x00A03424 | 17/17 | in | code | ROW_DRAW | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:19` |
| 0x00A031A4 | 0x00A03428 | 17/17 | in | code | ROW_DRAWN | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:20` |
| 0x00A03DEC | 0x00A04070 | 17/17 | in | code | ROW_APPLY | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:27` |
| 0x00A04710 | 0x00A04994 | 17/17 | in | code | PAUSE_ROW | `crates/zakuro-core/src/aim_mouse.rs:1256` |
| 0x00A04B34 | 0x00A04DB8 | 17/17 | in | code | PAUSE_ROW | `crates/zakuro-core/src/aim_mouse.rs:1256` |
| 0x00A04D14 | 0x00A04F98 | 17/17 | in | code | PAUSE_ROW | `crates/zakuro-core/src/aim_mouse.rs:1256` |
| 0x00A04F00 | 0x00A05184 | 17/17 | in | code | PAUSE_ROW | `crates/zakuro-core/src/aim_mouse.rs:1256` |
| 0x00A05798 | 0x00A05A1C | 16/17, misses explained | in | code | ROW_HELP | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:33` |
| 0x00A05C70 | 0x00A05EF4 | 16/17, misses explained | in | code | PAUSE_BACK | `crates/zakuro-core/src/aim_mouse.rs:1257` |
| 0x00A06188 | 0x00A0640C | 17/17 | in | code | OPTIONS_TOUCHES | `crates/zakuro-core/src/aim_mouse.rs:1531` (+1) |
| 0x00A0621C | 0x00A064A0 | 17/17 | in | code | LIST_TOUCH | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:21` |
| 0x00A06378 | 0x00A065FC | 17/17 | in | code | LIST_MISS | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:22` |
| 0x00A06384 | 0x00A06608 | 17/17 | in | code | OPTIONS_OPTION_FOUND | `crates/zakuro-core/src/aim_mouse.rs:1537` |
| 0x00A0867C | 0x00A08900 | 17/17 | in | code | PAUSE_TOUCHES | `crates/zakuro-core/src/aim_mouse.rs:1530` (+1) |
| 0x00A08820 | 0x00A08AA4 | 17/17 | in | code | PAUSE_OPTION_FOUND | `crates/zakuro-core/src/aim_mouse.rs:1536` |
| 0x00A0C5A8 | 0x00A0C82C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1495` (+1) |
| 0x00A0CA34 | 0x00A0CCB8 | 17/17 | in | code | PAUSE_HINT_BAR | `crates/zakuro-core/src/aim_mouse.rs:1262` |
| 0x00A0CC04 | 0x00A0CE88 | 16/17, misses explained | in | code | PAUSE_HINT | `crates/zakuro-core/src/aim_mouse.rs:1263` |
| 0x00A0D22C | 0x00A0D4B0 | 17/17 | in | code | PAUSE_FIRST_PAGE | `crates/zakuro-core/src/aim_mouse.rs:1252` |
| 0x00A0D524 | 0x00A0D7A8 | 17/17 | in | code | REMOVE_DISPLAY | `crates/zakuro-core/src/aim_mouse.rs:1268` |
| 0x00A0D5DC | 0x00A0D860 | 17/17 | in | code | REMOVE_DISPLAY | `crates/zakuro-core/src/aim_mouse.rs:1268` |
| 0x00A0D788 | 0x00A0DA0C | 17/17 | in | code | PAUSE_BUTTONS | `crates/zakuro-core/src/aim_mouse.rs:1242` |
| 0x00A0D88C | 0x00A0DB10 | 17/17 | in | code | PAUSE_BUTTONS | `crates/zakuro-core/src/aim_mouse.rs:1242` |
| 0x00A0D9F8 | 0x00A0DC7C | 17/17 | in | code | PAUSE_BUTTONS | `crates/zakuro-core/src/aim_mouse.rs:1242` |
| 0x00A0DB00 | 0x00A0DD84 | 17/17 | in | code | PAUSE_BUTTONS | `crates/zakuro-core/src/aim_mouse.rs:1242` |
| 0x00A0E290 | 0x00A0E514 | 17/17 | in | code | PAUSE_LOOT | `crates/zakuro-core/src/aim_mouse.rs:1258` |
| 0x00A0E338 | 0x00A0E5BC | 17/17 | in | code | PAUSE_LOOT | `crates/zakuro-core/src/aim_mouse.rs:1258` |
| 0x00A0F9E8 | 0x00A0FC6C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1350` (+1) |
| 0x00A100B0 | 0x00A10334 | 17/17 | in | code | POWERS | `crates/zakuro-core/src/aim_mouse/hud_display.rs:39` |
| 0x00A129F0 | 0x00A12C74 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1469` |
| 0x00A13304 | 0x00A13588 | 17/17 | in | code | SPECIAL_ORB | `crates/zakuro-core/src/aim_mouse/hud_display.rs:37` |
| 0x00A15D3C | 0x00A15FC0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:4411` |
| 0x00A171B4 | 0x00A17438 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1486` |
| 0x00A17A10 | 0x00A17C94 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1470` (+2) |
| 0x00A17F70 | 0x00A181F4 | 16/17, misses explained | in | code | BOTTOM_BATTLE_UI | `crates/zakuro-core/src/aim_mouse.rs:1300` (+1) |
| 0x00A17FF4 | 0x00A18278 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/hud_display.rs:22` |
| 0x00A18060 | 0x00A182E4 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/hud_display.rs:22` |
| 0x00A18130 | 0x00A183B4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1354` |
| 0x00A181CC | 0x00A18450 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1346` |
| 0x00A18204 | 0x00A18488 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1352` |
| 0x00A18224 | 0x00A184A8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1353` |
| 0x00A18244 | 0x00A184C8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1351` |
| 0x00A182C4 | 0x00A18548 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1293` |
| 0x00A182E0 | 0x00A18564 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/hud_display.rs:20` |
| 0x00A18368 | 0x00A185EC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1355` |
| 0x00A18400 | 0x00A18684 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1347` |
| 0x00A18430 | 0x00A186B4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1348` |
| 0x00A191DC | 0x00A19460 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/hud_display.rs:26` |
| 0x00A192E4 | 0x00A19568 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1346` |
| 0x00A1994C | 0x00A19BD0 | 17/17 | in | code | HEARTS_END | `crates/zakuro-core/src/aim_mouse/hud_display.rs:49` |
| 0x00A30D00 | 0x00A30F84 | 17/17 | in | code | UI_COMMANDS | `crates/zakuro-core/src/aim_mouse.rs:1465` |
| 0x00A3115C | 0x00A313E0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1496` (+1) |
| 0x00A31530 | 0x00A317B4 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:29` |
| 0x00A35638 | 0x00A358BC | 17/17 | in | test | TEXT_LOOP | `crates/zakuro-core/src/aim_mouse.rs:4883` |
| 0x00A35750 | 0x00A359D4 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:969` |
| 0x00A35AF4 | 0x00A35D78 | 17/17 | in | code | HINT_CAMERA | `crates/zakuro-core/src/aim_mouse.rs:972` |
| 0x00A35BBC | 0x00A35E40 | 17/17 | in | code | HINT_CAMERA | `crates/zakuro-core/src/aim_mouse.rs:972` |
| 0x00A35C38 | 0x00A35EBC | 17/17 | in | test | TEXT_LOOP | `crates/zakuro-core/src/aim_mouse.rs:4883` |
| 0x00A36000 | 0x00A36284 | 17/17 | in | test |  | `crates/zakuro-core/src/aim_mouse.rs:4912` |
| 0x00A36AF8 | 0x00A36D7C | 17/17 | in | test | WORDS | `crates/zakuro-core/src/aim_mouse.rs:4890` (+2) |
| 0x00A36E64 | 0x00A370E8 | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` |
| 0x00A36E68 | 0x00A370EC | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` |
| 0x00A36EC8 | 0x00A3714C | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` |
| 0x00A36ECC | 0x00A37150 | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` |
| 0x00A36EE4 | 0x00A37168 | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` |
| 0x00A36EE8 | 0x00A3716C | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` |
| 0x00A36F00 | 0x00A37184 | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` |
| 0x00A36F04 | 0x00A37188 | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` |
| 0x00A36F1C | 0x00A371A0 | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` |
| 0x00A36F20 | 0x00A371A4 | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` |
| 0x00A36F74 | 0x00A371F8 | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` (+8) |
| 0x00A36F78 | 0x00A371FC | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` (+4) |
| 0x00A36FA4 | 0x00A37228 | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` (+10) |
| 0x00A36FA8 | 0x00A3722C | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` (+6) |
| 0x00A36FB8 | 0x00A3723C | 17/17 | in | test | WORDS | `crates/zakuro-core/src/aim_mouse.rs:4890` |
| 0x00A38324 | 0x00A385A8 | 17/17 | in | code | MENU_HIT | `crates/zakuro-core/src/aim_mouse.rs:208` (+1) |
| 0x00A38510 | 0x00A38794 | 17/17 | in | test |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:4736` (+4) |
| 0x00A38514 | 0x00A38798 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:77` (+2) |
| 0x00A38728 | 0x00A389AC | 17/17 | in | test |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:4737` (+4) |
| 0x00A3872C | 0x00A389B0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:77` (+3) |
| 0x00A390EC | 0x00A39370 | 16/17, misses explained | in | test |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:4737` (+4) |
| 0x00A390F0 | 0x00A39374 | 16/17, misses explained | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:77` (+1) |
| 0x00A391E4 | 0x00A39468 | 17/17 | in | code | MENU_NO_TOUCH | `crates/zakuro-core/src/aim_mouse.rs:208` (+1) |
| 0x00A4245C | 0x00A426E0 | 17/17 | in | code | INPUT_FRAME | `crates/zakuro-core/src/aim_mouse.rs:1523` (+2) |
| 0x00AEAD80 | 0x00AEB000 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse/script_fades.rs:27` |
| 0x00B12218 | 0x00B12498 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1090` |
| 0x00B40F28 | 0x00B411A8 | 17/17 | by-shift | code |  | `kiu/overrides/scalar.c:18` (+1) |
| 0x00B40F98 | 0x00B41218 | 17/17 | by-shift | code |  | `kiu/overrides/scalar.c:29` |
| 0x00B49860 | 0x00B49AE0 | 17/17 | by-shift | code |  | `kiu/overrides/scalar.c:36` (+1) |
| 0x00B49890 | 0x00B49B10 | 17/17 | by-shift | code |  | `kiu/overrides/scalar.c:39` |
| 0x00B52608 | 0x00B52888 | 17/17 | by-shift | code | ROW_MAP | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:24` |
| 0x00B8C030 | 0x00B8C2B0 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1021` |
| 0x00BA67A4 | 0x00BA6A24 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:4040` |

The text rows below 17, and why each miss is no difference:

- 0x0012BC68 (16/17): -1 pointer into text 00153AA4 -> 00153AC0 (17/17).
- 0x00275CA0 (16/17): -1 pointer into text 00141974 -> 00141990 (17/17).
- 0x0029B26C (16/17): -2 pointer into text 002E4C1C -> 002E4CB4 (17/17).
- 0x002B435C (16/17): -2 pointer into text 002FB9A8 -> 002FBA40 (17/17).
- 0x003506C4 (11/17): +3 jump-table entry 003506FC -> 00350794, inside an anchored segment; +4 jump-table entry 00350704 -> 0035079C, inside an anchored segment; +5 jump-table entry 0035070C -> 003507A4, inside an anchored segment; +6 pointer into text 00350714 -> 003507AC (17/17); +7 jump-table entry 003506F4 -> 0035078C, inside an anchored segment; +8 pointer into text 0035071C -> 003507B4 (17/17).
- 0x005138EC (16/17): -1 equal words (AAAAAAAB) that decode as a branch.
- 0x00724AE0 (16/17): -2 equal words (3A83126F) that decode as a branch.
- 0x009164A8 (16/17): -1 pointer into text 00916EB0 -> 00917048 (17/17).
- 0x009F2328 (16/17): -6 equal words (3B800000) that decode as a branch.
- 0x00A01FC8 (11/17): +3 jump-table entry 00A01FF0 -> 00A02274, inside an anchored segment; +4 jump-table entry 00A01FF0 -> 00A02274, inside an anchored segment; +5 jump-table entry 00A01FF0 -> 00A02274, inside an anchored segment; +6 pointer into text 00A020BC -> 00A02340 (17/17); +7 pointer into text 00A020BC -> 00A02340 (17/17); +8 pointer into text 00A020D4 -> 00A02358 (17/17).
- 0x00A05798 (16/17): -3 equal words (AAAAAAAB) that decode as a branch.
- 0x00A05C70 (16/17): +6 equal words (3B808081) that decode as a branch.
- 0x00A0CC04 (16/17): +8 pointer into text 00A0CC98 -> 00A0CF1C (17/17).
- 0x00A17F70 (16/17): -6 equal words (3B800000) that decode as a branch.
- 0x00A390EC (16/17): -1 equal words (3B23D70A) that decode as a branch.
- 0x00A390F0 (16/17): -2 equal words (3B23D70A) that decode as a branch.

## Rodata

| USA | EUR | Score | EUR - USA | Use | Name | First reference |
| 0x00CA046C | 0x00CA046C | 17/17, literal 1/1 | +0x0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:1024` |
| --- | --- | --- | --- | --- | --- | --- |
| 0x00CA2730 | 0x00CA2730 | 17/17, literal 1/1 | +0x0 | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1767` (+1) |
| 0x00CA2AA0 | 0x00CA2AA0 | 17/17, literal 1/1 | +0x0 | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1766` (+1) |
| 0x00CA2E10 | 0x00CA2E10 | 17/17, literal 1/1 | +0x0 | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1768` (+1) |
| 0x00CA3180 | 0x00CA3180 | 17/17, literal 1/1 | +0x0 | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1765` (+1) |
| 0x00CEAE98 | 0x00CEAF38 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:970` |
| 0x00CEC2B8 | 0x00CEC358 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse.rs:589` (+2) |
| 0x00CEC2E0 | 0x00CEC380 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse.rs:562` (+4) |
| 0x00CEC3F4 | 0x00CEC494 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:967` |
| 0x00CEC41C | 0x00CEC4BC | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:977` |
| 0x00CEDA50 | 0x00CEDAF0 | 17/17, literal 2/2 | +0xa0 | code | AIM_VTABLES | `crates/zakuro-core/src/aim_mouse.rs:1137` |
| 0x00CEE148 | 0x00CEE1E8 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse.rs:653` (+4) |
| 0x00CEE170 | 0x00CEE210 | 17/17, literal 3/3 | +0xa0 | code | CAULDRON_CURSOR | `crates/zakuro-core/src/aim_mouse.rs:190` (+1) |
| 0x00CEE198 | 0x00CEE238 | 17/17, literal 2/2 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:999` |
| 0x00CEE1C0 | 0x00CEE260 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse.rs:594` (+4) |
| 0x00CEE1E8 | 0x00CEE288 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse.rs:561` (+5) |
| 0x00CEEBFC | 0x00CEEC9C | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse.rs:560` (+4) |
| 0x00CEEDD8 | 0x00CEEE78 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:990` |
| 0x00CEF1A0 | 0x00CEF240 | 17/17, literal 2/2 | +0xa0 | doc |  | `crates/zakuro-core/src/aim_mouse.rs:944` |
| 0x00CEFCA8 | 0x00CEFD48 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse.rs:639` (+4) |
| 0x00CF0154 | 0x00CF01F4 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:988` |
| 0x00CF1B40 | 0x00CF1BE0 | 17/17, literal 1/1 | +0xa0 | code | AIM_VTABLES | `crates/zakuro-core/src/aim_mouse.rs:1137` |
| 0x00CF1B94 | 0x00CF1C34 | 17/17, literal 1/1 | +0xa0 | code | AIM_VTABLES | `crates/zakuro-core/src/aim_mouse.rs:1137` |
| 0x00CF2368 | 0x00CF2408 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:971` |
| 0x00CF2390 | 0x00CF2430 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:975` |
| 0x00CF243C | 0x00CF24DC | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:968` |
| 0x00CF6D6C | 0x00CF6E0C | 17/17, literal 1/1 | +0xa0 | code | BOTTOM_SCENE | `crates/zakuro-core/src/aim_mouse.rs:987` |
| 0x00CF7414 | 0x00CF74B4 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:995` |
| 0x00CF8248 | 0x00CF82E8 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:991` |
| 0x00CF8270 | 0x00CF8310 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:978` |
| 0x00CF84DC | 0x00CF857C | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:972` |
| 0x00CF8AC0 | 0x00CF8B60 | 17/17, literal 2/2 | +0xa0 | code | OFFERING | `crates/zakuro-core/src/aim_mouse.rs:679` (+1) |
| 0x00CF8E8C | 0x00CF8F2C | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:976` |
| 0x00CF9388 | 0x00CF9428 | 17/17, literal 2/2 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:994` |
| 0x00CF93B0 | 0x00CF9450 | 17/17, literal 3/3 | +0xa0 | code | RECORDS | `crates/zakuro-core/src/aim_mouse.rs:681` (+1) |
| 0x00CF93D8 | 0x00CF9478 | 17/17, literal 2/2 | +0xa0 | code | IDOLS | `crates/zakuro-core/src/aim_mouse.rs:671` (+1) |
| 0x00CF9400 | 0x00CF94A0 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:989` (+1) |
| 0x00CF9AEC | 0x00CF9B8C | 17/17, literal 3/3 | +0xa0 | doc |  | `crates/zakuro-core/src/aim_mouse.rs:183` |
| 0x00CF9B60 | 0x00CF9C00 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:973` |
| 0x00CFA034 | 0x00CFA0D4 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:974` |
| 0x00CFB010 | 0x00CFB0B0 | 17/17, literal 2/2 | +0xa0 | code | MUSIC_GALLERY | `crates/zakuro-core/src/aim_mouse.rs:675` (+2) |
| 0x00CFBD9C | 0x00CFBE3C | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:969` |
| 0x00CFC314 | 0x00CFC3B4 | 17/17, literal 3/3 | +0xa0 | code | MENU_BODY | `crates/zakuro-core/src/aim_mouse/menu_top.rs:3197` |
| 0x00CFC340 | 0x00CFC3E0 | 17/17, no literal | +0xa0 | code | MENU_TOUCH | `crates/zakuro-core/src/aim_mouse.rs:207` (+1) |
| 0x00CFC3D0 | 0x00CFC470 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:979` |
| 0x00CFC5C0 | 0x00CFC660 | 17/17, literal 2/2 | +0xa0 | code | MENU_HOLDER | `crates/zakuro-core/src/aim_mouse/menu_top.rs:3196` |
| 0x00CFCA28 | 0x00CFCAC8 | 17/17, literal 3/3 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:980` |
| 0x00D0C8E0 | 0x00D0C980 | 17/17, literal 2/2 | +0xa0 | code | FADE | `crates/zakuro-core/src/aim_mouse/script_fades.rs:29` |
| 0x00D0C9D0 | 0x00D0CA70 | 17/17, literal 2/2 | +0xa0 | code | WAIT_FRAME | `crates/zakuro-core/src/aim_mouse/script_fades.rs:28` |
| 0x00D14A8C | 0x00D14B2C | 17/17, literal 2/2 | +0xa0 | code | PARTICLE_MODEL | `crates/zakuro-core/src/aim_mouse.rs:1078` |
| 0x00D14AF4 | 0x00D14B94 | 17/17, literal 2/2 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:771` (+3) |
| 0x00D1510C | 0x00D151AC | 17/17, literal 2/2 | +0xa0 | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:776` (+4) |
| 0x00D163A8 | 0x00D16448 | 17/17, literal 4/4 | +0xa0 | code | POLICY_VTABLE | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:43` |
| 0x00D20080 | 0x00D20120 | 17/17, literal 1/1 | +0xa0 | code | PERSPECTIVE_LENS | `crates/zakuro-core/src/aim_mouse.rs:1153` |

## Data and bss

| USA | EUR | Evidence | Segment | Use | Name | First reference |
| --- | --- | --- | --- | --- | --- | --- |
| 0x00D486E8 | 0x00D486E8 | literal 1/1 | data | code | BLOCK_SIZES | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:38` |
| 0x00D63620 | 0x00D63620 | literal 42/42 | data | code | FADES | `crates/zakuro-core/src/aim_mouse/script_fades.rs:44` |
| 0x00D636B4 | 0x00D636B4 | literal 645/645 | data | code | CONTROLS_MEMORY | `crates/zakuro-core/src/aim_mouse.rs:803` (+1) |
| 0x00D636C4 | 0x00D636C4 | literal 463/463 | data | code | SAVE | `crates/zakuro-core/src/aim_mouse.rs:1504` (+2) |
| 0x00D63824 | 0x00D63824 | literal 69/69 | data | code | VSYNC_MANAGER | `crates/zakuro-core/src/aim_mouse.rs:1088` (+1) |
| 0x00D66E20 | 0x00D66E20 | literal 3/3 | bss | code | WAIT_WORK | `crates/zakuro-core/src/aim_mouse/script_fades.rs:32` |
| 0x00D70E54 | 0x00D70E54 | literal 2/2 | bss | code | SUBTITLES_KIND | `crates/zakuro-core/src/aim_mouse.rs:923` (+1) |
| 0x00D70ED8 | 0x00D70ED8 | literal 2/2 | bss | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1837` |
| 0x00D71458 | 0x00D71458 | literal 2/2 | bss | code | IDOL_KIND | `crates/zakuro-core/src/aim_mouse.rs:353` (+1) |
| 0x00D71744 | 0x00D71744 | literal 2/2 | bss | code | PART_KEY | `crates/zakuro-core/src/aim_mouse.rs:217` |
| 0x00D7681B | 0x00D7681B | 0x00D7681C -0x1, which is literal-paired | bss | test |  | `crates/zakuro-core/src/aim_mouse.rs:5734` |
| 0x00D7681C | 0x00D7681C | literal 2/2 | bss | code |  | `crates/zakuro-core/src/aim_mouse.rs:595` (+2) |
| 0x00D7681D | 0x00D7681D | 0x00D7681C +0x1, which is literal-paired | bss | test |  | `crates/zakuro-core/src/aim_mouse.rs:5733` |
| 0x00DBC4F8 | 0x00DBC4F8 | literal 41/41 | bss | code | GX_STATE | `crates/zakuro-core/src/aim_mouse/command_lists.rs:22` |
| 0x00E6F98C | 0x00E6F98C | 0x00E6F928 +0x64, which is literal-paired | bss | code | MENU_SLOT | `crates/zakuro-core/src/aim_mouse/menu_top.rs:3195` |
| 0x00EFD508 | 0x00EFD508 | literal 1/1 | bss | code | RESOURCES | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:41` |
| 0x00F2E918 | 0x00F2E918 | literal 1/1 | bss | test |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:278` (+1) |

## Not addresses

| Value | What it is | First reference |
| 0x00600000 | a made-up return address in a test | `crates/zakuro-core/src/aim_mouse.rs:5517` |
| 0x00D6365C | the Japanese build's SAVE (USA 0x00D636C4), which a test writes | `crates/zakuro-core/src/aim_mouse.rs:6064` |
| 0x00D767B4 | the Japanese build's address of the bss static at USA 0x00D7681C, in a test | `crates/zakuro-core/src/aim_mouse.rs:6051` |
| --- | --- | --- |
| 0x00100000 | PANEL_OFF: a flag bit of the power panel (and the text base, in a comment) | `crates/zakuro-core/src/aim_mouse.rs:1487` (+4) |
| 0x00123456 | a made-up return address in a test | `crates/zakuro-core/src/aim_mouse.rs:5130` (+1) |
| 0x00180000 | LARGEST: the largest allocation the menu quota rule borrows for, a size | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:61` |
| 0x001AF000 | GAME_BACKING: the size of the game's menuResource backing | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:46` |
| 0x0029B000 | a test maps this page for 0x0029BCAC; it is that address's page | `crates/zakuro-core/src/aim_mouse.rs:5122` |
| 0x002A0EEA | the name hash of MenOptionSoundBt0004 | `crates/zakuro-core/src/aim_mouse/menu_top.rs:619` |
| 0x002C0000 | BACKING: the size of the port's menuResource backing | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:49` |
| 0x00400000 | scalar.c: the quiet bit of a NaN | `kiu/overrides/scalar.c:53` |
| 0x00464000 | a test maps this page for 0x00464210; it is that address's page | `crates/zakuro-core/src/aim_mouse/script_fades.rs:159` |
| 0x0048A000 | a test maps this page for 0x0048A7E4; it is that address's page | `crates/zakuro-core/src/aim_mouse/variable_step.rs:240` |
| 0x0057A000 | a test maps this page for 0x0057A98C; it is that address's page | `crates/zakuro-core/src/aim_mouse/variable_step.rs:240` |
| 0x007E7FEE | POWER_COMMAND_KEPT: a mask over the power panel's command word | `crates/zakuro-core/src/aim_mouse.rs:1484` |
| 0x00800000 | a flag bit ("bit 0x800000 of its first word"), in a comment | `crates/zakuro-core/src/aim_mouse.rs:1472` (+1) |
| 0x00828000 | a test maps this page for 0x00828E30; it is that address's page | `crates/zakuro-core/src/aim_mouse/script_fades.rs:160` (+1) |
| 0x00910000 | a test maps this page for 0x0091041C; it is that address's page | `crates/zakuro-core/src/aim_mouse/variable_step.rs:240` |
| 0x00D63000 | a test maps this page for 0x00D636C4; it is that address's page | `crates/zakuro-core/src/aim_mouse.rs:5066` (+3) |
| 0x00E00000 | AIM_WITH_BITS: a mask over the save's aim setting | `crates/zakuro-core/src/aim_mouse.rs:1512` |
| 0x00F2E000 | a test maps this page for 0x00F2E918; it is that address's page | `crates/zakuro-core/src/aim_mouse/variable_step.rs:282` |

## Unresolved

None: every address the hooks use maps as above.

## Not covered

- Struct offsets (`+0x1A8` and the like) are taken to be the same in both builds and were not checked. The data segments matching word for word apart from pointers points that way.
- Name hashes (`MenOption…`, the Screens' part hashes) are not addresses and were not checked against the European layouts.
- `crates/zakuro-core/src/dynamic_textures.rs`, `mods.rs` and the frontend go by the program id, not addresses.
