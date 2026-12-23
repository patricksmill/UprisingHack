use super::*;

/// The model and nodes the harness draws alone in place of the leftover's.
static PROBE: std::sync::Mutex<Option<(String, Vec<String>)>> = std::sync::Mutex::new(None);

/// Draws only these nodes of a model where the leftover "Top screen" layer
/// is, whichever layer owns them, to see what each draws. For the harness.
pub fn probe_nodes(nodes: Option<(String, Vec<String>)>) {
    *PROBE.lock().unwrap() = nodes;
}

pub(super) fn prepare_controls(system: &mut System, object: u32, parts: &mut [Part], controls_more: bool, models: Option<&[(String, u32)]>) {
    let mouse = system.aim_mouse.as_ref().unwrap();
    let previous_offset = mouse.menu_top.controls_list.shown;
    let mut changed_page = false;
    if let Some(models) = models {
        // a menu without them (a Mod's, or with no art for the buttons)
        for part in parts.iter_mut() {
            if part.model.and_then(generated_row).is_some_and(|row| !models.iter().any(|(name, _)| name == row.model)) { part.visible = false; }
        }
        if object != 0 { generated_rows::submenus::draw(system, object, models, controls_more); }
        let outlined = if controls_more { read_word(system, object + BUTTONS_OUTLINED) } else { 0 };
        let mouse = system.aim_mouse.as_mut().unwrap();
        let page = ControlsPage::build(parts, &mouse.submenus, controls_more);
        if controls_more {
            mouse.menu_top.controls_list.place(parts, &page.models[..page.rows], outlined);
        }
        changed_page = mouse.menu_top.controls_page.models != page.models;
        mouse.menu_top.controls_page = page;
    }
    let mouse = system.aim_mouse.as_mut().unwrap();
    if !controls_more {
        mouse.menu_top.controls_list = ControlsList::default();
    }
    if changed_page || previous_offset != mouse.menu_top.controls_list.shown {
        // A native hit from the previous page can point below the screen
        // and override controller focus on Back. Re-map stationary hover
        // after scrolling, but let a new page pick its own initial focus.
        if changed_page { mouse.menu_top.pointer = None; }
        mouse.pointer = None;
        mouse.menu_part = None;
        mouse.menu_looked = None;
        mouse.menu_click = false;
        mouse.menu_press = None;
        mouse.menu_top.grab = None;
        mouse.menu_top.candidates.clear();
        mouse.menu_top.retrying_hit = false;
        mouse.menu_top.hit_frame = None;
    }
}

pub(super) fn bottom_slots(parts: &mut [Part], count: usize) {
    let pitch = 186.0 / count.max(3) as f32;
    for part in parts {
        part.place.to = part.place.from;
        if let Some(model) = part.model {
            if let Some(i) = CONTROLS_BUTTONS.iter().position(|&button| button == model) {
                let width = if count > 3 { 256.0 } else { 320.0 };
                part.place.to = [(320.0 - width) * 0.5, 12.0 + i as f32 * pitch, width, pitch];
            } else if MORE_CONTROLS_ROWS.contains(&model) {
                part.place.to[2] = 304.0;
            }
        }
    }
}

/// Keep the native background and replay just the Controls on the same
/// camera. Other dual-screen menus continue through the stock draw.
pub(crate) fn begin_bottom_controls(system: &mut System, bottom: u32) {
    let Some(mouse) = system.aim_mouse.as_ref() else { return };
    if mouse.menus_on_top || mouse.saved.is_some() { return; }
    let Some((5, object, seen)) = mouse.menu_screen else { return };
    if system.frames.saturating_sub(seen) > 3 || object == 0 || read_code(system, bottom) != BOTTOM_SCENE { return; }
    let models = bottom_models(system, bottom);
    if !models.iter().any(|(name, _)| generated_row(name).is_some()) { return; }
    let more = read_word(system, object + 0x11C) & 0x100 != 0;
    let mut parts = layout(5, 400.0).1;
    let count = CONTROLS_BUTTONS.iter().filter(|&&model| models.iter().any(|(name, _)| name == model)).count();
    bottom_slots(&mut parts, count);
    prepare_controls(system, object, &mut parts, more, Some(&models));
    let mut moved = Vec::new();
    // Bt0000 is the background. Only remove models that have a Placement.
    filter_models(system, bottom, false, false, &mut moved, |name|
        !parts.iter().any(|part| !part.top && part.model == Some(name) && button_hash(name).is_some()));
    let menu = &mut system.aim_mouse.as_mut().unwrap().menu_top;
    menu.parts = parts;
    menu.bottom_hidden = Some(moved);
    menu.bottom_controls = Some((system.frames, object));
    menu.drawn = None;
    menu.dialog = None;
    menu.dialog_owners.clear();
    menu.ordered = false;
}

pub(crate) fn draw_bottom_controls(system: &mut System) -> bool {
    let Some(mouse) = system.aim_mouse.as_mut() else { return false };
    let Some(bottom) = mouse.bottom_scene else { return false };
    let mut next = if let Some(moved) = mouse.menu_top.bottom_hidden.take() {
        put_back(system, &moved);
        0
    } else {
        let Some(saved) = mouse.saved.as_ref() else { return false };
        let Drawing::BottomControls(next) = saved.drawing else { return false };
        // The nested pass reaches this hook before its return. Skip its
        // 2D pass, then resume here on the outer stack.
        if system.cpu.regs[13] != saved.regs[13] {
            system.cpu.regs[15] = region::game(system, BOTTOM_SCENE_RETURN);
            return true;
        }
        let saved = mouse.saved.take().unwrap();
        system.cpu.regs = saved.regs;
        system.cpu.cpsr = saved.cpsr;
        system.cpu.vfp.regs = saved.vfp;
        put_back(system, &saved.moved);
        next
    };
    let scene = read_word(system, bottom + 0x40);
    let screen = read_word(system, bottom + 0x58);
    let camera = read_word(system, scene + SCENE_CAMERAS + screen * 4);
    loop {
        let menu = &system.aim_mouse.as_ref().unwrap().menu_top;
        let Some(part) = menu.parts.get(next) else { return false };
        next += 1;
        let Some(model) = part.model.filter(|name| name.starts_with("MenOptionControlBt")) else { continue };
        if part.top || !menu.enabled(part) { continue; }
        let Placement { from, to } = part.place;
        let mut moved = Vec::new();
        if filter_models(system, bottom, false, false, &mut moved, |name| name == model) == 0 {
            put_back(system, &moved);
            continue;
        }
        let (sx, sy) = (from[2] / to[2], from[3] / to[3]);
        let source = [from[0] - to[0] * sx, from[1] - to[1] * sy, 320.0 * sx, 240.0 * sy];
        crop_camera(system, camera, source, [320.0, 240.0], false, &mut moved);
        call_here(system, BOTTOM_SCENE_DRAW, bottom, scene, Drawing::BottomControls(next), moved);
        return true;
    }
}

pub(super) fn scene(system: &mut System, top: u32) -> Option<(usize, u32, u32, bool)> {
    let mouse = system.aim_mouse.as_ref()?;
    if !mouse.menus_on_top || mouse.cauldron_shown(system.frames) { return None; }
    let bottom = mouse.bottom_scene?;
    let active = mouse.menu_screen.filter(|&(_, _, seen)| system.frames >= seen && system.frames <= seen + 3 + mouse.menu_top.duration);
    let last = mouse.menu_screen;
    let rendering = mouse.menu_top.active;
    let current = read_word(system, top + 0x40);
    if read_code(system, bottom) != BOTTOM_SCENE || current == 0 || read_word(system, bottom + 0x40) != current { return None; }
    if let Some((index, object, _, native)) = rendering.filter(|&(_, _, scene, _)| scene == current) { return Some((index, object, bottom, native)); }
    // The game's own MENUID changes before a menu's first drawn frame, while
    // the last Screen to take input can still be the one it left.
    let game = current_menu(system);
    if game.and_then(screen_of).is_some_and(|index| native_scripted_layout(system, index)) { return None; }
    let agrees = |index: usize| game.is_none_or(|id| menus_of(index).is_empty() || menus_of(index).contains(&id));
    if let Some((index, object, _)) = active.filter(|&(index, ..)| agrees(index)) {
        // the choice box draws as a Dialog over the Screen under it
        // (on screen or sliding in or out)
        if dialog_row(index) && super::scene_models(system).iter().any(|(_, _, name, _)| name == CHOICE_BOX_DIALOG.0) {
            if let Some((host, object)) = dialog_host(system) { return Some((host, object, bottom, false)); }
        }
        return Some((index, object, bottom, false));
    }
    if let Some(index) = game.and_then(screen_of) { return Some((index, 0, bottom, false)); }
    // Models are present during entrance and exit animations before the
    // corresponding input update runs. Draw their layout without enabling input.
    let layers = read_word(system, current + SCENE_LAYERS);
    let mut matched = None;
    let mut fallback = None;
    for layer in BOTTOM_LAYERS {
        let list = read_word(system, layers + layer * LAYER_SIZE + 4);
        if list == 0 { continue; }
        let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
        if end < start || end - start > 0x1000 { continue; }
        for at in (start..end).step_by(4) {
            let model = read_word(system, at);
            let name = model_name(system, model);
            let hub = if name.starts_with("MenSgHomeBt") { Some(12) }
                else if name.starts_with("MenTopBt") { Some(2) }
                else if name.starts_with("MenAlterBt") { Some(13) }
                else if name.starts_with("MenTrymissionBt") { Some(21) }
                else if name.starts_with("MenCollectionTopBt") { Some(24) }
                else if name.starts_with("MenOptionOtherCaptionBt") { Some(7) }
                else if name.starts_with("MenOptionOtherBt") { Some(4) }
                else if name.starts_with("MenOptionControlBt") { Some(5) }
                else if name.starts_with("MenOptionSoundBt") { Some(8) }
                else if name.starts_with("MenOptionNameBt") { Some(9) }
                else if name.starts_with("MenOptionCtlTpenBt") { Some(6) }
                else if name.starts_with("MenSelnameBt") { Some(10) }
                else if name.starts_with("MenSelfileBt") { Some(0) }
                else if name.starts_with("MenStageselectBt") { Some(1) }
                else if name.starts_with("MenEquipBt0001") { Some(14) }
                else if name.starts_with("MenEquipBt0211") { Some(18) }
                else if name.starts_with("MenEquipBt0120") { Some(19) }
                else if name.starts_with("MenEquipBt0102") { Some(20) }
                else if name.starts_with("MenOptionTopBt") { Some(3) }
                else if name.starts_with("MenColSdtstMusicBt") { Some(29) }
                else if name.starts_with("MenColGifBt") { Some(30) }
                else if name.starts_with("MenColRecordBt") { Some(31) }
                else if name.starts_with("MenContinueBt") { Some(32) }
                else if name.starts_with("MenOnlineTopBt") { Some(34) }
                else { None };
            if let Some(index) = hub {
                matched = Some(index);
                continue;
            }
            let kind = if name.starts_with("MenOption") { 0 }
                else if name.starts_with("MenColSdtstMusic") { 1 }
                else if name.starts_with("MenColVision") { 6 }
                else if name.starts_with("MenCol") { 2 }
                else if name.starts_with("MenEquipBt02") { 3 }
                else if name.starts_with("MenAltermix") { 4 }
                else if name.starts_with("MenStockroom") { 5 }
                else if name.starts_with("MenEquip") || name.starts_with("MenAlterbuy") || name.starts_with("MenAltersold") { 7 }
                else if name.starts_with("MenSel") || name.starts_with("MenStageselect") { 8 }
                else { continue };
            if let Some((index, object, _)) = last.filter(|&(index, _, _)| matches!((kind, index),
                (3, 19) | (4, 17) | (5, 23) | (6, IDOL_TOSS_SCREEN) | (7, 14..=20))) {
                fallback.get_or_insert((index, object, bottom, true));
            } else if kind == 6 {
                // Idol Toss draws before its input runs.
                fallback.get_or_insert((IDOL_TOSS_SCREEN, 0, bottom, false));
            } else {
                fallback.get_or_insert((ScreenTransform::scripted_len() + kind, current, bottom, true));
            }
        }
    }
    // Solo's bag loads before its bottom Controls during entry.
    if matched.is_none() && fallback.is_none() {
        for layer in 0..16 {
            let list = read_word(system, layers + layer * LAYER_SIZE + 4);
            if list == 0 { continue; }
            let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
            if end < start || end - start > 0x1000 { continue; }
            if (start..end).step_by(4).any(|at| {
                let model = read_word(system, at);
                model_name(system, model) == "MenCmnUpHeart0000"
            }) {
                matched = (0..ScreenTransform::scripted_len()).find(|&index| ScreenTransform::scripted(index).layout.heart());
                break;
            }
        }
    }
    matched.map(|index| (index, 0, bottom, false)).or(fallback)
}

