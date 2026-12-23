use super::*;

/// it from showing the others, and its words are the strings anchored in
/// its box (`font`), so its box is only where it is placed and taken hold
/// of, never a cut: art reaching past it (a button's frame, a weapon's
/// taller stats card) still shows. Only the game's own cuts (a scrolling
/// list's window) apply. Chapter Results is the first Screen drawn so.
pub(super) fn uncut_layer(index: usize, part: &Part) -> bool {
    UNCUT_BOARDS.contains(&index) && !part.top && bottom_layer_part(index, part.model)
        && !part.model.is_some_and(|layer| LIST_WINDOWS.contains(&(index, layer)))
}

/// Screens whose bottom node layers are drawn whole (`uncut_layer`).
pub(super) const UNCUT_BOARDS: &[usize] = &[17, 26, 28, 32];

/// Lists whose box is their window: the game scrolls their items past it
/// and hides them with a mask mesh in another layer (Fuse's Frame mask),
/// so these alone are still cut at their boxes.
pub(super) const LIST_WINDOWS: &[(usize, &str)] = &[(17, "Weapon A list"), (17, "Weapon B list")];

/// Whether a bottom Board part is one of the Screen's node layers.
pub(super) fn bottom_layer_part(index: usize, model: Option<&str>) -> bool {
    model.is_some_and(|model| bottom_layers(index).iter().any(|&(layer, ..)| layer == model))
}

/// Whether a Board Control is cut at its box and may show the game's text:
/// the Armory's text Controls and every bottom node layer.
pub(super) fn board_text(index: usize, model: Option<&str>) -> bool {
    model.is_some_and(|model| BOARD_TEXT.contains(&model)) || bottom_layer_part(index, model)
}

/// Whether a Board part replays the bottom text pass now. Each replay
/// allocates every glyph its box admits, so a node layer carries text only
/// where it owns some: the Idols List's Row names sit inside the full-screen
/// Background's box and overflowed the buffer once per layer, a black frame.
/// whether an Idols Board layer takes the pointer. The game Orbits on any
/// stylus drag of the bottom screen, and most layers' native boxes cover
/// it, so only the Controls do: the Title bar's arrows, the Zoom bar, Back,
/// AR, and on the List page its Rows, frame and Scroll bar. The PC Orbit is
/// the Idol layer's (idol_view.rs), so the rest can be placed anywhere.
pub(super) fn idols_takes_pointer(model: Option<&str>, list_page: bool) -> bool {
    match model {
        Some("MenColViewlistBt0000" | "MenColViewlistBt0003" | "MenCmnScbar") => list_page,
        Some("Background" | "Controls hint" | "Description" | "Page counter") => false,
        _ => true,
    }
}

/// Fuse Weapons' phase word in its Screen object, written by 0x002C74DC:
/// 0 on entry and after Cancel, 2 and 3 after changing the sort order or
/// its direction (the Board still takes input), 5 asking Fuse or Cancel, 6
/// fusing, 8 asking whether to equip the new weapon. Both questions are
/// drawn by the Fusion dialog model.
pub(super) const FUSE_PHASE: u32 = 0x2B20;

/// whether Fuse Weapons is asking or fusing rather than taking Board input.
pub(super) fn fuse_dialog(phase: u32) -> bool {
    (5..=8).contains(&phase)
}

/// Fuse Weapons' layers that draw only while it asks or fuses. Left out of
/// the Board's frames, the Board replays 14 bottom layers: at 17, the
/// loading after an equip froze, as Powers' entry did with too many
/// replays (any one fewer avoided it).
pub(super) fn fuse_dialog_part(model: Option<&str>) -> bool {
    matches!(model, Some("Fusion dialog" | "Fusion flash" | "Window"))
}

/// Fuse Weapons' layers the game hides while it asks or fuses. Left out
/// then, the dialog's three layers keep the Board at 14 replays: at 17,
/// the first frame of Fuse/Cancel bound no framebuffer (a read of guest
/// 0x1C in 0x00B8C030, from 0x009166E0) and the bottom stopped updating.
pub(super) fn fuse_board_part(model: Option<&str>) -> bool {
    matches!(model, Some("Weapon A scroll bar" | "Weapon B scroll bar" | "Back"))
}

/// whether a Fuse Weapons layer takes the pointer in this phase: the
/// Board's Controls, or only the Fusion dialog while it asks.
pub(super) fn fuse_takes_pointer(model: Option<&str>, phase: u32) -> bool {
    match model {
        Some("Back" | "Weapon A list" | "Weapon B list" | "Weapon A scroll bar" | "Weapon B scroll bar"
            | "Fusion grid" | "Sort order") => !fuse_dialog(phase),
        Some("Fusion dialog") => fuse_dialog(phase),
        _ => false,
    }
}

pub(super) fn board_text_now(index: usize, model: Option<&str>, idols_list: bool, fuse_phase: u32) -> bool {
    // The List's Rows and its frame's page pill carry the List's words.
    if matches!(model, Some("MenColViewlistBt0000" | "MenColViewlistBt0003")) { return idols_list; }
    if !bottom_layer_part(index, model) { return board_text(index, model); }
    match model {
        Some("Page counter" | "Title bar" | "Description") => !idols_list,
        // the Power Portrait's one line of words
        Some("Message") => true,
        // Chapter Results' heart chip shows a weapon's heart value
        Some("Heart chip") => true,
        // I'm Finished!'s hearts lost and held
        Some("Hearts") => true,
        // Fuse Weapons' words belong to whichever of its pages shows
        Some("Sort order") => !fuse_dialog(fuse_phase),
        Some("Fusion dialog") => fuse_dialog(fuse_phase),
        _ => false,
    }
}

/// Explicit node ownership wins over a model's remaining-node group.
pub(super) fn top_layer(layers: &'static [super::screen_transform::TopLayer], model: &str, node: &str) -> Option<&'static str> {
    let owns = |owner: &str| owner.strip_suffix('*').map_or(owner == model, |prefix| model.starts_with(prefix));
    layers.iter().find(|(_, owner, nodes)| owns(owner) && nodes.contains(&node))
        .or_else(|| layers.iter().find(|(_, owner, nodes)| owns(owner) && nodes.is_empty()))
        .map(|&(layer, ..)| layer)
}

/// whether the Screen's heart counter is a top part of its own.
pub(super) fn heart_layout(index: usize) -> bool {
    index < ScreenTransform::scripted_len() && ScreenTransform::scripted(index).layout.heart()
}

/// Armory Controls keep the details card beside them.
pub(super) fn armory_board(index: usize) -> bool {
    index < ScreenTransform::scripted_len() && matches!(ScreenTransform::scripted(index).layout, LayoutKind::Board { .. })
}

/// Whether a Control of a Group Screen has its label from the bottom text
/// pass (`WORD_CONTROLS`).
pub(super) fn word_control(index: usize, model: Option<&str>) -> bool {
    index < ScreenTransform::scripted_len() && super::screen_transform::WORD_CONTROLS.iter()
        .any(|&(screen, control)| screen == ScreenTransform::scripted(index).id && Some(control) == model)
}

/// Armory models drawn with a Control: its cursor and the markers or
/// pieces over it. Replaying the whole Board for each Control exhausts the
/// game's drawing buffer.
pub(super) fn board_companions(model: &str) -> &'static [&'static str] {
    match model {
        "MenEquipBt0120" => &["MenEquipBt0124", "MenEquipBt0125", "MenEquipBt0130", "MenEquipBt0131"],
        "MenEquipBt0203" => &["MenEquipBt0206", "MenEquipBt0220", "MenEquipBt0221"],
        "MenEquipBt0211" => &["MenEquipBt0215"],
        // the Idols List's Cursor moves with its Rows
        "MenColViewlistBt0003" => &["MenColViewlistBt0004", "MenColViewlistBt0005"],
        _ => &[],
    }
}

