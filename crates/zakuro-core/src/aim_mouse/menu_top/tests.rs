    use super::*;

    #[test]
    fn four_three_seats_the_background_and_an_edge_control_on_the_same_canvas() {
        let screen = (0..ScreenTransform::scripted_len())
            .find(|&index| ScreenTransform::scripted(index).id == Screen::ArmoryWeapons).unwrap();
        let (_, mut parts) = layout(screen, 400.0);
        let backdrop = parts.iter().position(|part| part.model == Some("Paper background")).unwrap();
        let corner = parts.iter().position(armory_back).unwrap();
        let corner_rule = LayerRule::seated(Role::Control, [8.0, 212.0, 40.0, 20.0], 400.0);
        let size = zakuro_gpu::TopSize::FOUR_THREE;
        let edits = ScreenEdits::from_flat(screen, &[(screen, corner, corner_rule)], &[], &[]);
        seat_parts(screen, size, &mut parts, Some(&edits));
        assert_eq!(parts[backdrop].place.to, size.bounds());
        let placement = parts[corner].place;
        assert_eq!(placement.to, [8.0, 242.0, 40.0, 20.0]);
        let source = [placement.from[0] + placement.from[2] * 0.5, placement.from[1] + placement.from[3] * 0.5];
        let [x, y] = placement.map_point(source);
        assert!(placement.unmap_point([x, size.layout_y(size.guest_y(y))]).iter().zip(source)
            .all(|(actual, expected)| (*actual - expected).abs() < 0.001));
    }

    #[test]
    fn main_menu_highlights_share_the_saved_artwork_layers() {
        let screen = scripted_screen_named("Main Menu").unwrap();
        let layers = top_layers(screen);
        let keys = scripted_layer_keys(screen);
        assert_eq!(&keys[13..16], ["MenTopUp0010:NN_U0008", "MenTopUp0000:NN_U0007", "MenTopUp0000:NN_U0009"]);
        // and the ornaments' own pictures after them, each a piece of theirs
        let ornaments = keys[..13].last().unwrap();
        let mut split = scripted_split_layers(screen);
        let mut pieces: Vec<_> = keys[16..].iter().map(|key| (key.clone(), ornaments.clone())).collect();
        split.sort();
        pieces.sort();
        assert_eq!(pieces, split);
        for (model, title, silhouette) in [
            ("MenTopUp0000", "NN_U0007", "NN_U0009"),
            ("MenTopUp0001", "NN_U0007", "NN_U0300"),
            ("MenTopUp0002", "NN_U0007", "NN_U1005"),
            ("MenTopUp0003", "NN_U0000", "NN_U0107"),
            ("MenTopUp0004", "NN_U0007", "NN_U0009"),
        ] {
            assert_eq!(top_layer(layers, model, title), Some("Page title"));
            assert_eq!(top_layer(layers, model, silhouette), Some("Silhouette"));
            // the ornaments, or one of the pieces they were split into
            assert_eq!(split_from(screen, top_layer(layers, model, "NN_U0000_1")), Some("Ornaments"));
        }
        assert_eq!(top_layer(layers, "MenTopUp0006", "NN_U0006"), Some("Page title"));
        assert_eq!(top_layer(layers, "MenTopUp0010", "NN_U0008"), Some("Title flourish"));
    }

    #[test]
    fn part_hashes_are_the_games() {
        for (name, hash) in [("guide", 0x8D79_D12E), ("book_02", 0xA70D_5C64), ("return", 0x928B_EAA4), ("lead", 0x4998_C4E7)] {
            assert_eq!(name_hash(name), hash, "{name}");
        }
        assert_eq!(button_hash("MenOptionOtherBt0003"), Some(name_hash("secret")));
        assert_eq!(button_hash("MenOptionControlBt0010"), Some(name_hash("kiurow01")));
        assert_eq!((name_hash("hud"), name_hash("system")), (0xFB57_CC45, 0xB45B_642F));
        for (name, hash) in [("auto", 0x4A0F_894B), ("test", 0x49B8_FADA)] {
            assert_eq!(name_hash(name), hash, "{name}");
        }
    }

    /// More Controls' Rows with `generated` of the shared ones after them
    fn more_rows(generated: usize) -> Vec<&'static str> {
        MORE_CONTROLS_ROWS.into_iter().chain(generated_slots().take(generated).map(|row| row.model)).collect()
    }

    fn visible(list: &ControlsList) -> Vec<&'static str> {
        list.rows.iter().copied().filter(|row| !list.offscreen(row)).collect()
    }

    #[test]
    fn more_controls_scrolls_four_rows_and_keeps_try_it_fixed() {
        let (_, before) = layout(5, 400.0);
        let rows = more_rows(7);
        let mut list = ControlsList::default();
        let mut parts = before.clone();
        let guide = button_hash(MORE_CONTROLS_ROWS[0]).unwrap();
        list.place(&mut parts, &rows, guide);
        assert_eq!(list.rows, rows);
        assert_eq!(visible(&list), rows[..4]);
        let [track, thumb] = list.scrollbar().unwrap();
        assert_eq!(thumb[1], track[1]);

        list.scroll(0.5);
        assert_eq!(list.offset, 0);
        list.scroll(0.5);
        parts.clone_from(&before);
        list.place(&mut parts, &rows, guide);
        assert_eq!(visible(&list), rows[1..5]);

        let end = button_hash(rows[10]).unwrap();
        parts.clone_from(&before);
        list.place(&mut parts, &rows, end);
        assert_eq!(visible(&list), rows[7..]);
        let [track, thumb] = list.scrollbar().unwrap();
        assert!((thumb[1] + thumb[3] - track[1] - track[3]).abs() < 0.01);

        list.drag(thumb[1] + 2.0, true, track, thumb);
        list.drag(track[1] - 30.0, false, track, thumb);
        list.grabbed = None;
        parts.clone_from(&before);
        list.place(&mut parts, &rows, end);
        assert_eq!(visible(&list), rows[..4]);
        let try_it = |parts: &[Part]| parts.iter().find(|part| part.model == Some("MenOptionControlBt0005")).unwrap().place.to;
        assert_eq!(try_it(&parts), try_it(&before));
        assert!(generated_slots().all(|row| before.iter().any(|part| part.model == Some(row.model) && part.place.from[1] >= 240.0)));
    }

    #[test]
    fn a_submenu_of_its_own_rows_takes_the_native_ones_slots() {
        let (_, before) = layout(5, 400.0);
        let find = |parts: &[Part], model: &str| parts.iter().find(|part| part.model == Some(model)).unwrap().clone();
        // System's three: no scroll bar, in the first three slots
        let rows: Vec<_> = generated_slots().take(3).map(|row| row.model).collect();
        let mut parts = before.clone();
        let mut list = ControlsList::default();
        list.place(&mut parts, &rows, button_hash(rows[0]).unwrap());
        assert!(list.scrollbar().is_none());
        assert_eq!(visible(&list), rows);
        for (row, slot) in rows.iter().zip(MORE_CONTROLS_ROWS) {
            assert!(find(&parts, row).visible && !find(&parts, slot).visible);
            let (row, slot) = (find(&parts, row).place, find(&before, slot).place);
            assert!((row.to[0] - slot.to[0]).abs() < 0.01 && (row.to[2] - slot.to[2]).abs() < 0.01);
        }
        assert!(!find(&parts, "MenOptionControlBt0013").visible);
        // HUD's eleven scroll
        let rows: Vec<_> = generated_slots().map(|row| row.model).collect();
        let mut parts = before.clone();
        list.place(&mut parts, &rows, button_hash(rows[10]).unwrap());
        assert!(list.scrollbar().is_some());
        assert_eq!(visible(&list), rows[7..]);
    }

    #[test]
    fn controls_submenus_share_focus_and_hit_targets() {
        use generated_rows::submenus::{Submenu, Submenus};
        for (submenu, rows) in [(Submenu::Hud, 11), (Submenu::System, 3)] {
            let mut menus = Submenus::default();
            menus.show_for_test(submenu);
            let mut parts = layout(5, 400.0).1;
            let page = ControlsPage::build(&parts, &menus, true);
            assert_eq!(page.rows, rows);
            assert_eq!(page.opener(), submenu.button().map(name_hash));
            let first = generated_slots().next().unwrap().model;
            assert_eq!(page.first(), button_hash(first));
            let mut top = MenuTop::default();
            top.controls_list.place(&mut parts, &page.models[..page.rows], page.first().unwrap());
            top.controls_page = page;
            let active = |model| parts.iter().any(|part| part.model == Some(model) && top.enabled(part));
            assert!(active(first) && active(CONTROLS_BACK) && active(TRY_IT));
            assert!(!active(MORE_CONTROLS_ROWS[0]));
            assert!(!active(generated_slots().nth(4).unwrap().model));
        }
    }

    #[test]
    fn options_navigation_releases_stationary_hover_until_the_mouse_moves() {
        use crate::services::hid::PadState as Pad;
        for top in [false, true] {
            for direction in [Pad::UP, Pad::DOWN, Pad::CIRCLE_UP, Pad::CIRCLE_DOWN] {
                let mut mouse = shown(5);
                mouse.menus_on_top = top;
                if !top {
                    mouse.menu_top.bottom_controls = Some((10, 0x14050000));
                    bottom_slots(&mut mouse.menu_top.parts, 5);
                }
                mouse.menu_top.controls_page = ControlsPage::build(&mouse.menu_top.parts, &mouse.submenus, false);
                let part = mouse.menu_top.parts.iter().find(|part| part.model == Some(CONTROLS_BUTTONS[3])).unwrap();
                let [x, y, w, h] = part.place.to;
                let point = (x + w * 0.5, y + h * 0.5);
                let hover = |mouse: &mut AimMouse| {
                    let pointer = mouse.menus_top_touch(11, point.0, point.1, false);
                    mouse.hover(pointer);
                    assert!(mouse.pointer.is_some());
                };
                hover(&mut mouse);
                mouse.options_navigation(Pad::empty());
                assert!(mouse.mouse_mode);
                mouse.options_navigation(direction);
                refresh_hover(&mut mouse, 11);
                mouse.options_navigation(Pad::empty());
                refresh_hover(&mut mouse, 12);
                assert!(mouse.pointer.is_none() && mouse.menu_top.candidates.is_empty());
                hover(&mut mouse);
                assert!(mouse.mouse_mode);
            }
        }
    }

    #[test]
    fn dual_controls_hit_the_buttons_and_scroll_the_same_slots() {
        let mut mouse = AimMouse { menus_on_top: false, menu_screen: Some((5, 42, 10)), ..AimMouse::default() };
        mouse.menu_top.bottom_controls = Some((10, 42));
        let mut parts = layout(5, 400.0).1;
        bottom_slots(&mut parts, 5);
        mouse.menu_top.controls_page = ControlsPage::build(&parts, &mouse.submenus, false);
        mouse.menu_top.parts = parts;
        assert!(!mouse.menus_on_top_shown(10));
        for (index, model) in CONTROLS_BUTTONS.into_iter().enumerate() {
            let y = 12.0 + (index as f32 + 0.5) * 37.2;
            mouse.menus_top_touch(10, 160.0, y, false).unwrap();
            let part = mouse.menu_top.candidates[0].0;
            assert_eq!(mouse.menu_top.parts[part].model, Some(model));
            if index >= 3 { assert_eq!(mouse.hovered_generated_row(), button_hash(model)); }
        }
        mouse.submenus.show_for_test(generated_rows::submenus::Submenu::Hud);
        let menu = &mut mouse.menu_top;
        let page = ControlsPage::build(&menu.parts, &mouse.submenus, true);
        menu.controls_list.place(&mut menu.parts, &page.models[..page.rows], page.first().unwrap());
        menu.controls_page = page;
        let [track, _] = mouse.controls_scrollbar(10).unwrap();
        assert!(track[0] + track[2] <= 320.0);
        mouse.menus_top_touch(10, 160.0, 32.0, false).unwrap();
        assert_eq!(mouse.hovered_generated_row(), mouse.menu_top.controls_page.first());
        assert!(mouse.scroll_controls(10, 1.0));
        mouse.menu_screen = Some((6, 43, 11));
        assert!(!mouse.bottom_controls_shown(11));
        assert!(mouse.controls_scrollbar(11).is_none());
    }

    #[test]
    fn bottom_screen_generic_navigation_keeps_native_lookup() {
        let mut system = System::new(crate::Config::default());
        system.aim_mouse = Some(AimMouse { menus_on_top: false, ..AimMouse::default() });
        system.cpu.regs[1] = 5;
        navigate(&mut system, 0x003506C4);
        assert_eq!(system.cpu.regs[1], 5);
    }

    #[test]
    fn up_and_down_go_through_the_list_shown_and_round() {
        use NavigationDirection::{Down, Left, Up};
        let mut parts = layout(5, 400.0).1;
        for part in &mut parts {
            if part.model == Some(MORE_CONTROLS_ROWS[0]) { part.visible = false; }
        }
        let menus = generated_rows::submenus::Submenus::default();
        for more in [false, true] {
            let page = ControlsPage::build(&parts, &menus, more);
            let back = name_hash("return");
            let first = page.first().unwrap();
            if more {
                assert_eq!(first, button_hash(MORE_CONTROLS_ROWS[1]).unwrap());
                assert_eq!(page.rows, 3);
            }
            assert_eq!(page.step(first, Up), Some(back));
            assert_eq!(page.step(name_hash("returnAdd"), Down), Some(first));
            assert_eq!(page.step(first, Left), None);
            for model in &page.models {
                let hash = button_hash(model).unwrap();
                let next = page.step(hash, Down).unwrap();
                assert_eq!(page.step(next, Up), Some(hash));
            }
        }
    }

    #[test]
    fn page_ones_five_buttons_stand_clear_of_back() {
        let layout: toml::Table = toml::from_str(include_str!("../../../../../kiu/menu-layout.toml")).unwrap();
        let screens = layout["screens"].as_array().unwrap();
        let layers: Vec<_> = screens.iter().filter(|screen| screen["screen"].as_str() == Some("Controls"))
            .flat_map(|screen| screen["layers"].as_array().unwrap()).collect();
        let top = |key: &str| {
            let layer = layers.iter().find(|layer| layer["key"].as_str() == Some(key)).expect(key);
            let anchor = layer["anchor"].as_str().unwrap().split('-').next().unwrap();
            let height = layer["size"][1].as_float().unwrap();
            (anchor.strip_prefix("share:").unwrap().parse::<f64>().unwrap() * (240.0 - height), height)
        };
        let mut bottom = 0.0;
        for key in CONTROLS_BUTTONS.into_iter().chain(["MenOptionControlBt9999"]) {
            let (y, height) = top(key);
            assert!(y >= bottom - 0.5, "{key} at {y} over {bottom}");
            bottom = y + height;
        }
    }

    #[test]
    fn a_generated_row_is_drawn_as_large_as_the_row_whose_slot_it_takes() {
        let (_, before) = layout(5, 400.0);
        let mut parts = before.clone();
        let mut list = ControlsList::default();
        let rows = more_rows(1);
        list.place(&mut parts, &rows, button_hash(rows[4]).unwrap());
        let find = |parts: &[Part], model: &str| parts.iter().find(|part| part.model == Some(model)).unwrap().place;
        let copy = find(&parts, rows[4]);
        let slot = find(&before, MORE_CONTROLS_ROWS[3]);
        let scale = slot.to[2] / slot.from[2];
        assert!((copy.to[2] - slot.to[2]).abs() < 0.01);
        assert!((copy.to[0] - slot.to[0]).abs() < 0.01);
        assert!((copy.to[1] - slot.to[1]).abs() < 0.01);
        assert!((copy.to[3] / copy.from[3] - scale).abs() < 0.001);
        assert!((copy.to[2] / copy.from[2] - scale).abs() < 0.001);
    }

    #[test]
    fn an_unpatched_menu_keeps_its_layout_and_hides_the_rows() {
        let (_, before) = layout(5, 400.0);
        let mut parts = before.clone();
        let mut list = ControlsList::default();
        list.place(&mut parts, &MORE_CONTROLS_ROWS, 0);
        assert!(list.scrollbar().is_none());
        for (a, b) in parts.iter().zip(&before) {
            assert_eq!(a.place.to, b.place.to);
            assert_eq!(a.visible, !b.model.is_some_and(|model| generated_slots().any(|row| row.model == model)));
        }
    }

    #[test]
    fn details_text_draws_after_split_artwork_instead_of_under_its_background() {
        let mut system = System::new(crate::Config::default());
        let bottom = 0x14000000;
        let scene = bottom + 0x100;
        system.memory.map(bottom, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.memory.write_bytes(bottom + 0x40, &scene.to_le_bytes());
        system.memory.write_bytes(scene + SCENE_LAYERS, &(bottom + 0x200).to_le_bytes());
        for (screen, details) in [(14, 4), (18, 6)] {
            let parts = layout(screen, 400.0).1;
            assert_eq!(draw_order(&mut system, bottom, &parts, true, true, usize::MAX).last(), Some(&details));
            assert!(!draw_order(&mut system, bottom, &parts, false, true, usize::MAX).contains(&details));

            // A Group's leftover top (the Vault's item picture) stays behind
            // its Controls, over its own top layers.
            let parts = layout(24, 400.0).1;
            let order = draw_order(&mut system, bottom, &parts, true, armory_board(24), usize::MAX);
            let at = |index: usize| order.iter().position(|&drawn| drawn == index).unwrap();
            let leftover = at(parts.iter().position(|part| part.backdrop).unwrap());
            assert!(parts.iter().enumerate().filter(|(index, part)| !part.top && order.contains(index)).all(|(index, _)| at(index) > leftover));
            assert!(parts.iter().enumerate().filter(|(_, part)| part.top && part.model.is_some()).all(|(index, _)| at(index) < leftover));

            let mut mouse = shown(screen);
            mouse.menu_top.active = Some((screen, 0, 0, false));
            mouse.menu_top.native = vec![(0, vec![])];
            system.aim_mouse = Some(mouse);
            system.cpu.regs[15] = TOP_TEXT;
            assert!(text(&mut system, TOP_TEXT));
            assert_eq!(system.cpu.regs[15], TOP_TEXT_DRAWN);
        }
    }

    #[test]
    fn idols_white_panel_draws_under_the_title_bar() {
        let mut system = System::new(crate::Config::default());
        let bottom = 0x14000000;
        let scene = bottom + 0x100;
        system.memory.map(bottom, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.memory.write_bytes(bottom + 0x40, &scene.to_le_bytes());
        system.memory.write_bytes(scene + SCENE_LAYERS, &(bottom + 0x200).to_le_bytes());
        let parts = layout(26, 400.0).1;
        let order = full_order(&mut system, bottom, &parts, false, 26);
        let names: Vec<_> = order.iter().filter_map(|&index| parts[index].model).filter(|model| bottom_layer_part(26, Some(model))).collect();
        assert_eq!(names, ["Background", "Controls hint", "Description", "Title bar", "Zoom bar", "Page counter"]);
    }

    #[test]
    fn artwork_layers_skip_details_text_before_it_allocates_draw_commands() {
        let mut system = System::new(crate::Config::default());
        for (screen, first) in [(14, 5), (18, 7)] {
            for part in first..first + top_layers(screen).len() {
                let mut mouse = shown(screen);
                mouse.menu_top.active = Some((screen, 0, 0, false));
                mouse.menu_top.draw_order = vec![part];
                mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(0), moved: Vec::new() });
                system.aim_mouse = Some(mouse);
                system.cpu.regs[15] = TOP_TEXT;
                assert!(text(&mut system, TOP_TEXT));
                assert_eq!(system.cpu.regs[15], TOP_TEXT_DRAWN);
                assert!(system.aim_mouse.as_ref().unwrap().menu_top.text_parent.is_none());
            }
        }
    }

    // Each replay of a File Select backdrop group ran the Board's whole text
    // pass again, all of it hidden, which held the Screen near 30 FPS.
    #[test]
    fn file_select_backdrop_groups_leave_the_words_to_the_board() {
        let mut system = System::new(crate::Config::default());
        for part in [6].into_iter().chain(8..16) {
            let mut mouse = shown(0);
            mouse.menu_top.active = Some((0, 0, 0, false));
            mouse.menu_top.draw_order = vec![part];
            mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(0), moved: Vec::new() });
            system.aim_mouse = Some(mouse);
            system.cpu.regs[15] = TOP_TEXT;
            let board = part == 6;
            assert_eq!(text(&mut system, TOP_TEXT), !board, "part {part}");
            assert_eq!(system.cpu.regs[15], if board { TOP_TEXT } else { TOP_TEXT_DRAWN }, "part {part}");
        }
    }

    #[test]
    fn file_select_glyphless_bottom_parts_skip_bottom_text() {
        let mut system = System::new(crate::Config::default());
        // 0..=2 are the save books (keep bottom text), 3 is Back, 4 is How to Play, 7 is bottom background (skip)
        for (part, should_skip) in [(0, false), (1, false), (2, false), (3, true), (4, true), (7, true)] {
            let mut mouse = shown(0);
            mouse.menu_top.active = Some((0, 0, 0, false));
            mouse.menu_top.draw_order = vec![part];
            mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(0), moved: Vec::new() });
            system.aim_mouse = Some(mouse);
            system.cpu.regs[15] = BOTTOM_TEXT;
            bottom_text(&mut system);
            assert_eq!(system.cpu.regs[15], if should_skip { BOTTOM_TEXT + 4 } else { BOTTOM_TEXT }, "part {part}");
        }
    }

    /// Together's Show/Hide Stats is the one Control of a Group Screen
    /// whose replay runs the bottom text pass, its label being words, and
    /// it is drawn whole, in the band they follow.
    #[test]
    fn show_hide_stats_draws_its_label() {
        let mut system = System::new(crate::Config::default());
        let screen = scripted_screen_named("Together").unwrap();
        for (part, words) in [(0, false), (2, false), (3, true), (4, false)] {
            let mut mouse = shown(screen);
            mouse.menu_top.active = Some((screen, 0, 0, false));
            mouse.menu_top.draw_order = vec![part];
            mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(0), moved: Vec::new() });
            let model = mouse.menu_top.part(0).unwrap().model;
            assert_eq!(word_control(screen, model), words, "{model:?}");
            assert!(!part_cut(screen, model), "{model:?}");
            assert_eq!(whole_card(screen, model), words, "{model:?}");
            system.aim_mouse = Some(mouse);
            system.cpu.regs[15] = BOTTOM_TEXT;
            bottom_text(&mut system);
            assert_eq!(system.cpu.regs[15], if words { BOTTOM_TEXT } else { BOTTOM_TEXT + 4 }, "part {part}");
        }
        assert!(!word_control(scripted_screen_named("Main Menu").unwrap(), Some("MenOnlineTopBt0004")));
    }

    #[test]
    fn same_placement_matches_identical_layers_and_rejects_shifted_ones() {
        let a = Placement { from: [0.0, 0.0, 400.0, 240.0], to: [0.0, 0.12, 399.99, 241.52] };
        let b = Placement { from: [0.0, 0.0, 400.0, 240.0], to: [0.001, 0.12, 399.99, 241.52] };
        let c = Placement { from: [0.0, 0.0, 400.0, 240.0], to: [0.0, 1.12, 399.99, 241.52] };
        assert!(same_placement(a, b));
        assert!(!same_placement(a, c));
        assert!(file_top_node(Some("NN_U0004"), "NN_U0010"));
        assert!(file_top_node(Some("NN_U0005"), "NN_U0005"));
        assert!(!file_top_node(Some("NN_U0005"), "NN_U0003"));
    }

    #[test]
    fn gear_node_groups_hide_independently_and_restore_native_visibility() {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x14000000, 0x20000000, 0x4000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let model = 0x14000000;
        let cmdl = model + 0x400;
        let dictionary = cmdl + 0x200;
        let nodes = model + 0x1000;
        let names = ["NN_U0000", "NN_U0001", "NN_U0002", "NN_U0027", "NN_U0010"];
        for (at, value) in [(model + 8, cmdl), (cmdl + 0xD0, dictionary - cmdl - 0xD0),
            (dictionary + 8, names.len() as u32), (model + MODEL_NODES, nodes),
            (model + MODEL_NODES + 4, nodes + names.len() as u32 * 8)] {
            system.memory.write_bytes(at, &value.to_le_bytes());
        }
        for (i, name) in names.iter().enumerate() {
            let entry = dictionary + 0x24 + i as u32 * 0x10;
            let text = model + 0x2000 + i as u32 * 0x40;
            system.memory.write_bytes(entry, &(text - entry).to_le_bytes());
            system.memory.write_bytes(text, name.as_bytes());
            system.memory.write_bytes(nodes + i as u32 * 8 + 4, &[1]);
        }
        let layers = top_layers(14);
        for selected in [None, Some("Paper background"), Some("Silhouette"), Some("Crest"), Some("Ornaments")] {
            let mut moved = Vec::new();
            show_nodes(&mut system, &mut moved, model, |node| top_layer(layers, "MenEquipUp0000", node) == selected);
            for (i, owner) in ["Paper background", "Paper background", "Crest", "Silhouette", "Ornaments"].iter().enumerate() {
                assert_eq!(read_word(&mut system, nodes + i as u32 * 8 + 4), u32::from(selected == Some(*owner)));
            }
            put_back(&mut system, &moved);
            for i in 0..names.len() {
                assert_eq!(read_word(&mut system, nodes + i as u32 * 8 + 4), 1);
            }
        }
        assert_eq!(top_layer(layers, "MenEquipUp0001", "NN_U0000"), Some("Page title"));
        assert_eq!(top_layer(layers, "MenEquipUp0001", "NN_U00022"), Some("Weapon"));
        assert_eq!(top_layer(layers, "MenEquipUp0001", "powers"), None, "unowned nodes stay in the native Details card");
        // The port hides Gear's Details card, so the grid outlining Powers
        // brings up must not be left to it.
        for (node, layer) in [("NN_U0000", "Powers title"), ("NN_U0001", "Powers title"), ("NN_U0003", "Powers grid shadow"), ("ML_B0000", "Powers grid"), ("tabbase", "Powers grid board")] {
            assert_eq!(top_layer(layers, "MenEquipUp0002", node), Some(layer));
        }
        for part in 5..5 + layers.len() {
            for viewport in [false, true] {
                let mut mouse = shown(14);
                mouse.menu_top.active = Some((14, 0x14050000, 0, false));
                mouse.menu_top.draw_order = vec![part];
                let saved = || Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(0), moved: Vec::new() };
                mouse.saved = Some(saved());
                if viewport {
                    mouse.menu_top.text_parent = Some(Box::new(saved()));
                    mouse.saved.as_mut().unwrap().drawing = Drawing::Viewport(TOP_TEXT);
                }
                system.aim_mouse = Some(mouse);
                system.cpu.regs[15] = 0x00A36FA4;
                font(&mut system);
                assert_eq!(system.cpu.regs[15], 0x00A36FA8, "mesh layers must not duplicate Hint glyphs");
            }
        }
    }

    /// an edit made at one width keeps its edges and stays on screen at
    /// another: the Vault's Back stays left, AR flush right, and a box
    /// placed at any width is the same box when that width returns.
    #[test]
    fn editor_overrides_follow_the_window_width() {
        let back = [0.0, 216.68, 26.5, 23.32];
        let ar = [368.2, 215.62, 31.8, 24.38];
        for width in [240.0, 320.0, 400.0, 240.0 * 16.0 / 9.0, 560.0, 800.0] {
            let [x, _, w, _] = seat_override(back, width);
            assert_eq!(x, 0.0);
            let [x, y, w2, h] = seat_override(ar, width);
            assert!((x + w2 - width).abs() < 0.01 && (y + h - 240.0).abs() < 0.01, "AR flush at {width}");
            assert!(w <= 26.5 && w2 <= 31.8);
            for to in [[25.3, 150.7, 90.1, 58.3], [-6.3, 122.4, 145.6, 55.8], [-1.1, -9.8, 400.5, 248.6]] {
                let placed = seat_override(to, width);
                let back = seat_override(unseat_override(placed, width), width);
                assert!(placed.iter().zip(back).all(|(a, b)| (a - b).abs() < 0.01), "{to:?} at {width}");
            }
        }
    }

    #[test]
    fn chapter_results_bottom_layers_are_drawn_whole() {
        let parts = layout(28, 400.0).1;
        let whole: Vec<_> = parts.iter().filter(|part| uncut_layer(28, part)).filter_map(|part| part.model).collect();
        assert_eq!(whole, ["Background", "Results board", "Message bar", "Message", "Take", "Window", "Heart chip", "Convert to Hearts"]);
        assert!(parts.iter().filter(|part| part.top).all(|part| !uncut_layer(28, part)));
        // Fuse's lists stay cut at their windows, the rest are whole
        let fuse = layout(17, 400.0).1;
        let cut: Vec<_> = fuse.iter().filter(|part| !part.top && bottom_layer_part(17, part.model) && !uncut_layer(17, part))
            .filter_map(|part| part.model).collect();
        assert_eq!(cut, ["Weapon A list", "Weapon B list"]);
        // Idols' chrome is whole on both pages
        let idols = layout(26, 400.0).1;
        let whole: Vec<_> = idols.iter().filter(|part| uncut_layer(26, part)).filter_map(|part| part.model).collect();
        assert_eq!(whole, ["Background", "Controls hint", "Title bar", "Zoom bar", "Description", "Page counter"]);
    }

    #[test]
    fn layouts_preserve_shapes_and_fit_all_window_sizes() {
        for index in 0..ScreenTransform::scripted_len() + 9 {
            for width in [240.0, 320.0, 400.0, 240.0 * 16.0 / 9.0, 560.0, 800.0] {
                let (native, parts) = layout(index, width);
                if !details_of(index) {
                    assert_eq!(native.from, [0.0, 0.0, 400.0, 240.0], "keep the whole top scene");
                    assert_eq!(native.to, [0.0, 0.0, width, 240.0], "background fills the viewport");
                }
                // the Armory's paper is scenery stretched across
                let scenery = |part: &Part| armory_wide(index).is_some() && armory_paper(index, part);
                let places = parts.into_iter().map(|part| (scenery(&part), part.place));
                for (stretched, part) in std::iter::once((false, native)).chain(places) {
                    assert!(part.to.iter().all(|value| value.is_finite()));
                    assert!(part.to[0] >= -0.001 && part.to[1] >= -0.001);
                    assert!(part.to[0] + part.to[2] <= width + 0.001);
                    assert!(part.to[1] + part.to[3] <= 240.001);
                    // Scenery may fill its area, controls always keep their shape.
                    if !stretched && (part.from != native.from || part.to != native.to) {
                        assert!((part.to[2] / part.from[2] - part.to[3] / part.from[3]).abs() < 0.001);
                    }
                    let point = [part.from[0] + part.from[2] * 0.37, part.from[1] + part.from[3] * 0.61];
                    let top = mapped(point, part.from, part.to);
                    let back = mapped([top.0, top.1], part.to, part.from);
                    assert!((point[0] - back.0).abs() < 0.001 && (point[1] - back.1).abs() < 0.001);
                }
            }
        }
    }

    #[test]
    fn chapter_details_stay_above_controls_and_do_not_take_mouse_input() {
        for width in [240.0, 400.0, 240.0 * 16.0 / 9.0, 800.0] {
            let (native, parts) = layout(1, width);
            assert_eq!(native.to, [0.0, 0.0, width, 240.0]);
            let details = parts.iter().find(|part| part.top).unwrap().place;
            let controls = parts.iter().find(|part| !part.top).unwrap().place;
            assert!(details.to[1] + details.to[3] < controls.to[1]);
            let mut mouse = shown(1);
            mouse.widen = width / 400.0;
            mouse.menu_top.drawn.as_mut().unwrap().3 = mouse.widen;
            mouse.menu_top.parts = parts;
            assert_eq!(mouse.menus_top_touch(11, width * 0.5 / mouse.widen, 40.0, false), None);
            // Back and the Hint strip; the thumbnails are Rows, built per frame
            for point in [(35.0, 215.0), (240.0, 200.0)] {
                let top = mouse.menus_top_point(11, point.0, point.1, None).unwrap();
                assert_eq!(mouse.menus_top_touch(11, top.0, top.1, false), Some(point));
            }
        }
    }

    #[test]
    fn an_arranged_control_in_front_takes_the_pointer_where_two_overlap() {
        let (_, mut parts) = layout(24, 400.0);
        let controls: Vec<usize> = parts.iter().enumerate().filter(|(_, part)| !part.top && part.model.and_then(button_hash).is_some()).map(|(index, _)| index).take(2).collect();
        let [below, above] = [controls[0], controls[1]];
        parts[below].place.to = parts[above].place.to;
        let middle = |to: [f32; 4]| (to[0] + to[2] * 0.5, to[1] + to[3] * 0.5);
        let (x, y) = middle(parts[above].place.to);
        // the candidates are tried in order: the first of the two is in front
        let picked = |order: Option<Vec<usize>>| {
            let mut mouse = shown(24);
            mouse.menu_top.parts = parts.clone();
            if let Some(order) = order {
                mouse.menu_top.layer_order = order;
                mouse.menu_top.ordered = true;
            }
            mouse.menus_top_touch(11, x, y, false);
            mouse.menu_top.candidates.iter().map(|&(index, _)| index).find(|index| [below, above].contains(index))
        };
        assert_eq!(picked(None), Some(above), "the later part is in front by default");
        // back to front, with `below` moved to the very front
        let order: Vec<usize> = (0..parts.len()).filter(|&index| index != below).chain([below]).collect();
        assert_eq!(picked(Some(order)), Some(below), "the part arranged in front takes the pointer");
    }

    #[test]
    fn a_saved_order_rearranges_the_game_s_and_keeps_new_parts_by_their_neighbour() {
        let full = [0, 1, 2, 3, 4];
        assert_eq!(merge_order(&full, None), full);
        assert_eq!(merge_order(&full, Some(&[4, 3, 2, 1, 0])), [4, 3, 2, 1, 0]);
        // 2 is new since the order was saved: it stays after 1, its neighbour
        assert_eq!(merge_order(&full, Some(&[3, 1, 0, 4])), [3, 1, 2, 0, 4]);
        // a part the Screen no longer has, or named twice, is dropped
        assert_eq!(merge_order(&full, Some(&[9, 4, 4, 0, 1, 2, 3])), [4, 0, 1, 2, 3]);
        // with nothing before it placed, a new part goes to the back
        assert_eq!(merge_order(&full, Some(&[4, 3])), [0, 1, 2, 4, 3]);
    }

    #[test]
    fn chapter_hover_survives_the_list_scrolling_until_a_click() {
        let mut mouse = shown(1);
        mouse.mouse_mode = true;
        mouse.menu_top.pointer = Some([200.0, 150.0]);
        mouse.pointer = Some((80.0, 40.0));
        mouse.menu_looked = Some(((80.0, 40.0), 10));
        refresh_hover(&mut mouse, 11);
        assert_eq!(mouse.menu_looked, Some(((80.0, 40.0), 10)));
    }

    #[test]
    fn armory_spreads_across_the_window_with_the_board_on_the_left() {
        let overlap = |a: [f32; 4], b: [f32; 4]| a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
        for index in [18, 19, 20] {
            for width in [400.0, 240.0 * 16.0 / 9.0, 560.0] {
                let (_, parts) = layout(index, width);
                let named = |name: &str| parts.iter().find(|part| part.model == Some(name)).map(|part| part.place.to);
                assert_eq!(named("Paper background"), Some([0.0, 0.0, width, 240.0]), "{index} at {width}: the paper fills the window");
                let back = named("MenEquipBt9999").unwrap();
                assert!(back[0] < 16.0 && back[1] + back[3] > 224.0, "{index} at {width}: Back is in the bottom-left corner");
                let board: Vec<[f32; 4]> = parts.iter().filter(|part| !part.top && part.model != Some("MenEquipBt9999")).map(|part| part.place.to).collect();
                let left = board.iter().map(|to| to[0]).fold(f32::MAX, f32::min);
                assert!(left <= 16.0, "{index} at {width}: the Board starts at the left edge");
                assert!(board.iter().all(|to| to[0] + to[2] <= width * 0.5 + 0.01), "{index} at {width}: the Board keeps to the left half");
                for part in parts.iter().filter(|part| part.top && !armory_paper(index, part)) {
                    for to in board.iter().chain([&back]) {
                        assert!(!overlap(part.place.to, *to), "{index} at {width}: {:?} overlaps the Board or Back", part.model);
                    }
                }
            }
        }
        // the weapon under the words, in the right half's bottom corner
        let (_, parts) = layout(19, 240.0 * 16.0 / 9.0);
        let named = |name: &str| parts.iter().find(|part| part.model == Some(name)).unwrap().place.to;
        let (stats, weapon) = (named("Stats card"), named("Weapon"));
        assert!(stats[1] < weapon[1] && weapon[1] + weapon[3] > 230.0 && weapon[0] + weapon[2] > 420.0);
    }

    #[test]
    fn convert_and_fuse_armory_rules_fit_every_width() {
        for index in [16, 17] {
            let keys = scripted_layer_keys(index);
            let rules = armory_rules(index);
            assert_eq!(rules.len(), keys.len(), "screen {index}: every layer has a declared rule");
            for width in [320.0, 400.0, 240.0 * 16.0 / 9.0, 560.0, 853.0] {
                let (_, parts) = layout(index, width);
                let named = |name: &str| parts.iter().find(|part| part.model == Some(name)).map(|part| part.place.to);
                assert_eq!(named("Paper background"), Some([0.0, 0.0, width, 240.0]), "{index} at {width}: paper spans the window");
                for (key, rule) in &rules {
                    let [x, y, w, h] = rule.resolve(width);
                    assert!(x >= -1e-3 && y >= -1e-3 && x + w <= width + 1e-3 && y + h <= 240.0 + 1e-3,
                        "screen {index} {key} at {width}: out of bounds [{x}, {y}, {w}, {h}]");
                }
                if index == 17 {
                    let hint = parts.iter().find(|part| part.top && part.model.is_none() && !part.backdrop).unwrap().place.to;
                    let result_bar = named("Result bar").unwrap();
                    assert!(hint.iter().zip(result_bar).all(|(a, b)| (a - b).abs() < 1e-3),
                        "Fuse Weapons at {width}: Result bar {result_bar:?} matches hint {hint:?}");
                }
            }
        }
    }

    #[test]
    fn chapter_rows_fill_one_row_above_back_and_the_wheel_stops_at_both_ends() {
        let mut fits = Vec::new();
        for width in [240.0, 400.0, 240.0 * 16.0 / 9.0, 560.0] {
            let (slots, fit) = chapter_slots(width, 26, 0.0);
            // the Rows that fit are whole; any more only start inside the
            // window, peeking in at its right edge
            assert!(slots.len() >= fit);
            for (row, to) in &slots {
                assert!(to[0] >= 0.0 && to[0] < width && to[1] + to[3] <= CHAPTER_ROW_BOTTOM);
                if *row < fit { assert!(to[0] + to[2] <= width); }
                assert_eq!(to[1], slots[0].1[1], "one row");
            }
            assert!(chapter_slots(width, 26, 0.0).0.iter().all(|(_, to)| to[0] < width));
            assert_eq!(slots.len(), 26.min(((width - CHAPTER_ROW_GAP) / (slots[0].1[2] + CHAPTER_ROW_GAP)).ceil() as usize));
            fits.push(fit);
            // a short List starts at the left whatever the scroll
            assert_eq!(chapter_slots(width, 1, 9.0).0, vec![(0, slots[0].1)]);
            // the last chapter ends the row
            assert_eq!(chapter_slots(width, 26, 99.0).0.last().unwrap().0, 25);
            // half a Row along, every Row has moved half a pitch and one
            // more peeks in at the right
            let (half, _) = chapter_slots(width, 26, 0.5);
            assert!(half.len() > fit && half.iter().all(|(_, to)| to[0] < width && to[0] + to[2] > 0.0));
            let pitch = slots.get(1).map_or(0.0, |next| next.1[0] - slots[0].1[0]);
            assert!((half[0].1[0] - (slots[0].1[0] - pitch * 0.5)).abs() < 0.001);
        }
        assert!(fits.windows(2).all(|pair| pair[0] <= pair[1]) && fits[0] < fits[3], "wider windows show more chapters");

        let mut mouse = shown(1);
        mouse.menu_top.chapter_span = (26, 5);
        mouse.scroll_chapters(-3.0);
        assert_eq!(mouse.menu_top.chapter_target, 0.0);
        mouse.scroll_chapters(0.25);
        assert_eq!(mouse.menu_top.chapter_target, 0.25, "a trackpad's fraction moves the row by as much");
        mouse.scroll_chapters(2.75);
        assert_eq!(mouse.menu_top.chapter_target, 3.0);
        mouse.scroll_chapters(40.0);
        assert_eq!(mouse.menu_top.chapter_target, 21.0);
    }

    #[test]
    fn chapter_row_glides_to_its_target_and_settles_on_it() {
        let mut shown = 0.0;
        let mut frames = Vec::new();
        while shown != 3.0 && frames.len() < 120 {
            shown = ease_scroll(shown, 3.0);
            frames.push(shown);
        }
        assert!(frames.len() > 4 && frames.len() < 30, "a few frames, not a jump: {}", frames.len());
        assert!(frames.windows(2).all(|pair| pair[0] < pair[1]), "never overshoots or stalls");
        assert!(frames[0] < 1.0, "the first frame moves less than one Row");
    }

    #[test]
    fn idol_reveal_hides_launcher_and_fountain_until_tossing_returns() {
        let mut system = System::new(crate::Config::default());
        let object = 0x14000000;
        system.memory.map(object, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        for screen in [22, 25] {
            let mut mouse = shown(screen);
            for phase in [0_u32, 1, 2, 3, 4, 5, 0] {
                system.memory.write_bytes(object + 0x430, &phase.to_le_bytes());
                mouse.menu_top.idol_revealing = idol_revealing(&mut system, object);
                for part in &mouse.menu_top.parts {
                    let hidden = (2..=4).contains(&phase)
                        && matches!(part.idol, Some(IdolGroup::Launcher | IdolGroup::Fountain));
                    assert_eq!(mouse.menu_top.enabled(part), !hidden);
                    assert!(part.visible, "native phases must preserve editor visibility");
                }
                let bowl = mouse.menu_top.parts[2].place.map_point([160.0, 100.0]);
                mouse.clear_menus_top_pointer();
                assert_eq!(mouse.menus_top_touch(11, bowl[0], bowl[1], false).is_some(), !(2..=4).contains(&phase));
            }
        }
    }

    #[test]
    fn idol_eggs_draw_with_the_launcher_after_leaving_the_queue() {
        let mut system = System::new(crate::Config::default());
        let model = 0x14000000;
        let skeleton = model + 0x400;
        let world = model + 0x800;
        system.memory.map(model, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.memory.write_bytes(model + MODEL_SKELETON, &skeleton.to_le_bytes());
        system.memory.write_bytes(skeleton + SKELETON_WORLD, &world.to_le_bytes());
        for (x, expected) in [(13.5_f32, IdolGroup::Eggs), (0.79, IdolGroup::Launcher)] {
            system.memory.write_bytes(world + 0xC, &x.to_le_bytes());
            assert_eq!(idol_egg_group(&mut system, model), expected);
            assert!(expected.shows("MenColVisionBt0002", "egg3"));
        }
    }

    #[test]
    fn idol_egg_drag_reaches_the_bowl_through_edited_placements() {
        for screen in [22, 25] {
            let mut mouse = shown(screen);
            mouse.set_editor_layer(2, [140.0, 100.0, 168.0, 77.0]);
            mouse.set_editor_layer(6, [340.0, 0.0, 58.0, 240.0]);
            let egg = mouse.menu_top.parts[6].place;
            let bowl = mouse.menu_top.parts[2].place;
            let start = egg.map_point([290.0, 20.0]);
            let end = bowl.map_point([160.0, 100.0]);
            assert_eq!(mouse.menus_top_touch(11, start[0], start[1], true), Some((290.0, 20.0)));
            assert_eq!(mouse.menus_top_touch(11, end[0], end[1], true), Some((160.0, 100.0)));
            mouse.menus_top_touch(11, end[0], end[1], false);
            assert!(!mouse.menus_top_dragging());
        }
    }

    #[test]
    fn idol_mesh_groups_do_not_clip_at_their_placement_boxes() {
        let mut system = System::new(crate::Config::default());
        let at = 0x14000000;
        system.memory.map(at, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        for screen in [22, 25] {
            for index in [1, 2, 5, 6] {
                let mut mouse = shown(screen);
                let part = mouse.menu_top.parts[index].clone();
                mouse.menu_top.draw_order = vec![index];
                mouse.menu_top.clip = Some((part.place, part.top));
                mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(0), moved: Vec::new() });
                system.aim_mouse = Some(mouse);
                system.cpu.regs[2] = at;
                scissor(&mut system);
                assert_eq!((0..4).map(|i| read_word(&mut system, at + i * 4)).collect::<Vec<_>>(), vec![0, 0, 240, 400]);
                scissor_done(&mut system);
            }
        }
    }

    #[test]
    fn idol_corner_controls_and_launcher_share_their_input_transforms() {
        for index in [22, 25] {
            for width in [240.0, 400.0, 240.0 * 16.0 / 9.0, 560.0] {
                let mut mouse = shown(index);
                mouse.widen = width / 400.0;
                mouse.menu_top.parts = layout(index, width).1;
                mouse.menu_top.drawn.as_mut().unwrap().3 = mouse.widen;
                let parts = &mouse.menu_top.parts;
                let counters = parts.iter().find(|part| part.idol == Some(IdolGroup::Counters)).unwrap().place;
                let back = parts.iter().find(|part| part.idol == Some(IdolGroup::Back)).unwrap().place;
                let launcher = parts.iter().find(|part| part.idol == Some(IdolGroup::Launcher)).unwrap().place;
                assert_eq!(&counters.to[..2], &[0.0, 14.0]);
                assert_eq!(back.to[0], 8.0);
                assert_eq!(back.to[1] + back.to[3], 232.0);
                let fountain = parts.iter().find(|part| part.idol == Some(IdolGroup::Fountain)).unwrap().place;
                let eggs = parts.iter().find(|part| part.idol == Some(IdolGroup::Eggs)).unwrap().place;
                let scale = launcher.to[2] / launcher.from[2];
                assert!((eggs.to[0] + eggs.to[2] - width).abs() < 0.001, "the queue runs down the right edge");
                assert!((eggs.to[1] + eggs.to[3] - 240.0).abs() < 0.001, "its rail ends at the bottom edge");
                for native in [[262.0, 20.0], [290.0, 120.0], [320.0, 240.0]] {
                    for axis in 0..2 {
                        assert!((launcher.map_point(native)[axis] - eggs.map_point(native)[axis]).abs() < 0.001, "an egg leaving the queue keeps its place");
                    }
                }
                assert!((eggs.to[2] / eggs.from[2] - scale).abs() < 0.001, "and its size");
                assert!((fountain.to[2] / fountain.from[2] - scale).abs() < 0.001);
                for axis in 0..2 {
                    assert!((launcher.map_point([fountain.from[0], fountain.from[1]])[axis] - fountain.to[axis]).abs() < 0.001, "the fountain stands under the bowl");
                }
                assert_eq!(parts.iter().position(|part| part.backdrop), Some(4), "the scenery follows the layers saved before it");
                let rail = eggs.map_point([291.0, 120.0]);
                let touch = mouse.menus_top_touch(11, rail[0] / mouse.widen, rail[1], false).unwrap();
                assert!((touch.0 - 291.0).abs() < 0.01 && (touch.1 - 120.0).abs() < 0.01);
                for native in [(30.0, 215.0), (160.0, 100.0)] {
                    let top = mouse.menus_top_point(11, native.0, native.1, None).unwrap();
                    assert_eq!(mouse.menus_top_touch(11, top.0, top.1, false), Some(native));
                }
                let coin = mapped([30.0, 46.0], counters.from, counters.to);
                assert_eq!(mouse.menus_top_touch(11, coin.0 / mouse.widen, coin.1, true), Some((30.0, 46.0)));
                assert!(inside([30.0, 64.0], counters.from), "keep the coin button's lower border");
            }
        }
    }

    /// a Dialog over a Screen: one more layer after the Screen's own, its
    /// window in the top screen's middle at any width, the only layer the
    /// pointer reaches while it is up, and unsaved.
    #[test]
    fn a_dialog_is_centred_over_its_screen_and_takes_the_pointer() {
        // the play-coin Dialog's window over Idol Toss, and the one over
        // Convert to Hearts, as `dialog_window` measured them
        for window in [[11.2, 17.0, 297.6, 206.0], [0.0, 9.1, 320.3, 221.8]] {
            for width in [240.0, 400.0, 560.0] {
                let mut parts = layout(IDOL_TOSS_SCREEN, width).1;
                let coin = parts.iter().find(|part| part.idol == Some(IdolGroup::Counters)).unwrap().place;
                let back = parts.iter().find(|part| part.idol == Some(IdolGroup::Back)).unwrap().place;
                let (part, shown_at) = dialog_part(CHOICE_BOX_DIALOG.0, window, width);
                parts.push(part);
                let dialog = Dialog { model: CHOICE_BOX_DIALOG.0, nodes: None, part: parts.len() - 1, window, shown: shown_at };
                let middle = [shown_at[0] + shown_at[2] * 0.5, shown_at[1] + shown_at[3] * 0.5];
                assert!((middle[0] - width * 0.5).abs() < 0.01 && (middle[1] - 120.0).abs() < 0.01, "{middle:?} at {width}");
                assert!(shown_at[0] >= 0.0 && shown_at[0] + shown_at[2] <= width && shown_at[1] >= 0.0 && shown_at[1] + shown_at[3] <= 240.0);

                let mut mouse = shown(CHOICE_BOX);
                mouse.widen = width / 400.0;
                mouse.menu_top.drawn = Some((10, IDOL_TOSS_SCREEN, 0x14050000, mouse.widen));
                mouse.menu_top.parts = parts;
                mouse.menu_top.dialog = Some(dialog);
                assert!(mouse.menus_on_top_shown(11), "the box's input shows the Screen under it");
                for point in [mapped([30.0, 46.0], coin.from, coin.to), mapped([30.0, 215.0], back.from, back.to)] {
                    if !inside([point.0, point.1], shown_at) {
                        assert_eq!(mouse.menus_top_touch(11, point.0 / mouse.widen, point.1, false), None);
                    }
                }
                for native in [(90.0, 175.0), (230.0, 175.0)] {
                    let point = mouse.menus_top_point(11, native.0, native.1, None).unwrap();
                    let touched = mouse.menus_top_touch(11, point.0, point.1, false).unwrap();
                    assert!((touched.0 - native.0).abs() < 0.01 && (touched.1 - native.1).abs() < 0.01);
                }
                assert_eq!(mouse.menu_top.saved_as(IDOL_TOSS_SCREEN, dialog.part), None, "the Dialog itself is not saved");
                assert_eq!(mouse.menu_top.saved_as(IDOL_TOSS_SCREEN, 2), Some((IDOL_TOSS_SCREEN, 2)));
            }
        }
    }

    #[test]
    fn idol_toss_keeps_one_screens_edits_leaving() {
        // Leaving runs only the first row's thunk: it must draw and save
        // Idol Toss's.
        assert_eq!(screen_of_row(IDOL_TOSS_FIRST_ROW), IDOL_TOSS_SCREEN);
        assert_eq!(screen_of_row(24), 24);
        assert_eq!(MenuTop::default().saved_as(IDOL_TOSS_SCREEN, 2), Some((IDOL_TOSS_SCREEN, 2)));
    }

    #[test]
    fn coin_labels_omit_offset_copy_and_unrelated_dialog_text() {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x14000000, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let mut mouse = shown(22);
        mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(2), moved: Vec::new() });
        system.aim_mouse = Some(mouse);
        system.cpu.regs[0] = 0x14000000;
        for (pc, x, y, expected) in [(0xA36F74, 7.0_f32, 15.0_f32, 0xA36F78),
            (0xA36FA4, 6.0, 15.0, 0xA36FA4), (0xA36FA4, 160.0, 93.0, 0xA36FA8)] {
            system.cpu.regs[15] = pc;
            system.memory.write_bytes(0x1400002C, &x.to_le_bytes());
            system.memory.write_bytes(0x14000030, &y.to_le_bytes());
            font(&mut system);
            assert_eq!(system.cpu.regs[15], expected);
        }
    }

    #[test]
    fn smaller_hub_controls_keep_their_original_screen_edges() {
        for width in [240.0, 400.0, 240.0 * 16.0 / 9.0, 560.0] {
            let parts = layout(13, width).1;
            for &(name, from) in super::super::screen_transform::ALTAR {
                let to = parts.iter().find(|part| part.model == Some(name)).unwrap().place.to;
                let scale = (width / 320.0).min((240.0 - 30.0 * 0.7) / 240.0) * CONTROL_SCALE;
                assert!((to[2] - from[2] * scale).abs() < 0.001);
                assert!((to[3] - from[3] * scale).abs() < 0.001);
                for (axis, limit, native) in [(0, width, 320.0), (1, 240.0, 240.0)] {
                    if from[axis] == 0.0 { assert!(to[axis].abs() < 0.001); }
                    if from[axis] + from[axis + 2] == native {
                        assert!((to[axis] + to[axis + 2] - limit).abs() < 0.001);
                    }
                }
            }
        }
    }

    #[test]
    fn solo_menu_places_arrows_above_hint_and_options_on_bottom() {
        for width in [240.0, 400.0, 240.0 * 16.0 / 9.0, 560.0] {
            let (_, parts) = layout(12, width);
            let find = |model: &str| parts.iter().find(|part| part.model == Some(model)).unwrap().place.to;
            let hint_scale = HINT_SCALE.min(width / 400.0);
            let hint_height = 30.0 * hint_scale;
            let baseline = 240.0 - hint_height - 2.0;

            let move_out = find("MenSgHomeBt0002");
            let practice = find("MenSgHomeBt0001");
            let altar = find("MenSgHomeBt0003");
            let idols = find("MenSgHomeBt0006");
            let gear = find("MenSgHomeBt0005");
            let back = find("MenSgHomeBt9999");
            let treasure = find("MenSgHomeBt0004");

            // Move Out is centered horizontally
            assert!(((move_out[0] + move_out[2] * 0.5) - width * 0.5).abs() < 0.001);
            // Move Out, Practice Range, Arms Altar sit right above the hint text
            assert!((move_out[1] + move_out[3] - baseline).abs() < 0.001);
            assert!((practice[1] + practice[3] - baseline).abs() < 0.001);
            assert!((altar[1] + altar[3] - baseline).abs() < 0.001);

            // Practice Range is to the left of Move Out, Arms Altar is to the right
            assert!(practice[0] < move_out[0]);
            assert!(altar[0] > move_out[0]);

            // Extra options on the bottom: Back, Idol Toss, Gear sit on the bottom edge (y + height = 240)
            assert!((back[1] + back[3] - 240.0).abs() < 0.001);
            assert!((idols[1] + idols[3] - 240.0).abs() < 0.001);
            assert!((gear[1] + gear[3] - 240.0).abs() < 0.001);

            // Back is at the bottom-left edge, Gear at the bottom-right edge
            assert!(back[0].abs() < 0.001);
            assert!((gear[0] + gear[2] - width).abs() < 0.001);
            // Idol Toss is placed to the right of Back
            assert!(idols[0] >= back[0] + back[2]);

            // Treasure Hunt is in the top-right corner
            assert!(treasure[1].abs() < 0.001);
            assert!((treasure[0] + treasure[2] - width).abs() < 0.001);
        }
    }

    #[test]
    fn options_pages_are_not_cut_at_their_boxes() {
        for index in 4..=7 {
            assert!(board_cut(index) && !drawn_cut(index), "Screen {index}'s frames reach past their boxes");
        }
        assert!(drawn_cut(8), "Volume keeps its shared Board cut");
        assert!(drawn_cut(9) && drawn_cut(10) && drawn_cut(11), "Profile and the dialogs keep their bottom-pass text");
        assert!(!part_cut(14, Some("MenEquipBt0002")), "Gear's Powers frame reaches past its box");
        assert!(part_cut(14, Some("MenEquipBt0001")), "Gear's Weapons card keeps its text at its box");
        assert!(whole_card(14, Some("MenEquipBt0001")), "its art runs past the bottom screen it was cut from");
        assert!(!whole_card(14, Some("MenEquipBt0002")) && !whole_card(8, Some("MenEquipBt0001")), "only that card on that Screen");
        assert!(!part_cut(20, Some("MenEquipBt0102")), "category tiles' Outlines reach past their boxes");
        assert!(part_cut(19, Some("MenEquipBt0120")), "the weapon list keeps its text at its box");
        assert!(part_cut(8, Some("MenEquipBt0002")), "Volume stays cut");
    }

    #[test]
    fn the_weapon_list_shows_eight_rows_and_their_values() {
        let mut system = System::new(crate::Config::default());
        let at = 0x14000000;
        system.memory.map(at, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let mut mouse = shown(19);
        mouse.widen = 1.0;
        let list = mouse.menu_top.parts.iter().position(|part| part.model == Some("MenEquipBt0120")).unwrap();
        let place = mouse.menu_top.parts[list].place;
        // the first row starts at 31.6 and each is 23 tall
        assert!(place.from[1] + place.from[3] >= 31.6 + 8.0 * 23.0, "all eight rows fit the list's box");
        mouse.menu_top.clip = Some((place, false));
        mouse.menu_top.active = Some((19, 0, 0, false));
        mouse.menu_top.draw_order = vec![list];
        mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(1), moved: Vec::new() });
        // the game's text window, x 0..320 and y 30..192, as it writes it
        // while drawing to the top screen: counted from the 400-wide edge
        let raw = [48i32, 80, 162, 320];
        system.memory.write_bytes(at, &raw.map(i32::to_le_bytes).concat());
        system.cpu.regs[1] = 1;
        system.cpu.regs[2] = at;
        system.aim_mouse = Some(mouse);
        scissor(&mut system);
        let [bottom, right, height, width] = std::array::from_fn(|i| read_word(&mut system, at + i as u32 * 4) as f32);
        let scale = place.to[2] / place.from[2];
        assert!((400.0 - right - width - place.to[0]).abs() <= 1.0 && (width - 320.0 * scale).abs() <= 1.0,
            "the text window spans the list, so the values at its right show");
        let end = 240.0 - bottom;
        assert!((end - (place.to[1] + place.to[3])).abs() <= 1.0 && (height - 186.0 * scale).abs() <= 1.0,
            "and goes on to the end of the eighth row");
    }

    #[test]
    fn the_eighth_weapons_words_are_the_lists_not_the_page_bars() {
        let mut system = System::new(crate::Config::default());
        let text = 0x14000000;
        system.memory.map(text, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let mut mouse = shown(19);
        mouse.menu_top.active = Some((19, 0, 0, false));
        let part = |mouse: &AimMouse, model| mouse.menu_top.parts.iter().position(|part| part.model == Some(model)).unwrap();
        let (list, pages) = (part(&mouse, "MenEquipBt0120"), part(&mouse, "MenEquipBt0122"));
        mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(0), moved: Vec::new() });
        system.aim_mouse = Some(mouse);
        system.cpu.regs[0] = text;
        // the seventh row's value, the eighth's, and the page number
        for (drawn, point, shown) in [
            (list, [286.5_f32, 180.0_f32], true), (list, [286.5, 203.0], true), (list, [230.0, 217.9], false),
            (pages, [286.5, 180.0], false), (pages, [286.5, 203.0], false), (pages, [230.0, 217.9], true),
        ] {
            system.aim_mouse.as_mut().unwrap().menu_top.draw_order = vec![drawn];
            system.memory.write_bytes(text + 0x2C, &point[0].to_le_bytes());
            system.memory.write_bytes(text + 0x30, &point[1].to_le_bytes());
            system.cpu.regs[15] = 0x00A36FA4;
            font(&mut system);
            assert_eq!(system.cpu.regs[15] == 0x00A36FA4, shown, "part {drawn} at {point:?}");
        }
    }

    #[test]
    fn a_press_on_the_eighth_weapon_never_reaches_the_page_bar_behind_it() {
        let mut mouse = shown(19);
        mouse.widen = 1.0;
        let list = mouse.menu_top.parts.iter().find(|part| part.model == Some("MenEquipBt0120")).unwrap().place;
        let at = |x: f32, y: f32| { let [x, y] = list.map_point([x, y]); (x, y) };
        let (x, y) = at(120.0, 206.0);
        // held for a second, it still waits for release
        for frame in 10..70 {
            mouse.menu_screen = Some((19, 0x14050000, frame));
            mouse.menu_top.drawn = Some((frame, 19, 0x14050000, 1.0));
            mouse.pointer = mouse.menus_top_touch(frame, x, y, true);
            assert!(mouse.over_eighth_weapon());
            assert_eq!(mouse.menu_touch(frame, true), None);
        }
        // moved, it drags the list from the row above
        let (x, y) = at(120.0, 150.0);
        mouse.menu_screen = Some((19, 0x14050000, 70));
        mouse.pointer = mouse.menus_top_touch(70, x, y, true);
        let (_, touched) = mouse.menu_touch(70, true).expect("a drag touches the list");
        assert!((touched - 182.0).abs() < 0.1, "{touched}");
    }

    #[test]
    fn armory_text_replay_omits_glyphs_owned_by_other_controls() {
        let mut system = System::new(crate::Config::default());
        let text = 0x14000000;
        system.memory.map(text, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let mut mouse = shown(18);
        mouse.menu_top.active = Some((18, 0, 0, false));
        mouse.menu_top.draw_order = vec![3]; // Powers list, not Autofill or the category header.
        mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(0), moved: Vec::new() });
        system.aim_mouse = Some(mouse);
        system.cpu.regs[0] = text;
        for (point, shown) in [([20.0_f32, 12.0_f32], false), ([160.0, 40.0], true), ([200.0, 12.0], false)] {
            system.memory.write_bytes(text + 0x2C, &point[0].to_le_bytes());
            system.memory.write_bytes(text + 0x30, &point[1].to_le_bytes());
            system.cpu.regs[15] = 0x00A36FA4;
            font(&mut system);
            assert_eq!(system.cpu.regs[15], if shown { 0x00A36FA4 } else { 0x00A36FA8 });
        }
    }

    #[test]
    fn chapter_text_padding_follows_replay_order_without_moving_the_layer() {
        let mut system = System::new(crate::Config::default());
        let at = 0x14000000;
        system.memory.map(at, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.cpu.regs[2] = at;
        let mut mouse = shown(1);
        mouse.widen = 1.0;
        let menu = &mut mouse.menu_top;
        menu.active = Some((1, 0, 0, false));
        menu.draw_order = vec![CHAPTER_STATS, CHAPTER_TITLE];
        let mut place = menu.parts[CHAPTER_STATS].place;
        place.to = [100.0, 60.0, 138.0, 32.0];
        menu.parts[CHAPTER_STATS].place = place;
        menu.clip = Some((place, true));
        let mut rule = LayerRule::seated(Role::Information, place.to, 400.0);
        rule.clip_padding = [4.0, 6.0, 48.0, 8.0];
        menu.edits.set_rule(1, CHAPTER_STATS, rule);
        system.aim_mouse = Some(mouse);
        system.cpu.regs[13] = at + 0x20;
        for step in [8, 0] {
            let mouse = system.aim_mouse.as_mut().unwrap();
            mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr,
                vfp: [0; 32], drawing: Drawing::MenuTop(step), moved: Vec::new() });
            scissor(&mut system);
            assert_eq!(std::array::from_fn::<_, 4, _>(|i| read_word(&mut system, at + i as u32 * 4)), [148, 162, 32, 138]);
            scissor_done(&mut system);
            assert_eq!(text(&mut system, TOP_TEXT), step == 0);
        }
        assert_eq!(std::array::from_fn::<_, 4, _>(|i| read_word(&mut system, at + i as u32 * 4)), [144, 138, 39, 164]);
        assert!(!system.aim_mouse.as_ref().unwrap().menu_top.drawing_text, "no heart counter font scaling");
        scissor_done(&mut system);
        assert_eq!(read_word(&mut system, at), 0);
        assert!(text(&mut system, TOP_TEXT));
        assert_eq!(drawing(&system), Some(Drawing::MenuTop(0)));
        assert_eq!(system.aim_mouse.as_ref().unwrap().menu_top.parts[CHAPTER_STATS].place.to, place.to);
        // At 16:9 the real Stats box has fractional guest coordinates.
        // Right padding must not cost a column of the H on the left.
        let mouse = system.aim_mouse.as_mut().unwrap();
        mouse.widen = 16.0 / 15.0;
        let stats = layout(1, 400.0 * mouse.widen).1[CHAPTER_STATS].place;
        mouse.menu_top.clip = Some((stats, true));
        rule.clip_padding = [0.0, 0.0, 48.0, 0.0];
        mouse.menu_top.edits.set_rule(1, CHAPTER_STATS, rule);
        scissor(&mut system);
        let left = |s: &mut System| read_word(s, at + 4) + read_word(s, at + 12);
        let before = left(&mut system);
        scissor_done(&mut system);
        assert!(text(&mut system, TOP_TEXT));
        assert_eq!(left(&mut system), before);
    }

    #[test]
    fn isolated_models_clip_at_the_screen_instead_of_their_hit_box() {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x14000000, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let mut mouse = shown(12);
        mouse.widen = 1.4;
        let part = mouse.menu_top.parts[0].clone();
        mouse.menu_top.clip = Some((part.place, part.top));
        mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(0), moved: Vec::new() });
        system.aim_mouse = Some(mouse);
        let at = 0x14000000;
        system.cpu.regs[2] = at;
        // Both the injected clip and a model's native clip must allow its animation.
        for enabled in [0, 1] {
            system.cpu.regs[1] = enabled;
            scissor(&mut system);
            assert_eq!((0..4).map(|i| read_word(&mut system, at + i * 4)).collect::<Vec<_>>(), vec![0, 0, 240, 400]);
            scissor_done(&mut system);
        }
    }

    #[test]
    fn animated_buttons_use_live_hit_tests_outside_their_nominal_boxes() {
        let mut mouse = shown(12);
        let hash = 0x38C8C232;
        // The Arms Altar mesh can pan to the left of its original box.
        let native = (150.0, 130.0);
        let top = mouse.menus_top_point(11, native.0, native.1, Some(hash)).unwrap();
        let altar = mouse.menu_top.parts.iter().position(|part| part.model == Some("MenSgHomeBt0003")).unwrap();
        assert!(!inside([top.0, top.1], mouse.menu_top.parts[altar].place.to));
        mouse.menus_top_touch(11, top.0, top.1, false);
        let candidate = mouse.menu_top.candidates.iter().position(|&(index, _)| index == altar).unwrap();
        mouse.menu_top.candidate = candidate;
        mouse.pointer = Some(mouse.menu_top.candidates[candidate].1);
        let mut system = System::new(crate::Config::default());
        system.aim_mouse = Some(mouse);
        assert!(accept_hit(&mut system, Some(hash)));
        assert!(!accept_hit(&mut system, None), "empty space must still fail the native hit test");
    }

    #[test]
    fn clicking_a_panned_button_keeps_its_unclamped_hit_coordinates() {
        let mut mouse = shown(12);
        let hash = 0x38C8C232;
        let top = mouse.menus_top_point(11, -20.0, 130.0, Some(hash)).unwrap();
        mouse.menus_top_touch(11, top.0, top.1, false);
        let candidate = mouse.menu_top.candidates.iter().position(|&(index, _)|
            mouse.menu_top.parts[index].model == Some("MenSgHomeBt0003")).unwrap();
        mouse.menu_top.candidate = candidate;
        mouse.pointer = Some(mouse.menu_top.candidates[candidate].1);
        mouse.menu_looked = Some((mouse.pointer.unwrap(), 11));
        mouse.menu_part = Some(Found { hash, name: 0, element: 0, part: 0 });
        let hit = mouse.menus_top_touch(11, top.0, top.1, true).unwrap();
        assert!((hit.0 + 20.0).abs() < 0.001 && (hit.1 - 130.0).abs() < 0.001);
        assert!(mouse.menus_top_dragging());
    }

    #[test]
    fn a_stationary_pointer_rechecks_moving_meshes_each_frame() {
        let mut mouse = shown(12);
        mouse.mouse_mode = true;
        mouse.menus_top_touch(11, 350.0, 130.0, false);
        mouse.menu_top.candidate = 2;
        refresh_hover(&mut mouse, 11);
        assert_eq!(mouse.menu_top.candidate, 0);
        mouse.menu_top.candidate = 2;
        refresh_hover(&mut mouse, 11);
        assert_eq!(mouse.menu_top.candidate, 2, "recursive hit trials stay on their candidate");
        refresh_hover(&mut mouse, 12);
        assert_eq!(mouse.menu_top.candidate, 0);
        mouse.menu_top.candidate = 2;
        mouse.menu_top.retrying_hit = true;
        refresh_hover(&mut mouse, 13);
        assert_eq!(mouse.menu_top.candidate, 2, "a slow hit query must finish before starting another");
    }

    #[test]
    fn placed_scripted_text_omits_the_same_colour_offset_copy() {
        let mut system = System::new(crate::Config::default());
        for placed in [true, false] {
            for pc in FONT_CALL {
                let mut mouse = shown(18);
                if placed {
                    mouse.menu_top.draw_order = vec![0]; // Autofill Powers.
                    mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(0), moved: Vec::new() });
                }
                system.aim_mouse = Some(mouse);
                // hooked in the call's callee: a skipped call returns at once
                system.cpu.regs[14] = pc + 4;
                system.cpu.regs[15] = FONT_DRAW;
                font_draw(&mut system);
                assert_eq!(system.cpu.regs[15], if placed && pc == 0x00A36F74 { pc + 4 } else { FONT_DRAW },
                    "only the placed bold copy is omitted; native text and outlines keep their passes");
            }
        }
        for (layer, skip_offset) in [(CHAPTER_TITLE, true), (CHAPTER_LABEL, true), (CHAPTER_STATS, false),
            (CHAPTER_PICTURE, false), (CHAPTER_BAND, false), (CHAPTER_BOARD, false)] {
            for drawing in [None, Some(Drawing::MenuTop(0)), Some(Drawing::Viewport(TOP_TEXT))] {
                let mut mouse = shown(1);
                mouse.menus_on_top = drawing.is_some();
                mouse.menu_top.draw_order = vec![layer];
                if let Some(drawing) = drawing {
                    let saved = |drawing| Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing, moved: Vec::new() };
                    if drawing == Drawing::Viewport(TOP_TEXT) {
                        mouse.menu_top.text_parent = Some(Box::new(saved(Drawing::MenuTop(0))));
                    }
                    mouse.saved = Some(saved(drawing));
                }
                system.aim_mouse = Some(mouse);
                for pc in FONT_CALL {
                    system.cpu.regs[14] = pc + 4;
                    system.cpu.regs[15] = FONT_DRAW;
                    font_draw(&mut system);
                    let expected = if drawing.is_some() && skip_offset && pc == 0x00A36F74 { pc + 4 } else { FONT_DRAW };
                    assert_eq!(system.cpu.regs[15], expected, "Chapter Select layer {layer}, replay {drawing:?}, call {pc:#x}");
                }
            }
        }
        // the callee's other callers are not the menus' words
        system.cpu.regs[14] = 0x00A36F78 + 0x100;
        system.cpu.regs[15] = FONT_DRAW;
        font_draw(&mut system);
        assert_eq!(system.cpu.regs[15], FONT_DRAW);
    }

    #[test]
    fn unfinished_screens_and_their_dialogs_use_native_screens_outside_the_editor() {
        let mut system = System::new(crate::Config::default());
        let base = 0x14000000;
        let slot_page = MENU_SLOT & !0xFFF;
        use crate::memory::{MemoryState, Permission};
        system.memory.map(base, 0x20000000, 0x4000, Permission::RW, MemoryState::Private);
        system.memory.map(slot_page, 0x20004000, 0x1000, Permission::RW, MemoryState::Private);
        let (holder, body, top, bottom, current) = (base, base + 0x100, base + 0x1000, base + 0x1100, base + 0x1200);
        for (at, value) in [(MENU_SLOT, holder), (holder, MENU_HOLDER), (holder + 0xC, body), (body, MENU_BODY),
            (bottom, BOTTOM_SCENE), (top + 0x40, current), (bottom + 0x40, current)] {
            system.memory.write_bytes(at, &value.to_le_bytes());
        }
        system.aim_mouse = Some(AimMouse { bottom_scene: Some(bottom), ..AimMouse::default() });
        let unfinished = [14, 12, 37, 26, 18, 43, 42, 13];
        for editor in [false, true] {
            system.aim_mouse.as_mut().unwrap().native_unfinished_menus = !editor;
            for id in unfinished.into_iter().chain([1, 3, 11, 16]) {
                system.memory.write_bytes(body + 0x72C, &[id]);
                let native = !editor && unfinished.contains(&id);
                assert_eq!(scripted_layout_fallback(&mut system), native, "MENUID {id}, editor {editor}");
                // A choice box's update can be the newest one, but its MENUID still belongs to its host.
                system.aim_mouse.as_mut().unwrap().menu_screen = Some((CHOICE_BOX, base, system.frames));
                assert_eq!(scene(&mut system, top).is_none(), native, "choice box on MENUID {id}, editor {editor}");
            }
        }
    }

    /// the Weapons card is drawn through a view twice the bottom screen's:
    /// its words are told from the others' by where they are on the screen
    /// itself, and are drawn at half size to come out as they were.
    #[test]
    fn a_whole_cards_words_keep_their_size_and_leave_the_others_out() {
        let mut system = System::new(crate::Config::default());
        let at = 0x14000000;
        system.memory.map(at, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.cpu.regs[0] = at;
        let mut mouse = shown(14);
        mouse.menu_top.active = Some((14, 0, 0, false));
        let card = mouse.menu_top.parts.iter().position(|part| part.model == Some("MenEquipBt0001")).unwrap();
        mouse.menu_top.draw_order = vec![card];
        mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(2), moved: Vec::new() });
        system.aim_mouse = Some(mouse);
        // the card's name, and a word under the card, as the view shows them
        for (point, drawn) in [([175.0f32, 71.0f32], true), ([200.0, 170.0], false)] {
            let words = [8.0, 6.0, point[0], point[1]];
            for (index, value) in words.into_iter().enumerate() { system.memory.write_bytes(at + 0x24 + index as u32 * 4, &value.to_le_bytes()); }
            let read = |system: &mut System| std::array::from_fn::<f32, 4, _>(|index| f32::from_bits(read_word(system, at + 0x24 + index as u32 * 4)));
            system.cpu.regs[15] = 0x00A36FA4;
            font(&mut system);
            assert_eq!(system.cpu.regs[15] == 0x00A36FA4, drawn, "{point:?}");
            assert_eq!(read(&mut system), if drawn { [4.0, 3.0, point[0], point[1]] } else { words });
            font_done(&mut system);
            assert_eq!(read(&mut system), words);
        }
    }

    /// a layer's art is where its shown meshes land in its box: a node of
    /// another layer, a hidden one and the box around it take no part.
    #[test]
    fn a_layers_art_is_where_its_own_shown_meshes_draw() {
        let screen = (0..ScreenTransform::scripted_len())
            .find(|&index| top_layers(index).iter().any(|&(name, owner, _)| (name, owner) == ("Category emblem", "MenEquipUp0121"))).unwrap();
        let mut system = System::new(crate::Config::default());
        let base = 0x14000000;
        system.memory.map(base, 0x20000000, 0x10000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let (bottom, scene, camera, layers, list, model, cmdl, skeleton) =
            (base, base + 0x200, base + 0x800, base + 0x1000, base + 0x4000, base + 0x5000, base + 0x6000, base + 0x5800);
        let (dictionary, flags, world, table, shapes) = (cmdl + 0x200, base + 0x5600, base + 0x5900, cmdl + 0x400, cmdl + 0x500);
        let word = |system: &mut System, at: u32, value: u32| system.memory.write_bytes(at, &value.to_le_bytes());
        for (at, value) in [(bottom + 0x40, scene), (scene + SCENE_CAMERAS, camera), (scene + SCENE_LAYERS, layers),
            (layers + 11 * LAYER_SIZE + 4, list), (list + 0x18, list + 0x100), (list + 0x1C, list + 0x104), (list + 0x100, model),
            (model + 8, cmdl), (cmdl + 4, u32::from_le_bytes(*b"CMDL")), (cmdl + 0xC, 0x100),
            (model + MODEL_NODES, flags), (model + MODEL_NODES + 4, flags + 24), (model + MODEL_SKELETON, skeleton), (skeleton + SKELETON_WORLD, world),
            (cmdl + 0xD0, dictionary - cmdl - 0xD0), (dictionary + 8, 3),
            (cmdl + 0xB4, 3), (cmdl + 0xB8, table - cmdl - 0xB8), (cmdl + 0xC4, 3), (cmdl + 0xC8, shapes - cmdl - 0xC8)] {
            word(&mut system, at, value);
        }
        system.memory.write_bytes(cmdl + 0x10C, b"MenEquipUp0121\0");
        // the camera looks at the 400 by 240 plane itself, turned as the game's
        for (row, column, value) in [(0, 1, 1.0 / 120.0f32), (1, 0, -1.0 / 200.0), (3, 3, 1.0)] {
            word(&mut system, camera + 0x6C + (row * 4 + column) * 4, value.to_bits());
        }
        for axis in 0..3 {
            word(&mut system, camera + 0x3C + axis * 20, 1.0f32.to_bits());
            word(&mut system, world + axis * 20, 1.0f32.to_bits());
        }
        // the emblem, another layer's weapon and a hidden emblem node: middle and size
        for (node, name, shown, [x, y, width, height]) in [(0u32, &b"NN_U0000\0"[..], 1, [100.0f32, 60.0, 40.0, 20.0]),
            (1, b"NN_U0001\0", 1, [0.0, 0.0, 400.0, 240.0]), (2, b"NN_U0000\0", 0, [-100.0, 0.0, 10.0, 10.0])] {
            let (entry, text, mesh, shape) = (dictionary + 0x24 + node * 0x10, cmdl + 0x300 + node * 0x10, cmdl + 0x600 + node * 0x40, cmdl + 0x800 + node * 0x100);
            system.memory.write_bytes(text, name);
            for (at, value) in [(entry, text - entry), (flags + node * 8 + 4, shown), (table + node * 4, mesh - table - node * 4),
                (shapes + node * 4, shape - shapes - node * 4), (mesh + 0x18, node), (mesh + 0x24, node << 16 | 1),
                (shape + 0x1C, 0x64), (shape + 0x30, 0x10), (shape + 0x40, 0x10), (shape + 0x50, 1), (shape + 0x54, 0x8)] {
                word(&mut system, at, value);
            }
            let obb = shape + 0x80;
            for (at, value) in [(4, x), (8, y), (0x10, 1.0), (0x20, 1.0), (0x30, 1.0), (0x34, width), (0x38, height)] { word(&mut system, obb + at, value.to_bits()); }
        }
        let mut mouse = shown(screen);
        mouse.bottom_scene = Some(bottom);
        let at = mouse.menu_top.parts.iter().position(|part| part.model == Some("Category emblem")).unwrap();
        // the whole screen at half size, past a box that ends sooner, then
        // past the window's edge
        for (place, art) in [(Placement { from: [0.0, 0.0, 400.0, 240.0], to: [10.0, 20.0, 200.0, 120.0] }, Some([150.0, 45.0, 20.0, 10.0])),
            (Placement { from: [200.0, 0.0, 90.0, 60.0], to: [0.0, 0.0, 90.0, 60.0] }, Some([80.0, 50.0, 40.0, 20.0])),
            (Placement { from: [0.0, 0.0, 400.0, 240.0], to: [110.0, 0.0, 400.0, 240.0] }, Some([390.0, 50.0, 10.0, 20.0])),
            (Placement { from: [0.0, 0.0, 400.0, 240.0], to: [200.0, 0.0, 400.0, 240.0] }, None)] {
            mouse.menu_top.parts[at].place = place;
            system.aim_mouse = Some(mouse);
            let arts = art_rects(&mut system);
            let near = |got: [f32; 4], want: [f32; 4]| got.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.01);
            assert!(match (arts[at], art) { (Some(got), Some(want)) => near(got, want), (got, want) => got == want }, "{:?}, not {art:?}", arts[at]);
            mouse = system.aim_mouse.take().unwrap();
        }
    }

    #[test]
    fn solo_entrance_detects_the_bag_before_bottom_controls_load() {
        let mut system = System::new(crate::Config::default());
        let base = 0x14000000;
        system.memory.map(base, 0x20000000, 0x10000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let (top, bottom, current, layers, list, model, cmdl) =
            (base, base + 0x100, base + 0x200, base + 0x1000, base + 0x4000, base + 0x5000, base + 0x6000);
        for (at, value) in [(bottom, BOTTOM_SCENE), (top + 0x40, current), (bottom + 0x40, current),
            (current + SCENE_LAYERS, layers), (layers + 12 * LAYER_SIZE + 4, list),
            (list + 0x18, list + 0x100), (list + 0x1C, list + 0x104), (list + 0x100, model),
            (model + 8, cmdl), (cmdl + 4, u32::from_le_bytes(*b"CMDL")), (cmdl + 0xC, 0x100)] {
            system.memory.write_bytes(at, &value.to_le_bytes());
        }
        system.memory.write_bytes(cmdl + 0x10C, b"MenCmnUpHeart0000\0");
        let mut mouse = AimMouse { menus_on_top: true, bottom_scene: Some(bottom), ..AimMouse::default() };
        mouse.menu_screen = None;
        system.aim_mouse = Some(mouse);
        assert_eq!(scene(&mut system, top).map(|s| s.0), Some(12));
        let mouse = system.aim_mouse.as_mut().unwrap();
        mouse.menu_top.active = Some((12, 0, current, false));
        mouse.menu_top.native.push((base, vec![0; 4]));
        system.cpu.regs[1] = 0xC;
        assert!(text(&mut system, TOP_TEXT));
        assert_eq!(system.cpu.regs[15], TOP_TEXT_DRAWN, "entrance must suppress the native count");
        system.aim_mouse.as_mut().unwrap().menu_screen = Some((2, base, 0));
        system.memory.write_bytes(base + 0x8000, &[b'3', 0, b'3', 0, b'9', 0, b'0', 0]);
        system.cpu.regs[1] = base + 0x8000;
        system.cpu.regs[2] = 4;
        system.cpu.regs[15] = 0x00A36FA4;
        font(&mut system);
        assert_eq!(system.cpu.regs[15], 0x00A36FA8, "the previous Screen's input owner must not leak the count");
    }

    #[test]
    fn menuids_name_their_screen_unless_shared() {
        assert_eq!(screen_of(3), Some(12), "MENUID_HOME is the Solo hub");
        assert_eq!(screen_of(1), Some(1));
        assert_eq!(screen_of(44), None, "both Idol Tosses show under 44");
        assert_eq!(screen_of(5), None, "the Cauldron has no scripted Screen");
        assert!(menus_of(11).is_empty(), "the SpotPass dialog shows under its parent");
        for index in 0..ScreenTransform::scripted_len() {
            assert_eq!(SCREEN_MENUS[index].0, index, "the table is in Screen order");
        }
    }

    #[test]
    fn compact_heart_count_omits_the_offset_duplicate_pass() {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x14000000, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.memory.write_bytes(0x14000000, &[b'4', 0, b'9', 0, b'7', 0, b'8', 0]);
        let mut mouse = shown(12);
        mouse.menu_top.drawing_text = true;
        system.aim_mouse = Some(mouse);
        system.cpu.regs[1] = 0x14000000;
        system.cpu.regs[2] = 4;
        system.cpu.regs[15] = 0x00A36F74;
        font(&mut system);
        assert_eq!(system.cpu.regs[15], 0x00A36F78);
        assert!(system.aim_mouse.as_ref().unwrap().menu_top.font_back.is_none());
        system.aim_mouse.as_mut().unwrap().menu_top.drawing_text = false;
        system.cpu.regs[15] = 0x00A36FA4;
        font(&mut system);
        assert_eq!(system.cpu.regs[15], 0x00A36FA8, "native and hint passes must omit the relocated count");
        system.aim_mouse.as_mut().unwrap().menu_top.drawing_text = false;
        system.aim_mouse.as_mut().unwrap().menus_on_top = false;
        system.cpu.regs[15] = 0x00A36F74;
        font(&mut system);
        assert_eq!(system.cpu.regs[15], 0x00A36F74, "native text keeps its effect");
    }

    fn shown(index: usize) -> AimMouse {
        let mut mouse = AimMouse { menus_on_top: true, menu_screen: Some((index, 0x14050000, 10)), ..AimMouse::default() };
        mouse.menu_top.parts = layout(index, 400.0).1;
        mouse.menu_top.drawn = Some((10, index, 0x14050000, 1.0));
        mouse
    }

    #[test]
    fn together_nearby_edges_keep_one_hover_and_click_target() {
        let mut mouse = shown(34);
        let parts = &mut mouse.menu_top.parts;
        parts.retain(|p| p.model == Some("MenOnlineTopBt0002"));
        parts[0].place.to = [210.0, 104.0, 180.0, 66.0];
        for (y, pressed) in [(105.0, false), (137.0, false), (168.0, true)] {
            assert_eq!(mouse.menus_top_touch(10, 315.0, y, pressed), Some((167.5, 146.0)));
        }
    }

    #[test]
    fn together_back_does_not_capture_a_press_on_gear() {
        let mut mouse = shown(34);
        let parts = &mut mouse.menu_top.parts;
        let gear = parts.iter().position(|p| p.model == Some("MenOnlineTopBt0003")).unwrap();
        let back = parts.iter().position(|p| p.model == Some("CmnBack0000")).unwrap();
        parts[gear].place.to = [280.0, 174.0, 110.0, 42.0];
        parts[back].place.to = [6.0, 182.0, 40.0, 34.0];
        mouse.menu_top.ordered = true;
        mouse.menu_top.layer_order = vec![gear, back];
        assert_eq!(mouse.menus_top_touch(10, 335.0, 195.0, true), Some((241.0, 210.0)));
        assert_eq!(mouse.menus_top_touch(10, 26.0, 199.0, false), Some((27.0, 219.0)));
    }

    #[test]
    fn projected_books_keep_only_their_own_name_and_shadow() {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x14000000, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.cpu.regs[0] = 0x14000000;
        for book in 0..3 {
            let mut mouse = shown(0);
            let p = mouse.menu_top.parts[book].place;
            mouse.saved = Some(Saved { regs: [0; 16], cpsr: system.cpu.cpsr, vfp: [0; 32], drawing: Drawing::MenuTop(book * 8 + 2), moved: Vec::new() });
            system.aim_mouse = Some(mouse);
            for (owner, x, y) in [(0, 50.0_f32, 120.0_f32), (1, 160.0, 120.0), (2, 270.0, 120.0), (3, 102.0, 207.0)] {
                for shadow in [0.0, 1.0] {
                    let anchor = [(p.to[0] + (x + shadow - p.from[0]) * p.to[2] / p.from[2]) * 320.0 / 400.0,
                        p.to[1] + (y + shadow - p.from[1]) * p.to[3] / p.from[3]];
                    system.memory.write_bytes(0x1400002C, &anchor[0].to_le_bytes());
                    system.memory.write_bytes(0x14000030, &anchor[1].to_le_bytes());
                    system.cpu.regs[15] = 0x00A36FA4;
                    font(&mut system);
                    assert_eq!(system.cpu.regs[15], if owner == book { 0x00A36FA4 } else { 0x00A36FA8 });
                }
            }
        }
    }

    #[test]
    fn hiding_a_moved_control_removes_input_until_it_is_shown_again() {
        let mut mouse = shown(0);
        mouse.set_editor_layer(0, [0.0, 0.0, 125.0, 190.0]);
        assert_eq!(mouse.menus_top_touch(11, 50.0, 80.0, false), Some((50.0, 80.0)));
        mouse.set_editor_layer_visible(0, false);
        assert_eq!(mouse.menus_top_touch(11, 50.0, 80.0, false), None);
        assert!(mouse.editor_navigation_controls().iter().all(|(index, _)| *index != 0));
        mouse.set_editor_layer_visible(0, true);
        assert_eq!(mouse.menus_top_touch(11, 50.0, 80.0, false), Some((50.0, 80.0)));
        assert!(mouse.editor_navigation_controls().iter().any(|(index, _)| *index == 0));
    }

    #[test]
    fn file_select_decoration_cannot_steal_moved_book_input_or_keep_a_stale_hover() {
        let mut mouse = shown(0);
        mouse.set_editor_layer(0, [20.0, 20.0, 125.0, 190.0]);
        for index in [5, 6, 7] {
            mouse.set_editor_layer(index, [0.0, 0.0, 400.0, 240.0]);
        }
        let pointer = mouse.menus_top_touch(11, 70.0, 120.0, false);
        assert_eq!(pointer, Some((50.0, 100.0)));
        mouse.menu_part = Some(Found { hash: FILE_PARTS[0], name: 0, element: 0, part: 0 });
        assert_eq!(mouse.menus_top_touch(11, 350.0, 220.0, false), None);
        assert_eq!(mouse.hovered_menu_part(), None);
    }

    #[test]
    fn turning_file_books_keep_input_outside_the_nominal_box() {
        let mut mouse = shown(0);
        mouse.set_editor_layer(2, [200.0, 20.0, 69.0, 102.0]);
        // Book III's turned cover reaches left of its original 205px box.
        let point = mouse.menu_top.parts[2].place.map_point([203.0, 85.0]);
        let native = mouse.menus_top_touch(11, point[0], point[1], false).unwrap();
        assert!((native.0 - 203.0).abs() < 0.001);
        assert!((native.1 - 85.0).abs() < 0.001);
        assert_eq!(mouse.menus_top_touch(11, 500.0, point[1], false), None);
    }

    /// every registered Scripted Menu's Layers have keys of their own, and
    /// a key finds its layer again; keys need numbering only where one
    /// mesh is cut into several Controls.
    #[test]
    fn layer_keys_are_unique_per_screen() {
        for screen in 0..scripted_screens() {
            let keys = scripted_layer_keys(screen);
            let parts = layout(screen, 400.0).1;
            assert_eq!(keys.len(), parts.len(), "{screen}");
            let unique: std::collections::HashSet<&String> = keys.iter().collect();
            assert_eq!(unique.len(), keys.len(), "Screen {screen} repeats a key: {keys:?}");
            for (index, key) in keys.iter().enumerate() {
                assert_eq!(scripted_layer_index(screen, key), Some(index), "{screen} {key}");
                // SpotPass's No and Yes and Birthday Entry's Controls are
                // cut from one mesh each, so their model repeats
                assert!(!key.contains('#') || [CHOICE_BOX, BIRTHDAY_ENTRY].contains(&screen), "Screen {screen}'s {key} needed numbering: {keys:?}");
            }
            assert_eq!(scripted_layer_roles(screen).len(), keys.len());
            let name = scripted_screen_name(screen).expect("a Scripted Menu has a name");
            assert_eq!(scripted_screen_named(name), Some(screen_of_row(screen)), "{name}");
        }
        // Chapter Select's Rows follow its own layers
        let layers = scripted_layer_keys(1).len();
        assert_eq!(scripted_layer_key(1, layers).as_deref(), Some("row"));
        assert_eq!(scripted_layer_key(1, layers + 2).as_deref(), Some("row#3"));
        assert_eq!(scripted_layer_index(1, "row#3"), Some(layers + 2));
        assert_eq!(scripted_layer_index(2, "row"), None);
    }

    /// prints every Scripted Menu's keys and Roles, for review.
    #[test]
    #[ignore]
    fn print_layer_keys() {
        for screen in 0..scripted_screens() {
            println!("{}", scripted_screen_name(screen).unwrap());
            for (key, role) in scripted_layer_keys(screen).iter().zip(scripted_layer_roles(screen)) {
                println!("    {key}  {role:?}");
            }
            for (piece, parent) in scripted_split_layers(screen) { println!("split\t{}\t{piece}\t{parent}", scripted_screen_name(screen).unwrap()); }
        }
    }

    #[test]
    fn editor_moves_a_scripted_layer() {
        let mut mouse = shown(13);
        mouse.menu_top.active = Some((13, 0x1405_0000, 0, false));
        let before = mouse.editor_layers();
        assert!(!before.is_empty());
        let mut moved = before[0].1;
        moved[0] += 7.0;
        mouse.set_editor_layer(0, moved);
        assert_eq!(mouse.editor_layers()[0].1, moved);
        let overrides = mouse.editor_overrides();
        let [(screen, part, rule)] = overrides[..] else { panic!("one edit: {overrides:?}") };
        assert_eq!((screen, part), (13, 0));
        assert!(rule.resolve(400.0 * mouse.widen).iter().zip(moved).all(|(a, b)| (a - b).abs() < 0.01));
    }

    #[test]
    fn loading_state_keeps_host_layout_but_clears_recorded_screen() {
        let mut mouse = shown(13);
        let moved = [23.0, 42.0, 150.0, 80.0];
        mouse.set_editor_layer(0, moved);
        mouse.reset_menu_after_load();
        let kept: Vec<_> = mouse.editor_overrides().into_iter().map(|(screen, part, rule)| (screen, part, rule.resolve(400.0 * mouse.widen))).collect();
        assert_eq!(kept.len(), 1);
        assert!(kept[0].2.iter().zip(moved).all(|(a, b)| (a - b).abs() < 0.01) && kept[0].0 == 13 && kept[0].1 == 0);
        assert!(mouse.editor_layers().is_empty());
        assert!(mouse.menu_screen.is_none());
        assert!(mouse.menu_top.drawn.is_none());
    }

    #[test]
    fn only_visible_controls_take_input_and_drags_keep_their_transform() {
        let mut mouse = shown(18);
        let part = mouse.menu_top.parts.iter().find(|part| !part.top).unwrap().place;
        let top = mapped([120.0, 80.0], part.from, part.to);
        let pointer = mouse.menus_top_touch(11, top.0, top.1, true).unwrap();
        assert!((pointer.0 - 120.0).abs() < 0.001 && (pointer.1 - 80.0).abs() < 0.001);
        assert_eq!(mouse.menus_top_touch(11, -10.0, -10.0, true), Some((0.0, 0.0)));
        assert_eq!(mouse.menus_top_touch(11, -10.0, -10.0, false), None);
        assert_eq!(mouse.menus_top_touch(11, top.0, top.1, false), Some(pointer));
        assert_eq!(mouse.menus_top_touch(11, f32::NAN, 90.0, false), None);
        assert_eq!(mouse.menus_top_touch(11, 200.0, 0.0, false), None, "preview has no controls");
        assert_eq!(mouse.menus_top_touch(20, top.0, top.1, false), None);
        mouse.widen = 1.2;
        assert!(!mouse.menus_on_top_shown(11));
        mouse.widen = 1.0;
        mouse.menu_screen = Some((11, 0x14060000, 11));
        assert!(!mouse.menus_on_top_shown(11), "a dialog invalidates the previous menu's hit map");
    }

    #[test]
    fn exact_native_pixels_survive_frontend_round_trips() {
        let mut mouse = shown(19);
        mouse.widen = 16.0 / 9.0 / (5.0 / 3.0);
        mouse.menu_top.parts = layout(19, 400.0 * mouse.widen).1;
        mouse.menu_top.drawn.as_mut().unwrap().3 = mouse.widen;
        // Every row pixel of the weapon list Control, the densest target.
        for y in 22..152 {
            let (x, top_y) = mouse.menus_top_point(11, 36.0, y as f32, None).unwrap();
            assert_eq!(mouse.menus_top_touch(11, x, top_y, false), Some((36.0, y as f32)));
        }
    }

    #[test]
    fn held_drag_keeps_initial_pixel_through_a_slow_render_poll() {
        let mut mouse = shown(19);
        mouse.menu_top.duration = 6;
        mouse.menu_button_down = true;
        mouse.pointer = Some((36.0, 84.0));
        mouse.menu_press = Some(MenuPress { pointer: (12.0, 60.0), object: 0x14050000, since: 10, dragging: Some(10), eighth: false });
        assert_eq!(mouse.menu_touch(18, true), Some((12.0, 60.0)));
        assert_eq!(mouse.menu_touch(19, true), Some((36.0, 84.0)));
    }

    #[test]
    fn state_load_discards_menu_pointers_but_keeps_settings() {
        let mut mouse = shown(12);
        mouse.menu_top.grab = Some(1);
        mouse.menu_click = true;
        mouse.pointer = Some((100.0, 100.0));
        mouse.reset_menu_after_load();
        assert!(mouse.menus_on_top);
        assert!(mouse.menu_top.parts.is_empty());
        assert!(mouse.menu_screen.is_none() && mouse.pointer.is_none());
        assert!(!mouse.menu_click && !mouse.menus_on_top_shown(11));
    }

    #[test]
    fn a_load_cancels_a_held_touch_until_release() {
        let mut mouse = shown(18);
        mouse.menu_button_down = true;
        mouse.reset_menu_after_load();
        mouse.hover(Some((100.0, 100.0)));
        assert_eq!(mouse.menu_touch(11, true), None);
        assert_eq!(mouse.menu_touch(12, false), None);
        assert_eq!(mouse.menu_touch(13, true), Some((100.0, 100.0)));
    }

    #[test]
    fn foreground_materials_restore_originals_and_animated_copies() {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x14000000, 0x20000000, 0x10000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let (model, list, runtime, original, animated) = (0x14000000, 0x14000200, 0x14000300, 0x14001000, 0x14002000);
        for (at, value) in [(model + 0x164, list), (model + 0x168, list + 4), (list, runtime),
            (model, 0x00D14AF4), (runtime, 0x00D1510C), (runtime + 8, original), (runtime + 0x14, animated)] {
            system.memory.write_bytes(at, &u32::to_le_bytes(value));
        }
        for material in [original, animated] {
            for (offset, value) in [(4, u32::from_le_bytes(*b"MTOB")), (0x118, 1), (0x11C, 0x41), (0x120, 0x00010107)] {
                system.memory.write_bytes(material + offset, &value.to_le_bytes());
            }
        }
        let mut moved = Vec::new();
        foreground_materials(&mut system, model, &mut moved);
        for material in [original, animated] {
            assert_eq!(read_word(&mut system, material + 0x118), 0);
            assert_eq!(read_word(&mut system, material + 0x11C), 0x40);
        }
        put_back(&mut system, &moved);
        for material in [original, animated] {
            assert_eq!(read_word(&mut system, material + 0x118), 1);
            assert_eq!(read_word(&mut system, material + 0x11C), 0x41);
        }
    }

    /// The Offering's dial hides its silhouette behind the reels by depth;
    /// flattened, the silhouette draws over them and the numbers vanish.
    #[test]
    fn the_offering_dial_keeps_its_depth() {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x14000000, 0x20000000, 0x10000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let (model, list, runtime, original, cmdl) = (0x14000000, 0x14000200, 0x14000300, 0x14001000, 0x14003000);
        for (at, value) in [(model + 8, cmdl), (cmdl + 4, u32::from_le_bytes(*b"CMDL")), (cmdl + 0xC, 0xF4),
            (model + 0x164, list), (model + 0x168, list + 4), (list, runtime),
            (model, 0x00D14AF4), (runtime, 0x00D1510C), (runtime + 8, original)] {
            system.memory.write_bytes(at, &u32::to_le_bytes(value));
        }
        system.memory.write_bytes(cmdl + 0x100, b"MenColGifBt0002\0");
        for (offset, value) in [(4, u32::from_le_bytes(*b"MTOB")), (0x118, 1), (0x11C, 0x41), (0x120, 0x00010107)] {
            system.memory.write_bytes(original + offset, &value.to_le_bytes());
        }
        let mut moved = Vec::new();
        foreground_materials(&mut system, model, &mut moved);
        assert_eq!(read_word(&mut system, original + 0x118), 1);
        assert_eq!(read_word(&mut system, original + 0x11C), 0x41);
        assert!(moved.is_empty());
    }

    #[test]
    fn input_lives_through_a_slow_render_but_expires_after_it() {
        let mut mouse = shown(18);
        mouse.menu_top.duration = 6;
        assert!(mouse.menus_on_top_shown(18));
        assert!(!mouse.menus_on_top_shown(20));
    }

    /// a title drawing every other refresh, as the pacer has it while it
    /// decides a picture in between, and the console's frame time.
    fn showing_a_picture_in_between(system: &mut System) -> std::time::Duration {
        use std::time::Duration;
        let frame = Duration::from_secs_f64(2.0 / 59.83);
        system.pacing.on = true;
        system.pacing.refreshes = 10;
        system.pacing.new_at = 9;
        system.pacing.between = true;
        system.pacing.older_host_time = Some(Duration::ZERO);
        system.pacing.newer_host_time = Some(frame);
        frame
    }

    /// every Scripted Menu's Hovers and clicks find the same Controls with
    /// High Refresh Mode on and off: the parts were seated on the newest
    /// real frame, and hit-testing never reads a picture in between.
    #[test]
    fn menu_hovers_and_clicks_read_the_same_real_placements_with_the_mode_on_and_off() {
        let mut off = System::new(crate::Config::default());
        let mut on = System::new(crate::Config::default());
        let frame = showing_a_picture_in_between(&mut on);
        assert_eq!(off.picture_kind_at_host_time(frame / 2), crate::PictureKind::Real);
        assert!(matches!(on.picture_kind_at_host_time(frame / 2), crate::PictureKind::InBetween(t) if (t - 0.5).abs() < 1e-5));

        let mut checked = 0;
        for index in 0..ScreenTransform::scripted_len() {
            off.aim_mouse = Some(shown(index));
            on.aim_mouse = Some(shown(index));
            let places: Vec<_> = {
                let menu = &on.aim_mouse.as_ref().unwrap().menu_top;
                menu.parts.iter()
                    .filter(|part| !part.top && menu.enabled(part) && part.model.and_then(button_hash).is_some())
                    .map(|part| part.place)
                    .collect()
            };
            for place in places {
                let top = place.map_point([place.from[0] + place.from[2] * 0.5, place.from[1] + place.from[3] * 0.5]);
                for pressed in [false, true] {
                    let off_hit = off.aim_mouse.as_mut().unwrap().menus_top_touch(11, top[0], top[1], pressed);
                    let on_hit = on.aim_mouse.as_mut().unwrap().menus_top_touch(11, top[0], top[1], pressed);
                    assert_eq!(on_hit, off_hit, "screen {index} at {top:?}, pressed {pressed}");
                    assert_eq!(
                        on.aim_mouse.as_ref().unwrap().menu_top.candidates,
                        off.aim_mouse.as_ref().unwrap().menu_top.candidates,
                        "screen {index} candidate Control at {top:?}",
                    );
                    assert!(off_hit.is_some(), "screen {index} has a Control at its part's centre");
                    checked += 1;
                }
            }
        }
        assert!(checked > 26, "every Scripted Menu with a Control was checked, {checked} hits");
    }