pub(crate) fn begin(system: &mut System) -> bool {
    if let Some(back) = system.aim_mouse.as_mut().and_then(|mouse| mouse.saved.take_if(|saved| saved.drawing == Drawing::MenuClip(START))) {
        system.cpu.regs = back.regs;
        system.cpu.cpsr = back.cpsr;
        system.cpu.vfp.regs = back.vfp;
        return true;
    }
    let top = system.cpu.regs[4];
    let Some((index, object, bottom, native_touch)) = scene(system, top)
        .filter(|&(index, ..)| !native_scripted_layout(system, index)) else {
        if let Some(mouse) = system.aim_mouse.as_mut().filter(|mouse| mouse.saved.is_none()) { mouse.menu_top.drawn = None; }
        return false;
    };
    let current = read_word(system, top + 0x40);
    let controls_more = index == 5 && read_word(system, object + 0x11C) & 0x100 != 0;
    let fuse_phase = if index < ScreenTransform::scripted_len()
        && ScreenTransform::scripted(index).id == super::screen_transform::Screen::ArmoryFuseWeapons
        && object != 0 { read_word(system, object + FUSE_PHASE) } else { 0 };
    let idol_revealing = index < ScreenTransform::scripted_len()
        && matches!(ScreenTransform::scripted(index).layout, LayoutKind::Idol)
        && idol_revealing(system, object);
    // the choice box over the Screen under it (whichever class opened it),
    // or the Screen's own popup
    let window = if dialog_row(index) { None } else {
        let choice = dialog_window(system, bottom, CHOICE_BOX_DIALOG).map(|w| (CHOICE_BOX_DIALOG, w));
        choice
            .or_else(|| screen_dialogs(index).find_map(|source| Some((source, dialog_window(system, bottom, source)?))))
            .or_else(|| {
                // File Select's Delete Data chord bar (`MenSelfileBt0100`) sits on layer 0x10
                // while holding L on a populated book (`[object + 0x270] == 2`).
                (index == 0 && object != 0 && read_word(system, object + 0x270) == 2)
                    .then_some((("MenSelfileBt0100", &["BBG2"], Some(&["BBG2"])), [0.0, 176.0, 320.0, 48.0]))
            })
    };
    let chapter_select = chapter_select(index);
    let lens = if chapter_select { ListLens::of(system, bottom) } else { None };
    let chapters = lens.map_or_else(Vec::new, |lens| chapter_list(system, bottom, lens));
    let outlined = (chapter_select && object != 0).then(|| read_word(system, object + CHAPTER) + 1);
    log::debug!("menu begin index {index} dialog {window:?}");
    // the native fallback screens past the registry draw themselves and have
    // no Screen row to cap
    let screen = (index < ScreenTransform::scripted_len()).then(|| ScreenTransform::scripted(index).id);
    let mouse = system.aim_mouse.as_mut().unwrap();
    if mouse.saved.is_some() { return false; }
    if let Some(screen) = screen {
        mouse.transform.mark_active(screen, system.frames);
    }
    if mouse.menu_top.drawn.is_some_and(|(_, old, owner, widen)| old != index || owner != object || widen != mouse.widen) {
        mouse.cancel_menu_touch();
        mouse.menu_looked = None;
        mouse.menu_part = None;
        mouse.menu_top.pointer = None;
        mouse.menu_top.candidates.clear();
        mouse.menu_top.controls_list = ControlsList::default();
        mouse.menu_top.chapter_scroll = 0.0;
        mouse.menu_top.chapter_target = 0.0;
        mouse.menu_top.chapter_outlined = None;
    }
    let size = mouse.top_size();
    let (mut native, mut parts) = layout(index, size.width);
    if native.to == [0.0, 0.0, size.width, 240.0] {
        native.to = size.bounds();
    }
    let screen_edits = mouse.menu_top.edits.screen(index);
    seat_parts(index, mouse.top_size(), &mut parts, screen_edits);
    if let Some(edits) = screen_edits {
        for &part in &edits.hidden {
            if let Some(part) = parts.get_mut(part) { part.visible = false; }
        }
    }
    let models = (index == 5).then(|| bottom_models(system, bottom));
    prepare_controls(system, object, &mut parts, controls_more, models.as_deref());
    let mouse = system.aim_mouse.as_mut().unwrap();
    mouse.menu_top.bottom_controls = None;
    // The revealed idol's name bar draws with the counters but runs past
    // their 160-pixel source; widen the box at the same scale meanwhile.
    if idol_revealing {
        for part in parts.iter_mut().filter(|part| part.idol == Some(IdolGroup::Counters)) {
            part.place.to[2] *= IDOL_NAME_WIDTH / part.place.from[2];
            part.place.from[2] = IDOL_NAME_WIDTH;
        }
    }
    let hovered = mouse.hovered_chapter_row();
    let menu_top = &mut mouse.menu_top;
    menu_top.chapter_rows.clear();
    menu_top.chapter_lens = lens;
    if chapter_select {
        let width = 400.0 * mouse.widen;
        let count = chapters.len();
        let fit = chapter_slots(width, 0, 0.0).1;
        let last = count.saturating_sub(fit) as f32;
        // Keys pull the row to a newly outlined chapter; the wheel never
        // moves the Outline, so it may scroll it out of view. A chapter
        // outlined by hovering its Row stays where it is under the mouse.
        let entered = menu_top.chapter_outlined.is_none();
        if outlined != menu_top.chapter_outlined {
            menu_top.chapter_outlined = outlined;
            if let Some(row) = outlined.filter(|&number| hovered != Some(number))
                .and_then(|number| chapters.iter().position(|&(chapter, _)| chapter == number)) {
                let row = row as f32;
                if row < menu_top.chapter_target { menu_top.chapter_target = row; }
                if row + 1.0 > menu_top.chapter_target + fit as f32 { menu_top.chapter_target = row + 1.0 - fit as f32; }
            }
        }
        menu_top.chapter_target = menu_top.chapter_target.clamp(0.0, last);
        menu_top.chapter_scroll = if entered { menu_top.chapter_target } else { ease_scroll(menu_top.chapter_scroll, menu_top.chapter_target) };
        menu_top.chapter_span = (count, fit);
        for (row, mut to) in chapter_slots(width, count, menu_top.chapter_scroll).0 {
            to[1] -= size.bounds()[1];
            let (number, [x, y]) = chapters[row];
            let [w, h] = CHAPTER_ROW_SOURCE;
            let from = [x - w * 0.5, y - h * 0.5, w, h];
            parts.push(Part { visible: true, backdrop: false, chapter: true, dialog: false, idol: None, top: false, model: None, place: Placement { from, to } });
            menu_top.chapter_rows.push(number);
        }
    }
    // The game's own top drawing follows its editable backdrop layer.
    let backdrop = parts.iter().find(|part| part.backdrop).map(|part| (part.place.to, part.visible));
    if let Some((to, _)) = backdrop { native.to = to; }
    mouse.menu_top.idol_revealing = idol_revealing;
    mouse.menu_top.fuse_phase = fuse_phase;
    // the Dialog comes after the Screen's own layers, so their saved
    // indices hold
    let dialog = window.map(|((model, _, nodes), window)| {
        let (part, shown) = dialog_part(model, window, 400.0 * mouse.widen);
        parts.push(part);
        Dialog { model, nodes, part: parts.len() - 1, window, shown }
    });
    if mouse.menu_top.dialog.is_some() != dialog.is_some() { mouse.clear_menus_top_pointer(); }
    mouse.menu_top.dialog = dialog;
    // the Screen's own layer of the Dialog's model gives way to it, unless
    // it keeps the model's other nodes
    mouse.menu_top.dialog_owners = dialog.filter(|dialog| dialog.nodes.is_none()).map_or_else(Vec::new, |dialog| (0..dialog.part)
        .filter(|&at| part_model(index, &parts[at]) == Some(dialog.model)).collect());
    mouse.menu_top.active = Some((index, object, current, native_touch));
    mouse.menu_top.passthrough = native_touch;
    mouse.menu_top.started = system.frames;
    let saved_order = mouse.menu_top.edits.order(index).map(|order| order.to_vec());
    const FILE_SELECT_ORDER: [usize; 20] = [7, 8, 9, 10, 11, 12, 13, 14, 15, 6, 16, 17, 18, 19, 0, 1, 2, 3, 4, 5];
    let file_select = mouse.menu_top.file_select();
    let full: Vec<usize> = if file_select {
        // Background and information first; interactive Controls above them.
        FILE_SELECT_ORDER.into_iter().chain((0..parts.len()).filter(|index| !FILE_SELECT_ORDER.contains(index))).collect()
    } else {
        full_order(system, bottom, &parts, armory_board(index), index)
    };
    // The editor's saved order comes over the game's; a part it does not
    // name (new since it was saved) keeps its place after its neighbour.
    let mut layer_order = merge_order(&full, saved_order.as_deref());
    // a layer given the Background Role draws at the back of its Screen
    let mut backgrounds: Vec<usize> = system.aim_mouse.as_ref().unwrap().menu_top.edits.screen(index)
        .map_or_else(Vec::new, ScreenEdits::background_parts);
    if !backgrounds.is_empty() {
        // and takes along the pieces it was split with, so that one of them
        // edited alone does not go under the rest of its picture
        let families: Vec<&str> = backgrounds.iter().filter_map(|&at| split_from(index, parts.get(at)?.model)).collect();
        backgrounds.extend((0..parts.len()).filter(|&at| split_from(index, parts[at].model).is_some_and(|family| families.contains(&family))
            && part_role(index, at, &parts[at]) == Role::Background));
        let (back, front): (Vec<usize>, Vec<usize>) = layer_order.iter().partition(|part| backgrounds.contains(part));
        layer_order = back.into_iter().chain(front).collect();
    }
    // the Dialog is in front of everything
    if let Some(dialog) = system.aim_mouse.as_ref().unwrap().menu_top.dialog {
        layer_order.retain(|&part| part != dialog.part);
        layer_order.push(dialog.part);
    }
    let width = 400.0 * system.aim_mouse.as_ref().unwrap().widen;
    let menu_top = &mut system.aim_mouse.as_mut().unwrap().menu_top;
    let replay_details = !top_layers(index).is_empty();
    let order: Vec<usize> = layer_order.iter().copied().filter(|&at| {
        let part = &parts[at];
        menu_top.enabled(part) && !menu_top.dialog_owners.contains(&at) && if file_select { part.dialog || FILE_SELECT_ORDER.contains(&at) } else {
            // A texture layer draws through its owner's mesh, never by itself.
            drawable(part, replay_details) && texture_layer(index, part.model).is_none()
        }
    }).collect();
    // a tiled Background replays once per copy
    let (order, tile_places) = tile_order(width, order, menu_top.edits.screen(index));
    menu_top.parts = parts;
    menu_top.ordered = saved_order.is_some();
    menu_top.layer_order = layer_order;
    menu_top.draw_order = order;
    menu_top.batch_next = 0;
    menu_top.tile_places = tile_places;
    let idols_list = !bottom_layers(index).is_empty() && {
        let found = std::cell::Cell::new(false);
        filter_models(system, bottom, false, false, &mut Vec::new(), |name| { found.set(found.get() || name == "MenColViewlistBt0000"); true });
        found.get()
    };
    system.aim_mouse.as_mut().unwrap().menu_top.idols_list = idols_list;
    let mut moved = Vec::new();
    place_scene(system, top, top, native, true, false, &mut moved);
    if system.aim_mouse.as_ref().unwrap().menu_top.file_select() {
        file_models(system, top, None, &[], &mut moved);
    }
    if index == 12 { filter_models(system, top, true, false, &mut moved, |name| name != "MenCmnUpHeart0000"); }
    static TRACE_MODELS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let trace_models = *TRACE_MODELS.get_or_init(|| std::env::var_os("KIUTRACE_MENU_MODELS").is_some());
    if trace_models || !top_layers(index).is_empty() {
        // The split layers draw these nodes; the Details card keeps the rest.
        // KIUTRACE_MENU_MODELS logs every top-screen model and its nodes,
        // the input for splitting a new Details card.
        let scene = read_word(system, top + 0x40);
        let layers = read_word(system, scene + SCENE_LAYERS);
        for layer in 0..0x13 {
            let list = read_word(system, layers + layer * LAYER_SIZE + 4);
            if list == 0 { continue; }
            let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
            if end < start || end - start > 0x1000 { continue; }
            for at in (start..end).step_by(4) {
                let model = read_word(system, at);
                let name = model_name(system, model);
                if trace_models { log_model_nodes(system, layer, model, &name); }
                if layer >= 0x10 { continue; }
                if top_layers(index).is_empty() { continue; }
                show_parts(system, &mut moved, model, |node| top_layer(top_layers(index), &name, node).is_none());
            }
        }
    }
    if chapter_select { chapter_models(system, top, true, false, None, &mut moved); }
    place_textures(system, index, top);
    let mouse = system.aim_mouse.as_mut().unwrap();
    mouse.menu_top.native = moved;
    // A hidden backdrop keeps the game's pass but clips all of it away.
    let clip = if !top_layers(index).is_empty() || backdrop.is_some_and(|(_, visible)| !visible) { Placement { from: native.from, to: [0.0; 4] } } else { native };
    mouse.menu_top.clip = Some((clip, true));
    set_clip(system, Drawing::MenuClip(START), Vec::new());
    true
}