/// Bottom-screen models whose own meshes overlap and are sorted by depth, so
/// the foreground override (`foreground_materials`) must leave them alone.
/// The Offering's dial: without its depth test, the black silhouette behind
/// the reels covers them and the numbers vanish.
pub(super) const DEPTH_LAYERED: &[&str] = &["MenColGifBt0002", "MenContinueBt0001"];

/// Armory Controls that show the game's text: names, stats, rows and labels.
pub(super) const BOARD_TEXT: &[&str] = &[
    "MenEquipBt0001",
    "MenEquipBt0120", "MenEquipBt0121", "MenEquipBt0122", "MenEquipBt0123",
    "MenEquipBt0204", "MenEquipBt0211", "MenEquipBt0212",
    "MenColViewlistBt0000", "MenColViewlistBt0003",
    "MenColSdtstMusicBt0103",
    "MenColGifBt0002", "MenColGifBt0004",
    "MenColRecordBt0002", "MenColRecordBt0003",
    "MenAlterbuyBt0120", "MenAlterbuyBt0123", "MenAlterbuyBt0130",
    "MenAltersoldBt0120", "MenAltersoldBt0123", "MenAltersoldBt0130",
    "MenStockroomBt0001",
];

/// Chapter Select's layers before its Rows, in editor order: name, whether
/// cut from the top screen (else the bottom), and the source rectangle.
/// The scenery behind them is the backdrop pass. Each part replays its whole screen, so the rectangle is
/// what keeps it from showing the others. The Title is the chapter's name
/// and the Label its "Chapter N" with a cleared chapter's laurels, each the
/// band's height and centred on its words' 3DS anchor, so that they can be
/// stacked; the
/// Picture holds the art with its torn edges and shadow; the Stats hold the
/// records' column, from the widest label ("Highest Intensity Cleared:") to
/// the end of a cleared chapter's "(Challenging)"; Back reaches the
/// screen's left edge, where its arrow starts. The Band is the rainbow and
/// its dark rule between the corner decorations, stretched across the
/// window behind the Title. The Board is the grey board the 3DS hides
/// behind its picture, widened into a card behind the picture and records
/// so that it covers its own 3DS place. `kiu/menu-layout.toml` alone says
/// where they go; unruled, `layout` shows them as the 3DS arranges them.
pub(super) const CHAPTER_LAYERS: [(&str, bool, [f32; 4]); 8] = [
    ("Title", true, [110.0, 18.0, 233.15, 50.0]),
    ("Picture", true, [54.0, 68.0, 304.0, 98.0]),
    ("Stats", true, [36.0, 168.0, 276.0, 64.0]),
    ("Back", false, [0.0, 190.0, 64.0, 50.0]),
    ("Hint strip", false, [200.0, 186.0, 90.0, 26.0]),
    ("Band", true, [40.0, 27.0, 320.0, 41.0]),
    ("Board", true, [52.0, 70.0, 320.0, 112.0]),
    ("Label", true, [13.2, 18.0, 96.8, 50.0]),
];
pub(super) const CHAPTER_TITLE: usize = 0;
#[cfg(test)]
pub(super) const CHAPTER_PICTURE: usize = 1;
#[cfg(test)]
pub(super) const CHAPTER_STATS: usize = 2;
pub(super) const CHAPTER_BAND: usize = 5;
pub(super) const CHAPTER_BOARD: usize = 6;
pub(super) const CHAPTER_LABEL: usize = 7;

/// whether a Chapter Select layer is scenery: drawn from the backdrop's
/// nodes, without words, under the other layers.
pub(super) fn chapter_scenery(index: usize) -> bool {
    matches!(index, CHAPTER_BAND | CHAPTER_BOARD)
}

/// whether `index` is a Screen laid out as Chapter Select: a scrolling row
/// of chapters under Layers cut from its own top screen.
pub(crate) fn chapter_select(index: usize) -> bool {
    index < ScreenTransform::scripted_len() && matches!(ScreenTransform::scripted(index).layout, LayoutKind::Chapter)
}

/// Editor overrides are kept for a 400-wide top screen. Wider, a box keeps
/// its share of the room between the edges, or its gap to the edge it
/// overhangs; one spanning the screen stretches. Narrower, it shrinks
/// evenly, keeping its share of the room vertically too.
pub fn seat_override(to: [f32; 4], width: f32) -> [f32; 4] {
    let scale = (width / 400.0).min(1.0);
    let [x, w] = seat_axis(to[0], to[2], 400.0, width, scale);
    let [y, h] = seat_axis(to[1], to[3], 240.0, 240.0, scale);
    [x, y, w, h]
}

pub(super) fn seat_axis(at: f32, size: f32, from: f32, to: f32, scale: f32) -> [f32; 2] {
    if size >= from { return [at * to / from, size * to / from]; }
    let shown = size * scale;
    let at = if at < 0.0 { at } else if at > from - size { at + (to - shown) - (from - size) } else { at / (from - size) * (to - shown) };
    [at, shown]
}

/// The inverse of `seat_override`: a box placed at `width`, kept at 400.
#[cfg(test)]
pub(super) fn unseat_override(to: [f32; 4], width: f32) -> [f32; 4] {
    let scale = (width / 400.0).min(1.0);
    let [x, w] = unseat_axis(to[0], to[2], 400.0, width, scale);
    let [y, h] = unseat_axis(to[1], to[3], 240.0, 240.0, scale);
    [x, y, w, h]
}

#[cfg(test)]
pub(super) fn unseat_axis(at: f32, shown: f32, from: f32, to: f32, scale: f32) -> [f32; 2] {
    if shown >= to { return [at * from / to, shown * from / to]; }
    let size = (shown / scale).min(from - 0.01);
    let at = if at < 0.0 { at } else if at > to - shown { at - (to - shown) + (from - size) } else { at / (to - shown) * (from - size) };
    [at, size]
}

/// File Select's layers, by index, as the editor names them.
pub(super) const FILE_SELECT_NAMES: [&str; 20] = [
    "Book I", "Book II", "Book III", "Back", "How to Play", "HOME hint", "Player information Board", "Bottom-screen background",
    "Paper background", "Coloured ribbons", "Top-left decoration", "Bottom-left decoration", "Bottom-right decoration",
    "Right-edge decoration", "Feather decoration", "Coloured crest",
    "Play time", "Player name", "Completion", "Current chapter",
];

