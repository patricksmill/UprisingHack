# Port hook addresses, USA to Japanese build

Every game address the port's hooks use, mapped from Kid Icarus: Uprising USA Rev 1 (CTR-P-AKDE, 0004000000030100) to the Japanese build (CTR-P-AKDJ, 0004000000030000), as [eur-hooks.md](eur-hooks.md) does for the European build. What each address does is in the comment at its reference and in [FINDINGS.md](FINDINGS.md).

## Summary

- Hex values in the address range (0x00100000 up to 0x00F40000) in `crates/zakuro-core/src/aim_mouse.rs`, `crates/zakuro-core/src/aim_mouse/*.rs` (not `region.rs`, whose tests hold European and Japanese addresses) and `kiu/overrides/*.c`: **543**, the same 543 as for the European build.
- Not game addresses (flags, masks, a hash, pages a test maps, Japanese addresses a test uses): **21**, under [Not addresses](#not-addresses).
- Mapped with confidence: **521**: text 450 (430 at 17/17, 20 below with every miss explained), rodata 54, data 5, bss 12. By use: 421 in code, 13 only in tests, 87 only in comments.
- Unresolved: **1** (text 1), under [Unresolved](#unresolved).
- The `regions` branch (c833e55) gives EU and JP addresses for 76 USA addresses in its FINDINGS.md; under [Cross-check](#cross-check) they agree with these maps for 76.
- `PINNED` in `crates/zakuro/src/recompile.rs` pins the C Overrides to the USA code's hash, so the Japanese code gets generated functions in their place, as the European code does. The overrides' own addresses are in the text table.

## Method

Both `code.bin` are the decompressed ExeFS `.code` (the Japanese one SHA-256 `7b1ae9adb834d65be145254041e787f945a6e8b7706fce7f2e5f57f39aa984c0`). Segments: text from 0x00100000 (USA 0xB950F0 bytes, JPN 0xB95034), rodata from 0x00C96000 (0x9B990, 0x9B900), data from 0x00D32000 (0x31C78, 0x31C10), bss 0x1D20B0 and 0x1D2118. Data and bss end at the same address, 0x00F35D28, in both.

- **Text**: `region_map.py --build jpn` `lookup` over `jpn-segments.json` (`build`: 764,860 anchors, 2,315 segments, against 303 for the European build: the linker laid the Japanese code out in many more pieces). Score is the 17-word context. Below 17, each missed word must be one of: equal words in both builds that decode as a branch (a literal or float the scorer takes for `b`), a pointer into text whose own pair maps at 17/17, a jump-table entry inside an anchored segment, a pointer into data that the data layout and the literal pairs both give, or a call to a this-adjusting thunk (`add r0, r0, #k`) that the USA build lays right before its function and the Japanese build elsewhere, ending in a `b` to the same function. A row whose misses are all in the function before it counts when the address is that function's first push and the words from it match for at least 32. A row with any other miss is unresolved.
- **Rodata**: as for the European build: each address takes the shift of the nearest pointer pairs (literal pools in mapped code, and the data segment's pointers), then its own 17 words are compared. Every row also agrees with its literal pairs where it has any.
- **Data and bss** are not where they are in the USA build. Data matches word for word, pointers aside, at the same address up to 0x00D49A48 and 0x68 lower from 0x00D49DE4 to its end (50,743 words compared, 2,674 differ: 2,673 pointers into text, rodata or data, and 0x00D4AA40, the extdata id, 0x301 in USA and 0x300 in JPN). Between the two, a table of floats and string pointers is laid out apart, 0x68 bytes shorter; no hook address is in it. Bss follows data 0x68 lower, up to 0x00DC5000, where a page-aligned object puts it back at the same address. The data and bss pointers read in mapped code agree with that layout for 12,348 addresses and not for 466, 460 of them between 0x00D5F000 and 0x00D63000: small zero-filled objects (static guards and the like) that both builds name from code that maps at 16 or 17 of 17, at the same address, so the linker ordered some of them apart there. Each row therefore needs its own literal pairs to agree with the layout; the three without one follow a paired address.

## Text

| USA | JPN | Score | How | Use | Name | First reference |
| 0x001ED480 | 0x001ED44C | 17/17 | gap | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:953` |
| 0x00A150F4 | 0x00A1509C | 9/17, misses explained | in | code | DRAW_QUIT | `crates/zakuro-core/src/aim_mouse.rs:1384` (+1) |
| 0x00A18440 | 0x00A1852C | 17/17 | in | code | QUIT_SITE | `crates/zakuro-core/src/aim_mouse.rs:1382` (+1) |
| --- | --- | --- | --- | --- | --- | --- |
| 0x001018E8 | 0x001018C4 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/command_lists.rs:4` |
| 0x001054A8 | 0x00105484 | 17/17 | in | code | MENU_BACKING | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:31` |
| 0x0010558C | 0x00105568 | 17/17 | in | code | SHADER_BACKING | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:33` |
| 0x0010A474 | 0x0010A450 | 17/17 | in | code | RESET_SIZE | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:35` |
| 0x0012BC68 | 0x0012BC44 | 16/17, misses explained | in | code | SET_VIEWPORT | `crates/zakuro-core/src/aim_mouse.rs:1087` (+1) |
| 0x00167410 | 0x00167420 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:933` |
| 0x0016756C | 0x0016757C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x001688E0 | 0x001688F0 | 17/17 | in | code | CLEAR_COMMAND_LIST | `crates/zakuro-core/src/aim_mouse/command_lists.rs:20` |
| 0x00168EFC | 0x00168F0C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/command_lists.rs:9` |
| 0x00172A50 | 0x00172A60 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:853` |
| 0x0018AEB8 | 0x0018AEC8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:933` |
| 0x0018AF44 | 0x0018AF54 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x0019560C | 0x0019561C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:175` (+1) |
| 0x0019568C | 0x0019569C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:175` (+1) |
| 0x0019570C | 0x0019571C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:175` (+1) |
| 0x00195784 | 0x00195794 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:175` (+1) |
| 0x0019BDC4 | 0x0019BDB4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x0019CA54 | 0x0019CA44 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:731` |
| 0x0019CA58 | 0x0019CA48 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:731` |
| 0x0019CA5C | 0x0019CA4C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:732` |
| 0x0019CA60 | 0x0019CA50 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:732` |
| 0x0019CDC8 | 0x0019CDB8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x001B4C74 | 0x001B4C60 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x001B4CB4 | 0x001B4CA0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:933` |
| 0x001B4D28 | 0x001B4D14 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:933` |
| 0x001B4D4C | 0x001B4D38 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x001B4D58 | 0x001B4D44 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x001B4D70 | 0x001B4D5C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x001B4DC4 | 0x001B4DB0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:933` |
| 0x001C16D4 | 0x001C16C0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:854` (+1) |
| 0x001C59B8 | 0x001C59A4 | 17/17 | in | code | CONTINUE_KEYS | `crates/zakuro-core/src/aim_mouse.rs:303` (+1) |
| 0x001C5D2C | 0x001C5D18 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:306` |
| 0x001C66BC | 0x001C66A8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:735` |
| 0x001C66CC | 0x001C66B8 | 17/17 | in | code | CATEGORY_STEP | `crates/zakuro-core/src/aim_mouse.rs:181` (+1) |
| 0x001C66E4 | 0x001C66D0 | 17/17 | in | code | CATEGORY_NONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1756` |
| 0x001C670C | 0x001C66F8 | 17/17 | in | code | CATEGORY_TAKE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1753` (+1) |
| 0x001C706C | 0x001C7058 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:716` |
| 0x001C7E64 | 0x001C7E50 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:716` |
| 0x001C9734 | 0x001C9720 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x001CBFCC | 0x001CBFB8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:342` |
| 0x001ECB4C | 0x001ECB18 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x001ECBBC | 0x001ECB88 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x001ECBF4 | 0x001ECBC0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x001F8228 | 0x001F81F4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:305` (+1) |
| 0x001FA9EC | 0x001FA9B8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:604` (+1) |
| 0x001FAE48 | 0x001FAE14 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:619` |
| 0x001FC76C | 0x001FC738 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:583` |
| 0x0020207C | 0x00202048 | 17/17 | in | code | PICK_TREASURE_PART | `crates/zakuro-core/src/aim_mouse.rs:341` (+1) |
| 0x00219A64 | 0x00219A30 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:171` (+1) |
| 0x00219AD8 | 0x00219AA4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:171` (+1) |
| 0x00219B50 | 0x00219B1C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:171` (+1) |
| 0x00219BC8 | 0x00219B94 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:171` (+1) |
| 0x0021C86C | 0x0021C838 | 17/17 | in | code | MOVE_CHOICE_PICK | `crates/zakuro-core/src/aim_mouse.rs:1522` (+1) |
| 0x00224B80 | 0x00224B4C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x00224BA0 | 0x00224B6C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x00224BD4 | 0x00224BA0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x00224C18 | 0x00224BE4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x0022CF38 | 0x0022CF04 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:357` |
| 0x00230B5C | 0x00230B28 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x00235F98 | 0x00235EE8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:612` |
| 0x00238CBC | 0x00238C0C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x0023A9FC | 0x0023A94C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x0023C1AC | 0x0023C0FC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:172` (+1) |
| 0x0023C238 | 0x0023C188 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:172` (+1) |
| 0x0023C2C8 | 0x0023C218 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:172` (+1) |
| 0x0023C384 | 0x0023C2D4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:172` (+1) |
| 0x002412A4 | 0x002411F4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1799` |
| 0x0024130C | 0x0024125C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1800` |
| 0x00241368 | 0x002412B8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:178` (+1) |
| 0x0024235C | 0x002422AC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:5` |
| 0x00242360 | 0x002422B0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:3800` |
| 0x0024270C | 0x0024265C | 17/17 | in | code | BODY_LIST | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:67` (+1) |
| 0x002428F8 | 0x00242848 | 17/17 | in | code | BODY_FOUND | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:24` |
| 0x00245624 | 0x00245574 | 17/17 | in | code | OFFERING_KEYS | `crates/zakuro-core/src/aim_mouse.rs:688` |
| 0x002474B0 | 0x00247400 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:174` (+1) |
| 0x0024751C | 0x0024746C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:174` (+1) |
| 0x00247588 | 0x002474D8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:174` (+1) |
| 0x002475F4 | 0x00247544 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:174` (+1) |
| 0x0024E9F8 | 0x0024E948 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:356` |
| 0x00251624 | 0x00251574 | 17/17 | in | code | CAULDRON | `crates/zakuro-core/src/aim_mouse.rs:189` |
| 0x00251C40 | 0x00251B90 | 17/17 | in | code | CAULDRON | `crates/zakuro-core/src/aim_mouse.rs:189` |
| 0x00251D74 | 0x00251CC4 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:495` |
| 0x002535C0 | 0x00253510 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:176` (+1) |
| 0x00253610 | 0x00253560 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:176` (+1) |
| 0x00253660 | 0x002535B0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:176` (+1) |
| 0x002536B0 | 0x00253600 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:176` (+1) |
| 0x002576C4 | 0x00257614 | 17/17 | in | code | MUSIC_GALLERY_STEP | `crates/zakuro-core/src/aim_mouse.rs:678` |
| 0x0025EF84 | 0x0025EED4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:78` (+3) |
| 0x00260868 | 0x002607B8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:933` |
| 0x0026E0A0 | 0x0026DFF0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:169` (+1) |
| 0x0026E114 | 0x0026E064 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:169` (+1) |
| 0x0026E18C | 0x0026E0DC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:169` (+1) |
| 0x0026E204 | 0x0026E154 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:169` (+1) |
| 0x00275CA0 | 0x00275BF0 | 16/17, misses explained | in | code | DESCRIPTOR_KEY | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:68` (+1) |
| 0x0027B100 | 0x0027B050 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:192` |
| 0x0027BBA0 | 0x0027BAF0 | 17/17 | in | code | CAULDRON_CURSOR_KEYS_DONE | `crates/zakuro-core/src/aim_mouse.rs:193` (+1) |
| 0x0027EED4 | 0x0027EE24 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:651` |
| 0x0027F2E4 | 0x0027F234 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:651` |
| 0x00283DE0 | 0x00283D30 | 17/17 | in | code | APPLY_PRACTICE_QUEUE | `crates/zakuro-core/src/aim_mouse.rs:382` (+1) |
| 0x00284898 | 0x002847E8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:170` (+1) |
| 0x00284948 | 0x00284898 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:170` (+1) |
| 0x002849F8 | 0x00284948 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:170` (+1) |
| 0x00284AA8 | 0x002849F8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:170` (+1) |
| 0x00289244 | 0x00289194 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:777` |
| 0x0028F8EC | 0x0028F82C | 17/17 | in | code | LIGHT_DIALOG_PICKED | `crates/zakuro-core/src/aim_mouse.rs:878` (+1) |
| 0x00293848 | 0x00293788 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:173` (+1) |
| 0x002938CC | 0x0029380C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:173` (+1) |
| 0x002952F4 | 0x00295234 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:844` |
| 0x00297A58 | 0x00297998 | 17/17 | in | code | RECORDS_REFRESH | `crates/zakuro-core/src/aim_mouse.rs:687` |
| 0x0029B26C | 0x0029B1AC | 16/17, misses explained | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:496` (+1) |
| 0x0029BCAC | 0x0029BBEC | 17/17 | in | code | CONTROLS | `crates/zakuro-core/src/aim_mouse.rs:1527` (+1) |
| 0x002A1FD8 | 0x002A1F18 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x002A3374 | 0x002A32B4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:80` (+3) |
| 0x002A3378 | 0x002A32B8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:80` (+2) |
| 0x002A3470 | 0x002A33B0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:80` (+2) |
| 0x002A3474 | 0x002A33B4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:80` |
| 0x002A34C8 | 0x002A3408 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:80` (+3) |
| 0x002A34CC | 0x002A340C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:80` (+2) |
| 0x002A3EC4 | 0x002A3E04 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x002A3F9C | 0x002A3EDC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x002A3FCC | 0x002A3F0C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:930` |
| 0x002A4070 | 0x002A3FB0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x002B435C | 0x002B427C | 16/17, misses explained | in | code | BUTTONS_SOUND | `crates/zakuro-core/src/aim_mouse.rs:470` (+1) |
| 0x002B4428 | 0x002B4348 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:501` |
| 0x002B6DB8 | 0x002B6CD8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x002B75E4 | 0x002B7504 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:180` (+1) |
| 0x002B7638 | 0x002B7558 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:180` (+1) |
| 0x002B7688 | 0x002B75A8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:180` (+1) |
| 0x002B76E0 | 0x002B7600 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:180` (+1) |
| 0x002BB14C | 0x002BB050 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:932` |
| 0x002BC5A4 | 0x002BC4A8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:179` (+2) |
| 0x002BC618 | 0x002BC51C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:179` (+2) |
| 0x002BC66C | 0x002BC570 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1895` |
| 0x002BC688 | 0x002BC58C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:179` (+2) |
| 0x002BC6CC | 0x002BC5D0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:179` (+2) |
| 0x002BC6E8 | 0x002BC5EC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1896` |
| 0x002BFE50 | 0x002BFD54 | 17/17 | in | code | LEAVE_PART | `crates/zakuro-core/src/aim_mouse.rs:498` (+1) |
| 0x002C5398 | 0x002C529C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:666` (+1) |
| 0x002C5588 | 0x002C548C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:666` (+1) |
| 0x002C74DC | 0x002C73E0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:998` |
| 0x002CC0AC | 0x002CBFB0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:647` |
| 0x002CC320 | 0x002CC224 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:751` |
| 0x002CC3B0 | 0x002CC2B4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:651` |
| 0x002D50FC | 0x002D5000 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:782` (+1) |
| 0x002D5430 | 0x002D5334 | 17/17 | in | code | OUTLINE_OTHER_PART | `crates/zakuro-core/src/aim_mouse.rs:778` (+1) |
| 0x002D562C | 0x002D5530 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:827` |
| 0x002D56CC | 0x002D55D0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:828` (+1) |
| 0x002D590C | 0x002D5810 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:177` (+2) |
| 0x002D5B40 | 0x002D5A44 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:177` (+3) |
| 0x002D5D74 | 0x002D5C78 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:177` (+2) |
| 0x002D699C | 0x002D68A0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:177` (+1) |
| 0x002DC68C | 0x002DC590 | 17/17 | in | code | LIGHT_DIALOG_PICKED | `crates/zakuro-core/src/aim_mouse.rs:879` (+1) |
| 0x002E1328 | 0x002E122C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:8` |
| 0x002E135C | 0x002E1260 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:173` (+1) |
| 0x002E1460 | 0x002E1364 | 17/17 | in | code | LEFT_MISSED | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:25` |
| 0x002E1490 | 0x002E1394 | 17/17 | in | code | LEFT_REDRAWN | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:31` |
| 0x002E14DC | 0x002E13E0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:9` |
| 0x002E16C4 | 0x002E15C8 | 17/17 | in | code | TOUCH_MISSED | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:27` |
| 0x002E16D4 | 0x002E15D8 | 17/17 | in | code | TOUCH_TOGGLED | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:33` |
| 0x002E1820 | 0x002E1724 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:8` |
| 0x002E1854 | 0x002E1758 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:173` (+1) |
| 0x002E1958 | 0x002E185C | 17/17 | in | code | RIGHT_MISSED | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:26` |
| 0x002E1984 | 0x002E1888 | 17/17 | in | code | RIGHT_REDRAWN | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:32` |
| 0x002E1CF8 | 0x002E1BFC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:793` |
| 0x002E2F4C | 0x002E2E50 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:844` (+1) |
| 0x002E5448 | 0x002E534C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:926` (+1) |
| 0x002E5608 | 0x002E550C | 17/17 | in | code | OUTLINE_SUBTITLES_PART | `crates/zakuro-core/src/aim_mouse.rs:926` (+1) |
| 0x002EA7A0 | 0x002EA6A4 | 17/17 | in | code | OUTLINE_PRACTICE_PART, QUEUE_PART | `crates/zakuro-core/src/aim_mouse.rs:382` (+3) |
| 0x002ECCF4 | 0x002ECBF8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:931` |
| 0x002ECE08 | 0x002ECD0C | 17/17 | in | code | SOLO_CAMERA_RET1 | `crates/zakuro-core/src/aim_mouse.rs:538` |
| 0x002EDEC0 | 0x002EDDC4 | 17/17 | in | code | SOLO_CAMERA_RET2 | `crates/zakuro-core/src/aim_mouse.rs:539` |
| 0x002EEF10 | 0x002EEE14 | 17/17 | in | code | APPLY_CONTROLS | `crates/zakuro-core/src/aim_mouse.rs:1505` (+2) |
| 0x002F0770 | 0x002F0674 | 17/17 | in | test |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:4739` (+3) |
| 0x002F0DEC | 0x002F0CF0 | 17/17 | in | test |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:4740` (+2) |
| 0x002FB9E0 | 0x002FB8E4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:503` (+1) |
| 0x002FEA08 | 0x002FE90C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:627` |
| 0x002FF834 | 0x002FF738 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:636` |
| 0x00302488 | 0x0030238C | 17/17 | in | code | OUTLINE_FILE_PART | `crates/zakuro-core/src/aim_mouse.rs:409` (+1) |
| 0x0030296C | 0x00302870 | 17/17 | in | code | SHOW_NODE | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:19` (+1) |
| 0x00305D44 | 0x00305C48 | 17/17 | in | code | CAULDRON_CURSOR_MOVED | `crates/zakuro-core/src/aim_mouse.rs:195` (+1) |
| 0x003062F0 | 0x003061F4 | 17/17 | in | code | SET_CAULDRON_CURSOR | `crates/zakuro-core/src/aim_mouse.rs:195` (+1) |
| 0x0030B5B4 | 0x0030B4B8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:385` (+1) |
| 0x0030B68C | 0x0030B590 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:387` |
| 0x00314DF8 | 0x00314CFC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:879` (+1) |
| 0x003181C0 | 0x003180C4 | 17/17 | in | code | CONTROLS_PAGE | `crates/zakuro-core/src/aim_mouse.rs:799` (+1) |
| 0x003186E8 | 0x003185EC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:794` (+1) |
| 0x00318748 | 0x0031864C | 17/17 | in | code | A_MISSED | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:28` |
| 0x00318774 | 0x00318678 | 17/17 | in | code | A_REDRAWN | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:36` |
| 0x00318C74 | 0x00318B78 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:16` |
| 0x00318DD0 | 0x00318CD4 | 17/17 | in | code | CONTROLS_ROWS | `crates/zakuro-core/src/aim_mouse.rs:792` (+1) |
| 0x00319068 | 0x00318F6C | 17/17 | in | code | REDRAWN | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:29` |
| 0x0031907C | 0x00318F80 | 17/17 | in | code | MN_G_ON | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:43` |
| 0x00319084 | 0x00318F88 | 17/17 | in | code | MN_G_OFF | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:44` |
| 0x00319090 | 0x00318F94 | 17/17 | in | code | MN_R_ON | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:45` |
| 0x00319098 | 0x00318F9C | 17/17 | in | code | MN_R_OFF | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:46` |
| 0x003190A4 | 0x00318FA8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/generated_rows.rs:17` |
| 0x0031AA88 | 0x0031A98C | 17/17 | in | code | LIST_SCROLL | `crates/zakuro-core/src/aim_mouse.rs:675` (+1) |
| 0x0031AED8 | 0x0031ADDC | 17/17 | in | code | REFRESH_LIST | `crates/zakuro-core/src/aim_mouse.rs:555` (+1) |
| 0x00321720 | 0x00321624 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:168` (+1) |
| 0x0032178C | 0x00321690 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:168` (+1) |
| 0x003217F8 | 0x003216FC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:168` (+1) |
| 0x00321864 | 0x00321768 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:168` (+1) |
| 0x00321D28 | 0x00321C2C | 17/17 | in | code | SOLO_CAMERA | `crates/zakuro-core/src/aim_mouse.rs:537` |
| 0x00322C34 | 0x00322B38 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:546` (+1) |
| 0x00322DB0 | 0x00322CB4 | 17/17 | in | code | OUTLINE_ALTAR | `crates/zakuro-core/src/aim_mouse.rs:545` (+1) |
| 0x00326D74 | 0x00326C6C | 17/17 | in | code | PART_LOOKUP | `crates/zakuro-core/src/aim_mouse.rs:212` (+2) |
| 0x00334D3C | 0x00334C34 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:593` |
| 0x003374D0 | 0x003373C8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:411` (+1) |
| 0x00340ED4 | 0x00340DCC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:386` |
| 0x00343FF8 | 0x00343EF0 | 17/17 | in | code | PICK_CHAPTER | `crates/zakuro-core/src/aim_mouse.rs:428` (+1) |
| 0x00345C18 | 0x00345B10 | 17/17 | in | code | OUTLINE_VAULT | `crates/zakuro-core/src/aim_mouse.rs:282` (+1) |
| 0x00345FDC | 0x00345ED4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:284` (+1) |
| 0x0034E1B8 | 0x0034E0B0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:467` |
| 0x003506C4 | 0x003505BC | 11/17, misses explained | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:167` (+4) |
| 0x00352A9C | 0x00352994 | 17/17 | in | code | COPY_NAME | `crates/zakuro-core/src/aim_mouse.rs:475` |
| 0x003636F8 | 0x003635F0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1465` |
| 0x003668E8 | 0x003667E0 | 17/17 | in | code | OUTLINE_CHAPTER_BACK | `crates/zakuro-core/src/aim_mouse.rs:427` (+1) |
| 0x00367394 | 0x0036728C | 17/17 | in | code | OUTLINE_CHAPTER_LIST | `crates/zakuro-core/src/aim_mouse.rs:426` (+1) |
| 0x003675C0 | 0x003674B8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:432` (+1) |
| 0x0036F59C | 0x0036F494 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:471` (+1) |
| 0x0036FB58 | 0x0036FA50 | 17/17 | in | code | REFRESH_BUTTONS | `crates/zakuro-core/src/aim_mouse.rs:468` (+1) |
| 0x00370300 | 0x003701F8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:523` (+1) |
| 0x003901C4 | 0x003900BC | 17/17 | in | code | PROJECTION | `crates/zakuro-core/src/aim_mouse.rs:1147` (+1) |
| 0x003B50EC | 0x003B4FE4 | 17/17 | in | code |  | `kiu/overrides/string.c:94` (+1) |
| 0x00425DB4 | 0x00425CAC | 17/17 | in | code |  | `kiu/overrides/string.c:22` (+1) |
| 0x00425F00 | 0x00425DF8 | 17/17 | in | code |  | `kiu/overrides/memory.c:19` (+1) |
| 0x00425F74 | 0x00425E6C | 17/17 | in | code |  | `kiu/overrides/string.c:64` (+1) |
| 0x00448770 | 0x00448668 | 17/17 | in | code |  | `kiu/overrides/string.c:106` (+1) |
| 0x00463634 | 0x0046352C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:21` |
| 0x004641E0 | 0x004640D8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/script_fades.rs:49` |
| 0x00464210 | 0x00464108 | 17/17 | in | code | FADED_IN | `crates/zakuro-core/src/aim_mouse/script_fades.rs:53` |
| 0x00474774 | 0x0047466C | 17/17 | in | code | ALLOCATE | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:36` |
| 0x0048A794 | 0x0048A68C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:79` |
| 0x0048A7E4 | 0x0048A6DC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:48` |
| 0x0048A7EC | 0x0048A6E4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:49` |
| 0x0048C578 | 0x0048C470 | 17/17 | in | code | CLEAR_WORKS | `crates/zakuro-core/src/aim_mouse/script_fades.rs:18` (+1) |
| 0x004C5E44 | 0x004C5D3C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/script_fades.rs:105` |
| 0x005138EC | 0x005137E4 | 16/17, misses explained | by-shift | code | FONT | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:34` |
| 0x00513940 | 0x00513838 | 17/17 | by-shift | code | FONT_TEXT | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:35` |
| 0x00513988 | 0x00513880 | 17/17 | by-shift | code | FONT_LENGTH | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:36` |
| 0x00513A78 | 0x00513970 | 17/17 | by-shift | code | FONT_QUEUE | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:37` |
| 0x00538B34 | 0x00538A2C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/script_fades.rs:42` |
| 0x0057A98C | 0x0057A884 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:53` |
| 0x005CB24C | 0x005CB100 | 17/17 | in | code | FONT_DRAW | `crates/zakuro-core/src/aim_mouse/menu_top.rs:19` (+1) |
| 0x005CB2A8 | 0x005CB15C | 17/17 | in | code | FONT_DRAWN | `crates/zakuro-core/src/aim_mouse/menu_top.rs:24` |
| 0x0060634C | 0x0060624C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1130` |
| 0x006063E8 | 0x006062E8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1126` |
| 0x0060D3EC | 0x0060D2EC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1196` |
| 0x0060D66C | 0x0060D56C | 17/17 | in | code | TOP_UI_AFTER_HUD, TRAINING_HUD | `crates/zakuro-core/src/aim_mouse.rs:1173` (+1) |
| 0x0060D68C | 0x0060D58C | 17/17 | in | code | PAUSED_LABEL | `crates/zakuro-core/src/aim_mouse.rs:1198` (+1) |
| 0x0060D93C | 0x0060D83C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1193` |
| 0x0060DA48 | 0x0060D948 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1294` |
| 0x0060DBB4 | 0x0060DAB4 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1198` |
| 0x0060DC7C | 0x0060DB7C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1496` |
| 0x0060DD04 | 0x0060DC04 | 17/17 | in | code | PAUSE_KEY | `crates/zakuro-core/src/aim_mouse.rs:1499` |
| 0x0060DD10 | 0x0060DC10 | 17/17 | in | code | PAUSE_TOUCH | `crates/zakuro-core/src/aim_mouse.rs:1503` |
| 0x0060DD28 | 0x0060DC28 | 17/17 | in | code | PAUSE_INPUT_DONE | `crates/zakuro-core/src/aim_mouse.rs:1531` |
| 0x006D269C | 0x006D259C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1092` |
| 0x006D26C4 | 0x006D25C4 | 17/17 | in | code | AFTER_AIM_DELTA | `crates/zakuro-core/src/aim_mouse.rs:1095` |
| 0x006D2ABC | 0x006D29BC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1102` |
| 0x006D2D8C | 0x006D2C8C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1102` |
| 0x006D2E18 | 0x006D2D18 | 17/17 | in | code | AIM_OWNERSHIP | `crates/zakuro-core/src/aim_mouse.rs:1100` |
| 0x006D2ED4 | 0x006D2DD4 | 17/17 | in | code | BEFORE_CAMERA_TURN | `crates/zakuro-core/src/aim_mouse.rs:1106` |
| 0x00703B68 | 0x007039D4 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1123` |
| 0x00718120 | 0x00717F8C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:957` |
| 0x0071C420 | 0x0071C28C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:209` |
| 0x00721484 | 0x007212F0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1201` |
| 0x00721C64 | 0x00721AD0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1199` |
| 0x007226C4 | 0x00722530 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1561` |
| 0x00722758 | 0x007225C4 | 17/17 | in | code | DIALOG_INPUT | `crates/zakuro-core/src/aim_mouse.rs:1565` |
| 0x007229E4 | 0x00722850 | 17/17 | in | code | DIALOG_CURSOR_SOUND | `crates/zakuro-core/src/aim_mouse.rs:1568` |
| 0x00722A50 | 0x007228BC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1199` |
| 0x00722AF4 | 0x00722960 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1203` |
| 0x00722B0C | 0x00722978 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1204` |
| 0x00722BA4 | 0x00722A10 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1211` |
| 0x00722C30 | 0x00722A9C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1212` |
| 0x00722C3C | 0x00722AA8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1213` |
| 0x00722D14 | 0x00722B80 | 16/17, misses explained | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1214` |
| 0x00722DAC | 0x00722C18 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1215` |
| 0x00722DB8 | 0x00722C24 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1216` |
| 0x00724AE0 | 0x0072494C | 16/17, misses explained | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1226` |
| 0x00724BE4 | 0x00724A50 | 17/17 | in | code | AUTOSAVE | `crates/zakuro-core/src/aim_mouse/hud_display.rs:26` |
| 0x00724C5C | 0x00724AC8 | 17/17 | in | code | AUTOSAVE_SKIPPED | `crates/zakuro-core/src/aim_mouse/hud_display.rs:27` |
| 0x00724DD8 | 0x00724C44 | 17/17 | in | code | BATTERY | `crates/zakuro-core/src/aim_mouse/hud_display.rs:24` |
| 0x00724E8C | 0x00724CF8 | 17/17 | in | code | BATTERY_END | `crates/zakuro-core/src/aim_mouse/hud_display.rs:25` |
| 0x007255AC | 0x00725418 | 16/17, misses explained | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1202` (+1) |
| 0x00725784 | 0x007255F0 | 17/17 | in | code | LOADING_PASS | `crates/zakuro-core/src/aim_mouse.rs:1228` |
| 0x00725818 | 0x00725684 | 17/17 | in | code | TIP_BAR_FLUSHED | `crates/zakuro-core/src/aim_mouse.rs:1229` |
| 0x00725828 | 0x00725694 | 17/17 | in | code | LOADING_ORB_FLUSHED, TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:1203` (+4) |
| 0x007258C0 | 0x0072572C | 17/17 | in | code | DIALOG_TEXT | `crates/zakuro-core/src/aim_mouse.rs:1220` |
| 0x00725970 | 0x007257DC | 17/17 | in | code | TIP_CAMERA | `crates/zakuro-core/src/aim_mouse.rs:1235` |
| 0x00727804 | 0x00727670 | 17/17 | in | code | TOP_SCENE_SETUP | `crates/zakuro-core/src/aim_mouse.rs:949` (+1) |
| 0x00727C24 | 0x00727A90 | 17/17 | in | code | TOP_SCENE_3D_DRAW | `crates/zakuro-core/src/aim_mouse.rs:950` (+3) |
| 0x00727E88 | 0x00727CF4 | 17/17 | in | code | RIGHT_EYE_LAYER | `crates/zakuro-core/src/aim_mouse.rs:968` |
| 0x00727ED0 | 0x00727D3C | 17/17 | in | code | LEFT_EYE_AGAIN | `crates/zakuro-core/src/aim_mouse.rs:969` |
| 0x00727F10 | 0x00727D7C | 17/17 | in | code | TOP_TEXT | `crates/zakuro-core/src/aim_mouse.rs:960` |
| 0x00727F14 | 0x00727D80 | 17/17 | in | code | TOP_TEXT_DRAWN | `crates/zakuro-core/src/aim_mouse.rs:961` |
| 0x0072A034 | 0x00729EA0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:946` |
| 0x0072A050 | 0x00729EBC | 17/17 | in | code | START | `crates/zakuro-core/src/aim_mouse/menu_top.rs:11` |
| 0x0072A07C | 0x00729EE8 | 17/17 | in | code | TOP_SCENE_3D | `crates/zakuro-core/src/aim_mouse.rs:952` |
| 0x0072A09C | 0x00729F08 | 17/17 | in | code | TOP_SCENE_DRAWN | `crates/zakuro-core/src/aim_mouse.rs:953` |
| 0x0072A0B4 | 0x00729F20 | 17/17 | in | code | FINISHED | `crates/zakuro-core/src/aim_mouse/menu_top.rs:12` |
| 0x007462A4 | 0x00746110 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1108` |
| 0x0074651C | 0x00746388 | 17/17 | in | code | PITCH_LIMITS | `crates/zakuro-core/src/aim_mouse.rs:1113` |
| 0x007472BC | 0x00747134 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:32` |
| 0x0076E854 | 0x0076E6CC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1137` |
| 0x0076EBF0 | 0x0076EA68 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1138` |
| 0x00772490 | 0x00772308 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1131` |
| 0x007724B4 | 0x0077232C | 17/17 | in | code | CAMERA_ZOOM_RATIO | `crates/zakuro-core/src/aim_mouse.rs:1135` |
| 0x007C4854 | 0x007C46CC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1455` |
| 0x007C4DC0 | 0x007C4C38 | 17/17 | in | code | RETICLE_DRAW | `crates/zakuro-core/src/aim_mouse.rs:1459` |
| 0x007C8ECC | 0x007C8D44 | 17/17 | in | code | BOTTOM_SCENE_DRAW | `crates/zakuro-core/src/aim_mouse.rs:981` (+1) |
| 0x007C90F8 | 0x007C8F70 | 17/17 | in | code | BOTTOM_TRANSLUCENT | `crates/zakuro-core/src/aim_mouse/menu_top.rs:10` |
| 0x007C912C | 0x007C8FA4 | 17/17 | in | code | BOTTOM_TEXT | `crates/zakuro-core/src/aim_mouse/menu_top.rs:9` |
| 0x007C91C4 | 0x007C903C | 17/17 | in | code | BOTTOM_SCENE_3D_DRAWN | `crates/zakuro-core/src/aim_mouse.rs:992` |
| 0x007C9220 | 0x007C9098 | 17/17 | in | code | BOTTOM_SCENE_RETURN | `crates/zakuro-core/src/aim_mouse.rs:993` |
| 0x007EF350 | 0x007EF1C8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1122` (+1) |
| 0x007EF464 | 0x007EF2DC | 17/17 | in | code | CAMERA_DISTANCE | `crates/zakuro-core/src/aim_mouse.rs:1128` |
| 0x0080B100 | 0x0080AF78 | 17/17 | in | code | CIRCLE_SHADOW_DRAW | `crates/zakuro-core/src/aim_mouse/menu_top.rs:15` (+1) |
| 0x00828E14 | 0x00828C8C | 17/17 | in | code | STEP | `crates/zakuro-core/src/aim_mouse/variable_step.rs:7` (+1) |
| 0x00828E30 | 0x00828CA8 | 17/17 | in | code | STEP_FRAMES | `crates/zakuro-core/src/aim_mouse/script_fades.rs:57` (+2) |
| 0x00828E34 | 0x00828CAC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:3` |
| 0x00828E8C | 0x00828D04 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:51` |
| 0x00828E90 | 0x00828D08 | 17/17 | in | code | UPDATES | `crates/zakuro-core/src/aim_mouse/variable_step.rs:25` |
| 0x0082905C | 0x00828ED4 | 17/17 | in | code | SECONDS | `crates/zakuro-core/src/aim_mouse/variable_step.rs:34` |
| 0x008F5FB4 | 0x008F5E2C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:4037` |
| 0x00909ACC | 0x00909944 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1208` (+1) |
| 0x00909D54 | 0x00909BCC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1206` |
| 0x0090A56C | 0x0090A3E4 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:977` |
| 0x0090A5B4 | 0x0090A42C | 17/17 | in | code | CAMERA_CALL | `crates/zakuro-core/src/aim_mouse.rs:972` (+2) |
| 0x0090A5C8 | 0x0090A440 | 17/17 | in | code | CAMERA_CALL_COPIED | `crates/zakuro-core/src/aim_mouse.rs:979` |
| 0x0090A6A4 | 0x0090A51C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1208` |
| 0x0090FFA0 | 0x0090FE18 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1207` |
| 0x0091041C | 0x00910294 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:50` |
| 0x00916234 | 0x009160AC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:3853` |
| 0x009164A8 | 0x00916320 | 16/17, misses explained | in | code | SCISSOR | `crates/zakuro-core/src/aim_mouse/menu_top.rs:7` |
| 0x00916580 | 0x009163F8 | 17/17 | in | code | SCISSOR_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:8` |
| 0x00916588 | 0x00916400 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:3287` |
| 0x009166E0 | 0x00916558 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1021` |
| 0x00919E90 | 0x00919D08 | 17/17 | in | code |  | `kiu/overrides/input_sample.c:36` (+1) |
| 0x00919ED0 | 0x00919D48 | 17/17 | in | code |  | `kiu/overrides/input_sample.c:51` (+1) |
| 0x00919EF4 | 0x00919D6C | 17/17 | in | code |  | `kiu/overrides/input_sample.c:66` (+1) |
| 0x00919F38 | 0x00919DB0 | 17/17 | in | code |  | `kiu/overrides/input_sample.c:79` (+1) |
| 0x00919F7C | 0x00919DF4 | 17/17 | in | code |  | `kiu/overrides/input_sample.c:90` (+1) |
| 0x0092E4F8 | 0x0092E370 | 17/17 | in | code | PASS_BEGIN | `crates/zakuro-core/src/aim_mouse.rs:1166` (+1) |
| 0x0092EDA8 | 0x0092EC20 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1225` |
| 0x0092F408 | 0x0092F26C | 11/17, misses explained | in | code | SPRITE_FLUSH | `crates/zakuro-core/src/aim_mouse.rs:1145` |
| 0x009E2BB4 | 0x009E2A18 | 17/17 | in | code | DRAW_PORTRAITS | `crates/zakuro-core/src/aim_mouse.rs:1288` |
| 0x009E9A14 | 0x009E9824 | 17/17 | in | code | DRAW_MESSAGE_LINE | `crates/zakuro-core/src/aim_mouse.rs:1276` |
| 0x009E9B94 | 0x009E99A4 | 17/17 | in | code | DRAW_MESSAGE_LINE_TOP | `crates/zakuro-core/src/aim_mouse.rs:1341` |
| 0x009EA06C | 0x009E9E7C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1336` |
| 0x009EAC80 | 0x009EAA90 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1339` (+2) |
| 0x009F0038 | 0x009EF8D4 | 17/17 | in | code | SCORE | `crates/zakuro-core/src/aim_mouse/hud_display.rs:21` |
| 0x009F2328 | 0x009F2108 | 9/17, misses explained | gap | code | VIEW_PROMPT | `crates/zakuro-core/src/aim_mouse/hud_display.rs:23` |
| 0x009F2F90 | 0x009F2CF8 | 17/17 | in | code | SCORE_FLUSH_CALLER, TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:1280` (+1) |
| 0x009F438C | 0x009F40F4 | 17/17 | in | code | HEALTH | `crates/zakuro-core/src/aim_mouse/hud_display.rs:18` |
| 0x009F45FC | 0x009F4364 | 17/17 | in | code | TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:4722` |
| 0x009F4800 | 0x009F4568 | 17/17 | in | code | TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:4722` |
| 0x009F4BD4 | 0x009F493C | 17/17 | in | code | TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:4722` |
| 0x009F52C8 | 0x009F5030 | 17/17 | in | code | TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:4722` |
| 0x009F557C | 0x009F52E4 | 17/17 | in | code | TOP_HUD | `crates/zakuro-core/src/aim_mouse.rs:4722` |
| 0x009F60F8 | 0x009F5E60 | 13/17, misses explained | in | code | TOGETHER_HEALTH | `crates/zakuro-core/src/aim_mouse/hud_display.rs:20` |
| 0x00A01A1C | 0x00A017B8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1193` |
| 0x00A01A4C | 0x00A017E8 | 17/17 | in | code | PAUSE_LOOT | `crates/zakuro-core/src/aim_mouse.rs:1260` |
| 0x00A01B40 | 0x00A018DC | 17/17 | in | code | BAND_FLUSH | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:14` |
| 0x00A01DA0 | 0x00A01B3C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1500` |
| 0x00A01EF4 | 0x00A01C90 | 17/17 | in | code | LIST_BACKGROUND | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:17` |
| 0x00A01FC8 | 0x00A01D64 | 11/17, misses explained | in | code | PAUSE_OPTIONS_DIMMING | `crates/zakuro-core/src/aim_mouse.rs:1255` |
| 0x00A02364 | 0x00A02100 | 17/17 | in | code | ROW_ACTIVATE | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:25` |
| 0x00A0236C | 0x00A02108 | 17/17 | in | code | ACTIVATE_ALLOWED | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:26` |
| 0x00A02390 | 0x00A0212C | 17/17 | in | code | MORE_CONTROLS_BACK | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:30` |
| 0x00A02A80 | 0x00A0281C | 17/17 | in | code | ACTIVATED | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:32` |
| 0x00A03078 | 0x00A02E14 | 17/17 | in | code | LIST_DRAW | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:18` |
| 0x00A031A0 | 0x00A02F3C | 17/17 | in | code | ROW_DRAW | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:19` |
| 0x00A031A4 | 0x00A02F40 | 17/17 | in | code | ROW_DRAWN | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:20` |
| 0x00A03DEC | 0x00A03B8C | 17/17 | in | code | ROW_APPLY | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:27` |
| 0x00A04710 | 0x00A044B0 | 17/17 | in | code | PAUSE_ROW | `crates/zakuro-core/src/aim_mouse.rs:1258` |
| 0x00A04B34 | 0x00A048D4 | 17/17 | in | code | PAUSE_ROW | `crates/zakuro-core/src/aim_mouse.rs:1258` |
| 0x00A04D14 | 0x00A04AA0 | 17/17 | in | code | PAUSE_ROW | `crates/zakuro-core/src/aim_mouse.rs:1258` |
| 0x00A04F00 | 0x00A04C90 | 17/17 | in | code | PAUSE_ROW | `crates/zakuro-core/src/aim_mouse.rs:1258` |
| 0x00A05798 | 0x00A05528 | 16/17, misses explained | in | code | ROW_HELP | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:33` |
| 0x00A05C70 | 0x00A05A00 | 16/17, misses explained | in | code | PAUSE_BACK | `crates/zakuro-core/src/aim_mouse.rs:1259` |
| 0x00A06188 | 0x00A05F18 | 17/17 | in | code | OPTIONS_TOUCHES | `crates/zakuro-core/src/aim_mouse.rs:1533` (+1) |
| 0x00A0621C | 0x00A05FAC | 17/17 | in | code | LIST_TOUCH | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:21` |
| 0x00A06378 | 0x00A06108 | 17/17 | in | code | LIST_MISS | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:22` |
| 0x00A06384 | 0x00A06114 | 17/17 | in | code | OPTIONS_OPTION_FOUND | `crates/zakuro-core/src/aim_mouse.rs:1539` |
| 0x00A0867C | 0x00A083FC | 17/17 | in | code | PAUSE_TOUCHES | `crates/zakuro-core/src/aim_mouse.rs:1532` (+1) |
| 0x00A08820 | 0x00A085A0 | 17/17 | in | code | PAUSE_OPTION_FOUND | `crates/zakuro-core/src/aim_mouse.rs:1538` |
| 0x00A0C5A8 | 0x00A0C314 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1497` (+1) |
| 0x00A0CA34 | 0x00A0C7A0 | 17/17 | in | code | PAUSE_HINT_BAR | `crates/zakuro-core/src/aim_mouse.rs:1264` |
| 0x00A0CC04 | 0x00A0C970 | 16/17, misses explained | in | code | PAUSE_HINT | `crates/zakuro-core/src/aim_mouse.rs:1265` |
| 0x00A0D22C | 0x00A0CF98 | 17/17 | in | code | PAUSE_FIRST_PAGE | `crates/zakuro-core/src/aim_mouse.rs:1254` |
| 0x00A0D524 | 0x00A0D290 | 17/17 | in | code | REMOVE_DISPLAY | `crates/zakuro-core/src/aim_mouse.rs:1270` |
| 0x00A0D5DC | 0x00A0D348 | 17/17 | in | code | REMOVE_DISPLAY | `crates/zakuro-core/src/aim_mouse.rs:1270` |
| 0x00A0D788 | 0x00A0D4F4 | 17/17 | in | code | PAUSE_BUTTONS | `crates/zakuro-core/src/aim_mouse.rs:1244` |
| 0x00A0D88C | 0x00A0D5F8 | 17/17 | in | code | PAUSE_BUTTONS | `crates/zakuro-core/src/aim_mouse.rs:1244` |
| 0x00A0D9F8 | 0x00A0D764 | 17/17 | in | code | PAUSE_BUTTONS | `crates/zakuro-core/src/aim_mouse.rs:1244` |
| 0x00A0DB00 | 0x00A0D86C | 17/17 | in | code | PAUSE_BUTTONS | `crates/zakuro-core/src/aim_mouse.rs:1244` |
| 0x00A0E290 | 0x00A0DFFC | 17/17 | in | code | PAUSE_LOOT | `crates/zakuro-core/src/aim_mouse.rs:1260` |
| 0x00A0E338 | 0x00A0E0A4 | 17/17 | in | code | PAUSE_LOOT | `crates/zakuro-core/src/aim_mouse.rs:1260` |
| 0x00A0F9E8 | 0x00A0F754 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1352` (+1) |
| 0x00A100B0 | 0x00A0FE1C | 16/17, misses explained | in | code | POWERS | `crates/zakuro-core/src/aim_mouse/hud_display.rs:39` |
| 0x00A129F0 | 0x00A12770 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1471` |
| 0x00A13304 | 0x00A13084 | 17/17 | in | code | SPECIAL_ORB | `crates/zakuro-core/src/aim_mouse/hud_display.rs:37` |
| 0x00A15D3C | 0x00A15E28 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:4432` |
| 0x00A171B4 | 0x00A172A0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1488` |
| 0x00A17A10 | 0x00A17AFC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1472` (+2) |
| 0x00A17F70 | 0x00A1805C | 16/17, misses explained | in | code | BOTTOM_BATTLE_UI | `crates/zakuro-core/src/aim_mouse.rs:1302` (+1) |
| 0x00A17FF4 | 0x00A180E0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/hud_display.rs:22` |
| 0x00A18060 | 0x00A1814C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/hud_display.rs:22` |
| 0x00A18130 | 0x00A1821C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1356` |
| 0x00A181CC | 0x00A182B8 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1348` |
| 0x00A18204 | 0x00A182F0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1354` |
| 0x00A18224 | 0x00A18310 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1355` |
| 0x00A18244 | 0x00A18330 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1353` |
| 0x00A182C4 | 0x00A183B0 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1295` |
| 0x00A182E0 | 0x00A183CC | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/hud_display.rs:20` |
| 0x00A18368 | 0x00A18454 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1357` |
| 0x00A18400 | 0x00A184EC | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1349` |
| 0x00A18430 | 0x00A1851C | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1350` |
| 0x00A191DC | 0x00A192C8 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/hud_display.rs:26` |
| 0x00A192E4 | 0x00A193D0 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:1348` |
| 0x00A1994C | 0x00A19A38 | 17/17 | in | code | HEARTS_END | `crates/zakuro-core/src/aim_mouse/hud_display.rs:49` |
| 0x00A30D00 | 0x00A30DEC | 17/17 | in | code | UI_COMMANDS | `crates/zakuro-core/src/aim_mouse.rs:1467` |
| 0x00A3115C | 0x00A31248 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1498` (+1) |
| 0x00A31530 | 0x00A3161C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:29` |
| 0x00A35638 | 0x00A35724 | 17/17 | in | test | TEXT_LOOP | `crates/zakuro-core/src/aim_mouse.rs:4901` |
| 0x00A35750 | 0x00A3583C | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:971` |
| 0x00A35AF4 | 0x00A35BE0 | 17/17 | in | code | HINT_CAMERA | `crates/zakuro-core/src/aim_mouse.rs:974` |
| 0x00A35BBC | 0x00A35CA8 | 17/17 | in | code | HINT_CAMERA | `crates/zakuro-core/src/aim_mouse.rs:974` |
| 0x00A35C38 | 0x00A35D24 | 17/17 | in | test | TEXT_LOOP | `crates/zakuro-core/src/aim_mouse.rs:4901` |
| 0x00A36000 | 0x00A360EC | 17/17 | in | test |  | `crates/zakuro-core/src/aim_mouse.rs:4930` |
| 0x00A36AF8 | 0x00A36BE4 | 17/17 | in | test | WORDS | `crates/zakuro-core/src/aim_mouse.rs:4908` (+2) |
| 0x00A36E64 | 0x00A36F50 | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` |
| 0x00A36E68 | 0x00A36F54 | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` |
| 0x00A36EC8 | 0x00A36FB4 | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` |
| 0x00A36ECC | 0x00A36FB8 | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` |
| 0x00A36EE4 | 0x00A36FD0 | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` |
| 0x00A36EE8 | 0x00A36FD4 | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` |
| 0x00A36F00 | 0x00A36FEC | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` |
| 0x00A36F04 | 0x00A36FF0 | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` |
| 0x00A36F1C | 0x00A37008 | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` |
| 0x00A36F20 | 0x00A3700C | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` |
| 0x00A36F74 | 0x00A37060 | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` (+8) |
| 0x00A36F78 | 0x00A37064 | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` (+4) |
| 0x00A36FA4 | 0x00A37090 | 17/17 | in | code | FONT_CALL | `crates/zakuro-core/src/aim_mouse/menu_top.rs:17` (+10) |
| 0x00A36FA8 | 0x00A37094 | 17/17 | in | code | FONT_DONE | `crates/zakuro-core/src/aim_mouse/menu_top.rs:18` (+6) |
| 0x00A36FB8 | 0x00A370A4 | 17/17 | in | test | WORDS | `crates/zakuro-core/src/aim_mouse.rs:4908` |
| 0x00A38324 | 0x00A38410 | 17/17 | in | code | MENU_HIT | `crates/zakuro-core/src/aim_mouse.rs:210` (+1) |
| 0x00A38510 | 0x00A385FC | 17/17 | in | test |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:4737` (+4) |
| 0x00A38514 | 0x00A38600 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:79` (+2) |
| 0x00A38728 | 0x00A38814 | 17/17 | in | test |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:4738` (+4) |
| 0x00A3872C | 0x00A38818 | 17/17 | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:79` (+3) |
| 0x00A390EC | 0x00A391D8 | 16/17, misses explained | in | test |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:4738` (+4) |
| 0x00A390F0 | 0x00A391DC | 16/17, misses explained | in | code |  | `crates/zakuro-core/src/aim_mouse.rs:79` (+1) |
| 0x00A391E4 | 0x00A392D0 | 17/17 | in | code | MENU_NO_TOUCH | `crates/zakuro-core/src/aim_mouse.rs:210` (+1) |
| 0x00A4245C | 0x00A42548 | 17/17 | in | code | INPUT_FRAME | `crates/zakuro-core/src/aim_mouse.rs:1525` (+2) |
| 0x00B12218 | 0x00B12300 | 17/17 | in | doc |  | `crates/zakuro-core/src/aim_mouse.rs:1092` |
| 0x00B40F28 | 0x00B40F7C | 17/17 | in | code |  | `kiu/overrides/scalar.c:18` (+1) |
| 0x00B40F98 | 0x00B40FEC | 17/17 | in | code |  | `kiu/overrides/scalar.c:29` |
| 0x00B49860 | 0x00B498B4 | 17/17 | in | code |  | `kiu/overrides/scalar.c:36` (+1) |
| 0x00B49890 | 0x00B498E4 | 17/17 | in | code |  | `kiu/overrides/scalar.c:39` |
| 0x00B52608 | 0x00B5265C | 17/17 | in | code | ROW_MAP | `crates/zakuro-core/src/aim_mouse/pause_settings.rs:24` |
| 0x00B8C030 | 0x00B8BF7C | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1021` |
| 0x00BA67A4 | 0x00BA66F0 | 17/17 | by-shift | doc |  | `crates/zakuro-core/src/aim_mouse.rs:4059` |

The text rows below 17, and why each miss is no difference:

- 0x0012BC68 (16/17): -1 pointer into text 00153AA4 -> 00153A80 (17/17).
- 0x00275CA0 (16/17): -1 pointer into text 00141974 -> 00141950 (17/17).
- 0x0029B26C (16/17): -2 pointer into text 002E4C1C -> 002E4B20 (17/17).
- 0x002B435C (16/17): -2 pointer into text 002FB9A8 -> 002FB8AC (17/17).
- 0x003506C4 (11/17): +3 jump-table entry 003506FC -> 003505F4, inside an anchored segment; +4 jump-table entry 00350704 -> 003505FC, inside an anchored segment; +5 jump-table entry 0035070C -> 00350604, inside an anchored segment; +6 pointer into text 00350714 -> 0035060C (17/17); +7 jump-table entry 003506F4 -> 003505EC, inside an anchored segment; +8 pointer into text 0035071C -> 00350614 (17/17).
- 0x005138EC (16/17): -1 equal words (AAAAAAAB) that decode as a branch.
- 0x00722D14 (16/17): -4 call to a this-adjusting thunk laid out apart (005C79F0 / 005BFA8C); both go on to 005C79F8 / 005C78AC, whose words match for 547.
- 0x00724AE0 (16/17): -2 equal words (3A83126F) that decode as a branch.
- 0x007255AC (16/17): -8 equal words (3A088889) that decode as a branch.
- 0x009164A8 (16/17): -1 pointer into text 00916EB0 -> 00916D28 (17/17).
- 0x0092F408 (11/17): function entry (push E92D0070): the 6 misses are in the function before it, which differs; from the entry on the words match for 458.
- 0x009F2328 (9/17): function entry, the Change View prompt's draw, which the Japanese build compiles apart (push E92D4070 against E92D41F0, and 6 of its first 8 words differ); the 8 words before it, its literal pool, match. It is the target of the same tail call in both, the `b` at 0x009F2FAC (17/17), 0x009F2D14 here, which gives 0x009F2108. The hook only returns at its entry.
- 0x009F60F8 (13/17): +3 to +6 pc-relative loads (`ldr`, three `vldr`) of the same literals (3E2AAAAB, 40C00000, 437F0000, 43C80000) from a pool one word further on, the Japanese function being longer (0x924 bytes to its next push, against 0x884).
- 0x00A01FC8 (11/17): +3 jump-table entry 00A01FF0 -> 00A01D8C, inside an anchored segment; +4 jump-table entry 00A01FF0 -> 00A01D8C, inside an anchored segment; +5 jump-table entry 00A01FF0 -> 00A01D8C, inside an anchored segment; +6 pointer into text 00A020BC -> 00A01E58 (17/17); +7 pointer into text 00A020BC -> 00A01E58 (17/17); +8 pointer into text 00A020D4 -> 00A01E70 (17/17).
- 0x00A05798 (16/17): -3 equal words (AAAAAAAB) that decode as a branch.
- 0x00A05C70 (16/17): +6 equal words (3B808081) that decode as a branch.
- 0x00A0CC04 (16/17): +8 pointer into text 00A0CC98 -> 00A0CA04 (17/17).
- 0x00A100B0 (16/17): -1 tail call 0092F408 -> 0092F26C, its place in this map; +7 a `vldr` of the same 1.0 (3F800000), from 00A10478 -> 00A101D4, its place in this map.
- 0x00A150F4 (9/17): function entry (push E92D4070): the 8 misses are in the function before it, its literal pool and return, which differ; from the entry on the words match for 354.
- 0x00A17F70 (16/17): -6 equal words (3B800000) that decode as a branch.
- 0x00A390EC (16/17): -1 equal words (3B23D70A) that decode as a branch.
- 0x00A390F0 (16/17): -2 equal words (3B23D70A) that decode as a branch.

## Rodata

| USA | JPN | Score | JPN - USA | Use | Name | First reference |
| 0x00CA046C | 0x00CA046C | 17/17, literal 1/1 | +0x0 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:1024` |
| --- | --- | --- | --- | --- | --- | --- |
| 0x00CA2730 | 0x00CA2730 | 17/17, literal 1/1 | +0x0 | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1767` (+1) |
| 0x00CA2AA0 | 0x00CA2AA0 | 17/17, literal 1/1 | +0x0 | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1766` (+1) |
| 0x00CA2E10 | 0x00CA2E10 | 17/17, literal 1/1 | +0x0 | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1768` (+1) |
| 0x00CA3180 | 0x00CA3180 | 17/17, literal 1/1 | +0x0 | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1765` (+1) |
| 0x00CEAE98 | 0x00CEAD78 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:970` |
| 0x00CEC2B8 | 0x00CEC198 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse.rs:591` (+2) |
| 0x00CEC2E0 | 0x00CEC1C0 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse.rs:564` (+4) |
| 0x00CEC3F4 | 0x00CEC2D4 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:967` |
| 0x00CEC41C | 0x00CEC2FC | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:977` |
| 0x00CEDA50 | 0x00CED930 | 17/17, literal 2/2 | -0x120 | code | AIM_VTABLES | `crates/zakuro-core/src/aim_mouse.rs:1139` |
| 0x00CEE148 | 0x00CEE028 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse.rs:655` (+4) |
| 0x00CEE170 | 0x00CEE050 | 17/17, literal 3/3 | -0x120 | code | CAULDRON_CURSOR | `crates/zakuro-core/src/aim_mouse.rs:192` (+1) |
| 0x00CEE198 | 0x00CEE078 | 17/17, literal 2/2 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:999` |
| 0x00CEE1C0 | 0x00CEE0A0 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse.rs:596` (+4) |
| 0x00CEE1E8 | 0x00CEE0C8 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse.rs:563` (+5) |
| 0x00CEEBFC | 0x00CEEADC | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse.rs:562` (+4) |
| 0x00CEEDD8 | 0x00CEECB8 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:990` |
| 0x00CEF1A0 | 0x00CEF080 | 17/17, literal 2/2 | -0x120 | doc |  | `crates/zakuro-core/src/aim_mouse.rs:946` |
| 0x00CEFCA8 | 0x00CEFB88 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse.rs:641` (+4) |
| 0x00CF0154 | 0x00CF0034 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:988` |
| 0x00CF1B40 | 0x00CF1A20 | 17/17, literal 1/1 | -0x120 | code | AIM_VTABLES | `crates/zakuro-core/src/aim_mouse.rs:1139` |
| 0x00CF1B94 | 0x00CF1A74 | 17/17, literal 1/1 | -0x120 | code | AIM_VTABLES | `crates/zakuro-core/src/aim_mouse.rs:1139` |
| 0x00CF2368 | 0x00CF2248 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:971` |
| 0x00CF2390 | 0x00CF2270 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:975` |
| 0x00CF243C | 0x00CF231C | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:968` |
| 0x00CF6D6C | 0x00CF6C4C | 17/17, literal 1/1 | -0x120 | code | BOTTOM_SCENE | `crates/zakuro-core/src/aim_mouse.rs:989` |
| 0x00CF7414 | 0x00CF72F4 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:995` |
| 0x00CF8248 | 0x00CF8128 | 17/17, literal 2/2 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:991` |
| 0x00CF8270 | 0x00CF8150 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:978` |
| 0x00CF84DC | 0x00CF83BC | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:972` |
| 0x00CF8AC0 | 0x00CF89A0 | 17/17, literal 1/1 | -0x120 | code | OFFERING | `crates/zakuro-core/src/aim_mouse.rs:681` (+1) |
| 0x00CF8E8C | 0x00CF8D6C | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:976` |
| 0x00CF9388 | 0x00CF9268 | 17/17, literal 2/2 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:994` |
| 0x00CF93B0 | 0x00CF9290 | 17/17, literal 3/3 | -0x120 | code | RECORDS | `crates/zakuro-core/src/aim_mouse.rs:683` (+1) |
| 0x00CF93D8 | 0x00CF92B8 | 17/17, literal 2/2 | -0x120 | code | IDOLS | `crates/zakuro-core/src/aim_mouse.rs:673` (+1) |
| 0x00CF9400 | 0x00CF92E0 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:989` (+1) |
| 0x00CF9AEC | 0x00CF99CC | 17/17, literal 2/2 | -0x120 | doc |  | `crates/zakuro-core/src/aim_mouse.rs:185` |
| 0x00CF9B60 | 0x00CF9A40 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:973` |
| 0x00CFA034 | 0x00CF9F14 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:974` |
| 0x00CFB010 | 0x00CFAEF0 | 17/17, literal 2/2 | -0x120 | code | MUSIC_GALLERY | `crates/zakuro-core/src/aim_mouse.rs:677` (+2) |
| 0x00CFBD9C | 0x00CFBC7C | 17/17, literal 2/2 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:969` |
| 0x00CFC314 | 0x00CFC1F4 | 17/17, literal 3/3 | -0x120 | code | MENU_BODY | `crates/zakuro-core/src/aim_mouse/menu_top.rs:3198` |
| 0x00CFC340 | 0x00CFC220 | 17/17, no literal | -0x120 | code | MENU_TOUCH | `crates/zakuro-core/src/aim_mouse.rs:209` (+1) |
| 0x00CFC3D0 | 0x00CFC2B0 | 17/17, literal 3/3 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:979` |
| 0x00CFC5C0 | 0x00CFC4A0 | 17/17, literal 2/2 | -0x120 | code | MENU_HOLDER | `crates/zakuro-core/src/aim_mouse/menu_top.rs:3197` |
| 0x00CFCA28 | 0x00CFC908 | 17/17, literal 2/2 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/screen_transform.rs:980` |
| 0x00D0C8E0 | 0x00D0C7C0 | 17/17, literal 1/2 | -0x120 | code | FADE | `crates/zakuro-core/src/aim_mouse/script_fades.rs:29` |
| 0x00D0C9D0 | 0x00D0C8B0 | 17/17, no literal | -0x120 | code | WAIT_FRAME | `crates/zakuro-core/src/aim_mouse/script_fades.rs:28` |
| 0x00D14A8C | 0x00D1496C | 17/17, literal 2/2 | -0x120 | code | PARTICLE_MODEL | `crates/zakuro-core/src/aim_mouse.rs:1080` |
| 0x00D14AF4 | 0x00D149D4 | 17/17, literal 2/2 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:771` (+3) |
| 0x00D1510C | 0x00D14FEC | 17/17, literal 2/2 | -0x120 | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:776` (+4) |
| 0x00D163A8 | 0x00D16288 | 17/17, literal 4/4 | -0x120 | code | POLICY_VTABLE | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:43` |
| 0x00D20080 | 0x00D1FF60 | 17/17, literal 1/1 | -0x120 | code | PERSPECTIVE_LENS | `crates/zakuro-core/src/aim_mouse.rs:1155` |

## Data and bss

| USA | JPN | Evidence | Segment | Use | Name | First reference |
| --- | --- | --- | --- | --- | --- | --- |
| 0x00D486E8 | 0x00D486E8 | literal 1/1 | data | code | BLOCK_SIZES | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:38` |
| 0x00D63620 | 0x00D635B8 | literal 42/42 | data | code | FADES | `crates/zakuro-core/src/aim_mouse/script_fades.rs:44` |
| 0x00D636B4 | 0x00D6364C | literal 636/636 | data | code | CONTROLS_MEMORY | `crates/zakuro-core/src/aim_mouse.rs:805` (+1) |
| 0x00D636C4 | 0x00D6365C | literal 460/460 | data | code | SAVE | `crates/zakuro-core/src/aim_mouse.rs:1506` (+2) |
| 0x00D63824 | 0x00D637BC | literal 68/68 | data | code | VSYNC_MANAGER | `crates/zakuro-core/src/aim_mouse.rs:1090` (+1) |
| 0x00D66E20 | 0x00D66DB8 | literal 3/3 | bss | code | WAIT_WORK | `crates/zakuro-core/src/aim_mouse/script_fades.rs:32` |
| 0x00D70E54 | 0x00D70DEC | literal 2/2 | bss | code | SUBTITLES_KIND | `crates/zakuro-core/src/aim_mouse.rs:925` (+1) |
| 0x00D70ED8 | 0x00D70E70 | literal 2/2 | bss | code |  | `crates/zakuro-core/src/aim_mouse/menu_top.rs:1837` |
| 0x00D71458 | 0x00D713F0 | literal 1/1 | bss | code | IDOL_KIND | `crates/zakuro-core/src/aim_mouse.rs:355` (+1) |
| 0x00D71744 | 0x00D716DC | literal 2/2 | bss | code | PART_KEY | `crates/zakuro-core/src/aim_mouse.rs:219` |
| 0x00D7681B | 0x00D767B3 | 0x00D7681C -0x1, which is literal-paired (2/2) | bss | test |  | `crates/zakuro-core/src/aim_mouse.rs:5752` |
| 0x00D7681C | 0x00D767B4 | literal 2/2 | bss | code |  | `crates/zakuro-core/src/aim_mouse.rs:597` (+2) |
| 0x00D7681D | 0x00D767B5 | 0x00D7681C +0x1, which is literal-paired (2/2) | bss | test |  | `crates/zakuro-core/src/aim_mouse.rs:5751` |
| 0x00DBC4F8 | 0x00DBC490 | literal 41/41 | bss | code | GX_STATE | `crates/zakuro-core/src/aim_mouse/command_lists.rs:22` |
| 0x00E6F98C | 0x00E6F98C | 0x00E6F928 +0x64, which is literal-paired (1/1) | bss | code | MENU_SLOT | `crates/zakuro-core/src/aim_mouse/menu_top.rs:3196` |
| 0x00EFD508 | 0x00EFD508 | literal 1/1, at 0x00225BF4, the USA literal's (0x00225C28) place by shift (15/17) | bss | code | RESOURCES | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:41` |
| 0x00F2E918 | 0x00F2E918 | literal 1/1 | bss | test |  | `crates/zakuro-core/src/aim_mouse/variable_step.rs:280` (+1) |

## Not addresses

| Value | What it is | First reference |
| 0x00600000 | a made-up return address in a test | `crates/zakuro-core/src/aim_mouse.rs:5517` |
| 0x00D6365C | the Japanese build's SAVE (USA 0x00D636C4), which a test writes | `crates/zakuro-core/src/aim_mouse.rs:6064` |
| 0x00D767B4 | the Japanese build's address of the bss static at USA 0x00D7681C, in a test | `crates/zakuro-core/src/aim_mouse.rs:6051` |
| --- | --- | --- |
| 0x00100000 | PANEL_OFF: a flag bit of the power panel (and the text base, in a comment) | `crates/zakuro-core/src/aim_mouse.rs:1489` (+4) |
| 0x00123456 | a made-up return address in a test | `crates/zakuro-core/src/aim_mouse.rs:5148` (+1) |
| 0x00180000 | LARGEST: the largest allocation the menu quota rule borrows for, a size | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:61` |
| 0x001AF000 | GAME_BACKING: the size of the game's menuResource backing | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:46` |
| 0x0029B000 | a test maps this page for 0x0029BCAC; it is that address's page | `crates/zakuro-core/src/aim_mouse.rs:5140` |
| 0x002A0EEA | the name hash of MenOptionSoundBt0004 | `crates/zakuro-core/src/aim_mouse/menu_top.rs:619` |
| 0x002C0000 | BACKING: the size of the port's menuResource backing | `crates/zakuro-core/src/aim_mouse/menu_memory.rs:49` |
| 0x00400000 | scalar.c: the quiet bit of a NaN | `kiu/overrides/scalar.c:53` |
| 0x00464000 | a test maps this page for 0x00464210; it is that address's page | `crates/zakuro-core/src/aim_mouse/script_fades.rs:159` |
| 0x0048A000 | a test maps this page for 0x0048A7E4; it is that address's page | `crates/zakuro-core/src/aim_mouse/variable_step.rs:242` |
| 0x0057A000 | a test maps this page for 0x0057A98C; it is that address's page | `crates/zakuro-core/src/aim_mouse/variable_step.rs:242` |
| 0x007E7FEE | POWER_COMMAND_KEPT: a mask over the power panel's command word | `crates/zakuro-core/src/aim_mouse.rs:1486` |
| 0x00800000 | a flag bit ("bit 0x800000 of its first word"), in a comment | `crates/zakuro-core/src/aim_mouse.rs:1474` (+1) |
| 0x00828000 | a test maps this page for 0x00828E30; it is that address's page | `crates/zakuro-core/src/aim_mouse/script_fades.rs:160` (+1) |
| 0x00910000 | a test maps this page for 0x0091041C; it is that address's page | `crates/zakuro-core/src/aim_mouse/variable_step.rs:242` |
| 0x00D63000 | a test maps this page for 0x00D636C4; it is that address's page | `crates/zakuro-core/src/aim_mouse.rs:5084` (+3) |
| 0x00E00000 | AIM_WITH_BITS: a mask over the save's aim setting | `crates/zakuro-core/src/aim_mouse.rs:1514` |
| 0x00F2E000 | a test maps this page for 0x00F2E918; it is that address's page | `crates/zakuro-core/src/aim_mouse/variable_step.rs:284` |

## Unresolved

- 0x00AEAD80 (text, doc, , `crates/zakuro-core/src/aim_mouse/script_fades.rs:27`): best JPN 0x00AEAE68, score 13, in, literals None, misses [[-4, 14027780, 14027676], [-3, 14027784, 14027680], [-2, 14034540, 14034436], [-1, 14034544, 14034440]]

## Cross-check

The older `regions` branch (c833e55, "Document Kid Icarus hook and Screen addresses across Editions") found EU and JP addresses its own way: a unique 64-byte window around each address, with branch displacements masked, and for the Scripted Menu vtables, the literal that loads each one. Against these maps ([eur-hooks.md](eur-hooks.md) for EU):

| Name | USA | EU there | EU here | JP there | JP here |
| --- | --- | --- | --- | --- | --- |
| AIM_OWNERSHIP | 0x006D2E18 | 0x006D2F64 | 0x006D2F64 | 0x006D2D18 | 0x006D2D18 |
| BEFORE_CAMERA_TURN | 0x006D2ED4 | 0x006D3020 | 0x006D3020 | 0x006D2DD4 | 0x006D2DD4 |
| PITCH_LIMITS | 0x0074651C | 0x007466B4 | 0x007466B4 | 0x00746388 | 0x00746388 |
| CAMERA_DISTANCE | 0x007EF464 | 0x007EF5FC | 0x007EF5FC | 0x007EF2DC | 0x007EF2DC |
| AFTER_AIM_DELTA | 0x006D26C4 | 0x006D2810 | 0x006D2810 | 0x006D25C4 | 0x006D25C4 |
| CAMERA_ZOOM_RATIO | 0x007724B4 | 0x0077264C | 0x0077264C | 0x0077232C | 0x0077232C |
| APPLY_CONTROLS | 0x002EEF10 | 0x002EEFA8 | 0x002EEFA8 | 0x002EEE14 | 0x002EEE14 |
| INPUT_FRAME | 0x00A4245C | 0x00A426E0 | 0x00A426E0 | 0x00A42548 | 0x00A42548 |
| RIGHT_EYE_LAYER | 0x00727E88 | 0x00728020 | 0x00728020 | 0x00727CF4 | 0x00727CF4 |
| LEFT_EYE_AGAIN | 0x00727ED0 | 0x00728068 | 0x00728068 | 0x00727D3C | 0x00727D3C |
| FileSelect | 0x002A3EC4 | 0x002A3F44 | 0x002A3F44 | 0x002A3E04 | 0x002A3E04 |
| ChapterSelect | 0x002A3FCC | 0x002A404C | 0x002A404C | 0x002A3F0C | 0x002A3F0C |
| MainMenu | 0x002A3F9C | 0x002A401C | 0x002A401C | 0x002A3EDC | 0x002A3EDC |
| Options | 0x00224BA0 | 0x00224B80 | 0x00224B80 | 0x00224B6C | 0x00224B6C |
| Other | 0x001ECB4C | 0x001ECB2C | 0x001ECB2C | 0x001ECB18 | 0x001ECB18 |
| Controls | 0x00224C18 | 0x00224BF8 | 0x00224BF8 | 0x00224BE4 | 0x00224BE4 |
| ReticleCamera | 0x001B4C74 | 0x001B4C54 | 0x001B4C54 | 0x001B4C60 | 0x001B4C60 |
| Subtitles | 0x001ECBBC | 0x001ECB9C | 0x001ECB9C | 0x001ECB88 | 0x001ECB88 |
| Volume | 0x00224BD4 | 0x00224BB4 | 0x00224BB4 | 0x00224BA0 | 0x00224BA0 |
| SpotPassDialog | 0x002A4070 | 0x002A40F0 | 0x002A40F0 | 0x002A3FB0 | 0x002A3FB0 |
| SoloHub | 0x002ECCF4 | 0x002ECD8C | 0x002ECD8C | 0x002ECBF8 | 0x002ECBF8 |
| ArmsAltar | 0x002A1FD8 | 0x002A2058 | 0x002A2058 | 0x002A1F18 | 0x002A1F18 |
| ArmoryGear | 0x002B6DB8 | 0x002B6E38 | 0x002B6E38 | 0x002B6CD8 | 0x002B6CD8 |
| ArmoryRedeemHearts | 0x00238CBC | 0x00238CC0 | 0x00238CC0 | 0x00238C0C | 0x00238C0C |
| ArmoryConvertToHearts | 0x001C9734 | 0x001C9714 | 0x001C9714 | 0x001C9720 | 0x001C9720 |
| ArmoryFuseWeapons | 0x00230B5C | 0x00230B3C | 0x00230B3C | 0x00230B28 | 0x00230B28 |
| ArmoryPowers | 0x002BB14C | 0x002BB1E4 | 0x002BB1E4 | 0x002BB050 | 0x002BB050 |
| ArmoryWeapons | 0x0019CDC8 | 0x0019CDE0 | 0x0019CDE0 | 0x0019CDB8 | 0x0019CDB8 |
| ArmoryCategories | 0x0019BDC4 | 0x0019BDDC | 0x0019BDDC | 0x0019BDB4 | 0x0019BDB4 |
| PracticeRange | 0x0023A9FC | 0x0023AA00 | 0x0023AA00 | 0x0023A94C | 0x0023A94C |
| IdolTossSolo | 0x001B4D58 | 0x001B4D38 | 0x001B4D38 | 0x001B4D44 | 0x001B4D44 |
| TreasureHunt | 0x0018AF44 | 0x0018AF5C | 0x0018AF5C | 0x0018AF54 | 0x0018AF54 |
| Vault | 0x00224B80 | 0x00224B60 | 0x00224B60 | 0x00224B4C | 0x00224B4C |
| IdolTossVault | 0x001B4D4C | 0x001B4D2C | 0x001B4D2C | 0x001B4D38 | 0x001B4D38 |
| Idols | 0x001B4D70 | 0x001B4D50 | 0x001B4D50 | 0x001B4D5C | 0x001B4D5C |
| PowerPortrait | 0x0018AEB8 | 0x0018AED0 | 0x0018AED0 | 0x0018AEC8 | 0x0018AEC8 |
| ChapterResults | 0x00260868 | 0x002608A4 | 0x002608A4 | 0x002607B8 | 0x002607B8 |
| MusicGallery | 0x001B4D28 | 0x001B4D08 | 0x001B4D08 | 0x001B4D14 | 0x001B4D14 |
| Offering | 0x001B4DC4 | 0x001B4DA4 | 0x001B4DA4 | 0x001B4DB0 | 0x001B4DB0 |
| Records | 0x001B4CB4 | 0x001B4C94 | 0x001B4C94 | 0x001B4CA0 | 0x001B4CA0 |
| ImFinished | 0x00167410 | 0x00167428 | 0x00167428 | 0x00167420 | 0x00167420 |
| Profile | 0x001ECBF4 | 0x001ECBD4 | 0x001ECBD4 | 0x001ECBC0 | 0x001ECBC0 |
| ProfileYesNo | 0x0016756C | 0x00167584 | 0x00167584 | 0x0016757C | 0x0016757C |
| FileSelect | 0x00CEC3F4 | 0x00CEC494 | 0x00CEC494 | 0x00CEC2D4 | 0x00CEC2D4 |
| ChapterSelect | 0x00CF243C | 0x00CF24DC | 0x00CF24DC | 0x00CF231C | 0x00CF231C |
| MainMenu | 0x00CFBD9C | 0x00CFBE3C | 0x00CFBE3C | 0x00CFBC7C | 0x00CFBC7C |
| Options | 0x00CEAE98 | 0x00CEAF38 | 0x00CEAF38 | 0x00CEAD78 | 0x00CEAD78 |
| Other | 0x00CF2368 | 0x00CF2408 | 0x00CF2408 | 0x00CF2248 | 0x00CF2248 |
| Controls | 0x00CF84DC | 0x00CF857C | 0x00CF857C | 0x00CF83BC | 0x00CF83BC |
| ReticleCamera | 0x00CF9B60 | 0x00CF9C00 | 0x00CF9C00 | 0x00CF9A40 | 0x00CF9A40 |
| Subtitles | 0x00CFA034 | 0x00CFA0D4 | 0x00CFA0D4 | 0x00CF9F14 | 0x00CF9F14 |
| Volume | 0x00CF2390 | 0x00CF2430 | 0x00CF2430 | 0x00CF2270 | 0x00CF2270 |
| Profile | 0x00CF8E8C | 0x00CF8F2C | 0x00CF8F2C | 0x00CF8D6C | 0x00CF8D6C |
| ProfileYesNo | 0x00CEC41C | 0x00CEC4BC | 0x00CEC4BC | 0x00CEC2FC | 0x00CEC2FC |
| SpotPassDialog | 0x00CF8270 | 0x00CF8310 | 0x00CF8310 | 0x00CF8150 | 0x00CF8150 |
| SoloHub | 0x00CFC3D0 | 0x00CFC470 | 0x00CFC470 | 0x00CFC2B0 | 0x00CFC2B0 |
| ArmsAltar | 0x00CFCA28 | 0x00CFCAC8 | 0x00CFCAC8 | 0x00CFC908 | 0x00CFC908 |
| ArmoryGear | 0x00CEC2B8 | 0x00CEC358 | 0x00CEC358 | 0x00CEC198 | 0x00CEC198 |
| ArmoryRedeemHearts | 0x00CEFCA8 | 0x00CEFD48 | 0x00CEFD48 | 0x00CEFB88 | 0x00CEFB88 |
| ArmoryConvertToHearts | 0x00CEEBFC | 0x00CEEC9C | 0x00CEEC9C | 0x00CEEADC | 0x00CEEADC |
| ArmoryFuseWeapons | 0x00CEE148 | 0x00CEE1E8 | 0x00CEE1E8 | 0x00CEE028 | 0x00CEE028 |
| ArmoryPowers | 0x00CEC2E0 | 0x00CEC380 | 0x00CEC380 | 0x00CEC1C0 | 0x00CEC1C0 |
| ArmoryWeapons | 0x00CEE1E8 | 0x00CEE288 | 0x00CEE288 | 0x00CEE0C8 | 0x00CEE0C8 |
| ArmoryCategories | 0x00CEE1C0 | 0x00CEE260 | 0x00CEE260 | 0x00CEE0A0 | 0x00CEE0A0 |
| PracticeRange | 0x00CF0154 | 0x00CF01F4 | 0x00CF01F4 | 0x00CF0034 | 0x00CF0034 |
| IdolTossSolo | 0x00CF9400 | 0x00CF94A0 | 0x00CF94A0 | 0x00CF92E0 | 0x00CF92E0 |
| TreasureHunt | 0x00CEEDD8 | 0x00CEEE78 | 0x00CEEE78 | 0x00CEECB8 | 0x00CEECB8 |
| Vault | 0x00CF8248 | 0x00CF82E8 | 0x00CF82E8 | 0x00CF8128 | 0x00CF8128 |
| IdolTossVault | 0x00CF9400 | 0x00CF94A0 | 0x00CF94A0 | 0x00CF92E0 | 0x00CF92E0 |
| Idols | 0x00CF93D8 | 0x00CF9478 | 0x00CF9478 | 0x00CF92B8 | 0x00CF92B8 |
| PowerPortrait | 0x00CF9388 | 0x00CF9428 | 0x00CF9428 | 0x00CF9268 | 0x00CF9268 |
| ChapterResults | 0x00CF7414 | 0x00CF74B4 | 0x00CF74B4 | 0x00CF72F4 | 0x00CF72F4 |
| MusicGallery | 0x00CFB010 | 0x00CFB0B0 | 0x00CFB0B0 | 0x00CFAEF0 | 0x00CFAEF0 |
| Offering | 0x00CF8AC0 | 0x00CF8B60 | 0x00CF8B60 | 0x00CF89A0 | 0x00CF89A0 |
| Records | 0x00CF93B0 | 0x00CF9450 | 0x00CF9450 | 0x00CF9290 | 0x00CF9290 |
| ImFinished | 0x00CEE198 | 0x00CEE238 | 0x00CEE238 | 0x00CEE078 | 0x00CEE078 |

## Struct fields

The hooks read and write the game's objects at fixed offsets (`+0x1A8`, `+0x294` and the like). Those are checked by the code that uses them: for each of the 403 text rows, the loads and stores with an immediate offset (`ldr`/`str`, `ldrh`/`ldrsb`/`ldrsh`, `vldr`/`vstr`, not pc- or sp-relative, literal pools left out) of the function the address is in are counted in both builds, function by function from one `push {…, lr}` to the next. For 394 rows the function uses the same offsets as often in both builds. The other 9 are told apart:

- 0x007226C4, 0x00722758, 0x007229E4 (the dialog's input): the counts differ only by a jump table's entries, which decode as `ldrsh`. Every access to the dialog's 0x28C and 0x294 and to the stack's +9 and +0xA is at the same place in both.
- 0x0092EDA8, 0x0092F408 (the sprite flush): its entry pushes no `lr`, so the count runs into the function before it, which differs. From the entry on the words match (Text, 0x0092F408).
- 0x00A04710, 0x00A04B34, 0x00A04D14, 0x00A04F00 (`PAUSE_ROW`): the Japanese function stores `+0x54` once more, among the stores to `+0x24`, `+0x3C` and `+0x54` it shares with the USA one. The hook only compares these return addresses.

Over every text segment the table maps (2,449,460 words), 132 immediate loads and stores, 71 `vldr`/`vstr` and 1 `ldrh` differ, none moving a field a hook uses: the instructions around them are scheduled apart, with the same offsets on other registers. Run headless in kiutrace from Chapter 1's first battle and the Main Menu, the hooks' reads land: the reticle follows the mouse (x 200 to 400, as in the USA and European games), the HUD scales, the Main Menu's buttons go on top, and the 60 FPS patch writes its step (0x00828CA8, the USA 0x00828E30) as 1.0.

## VRAM

The Japanese game draws into the same VRAM as the USA and European ones, so the hooks' `RIGHT_EYE` (0x18000000) and `CAULDRON_TOP_COLOUR` (0x18080000) hold for it: on the Main Menu and in Chapter 1's first battle it draws to 0x18000000 and 0x18080000 (and 0x183xxxxx for its off-screen passes), at the same sizes, and fills the same ranges, as the European game does there. No hook names a heap address outside its tests.

## Not covered

- Name hashes (`MenOption…`, the Screens' part hashes) are not addresses; they name parts of the layouts, not their text. The Main Menu's went on top as in the other builds; the other Screens' were not checked one by one.
- `crates/zakuro-core/src/dynamic_textures.rs`, `mods.rs` and the frontend go by the program id, not addresses.