pub(super) fn place_scene(system: &mut System, top: u32, drawing: u32, place: Placement, top_camera: bool, isolated: bool, moved: &mut Vec<(u32, Vec<u8>)>) {
    let scale = [place.to[2] / place.from[2], place.to[3] / place.from[3]];
    let size = [if top_camera { 400.0 } else { 320.0 }, 240.0];
    let full = if isolated { place.to } else { [place.to[0] - place.from[0] * scale[0], place.to[1] - place.from[1] * scale[1], size[0] * scale[0], size[1] * scale[1]] };
    let viewport = viewport_bytes(system, top, full);
    change(system, moved, drawing + 0x44, &viewport);
    let scene = read_word(system, drawing + 0x40);
    let screen = read_word(system, drawing + 0x58);
    let camera = read_word(system, scene + SCENE_CAMERAS + screen * 4);
    crop_camera(system, camera, if isolated { place.from } else { [0.0, 0.0, size[0], size[1]] }, size, top_camera, moved);
}

pub(super) fn filter_models(system: &mut System, drawing: u32, top: bool, foreground: bool, moved: &mut Vec<(u32, Vec<u8>)>, keep: impl Fn(&str) -> bool) -> usize {
    let scene = read_word(system, drawing + 0x40);
    let layers = read_word(system, scene + SCENE_LAYERS);
    let mut total = 0;
    for layer in if top { 0..16 } else { BOTTOM_LAYERS } {
        let list = read_word(system, layers + layer * LAYER_SIZE + 4);
        if list == 0 { continue; }
        let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
        if end < start || end - start > 0x1000 { continue; }
        let models: Vec<u32> = (start..end).step_by(4).map(|at| read_word(system, at)).collect();
        let kept: Vec<u32> = models.iter().copied().filter(|&model| keep(&model_name(system, model))).collect();
        total += kept.len();
        if foreground { for &model in &kept { foreground_materials(system, model, moved); } }
        if kept.len() != models.len() {
            let bytes: Vec<u8> = kept.iter().flat_map(|model| model.to_le_bytes()).collect();
            change(system, moved, start, &bytes);
            change(system, moved, list + 0x1C, &(start + bytes.len() as u32).to_le_bytes());
        }
    }
    total
}

pub(super) fn same_placement(a: Placement, b: Placement) -> bool {
    a.from.iter().zip(b.from).all(|(x, y)| (x - y).abs() < 0.01)
        && a.to.iter().zip(b.to).all(|(x, y)| (x - y).abs() < 0.01)
}

pub(super) fn file_top_node(model: Option<&str>, node: &str) -> bool {
    match model {
        None => !node.starts_with("NN_U") && node != "fade" && !node.starts_with("RotObj"),
        Some("NN_U0000") => matches!(node, "NN_U0000" | "NN_U0001" | "NN_U0002" | "fade"),
        Some("NN_U0004") => matches!(node, "NN_U0004" | "NN_U0010"),
        Some(model) if word_layer(0, Some(model)) => false,
        Some(model) => node == model,
    }
}

// File Select's books are 3D meshes: keep their native depth and material
// ordering. The 2D foreground override flattens their covers behind other faces.
// Book meshes use the full shown viewport and a placed projection. Font
// ownership is checked in native coordinates, not projected coordinates.
pub(super) fn file_models(system: &mut System, drawing: u32, part: Option<&Part>, top_batch: &[&str], moved: &mut Vec<(u32, Vec<u8>)>) -> bool {
    let scene = read_word(system, drawing + 0x40);
    let layers = read_word(system, scene + SCENE_LAYERS);
    let mut kept_any = false;
    let range = if part.is_none_or(|p| p.top) { 0..16 } else { BOTTOM_LAYERS };
    for layer in range {
        let list = read_word(system, layers + layer * LAYER_SIZE + 4);
        if list == 0 { continue; }
        let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
        if end < start || end - start > 0x1000 { continue; }
        let models: Vec<u32> = (start..end).step_by(4).map(|at| read_word(system, at)).collect();
        let kept: Vec<u32> = models.iter().copied().filter(|&model| {
            let name = model_name(system, model);
            part.is_some_and(|part| if part.dialog {
                name == part.model.unwrap_or("MenCmnWindowBt0000")
            } else if part.top {
                name == "MenSelFileUp0001"
            } else { name == part.model.unwrap_or("MenDemoBt0000") })
        }).collect();
        if kept.len() != models.len() {
            let bytes: Vec<u8> = kept.iter().flat_map(|model| model.to_le_bytes()).collect();
            change(system, moved, start, &bytes);
            change(system, moved, list + 0x1C, &(start + bytes.len() as u32).to_le_bytes());
        }
        if let Some(part) = part {
            for &model in &kept {
                kept_any = true;
                // The upper model also contains the backdrop and corner artwork.
                show_nodes(system, moved, model, |node| if part.dialog {
                    part.model != Some("MenSelfileBt0100") || node == "BBG2"
                } else if part.top {
                    if !top_batch.is_empty() {
                        top_batch.iter().any(|&m| file_top_node(Some(m), node))
                    } else {
                        file_top_node(part.model, node)
                    }
                } else { !node.starts_with("RotObj") });
            }
        }
    }
    kept_any
}

/// What one Chapter Select Row draws: its chapter, the thumbnail's center
/// on the bottom screen, and whether the game outlines it.
#[derive(Clone, Copy)]
pub(super) struct RowDraw {
    chapter: u32,
    center: [f32; 2],
    outlined: bool,
    /// the List's camera as read before this drawing cropped it.
    lens: Option<ListLens>,
}

/// A model's world position (its 3x4 matrix's translation).
pub(super) const MODEL_WORLD: [u32; 3] = [0x98, 0xA8, 0xB8];

// Chapter scenery and information share a model. Select mesh nodes so
// the scenery can fill the screen while the complete information shrinks.
// On the bottom, a Row draws only its own chapter's thumbnail, laurel and,
// when outlined, the cursor: replaying the whole List in every Row runs
// out of the game's drawing buffer by the fourth. The controls draw the rest.
pub(super) fn chapter_models(system: &mut System, drawing: u32, top: bool, details: bool, row: Option<RowDraw>, moved: &mut Vec<(u32, Vec<u8>)>) {
    let scene = read_word(system, drawing + 0x40);
    let layers = read_word(system, scene + SCENE_LAYERS);
    let thumbnail = row.map(|row| format!("ML_B{:04}", row.chapter));
    for layer in if top { 0..16 } else { BOTTOM_LAYERS } {
        let list = read_word(system, layers + layer * LAYER_SIZE + 4);
        if list == 0 { continue; }
        let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
        if end < start || end - start > 0x1000 { continue; }
        for at in (start..end).step_by(4) {
            let model = read_word(system, at);
            let name = model_name(system, model);
            if std::env::var_os("KIUTRACE_MENU_MODELS").is_some() {
                log_model_nodes(system, layer, model, &name);
            }
            let selected = if top { name.starts_with("MenStageselectUp") } else if let Some(row) = row {
                match name.as_str() {
                    "MenStageselectBt0000" => true,
                    "MenStageselectBt0003" => row.outlined,
                    // one laurel per chapter, kept where its chapter is
                    "MenStageselectBt0004" => {
                        let at = MODEL_WORLD.map(|at| f32::from_bits(read_word(system, model + at)));
                        let [cx, cy] = row.lens.map_or([f32::NAN; 2], |lens| lens.pixel(at));
                        (cx - row.center[0]).abs() < 30.0 && (cy - row.center[1]).abs() < 30.0
                    }
                    _ => false,
                }
            } else { name == "MenStageselectBt9999" };
            if selected && (details || !top) { foreground_materials(system, model, moved); }
            show_nodes(system, moved, model, |node| selected && if top {
                let background = name == "MenStageselectUp0000" && node != "PN_U0002";
                background != details
            } else { name != "MenStageselectBt0000" || thumbnail.as_deref().is_some_and(|thumbnail| node.starts_with(thumbnail)) });
        }
    }
}