/// a name as a key's words: lower case, spaces as dashes.
pub(super) fn kebab(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

/// a Layer's key before repeats are numbered (ADR 0019): its model's name,
/// with its nodes for a node layer, or the port's fixed name for a layer
/// with no model of its own.
pub(super) fn layer_key_base(screen: usize, index: usize, part: &Part) -> String {
    if part.dialog { return "dialog".to_owned(); }
    if part.backdrop { return if details_of(screen) { "details-card" } else { "top-screen" }.to_owned(); }
    if part.chapter { return CHAPTER_LAYERS.get(index).map_or_else(|| "row".to_owned(), |&(name, ..)| kebab(name)); }
    if let Some(group) = part.idol { return kebab(group.name()); }
    let file_select = screen < ScreenTransform::scripted_len() && matches!(ScreenTransform::scripted(screen).layout, LayoutKind::FileSelect);
    let Some(label) = part.model else {
        if file_select { return kebab(FILE_SELECT_NAMES.get(index).copied().unwrap_or("board")); }
        if screen == CHOICE_BOX && index == 0 { return "caption".to_owned(); }
        return if part.top { "hint" } else { "controls" }.to_owned();
    };
    let node_key = |&(_, model, nodes): &super::screen_transform::TopLayer| {
        if nodes.is_empty() { model.to_owned() } else { format!("{model}:{}", nodes.join("+")) }
    };
    if part.top {
        if let Some(layer) = top_layers(screen).iter().find(|&&(name, ..)| name == label) {
            // pieces cut from one mesh have only their names to tell them apart
            return if split_piece(screen, label) && top_cut(screen, Some(label)).is_some() { format!("{}@{}", node_key(layer), kebab(label)) } else { node_key(layer) };
        }
        if word_layer(screen, Some(label)) { return format!("words:{}", kebab(label)); }
        if let Some((_, model, _)) = texture_layer(screen, Some(label)) { return format!("{model}:texture"); }
    } else if let Some(layer) = bottom_layers(screen).iter().find(|&&(name, ..)| name == label) {
        return node_key(layer);
    }
    label.to_owned()
}

/// numbers repeated keys `#2`, `#3`, in order.
pub(super) fn number_keys(bases: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    bases.into_iter().map(|base| {
        let count = seen.entry(base.clone()).or_insert(0);
        *count += 1;
        if *count == 1 { base } else { format!("{base}#{count}") }
    }).collect()
}

/// the Scripted Menus' registry length: Screens are indexed below it.
pub fn scripted_screens() -> usize {
    ScreenTransform::scripted_len()
}

/// a Scripted Menu's name in GLOSSARY.md's Screens table, which layouts are
/// saved by.
pub fn scripted_screen_name(screen: usize) -> Option<&'static str> {
    (screen < ScreenTransform::scripted_len()).then(|| ScreenTransform::scripted(screen).id.name())
}

/// the Scripted Menu a saved name means: the row its edits are kept under
/// (Idol Toss's, `screen_of_row`).
pub fn scripted_screen_named(name: &str) -> Option<usize> {
    (0..ScreenTransform::scripted_len()).map(screen_of_row).find(|&screen| ScreenTransform::scripted(screen).id.name() == name)
}

/// Static per-Screen metadata derived once from the 400-wide default layout.
pub(super) struct ScreenMeta {
    pub(super) keys: Vec<String>,
    pub(super) roles: Vec<Role>,
    pub(super) design_sizes: Vec<[f32; 2]>,
}

pub(super) fn screen_meta(screen: usize) -> Option<&'static ScreenMeta> {
    static CACHE: std::sync::OnceLock<Vec<ScreenMeta>> = std::sync::OnceLock::new();
    let all = CACHE.get_or_init(|| {
        (0..ScreenTransform::scripted_len()).map(|screen| {
            let parts = layout(screen, 400.0).1;
            let keys = number_keys(parts.iter().enumerate().map(|(index, part)| layer_key_base(screen, index, part)));
            let roles = parts.iter().enumerate().map(|(index, part)| part_role(screen, index, part)).collect();
            let design_sizes = parts.iter().map(|part| [part.place.to[2], part.place.to[3]]).collect();
            ScreenMeta { keys, roles, design_sizes }
        }).collect()
    });
    all.get(screen)
}

/// a Scripted Menu's Layer keys, by part index, as the port lays it out.
/// Chapter Select's Rows come after these (`scripted_layer_key`).
pub fn scripted_layer_keys(screen: usize) -> Vec<String> {
    screen_meta(screen).map_or_else(Vec::new, |meta| meta.keys.clone())
}

/// a Scripted Menu's Layers split out of another, in the order they came
/// (`TOP_SPLITS`): each one's key and the key of the Layer it came from.
pub fn scripted_split_layers(screen: usize) -> Vec<(String, String)> {
    let parts = layout(screen, 400.0).1;
    let keys = scripted_layer_keys(screen);
    let file_select = screen < ScreenTransform::scripted_len() && matches!(ScreenTransform::scripted(screen).layout, LayoutKind::FileSelect);
    let key = |name: &str| parts.iter().position(|part| part.top
        && match name {
            super::screen_transform::LEFTOVER => part.backdrop,
            super::screen_transform::HINT => is_hint(part),
            "Player information Board" if file_select => part.model.is_none(),
            name => part.model == Some(name),
        }).map(|at| keys[at].clone());
    screen_rows(super::screen_transform::TOP_SPLITS, screen)
        .flat_map(|(parent, pieces)| pieces.iter().filter_map(move |&piece| Some((piece, parent))))
        .filter_map(|(piece, parent)| Some((key(piece)?, key(parent)?))).collect()
}

/// a Scripted Menu's word Layers that lie on another Layer's art
/// (`WORD_BASES`): each one's key and that Layer's.
pub fn scripted_word_bases(screen: usize) -> Vec<(String, String)> {
    let parts = layout(screen, 400.0).1;
    let keys = scripted_layer_keys(screen);
    let key = |name: &str| parts.iter().position(|part| part.top && part.model == Some(name)).map(|at| keys[at].clone());
    screen_rows(super::screen_transform::WORD_BASES, screen)
        .flat_map(|(base, words)| words.iter().filter_map(move |&word| Some((word, base))))
        .filter_map(|(word, base)| Some((key(word)?, key(base)?))).collect()
}

/// one Layer's key, Chapter Select's Rows (`row`, `row#2`, ...) included.
pub fn scripted_layer_key(screen: usize, index: usize) -> Option<String> {
    let meta = screen_meta(screen)?;
    if let Some(key) = meta.keys.get(index) { return Some(key.clone()); }
    chapter_select(screen).then(|| match index - meta.keys.len() { 0 => "row".to_owned(), row => format!("row#{}", row + 1) })
}

/// the part index a saved key means on the port's layout now, if it has it.
pub fn scripted_layer_index(screen: usize, key: &str) -> Option<usize> {
    let meta = screen_meta(screen)?;
    if let Some(index) = meta.keys.iter().position(|known| known == key) { return Some(index); }
    if !chapter_select(screen) { return None; }
    let row = match key.strip_prefix("row") {
        Some("") => 1,
        Some(number) => number.strip_prefix('#')?.parse::<usize>().ok().filter(|&row| row >= 2)?,
        None => return None,
    };
    Some(meta.keys.len() + row - 1)
}