/// For the harness: every mesh node of a scene model, with whether it shows.
pub(super) fn log_model_nodes(system: &mut System, layer: u32, model: u32, name: &str) {
    let cmdl = read_word(system, model + 8);
    let dictionary = read_word(system, cmdl + 0xD0);
    let nodes = read_word(system, model + MODEL_NODES);
    let mut list = Vec::new();
    if dictionary != 0 && nodes != 0 {
        let dictionary = cmdl + 0xD0 + dictionary;
        let count = read_word(system, dictionary + 8).min(read_word(system, model + MODEL_NODES + 4).wrapping_sub(nodes) / 8);
        for node in 0..count {
            let at = dictionary + 0x24 + node * 0x10;
            let at = at.wrapping_add(read_word(system, at));
            let shown = read_word(system, nodes + node * 8 + 4) != 0;
            list.push(format!("{}{}", c_string(system, at), if shown { "" } else { " (hidden)" }));
        }
    }
    log::info!("model layer {layer:X} {model:08X} {name}: {}", list.join(", "));
    for (index, mesh) in super::model_meshes(system, model).into_iter().enumerate() {
        let (visible, node) = (read_word(system, mesh + 0x24) & 0xFF, read_word(system, mesh + 0x26) as i16);
        log::info!("  mesh {index} at {mesh:08X} visible {visible} node {node}");
    }
}

pub(super) fn foreground_materials(system: &mut System, model: u32, moved: &mut Vec<(u32, Vec<u8>)>) {
    if read_code(system, model) != 0x00D14AF4 { return; }
    if DEPTH_LAYERED.contains(&model_name(system, model).as_str()) { return; }
    let (start, end) = (read_word(system, model + 0x164), read_word(system, model + 0x168));
    if start == 0 || end < start || end - start > 128 * 4 || !system.memory.is_readable(start, end - start) { return; }
    for at in (start..end).step_by(4) {
        let material = read_word(system, at);
        if !system.memory.is_readable(material, 0x18) || read_code(system, material) != 0x00D1510C { continue; }
        // Animated material properties can come from either the original
        // MTOB or its runtime copy. Restore both after this replay.
        for offset in [8, 0x14] {
            let material = read_word(system, material + offset);
            if material == 0 || !system.memory.is_readable(material, 0x124) || read_word(system, material + 4) != u32::from_le_bytes(*b"MTOB")
                || read_word(system, material + 0x120) != 0x0001_0107 { continue; }
            change(system, moved, material + 0x118, &[0; 4]);
            let depth = read_word(system, material + 0x11C) & !1;
            change(system, moved, material + 0x11C, &depth.to_le_bytes());
        }
    }
}

pub(super) fn set_clip(system: &mut System, drawing: Drawing, moved: Vec<(u32, Vec<u8>)>) {
    let manager = read_fixed(system, VSYNC_MANAGER);
    let enabled = system.aim_mouse.as_ref().unwrap().menu_top.clip.is_some();
    call_here(system, SCISSOR, manager, u32::from(enabled), drawing, moved);
    let sp = system.cpu.regs[13] - 0x20;
    system.memory.write_bytes(sp, &[0; 16]);
    system.cpu.regs[2] = sp;
    system.cpu.regs[3] = 0;
    system.cpu.regs[13] = sp;
    // call_here executes the callee's first instruction immediately, so
    // injected calls do not visit its entry hook on the next step.
    if enabled { scissor(system); }
}

pub(crate) fn scissor(system: &mut System) {
    let Some(mouse) = system.aim_mouse.as_ref() else { return };
    let Some((place, _)) = mouse.menu_top.clip else { return };
    let text_clip = mouse.menu_top.text_parent.is_some();
    // A Row draws only its own chapter, so it needs no cut at all: not its
    // slot, which would crop its laurel and cursor, nor the native List
    // window, which hides a chapter the game scrolled off its screen.
    let row = matches!(drawing(system), Some(Drawing::MenuTop(step))
        if mouse.menu_top.part_index(step / 8).and_then(|index| mouse.menu_top.row_chapter(index)).is_some());
    let own = text_clip || matches!(drawing(system), Some(Drawing::MenuClip(_)))
        || matches!(drawing(system), Some(Drawing::MenuTop(step)) if step % 8 == 0);
    let at = system.cpu.regs[2];
    let mut old = [0; 16];
    system.memory.read_bytes(at, &mut old);
    // A layer showing part of a mesh is cut there, unless the whole mesh's
    // layers draw together.
    let cut = match drawing(system) {
        Some(Drawing::MenuTop(step)) => mouse.menu_top.part(step / 8).filter(|part| part.top && mouse.menu_top.batch_next <= step / 8 + 1)
            .and_then(|part| top_cut(mouse.menu_top.active?.0, part.model)),
        _ => None,
    };
    // An isolated hub model can animate outside its nominal hit box.
    // Only grouped lists/boards need their native scrolling clips.
    let isolated = if text_clip { !mouse.menu_top.drawing_text && mouse.menu_top.text_parent.as_ref().is_some_and(|saved| !matches!(saved.drawing, Drawing::MenuClip(_))) } else if mouse.menu_top.drawing_text { false } else if row { true } else { match drawing(system) {
        Some(Drawing::MenuTop(step)) => (!mouse.menu_top.file_select()
            || mouse.menu_top.part(step / 8).is_some_and(|part| part.file_book().is_some()))
            && mouse.menu_top.part(step / 8).is_some_and(|part| part.idol.is_some_and(IdolGroup::uncut)
                || part.model.is_some() && cut.is_none() && !mouse.menu_top.active.is_some_and(|(index, ..)| part_cut(index, part.model) && !whole_card(index, part.model))
                || mouse.menu_top.active.is_some_and(|(index, ..)| uncut_layer(index, part))),
        _ => false,
    } };
    // A padded replay installs its own text scissor without opting into
    // the heart counter's font scaling or changing the mesh transform.
    let menu = &mouse.menu_top;
    let padded = match (drawing(system), menu.text_parent.as_ref().map(|parent| parent.drawing)) {
        (Some(Drawing::Viewport(TOP_TEXT)), Some(Drawing::MenuTop(step))) => menu.padded_text(step),
        _ => None,
    };
    let mut rect = match padded {
        Some((rule, source)) => rule.text_clip(place.to, source, mouse.top_size().bounds()),
        None if isolated => mouse.top_size().bounds(),
        None => place.to,
    };
    if let Some(cut) = cut { rect = intersection(place.to_box(cut), mouse.top_size().bounds()).unwrap_or_default(); }
    if let Some(Drawing::MenuTop(step)) = drawing(system) {
        if let Some(part) = mouse.menu_top.part(step / 8).filter(|part| part.file_book().is_some()) {
            // The model also contains its open, upper-screen representation
            // far outside the native Board. Allow a whole book of animation
            // beyond each Board edge, but do not replay that other view.
            let [width, height] = [part.place.from[2], part.place.from[3]];
            let start = part.place.map_point([-width, -height]);
            let end = part.place.map_point([320.0 + width, 240.0 + height]);
            let right = (rect[0] + rect[2]).min(end[0]);
            let bottom = (rect[1] + rect[3]).min(end[1]);
            rect[0] = rect[0].max(start[0]);
            rect[1] = rect[1].max(start[1]);
            rect[2] = (right - rect[0]).max(0.0);
            rect[3] = (bottom - rect[1]).max(0.0);
        }
    }
    if !isolated && !own && system.cpu.regs[1] != 0 {
        let mut raw: Vec<f32> = old.as_chunks::<4>().0.iter().map(|word| i32::from_le_bytes(*word) as f32).collect();
        // The weapon list's window ends at its seventh Row, on the page bar's
        // edge: here it goes on to the end of the eighth (`weapon_rows`).
        let list = matches!(drawing(system), Some(Drawing::MenuTop(step))
            if mouse.menu_top.part(step / 8).is_some_and(|part| part.model == Some(WEAPON_LIST_ROWS)));
        if list && raw[0] == 240.0 - WEAPON_WINDOW_END {
            let more = EIGHTH_ROW;
            raw[0] -= more;
            raw[2] += more;
        }
        // Every part is drawn to the 400-wide top screen, bottom-screen ones
        // too, and the game counts its scissor from that screen's edge.
        let from = [400.0 - raw[1] - raw[3], 240.0 - raw[0] - raw[2]];
        let (x, y) = mapped(from, place.from, place.to);
        let end = [x + raw[3] * place.to[2] / place.from[2], y + raw[2] * place.to[3] / place.from[3]];
        rect[0] = rect[0].max(x);
        rect[1] = rect[1].max(y);
        rect[2] = (place.to[0] + place.to[2]).min(end[0]) - rect[0];
        rect[3] = (place.to[1] + place.to[3]).min(end[1]) - rect[1];
    }
    let rotated = |rect| {
        let [x, y, width, height] = mouse.top_size().guest_rect(rect);
        [240.0 - y - height, 400.0 - x - width, height.max(0.0), width.max(0.0)].map(|v| v.round() as i32)
    };
    let mut clip = rotated(rect);
    if let Some((rule, _)) = padded {
        // The guest counts from bottom right. Rounding origin and size
        // independently can trim the leftmost glyph when only the right
        // edge moves. Preserve each unedited edge of the original clip.
        let original = rotated(place.to);
        for (axis, limit) in [240, 400].into_iter().enumerate() {
            let end = original[axis] + original[axis + 2];
            let expanded = clip[axis] + clip[axis + 2];
            let start = if rule.clip_padding[3 - axis] > 0.0 { clip[axis].min(original[axis]) } else { original[axis] };
            let stop = if rule.clip_padding[1 - axis] > 0.0 { expanded.max(end) } else { end };
            clip[axis] = start.clamp(0, limit);
            clip[axis + 2] = stop.clamp(clip[axis], limit) - clip[axis];
        }
    }
    let bytes: Vec<u8> = clip.into_iter().flat_map(i32::to_le_bytes).collect();
    log::debug!("menu scissor {:?}, own {own}, rect {rect:?}, rotated {clip:?}", drawing(system));
    system.memory.write_bytes(at, &bytes);
    system.cpu.regs[1] = 1;
    system.cpu.regs[3] = 0;
    system.aim_mouse.as_mut().unwrap().menu_top.scissor_back = Some((at, old));
}

pub(crate) fn scissor_done(system: &mut System) {
    if let Some((at, old)) = system.aim_mouse.as_mut().and_then(|mouse| mouse.menu_top.scissor_back.take()) {
        system.memory.write_bytes(at, &old);
    }
}

pub(crate) fn text(system: &mut System, place: u32) -> bool {
    if drawing(system) == Some(Drawing::Viewport(place)) && system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menu_top.text_parent.is_some()) {
        let mouse = system.aim_mouse.as_mut().unwrap();
        let back = mouse.saved.take().unwrap();
        system.cpu.regs = back.regs;
        system.cpu.cpsr = back.cpsr;
        system.cpu.vfp.regs = back.vfp;
        mouse.saved = mouse.menu_top.text_parent.take().map(|saved| *saved)
            .filter(|saved| !matches!(saved.drawing, Drawing::MenuClip(_)));
        return true;
    }
    if place == TOP_TEXT && drawing(system).is_none()
        && system.aim_mouse.as_ref().is_some_and(|mouse| (mouse.menu_top.file_select()
            || mouse.menu_top.active.is_some_and(|(index, _, _, _)| chapter_select(index)))
            && !mouse.menu_top.native.is_empty()) {
        system.cpu.regs[15] = region::game(system, TOP_TEXT_DRAWN);
        return true;
    }
    // Chapter Select's scenery has no words: the Title draws them over it.
    if place == TOP_TEXT && matches!(drawing(system), Some(Drawing::MenuTop(step))
        if system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menu_top.chapter_top_layer(step / 8).is_some_and(chapter_scenery))) {
        system.cpu.regs[15] = region::game(system, TOP_TEXT_DRAWN);
        return true;
    }
    // Solo's heart count is text in layer C, separate from the bag mesh.
    // Both belong to the relocated bag, rather than the native scene.
    if place == TOP_TEXT && drawing(system).is_none()
        && system.cpu.regs[1] == 0xC
        && system.aim_mouse.as_ref().is_some_and(|mouse| !mouse.menu_top.native.is_empty() && mouse.menu_top.active.is_some_and(|(index, ..)| index < ScreenTransform::scripted_len() && ScreenTransform::scripted(index).layout.heart())) {
        system.cpu.regs[15] = region::game(system, TOP_TEXT_DRAWN);
        return true;
    }
    // Only the text pass excludes the old hint location. The background
    // keeps its full-screen viewport and clip throughout its mesh pass.
    let native_text = system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menu_top.active.is_some()
        && !mouse.menu_top.native.is_empty() && mouse.saved.is_none());
    if native_text {
        if place == TOP_TEXT && system.aim_mouse.as_ref().unwrap().menu_top.active.is_some_and(|(index, ..)| !top_layers(index).is_empty()) {
            // The Details card replays after the split artwork, so backgrounds cannot cover its words.
            system.cpu.regs[15] = region::game(system, TOP_TEXT_DRAWN);
            return true;
        }
        if let Some((index, _, _, _)) = system.aim_mouse.as_ref().unwrap().menu_top.active.filter(|&(index, _, _, _)| !details_of(index)) {
            let hint_index = index;
            if let Some([_, y, _, height]) = hint_of(hint_index) {
                let width = 400.0 * system.aim_mouse.as_ref().unwrap().widen;
                let rect = if place == TOP_TEXT {
                    [0.0, if y == 0.0 { height } else { 0.0 }, width, 240.0 - height]
                } else { [0.0, 0.0, width, 240.0] };
                system.aim_mouse.as_mut().unwrap().menu_top.clip = Some((Placement {
                    from: rect, to: rect,
                }, true));
                system.aim_mouse.as_mut().unwrap().menu_top.text_parent = Some(Box::new(Saved {
                    regs: system.cpu.regs, cpsr: system.cpu.cpsr, vfp: system.cpu.vfp.regs,
                    drawing: Drawing::MenuClip(place), moved: Vec::new(),
                }));
                set_clip(system, Drawing::Viewport(place), Vec::new());
                return true;
            }
        }
    }
    if let Some(Drawing::MenuTop(step)) = drawing(system) {
        let mouse = system.aim_mouse.as_mut().unwrap();
        // Split replays normally inherit the mesh scissor. Only a padded
        // text pass needs to install its own clip before drawing glyphs.
        let padded = place == TOP_TEXT && mouse.menu_top.padded_text(step).is_some();
        if padded || mouse.menu_top.part(step / 8).is_some_and(|part| part.top && (part.model.is_some() || part.backdrop)) {
            // File Select's backdrop groups and numeral are meshes too: the Board and word layers own words.
            if place == TOP_TEXT && (mouse.menu_top.file_select() && mouse.menu_top.part(step / 8).is_some_and(|part| !word_layer(0, part.model))
                || mouse.menu_top.active.is_some_and(|(index, ..)|
                mouse.menu_top.part(step / 8).is_some_and(|part|
                    top_layers(index).iter().any(|&(layer, ..)| Some(layer) == part.model)
                    // the heart counter's part owns its number, as in the native pass
                    || (part.backdrop && heart_layout(index))))) {
                // Mesh-only layers must not allocate another copy of the details text.
                system.cpu.regs[15] = region::game(system, TOP_TEXT_DRAWN);
                return true;
            }
            mouse.menu_top.drawing_text = place == TOP_TEXT && !padded;
            // The leftover top replay keeps its words off the hint band, as
            // the native pass does: the hint part draws those words.
            if place == TOP_TEXT {
                if let (Some((index, ..)), Some(part)) = (mouse.menu_top.active, mouse.menu_top.part(step / 8).cloned()) {
                    if part.backdrop && !details_of(index) && !top_layers(index).is_empty() {
                        if let Some([_, y, _, height]) = hint_of(index) {
                            let from = [0.0, if y == 0.0 { height } else { 0.0 }, 400.0, 240.0 - height];
                            mouse.menu_top.clip = Some((Placement { from, to: part.place.to_box(from) }, true));
                        }
                    }
                }
            }
            // Word layers go anywhere in the window, one replay for several.
            if place == TOP_TEXT {
                if let (Some((index, ..)), Some(part)) = (mouse.menu_top.active, mouse.menu_top.part(step / 8)) {
                    if part.top && word_layer(index, part.model) {
                        let window = mouse.top_size().bounds();
                        mouse.menu_top.clip = Some((Placement { from: window, to: window }, true));
                    }
                }
            }
            mouse.menu_top.text_parent = mouse.saved.take().map(Box::new);
            set_clip(system, Drawing::Viewport(place), Vec::new());
            return true;
        }
    }
    let native = matches!(drawing(system), None | Some(Drawing::Viewport(TOP_TEXT)));
    // coming back into the text after its viewport is set (r1 is not the
    // layer then), the flag stands
    if drawing(system).is_none() || place != TOP_TEXT {
        if let Some(mouse) = system.aim_mouse.as_mut() {
            mouse.menu_top.cauldron_font = place == TOP_TEXT && native && system.cpu.regs[1] == 0xB
                && mouse.cauldron_on_top_shown(system.frames);
        }
    }
    false
}

/// at FONT_DRAW: called from a FONT_CALL, what `font` does there, with the
/// pc at that call. A call `font` skips returns at once.
pub(crate) fn font_draw(system: &mut System) {
    let back = system.cpu.regs[14];
    if !FONT_DONE.contains(&region::usa(system, back)) { return; }
    let site = back - 4;
    system.cpu.regs[15] = site;
    font(system);
    system.cpu.regs[15] = if system.cpu.regs[15] == site { region::game(system, FONT_DRAW) } else { back };
}

pub(crate) fn font(system: &mut System) {
    if super::cauldron_text(system) { return; }
    let replay = match drawing(system) {
        Some(Drawing::Viewport(_)) => system.aim_mouse.as_ref().and_then(|mouse| mouse.menu_top.text_parent.as_ref()).map(|saved| saved.drawing),
        replay => replay,
    };
    if let Some(Drawing::MenuTop(step)) = replay {
        if system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menu_top.active.is_some_and(|(index, ..)|
            mouse.menu_top.part(step / 8).is_some_and(|part| part.top
                && part.model.is_some_and(|name| top_layers(index).iter().any(|&(layer, ..)| layer == name))))) {
            // These layers own meshes only; native Details and Hint own glyphs.
            system.cpu.regs[15] += 4;
            return;
        }
        match top_word(system, step) {
            TopWord::Elsewhere => {
                system.cpu.regs[15] += 4;
                return;
            }
            // the bold effect's offset copy, as in the leftover's words below
            TopWord::Placed(..) if region::usa(system, system.cpu.regs[15]) == 0x00A36F74 => {
                system.cpu.regs[15] = region::game(system, 0x00A36F78);
                return;
            }
            TopWord::Placed(scale, at) => {
                place_font(system, scale, Some(at));
                return;
            }
            TopWord::Other => {}
        }
        match dialog_word(system, step) {
            Some(false) => {
                system.cpu.regs[15] += 4;
                return;
            }
            // the Dialog's words take none of the Screen's rules below
            Some(true) => return,
            None => {}
        }
        let text_part = system.aim_mouse.as_ref().and_then(|mouse| {
            let (index, ..) = mouse.menu_top.active?;
            mouse.menu_top.part(step / 8).filter(|part| !part.top && (word_control(index, part.model) || armory_board(index)
                && board_text_now(index, part.model, mouse.menu_top.idols_list, mouse.menu_top.fuse_phase))).cloned()
        });
        if let Some(part) = text_part {
            let at = system.cpu.regs[0] + 0x24;
            let mut point = [f32::from_bits(read_word(system, at + 8)), f32::from_bits(read_word(system, at + 12))];
            if card_text(system, replay) {
                point = Placement { from: [0.0, 0.0, 320.0, 240.0], to: CARD_BAND }.map_point(point);
            }
            // Scissoring hides pixels but still allocates every glyph in the
            // shared draw buffer. Emit only this Control's native text; where
            // node layers' boxes overlap (the Idols panel holds its page
            // counter), the smallest box that holds the words owns them.
            let area = |rect: [f32; 4]| rect[2] * rect[3];
            let smaller = system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menu_top.active.is_some_and(|(index, ..)|
                bottom_layer_part(index, part.model) && mouse.menu_top.parts.iter().any(|other| !other.top
                    && other.model != part.model && bottom_layer_part(index, other.model)
                    && board_text_now(index, other.model, mouse.menu_top.idols_list, mouse.menu_top.fuse_phase)
                    && inside(point, other.place.from) && area(other.place.from) < area(part.place.from))));
            // the weapon list's eighth Row is behind the page bar's box
            let row = part.model == Some(WEAPON_PAGES) && point[1] < WEAPON_LIST_END;
            if !inside(point, part.place.from) || smaller || row {
                system.cpu.regs[15] += 4;
                return;
            }
        }
    }
    if let Some(Drawing::MenuTop(step)) = drawing(system) {
        if system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menu_top.file_select()
            && mouse.menu_top.part(step / 8).is_some_and(|part| part.top && part.model.is_some() && !word_layer(0, part.model))) {
            // The top text pass also draws backdrop meshes; omit only glyphs.
            system.cpu.regs[15] += 4;
            return;
        }
        let part = system.aim_mouse.as_ref().filter(|mouse| mouse.menu_top.file_select())
            .and_then(|mouse| mouse.menu_top.part(step / 8)).filter(|part| !part.top).cloned();
        if let Some(part) = part {
            let at = system.cpu.regs[0] + 0x24;
            let x = f32::from_bits(read_word(system, at + 8));
            let y = f32::from_bits(read_word(system, at + 12));
            // Font anchors already include the placed projection. Undo it
            // only for ownership selection; drawing keeps the projected text.
            let (x, y) = if part.file_book().is_some() {
                let p = part.place;
                let width = 400.0 * system.aim_mouse.as_ref().unwrap().widen;
                (p.from[0] + (x * width / 320.0 - p.to[0]) * p.from[2] / p.to[2],
                    p.from[1] + (y - p.to[1]) * p.from[3] / p.to[3])
            } else { (x, y) };
            // A name's native anchor stays in its book's column while the
            // mesh turns outside the nominal Control box. Select the whole
            // string, including its native shadow, without clipping the book.
            let keep = if let Some(book) = part.file_book() {
                (0.0..320.0).contains(&x) && (0.0..190.0).contains(&y)
                    && (x / (320.0 / 3.0)) as usize == book
            } else { part.model == Some("MenDemoBt0000") && inside([x, y], part.place.from) };
            if !keep {
                system.cpu.regs[15] += 4;
                return;
            }
        }
    }
    let idol_group = match drawing(system) {
        Some(Drawing::MenuTop(step)) => system.aim_mouse.as_ref().and_then(|mouse| mouse.menu_top.part(step / 8)).and_then(|part| part.idol),
        _ => None,
    };
    let counters_width = system.aim_mouse.as_ref().and_then(|mouse| mouse.menu_top.parts.iter()
        .find(|part| part.idol == Some(IdolGroup::Counters)).map(|part| part.place.from[2])).unwrap_or(160.0);
    if let Some(group) = idol_group {
        let at = system.cpu.regs[0] + 0x24;
        let (x, y) = (f32::from_bits(read_word(system, at + 8)), f32::from_bits(read_word(system, at + 12)));
        let keep = match group {
            IdolGroup::Counters => (0.0..counters_width).contains(&x) && (0.0..65.0).contains(&y),
            _ => false,
        };
        if !keep || (group == IdolGroup::Counters && region::usa(system, system.cpu.regs[15]) == 0x00A36F74) {
            system.cpu.regs[15] += 4;
            return;
        }
    }
    // The native bold effect's same-colour offset copy reads as a doubled
    // label on placed bottom Controls and on Chapter Select's title lines.
    if region::usa(system, system.cpu.regs[15]) == 0x00A36F74 && system.aim_mouse.as_ref().is_some_and(|mouse| {
        let bottom = matches!(drawing(system), Some(Drawing::MenuTop(step))
            if mouse.menu_top.part(step / 8).is_some_and(|part| !part.top));
        let chapter_title = matches!(replay, Some(Drawing::MenuTop(step))
            if matches!(mouse.menu_top.chapter_top_layer(step / 8), Some(CHAPTER_TITLE | CHAPTER_LABEL)));
        bottom || chapter_title
    }) {
        system.cpu.regs[15] += 4;
        return;
    }
    let heart = system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menu_top.drawing_text);
    // The game names the hub before its controller's input runs, so its
    // count is held back from the first frame the hub draws.
    let hub = system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menus_on_top) && current_menu(system) == Some(MENUID_HOME);
    let solo = hub || system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menus_on_top
        && (mouse.menu_top.active.map(|(index, ..)| index).or_else(|| mouse.menu_screen.map(|(index, ..)| index)))
            .is_some_and(|index| index < ScreenTransform::scripted_len() && ScreenTransform::scripted(index).layout.heart()));
    if solo {
        let (text, len) = (system.cpu.regs[1], system.cpu.regs[2]);
        let number = if (1..=10).contains(&len) && system.memory.is_readable(text, len * 2) {
            let mut bytes = vec![0; len as usize * 2];
            system.memory.read_bytes(text, &mut bytes);
            bytes.as_chunks::<2>().0.iter().all(|word| (b'0' as u16..=b'9' as u16).contains(&u16::from_le_bytes(*word)))
        } else { false };
        // The counter belongs only to its relocated bag, even when a pan
        // moves the native number into the hint's source rectangle.
        if number != heart {
            system.cpu.regs[15] += 4;
            return;
        }
    }
    if card_text(system, replay) {
        // the band's viewport is twice the screen's, and the letters with it;
        // a Control's label comes out 0.83 as wide as on the bottom screen
        let label = matches!(replay, Some(Drawing::MenuTop(step)) if system.aim_mouse.as_ref().is_some_and(|mouse|
            mouse.menu_top.active.is_some_and(|(index, ..)| mouse.menu_top.part(step / 8).is_some_and(|part| word_control(index, part.model)))));
        place_font(system, [if label { 0.6 } else { 0.5 }, 0.5], None);
        return;
    }
    if !heart { return; }
    // The native number effect draws an offset copy before its main text.
    // At the compact scale it looks like a second count; keep only the main pass.
    if region::usa(system, system.cpu.regs[15]) == 0x00A36F74 {
        system.cpu.regs[15] = region::game(system, 0x00A36F78);
        return;
    }
    scale_font(system, 0.5);
}