/// the Role a layer's name suggests: Background, Hint, Decoration,
/// Information or Board, or `otherwise`.
pub(super) fn role_named(name: &str, otherwise: Role) -> Role {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if has(&["background", "backdrop", "paper", "sky", "hall"]) { Role::Background }
    else if has(&["hint"]) { Role::Hint }
    else if has(&["frame", "fade", "mask", "flash", "sparkle", "shadow", "ornament", "decoration", "flourish", "ribbon", "rays", "rings", "crest", "border", "rainbow", "ink wash", "cursor"]) { Role::Decoration }
    else if has(&["board"]) { Role::Board }
    else if has(&["title", "description", "counter", "message", "number", "badge", "card", "stats", "label", "total", "price", "value"]) { Role::Information }
    else { otherwise }
}

/// a layer's Role inferred from what it is today (ADR 0019 step 1): it is
/// stored and shown, and decides nothing yet.
pub(super) fn part_role(screen: usize, index: usize, part: &Part) -> Role {
    if part.dialog { return Role::Control; }
    if part.backdrop { return if details_of(screen) { Role::Information } else { Role::Background }; }
    if part.chapter {
        return match CHAPTER_LAYERS.get(index).map(|&(name, ..)| name) {
            None | Some("Back") => Role::Control,
            Some("Hint strip") => Role::Hint,
            Some("Band") => Role::Background,
            Some("Board") => Role::Board,
            Some(_) => Role::Information,
        };
    }
    if let Some(group) = part.idol {
        return match group { IdolGroup::Counters => Role::Information, IdolGroup::Fountain => Role::Decoration, _ => Role::Control };
    }
    let file_select = screen < ScreenTransform::scripted_len() && matches!(ScreenTransform::scripted(screen).layout, LayoutKind::FileSelect);
    if file_select {
        return match index { 0..=4 => Role::Control, 5 => Role::Hint, 6 | 16..=19 => Role::Information, 7 | 8 => Role::Background, _ => Role::Decoration };
    }
    // a bottom-screen part drawn over most of the screen is the panel the
    // Controls sit on, not one of them; the weapon list is one all the same
    let [_, _, from_width, from_height] = part.place.from;
    if !part.top && part.model != Some(WEAPON_LIST_ROWS) && from_width * from_height >= 0.75 * 320.0 * 240.0 {
        return Role::Board;
    }
    let Some(label) = part.model else {
        return if part.top { Role::Hint } else if screen == CHOICE_BOX && index == 0 { Role::Information } else { Role::Board };
    };
    if part.top {
        if label == "MenCmnUpHeart0000" { return Role::Information; }
        if super::screen_transform::HINT_BACKING.contains(&label) { return Role::Hint; }
        if hint_word(screen, Some(label)) { return Role::Hint; }
        if word_layer(screen, Some(label)) { return Role::Information; }
        // a piece is placed as the layer it was split from is
        let label = split_from(screen, Some(label)).filter(|parent| !parent.is_empty()).unwrap_or(label);
        return role_named(label, Role::Decoration);
    }
    if matches!(label, "MenAltersoldBt0121" | "MenAltersoldBt0124" | "MenAltersoldBt0125" | "MenAlterbuyBt0131") {
        return Role::Decoration;
    }
    if bottom_layers(screen).iter().any(|&(name, ..)| name == label) { return role_named(label, Role::Control); }
    Role::Control
}

/// a Scripted Menu's Layers' Roles, by part index (`scripted_layer_keys`).
pub fn scripted_layer_roles(screen: usize) -> Vec<Role> {
    screen_meta(screen).map_or_else(Vec::new, |meta| meta.roles.clone())
}

/// a Scripted Menu's Layers at a top `width` using pre-indexed `ScreenEdits`.
pub(super) fn scripted_layers_with_edits(screen: usize, width: f32, edits: Option<&ScreenEdits>) -> Vec<super::layout_check::CheckedLayer> {
    let Some(meta) = screen_meta(screen) else { return Vec::new() };
    let mut parts = layout(screen, width).1;
    seat_parts(screen, width, &mut parts, edits);
    let boards = edits.map_or_else(Vec::new, ScreenEdits::boards);
    parts.iter().enumerate().map(|(index, part)| {
        let rule = edits.and_then(|e| e.rules.get(&index).copied());
        let visible = part.visible && !edits.is_some_and(|e| e.hidden.contains(&index));
        let role = rule.map_or_else(|| meta.roles.get(index).copied().unwrap_or(Role::Control), |rule| rule.role);
        let mut layer = super::layout_check::CheckedLayer::new(index, meta.keys.get(index).cloned().unwrap_or_default(), role, part.place.to, visible, rule, width);
        layer.board = boards.iter().find(|&&(child, _)| child == index).map(|&(_, board)| board);
        layer
    }).collect()
}

/// a Scripted Menu's Layers at a top `width`, as the port lays them out
/// with `overrides` and `hidden` over it, for Check all widths. The parts
/// only the running game adds (a Dialog, Chapter Select's Rows) are not
/// among them.
pub fn scripted_layers_at(screen: usize, width: f32, overrides: &[(usize, usize, LayerRule)], hidden: &[(usize, usize)], parents: &[(usize, usize, usize)]) -> Vec<super::layout_check::CheckedLayer> {
    let edits = ScreenEdits::from_flat(screen, overrides, hidden, parents);
    scripted_layers_with_edits(screen, width, Some(&edits))
}

/// Check all widths for a Scripted Menu with `overrides`, `hidden` and
/// its Controls' Boards.
pub fn check_scripted_screen(screen: usize, overrides: &[(usize, usize, LayerRule)], hidden: &[(usize, usize)], parents: &[(usize, usize, usize)]) -> Vec<super::layout_check::Problem> {
    let edits = ScreenEdits::from_flat(screen, overrides, hidden, parents);
    super::layout_check::check(|width| scripted_layers_with_edits(screen, width, Some(&edits)))
}

/// the Role of a layer the port has now, Chapter Select's Rows included.
pub(super) fn layer_role(screen: usize, index: usize) -> Role {
    screen_meta(screen).and_then(|meta| meta.roles.get(index).copied()).unwrap_or(Role::Control)
}

/// at most this many copies of a tiled Background are replayed.
pub(super) const MOST_TILES: usize = 64;

/// `order` with each tiled Background's step repeated once per copy, and
/// the copy's box for every step (none for the rest).
pub(super) fn tile_order(width: f32, order: Vec<usize>, edits: Option<&ScreenEdits>) -> (Vec<usize>, Vec<Option<[f32; 4]>>) {
    let mut steps = Vec::with_capacity(order.len());
    let mut places = Vec::with_capacity(order.len());
    for part in order {
        let rule = edits.and_then(|e| e.rules.get(&part).copied())
            .filter(|rule| rule.role == Role::Background);
        let tiles = rule.map_or_else(Vec::new, |rule| rule.tiles(width));
        if tiles.is_empty() {
            steps.push(part);
            places.push(None);
            continue;
        }
        for tile in tiles.into_iter().take(MOST_TILES) {
            steps.push(part);
            places.push(Some(tile));
        }
    }
    (steps, places)
}

/// puts `screen`'s parts at `width` where their rules say: each edited
/// layer's rule over the port's layout, a Control in a Board inside the
/// Board's box.
pub(super) fn seat_parts(screen: usize, top: impl Into<zakuro_gpu::TopSize>, parts: &mut [Part], edits: Option<&ScreenEdits>) {
    let size = top.into();
    let width = size.width;
    let bounds = size.bounds();
    for (index, part) in parts.iter_mut().enumerate() {
        let rule = edits.and_then(|e| e.rules.get(&index).copied());
        if let Some(rule) = rule {
            part.place.to = rule.resolve_in(bounds, [400.0, 240.0]);
        } else if part.chapter && !part.top {
            part.place.to[1] -= bounds[1];
        } else if screen_meta(screen).and_then(|meta| meta.roles.get(index).copied()).unwrap_or_else(|| part_role(screen, index, part)) == Role::Background && part.place.to == [0.0, 0.0, width, 240.0] {
            part.place.to = bounds;
        }
    }
    if let Some(edits) = edits {
        for (child, board) in edits.boards() {
            let Some(&rule) = edits.rules.get(&child) else { continue };
            let Some(within) = parts.get(board).map(|part| part.place.to) else { continue };
            let design = edits.board_design(screen, board);
            if let Some(part) = parts.get_mut(child) { part.place.to = rule.resolve_in(within, design); }
        }
    }
    // the Armory Driver follows the card and Back wherever their rules put them
    if let Some(weapon) = armory_wide(screen) {
        drive_armory(screen, width, weapon, parts, |part| edits.is_some_and(|e| e.rules.contains_key(&part)));
    }
}