/// whether a replay's words are those of a card drawn through `CARD_BAND`.
fn card_text(system: &System, replay: Option<Drawing>) -> bool {
    let Some(Drawing::MenuTop(step)) = replay else { return false };
    system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menu_top.active.is_some_and(|(index, ..)|
        mouse.menu_top.part(step / 8).is_some_and(|part| !part.top && whole_card(index, part.model))))
}

/// what a replay does with a string about to be drawn, for word layers.
enum TopWord {
    /// not a string of theirs, or not a replay of the top's words.
    Other,
    /// another replay's: a word layer's in the leftover's, or not one of
    /// the layers this replay draws.
    Elsewhere,
    /// drawn here at this share of its size and anchored there.
    Placed([f32; 2], [f32; 2]),
}

/// whose the string about to be drawn is, on a Screen with word layers
/// (`TOP_WORDS`). Its anchor is a point of `TOP_BAND`, in shares of the
/// screen; the replay's Placement is the first layer's, and each other
/// layer's strings are moved from there to their own.
fn top_word(system: &mut System, step: usize) -> TopWord {
    let Some(mouse) = system.aim_mouse.as_ref() else { return TopWord::Other };
    let Some((screen, ..)) = mouse.menu_top.active else { return TopWord::Other };
    let Some(part) = mouse.menu_top.part(step / 8).filter(|part| part.top) else { return TopWord::Other };
    let file_select = mouse.menu_top.file_select();
    let (words, leftover, base) = (word_layer(screen, part.model), part.backdrop || (file_select && part.model.is_none()), part.place);
    let hint = !file_select && is_hint(part) && screen_rows(super::screen_transform::TOP_SPLITS, screen).any(|(parent, _)| parent == super::screen_transform::HINT);
    if !words && !hint && !(leftover && (top_words(screen).next().is_some() || log::log_enabled!(log::Level::Debug))) { return TopWord::Other; }
    let native_words = file_select || hint || hint_word(screen, part.model);
    let at = system.cpu.regs[0] + 0x2C;
    let anchor = [f32::from_bits(read_word(system, at)), f32::from_bits(read_word(system, at + 4))];
    // the hint and its words replay through the native projection, the
    // others the band's
    let band = Placement { from: [0.0, 0.0, 400.0, 240.0], to: if native_words { [0.0, 0.0, 400.0, 240.0] } else { TOP_BAND } };
    let native = band.map_point(anchor);
    if leftover || hint { log::debug!("top string anchored at {native:?}{}", if hint { " in the hint" } else { "" }); }
    let owner = top_words(screen).find(|&(_, area)| inside(native, area)).map(|(name, _)| name);
    if leftover || hint { return if owner.is_some() { TopWord::Elsewhere } else { TopWord::Other }; }
    let menu_top = &system.aim_mouse.as_ref().unwrap().menu_top;
    let last = menu_top.batch_next.max(step / 8 + 1);
    let Some(place) = owner.and_then(|owner| (step / 8..last).filter_map(|step| menu_top.part(step))
        .find(|part| part.top && part.model == Some(owner))).map(|part| part.place) else { return TopWord::Elsewhere };
    let scale = std::array::from_fn(|axis| (place.to[axis + 2] / place.from[axis + 2]) / (base.to[axis + 2] / base.from[axis + 2]));
    // the band halves what is drawn in it
    let share = if native_words { 1.0 } else { 0.5 };
    TopWord::Placed(scale.map(|scale: f32| scale * share), band.unmap_point(base.unmap_point(place.map_point(native))))
}

/// draws the string about to be drawn at a share of its size, from where it
/// is anchored, until `font_done`.
fn scale_font(system: &mut System, share: f32) {
    place_font(system, [share; 2], None);
}

/// `scale_font` by axis, and from another anchor when given.
fn place_font(system: &mut System, share: [f32; 2], anchor: Option<[f32; 2]>) {
    let at = system.cpu.regs[0] + 0x24;
    let mut old = [0; 16];
    system.memory.read_bytes(at, &mut old);
    let values: Vec<f32> = old.as_chunks::<4>().0.iter().map(|word| f32::from_le_bytes(*word)).collect();
    if values.iter().any(|value| !value.is_finite()) { return; }
    let [x, y] = anchor.unwrap_or([values[2], values[3]]);
    let values = [values[0] * share[0], values[1] * share[1], x, y];
    let bytes: Vec<u8> = values.into_iter().flat_map(f32::to_le_bytes).collect();
    system.memory.write_bytes(at, &bytes);
    system.aim_mouse.as_mut().unwrap().menu_top.font_back = Some((at, old));
}

/// the game's menu slot: a holder whose +0xC is the menu, whose +0x72C is
/// its MENUID (analysis/FINDINGS.md, "The game's menu identity").
pub(super) const MENU_SLOT: u32 = 0x00E6F98C;
pub(super) const MENU_HOLDER: u32 = 0x00CFC5C0;
pub(super) const MENU_BODY: u32 = 0x00CFC314;
pub(super) const MENUID_HOME: u8 = 3;

/// each scripted Screen and the MENUIDs it is shown under, measured on the
/// trace states. Dialogs show under their parent's MENUID, and both Idol
/// Tosses under 44, so those take the Screen the input last confirmed.
pub(super) const SCREEN_MENUS: [(usize, &[u8]); 35] = [
    (0, &[2]), (1, &[1]), (2, &[4]), (3, &[17]), (4, &[22]), (5, &[19]), (6, &[25]),
    (7, &[23]), (8, &[21]), (9, &[39]), (10, &[45]), (11, &[]), (12, &[3]), (13, &[11]),
    (14, &[14]), (15, &[12]), (16, &[37]), (17, &[26]), (18, &[18]), (19, &[43]),
    (20, &[42]), (21, &[10]), (22, &[44]), (23, &[13]), (24, &[16]), (25, &[44]), (26, &[46]), (27, &[47]), (28, &[34]), (29, &[38]), (30, &[48]), (31, &[36]), (32, &[51]),
    // Birthday Entry shows under Profile Yes/No's MENUID (45), which keeps it
    (33, &[]),
    (34, &[15]),
];

/// the MENUIDs a scripted Screen is shown under, empty for any.
pub(super) fn menus_of(index: usize) -> &'static [u8] {
    SCREEN_MENUS.iter().find(|&&(at, _)| at == index).map_or(&[], |&(_, ids)| ids)
}

/// the one scripted Screen a MENUID shows, none when it shows several or
/// none (the Cauldron, Vault pages without a layout).
pub(super) fn screen_of(id: u8) -> Option<usize> {
    let mut screens = SCREEN_MENUS.iter().filter(|&&(_, ids)| ids.contains(&id)).map(|&(index, _)| index);
    let first = screens.next()?;
    screens.next().is_none().then_some(first)
}

/// The game's current Scripted Menu when its MENUID identifies a single Screen.
pub fn current_scripted_screen(system: &mut System) -> Option<Screen> {
    let index = screen_of(current_menu(system)?)?;
    Some(ScreenTransform::scripted(index).id)
}

pub(super) fn native_scripted_layout(system: &System, index: usize) -> bool {
    index < ScreenTransform::scripted_len() && ScreenTransform::scripted(index).editor_only_layout
        && system.aim_mouse.as_ref().is_some_and(|mouse| mouse.native_unfinished_menus)
}

/// Whether the current Scripted Menu needs both native screens, including its dialogs.
pub fn scripted_layout_fallback(system: &mut System) -> bool {
    system.aim_mouse.as_ref().is_some_and(|mouse| mouse.native_unfinished_menus)
        && current_menu(system).and_then(screen_of).is_some_and(|index| native_scripted_layout(system, index))
}

/// the MENUID the game has current, none outside a menu.
pub fn current_menu(system: &mut System) -> Option<u8> {
    let holder = read_fixed(system, MENU_SLOT);
    if holder == 0 || !system.memory.is_readable(holder, 0x10) || read_code(system, holder) != MENU_HOLDER { return None; }
    let body = read_word(system, holder + 0xC);
    if body == 0 || !system.memory.is_readable(body, 0x730) || read_code(system, body) != MENU_BODY { return None; }
    let mut id = [0u8];
    system.memory.read_bytes(body + 0x72C, &mut id);
    Some(id[0])
}

pub(crate) fn font_done(system: &mut System) {
    if let Some((at, old)) = system.aim_mouse.as_mut().and_then(|mouse| mouse.menu_top.font_back.take()) {
        system.memory.write_bytes(at, &old);
    }
}

pub(crate) fn bottom_translucent(system: &mut System) {
    let Some(Drawing::MenuTop(step)) = drawing(system) else { return };
    if system.aim_mouse.as_ref().is_some_and(|mouse|
        mouse.menu_top.active.is_some_and(|(index, _, _, _)| matches!(index, 22 | 25))
            && !mouse.menu_top.part(step / 8).and_then(|part| part.idol).is_some_and(|group| group == IdolGroup::Launcher || group.scenery())) {
        // Idol Toss's translucent pass shades the bowl and is drawn with
        // the launcher and the scenery, whose replays hide every other
        // mesh. The counters, Back and the dialog are drawn without it.
        system.cpu.regs[15] = region::game(system, BOTTOM_TRANSLUCENT + 4);
    }
}

pub(crate) fn bottom_text(system: &mut System) {
    if matches!(drawing(system), Some(Drawing::BottomControls(_))) {
        system.cpu.regs[15] = region::game(system, BOTTOM_TEXT + 4);
        return;
    }
    if system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menu_top.file_select()) {
        if let Some(Drawing::MenuTop(step)) = drawing(system) {
            if system.aim_mouse.as_ref().unwrap().menu_top.part(step / 8).is_some_and(|part|
                !part.top && !part.dialog && part.file_book().is_none() && part.model != Some("MenDemoBt0000")) {
                system.cpu.regs[15] = region::game(system, BOTTOM_TEXT + 4);
            }
        }
        return;
    }
    let step = match drawing(system) { Some(Drawing::MenuTop(step)) => Some(step), _ => None };
    let Some(mouse) = system.aim_mouse.as_ref() else { return };
    if let Some((index, ..)) = mouse.menu_top.active.filter(|&(index, ..)| drawn_cut(index)) {
        // Armory text is one dense pass; replay it only where a Control shows text.
        if armory_board(index) && step.and_then(|step| mouse.menu_top.part(step / 8))
            .is_some_and(|part| !part.top && !part.dialog && part.model.is_some() && !board_text_now(index, part.model, mouse.menu_top.idols_list, mouse.menu_top.fuse_phase)) {
            system.cpu.regs[15] = region::game(system, BOTTOM_TEXT + 4);
        }
        return;
    }
    if let Some(Drawing::MenuTop(step)) = drawing(system) {
        let menu_top = &system.aim_mouse.as_ref().unwrap().menu_top;
        let row = menu_top.part_index(step / 8).and_then(|index| menu_top.row_chapter(index)).is_some();
        let words = |part: &Part| menu_top.active.is_some_and(|(index, ..)| word_control(index, part.model));
        if row || menu_top.part(step / 8).is_some_and(|part| !part.top && !words(part) && (part.model.is_some() || part.idol.is_some_and(|group| group != IdolGroup::Counters)) && !part.dialog) {
            // Hub labels and chapter labels are textures in their meshes,
            // but for the few in `WORD_CONTROLS`.
            // Unrelated text in the other groups must not be replayed with
            // them, and an uncut Row would show the hint enlarged.
            system.cpu.regs[15] = region::game(system, BOTTOM_TEXT + 4);
        }
    }
}

pub(super) fn target(system: &mut System, eye: u32, step: usize, mut moved: Vec<(u32, Vec<u8>)>) {
    let manager = read_fixed(system, VSYNC_MANAGER);
    change(system, &mut moved, manager + 0x210, &eye.to_le_bytes());
    call_here(system, 0x00916588, manager, eye, Drawing::MenuTop(step), moved);
}

/// Circle shadows draw in every replay of a split top screen, at that
/// replay's Placement. Only the layer owning `CIRCLE_SHADOW` keeps them;
/// any other replay, and the clipped native pass, returns at once.
pub(crate) fn circle_shadow(system: &mut System) {
    let Some(mouse) = system.aim_mouse.as_ref() else { return };
    let Some((index, ..)) = mouse.menu_top.active else { return };
    let Some(&(owner, ..)) = top_layers(index).iter().find(|&&(_, model, _)| model == super::screen_transform::CIRCLE_SHADOW) else { return };
    let skip = match drawing(system) {
        Some(Drawing::MenuTop(step)) => mouse.menu_top.part(step / 8).is_none_or(|part| part.model != Some(owner)),
        Some(Drawing::MenuClip(_)) => true,
        _ => false,
    };
    if skip { system.cpu.regs[15] = system.cpu.regs[14]; }
}

pub(crate) fn draw(system: &mut System) -> bool {
    let mut top = system.cpu.regs[4];
    let back = system.aim_mouse.as_mut().and_then(|mouse| mouse.saved.take_if(|saved| matches!(saved.drawing, Drawing::MenuTop(_))));
    let next = if let Some(back) = back {
        system.cpu.regs = back.regs;
        system.cpu.cpsr = back.cpsr;
        system.cpu.vfp.regs = back.vfp;
        top = back.regs[4];
        let Drawing::MenuTop(step) = back.drawing else { unreachable!() };
        if step == usize::MAX {
            system.aim_mouse.as_mut().unwrap().menu_top.clip = None;
            set_clip(system, Drawing::MenuTop(usize::MAX - 1), Vec::new());
            return true;
        }
        if step == usize::MAX - 1 { return true; }
        let part = system.aim_mouse.as_ref().unwrap().menu_top.part(step / 8).cloned();
        if let Some(part) = part {
            let scene = read_word(system, top + 0x40);
            if step % 8 == 0 {
                if part.top { call_here(system, TOP_SCENE_SETUP, top, scene, Drawing::MenuTop(step + 1), back.moved); }
                else { target(system, 0, step + 1, back.moved); }
                return true;
            }
            if step % 8 == 1 {
                let bottom = system.aim_mouse.as_ref().unwrap().bottom_scene.unwrap();
                call_here(system, if part.top { TOP_SCENE_3D_DRAW } else { BOTTOM_SCENE_DRAW }, if part.top { top } else { bottom }, scene, Drawing::MenuTop(step + 1), back.moved);
                return true;
            }
        }
        put_back(system, &back.moved);
        let batch = system.aim_mouse.as_mut().map_or(0, |mouse| std::mem::take(&mut mouse.menu_top.batch_next));
        batch.max(step / 8 + 1)
    } else {
        if system.aim_mouse.as_ref().is_none_or(|mouse| mouse.menu_top.active.is_none()) { return false; }
        let moved = system.aim_mouse.as_mut().map(|mouse| std::mem::take(&mut mouse.menu_top.native)).unwrap_or_default();
        put_back(system, &moved);
        if scene(system, top).is_none() { return false; }
        0
    };
    draw_part(system, top, next)
}