pub(super) fn layout(index: usize, width: f32) -> (Placement, Vec<Part>) {
    let extra = index.checked_sub(ScreenTransform::scripted_len());
    let kind = extra.is_none().then(|| ScreenTransform::scripted(index).layout);
    if chapter_select(index) {
        let native = Placement { from: [0.0, 0.0, 400.0, 240.0], to: [0.0, 0.0, width, 240.0] };
        let scale = 0.48_f32.min((width - 16.0) / 400.0);
        let details = [(width - 400.0 * scale) * 0.5, 4.0];
        let controls = [(width - 320.0 * scale) * 0.5, 122.0];
        // Each layer is cut from the same screen's drawing and starts where
        // the whole screen, shrunk, put it.
        let cut = |origin: [f32; 2], from: [f32; 4]| Placement {
            from, to: [origin[0] + from[0] * scale, origin[1] + from[1] * scale, from[2] * scale, from[3] * scale],
        };
        let part = |top: bool, place: Placement| Part { visible: true, backdrop: false, chapter: true, dialog: false, idol: None, top, model: None, place };
        let parts = CHAPTER_LAYERS.iter().map(|&(_, top, from)| part(top, cut(if top { details } else { controls }, from))).collect();
        return (native, parts);
    }
    let hint = match extra {
        Some(kind) => hint_extra(kind),
        None => kind.and_then(LayoutKind::hint),
    };
    let mut area = [0.0, 0.0, width, 240.0];
    if let Some([_, y, _, height]) = hint {
        area[1] = if y == 0.0 { height * HINT_SCALE } else { 0.0 };
        area[3] -= height * HINT_SCALE;
    }
    let groups = kind.map_or(&[][..], LayoutKind::group);
    let details = kind.is_none_or(LayoutKind::details);
    // The original top scene is the backdrop, never a thumbnail or a
    // cropped panel. Text is replayed separately without any scene meshes.
    let mut native = Placement { from: [0.0, 0.0, 400.0, 240.0], to: [0.0, 0.0, width, 240.0] };
    let mut controls = area;
    if details {
        // Actual weapon/file information remains a complete, proportional
        // card beside its controls. Scenery-only pages need no such card.
        let body = hint.map_or([0.0, 0.0, 400.0, 240.0], |[_, y, _, height]|
            [0.0, if y == 0.0 { height } else { 0.0 }, 400.0, 240.0 - height]);
        if width >= 240.0 * 16.0 / 9.0 - 0.01 {
            native = fitted(body, [area[0], area[1], width / 3.0, area[3]]);
            controls = [width / 3.0 + 4.0, area[1], width * 2.0 / 3.0 - 4.0, area[3]];
        } else {
            native = fitted(body, [area[0], area[1], width, area[3] / 3.0]);
            controls = [area[0], area[1] + area[3] / 3.0 + 4.0, width, area[3] * 2.0 / 3.0 - 4.0];
        }
    }
    let mut parts = Vec::new();
    if matches!(kind, Some(LayoutKind::FileSelect)) {
        parts.reserve(20);
        let mut board = fitted([0.0, 0.0, 320.0, 240.0], controls);
        for axis in 0..2 {
            board.to[axis] += board.to[axis + 2] * (1.0 - CONTROL_SCALE) * 0.5;
            board.to[axis + 2] *= CONTROL_SCALE;
        }
        for (model, from) in groups.iter().map(|&(model, from)| (Some(model), from))
            .chain([(Some("MenDemoBt0000"), [50.0, 195.0, 135.0, 45.0])]) {
            let [x, y] = board.map_point([from[0], from[1]]);
            let to = [x, y, from[2] * board.to[2] / 320.0, from[3] * board.to[3] / 240.0];
            parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: false, model, place: Placement { from, to } });
        }
        parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: true, model: None, place: native });
        parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: false, model: None, place: board });
        for model in ["NN_U0000", "NN_U0004", "NN_U0005", "NN_U0003", "NN_U0006", "NN_U0007_1", "NN_U0007", "NN_U0009"] {
            parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: true, model: Some(model), place: native });
        }
        for (name, _) in top_words(index) {
            parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: true, model: Some(name), place: native });
        }
        return (native, parts);
    }
    if kind.is_some_and(LayoutKind::heart) {
        parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: true, model: Some("MenCmnUpHeart0000"), place: fitted([300.0, 138.0, 100.0, 78.0], [0.0, 0.0, 70.0 * CONTROL_SCALE, 55.0 * CONTROL_SCALE]) });
    }
    if !groups.is_empty() && !armory_board(index) { controls = [0.0, 0.0, width, 240.0]; }
    if matches!(kind, Some(LayoutKind::Idol)) {
        let counter_scale = 0.7_f32.min((width - 16.0) / 160.0);
        for (group, from, to) in [
            (IdolGroup::Counters, [0.0, 0.0, IDOL_COUNTERS_WIDTH, 72.0], [0.0, 14.0, IDOL_COUNTERS_WIDTH * counter_scale, 72.0 * counter_scale]),
            (IdolGroup::Back, [0.0, 190.0, 60.0, 50.0], [8.0, 202.0, 36.0, 30.0]),
            (IdolGroup::Launcher, IDOL_LAUNCHER, idol_toss(width).to_box(IDOL_LAUNCHER)),
        ] {
            parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: Some(group), top: false, model: None, place: Placement { from, to } });
        }
    } else if groups.is_empty() {
        parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: false, model: None, place: {
            let mut place = fitted([0.0, 0.0, 320.0, 240.0], controls);
            for axis in 0..2 {
                place.to[axis] += place.to[axis + 2] * (1.0 - CONTROL_SCALE) * 0.5;
                place.to[axis + 2] *= CONTROL_SCALE;
            }
            place
        } });
    } else if board_cut(index) {
        // Dynamic labels and slider pieces share native models. Crop each
        // Control from the same Board rather than separating those meshes.
        let mut board = fitted([0.0, 0.0, 320.0, 240.0], controls);
        for axis in 0..2 {
            board.to[axis] += board.to[axis + 2] * (1.0 - CONTROL_SCALE) * 0.5;
            board.to[axis + 2] *= CONTROL_SCALE;
        }
        for &(name, from) in groups {
            let [x, y] = board.map_point([from[0], from[1]]);
            let to = [x, y, from[2] * board.to[2] / 320.0, from[3] * board.to[3] / 240.0];
            parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: false, model: Some(name), place: Placement { from, to } });
        }
        if index == 11 { parts[0].model = None; }
    } else if kind.is_some_and(LayoutKind::heart) {
        let original_height = 240.0 - hint.map_or(0.0, |hint| hint[3] * 0.7);
        let scale = (original_height / 240.0).min(controls[2] / 320.0).min(1.0) * CONTROL_SCALE;
        let hint_scale = HINT_SCALE.min(width / 400.0);
        let hint_height = hint.map_or(0.0, |h| h[3] * hint_scale);
        let baseline = 240.0 - hint_height - 2.0;
        let mo_size = [242.0 * scale, 164.0 * scale];
        let mo_x = (width - mo_size[0]) * 0.5;
        for &(name, from) in groups {
            let size = [from[2] * scale, from[3] * scale];
            let to = match name {
                "MenSgHomeBt0002" => [mo_x, baseline - size[1], size[0], size[1]],
                "MenSgHomeBt0001" => [mo_x - size[0] + 4.0 * scale, baseline - size[1], size[0], size[1]],
                "MenSgHomeBt0003" => [mo_x + mo_size[0] - 14.0 * scale, baseline - size[1], size[0], size[1]],
                "MenSgHomeBt0004" => [width - size[0], 0.0, size[0], size[1]],
                "MenSgHomeBt0005" => [width - size[0], 240.0 - size[1], size[0], size[1]],
                "MenSgHomeBt0006" => [48.0 * scale + 4.0, 240.0 - size[1], size[0], size[1]],
                "MenSgHomeBt9999" => [0.0, 240.0 - size[1], size[0], size[1]],
                _ => [0.0, 0.0, size[0], size[1]],
            };
            parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: false, model: Some(name), place: Placement { from, to } });
        }
    } else {
        let original_height = 240.0 - hint.map_or(0.0, |hint| hint[3] * 0.7);
        let scale = (original_height / 240.0).min(controls[2] / 320.0).min(1.0) * CONTROL_SCALE;
        for &(name, from) in groups {
            // Preserve each button's position between its original edges.
            // A box touching an edge stays flush with that edge as it shrinks.
            // a box as wide or tall as the screen has no edge to keep: it is centred
            let keep = |at: f32, room: f32| if room < 1.0 { 0.5 } else { at / room };
            let anchor = [keep(from[0], 320.0 - from[2]), keep(from[1], 240.0 - from[3])];
            let size = [from[2] * scale, from[3] * scale];
            let bottom = if name == "MenSgHomeBt0006" { hint.map_or(0.0, |hint| hint[3] * HINT_SCALE + 4.0) } else { 0.0 };
            let to = [controls[0] + (controls[2] - size[0]) * anchor[0],
                controls[1] + (controls[3] - bottom - size[1]) * anchor[1], size[0], size[1]];
            parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: false, model: Some(name), place: Placement { from, to } });
        }
    }
    let mut hint_place = None;
    if let Some(mut from) = hint {
        let scale = if matches!(kind, Some(LayoutKind::Idol)) {
            // Keep both complete hint lines readable, with room for Back
            // in narrow windows and for the dialog above the text.
            from = [0.0, 175.0, 400.0, 45.0];
            0.6_f32.min((width - 88.0) / from[2])
        } else { HINT_SCALE.min(width / from[2]) };
        let height = from[3] * scale;
        let place = Placement { from, to: [(width - from[2] * scale) * 0.5, if from[1] == 0.0 { 0.0 } else { 240.0 - height }, from[2] * scale, height] };
        hint_place = Some(place);
        parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: true, model: None, place });
    }
    // Last, so adding it kept every other layer's saved index.
    parts.push(Part { visible: true, backdrop: true, chapter: false, dialog: false, idol: None, top: true, model: None, place: native });
    if matches!(kind, Some(LayoutKind::Idol)) {
        // After the backdrop, so the earlier layers' saved indices are kept.
        for (group, place) in [
            (IdolGroup::Fountain, Placement { from: IDOL_FOUNTAIN, to: idol_toss(width).to_box(IDOL_FOUNTAIN) }),
            (IdolGroup::Eggs, idol_eggs(width)),
        ] {
            parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: Some(group), top: false, model: None, place });
        }
    }
    // After the backdrop, so Gear's earlier saved indices are kept; back to front.
    // A hint's backing sits under the hint's words, where the game draws it.
    let top_layers = kind.map_or(&[][..], LayoutKind::top_layers);
    let mut pieces = Vec::new();
    for (at, &(layer, ..)) in top_layers.iter().enumerate() {
        // Several models can supply the same Layer as the Cursor moves.
        if top_layers[..at].iter().any(|&(earlier, ..)| earlier == layer) { continue; }
        // `TOP_SPLITS`: after the layers there were before
        if split_piece(index, layer) { pieces.push(layer); continue; }
        let place = hint_place.filter(|_| super::screen_transform::HINT_BACKING.contains(&layer)).unwrap_or(native);
        parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: true, model: Some(layer), place });
    }
    // After the node layers, so their saved indices are kept.
    for &(layer, _, from) in kind.map_or(&[][..], LayoutKind::texture_layers) {
        parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: true, model: Some(layer), place: Placement { from, to: native.to_box(from) } });
    }
    for layer in pieces.into_iter().chain(top_words(index).map(|(layer, _)| layer)) {
        let place = hint_place.filter(|_| hint_word(index, Some(layer))).unwrap_or(native);
        parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: true, model: Some(layer), place });
    }
    if let Some(weapon) = armory_wide(index) {
        native = arrange_armory(index, width, weapon, &mut parts);
    }
    (native, parts)
}

/// The Armory Screens laid out across the window: Convert to Hearts, Fuse
/// Weapons, Powers, Weapons and Categories, with the native top-screen box
/// (in the 3DS top screen's pixels) that holds the weapon and its shadow, if
/// the Screen places it through the Armory Driver.
pub(super) fn armory_wide(index: usize) -> Option<Option<[f32; 4]>> {
    match index {
        16 | 17 | 18 => Some(None),
        19 => Some(Some(ARMORY_WEAPON_LIST)),
        20 => Some(Some(ARMORY_WEAPON_CATEGORY)),
        _ => None,
    }
}

/// The weapon and its shadow on Armory — Categories' and Armory — Weapons'
/// top screens, measured by drawing them alone.
pub(super) const ARMORY_WEAPON_CATEGORY: [f32; 4] = [150.0, 64.0, 206.0, 108.0];
pub(super) const ARMORY_WEAPON_LIST: [f32; 4] = [0.0, 96.0, 220.0, 114.0];
/// The weapon list's Rows and its page bar, where the game's window for the
/// list's words ends, and where the eighth Row does.
pub(super) const WEAPON_LIST_ROWS: &str = "MenEquipBt0120";
pub(super) const WEAPON_PAGES: &str = "MenEquipBt0122";
pub(super) const WEAPON_WINDOW_END: f32 = 192.0;
pub(super) const WEAPON_LIST_END: f32 = 216.0;
/// The eighth Row's height, up to the seventh.
pub(crate) const EIGHTH_ROW: f32 = WEAPON_LIST_END - WEAPON_WINDOW_END;
/// Room between the window's edges and the Armory's groups.
pub(super) const ARMORY_MARGIN: f32 = 6.0;