/// starts replaying part `next` of the shown menu, or ends the replays.
pub(super) fn draw_part(system: &mut System, top: u32, next: usize) -> bool {
    let Some((index, object, bottom, _)) = scene(system, top) else { return true };
    let part = {
        let menu_top = &system.aim_mouse.as_ref().unwrap().menu_top;
        // a Tile's copy replays its part at the copy's box
        menu_top.part(next).cloned().map(|mut part| {
            if let Some(to) = menu_top.tile_places.get(next).copied().flatten() { part.place.to = to; }
            part
        })
    };
    let Some(part) = part else {
        let mouse = system.aim_mouse.as_mut().unwrap();
        mouse.menu_top.duration = system.frames.saturating_sub(mouse.menu_top.started);
        mouse.menu_top.active = None;
        mouse.menu_top.drawn = Some((system.frames, index, object, mouse.widen));
        let manager = read_fixed(system, VSYNC_MANAGER);
        let view = [0x44, 0x48, 0x4C, 0x50].map(|at| read_word(system, top + at));
        if manager != 0 {
            call_here(system, SET_VIEWPORT, manager, view[0], Drawing::MenuTop(usize::MAX), Vec::new());
            system.cpu.regs[2] = view[1];
            system.cpu.regs[3] = view[2];
            let sp = system.cpu.regs[13] - 8;
            system.cpu.regs[13] = sp;
            system.memory.write_bytes(sp, &view[3].to_le_bytes());
        }
        return true;
    };
    let drawing = if part.top { top } else { bottom };
    let scene = read_word(system, top + 0x40);
    // A new scene's bottom camera is set up by the first draw through it,
    // so on a menu's first frame a replay ahead of the game's own bottom
    // pass would draw its part unplaced, where the game puts it. Leave it to
    // the next frame.
    let screen = read_word(system, drawing + 0x58);
    let camera = read_word(system, scene + SCENE_CAMERAS + screen * 4);
    if !part.top && camera != 0 && read_word(system, camera + 8) & 4 == 0 {
        return draw_part(system, top, next + 1);
    }
    let renderer = read_word(system, scene + 4);
    let mut moved = Vec::new();
    // Both drawings borrow the same renderer and cameras. Restore every
    // changed value before another group, eye, or native bottom pass.
    for (at, len) in [(scene + 0xF4, 8), (renderer + 0x58, 4)] {
        let mut bytes = vec![0; len];
        system.memory.read_bytes(at, &mut bytes);
        moved.push((at, bytes));
    }
    let row = {
        let menu_top = &system.aim_mouse.as_ref().unwrap().menu_top;
        menu_top.part_index(next).and_then(|index| menu_top.row_chapter(index)).map(|chapter| RowDraw {
            chapter,
            center: [part.place.from[0] + part.place.from[2] * 0.5, part.place.from[1] + part.place.from[3] * 0.5],
            outlined: menu_top.chapter_outlined == Some(chapter),
            lens: menu_top.chapter_lens,
        })
    };
    let node_layer = part.top && part.model.is_some_and(|name| top_layers(index).iter().any(|&(layer, ..)| layer == name));
    // The Details card replayed after split layers carries the top words;
    // the native viewport mapping squeezes their advance, so it takes the
    // guard band like other top parts.
    // The leftover's own pieces keep the band it draws them in.
    let banded = !node_layer || split_from(index, part.model) == Some(super::screen_transform::LEFTOVER);
    if banded && part.top && !hint_word(index, part.model) && (part.model.is_some() || part.backdrop) && !system.aim_mouse.as_ref().unwrap().menu_top.file_select() {
        // A centered guard band extends the camera's clip planes without
        // changing its screen transform or the font renderer's alignment.
        let p = part.place;
        let scale = [p.to[2] / p.from[2], p.to[3] / p.from[3]];
        let from = TOP_BAND;
        let to = [p.to[0] + (from[0] - p.from[0]) * scale[0], p.to[1] + (from[1] - p.from[1]) * scale[1], from[2] * scale[0], from[3] * scale[1]];
        place_scene(system, top, drawing, Placement { from, to }, true, true, &mut moved);
    } else if whole_card(index, part.model) {
        // The same guard band around the bottom screen: the card's end past
        // the screen's edge draws, and its words keep their place on it.
        let from = CARD_BAND;
        place_scene(system, top, drawing, Placement { from, to: part.place.to_box(from) }, false, true, &mut moved);
    } else if !node_layer && !part.dialog && !hint_word(index, part.model) && (part.file_book().is_some() || row.is_some() || part.idol.is_some_and(IdolGroup::uncut) || part.model.is_some() && !part_cut(index, part.model)
        && !system.aim_mouse.as_ref().unwrap().menu_top.file_select()) {
        let canvas = system.aim_mouse.as_ref().unwrap().top_size().bounds();
        let scale = [part.place.to[2] / part.place.from[2], part.place.to[3] / part.place.from[3]];
        let source = [part.place.from[0] + (canvas[0] - part.place.to[0]) / scale[0],
            part.place.from[1] + (canvas[1] - part.place.to[1]) / scale[1], canvas[2] / scale[0], canvas[3] / scale[1]];
        // Put the transform in the projection so the viewport never cuts
        // an animated mesh at its original screen or nominal button box.
        place_scene(system, top, drawing, Placement { from: source, to: canvas }, part.top, true, &mut moved);
    } else {
        // Node groups keep the native viewport mapping; enlarging it for a
        // guard band also enlarges models whose camera setup resets the lens.
        place_scene(system, top, drawing, part.place, part.top, false, &mut moved);
    }
    let mut batch_end = next + 1;
    if system.aim_mouse.as_ref().unwrap().menu_top.file_select() {
        let mut top_batch = Vec::new();
        let is_word = part.top && word_layer(index, part.model);
        if is_word {
            let menu_top = &system.aim_mouse.as_ref().unwrap().menu_top;
            while let Some(other) = menu_top.part(batch_end) {
                if other.top && word_layer(index, other.model) {
                    batch_end += 1;
                    continue;
                }
                break;
            }
        } else if part.top && part.model.is_some() && !part.dialog {
            let menu_top = &system.aim_mouse.as_ref().unwrap().menu_top;
            if let Some(first) = part.model {
                top_batch.push(first);
                while let Some(other) = menu_top.part(batch_end) {
                    let other_place = menu_top.tile_places.get(batch_end).copied().flatten()
                        .map_or(other.place, |to| Placement { from: other.place.from, to });
                    if other.top && !other.dialog && !word_layer(index, other.model) && same_placement(part.place, other_place) {
                        if let Some(model) = other.model {
                            top_batch.push(model);
                            batch_end += 1;
                            continue;
                        }
                    }
                    break;
                }
            }
        }
        let kept = file_models(system, drawing, Some(&part), &top_batch, &mut moved);
        if !kept && !is_word && !(part.top && part.model.is_none()) {
            put_back(system, &moved);
            return draw_part(system, top, batch_end);
        }
    } else if part.chapter {
        // the Band is the scenery's rainbow: its nodes are the backdrop's
        let scenery = system.aim_mouse.as_ref().unwrap().menu_top.chapter_top_layer(next).is_some_and(chapter_scenery);
        chapter_models(system, drawing, part.top, !scenery, row, &mut moved);
    } else if part.top {
        // Keep the layers present so their text renderers still run, but
        // hide unrelated meshes instead of replaying scenery in each item.
        batch_end = next + batch_len(&system.aim_mouse.as_ref().unwrap().menu_top, index, next);
        let labels: Vec<&'static str> = {
            let menu_top = &system.aim_mouse.as_ref().unwrap().menu_top;
            (next..batch_end).filter_map(|step| menu_top.part(step)?.model).collect()
        };
        let mut drew = false;
        let probe = if part.backdrop { PROBE.lock().unwrap().clone() } else { None };
        let layers = read_word(system, scene + SCENE_LAYERS);
        // The game shows one Control's picture at a time: a layer whose menu
        // models are all away has nothing to replay.
        let owners: Vec<&str> = top_layers(index).iter().filter(|&&(layer, ..)| node_layer && labels.contains(&layer)).map(|&(_, owner, _)| owner).collect();
        let mut away = !owners.is_empty() && owners.iter().all(|owner| owner.starts_with("Men") || owner.starts_with("Ptc"));
        for layer in 0..16 {
            let list = read_word(system, layers + layer * LAYER_SIZE + 4);
            let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
            if list == 0 || end < start || end - start > 0x1000 { continue; }
            let mut kept = Vec::new();
            for at in (start..end).step_by(4) {
                let model = read_word(system, at);
                let name = model_name(system, model);
                away &= !owners.iter().any(|owner| owner.strip_suffix('*').map_or(*owner == name, |prefix| name.starts_with(prefix)));
                let selected = part.model.is_some_and(|layer| layer == name);
                // A model that is its own top part (the heart counter) is
                // never also in the Details card.
                let own_part = heart_layout(index) && name == "MenCmnUpHeart0000";
                let shown = |node: &str| if let Some((owner, nodes)) = &probe {
                    *owner == name && (nodes.is_empty() || nodes.iter().any(|probed| probed == node))
                } else if part.backdrop {
                    !own_part && top_layer(top_layers(index), &name, node).is_none()
                } else if node_layer {
                    labels.iter().any(|label| layer_draws(index, label, &name, node))
                } else { selected && (part.model != Some("MenCmnUpHeart0000") || node != "capbase") };
                // A particle model has nothing to hide: it leaves the list.
                if read_code(system, model) == super::PARTICLE_MODEL {
                    if shown("") { kept.push(model); drew = true; }
                    continue;
                }
                kept.push(model);
                show_parts(system, &mut moved, model, shown);
                drew |= super::draws_any(system, model);
            }
            if kept.len() as u32 != (end - start) / 4 {
                let bytes: Vec<u8> = kept.iter().flat_map(|model| model.to_le_bytes()).collect();
                change(system, &mut moved, start, &bytes);
                change(system, &mut moved, list + 0x1C, &(start + bytes.len() as u32).to_le_bytes());
            }
        }
        // Pieces of a picture the game is not showing need no replay.
        if away || !drew && node_layer && split_from(index, part.model).is_some() {
            put_back(system, &moved);
            return draw_part(system, top, batch_end);
        }
    } else if let Some(group) = part.idol {
        // Scene callbacks also retain their own model references. Hide
        // unselected meshes, rather than just shortening the layer lists.
        let layers = read_word(system, scene + SCENE_LAYERS);
        for layer in BOTTOM_LAYERS {
            let list = read_word(system, layers + layer * LAYER_SIZE + 4);
            if list == 0 { continue; }
            let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
            if end < start || end - start > 0x1000 { continue; }
            for at in (start..end).step_by(4) {
                let model = read_word(system, at);
                let name = model_name(system, model);
                let egg = (name == "MenColVisionBt0002").then(|| idol_egg_group(system, model));
                if group != IdolGroup::Launcher && !group.scenery() && group.owns(&name) { foreground_materials(system, model, &mut moved); }
                show_nodes(system, &mut moved, model, |node| egg.is_none_or(|owner| owner == group) && group.shows(&name, node));
            }
        }
    } else if bottom_layer_part(index, part.model) {
        // A bottom node layer shows only its own nodes of its model. The
        // other models leave the replay, which would otherwise exhaust the
        // game's drawing buffer once per layer.
        let owner = bottom_layers(index).iter().find(|&&(layer, ..)| Some(layer) == part.model).map(|&(_, owner, _)| owner);
        // An owner ending in `*` owns every model whose name starts with the rest.
        let owned = |name: &str| owner.is_some_and(|owner| owner.strip_suffix('*').map_or(owner == name, |prefix| name.starts_with(prefix)));
        let dialog = system.aim_mouse.as_ref().unwrap().menu_top.dialog;
        let whole = dialog.filter(|dialog| dialog.nodes.is_none()).map(|dialog| dialog.model);
        let kept = filter_models(system, drawing, false, true, &mut moved, |name| owned(name) && whole != Some(name));
        if kept == 0 && !part.dialog {
            let has_text = {
                let menu_top = &system.aim_mouse.as_ref().unwrap().menu_top;
                armory_board(index) && board_text_now(index, part.model, menu_top.idols_list, menu_top.fuse_phase)
            };
            if !has_text {
                put_back(system, &moved);
                return draw_part(system, top, batch_end);
            }
        }
        let layers = read_word(system, scene + SCENE_LAYERS);
        for layer in BOTTOM_LAYERS {
            let list = read_word(system, layers + layer * LAYER_SIZE + 4);
            if list == 0 { continue; }
            let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
            if end < start || end - start > 0x1000 { continue; }
            for at in (start..end).step_by(4) {
                let model = read_word(system, at);
                let name = model_name(system, model);
                if !owned(&name) { continue; }
                show_nodes(system, &mut moved, model, |node| top_layer(bottom_layers(index), &name, node) == part.model
                    && !dialog.is_some_and(|dialog| dialog.draws(&name, node)));
            }
        }
    } else {
        let slider = matches!(part.model, Some("MenOptionSoundBt0002" | "MenOptionSoundBt0003" | "MenOptionSoundBt0004"));
        // while a Dialog is up only its layer draws the choice box
        let dialog = system.aim_mouse.as_ref().unwrap().menu_top.dialog;
        let boxed = dialog.filter(|dialog| !part.dialog && dialog.nodes.is_none()).map(|dialog| dialog.model);
        let kept = filter_models(system, drawing, part.top, !part.top, &mut moved, |name| boxed != Some(name) && (
            part.model.is_none_or(|model| name == model || board_companions(model).contains(&name))
                || (slider && matches!(name, "MenOptionSoundBt0001" | "MenOptionSoundBt0006"))));
        if kept == 0 && !part.top && !part.dialog && part.model.is_some() {
            let has_text = {
                let menu_top = &system.aim_mouse.as_ref().unwrap().menu_top;
                armory_board(index) && board_text_now(index, part.model, menu_top.idols_list, menu_top.fuse_phase)
            };
            if !has_text {
                put_back(system, &moved);
                return draw_part(system, top, batch_end);
            }
        }
        // a Dialog drawing only some nodes of its model: those in its layer,
        // the rest in the Screen's
        if let Some(dialog) = dialog.filter(|dialog| dialog.nodes.is_some() && !part.top) {
            let layers = read_word(system, scene + SCENE_LAYERS);
            for layer in BOTTOM_LAYERS {
                let list = read_word(system, layers + layer * LAYER_SIZE + 4);
                if list == 0 { continue; }
                let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
                if end < start || end - start > 0x1000 { continue; }
                for at in (start..end).step_by(4) {
                    let model = read_word(system, at);
                    let name = model_name(system, model);
                    if name != dialog.model { continue; }
                    show_nodes(system, &mut moved, model, |node| dialog.draws(&name, node) == part.dialog);
                }
            }
        }
    }
    if !part.top { change(system, &mut moved, bottom + 0x60, &[0; 4]); }
    let menu_top = &mut system.aim_mouse.as_mut().unwrap().menu_top;
    menu_top.batch_next = batch_end;
    menu_top.clip = Some((part.place, part.top));
    set_clip(system, Drawing::MenuTop(next * 8), moved);
    true
}