/// whether a part is an Armory Screen's standalone Back button (Fuse Weapons'
/// Back sits inside its Frame and stays with the Board).
pub(super) fn armory_back(part: &Part) -> bool {
    matches!(part.model, Some("MenEquipBt9999" | "MenAltersoldBt9999"))
}

/// whether the Armory Driver places a top part: the weapon, its shadow and
/// its flash on a Screen that shows one, and the hint (except on Fuse Weapons,
/// where the hint and Result bar have rules in the right-half Room).
pub(super) fn armory_driven(screen: usize, weapon: Option<[f32; 4]>, part: &Part) -> bool {
    if screen == 17 {
        return false;
    }
    part.top && match part.model {
        Some("Weapon" | "Weapon shadow" | "Equip flash") => weapon.is_some(),
        None => !part.backdrop,
        _ => false,
    }
}

/// the Room's size down where a rule in a Room `room` tall shrinks by
/// `ratio` exactly: `room / size == ratio` in f32, as the Armory's Board
/// was shrunk before ADR 0019's rules.
pub(super) fn room_height_for(room: f32, ratio: f32) -> f32 {
    let guess = room / ratio;
    (-8_i32..=8).map(|step| f32::from_bits((guess.to_bits() as i32 + step) as u32))
        .find(|&size| room / size == ratio).unwrap_or(guess)
}

/// An Armory Screen's Layers as rules (ADR 0019), by part index, for parts
/// laid out at 400 (`layout`): the paper spans the window. The Board's
/// Controls keep their places among each other at one scale in the left
/// half's Room, 6 pixels in from its edges, Fit both: as wide as the half,
/// as tall as leaves room for Back (when standalone), never past their own
/// size. Standalone Back sits in the same Room's bottom-left corner, at most
/// 0.6 of its size. The top screen's card and the words, cards and boards on
/// it sit in the right half's Room. The weapon and the hint (where driven)
/// are the Armory Driver's.
///
/// The weapon list's page bar is placed lower than the bottom screen has it,
/// under the eighth Row (`weapon_rows`) that the game keeps behind it.
pub(super) fn armory_part_rules(screen: usize, weapon: Option<[f32; 4]>, parts: &[Part]) -> Vec<(usize, LayerRule)> {
    let margin = ARMORY_MARGIN;
    let column = |left: Edge, right: Edge, top: f32, size: [f32; 2]| Room { left, top: Edge { share: 0.0, px: top }, right, bottom: Edge { share: 1.0, px: -margin }, size };
    let role = |index: usize, part: &Part| match part_role(screen, index, part) {
        // only the paper is drawn at the back
        Role::Background if !armory_paper(screen, part) => Role::Decoration,
        role => role,
    };
    let mut rules = Vec::new();
    // the Board: every Control but standalone Back, kept together at one scale
    let board = |part: &Part| !part.top && !armory_back(part);
    let placed = |part: &Part| {
        let [x, y, w, h] = part.place.from;
        [x, if part.model == Some(WEAPON_PAGES) { WEAPON_LIST_END } else { y }, w, h]
    };
    let bounds = parts.iter().filter(|part| board(part)).fold(None, |bounds: Option<[f32; 4]>, part| {
        let [x, y, w, h] = placed(part);
        Some(bounds.map_or([x, y, x + w, y + h], |[left, top, right, bottom]| [left.min(x), top.min(y), right.max(x + w), bottom.max(y + h)]))
    });
    let has_back = parts.iter().any(|part| armory_back(part));
    let back = parts.iter().find(|part| armory_back(part)).map_or([0.0; 4], |part| part.place.from);
    let room_height = 240.0 - margin * 2.0;
    let (left_half, right_half) = (Edge { share: 0.5, px: -margin }, Edge { share: 0.5, px: margin });
    let (start, end) = (Edge { share: 0.0, px: margin }, Edge { share: 1.0, px: -margin });
    let [left, top, right, bottom] = bounds.unwrap_or([0.0, 0.0, 320.0, 240.0]);
    let board_room_height = if has_back {
        room_height_for(room_height, (240.0 - margin * 3.0 - back[3] * 0.6) / (bottom - top))
    } else {
        bottom - top
    };
    let room = column(start, left_half, margin, [right - left, board_room_height]);
    for (index, part) in parts.iter().enumerate() {
        let [x, y, w, h] = placed(part);
        let rule = if board(part) {
            LayerRule::new(role(index, part), Anchor::TOP_LEFT, [x - left, y - top], [w, h], ScaleMode::FitBoth, true).in_room(room)
        } else if armory_back(part) {
            let anchor = Anchor { h: Horizontal::Left, v: Vertical::Bottom };
            LayerRule::new(role(index, part), anchor, [0.0; 2], [w * 0.6, h * 0.6], ScaleMode::FitBoth, true)
                .in_room(Room { size: room.size.map(|size| size * 0.6), ..room })
        } else if armory_paper(screen, part) {
            let span = Anchor { h: Horizontal::Span, v: Vertical::Span };
            LayerRule::new(Role::Background, span, [0.0; 2], [400.0, 240.0], ScaleMode::Fit, true)
        } else if armory_driven(screen, weapon, part) {
            continue;
        } else if screen == 17 {
            // Fuse Weapons: top card (400×210) and Result bar/hint (400×30) fit together in the right half.
            let right_room = column(right_half, end, margin, [400.0, 240.0]);
            let is_hint = (part.model.is_none() && !part.backdrop)
                || part.model.is_some_and(|name| super::screen_transform::HINT_BACKING.contains(&name));
            let (offset, size) = if is_hint { ([0.0, 210.0], [400.0, 30.0]) } else { ([0.0, 0.0], [400.0, 210.0]) };
            LayerRule::new(role(index, part), Anchor::TOP_LEFT, offset, size, ScaleMode::FitBoth, true).in_room(right_room)
        } else if screen == 16 {
            // Convert to Hearts: full 400×240 card fits inside the right half without overflowing at 32:9.
            let right_room = column(right_half, end, margin, [400.0, 240.0]);
            LayerRule::new(role(index, part), Anchor { h: Horizontal::Left, v: Vertical::Middle }, [0.0; 2], [400.0, 240.0], ScaleMode::FitBoth, true).in_room(right_room)
        } else {
            // the card and what is on it, from the card's source
            let body = parts.iter().find(|part| part.backdrop).map_or([0.0, 0.0, 400.0, 240.0], |part| part.place.from);
            let (v, top) = if weapon.is_some() { (Vertical::Top, margin) } else { (Vertical::Middle, 0.0) };
            let room = column(right_half, end, top, [body[2], 240.0 - top]);
            let room = Room { bottom: Edge::END, ..room };
            LayerRule::new(role(index, part), Anchor { h: Horizontal::Left, v }, [0.0; 2], [body[2], body[3]], ScaleMode::Grow, true).in_room(room)
        };
        rules.push((index, rule));
    }
    rules
}

/// An Armory Screen's Layers as rules, by key: Convert to Hearts', Fuse
/// Weapons', Powers', Weapons' and Categories' (`armory_part_rules`); none for
/// another Screen.
pub fn armory_rules(screen: usize) -> Vec<(String, LayerRule)> {
    let Some(weapon) = armory_wide(screen) else { return Vec::new() };
    let keys = scripted_layer_keys(screen);
    let parts = layout(screen, 400.0).1;
    armory_part_rules(screen, weapon, &parts).into_iter().map(|(index, rule)| (keys[index].clone(), rule)).collect()
}

/// The paper an Armory Screen spans the window with, and what is split off it.
pub(super) fn armory_paper(screen: usize, part: &Part) -> bool {
    part.top && (part.model == Some("Paper background") || split_from(screen, part.model) == Some("Paper background"))
}

/// Lays an Armory Screen out across the window by its rules and returns the
/// Details card's place: each part's source (the card's for what is on it,
/// the weapon's for the weapon), its rule's box, and the Armory Driver.
pub(super) fn arrange_armory(screen: usize, width: f32, weapon: Option<[f32; 4]>, parts: &mut [Part]) -> Placement {
    let body = parts.iter().find(|part| part.backdrop).map_or([0.0, 0.0, 400.0, 240.0], |part| part.place.from);
    for part in parts.iter_mut().filter(|part| part.top && !armory_paper(screen, part)) {
        let is_hint_backing = part.model.is_some_and(|name| super::screen_transform::HINT_BACKING.contains(&name));
        part.place.from = match part.model {
            Some("Weapon" | "Weapon shadow" | "Equip flash") => weapon.unwrap_or(body),
            None if !part.backdrop => part.place.from,
            _ if is_hint_backing => part.place.from,
            _ => body,
        };
    }
    for (index, rule) in armory_part_rules(screen, weapon, parts) {
        parts[index].place.to = rule.resolve(width);
    }
    drive_armory(screen, width, weapon, parts, |_| false);
    let card = parts.iter().find(|part| part.backdrop).map_or([0.0, 0.0, width, 240.0], |part| part.place.to);
    Placement { from: body, to: card }
}

/// The Armory Driver: the weapon, its shadow and its flash in the room
/// under the Details card, as large as fits up to their own size, in the
/// window's bottom-right corner; the hint along the bottom edge from Back's
/// right to the left half's edge. Where the card and Back are, whatever put
/// them there; a part `ruled` says has its own rule is left where that put
/// it.
pub(super) fn drive_armory(screen: usize, width: f32, weapon: Option<[f32; 4]>, parts: &mut [Part], ruled: impl Fn(usize) -> bool) {
    let margin = ARMORY_MARGIN;
    let Some(card) = parts.iter().find(|part| part.backdrop).map(|part| part.place.to) else { return };
    let back = parts.iter().find(|part| armory_back(part)).map_or([margin, 240.0 - margin, 0.0, 0.0], |part| part.place.to);
    let hint_left = back[0] + back[2] + margin;
    for (index, part) in parts.iter_mut().enumerate() {
        if !armory_driven(screen, weapon, part) || ruled(index) { continue; }
        let from = part.place.from;
        part.place.to = if part.model.is_some() {
            let top = card[1] + card[3] + margin;
            let scale = (card[2] / from[2]).min((240.0 - margin - top) / from[3]).min(1.0);
            [width - margin - from[2] * scale, 240.0 - margin - from[3] * scale, from[2] * scale, from[3] * scale]
        } else {
            let scale = HINT_SCALE.min((width * 0.5 - margin - hint_left) / from[2]);
            [hint_left, 240.0 - margin - from[3] * scale, from[2] * scale, from[3] * scale]
        };
    }
}

/// Idol Toss's bowl, the fountain under it and the egg queue beside it, in
/// the bottom screen's pixels.
pub(super) const IDOL_LAUNCHER: [f32; 4] = [40.0, 40.0, 240.0, 110.0];
pub(super) const IDOL_FOUNTAIN: [f32; 4] = [60.0, 60.0, 200.0, 180.0];
pub(super) const IDOL_EGGS: [f32; 4] = [262.0, 0.0, 58.0, 240.0];

pub(super) fn idol_egg_group(system: &mut System, model: u32) -> IdolGroup {
    let skeleton = read_word(system, model + MODEL_SKELETON);
    let world = read_word(system, skeleton + SKELETON_WORLD);
    // Eggs move by their root bone; the native camera shows 32 world units across 320 pixels.
    let x = 160.0 + 10.0 * f32::from_bits(read_word(system, world + 0xC));
    if x < IDOL_EGGS[0] { IdolGroup::Launcher } else { IdolGroup::Eggs }
}

/// source width of Counters normally.
pub(super) const IDOL_COUNTERS_WIDTH: f32 = 160.0;

/// source width of Counters while an idol's name bar shows.
pub(super) const IDOL_NAME_WIDTH: f32 = 320.0;

pub(super) fn idol_revealing(system: &mut System, object: u32) -> bool {
    // Native launch/reveal phases; phase 5 returns control to egg tossing.
    object != 0 && matches!(read_word(system, object + 0x430) & 0xFF, 2..=4)
}

/// where the egg queue goes on a top screen this wide: on the bowl's
/// transform, so an egg keeps its size and place as it leaves the queue.
pub(super) fn idol_eggs(width: f32) -> Placement {
    Placement { from: IDOL_EGGS, to: idol_toss(width).to_box(IDOL_EGGS) }
}

/// where the bottom screen from the bowl's left edge goes: one transform for
/// the bowl, the fountain and the egg queue, so they stand together as the
/// game drew them, the queue down the right edge and its rail ending at the
/// bottom edge, as it did at the bottom screen's.
pub(super) fn idol_toss(width: f32) -> Placement {
    let from = [IDOL_LAUNCHER[0], 0.0, IDOL_EGGS[0] + IDOL_EGGS[2] - IDOL_LAUNCHER[0], 240.0];
    let scale = 0.68_f32.min(width * 0.6 / from[2]);
    let size = [from[2] * scale, from[3] * scale];
    Placement { from, to: [width - size[0], 240.0 - size[1], size[0], size[1]] }
}

/// Idol Toss, from the Solo Hub or the Vault alike: the registry's two rows
/// are one Screen. Its class runs both rows' update thunks for either,
/// every frame in the same order (the second row's last, only the first's
/// while leaving), so a Screen can't be told from a thunk; its layout,
/// and saved edits are the second row's.
pub(super) const IDOL_TOSS_SCREEN: usize = 25;
/// the game's choice box (No/Yes): SpotPass's over Other, and the one that
/// opens over Convert to Hearts and Idol Toss.
pub(super) const CHOICE_BOX: usize = 11;
pub(super) const IDOL_TOSS_FIRST_ROW: usize = 22;

/// the Screen a scripted update thunk's row draws and saves as.
pub(crate) fn screen_of_row(index: usize) -> usize {
    if index == IDOL_TOSS_FIRST_ROW { IDOL_TOSS_SCREEN } else { index }
}
