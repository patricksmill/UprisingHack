//! Scripted menus drawn by the game's scene renderer, with the same boxes
//! used to place their controls and to undo that placement for input.

use super::*;
use super::screen_transform::LayoutKind;
use super::layer_rule::{Edge, Horizontal, Room, Vertical};

pub(super) const SCISSOR: u32 = 0x009164A8;
pub(super) const SCISSOR_DONE: u32 = 0x00916580;
pub(super) const BOTTOM_TEXT: u32 = 0x007C912C;
pub(super) const BOTTOM_TRANSLUCENT: u32 = 0x007C90F8;
pub(super) const START: u32 = 0x0072A050;
pub(super) const FINISHED: u32 = 0x0072A0B4;
/// the `CircleShadow` draw (this in r0: positions at +0, count at +0x14),
/// run inside each scene pass: the Idols' floor shadow.
pub(super) const CIRCLE_SHADOW_DRAW: u32 = 0x0080B100;
#[cfg(test)]
pub(super) const FONT_CALL: [u32; 7] = [0x00A36E64, 0x00A36EC8, 0x00A36EE4, 0x00A36F00, 0x00A36F1C, 0x00A36F74, 0x00A36FA4];
pub(super) const FONT_DONE: [u32; 7] = [0x00A36E68, 0x00A36ECC, 0x00A36EE8, 0x00A36F04, 0x00A36F20, 0x00A36F78, 0x00A36FA8];
/// what every FONT_CALL calls, 0x005CB24C(text, ...): it copies the text's
/// 0x64 bytes (its size and place at +0x24) and draws from the copy, then
/// returns at FONT_DRAWN. Hooked here, not at its calls, so their caller,
/// 0x00A36AF8, which draws every menu's words, stays compiled.
pub(super) const FONT_DRAW: u32 = 0x005CB24C;
pub(super) const FONT_DRAWN: u32 = 0x005CB2A8;

#[derive(Default)]
pub(super) struct MenuTop {
    drawn: Option<(u64, usize, u32, f32)>,
    /// the Dialog over the drawn Screen, while one is up.
    dialog: Option<Dialog>,
    /// the Screen's own layers drawing the Dialog's model, off meanwhile.
    dialog_owners: Vec<usize>,
    idol_revealing: bool,
    /// the Idols List page is shown, not one idol's description.
    idols_list: bool,
    /// Fuse Weapons' phase (`FUSE_PHASE`).
    fuse_phase: u32,
    controls_page: ControlsPage,
    bottom_controls: Option<(u64, u32)>,
    bottom_hidden: Option<Vec<(u32, Vec<u8>)>>,
    controls_list: ControlsList,
    physics: Option<PhysicsCall>,
    drag_target: Option<(u32, [f32; 2])>,
    parts: Vec<Part>,
    /// dev editor moves, by screen index and part index.
    /// the edited layers' rules, by Screen and part index (ADR 0019).
    overrides: Vec<(usize, usize, LayerRule)>,
    /// hidden editor items, by stable Screen and part index.
    hidden: Vec<(usize, usize)>,
    /// each Control's Board (ADR 0019): Screen, Control and Board part
    /// index. The Control's rule resolves inside the Board's box.
    parents: Vec<(usize, usize, usize)>,
    /// a Tile's copy each step of `draw_order` replays, by the same index;
    /// none for a step drawn where its part is.
    tile_places: Vec<Option<[f32; 4]>>,
    /// the editor's layer orders: each Screen's stable part indices, back
    /// to front, as the layer list was last arranged.
    orders: Vec<(usize, Vec<usize>)>,
    /// this frame's stacking of every part, back to front: the game's
    /// order with the edited Screen's saved order over it.
    layer_order: Vec<usize>,
    /// whether the edited Screen has a saved order.
    ordered: bool,
    draw_order: Vec<usize>,
    batch_next: usize,
    native: Vec<(u32, Vec<u8>)>,
    clip: Option<(Placement, bool)>,
    scissor_back: Option<(u32, [u8; 16])>,
    pointer: Option<[f32; 2]>,
    hit_frame: Option<u64>,
    retrying_hit: bool,
    candidates: Vec<(usize, (f32, f32))>,
    candidate: usize,
    active: Option<(usize, u32, u32, bool)>,
    passthrough: bool,
    started: u64,
    duration: u64,
    /// the top's text being drawn is the Fiend's Cauldron's hint line,
    /// placed by its Hint rule (see cauldron_hint).
    pub(super) cauldron_font: bool,
    pub(super) font_back: Option<(u32, [u8; 16])>,
    text_parent: Option<Box<Saved>>,
    drawing_text: bool,
    /// Chapter Select's Rows: the chapter number of each part from
    /// `CHAPTER_FIRST_ROW` on, the scroll shown and the one it eases to (in
    /// Rows, fractional), how many are open and fit, the chapter last
    /// outlined, and the List's camera this frame.
    chapter_rows: Vec<u32>,
    chapter_scroll: f32,
    chapter_target: f32,
    chapter_span: (usize, usize),
    chapter_outlined: Option<u32>,
    chapter_lens: Option<ListLens>,
    pub(super) grab: Option<usize>,
    pub(super) blocked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IdolGroup { Counters, Back, Launcher, Fountain, Eggs }

impl IdolGroup {
    /// whether the group draws this mesh node of this model. The counters'
    /// model `MenColVisionBt0005` also holds the bottom screen's scenery:
    /// its pedestal goes with the fountain and its rail with the eggs; its
    /// curtain (`NN_B0002`, `NN_B0000`) and ground (`NN_B0004`) stay off,
    /// the top's own scene being behind, and with the ground the
    /// fountain's mist (`MN_B0001`), a band that ends where the bottom
    /// screen did.
    fn shows(self, name: &str, node: &str) -> bool {
        match (self, name) {
            (Self::Counters, "MenColVisionBt0005") => matches!(node, "BL_B0000" | "coin" | "NN_B00010" | "NN_B0006"),
            (Self::Counters, "MenColVisionBt0007") => true,
            (Self::Back, "MenColVisionBt9999") => true,
            (Self::Launcher, "MenColVisionBt0000" | "MenColVisionBt0001" | "MenColVisionBt0002" | "MenColVisionBt0003") => true,
            (Self::Fountain, "MenColVisionBt0006") => node != "MN_B0001",
            (Self::Fountain, "MenColVisionBt0005") => node == "NN_B0007",
            (Self::Eggs, "MenColVisionBt0002") => true,
            (Self::Eggs, "MenColVisionBt0005") => node == "NN_B0005",
            _ => false,
        }
    }

    /// whether any of this model's nodes are the group's.
    fn owns(self, name: &str) -> bool {
        match self {
            Self::Counters => matches!(name, "MenColVisionBt0005" | "MenColVisionBt0007"),
            _ => self.shows(name, ""),
        }
    }

    /// the launcher and the scenery around it keep the game's depth,
    /// shading and translucent pass, and the scenery takes no touches.
    fn scenery(self) -> bool {
        matches!(self, Self::Fountain | Self::Eggs)
    }

    fn uncut(self) -> bool {
        !matches!(self, Self::Counters)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Counters => "Counters", Self::Back => "Back", Self::Launcher => "Launcher",
            Self::Fountain => "Fountain", Self::Eggs => "Egg queue",
        }
    }
}

#[derive(Clone)]
struct Part {
    place: Placement,
    visible: bool,
    /// the game's own top-screen drawing: the details card or the scene
    /// behind a menu. it is placed by `begin`, not drawn as a Control.
    backdrop: bool,
    top: bool,
    model: Option<&'static str>,
    idol: Option<IdolGroup>,
    chapter: bool,
    /// the game's choice box, over whatever Screen is drawn (`Dialog`).
    dialog: bool,
}

impl Part {
    // Only split top text replays. Mesh-only parts, scrolling Rows and
    // the native backdrop have their own clipping contracts.
    fn text_source(&self, index: usize) -> Option<[f32; 2]> {
        (self.top && !self.backdrop && self.model.is_none() && self.idol.is_none()
            && !self.dialog && !(self.chapter && chapter_scenery(index)))
            .then_some([self.place.from[2], self.place.from[3]])
    }

    fn file_book(&self) -> Option<usize> {
        match self.model {
            Some("MenSelfileBt0000") => Some(0),
            Some("MenSelfileBt0001") => Some(1),
            Some("MenSelfileBt0002") => Some(2),
            _ => None,
        }
    }

    fn hit(&self, point: [f32; 2]) -> bool {
        inside(point, self.place.to)
    }
}

impl MenuTop {
    /// the screen and layer an edit to shown layer `index` is saved under;
    /// the Dialog, appended after the Screen's own layers, is not saved.
    fn saved_as(&self, screen: usize, index: usize) -> Option<(usize, usize)> {
        if self.dialog.is_some_and(|dialog| dialog.part == index) { None } else { Some((screen, index)) }
    }

    fn file_select(&self) -> bool {
        self.active.map(|(index, ..)| index).or_else(|| self.drawn.map(|(_, index, ..)| index))
            .is_some_and(|index| index < ScreenTransform::scripted_len()
                && matches!(ScreenTransform::scripted(index).layout, LayoutKind::FileSelect))
    }

    fn part(&self, sequence: usize) -> Option<&Part> {
        // A draw order lists the Details card only when split layers replay
        // it last (its words skip the native pass then); otherwise the native
        // pass draws it and no replay may.
        self.parts.get(self.part_index(sequence)?).filter(|part| self.enabled(part) && (!part.backdrop || !self.draw_order.is_empty()))
    }

    /// Chapter Select's top layer a replay draws, by its `CHAPTER_LAYERS` index.
    fn chapter_top_layer(&self, sequence: usize) -> Option<usize> {
        let index = self.part_index(sequence)?;
        self.parts.get(index).filter(|part| part.chapter && part.top).map(|_| index)
    }

    fn padded_text(&self, step: usize) -> Option<(&LayerRule, [f32; 2])> {
        let screen = self.active?.0;
        let index = self.part_index(step / 8)?;
        let source = self.parts.get(index)?.text_source(index)?;
        let (_, _, rule) = self.overrides.iter().find(|&&(s, i, _)| (s, i) == (screen, index))?;
        (rule.clip_padding != [0.0; 4]).then_some((rule, source))
    }

    fn part_index(&self, sequence: usize) -> Option<usize> {
        if self.draw_order.is_empty() && self.active.is_none() { Some(sequence) } else { self.draw_order.get(sequence).copied() }
    }

    fn enabled(&self, part: &Part) -> bool {
        part.visible && self.available(part)
    }

    fn available(&self, part: &Part) -> bool {
        self.on_page(part) && !part.model.is_some_and(|model| self.controls_list.offscreen(model))
    }

    fn on_page(&self, part: &Part) -> bool {
        if self.idol_revealing && matches!(part.idol, Some(IdolGroup::Launcher | IdolGroup::Fountain)) {
            return false;
        }
        if fuse_dialog_part(part.model) && !part.top && !fuse_dialog(self.fuse_phase) { return false; }
        if fuse_board_part(part.model) && !part.top && fuse_dialog(self.fuse_phase) { return false; }
        if let Some(model) = part.model.filter(|m| m.starts_with("MenOptionControlBt")) {
            return self.controls_page.models.contains(&model);
        }
        true
    }

    /// The chapter a Chapter Select Row shows, by part index.
    fn row_chapter(&self, index: usize) -> Option<u32> {
        let part = self.parts.get(index)?;
        if !part.chapter || part.top { return None; }
        self.chapter_rows.get(index.checked_sub(CHAPTER_FIRST_ROW)?).copied()
    }
}

/// Chapter Select's List as one row: Rows follow `CHAPTER_LAYERS`, each cut
/// around its chapter's thumbnail.
const CHAPTER_FIRST_ROW: usize = CHAPTER_LAYERS.len();
/// A thumbnail with its outline, in bottom-screen pixels, around its bone.
const CHAPTER_ROW_SOURCE: [f32; 2] = [144.0, 90.0];
const CHAPTER_ROW_SCALE: f32 = 0.52;
const CHAPTER_ROW_GAP: f32 = 4.0;
/// The row's bottom edge, just above Back.
const CHAPTER_ROW_BOTTOM: f32 = 214.0;
/// The List model's skeleton, and its bones' world matrices (3x4, 48 bytes).
const MODEL_SKELETON: u32 = 0x22C;
const SKELETON_WORLD: u32 = 0x40;

/// Where the visible Rows go: their row index and box, `scroll` Rows
/// (fractional while it glides) along, and how many fit `width` whole.
/// A Row part-way in at either end is still placed, so the next chapter
/// shows at the right edge before the wheel reaches it. A short List starts
/// at the left.
fn chapter_slots(width: f32, count: usize, scroll: f32) -> (Vec<(usize, [f32; 4])>, usize) {
    let size = CHAPTER_ROW_SOURCE.map(|value| value * CHAPTER_ROW_SCALE);
    let pitch = size[0] + CHAPTER_ROW_GAP;
    let fit = (((width - CHAPTER_ROW_GAP) / pitch).floor() as usize).max(1);
    let scroll = scroll.clamp(0.0, count.saturating_sub(fit) as f32);
    let first = scroll.floor() as usize;
    // every Row that starts inside the window, the next one peeking in at
    // the right edge before the wheel reaches it
    let end = count.min(((width - CHAPTER_ROW_GAP) / pitch + scroll).ceil() as usize);
    let slots = (first..end).map(|row| {
        (row, [CHAPTER_ROW_GAP + (row as f32 - scroll) * pitch, CHAPTER_ROW_BOTTOM - size[1], size[0], size[1]])
    }).collect();
    (slots, fit)
}

/// One frame of the row's glide toward where the wheel or keys sent it:
/// a share of the way each frame, settling exactly once close.
fn ease_scroll(shown: f32, target: f32) -> f32 {
    const SHARE: f32 = 0.3;
    let next = shown + (target - shown) * SHARE;
    if (target - next).abs() < 0.005 { target } else { next }
}

/// The bottom camera as a Row's placed drawing uses it: where a world
/// position draws on the bottom screen, read from the camera every frame
/// rather than measured. A Row's source must follow its art exactly, or the
/// art slides in its slot each time the game scrolls its own List.
#[derive(Clone, Copy)]
struct ListLens {
    /// 3x4 view at camera +0x3C, 4x4 projection at +0x6C.
    view: [f32; 12],
    projection: [f32; 16],
    /// the lens's widening, which `cropped_projection` undoes.
    widen: f32,
}

impl ListLens {
    fn of(system: &mut System, drawing: u32) -> Option<Self> {
        let scene = read_word(system, drawing + 0x40);
        let screen = read_word(system, drawing + 0x58);
        let camera = read_word(system, scene + SCENE_CAMERAS + screen * 4);
        if camera == 0 || !system.memory.is_readable(camera, 0xAC) { return None; }
        let mut floats = |at: u32, out: &mut [f32]| for (index, value) in out.iter_mut().enumerate() {
            *value = f32::from_bits(read_word(system, camera + at + index as u32 * 4));
        };
        let (mut view, mut projection) = ([0.0; 12], [0.0; 16]);
        floats(0x3C, &mut view);
        floats(0x6C, &mut projection);
        let widen = super::lens_widen(system, camera, [320.0, 240.0]);
        Some(Self { view, projection, widen })
    }

    /// The bottom-screen pixel a world position draws at. The bottom's
    /// projection is turned: its first row goes up the screen from the
    /// bottom, its second across from the right edge.
    fn pixel(&self, at: [f32; 3]) -> [f32; 2] {
        let point = [at[0], at[1], at[2], 1.0];
        let view: Vec<f32> = (0..3).map(|row| (0..4).map(|column| self.view[row * 4 + column] * point[column]).sum()).collect();
        let view = [view[0], view[1], view[2], 1.0];
        let clip = |row: usize| (0..4).map(|column| self.projection[row * 4 + column] * view[column]).sum::<f32>();
        let w = clip(3);
        if w.abs() < 1e-6 { return [f32::NAN; 2]; }
        let up = clip(0) / w;
        let across = clip(1) / w * self.widen;
        [160.0 * (1.0 - across), 120.0 * (1.0 - up)]
    }
}

/// The native bottom-screen rectangle a model's shown meshes cover, for the
/// meshes whose node `owned` takes: each mesh's shape box (CGFX `SOBJ`
/// shape `+0x1C`, an oriented box) carried by its bone's world matrix and
/// the bottom camera. None when no owned mesh shows.
fn mesh_rect(system: &mut System, model: u32, lens: &ListLens, owned: impl Fn(&str) -> bool) -> Option<[f32; 4]> {
    let cmdl = read_word(system, model + 8);
    let dictionary = read_word(system, cmdl + 0xD0);
    let skeleton = read_word(system, model + MODEL_SKELETON);
    if cmdl == 0 || dictionary == 0 || !system.memory.is_readable(skeleton, SKELETON_WORLD + 4) { return None; }
    let dictionary = cmdl + 0xD0 + dictionary;
    let flags = read_word(system, model + MODEL_NODES);
    let node_count = read_word(system, dictionary + 8).min(read_word(system, model + MODEL_NODES + 4).wrapping_sub(flags) / 8);
    let (shape_count, shapes) = (read_word(system, cmdl + 0xC4), read_word(system, cmdl + 0xC8));
    let shapes = cmdl + 0xC8 + shapes;
    let world = read_word(system, skeleton + SKELETON_WORLD);
    let float = |system: &mut System, at: u32| f32::from_bits(read_word(system, at));
    let mut rect: Option<[f32; 4]> = None;
    for mesh in super::model_meshes(system, model) {
        if read_word(system, mesh + 0x24) & 0xFF == 0 { continue; }
        let node = read_word(system, mesh + 0x24) >> 16;
        if node >= node_count || read_word(system, flags + node * 8 + 4) & 0xFF == 0 { continue; }
        let at = dictionary + 0x24 + node * 0x10;
        let name_at = at.wrapping_add(read_word(system, at));
        if !owned(&c_string(system, name_at)) { continue; }
        let shape = read_word(system, mesh + 0x18);
        if shape >= shape_count { continue; }
        let shape = (shapes + shape * 4).wrapping_add(read_word(system, shapes + shape * 4));
        let obb = (shape + 0x1C).wrapping_add(read_word(system, shape + 0x1C));
        let subs = (shape + 0x30).wrapping_add(read_word(system, shape + 0x30));
        let sub = subs.wrapping_add(read_word(system, subs));
        let bones = (sub + 4).wrapping_add(read_word(system, sub + 4));
        if !system.memory.is_readable(obb, 0x40) || read_word(system, sub) == 0 { continue; }
        let bone = read_word(system, bones);
        let matrix = world + bone * 48;
        if bone > 255 || !system.memory.is_readable(matrix, 48) { continue; }
        let m: Vec<f32> = (0..12).map(|index| float(system, matrix + index * 4)).collect();
        let center: Vec<f32> = (0..3).map(|index| float(system, obb + 4 + index * 4)).collect();
        let axes: Vec<f32> = (0..9).map(|index| float(system, obb + 0x10 + index * 4)).collect();
        let size: Vec<f32> = (0..3).map(|index| float(system, obb + 0x34 + index * 4)).collect();
        for corner in 0..4 {
            let sign = [if corner & 1 == 0 { -0.5 } else { 0.5 }, if corner & 2 == 0 { -0.5 } else { 0.5 }];
            let local: Vec<f32> = (0..3).map(|row| center[row]
                + axes[row * 3] * size[0] * sign[0] + axes[row * 3 + 1] * size[1] * sign[1]).collect();
            let at: [f32; 3] = std::array::from_fn(|row| (0..3).map(|column| m[row * 4 + column] * local[column]).sum::<f32>() + m[row * 4 + 3]);
            let [x, y] = lens.pixel(at);
            if !(x.is_finite() && y.is_finite()) { continue; }
            rect = Some(match rect {
                None => [x, y, x, y],
                Some([a, b, c, d]) => [a.min(x), b.min(y), c.max(x), d.max(y)],
            });
        }
    }
    rect.map(|[left, top, right, bottom]| [left, top, right - left, bottom - top])
}

/// HARNESS: the native rectangle each bottom node layer of the shown
/// Screen covers, by `mesh_rect`.
pub fn layer_rects(system: &mut System) -> Vec<(String, Option<[f32; 4]>)> {
    let Some(mouse) = system.aim_mouse.as_ref() else { return Vec::new() };
    let Some(bottom) = mouse.bottom_scene else { return Vec::new() };
    let Some(index) = mouse.menu_top.drawn.map(|(_, index, ..)| index) else { return Vec::new() };
    let Some(lens) = ListLens::of(system, bottom) else { return Vec::new() };
    let mut out = Vec::new();
    for &(layer, owner, _) in bottom_layers(index) {
        let mut rect: Option<[f32; 4]> = None;
        for (_, model, name, _) in super::scene_models(system) {
            let owns = owner.strip_suffix('*').map_or(owner == name, |prefix| name.starts_with(prefix));
            if !owns { continue; }
            if let Some(r) = mesh_rect(system, model, &lens, |node| top_layer(bottom_layers(index), &name, node) == Some(layer)) {
                rect = Some(match rect {
                    None => r,
                    Some(o) => { let (l, t) = (o[0].min(r[0]), o[1].min(r[1])); [l, t, (o[0] + o[2]).max(r[0] + r[2]) - l, (o[1] + o[3]).max(r[1] + r[3]) - t] }
                });
            }
        }
        out.push((layer.to_owned(), rect));
    }
    out
}

/// HARNESS: the native rectangle each node of a bottom model covers, by
/// `mesh_rect`.
pub fn node_rects(system: &mut System, name: &str) -> Vec<(String, Option<[f32; 4]>)> {
    let Some(bottom) = system.aim_mouse.as_ref().and_then(|mouse| mouse.bottom_scene) else { return Vec::new() };
    let Some(lens) = ListLens::of(system, bottom) else { return Vec::new() };
    let Some((_, model, _, nodes)) = super::scene_models(system).into_iter().find(|(_, _, model, _)| model == name) else { return Vec::new() };
    nodes.into_iter().map(|(node, _)| {
        let rect = mesh_rect(system, model, &lens, |owned| owned == node);
        (node, rect)
    }).collect()
}

/// Open chapters, by number, with their thumbnails' centers on the bottom
/// screen as the game has scrolled them this frame. Locked chapters' mesh
/// nodes are hidden by the game.
fn chapter_list(system: &mut System, bottom: u32, lens: ListLens) -> Vec<(u32, [f32; 2])> {
    let scene = read_word(system, bottom + 0x40);
    let layers = read_word(system, scene + SCENE_LAYERS);
    for layer in BOTTOM_LAYERS {
        let list = read_word(system, layers + layer * LAYER_SIZE + 4);
        if list == 0 { continue; }
        let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
        if end < start || end - start > 0x1000 { continue; }
        for at in (start..end).step_by(4) {
            let model = read_word(system, at);
            if model_name(system, model) == "MenStageselectBt0000" { return chapter_bones(system, model, lens); }
        }
    }
    Vec::new()
}

fn chapter_bones(system: &mut System, model: u32, lens: ListLens) -> Vec<(u32, [f32; 2])> {
    let cmdl = read_word(system, model + 8);
    let dictionary = read_word(system, cmdl + 0xD0);
    let skeleton = read_word(system, model + MODEL_SKELETON);
    if dictionary == 0 || !system.memory.is_readable(skeleton, SKELETON_WORLD + 4) { return Vec::new(); }
    let dictionary = cmdl + 0xD0 + dictionary;
    let nodes = read_word(system, model + MODEL_NODES);
    let count = read_word(system, dictionary + 8).min(read_word(system, model + MODEL_NODES + 4).wrapping_sub(nodes) / 8);
    let mut open = Vec::new();
    for node in 0..count {
        let at = dictionary + 0x24 + node * 0x10;
        let name_at = at.wrapping_add(read_word(system, at));
        let name = c_string(system, name_at);
        let number = name.strip_prefix("ML_B").filter(|digits| digits.len() == 4).and_then(|digits| digits.parse::<u32>().ok());
        if let Some(number) = number.filter(|_| read_word(system, nodes + node * 8 + 4) != 0) { open.push(number); }
    }
    // the skeleton's SOBJ names its bones in the order of their matrices
    let sobj = read_word(system, skeleton + 8);
    let bones = sobj + 0x1C;
    let bones = bones.wrapping_add(read_word(system, bones));
    let world = read_word(system, skeleton + SKELETON_WORLD);
    let bone_count = read_word(system, bones + 8).min(64);
    let names: Vec<String> = (0..bone_count).map(|bone| {
        let at = bones + 0x24 + bone * 0x10;
        let name_at = at.wrapping_add(read_word(system, at));
        c_string(system, name_at)
    }).collect();
    open.into_iter().filter_map(|number| {
        let bone = names.iter().position(|name| *name == format!("ML_B{number:04}"))? as u32;
        let matrix = world + bone * 48;
        if !system.memory.is_readable(matrix, 48) { return None; }
        let at = [0xC, 0x1C, 0x2C].map(|at| f32::from_bits(read_word(system, matrix + at)));
        Some((number, lens.pixel(at))).filter(|(_, center)| center.iter().all(|value| value.is_finite()))
    }).collect()
}

/// Node layers drawn behind an earlier layer of their table, as the game
/// draws them: (model, layer, the layer it goes under). Idols' white panel
/// reaches under the Title bar's band, which a cut at its box hid.
const UNDER_LAYERS: &[(&str, &str, &str)] = &[("MenColViewerBt0000", "Description", "Title bar")];

/// `full`, the game's stacking back to front, rearranged by `saved`: its
/// parts in its order, and any part it does not name after the part it
/// follows in `full` (at the back when none does).
fn merge_order(full: &[usize], saved: Option<&[usize]>) -> Vec<usize> {
    let Some(saved) = saved else { return full.to_vec() };
    let mut order: Vec<usize> = Vec::with_capacity(full.len());
    for &part in saved {
        if full.contains(&part) && !order.contains(&part) { order.push(part); }
    }
    for (at, &part) in full.iter().enumerate() {
        if order.contains(&part) { continue; }
        let after = full[..at].iter().rev().find_map(|earlier| order.iter().position(|placed| placed == earlier));
        order.insert(after.map_or(0, |position| position + 1), part);
    }
    order
}

/// The parts' drawing order, back to front. `details_front` keeps the
/// leftover top replay over everything: a Board's Details card is its
/// words, beside the Controls. A Group's leftover is scenery (the Vault's
/// item picture), so it stays with the top's layers, behind the Controls.
#[cfg(test)]
fn draw_order(system: &mut System, bottom: u32, parts: &[Part], replay_details: bool, details_front: bool, layers_below: &'static [super::screen_transform::TopLayer]) -> Vec<usize> {
    let mut order = full_order(system, bottom, parts, details_front, layers_below);
    order.retain(|&index| drawable(&parts[index], replay_details)
        && system.aim_mouse.as_ref().is_none_or(|mouse| mouse.menu_top.enabled(&parts[index])));
    order
}

/// whether a part replays from the draw order: the Details card only when
/// split layers replay it.
fn drawable(part: &Part, replay_details: bool) -> bool {
    !part.backdrop || replay_details
}

/// Every part's place in the game's stacking, back to front, whether it
/// draws this frame or not: the order the editor's layer list shows.
fn full_order(system: &mut System, bottom: u32, parts: &[Part], details_front: bool, layers_below: &'static [super::screen_transform::TopLayer]) -> Vec<usize> {
    let names = bottom_model_names(system, bottom);
    let mut order: Vec<usize> = (0..parts.len()).collect();
    // each key searches the names: work it out once per part
    order.sort_by_cached_key(|&index| {
        let part = &parts[index];
        // The leftover goes over the top's node layers, the hint band over
        // it (the Vault's item picture runs under it), and the heart
        // counter over all of them (the Solo Hub's hall).
        if part.top {
            if part.model.is_none() && details_front { return (usize::MAX, 0); }
            // Chapter Select's scenery is under its words and picture
            if part.chapter && chapter_scenery(index) { return (0, 1); }
            return (0, match part.model {
                None if part.backdrop => 1,
                None => 2,
                Some("MenCmnUpHeart0000") => 3,
                Some(_) => 0,
            });
        }
        // Idol Toss's scenery is behind its bowl and Controls.
        if let Some(group) = part.idol { return (1, usize::from(!group.scenery())); }
        // A node layer draws where its model does, in its table's order.
        if let Some(at) = part.model.and_then(|name| layers_below.iter().position(|&(layer, ..)| layer == name)) {
            let (layer, owner, _) = layers_below[at];
            let under = UNDER_LAYERS.iter().find(|&&(model, name, _)| model == owner && name == layer)
                .and_then(|&(_, _, over)| layers_below.iter().position(|&(name, ..)| name == over));
            return (1 + names.iter().position(|model| model == owner).unwrap_or(0), under.map_or(at * 2 + 1, |over| over * 2));
        }
        (1 + part.model.and_then(|name| names.iter().position(|model| model == name)).unwrap_or(0), 0)
    });
    order
}

/// the names of the bottom scene's models, back to front
fn bottom_model_names(system: &mut System, bottom: u32) -> Vec<String> {
    bottom_models(system, bottom).into_iter().map(|(name, _)| name).collect()
}

/// the bottom screen's models, each by name and where it is
fn bottom_models(system: &mut System, bottom: u32) -> Vec<(String, u32)> {
    let scene = read_word(system, bottom + 0x40);
    let layers = read_word(system, scene + SCENE_LAYERS);
    let mut names = Vec::new();
    for layer in BOTTOM_LAYERS {
        let list = read_word(system, layers + layer * LAYER_SIZE + 4);
        if list == 0 { continue; }
        let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
        if end >= start && end - start <= 0x1000 {
            for at in (start..end).step_by(4) {
                let model = read_word(system, at);
                names.push((model_name(system, model), model));
            }
        }
    }
    names
}

fn fitted(from: [f32; 4], area: [f32; 4]) -> Placement {
    let scale = (area[2] / from[2]).min(area[3] / from[3]);
    let (width, height) = (from[2] * scale, from[3] * scale);
    Placement { from, to: [area[0] + (area[2] - width) * 0.5, area[1] + (area[3] - height) * 0.5, width, height] }
}

fn inside(point: [f32; 2], rect: [f32; 4]) -> bool {
    point.into_iter().enumerate().all(|(axis, value)| value.is_finite() && value >= rect[axis] && value < rect[axis] + rect[axis + 2])
}

fn mapped(point: [f32; 2], from: [f32; 4], to: [f32; 4]) -> (f32, f32) {
    let [x, y] = Placement { from, to }.map_point(point);
    (x, y)
}

// Avoid dropping an exact native pixel to the previous row after a float
// round trip through the frontend's 400-pixel coordinate space.
fn touch_point(point: (f32, f32)) -> (f32, f32) {
    let pixel = |value: f32, limit: f32| {
        let rounded = value.round();
        (if (value - rounded).abs() < 0.0001 { rounded } else { value }).clamp(0.0, limit)
    };
    (pixel(point.0, 319.0), pixel(point.1, 239.0))
}

/// the two hashes the game's Back buttons report.
const BACK: u32 = 0x9A07E025;
const OPTIONS_BACK: u32 = 0x928BEAA4;

pub(super) fn button_hash(model: &str) -> Option<u32> {
    Some(match model {
        "MenSelfileBt0000" => FILE_PARTS[0], "MenSelfileBt0001" => FILE_PARTS[1],
        "MenSelfileBt0002" => FILE_PARTS[2], "MenSelfileBt0003" => FILE_PARTS[3],
        "MenSelfileBt0004" => FILE_PARTS[4],
        "MenSgHomeBt0001" => 0x94CE5E14, "MenSgHomeBt0002" => 0x79BCE02D,
        "MenSgHomeBt0003" => 0x38C8C232, "MenSgHomeBt0004" => 0xED263933,
        "MenSgHomeBt0005" => 0x71966FCC, "MenSgHomeBt0006" => 0x4F73A4C0,
        "MenTopBt0000" => 0xFD90A21D, "MenTopBt0001" => 0x2E49363F,
        "MenTopBt0002" => 0xE2DCC735, "MenTopBt0003" => 0xE250C577,
        "MenTopBt0004" => 0x5407F273, "MenTopBt0005" => 0xD929D345,
        "MenTopBt0006" => 0x9A07E025, "MenTopBt0007" => 0x4A7AE3E3,
        "MenAlterBt0001" => 0x1B80430F, "MenAlterBt0002" => 0xC59BD435,
        "MenAlterBt0003" => 0xE43D88E9, "MenAlterBt0004" => 0x71966FCC,
        "MenOptionTopBt0001" => 0x6C7DCDF1, "MenOptionTopBt0002" => 0x53977FC2,
        "MenOptionTopBt0003" => 0xFB57B10C,
        "MenTrymissionBt0001" => 0xE50FA312, "MenTrymissionBt0002" => 0xADD1FD65,
        "MenTrymissionBt0003" => 0x71966FCC,
        "MenCollectionTopBt0001" => 0xE1D05CA4, "MenCollectionTopBt0002" => 0x0A9FA648,
        "MenCollectionTopBt0005" => 0xABC93BCF, "MenCollectionTopBt0006" => 0x04E786EA,
        "MenCollectionTopBt0007" => 0x84D28812, "MenCollectionTopBt0003" => 0x9EC09AD0,
        "MenCollectionTopBt0009" => 0xBEA7E6CA,
        "MenEquipBt0001" => 0xA754BFE8, "MenEquipBt0002" => 0xCE77C7CF,
        "MenSgHomeBt9999" | "MenAlterBt9999" | "MenTrymissionBt9999" | "CmnBack0000" | "MenEquipBt9999" => 0x9A07E025,
        "MenOptionTopBt9999" => 0x928BEAA4,
        "MenOptionOtherBt0001" => 0x49C14849,
        "MenOptionOtherBt0002" => 0xF28BAA60,
        "MenOptionOtherBt0003" => 0x817C63BB,
        "MenOptionOtherBt0004" => 0x9E610C53,
        "MenOptionControlBt0001" => 0xDE4F96DF,
        "MenOptionControlBt0002" => 0x56866028,
        "MenOptionControlBt0006" => 0xFB565F88,
        "MenOptionControlBt0003" => 0x4A0F894B,
        "MenOptionControlBt0004" => 0x8D79D12E,
        "MenOptionControlBt0007" => 0x4A0C9579,
        "MenOptionControlBt0008" => 0x4998C4E7,
        "MenOptionControlBt0005" => 0x49B8FADA,
        "MenOptionCtlTpenBt0001" => 0xE84BA0DD,
        "MenOptionCtlTpenBt0002" => 0x21E46FF0,
        "MenOptionOtherCaptionBt0001" => 0x6A1911BF,
        "MenOptionOtherCaptionBt0002" => 0xE76D363A,
        "MenOptionOtherCaptionBt0003" => 0xDD5F933C,
        "MenOptionSoundBt0002" => 0x6AFB5539,
        "MenOptionSoundBt0003" => 0xCD949985,
        "MenOptionSoundBt0004" => 0x002A0EEA,
        "MenOptionSoundBt0005" => 0x1C05D789,
        "MenOptionNameBt0001" => 0x4A41C1D7,
        "MenOptionNameBt9999" => 0x9A07E025,
        "MenSelnameBt0001" => 0x3837AABD,
        "MenSelnameBt0002" => 0x4F14658D,
        "MenSelnameBt9999" => 0x3B8915AB,
        "MenOptionOtherBt9999" | "MenOptionControlBt9999" |
        "MenOptionCtlTpenBt9999" | "MenOptionSoundBt9999" => 0x928BEAA4,
        "MenCmnWindowBt0000" => 0xB1EBC922,
        _ => return generated_row(model).map(|row| name_hash(row.body)),
    })
}

/// the hash the game knows a part by, from its body's name (0x001BA2B8):
/// boost's hash_combine over its signed bytes.
pub(super) fn name_hash(name: &str) -> u32 {
    name.bytes().fold(0u32, |hash, byte| {
        hash ^ (byte as i8 as i32 as u32).wrapping_add(0x9E37_79B9).wrapping_add(hash << 6).wrapping_add(hash >> 2)
    })
}

/// A Row the port adds to a Scripted Menu, copied from one of its own
/// (`zakuro_fs::menu::RowCopy`): drawn and placed as its own part, on its
/// source's page, after its source.
#[derive(Clone)]
pub(super) struct GeneratedRow {
    pub model: &'static str,
    /// its body in the menu's json; the game knows the part by its hash
    pub body: &'static str,
    /// that Row's body, and the body natively below it, which pad Up and
    /// Down reach from the copy on the bottom screen
    pub source_body: &'static str,
    pub below_body: &'static str,
}

macro_rules! generated_slot {
    ($model:literal, $body:literal) => {
        GeneratedRow { model: $model, body: $body, source_body: "auto", below_body: "test" }
    };
}

/// The generated parts. Each is also in its Screen's group table, after
/// the native parts, with its native box: parked below the screen, so that
/// the game's hit test finds it apart from its source. First the Rows the
/// More Controls page's submenus share, whose settings and art come and go
/// with the submenu (`generated_rows::submenus`), then the buttons that
/// open the HUD and System submenus.
pub(super) const GENERATED_ROWS: &[GeneratedRow] = &[
    generated_slot!("MenOptionControlBt0010", "kiurow01"),
    generated_slot!("MenOptionControlBt0011", "kiurow02"),
    generated_slot!("MenOptionControlBt0012", "kiurow03"),
    generated_slot!("MenOptionControlBt0013", "kiurow04"),
    generated_slot!("MenOptionControlBt0014", "kiurow05"),
    generated_slot!("MenOptionControlBt0015", "kiurow06"),
    generated_slot!("MenOptionControlBt0016", "kiurow07"),
    generated_slot!("MenOptionControlBt0017", "kiurow08"),
    generated_slot!("MenOptionControlBt0018", "kiurow09"),
    generated_slot!("MenOptionControlBt0019", "kiurow10"),
    generated_slot!("MenOptionControlBt0020", "kiurow11"),
    GeneratedRow { model: "MenOptionControlBt0021", body: "system",
        source_body: "touch", below_body: "opt" },
    GeneratedRow { model: "MenOptionControlBt0022", body: "hud",
        source_body: "touch", below_body: "opt" },
];

/// the generated Rows the submenus share, in order
pub(super) fn generated_slots() -> impl Iterator<Item = &'static GeneratedRow> {
    GENERATED_ROWS.iter().filter(|row| !generated_rows::submenus::button(row.body))
}

fn generated_row(model: &str) -> Option<&'static GeneratedRow> {
    GENERATED_ROWS.iter().find(|row| row.model == model)
}

/// More Controls' Rows sit 48 apart. A Row's box can be taller than its
/// art (Guide Arrow's adds 10 of margin above) or cut short (Autofire's
/// ends at Try It!); its art is the last 48 of it, from its top at most.
const MORE_CONTROLS_PITCH: f32 = 48.0;

fn row_art(box_: [f32; 4]) -> [f32; 4] {
    let height = box_[3].min(MORE_CONTROLS_PITCH);
    [box_[0], box_[1] + box_[3] - height, box_[2], height]
}

/// A Row shown in another Row's slot: its art at the slot Row's scale, top
/// on the slot's art top, cropped to the shorter of the two; not fitted to
/// the slot's box, which would shrink a taller Row such as Guide Arrow's
/// copies.
fn in_slot(from: [f32; 4], slot: Placement) -> Placement {
    let (art, room) = (row_art(from), row_art(slot.from));
    let scale = [slot.to[2] / slot.from[2], slot.to[3] / slot.from[3]];
    let height = art[3].min(room[3]);
    Placement {
        from: [art[0], art[1], art[2], height],
        to: [
            slot.to[0] + (art[0] - slot.from[0]) * scale[0],
            slot.to[1] + (room[1] - slot.from[1]) * scale[1],
            art[2] * scale[0],
            height * scale[1],
        ],
    }
}

const MORE_CONTROLS_ROWS: [&str; 4] = [
    "MenOptionControlBt0004", "MenOptionControlBt0008", "MenOptionControlBt0007", "MenOptionControlBt0003",
];

/// More Controls as a scrolling list. Credit: Darkshade's KIU v355 PC-recomp
/// handoff (`options_scroll_v308.c`, used with his permission) scrolls this
/// page the same way: four Rows shown, the selection kept in view
/// (`offset` follows it unless the bar is held), and a bar dragged or
/// wheeled through the same steps.
#[derive(Default)]
struct ControlsList {
    rows: Vec<&'static str>,
    track: Option<[f32; 4]>,
    offset: usize,
    shown: usize,
    outlined: Option<u32>,
    wheel: f32,
    grabbed: Option<f32>,
}

impl ControlsList {
    fn last(&self) -> usize {
        self.rows.len().saturating_sub(MORE_CONTROLS_ROWS.len())
    }

    fn offscreen(&self, model: &str) -> bool {
        self.rows.iter().position(|&row| row == model)
            .is_some_and(|row| !(self.shown..self.shown + MORE_CONTROLS_ROWS.len()).contains(&row))
    }

    fn scrollbar(&self) -> Option<[[f32; 4]; 2]> {
        let track = self.track?;
        let height = track[3] * MORE_CONTROLS_ROWS.len() as f32 / self.rows.len() as f32;
        let travel = track[3] - height;
        let thumb = [track[0], track[1] + travel * self.shown as f32 / self.last() as f32, track[2], height];
        Some([track, thumb])
    }

    fn drag(&mut self, y: f32, began: bool, track: [f32; 4], thumb: [f32; 4]) {
        if began {
            self.grabbed = Some(if (thumb[1]..thumb[1] + thumb[3]).contains(&y) { y - thumb[1] } else { thumb[3] * 0.5 });
        }
        if let Some(grab) = self.grabbed {
            let fraction = ((y - track[1] - grab) / (track[3] - thumb[3])).clamp(0.0, 1.0);
            self.offset = (fraction * self.last() as f32).round() as usize;
        }
    }

    fn scroll(&mut self, delta: f32) {
        self.wheel = (self.wheel + delta).clamp(-(self.last() as f32), self.last() as f32);
        let steps = self.wheel.trunc();
        self.wheel -= steps;
        self.offset = self.offset.saturating_add_signed(steps as isize).min(self.last());
    }

    /// The four native slots form the window. Each visible Row keeps its
    /// own source box, so the replay and hit test move together. `rows` are
    /// the open submenu's, in order; the page's others are not shown.
    fn place(&mut self, parts: &mut [Part], rows: &[&'static str], outlined: u32) {
        let native = MORE_CONTROLS_ROWS.map(|model| {
            parts.iter().position(|part| part.model == Some(model)).expect("More Controls slot")
        });
        let slots = native.map(|at| parts[at].place);
        let generated = |model: &str| generated_slots().any(|row| row.model == model);
        for part in parts.iter_mut() {
            if part.model.is_some_and(|model| (generated(model) || MORE_CONTROLS_ROWS.contains(&model)) && !rows.contains(&model)) {
                part.visible = false;
            }
        }
        let rows: Vec<usize> = rows.iter().filter_map(|&row| parts.iter().position(|part| part.model == Some(row))).collect();
        self.rows = rows.iter().filter_map(|&at| parts[at].model).collect();
        let last = self.last();
        self.offset = self.offset.min(last);
        if self.outlined != Some(outlined) {
            self.outlined = Some(outlined);
            if self.grabbed.is_none() {
                if let Some(row) = self.rows.iter().position(|model| button_hash(model) == Some(outlined)) {
                    let first = row.saturating_sub(slots.len() - 1);
                    self.offset = self.offset.clamp(first, row).min(last);
                }
            }
        }
        self.shown = self.offset;
        self.track = None;
        if rows == native { return; }
        if last > 0 {
            let right = slots.iter().map(|slot| slot.to[0] + slot.to[2]).fold(f32::NEG_INFINITY, f32::max);
            let top = slots.iter().map(|slot| slot.to[1]).fold(f32::INFINITY, f32::min);
            let bottom = slots.iter().map(|slot| slot.to[1] + slot.to[3]).fold(f32::NEG_INFINITY, f32::max);
            self.track = Some([right + 4.0, top, 12.0, bottom - top]);
        }
        for (&at, slot) in rows[self.shown..].iter().zip(slots) {
            parts[at].place = in_slot(parts[at].place.from, slot);
        }
    }
}

const TRY_IT: &str = "MenOptionControlBt0005";
const CONTROLS_BACK: &str = "MenOptionControlBt9999";

/// One ordered page. Only the prefix of setting Rows scrolls.
#[derive(Default)]
pub(super) struct ControlsPage {
    models: Vec<&'static str>,
    rows: usize,
    opener: Option<u32>,
}

impl ControlsPage {
    fn build(parts: &[Part], menus: &generated_rows::submenus::Submenus, more: bool) -> Self {
        let visible = |model: &&str| parts.iter().any(|part| part.visible && part.model == Some(*model));
        let mut page = Self::default();
        if more {
            let submenu = menus.submenu();
            page.opener = Some(name_hash(submenu.button().unwrap_or("opt")));
            if submenu == generated_rows::submenus::Submenu::MoreControls {
                page.models.extend(MORE_CONTROLS_ROWS.into_iter().filter(visible));
            }
            page.models.extend(menus.models().filter(visible));
            page.rows = page.models.len();
            page.models.extend([TRY_IT].into_iter().filter(visible));
        } else {
            page.models.extend(CONTROLS_BUTTONS.into_iter().filter(visible));
        }
        page.models.extend([CONTROLS_BACK].into_iter().filter(visible));
        page
    }

    pub(super) fn first(&self) -> Option<u32> {
        self.models.first().and_then(|model| button_hash(model))
    }

    pub(super) fn opener(&self) -> Option<u32> { self.opener }

    fn step(&self, from: u32, direction: NavigationDirection) -> Option<u32> {
        let from = if from == name_hash("returnAdd") { name_hash("return") } else { from };
        let len = self.models.len();
        if len == 0 { return None; }
        let at = self.models.iter().position(|model| button_hash(model) == Some(from));
        let next = match direction {
            NavigationDirection::Up => (at.unwrap_or(0) + len - 1) % len,
            NavigationDirection::Down => at.map_or(0, |i| (i + 1) % len),
            _ => return None,
        };
        button_hash(self.models[next])
    }
}

impl MenuTop {
    pub(super) fn controls_page(&self, menus: &generated_rows::submenus::Submenus) -> ControlsPage {
        ControlsPage::build(&self.parts, menus, true)
    }
}

/// Controls' first page, from its top
const CONTROLS_BUTTONS: [&str; 5] = [
    "MenOptionControlBt0001", "MenOptionControlBt0002", "MenOptionControlBt0006", "MenOptionControlBt0022", "MenOptionControlBt0021",
];

fn hint_of(index: usize) -> Option<[f32; 4]> {
    match index.checked_sub(ScreenTransform::scripted_len()) {
        Some(kind) => hint_extra(kind),
        None => ScreenTransform::scripted(index).layout.hint(),
    }
}

fn details_of(index: usize) -> bool {
    match index.checked_sub(ScreenTransform::scripted_len()) {
        Some(_) => true,
        None => ScreenTransform::scripted(index).layout.details(),
    }
}

/// Hints for the extra child pages past the registry's Scripted Menus.
fn hint_extra(kind: usize) -> Option<[f32; 4]> {
    match kind {
        0 | 3 | 4 => Some([0.0, 210.0, 400.0, 30.0]),
        5 => Some([0.0, 190.0, 400.0, 50.0]),
        _ => None,
    }
}

// Relative to the original one-screen menu sizes. Input uses these same boxes.
const CONTROL_SCALE: f32 = 0.6;
const HINT_SCALE: f32 = 0.7 * CONTROL_SCALE;

/// Birthday Entry's row: one mesh, cut into its Controls.
const BIRTHDAY_ENTRY: usize = 33;

/// Controls cut from one shared Board rather than separated meshes.
fn board_cut(index: usize) -> bool {
    (4..=11).contains(&index) || index == BIRTHDAY_ENTRY || armory_board(index)
}

/// Whether a cut Screen's Controls are also drawn cut at their boxes.
/// Other, Controls/More Controls, Reticle/Camera and Subtitles (4..=7) keep
/// their boxes for layout and touch but draw each Control whole: frames, the
/// Outline's bounce and Try It! reach past the boxes. Volume shares labels
/// and slider pieces in one mesh; Profile and the two dialogs draw their
/// words in the bottom text pass, which a whole draw skips; the Armory
/// Boards share one Board. Those stay cut.
fn drawn_cut(index: usize) -> bool {
    board_cut(index) && !(4..=7).contains(&index)
}

/// Whether one Control is drawn cut at its box. The Armory Boards draw their
/// Controls whole like the Options pages, so frames and Outlines reach past
/// the boxes, except the Controls whose words come from the bottom text pass
/// (`BOARD_TEXT`, such as Gear's Weapons card): that text follows the box,
/// not a whole draw's projection.
fn part_cut(index: usize, model: Option<&str>) -> bool {
    drawn_cut(index) && !(armory_board(index) && model.is_some() && !board_text(index, model))
}

/// The Idols Screen's top layer that is the Idol View, where an Orbit starts.
const IDOL_VIEW_LAYER: &str = "Idol";
/// what the pointer does with the Idol View (`idol_view_pointer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdolPointer { Hover, Orbit, Pan }

/// Zoom a wheel notch takes, of the game's 0..1.
const ZOOM_STEP: f32 = 0.1;

/// The node layers declared by the Screen's layout row.
fn top_layers(index: usize) -> &'static [super::screen_transform::TopLayer] {
    if index < ScreenTransform::scripted_len() { ScreenTransform::scripted(index).layout.top_layers() } else { &[] }
}

/// The bottom Board's node layers declared by the Screen's layout row.
fn bottom_layers(index: usize) -> &'static [super::screen_transform::TopLayer] {
    if index < ScreenTransform::scripted_len() { ScreenTransform::scripted(index).layout.bottom_layers() } else { &[] }
}

/// The texture layers declared by the Screen's layout row.
fn texture_layers(index: usize) -> &'static [super::screen_transform::TextureLayer] {
    if index < ScreenTransform::scripted_len() { ScreenTransform::scripted(index).layout.texture_layers() } else { &[] }
}

/// A texture layer's own label, model and native box, if the part is one.
fn texture_layer(index: usize, model: Option<&str>) -> Option<super::screen_transform::TextureLayer> {
    texture_layers(index).iter().copied().find(|&(layer, ..)| Some(layer) == model)
}

/// The Placement that draws a texture layer's model: the node layer owning
/// it, or the Details card when no node layer does.
fn texture_owner(index: usize, parts: &[Part], model: &str) -> Option<Placement> {
    let owner = top_layers(index).iter().find(|&&(_, owns, _)| owns == model).map(|&(layer, ..)| layer);
    parts.iter().find(|part| match owner { Some(layer) => part.model == Some(layer), None => part.backdrop }).map(|part| part.place)
}

/// A texture layer's box as shown, kept inside where its texture can draw:
/// the native box moved with its owner's Placement. Its size never exceeds
/// that box and it slides back inside, so the drawing matches the editor.
fn clamp_texture_box(to: [f32; 4], native: [f32; 4], owner: Placement) -> [f32; 4] {
    let area = owner.to_box(native);
    // max then min, not clamp: a full-size box rounds its bounds a hair apart
    let (width, height) = (to[2].max(1.0).min(area[2].max(1.0)), to[3].max(1.0).min(area[3].max(1.0)));
    [to[0].min(area[0] + area[2] - width).max(area[0]), to[1].min(area[1] + area[3] - height).max(area[1]), width, height]
}

/// The material's texture Scale and Translate (U, V) that draw a texture
/// whose identity box is `native` into `shown`, both in the owner's native
/// pixels. Measured on the Idols emblem: Scale divides the box about its
/// bottom left corner and Translate moves it right and up by its size.
fn texture_transform(native: [f32; 4], shown: [f32; 4]) -> [f32; 4] {
    let [x, y, width, height] = native;
    [width / shown[2].max(0.01), height / shown[3].max(0.01), (shown[0] - x) / width, (y + height - shown[1] - shown[3]) / height]
}

/// Texture coordinator 0 of a CGFX material (`MTOB`): Scale U and V,
/// Rotate, Translate U and V, then flags whose low byte asks the engine to
/// rebuild the matrix from them (it clears it once done).
const MTOB_COORDINATOR: u32 = 0x16C;
const COORDINATOR_SCALE: u32 = 0x10;
const COORDINATOR_TRANSLATE: u32 = 0x1C;
const COORDINATOR_FLAGS: u32 = 0x24;
/// The Idols backdrop's texture-unit-0 commands in its `MTOB`: the border
/// colour, then (after the header for registers 0x81..0x84) the size and
/// the sampler parameters. ClampToBorder with a white border keeps the
/// texture's edge texels from smearing across the mesh when it shrinks
/// or moves; white is "no emblem" in this material.
const MTOB_BORDER: u32 = 0x2F0;
const MTOB_SAMPLER_HEADER: u32 = 0x2F4;
const MTOB_SAMPLER: u32 = 0x2FC;
const SAMPLER_HEADER: u32 = 0x804F_0081;
/// That header writes registers 0x81..0x85, so after the sampler come the
/// LOD word and the texture's physical address over 8; the format (register
/// 0x8E) is the command before the border, its header just after it.
const MTOB_SIZE: u32 = 0x2F8;
const MTOB_ADDRESS: u32 = 0x304;
const MTOB_FORMAT: u32 = 0x2E8;
const MTOB_FORMAT_HEADER: u32 = 0x2EC;
const FORMAT_HEADER: u32 = 0x000F_008E;
const WRAP_BORDER: u32 = 0x1100;
const WRAP_MASK: u32 = 0x7700;

/// Write a texture layer's transform into its model's materials. These
/// writes persist: the engine reads them on its own update, and the model
/// is the Screen's, released with it.
fn place_texture(system: &mut System, model: u32, transform: [f32; 4]) {
    if read_code(system, model) != 0x00D14AF4 { return; }
    let (start, end) = (read_word(system, model + 0x164), read_word(system, model + 0x168));
    if start == 0 || end < start || end - start > 128 * 4 || !system.memory.is_readable(start, end - start) { return; }
    for at in (start..end).step_by(4) {
        let material = read_word(system, at);
        if !system.memory.is_readable(material, 0x18) || read_code(system, material) != 0x00D1510C { continue; }
        for offset in [8, 0x14] {
            let mtob = read_word(system, material + offset);
            if mtob == 0 || !system.memory.is_readable(mtob, MTOB_SAMPLER + 4) || read_word(system, mtob + 4) != u32::from_le_bytes(*b"MTOB") { continue; }
            let coordinator = mtob + MTOB_COORDINATOR;
            // Scale U, V; Translate U, V (Rotate, between them, stays 0)
            let fields = [COORDINATOR_SCALE, COORDINATOR_SCALE + 4, COORDINATOR_TRANSLATE, COORDINATOR_TRANSLATE + 4];
            let old = fields.map(|at| f32::from_bits(read_word(system, coordinator + at)));
            if old != transform {
                for (at, value) in fields.into_iter().zip(transform) {
                    system.memory.write_bytes(coordinator + at, &value.to_le_bytes());
                }
                let flags = read_word(system, coordinator + COORDINATOR_FLAGS);
                system.memory.write_bytes(coordinator + COORDINATOR_FLAGS, &(flags | 1).to_le_bytes());
            }
            if read_word(system, mtob + MTOB_SAMPLER_HEADER) == SAMPLER_HEADER {
                system.memory.write_bytes(mtob + MTOB_BORDER, &u32::MAX.to_le_bytes());
                let sampler = read_word(system, mtob + MTOB_SAMPLER) & !WRAP_MASK | WRAP_BORDER;
                system.memory.write_bytes(mtob + MTOB_SAMPLER, &sampler.to_le_bytes());
            }
        }
    }
}

/// Place every texture layer of the Screen's top models from its part.
fn place_textures(system: &mut System, index: usize, top: u32) {
    if texture_layers(index).is_empty() { return; }
    let parts = system.aim_mouse.as_ref().unwrap().menu_top.parts.clone();
    let scene = read_word(system, top + 0x40);
    let layers = read_word(system, scene + SCENE_LAYERS);
    for layer in 0..0x10 {
        let list = read_word(system, layers + layer * LAYER_SIZE + 4);
        if list == 0 { continue; }
        let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
        if end < start || end - start > 0x1000 { continue; }
        for at in (start..end).step_by(4) {
            let model = read_word(system, at);
            let name = model_name(system, model);
            for &(label, owner, native) in texture_layers(index).iter().filter(|&&(_, owner, _)| owner == name) {
                let (Some(part), Some(place)) = (parts.iter().find(|part| part.model == Some(label)), texture_owner(index, &parts, owner)) else { continue };
                // Hidden, the texture moves wholly off its box.
                let transform = if !part.visible { [1.0, 1.0, 4.0, 4.0] } else {
                    let shown = clamp_texture_box(part.place.to, native, place);
                    let [x, y] = place.unmap_point([shown[0], shown[1]]);
                    texture_transform(native, [x, y, shown[2] * place.from[2] / place.to[2], shown[3] * place.from[3] / place.to[3]])
                };
                place_texture(system, model, transform);
            }
        }
    }
}

/// One texture a Scripted Menu layer draws with, as its material binds it
/// to texture unit 0: the model and material it belongs to, where its
/// largest size sits and that size's bytes, as the texture pack hashes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerTexture {
    pub model: String,
    pub material: String,
    pub address: u32,
    pub format: zakuro_gpu::texture::TextureFormat,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Whether a Scripted Menu layer (its `Part::model` label) draws this
/// model's mesh node: a node layer owns the nodes `top_layer` gives it, a
/// texture layer its whole owner, any other the model it is named for or,
/// on File Select, the node.
fn layer_owns(screen: usize, label: &str, model: &str, node: &str) -> bool {
    for layers in [top_layers(screen), bottom_layers(screen)] {
        if layers.iter().any(|&(layer, ..)| layer == label) {
            return top_layer(layers, model, node) == Some(label);
        }
    }
    if let Some((_, owner, _)) = texture_layer(screen, Some(label)) { return owner == model; }
    model == label || node == label
}

/// A scene model's mesh node names, by node index.
fn node_names(system: &mut System, model: u32) -> Vec<String> {
    let cmdl = read_word(system, model + 8);
    let dictionary = read_word(system, cmdl + 0xD0);
    if cmdl == 0 || dictionary == 0 { return Vec::new(); }
    let dictionary = cmdl + 0xD0 + dictionary;
    let count = read_word(system, dictionary + 8).min(512);
    (0..count).map(|node| {
        let name = dictionary + 0x24 + node * 0x10;
        let name = name.wrapping_add(read_word(system, name));
        c_string(system, name)
    }).collect()
}

/// The texture a material binds to unit 0: its runtime copy's commands
/// (the copy is what draws, and code rebinds some, such as the Armory's
/// icons), else the file `MTOB`'s.
fn material_texture(system: &mut System, material: u32) -> Option<(String, u32, u32, u32, u32)> {
    if !system.memory.is_readable(material, 0x18) || read_code(system, material) != 0x00D1510C { return None; }
    let mut mtob = None;
    for offset in [0x14, 8] {
        let at = read_word(system, material + offset);
        if at != 0 && system.memory.is_readable(at, MTOB_ADDRESS + 4) && read_word(system, at + 4) == u32::from_le_bytes(*b"MTOB") {
            mtob = Some(at);
            break;
        }
    }
    let mtob = mtob?;
    if read_word(system, mtob + MTOB_SAMPLER_HEADER) != SAMPLER_HEADER || read_word(system, mtob + MTOB_FORMAT_HEADER) != FORMAT_HEADER { return None; }
    // the runtime copy's name offset does not reach the file's strings
    let file = read_word(system, material + 8);
    let name = if file != 0 && system.memory.is_readable(file, 0x10) { read_word(system, file + 0xC) } else { 0 };
    let name = if name == 0 { String::new() } else { c_string(system, (file + 0xC).wrapping_add(name)) };
    let size = read_word(system, mtob + MTOB_SIZE);
    let physical = read_word(system, mtob + MTOB_ADDRESS).wrapping_mul(8);
    Some((name, physical, read_word(system, mtob + MTOB_FORMAT), (size >> 16) & 0x7FF, size & 0x7FF))
}

/// The materials of an Options button or On/Off Row that draw its label
/// atlas: the label and frame art, and the On and Off outlined.
const LABEL_MATERIALS: [&str; 2] = ["lm013", "lm014"];

/// Where a Row's label materials bind their atlas: the address command in
/// the runtime copy of each, which draws, and the atlas' own physical
/// address, from the menu's file.
pub(super) fn label_addresses(system: &mut System, model: u32) -> Vec<(u32, u32)> {
    if read_code(system, model) != 0x00D14AF4 { return Vec::new(); }
    let (start, end) = (read_word(system, model + 0x164), read_word(system, model + 0x168));
    if start == 0 || end < start || end - start > 128 * 4 || !system.memory.is_readable(start, end - start) { return Vec::new(); }
    let mut found = Vec::new();
    for at in (start..end).step_by(4) {
        let material = read_word(system, at);
        if !material_texture(system, material).is_some_and(|(name, ..)| LABEL_MATERIALS.contains(&name.as_str())) { continue; }
        let (file, runtime) = (read_word(system, material + 8), read_word(system, material + 0x14));
        if file == 0 || runtime == 0 || file == runtime || !system.memory.is_readable(file, MTOB_ADDRESS + 4) { continue; }
        if read_word(system, file + MTOB_SAMPLER_HEADER) != SAMPLER_HEADER { continue; }
        found.push((runtime + MTOB_ADDRESS, read_word(system, file + MTOB_ADDRESS).wrapping_mul(8)));
    }
    found
}

/// The textures Scripted Menu layer `index` (of `editor_layers`) draws
/// with, read from its models' materials in the menu scene, for the layout
/// editor to write into the texture pack. A layer with no model of its own
/// (the backdrop, the hint, Chapter Select's cuts) has none.
pub fn layer_textures(system: &mut System, index: usize) -> Result<Vec<LayerTexture>, String> {
    use zakuro_gpu::texture::TextureFormat;
    let mouse = system.aim_mouse.as_ref().ok_or("no menu is drawn")?;
    let screen = mouse.editor_scripted_index().ok_or("textures open from a Scripted Menu's layers only")?;
    let part = mouse.menu_top.parts.get(index).ok_or("that layer is gone")?;
    let label = part.model.ok_or("this layer draws no model of its own, so it has no texture to open")?;
    let bottom = mouse.bottom_scene.ok_or("no menu scene is drawn")?;
    let scene = read_word(system, bottom + 0x40);
    if scene == 0 { return Err("no menu scene is drawn".to_owned()); }
    let layers = read_word(system, scene + SCENE_LAYERS);
    let mut models = Vec::new();
    for layer in 0..0x14 {
        let list = read_word(system, layers + layer * LAYER_SIZE + 4);
        if list == 0 { continue; }
        let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
        if end < start || end - start > 0x1000 { continue; }
        for at in (start..end).step_by(4) {
            let model = read_word(system, at);
            if !models.contains(&model) { models.push(model); }
        }
    }
    let mut found: Vec<LayerTexture> = Vec::new();
    for model in models {
        let name = model_name(system, model);
        if name.is_empty() { continue; }
        let nodes = node_names(system, model);
        let mut materials = Vec::new();
        for mesh in super::meshes_up_to(system, model, 512) {
            let node = read_word(system, mesh + 0x26) as i16;
            let node = usize::try_from(node).ok().and_then(|node| nodes.get(node)).map_or("", String::as_str);
            let material = read_word(system, mesh + 0x1C);
            if layer_owns(screen, label, &name, node) && !materials.contains(&material) { materials.push(material); }
        }
        let (start, end) = (read_word(system, model + 0x164), read_word(system, model + 0x168));
        if start == 0 || end < start || end - start > 512 * 4 { continue; }
        for material in materials.into_iter().filter(|&material| material < (end - start) / 4) {
            let material = read_word(system, start + material * 4);
            let Some((material, physical, format, width, height)) = material_texture(system, material) else { continue };
            let format = TextureFormat::from_raw(format);
            if matches!(format, TextureFormat::Unknown(_)) || !(1..=1024).contains(&width) || !(1..=1024).contains(&height) { continue; }
            let address = system.virtual_address(physical);
            if found.iter().any(|texture| (texture.address, texture.format, texture.width, texture.height) == (address, format, width, height)) { continue; }
            let length = (width * height * format.bits_per_pixel()).div_ceil(8);
            if !system.memory.is_readable(address, length) { continue; }
            let mut data = vec![0; length as usize];
            system.memory.read_bytes(address, &mut data);
            found.push(LayerTexture { model: name.clone(), material, address, format, width, height, data });
        }
    }
    if found.is_empty() { return Err(format!("found no texture drawn for {label}")); }
    Ok(found)
}

/// Whether a bottom node layer is drawn whole. Its mesh nodes already keep
/// it from showing the others, and its words are the strings anchored in
/// its box (`font`), so its box is only where it is placed and taken hold
/// of, never a cut: art reaching past it (a button's frame, a weapon's
/// taller stats card) still shows. Only the game's own cuts (a scrolling
/// list's window) apply. Chapter Results is the first Screen drawn so.
fn uncut_layer(index: usize, part: &Part) -> bool {
    UNCUT_BOARDS.contains(&index) && !part.top && bottom_layer_part(index, part.model)
        && !part.model.is_some_and(|layer| LIST_WINDOWS.contains(&(index, layer)))
}

/// Screens whose bottom node layers are drawn whole (`uncut_layer`).
const UNCUT_BOARDS: &[usize] = &[17, 26, 28, 32];

/// Lists whose box is their window: the game scrolls their items past it
/// and hides them with a mask mesh in another layer (Fuse's Frame mask),
/// so these alone are still cut at their boxes.
const LIST_WINDOWS: &[(usize, &str)] = &[(17, "Weapon A list"), (17, "Weapon B list")];

/// Whether a bottom Board part is one of the Screen's node layers.
fn bottom_layer_part(index: usize, model: Option<&str>) -> bool {
    model.is_some_and(|model| bottom_layers(index).iter().any(|&(layer, ..)| layer == model))
}

/// Whether a Board Control is cut at its box and may show the game's text:
/// the Armory's text Controls and every bottom node layer.
fn board_text(index: usize, model: Option<&str>) -> bool {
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
fn idols_takes_pointer(model: Option<&str>, list_page: bool) -> bool {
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
const FUSE_PHASE: u32 = 0x2B20;

/// whether Fuse Weapons is asking or fusing rather than taking Board input.
fn fuse_dialog(phase: u32) -> bool {
    (5..=8).contains(&phase)
}

/// Fuse Weapons' layers that draw only while it asks or fuses. Left out of
/// the Board's frames, the Board replays 14 bottom layers: at 17, the
/// loading after an equip froze, as Powers' entry did with too many
/// replays (any one fewer avoided it).
fn fuse_dialog_part(model: Option<&str>) -> bool {
    matches!(model, Some("Fusion dialog" | "Fusion flash" | "Window"))
}

/// Fuse Weapons' layers the game hides while it asks or fuses. Left out
/// then, the dialog's three layers keep the Board at 14 replays: at 17,
/// the first frame of Fuse/Cancel bound no framebuffer (a read of guest
/// 0x1C in 0x00B8C030, from 0x009166E0) and the bottom stopped updating.
fn fuse_board_part(model: Option<&str>) -> bool {
    matches!(model, Some("Weapon A scroll bar" | "Weapon B scroll bar" | "Back"))
}

/// whether a Fuse Weapons layer takes the pointer in this phase: the
/// Board's Controls, or only the Fusion dialog while it asks.
fn fuse_takes_pointer(model: Option<&str>, phase: u32) -> bool {
    match model {
        Some("Back" | "Weapon A list" | "Weapon B list" | "Weapon A scroll bar" | "Weapon B scroll bar"
            | "Fusion grid" | "Sort order") => !fuse_dialog(phase),
        Some("Fusion dialog") => fuse_dialog(phase),
        _ => false,
    }
}

fn board_text_now(index: usize, model: Option<&str>, idols_list: bool, fuse_phase: u32) -> bool {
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
fn top_layer(layers: &'static [super::screen_transform::TopLayer], model: &str, node: &str) -> Option<&'static str> {
    let owns = |owner: &str| owner.strip_suffix('*').map_or(owner == model, |prefix| model.starts_with(prefix));
    layers.iter().find(|(_, owner, nodes)| owns(owner) && nodes.contains(&node))
        .or_else(|| layers.iter().find(|(_, owner, nodes)| owns(owner) && nodes.is_empty()))
        .map(|&(layer, ..)| layer)
}

/// whether the Screen's heart counter is a top part of its own.
fn heart_layout(index: usize) -> bool {
    index < ScreenTransform::scripted_len() && ScreenTransform::scripted(index).layout.heart()
}

/// Armory Controls keep the details card beside them.
fn armory_board(index: usize) -> bool {
    index < ScreenTransform::scripted_len() && matches!(ScreenTransform::scripted(index).layout, LayoutKind::Board { .. })
}

/// Armory models drawn with a Control: its cursor and the markers or
/// pieces over it. Replaying the whole Board for each Control exhausts the
/// game's drawing buffer.
fn board_companions(model: &str) -> &'static [&'static str] {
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
const DEPTH_LAYERED: &[&str] = &["MenColGifBt0002", "MenContinueBt0001"];

/// Armory Controls that show the game's text: names, stats, rows and labels.
const BOARD_TEXT: &[&str] = &[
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
/// so that it covers its own 3DS place.
const CHAPTER_LAYERS: [(&str, bool, [f32; 4]); 8] = [
    ("Title", true, [110.0, 18.0, 233.15, 50.0]),
    ("Picture", true, [54.0, 68.0, 304.0, 98.0]),
    ("Stats", true, [36.0, 168.0, 276.0, 64.0]),
    ("Back", false, [0.0, 190.0, 64.0, 50.0]),
    ("Hint strip", false, [200.0, 186.0, 90.0, 26.0]),
    ("Band", true, [40.0, 27.0, 320.0, 41.0]),
    ("Board", true, [52.0, 70.0, 320.0, 112.0]),
    ("Label", true, [13.2, 18.0, 96.8, 50.0]),
];
const CHAPTER_TITLE: usize = 0;
#[cfg(test)]
const CHAPTER_PICTURE: usize = 1;
#[cfg(test)]
const CHAPTER_STATS: usize = 2;
const CHAPTER_BAND: usize = 5;
const CHAPTER_BOARD: usize = 6;
const CHAPTER_LABEL: usize = 7;

/// whether a Chapter Select layer is scenery: drawn from the backdrop's
/// nodes, without words, under the other layers.
fn chapter_scenery(index: usize) -> bool {
    matches!(index, CHAPTER_BAND | CHAPTER_BOARD)
}
/// The window width Patrick laid Chapter Select out at in the Layout
/// editor (2026-12-09), and the boxes he gave its top-screen Layers there.
const CHAPTER_EDITED_WIDTH: f32 = 456.6898;
const CHAPTER_EDITED: [(&str, [f32; 4]); 4] = [
    ("title", [180.2247, 28.64, 159.60492, 34.227947]),
    ("picture", [36.087997, 86.11432, 187.35867, 60.39852]),
    ("stats", [260.19458, 100.66642, 126.51662, 37.486404]),
    ("label", [109.68089, 28.64, 66.26531, 34.227947]),
];

/// Chapter Select's top-screen Layers as rules the Layout editor can
/// change, by key (`kiu/menu-layout.toml` holds them;
/// `the_committed_layout_is_the_index_keyed_one_by_name` checks they are
/// these). The label ("Chapter N" with its laurels) beside the title, the
/// picture and the records sit where Patrick put them in the editor
/// (CHAPTER_EDITED), each keeping its size (shrinking below 400), its
/// place across from the window's middle, so they keep their arrangement
/// and gaps at every width, and its share of the room down. The Band and
/// the Board, scenery cut from the backdrop, are hidden: the stretched
/// backdrop already shows them; shown again, they Span across on it.
pub fn chapter_rules() -> [(&'static str, LayerRule); 6] {
    let at = |index: usize| CHAPTER_LAYERS[index].2;
    let edited = |key: &str| {
        let [x, y, w, h] = CHAPTER_EDITED.iter().find(|&&(kept, _)| kept == key).expect("an edited Layer").1;
        let anchor = Anchor { h: Horizontal::Centre, v: Vertical::Share(y / (240.0 - h)) };
        LayerRule::new(Role::Information, anchor, [x - (CHAPTER_EDITED_WIDTH - w) * 0.5, 0.0], [w, h], ScaleMode::Fit, true)
    };
    let span = |from: [f32; 4]| LayerRule::new(Role::Decoration, Anchor { h: Horizontal::Span, v: Vertical::Top }, [from[0], from[1]], [from[2], from[3]], ScaleMode::Fixed, false);
    [
        ("title", edited("title")),
        ("picture", edited("picture")),
        // The 9.0 difficulty name extends past the original records box.
        ("stats", LayerRule { clip_padding: [0.0, 0.0, 48.0, 0.0], ..edited("stats") }),
        ("band", span(at(CHAPTER_BAND))),
        ("board", span(at(CHAPTER_BOARD))),
        ("label", edited("label")),
    ]
}

/// where `chapter_rules` puts Chapter Select's top-screen Layers at `width`.
fn chapter_top(width: f32) -> Vec<(usize, Placement)> {
    let index = |key: &str| CHAPTER_LAYERS.iter().position(|&(name, ..)| kebab(name) == key).expect("a Chapter Select layer");
    chapter_rules().into_iter().map(|(key, rule)| {
        let at = index(key);
        (at, Placement { from: CHAPTER_LAYERS[at].2, to: rule.resolve(width) })
    }).collect()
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

fn seat_axis(at: f32, size: f32, from: f32, to: f32, scale: f32) -> [f32; 2] {
    if size >= from { return [at * to / from, size * to / from]; }
    let shown = size * scale;
    let at = if at < 0.0 { at } else if at > from - size { at + (to - shown) - (from - size) } else { at / (from - size) * (to - shown) };
    [at, shown]
}

/// The inverse of `seat_override`: a box placed at `width`, kept at 400.
#[cfg(test)]
fn unseat_override(to: [f32; 4], width: f32) -> [f32; 4] {
    let scale = (width / 400.0).min(1.0);
    let [x, w] = unseat_axis(to[0], to[2], 400.0, width, scale);
    let [y, h] = unseat_axis(to[1], to[3], 240.0, 240.0, scale);
    [x, y, w, h]
}

#[cfg(test)]
fn unseat_axis(at: f32, shown: f32, from: f32, to: f32, scale: f32) -> [f32; 2] {
    if shown >= to { return [at * from / to, shown * from / to]; }
    let size = (shown / scale).min(from - 0.01);
    let at = if at < 0.0 { at } else if at > to - shown { at - (to - shown) + (from - size) } else { at / (to - shown) * (from - size) };
    [at, size]
}

/// File Select's layers, by index, as the editor names them.
const FILE_SELECT_NAMES: [&str; 16] = [
    "Book I", "Book II", "Book III", "Back", "How to Play", "HOME hint", "Player information Board", "Bottom-screen background",
    "Paper background", "Coloured ribbons", "Top-left decoration", "Bottom-left decoration", "Bottom-right decoration",
    "Right-edge decoration", "Feather decoration", "Coloured crest",
];

/// a name as a key's words: lower case, spaces as dashes.
fn kebab(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

/// a Layer's key before repeats are numbered (ADR 0019): its model's name,
/// with its nodes for a node layer, or the port's fixed name for a layer
/// with no model of its own.
fn layer_key_base(screen: usize, index: usize, part: &Part) -> String {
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
        if let Some(layer) = top_layers(screen).iter().find(|&&(name, ..)| name == label) { return node_key(layer); }
        if let Some((_, model, _)) = texture_layer(screen, Some(label)) { return format!("{model}:texture"); }
    } else if let Some(layer) = bottom_layers(screen).iter().find(|&&(name, ..)| name == label) {
        return node_key(layer);
    }
    label.to_owned()
}

/// numbers repeated keys `#2`, `#3`, in order.
fn number_keys(bases: impl IntoIterator<Item = String>) -> Vec<String> {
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

/// a Scripted Menu's Layer keys, by part index, as the port lays it out.
/// Chapter Select's Rows come after these (`scripted_layer_key`).
pub fn scripted_layer_keys(screen: usize) -> Vec<String> {
    if screen >= ScreenTransform::scripted_len() { return Vec::new(); }
    let parts = layout(screen, 400.0).1;
    number_keys(parts.iter().enumerate().map(|(index, part)| layer_key_base(screen, index, part)))
}

/// one Layer's key, Chapter Select's Rows (`row`, `row#2`, ...) included.
pub fn scripted_layer_key(screen: usize, index: usize) -> Option<String> {
    let keys = scripted_layer_keys(screen);
    if let Some(key) = keys.get(index) { return Some(key.clone()); }
    let chapter = screen < ScreenTransform::scripted_len() && matches!(ScreenTransform::scripted(screen).layout, LayoutKind::Chapter);
    chapter.then(|| match index - keys.len() { 0 => "row".to_owned(), row => format!("row#{}", row + 1) })
}

/// the part index a saved key means on the port's layout now, if it has it.
pub fn scripted_layer_index(screen: usize, key: &str) -> Option<usize> {
    let keys = scripted_layer_keys(screen);
    if let Some(index) = keys.iter().position(|known| known == key) { return Some(index); }
    let chapter = screen < ScreenTransform::scripted_len() && matches!(ScreenTransform::scripted(screen).layout, LayoutKind::Chapter);
    if !chapter { return None; }
    let row = match key.strip_prefix("row") {
        Some("") => 1,
        Some(number) => number.strip_prefix('#')?.parse::<usize>().ok().filter(|&row| row >= 2)?,
        None => return None,
    };
    Some(keys.len() + row - 1)
}

/// the Role a layer's name suggests: Background, Hint, Decoration,
/// Information or Board, or `otherwise`.
fn role_named(name: &str, otherwise: Role) -> Role {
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
fn part_role(screen: usize, index: usize, part: &Part) -> Role {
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
        return match index { 0..=4 => Role::Control, 5 => Role::Hint, 6 => Role::Information, 7 | 8 => Role::Background, _ => Role::Decoration };
    }
    // a bottom-screen part drawn over most of the screen is the panel the
    // Controls sit on, not one of them
    let [_, _, from_width, from_height] = part.place.from;
    if !part.top && from_width * from_height >= 0.75 * 320.0 * 240.0 {
        return Role::Board;
    }
    let Some(label) = part.model else {
        return if part.top { Role::Hint } else if screen == CHOICE_BOX && index == 0 { Role::Information } else { Role::Board };
    };
    if part.top {
        if label == "MenCmnUpHeart0000" { return Role::Information; }
        if super::screen_transform::HINT_BACKING.contains(&label) { return Role::Hint; }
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
    if screen >= ScreenTransform::scripted_len() { return Vec::new(); }
    layout(screen, 400.0).1.iter().enumerate().map(|(index, part)| part_role(screen, index, part)).collect()
}

/// a Scripted Menu's Layers at a top `width`, as the port lays them out
/// with `overrides` and `hidden` over it, for Check all widths. The parts
/// only the running game adds (a Dialog, Chapter Select's Rows) are not
/// among them.
pub fn scripted_layers_at(screen: usize, width: f32, overrides: &[(usize, usize, LayerRule)], hidden: &[(usize, usize)], parents: &[(usize, usize, usize)]) -> Vec<super::layout_check::CheckedLayer> {
    if screen >= ScreenTransform::scripted_len() { return Vec::new(); }
    let keys = scripted_layer_keys(screen);
    let roles = scripted_layer_roles(screen);
    let mut parts = layout(screen, width).1;
    seat_parts(screen, width, &mut parts, overrides, parents);
    let boards = boards_of(screen, parents);
    parts.iter().enumerate().map(|(index, part)| {
        let rule = overrides.iter().find(|&&(kept, at, _)| (kept, at) == (screen, index)).map(|&(.., rule)| rule);
        let visible = part.visible && !hidden.contains(&(screen, index));
        let role = rule.map_or_else(|| roles.get(index).copied().unwrap_or(Role::Control), |rule| rule.role);
        let mut layer = super::layout_check::CheckedLayer::new(index, keys.get(index).cloned().unwrap_or_default(), role, part.place.to, visible, rule, width);
        layer.board = boards.iter().find(|&&(child, _)| child == index).map(|&(_, board)| board);
        layer
    }).collect()
}

/// Check all widths for a Scripted Menu with `overrides`, `hidden` and
/// its Controls' Boards.
pub fn check_scripted_screen(screen: usize, overrides: &[(usize, usize, LayerRule)], hidden: &[(usize, usize)], parents: &[(usize, usize, usize)]) -> Vec<super::layout_check::Problem> {
    super::layout_check::check(|width| scripted_layers_at(screen, width, overrides, hidden, parents))
}

/// the Role of a layer the port has now, Chapter Select's Rows included.
fn layer_role(screen: usize, index: usize) -> Role {
    scripted_layer_roles(screen).get(index).copied().unwrap_or(Role::Control)
}

/// the edits' rules, as `begin` reads them.
fn mouse_overrides(system: &System) -> Vec<(usize, usize, LayerRule)> {
    system.aim_mouse.as_ref().map_or_else(Vec::new, |mouse| mouse.menu_top.overrides.clone())
}

/// the parts of `screen` whose rule gives them the Background Role: drawn
/// at the back, taking no pointer.
fn background_parts(screen: usize, overrides: &[(usize, usize, LayerRule)]) -> Vec<usize> {
    overrides.iter().filter(|&&(kept, _, rule)| kept == screen && rule.role == Role::Background).map(|&(_, part, _)| part).collect()
}

/// at most this many copies of a tiled Background are replayed.
const MOST_TILES: usize = 64;

/// `order` with each tiled Background's step repeated once per copy, and
/// the copy's box for every step (none for the rest).
fn tile_order(screen: usize, width: f32, order: Vec<usize>, overrides: &[(usize, usize, LayerRule)]) -> (Vec<usize>, Vec<Option<[f32; 4]>>) {
    let mut steps = Vec::with_capacity(order.len());
    let mut places = Vec::with_capacity(order.len());
    for part in order {
        let rule = overrides.iter().find(|&&(kept, at, _)| (kept, at) == (screen, part)).map(|&(.., rule)| rule)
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

/// a Board's size at the design: its rule's, or where the port lays it out
/// at 400 wide.
fn board_design(screen: usize, board: usize, overrides: &[(usize, usize, LayerRule)]) -> [f32; 2] {
    match overrides.iter().find(|&&(kept, at, _)| (kept, at) == (screen, board)) {
        Some(&(.., rule)) => rule.size,
        None => layout(screen, 400.0).1.get(board).map_or([400.0, 240.0], |part| [part.place.to[2], part.place.to[3]]),
    }
}

/// the Board each Control of `screen` sits in, one level only: a Board
/// that is itself in a Board carries nothing.
fn boards_of(screen: usize, parents: &[(usize, usize, usize)]) -> Vec<(usize, usize)> {
    let of_screen: Vec<(usize, usize)> = parents.iter().filter(|&&(kept, ..)| kept == screen).map(|&(_, child, board)| (child, board)).collect();
    of_screen.iter().copied().filter(|&(child, board)| child != board && !of_screen.iter().any(|&(other, _)| other == board)).collect()
}

/// puts `screen`'s parts at `width` where their rules say: each edited
/// layer's rule over the port's layout, a Control in a Board inside the
/// Board's box.
fn seat_parts(screen: usize, top: impl Into<zakuro_gpu::TopSize>, parts: &mut [Part], overrides: &[(usize, usize, LayerRule)], parents: &[(usize, usize, usize)]) {
    let size = top.into();
    let width = size.width;
    let bounds = size.bounds();
    for (index, part) in parts.iter_mut().enumerate() {
        let rule = overrides.iter().find(|&&(kept, at, _)| kept == screen && at == index)
            .map(|&(_, _, rule)| rule);
        if let Some(rule) = rule {
            part.place.to = rule.resolve_in(bounds, [400.0, 240.0]);
        } else if part.chapter && !part.top {
            part.place.to[1] -= bounds[1];
        } else if part_role(screen, index, part) == Role::Background && part.place.to == [0.0, 0.0, width, 240.0] {
            part.place.to = bounds;
        }
    }
    for (child, board) in boards_of(screen, parents) {
        let Some(rule) = overrides.iter().find(|&&(kept, at, _)| (kept, at) == (screen, child)).map(|&(.., rule)| rule) else { continue };
        let Some(within) = parts.get(board).map(|part| part.place.to) else { continue };
        let design = board_design(screen, board, overrides);
        if let Some(part) = parts.get_mut(child) { part.place.to = rule.resolve_in(within, design); }
    }
    // the Armory Driver follows the card and Back wherever their rules put them
    if let Some(weapon) = armory_wide(screen) {
        drive_armory(screen, width, weapon, parts, |part| overrides.iter().any(|&(kept, at, _)| (kept, at) == (screen, part)));
    }
}

fn layout(index: usize, width: f32) -> (Placement, Vec<Part>) {
    let extra = index.checked_sub(ScreenTransform::scripted_len());
    let kind = extra.is_none().then(|| ScreenTransform::scripted(index).layout);
    if matches!(kind, Some(LayoutKind::Chapter)) {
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
        let mut parts: Vec<Part> = CHAPTER_LAYERS.iter().map(|&(_, top, from)| part(top, cut(if top { details } else { controls }, from))).collect();
        for (index, place) in chapter_top(width) { parts[index].place = place; }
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
        parts.reserve(16);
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
    for (at, &(layer, ..)) in top_layers.iter().enumerate() {
        // Several models can supply the same Layer as the Cursor moves.
        if top_layers[..at].iter().any(|&(earlier, ..)| earlier == layer) { continue; }
        let place = hint_place.filter(|_| super::screen_transform::HINT_BACKING.contains(&layer)).unwrap_or(native);
        parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: true, model: Some(layer), place });
    }
    // After the node layers, so their saved indices are kept.
    for &(layer, _, from) in kind.map_or(&[][..], LayoutKind::texture_layers) {
        parts.push(Part { visible: true, backdrop: false, chapter: false, dialog: false, idol: None, top: true, model: Some(layer), place: Placement { from, to: native.to_box(from) } });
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
fn armory_wide(index: usize) -> Option<Option<[f32; 4]>> {
    match index {
        16 | 17 | 18 => Some(None),
        19 => Some(Some(ARMORY_WEAPON_LIST)),
        20 => Some(Some(ARMORY_WEAPON_CATEGORY)),
        _ => None,
    }
}

/// The weapon and its shadow on Armory — Categories' and Armory — Weapons'
/// top screens, measured by drawing them alone.
const ARMORY_WEAPON_CATEGORY: [f32; 4] = [150.0, 64.0, 206.0, 108.0];
const ARMORY_WEAPON_LIST: [f32; 4] = [0.0, 96.0, 220.0, 114.0];
/// Room between the window's edges and the Armory's groups.
const ARMORY_MARGIN: f32 = 6.0;

/// whether a part is an Armory Screen's standalone Back button (Fuse Weapons'
/// Back sits inside its Frame and stays with the Board).
fn armory_back(part: &Part) -> bool {
    matches!(part.model, Some("MenEquipBt9999" | "MenAltersoldBt9999"))
}

/// whether the Armory Driver places a top part: the weapon, its shadow and
/// its flash on a Screen that shows one, and the hint (except on Fuse Weapons,
/// where the hint and Result bar have rules in the right-half Room).
fn armory_driven(screen: usize, weapon: Option<[f32; 4]>, part: &Part) -> bool {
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
fn room_height_for(room: f32, ratio: f32) -> f32 {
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
fn armory_part_rules(screen: usize, weapon: Option<[f32; 4]>, parts: &[Part]) -> Vec<(usize, LayerRule)> {
    let margin = ARMORY_MARGIN;
    let column = |left: Edge, right: Edge, top: f32, size: [f32; 2]| Room { left, top: Edge { share: 0.0, px: top }, right, bottom: Edge { share: 1.0, px: -margin }, size };
    let role = |index: usize, part: &Part| match part_role(screen, index, part) {
        // only the paper is drawn at the back
        Role::Background if part.model != Some("Paper background") => Role::Decoration,
        role => role,
    };
    let mut rules = Vec::new();
    // the Board: every Control but standalone Back, kept together at one scale
    let board = |part: &Part| !part.top && !armory_back(part);
    let bounds = parts.iter().filter(|part| board(part)).fold(None, |bounds: Option<[f32; 4]>, part| {
        let [x, y, w, h] = part.place.from;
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
        let [x, y, w, h] = part.place.from;
        let rule = if board(part) {
            LayerRule::new(role(index, part), Anchor::TOP_LEFT, [x - left, y - top], [w, h], ScaleMode::FitBoth, true).in_room(room)
        } else if armory_back(part) {
            let anchor = Anchor { h: Horizontal::Left, v: Vertical::Bottom };
            LayerRule::new(role(index, part), anchor, [0.0; 2], [w * 0.6, h * 0.6], ScaleMode::FitBoth, true)
                .in_room(Room { size: room.size.map(|size| size * 0.6), ..room })
        } else if part.model == Some("Paper background") {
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

/// Lays an Armory Screen out across the window by its rules and returns the
/// Details card's place: each part's source (the card's for what is on it,
/// the weapon's for the weapon), its rule's box, and the Armory Driver.
fn arrange_armory(screen: usize, width: f32, weapon: Option<[f32; 4]>, parts: &mut [Part]) -> Placement {
    let body = parts.iter().find(|part| part.backdrop).map_or([0.0, 0.0, 400.0, 240.0], |part| part.place.from);
    for part in parts.iter_mut().filter(|part| part.top && part.model != Some("Paper background")) {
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
fn drive_armory(screen: usize, width: f32, weapon: Option<[f32; 4]>, parts: &mut [Part], ruled: impl Fn(usize) -> bool) {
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
const IDOL_LAUNCHER: [f32; 4] = [40.0, 40.0, 240.0, 110.0];
const IDOL_FOUNTAIN: [f32; 4] = [60.0, 60.0, 200.0, 180.0];
const IDOL_EGGS: [f32; 4] = [262.0, 0.0, 58.0, 240.0];

fn idol_egg_group(system: &mut System, model: u32) -> IdolGroup {
    let skeleton = read_word(system, model + MODEL_SKELETON);
    let world = read_word(system, skeleton + SKELETON_WORLD);
    // Eggs move by their root bone; the native camera shows 32 world units across 320 pixels.
    let x = 160.0 + 10.0 * f32::from_bits(read_word(system, world + 0xC));
    if x < IDOL_EGGS[0] { IdolGroup::Launcher } else { IdolGroup::Eggs }
}

/// source width of Counters normally.
const IDOL_COUNTERS_WIDTH: f32 = 160.0;

/// source width of Counters while an idol's name bar shows.
const IDOL_NAME_WIDTH: f32 = 320.0;

fn idol_revealing(system: &mut System, object: u32) -> bool {
    // Native launch/reveal phases; phase 5 returns control to egg tossing.
    object != 0 && matches!(read_word(system, object + 0x430) & 0xFF, 2..=4)
}

/// where the egg queue goes on a top screen this wide: on the bowl's
/// transform, so an egg keeps its size and place as it leaves the queue.
fn idol_eggs(width: f32) -> Placement {
    Placement { from: IDOL_EGGS, to: idol_toss(width).to_box(IDOL_EGGS) }
}

/// where the bottom screen from the bowl's left edge goes: one transform for
/// the bowl, the fountain and the egg queue, so they stand together as the
/// game drew them, the queue down the right edge and its rail ending at the
/// bottom edge, as it did at the bottom screen's.
fn idol_toss(width: f32) -> Placement {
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
const IDOL_TOSS_SCREEN: usize = 25;
/// the game's choice box (No/Yes): SpotPass's over Other, and the one that
/// opens over Convert to Hearts and Idol Toss.
const CHOICE_BOX: usize = 11;
const IDOL_TOSS_FIRST_ROW: usize = 22;

/// the Screen a scripted update thunk's row draws and saves as.
pub(super) fn screen_of_row(index: usize) -> usize {
    if index == IDOL_TOSS_FIRST_ROW { IDOL_TOSS_SCREEN } else { index }
}

/// A Dialog over a Screen: the game's choice box (No/Yes,
/// `MenCmnWindowBt0000`) over the Screen under it (SpotPass's over Other,
/// the play-coin Dialog over Idol Toss, "Return without converting?" over
/// Convert to Hearts), or a Screen's own popup model (`SCREEN_DIALOGS`).
/// The Screen keeps its own layout, edits and order; the Dialog is one more
/// layer after them, drawn in front, centred on the top screen by its
/// window's live bounds, and while it is up it alone takes the pointer and
/// owns the words where it sits.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Dialog {
    /// the model it draws; while it is up no other layer draws it, or, when
    /// it draws only `nodes` of it, those nodes.
    model: &'static str,
    nodes: Option<&'static [&'static str]>,
    /// the Dialog's layer, last in `parts`.
    part: usize,
    /// its window on the bottom screen, in native pixels.
    window: [f32; 4],
    /// the window as shown on the top screen.
    shown: [f32; 4],
}

/// the choice box's model and its window: the background node, the box
/// itself (native 0..320 x 9..231 over Convert to Hearts). `BG_1` spans
/// past the whole screen, and two nodes sit off it, below.
const CHOICE_BOX_DIALOG: DialogModel = ("MenCmnWindowBt0000", &["BG"], None);

/// The registry rows that are the choice box's class rather than a Screen
/// of their own: SpotPass's, and Profile's Yes/No (whose class the game
/// also opens elsewhere). Their own layouts draw only when no Screen is
/// found under them.
fn dialog_row(index: usize) -> bool {
    matches!(index, 10 | CHOICE_BOX)
}

/// a menu text's draw priority, in the record FONT_DRAW takes (its place
/// at +0x2C/+0x30). Every Dialog's words draw at 0x111 (the choice box's
/// question and No/Yes, Redeem Hearts' "Buy this weapon?"); Rows draw at
/// others (Convert to Hearts' names 0 and values 0x22, Redeem Hearts' 0x100
/// and 0x122). A Dialog's own words are those near its window: Redeem's
/// question sits 18 pixels above its buttons.
const TEXT_PRIORITY: u32 = 0x5C;
const DIALOG_PRIORITY: u32 = 0x111;
const DIALOG_WORDS_MARGIN: f32 = 24.0;

/// a Dialog's model, the nodes that are its window (not its dim), and the
/// nodes it draws: all of the model, or only these, the rest staying with
/// the Screen where the game draws it.
type DialogModel = (&'static str, &'static [&'static str], Option<&'static [&'static str]>);

impl Dialog {
    /// whether the Dialog, not the Screen under it, draws this node.
    fn draws(&self, model: &str, node: &str) -> bool {
        model == self.model && self.nodes.is_none_or(|nodes| nodes.contains(&node))
    }
}

/// Screens' own popups, drawn by a model of the Screen's scene and shown
/// by animation, not by a class of their own.
const SCREEN_DIALOGS: &[(Screen, DialogModel)] = &[
    // "Buy this weapon?" No/Yes; `base` is the dim over the list
    (Screen::ArmoryRedeemHearts, ("MenAlterbuyBt0130", &["NN_B0000", "NN_B0001", "cursor", "cursor8", "base2"], None)),
    // Fuse/Cancel (`NN_B0000`, `NN_B0001`) and Equip? No/Yes (`NN_B00003`,
    // `NN_B00005`), one pair shown at a time, with their cursors and
    // `base2`, the line under the question. The model's dim, with its A
    // strip and B column frames (`pPlane2`, `pPlane4`, `A`, `B`, `Kakeru`)
    // that light the two picked weapons, stays with the Board.
    (Screen::ArmoryFuseWeapons, ("MenAltermixBt0010", FUSE_QUESTION, Some(FUSE_QUESTION))),
    // a weapon's Try It!/Equip It!/Back; `base` is the dim
    (Screen::ArmoryWeapons, ("MenEquipBt0130", &["NN_B0000", "NN_B0001", "NN_B0003", "cursor", "cursor7", "cursor8"], None)),
    // the weapon category filter: ten category icons on a board;
    // `NN_B0007` is the dim. Measured closed only (x 2027..2288).
    (Screen::ArmoryWeapons, ("MenEquipBt0131", &["base", "cursor", "icon0", "icon1", "icon2", "icon3",
        "icon4", "icon5", "icon6", "icon7", "icon8", "icon9"], None)),
    // File Select's red Delete Data chord overlay (shown while holding L on a populated book)
    (Screen::FileSelect, ("MenSelfileBt0100", &["BBG", "BBG2"], None)),
];

const FUSE_QUESTION: &[&str] = &["NN_B0000", "NN_B0001", "cursor8", "cursor9",
    "NN_B00003", "NN_B00005", "cursor3", "cursor5", "base2"];

/// the Screen's own popups; at most one is up at a time.
fn screen_dialogs(index: usize) -> impl Iterator<Item = DialogModel> {
    let screen = (index < ScreenTransform::scripted_len()).then(|| ScreenTransform::scripted(index).id);
    SCREEN_DIALOGS.iter().filter(move |&&(owner, _)| Some(owner) == screen).map(|&(_, source)| source)
}

/// the Screen open under the choice box, and its object: the newest other
/// menu still updating whose class is a registry row of its own.
fn dialog_host(system: &mut System) -> Option<(usize, u32)> {
    let open: Vec<(u32, u64)> = system.aim_mouse.as_ref()?.menus_open.iter().map(|&(object, first, _)| (object, first)).collect();
    let mut hosts: Vec<(usize, u32, u64)> = open.into_iter().filter_map(|(object, first)| {
        let vtable = read_code(system, object);
        let row = (0..ScreenTransform::scripted_len()).find(|&row| !dialog_row(row) && ScreenTransform::scripted(row).vtable() == Some(vtable))?;
        Some((screen_of_row(row), object, first))
    }).collect();
    hosts.sort_by_key(|&(.., first)| std::cmp::Reverse(first));
    hosts.first().map(|&(index, object, _)| (index, object))
}

/// a Dialog's window on the bottom screen: its window nodes whose meshes
/// have their middle on the screen; none while it is not up. Popups wait
/// slid off the screen (the Armory's at x 2000, the choice box at x -250
/// over Fuse Weapons and -508 over Treasure Hunt, half of it showing), and
/// Fuse Weapons keeps its other question's buttons off to the side.
fn dialog_window(system: &mut System, bottom: u32, (name, window, _): DialogModel) -> Option<[f32; 4]> {
    let lens = ListLens::of(system, bottom)?;
    let model = super::scene_models(system).into_iter().find(|(_, _, model, _)| model == name)?.1;
    let mut union: Option<[f32; 4]> = None;
    for &node in window {
        let Some(rect) = mesh_rect(system, model, &lens, |name| name == node) else { continue };
        if rect[2] <= 1.0 || rect[3] <= 1.0 || !inside([rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5], [0.0, 0.0, 320.0, 240.0]) { continue; }
        union = Some(union.map_or(rect, |o| {
            let (l, t) = (o[0].min(rect[0]), o[1].min(rect[1]));
            [l, t, (o[0] + o[2]).max(rect[0] + rect[2]) - l, (o[1] + o[3]).max(rect[1] + rect[3]) - t]
        }));
    }
    union
}

/// the model a layer draws: its own, or a node layer's owner.
fn part_model(index: usize, part: &Part) -> Option<&'static str> {
    let model = part.model?;
    Some(bottom_layers(index).iter().find(|&&(layer, ..)| layer == model).map_or(model, |&(_, owner, _)| owner))
}

/// the Dialog's layer: the bottom screen moved so the window's middle is
/// the top screen's, at its own size unless that does not fit.
fn dialog_part(model: &'static str, window: [f32; 4], width: f32) -> (Part, [f32; 4]) {
    let scale = 1.0_f32.min((width - 8.0) / window[2]).min(232.0 / window[3]);
    let middle = [window[0] + window[2] * 0.5, window[1] + window[3] * 0.5];
    let to = [width * 0.5 - middle[0] * scale, 120.0 - middle[1] * scale, 320.0 * scale, 240.0 * scale];
    let place = Placement { from: [0.0, 0.0, 320.0, 240.0], to };
    let [x, y] = place.map_point([window[0], window[1]]);
    let part = Part { visible: true, backdrop: false, chapter: false, dialog: true, idol: None, top: false, model: Some(model), place };
    (part, [x, y, window[2] * scale, window[3] * scale])
}

/// whether a word of a replay is drawn while a Dialog is up: none when it
/// says nothing. The Dialog draws its own (high priority, inside its
/// window); the Screen under it drops what the window covers, on the bottom
/// screen as the game drew it and on the top screen where it is placed.
fn dialog_word(system: &mut System, step: usize) -> Option<bool> {
    let menu_top = &system.aim_mouse.as_ref()?.menu_top;
    let dialog = menu_top.dialog?;
    let part = menu_top.part(step / 8)?.clone();
    let text = system.cpu.regs[0];
    let point = [f32::from_bits(read_word(system, text + 0x2C)), f32::from_bits(read_word(system, text + 0x30))];
    if part.dialog {
        if dialog.model == "MenSelfileBt0100" {
            return Some(inside(point, dialog.window));
        }
        let [x, y, w, h] = dialog.window;
        let words = [x - DIALOG_WORDS_MARGIN, y - DIALOG_WORDS_MARGIN, w + DIALOG_WORDS_MARGIN * 2.0, h + DIALOG_WORDS_MARGIN * 2.0];
        return Some(inside(point, words) && read_word(system, text + TEXT_PRIORITY) == DIALOG_PRIORITY);
    }
    let covered = (!part.top && inside(point, dialog.window)) || inside(part.place.map_point(point), dialog.shown);
    covered.then_some(false)
}

/// Screens whose graph navigation is redirected by `navigate`.
const NAVIGABLE_SCREENS: [usize; 17] = [0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 20, 21, 24];

/// A Control the editor can link: a graph node, or a weapon category
/// tile (and Back), which the game steps by index rather than by name.
fn navigation_control(screen: usize, part: &Part) -> bool {
    !part.top && (part.model.and_then(button_hash).is_some() || (screen == 20 && part.model.is_some()))
}

impl AimMouse {
    /// The native choice box is horizontal; it has no Up/Down actions.
    pub fn editor_navigation_directions(&self) -> [bool; 4] {
        if self.edited_screen() == Some(CHOICE_BOX) {
            [false, false, true, true]
        } else { [true; 4] }
    }

    pub fn editor_navigation_controls(&self) -> Vec<(usize, [Option<usize>; 4])> {
        if !self.editing_scripted() || self.menu_top.dialog.is_some() { return Vec::new(); }
        let Some((screen, ..)) = self.menu_screen else { return Vec::new() };
        if !NAVIGABLE_SCREENS.contains(&screen) { return Vec::new(); }
        self.menu_top.parts.iter().enumerate().filter(|(_, part)|
            self.menu_top.enabled(part) && navigation_control(screen, part)).map(|(index, _)| {
            let mut targets = [None; 4];
            for (slot, direction) in [NavigationDirection::Up, NavigationDirection::Down,
                NavigationDirection::Left, NavigationDirection::Right].into_iter().enumerate() {
                targets[slot] = self.navigation_links.iter().find(|link|
                    link.screen == screen && link.from == index && link.direction == direction).map(|link| link.to);
            }
            (index, targets)
        }).collect()
    }

    pub fn set_editor_navigation_link(&mut self, from: usize, direction: NavigationDirection, to: Option<usize>) {
        if !self.editing_scripted() || self.menu_top.dialog.is_some() { return; }
        let Some((screen, ..)) = self.menu_screen else { return };
        if !NAVIGABLE_SCREENS.contains(&screen) { return; }
        if screen == 11 && matches!(direction, NavigationDirection::Up | NavigationDirection::Down) { return; }
        let valid = |index| self.menu_top.parts.get(index).is_some_and(|part: &Part|
            self.menu_top.enabled(part) && navigation_control(screen, part));
        if !valid(from) || to.is_some_and(|index| !valid(index)) { return; }
        self.navigation_links.retain(|link| !(link.screen == screen && link.from == from && link.direction == direction));
        if let Some(to) = to { self.navigation_links.push(NavigationLink { screen, from, direction, to }); }
    }
}

/// The weapon category step, at its loop head: r5 the screen, r7 the
/// direction's table, r6 the candidate tried, r4 the candidate taken at
/// 0x001C670C, which also handles Back's return to its previous tile.
const CATEGORY_STEP: u32 = 0x001C66CC;
const CATEGORY_TAKE: u32 = 0x001C670C;
const CATEGORY_NONE: u32 = 0x001C66E4;
pub(super) const TARGETS: [u32; 4] = [CATEGORY_TAKE, CATEGORY_NONE, 0x002BC66C, 0x002BC6E8];
const CATEGORY: u32 = 0xDC;
const CATEGORY_BEFORE: u32 = 0xE0;
const CATEGORY_BACK: usize = 10;

fn navigate_categories(system: &mut System) {
    if system.cpu.regs[6] != 0 { return; }
    let (object, table) = (system.cpu.regs[5], region::usa(system, system.cpu.regs[7]));
    let direction = match table {
        0x00CA3180 => NavigationDirection::Left,
        0x00CA2AA0 => NavigationDirection::Right,
        0x00CA2730 => NavigationDirection::Up,
        0x00CA2E10 => NavigationDirection::Down,
        _ => return,
    };
    let from = read_word(system, object + CATEGORY) as usize;
    let Some(mouse) = system.aim_mouse.as_ref().filter(|mouse| mouse.menus_on_top
        && mouse.menu_screen.is_some_and(|(screen, owner, ..)| screen == 20 && owner == object)) else { return };
    if !mouse.menu_top.parts.get(from).is_some_and(|part| mouse.menu_top.enabled(part)) { return; }
    let Some(to) = mouse.navigation_links.iter().find(|link| link.screen == 20 && link.from == from && link.direction == direction)
        .map(|link| link.to).filter(|&to| to <= CATEGORY_BACK && mouse.menu_top.parts.get(to).is_some_and(|part| mouse.menu_top.enabled(part))) else { return };
    if to == from {
        system.cpu.regs[15] = region::game(system, CATEGORY_NONE);
        return;
    }
    if !category_unlocked(system, to as u32) { return; }
    if from == CATEGORY_BACK {
        // Back always returns to the tile saved here.
        system.memory.write_bytes(object + CATEGORY_BEFORE, &(to as u32).to_le_bytes());
    }
    system.cpu.regs[4] = to as u32;
    system.cpu.regs[15] = region::game(system, CATEGORY_TAKE);
}

/// Redirect the native graph lookup, not pad input. The native caller keeps
/// its repeat, availability checks, outline updates, sound and activation.
pub(super) fn navigate(system: &mut System, pc: u32) {
    if pc == 0x00241368 {
        let object = system.cpu.regs[4];
        let Some(_) = system.aim_mouse.as_ref().filter(|mouse| mouse.menus_on_top
            && mouse.menu_top.dialog.is_none()
            && mouse.menu_screen.is_some_and(|(screen, owner, ..)| screen == CHOICE_BOX && owner == object)) else { return };
        let direction = match region::usa(system, system.cpu.regs[14]) {
            0x002412A4 => NavigationDirection::Left,
            0x0024130C => NavigationDirection::Right,
            _ => return,
        };
        let from = read_word(system, object + DIALOG_PICKED) as usize + 1;
        let mouse = system.aim_mouse.as_ref().unwrap();
        if !mouse.menu_top.parts.get(from).is_some_and(|part| mouse.menu_top.enabled(part)) { return; }
        if let Some(link) = mouse.navigation_links.iter().find(|link|
            link.screen == 11 && link.from == from && link.direction == direction && (1..=2).contains(&link.to)
                && mouse.menu_top.parts.get(link.to).is_some_and(|part| mouse.menu_top.enabled(part))) {
            system.cpu.regs[0] = link.to as u32 - 1;
        }
        return;
    }
    if matches!(pc, 0x002D590C | 0x002D5B40 | 0x002D5D74 | 0x002D699C) {
        let direction = match pc {
            0x002D590C => NavigationDirection::Up,
            0x002D5B40 => NavigationDirection::Down,
            0x002D5D74 => NavigationDirection::Left,
            _ => NavigationDirection::Right,
        };
        let object = system.cpu.regs[0];
        let hash = read_word(system, object + BUTTONS_OUTLINED);
        let Some(mouse) = system.aim_mouse.as_ref().filter(|mouse| mouse.menus_on_top
            && mouse.menu_screen.is_some_and(|(screen, owner, ..)| screen == 8 && owner == object)) else { return };
        let Some(from) = mouse.menu_top.parts.iter().position(|part|
            mouse.menu_top.enabled(part) && part.model.and_then(button_hash) == Some(hash)) else { return };
        let Some(link) = mouse.navigation_links.iter().find(|link|
            link.screen == 8 && link.from == from && link.direction == direction) else { return };
        let Some(target) = mouse.menu_top.parts.get(link.to).filter(|part| mouse.menu_top.enabled(part))
            .and_then(|part| part.model).and_then(button_hash) else { return };
        // The native repeat controller has already selected this direction.
        // A link replaces navigation, not the slider's value adjustment.
        if read_word(system, system.cpu.regs[1]) & 5 == 0 {
            system.cpu.regs[15] = system.cpu.regs[14];
            return;
        }
        let owner = read_word(system, object + BUTTONS_SOUND_OWNER);
        let descriptor = kept_of_kind(system, owner, 0x00D70ED8);
        if descriptor == 0 { return; }
        for offset in (0x18..0x400).step_by(4) {
            let name = descriptor + offset;
            if read_word(system, name) != target || read_word(system, name + 8) != 0x20 { continue; }
            let text = read_word(system, name + 4);
            if !system.memory.is_readable(text, 1) { continue; }
            let flags = read_word(system, object + QUEUED);
            system.memory.write_bytes(object + QUEUED, &[(flags as u8 & !2) | 1]);
            system.memory.write_bytes(object + VOLUME_HELD, &[0; 8]);
            system.cpu.regs[0] = object + QUEUED_PART;
            system.cpu.regs[1] = name;
            system.cpu.regs[15] = region::game(system, QUEUE_PART);
            return;
        }
        return;
    }
    if pc == CATEGORY_STEP {
        navigate_categories(system);
        return;
    }
    let (direction, slot) = match pc {
        0x003506C4 => {
            let Some(direction) = NavigationDirection::from_native_code(system.cpu.regs[1]) else { return };
            (direction, None)
        }
        // These key handlers inline the same graph lookup.
        0x002BC5A4 | 0x00321720 | 0x0026E0A0 | 0x00284898 | 0x00219A64 | 0x0023C1AC | 0x002E135C |
        0x002474B0 | 0x0019560C | 0x002535C0 | 0x002B75E4 => (NavigationDirection::Left, Some(0x64)),
        0x002BC618 | 0x0032178C | 0x0026E114 | 0x00284948 | 0x00219AD8 | 0x0023C238 | 0x002E1854 |
        0x0024751C | 0x0019568C | 0x00253610 | 0x002B7638 => (NavigationDirection::Right, Some(0x38)),
        0x002BC688 | 0x003217F8 | 0x0026E18C | 0x002849F8 | 0x00219B50 | 0x0023C2C8 | 0x00293848 |
        0x00247588 | 0x0019570C | 0x00253660 | 0x002B7688 => (NavigationDirection::Up, Some(0x90)),
        0x002BC6CC | 0x00321864 | 0x0026E204 | 0x00284AA8 | 0x00219BC8 | 0x0023C384 | 0x002938CC |
        0x002475F4 | 0x00195784 | 0x002536B0 | 0x002B76E0 => (NavigationDirection::Down, Some(0xBC)),
        _ => return,
    };
    let record = system.cpu.regs[0];
    let hash = read_word(system, record + 0xc);
    let Some(mouse) = system.aim_mouse.as_ref() else { return };
    let target = if mouse.menus_on_top || mouse.bottom_controls_shown(system.frames) {
        let Some((screen, ..)) = mouse.menu_screen else { return };
        let available = |part: &Part| if screen == 5 {
            // Selecting a linked Row can bring it into the window.
            part.visible && mouse.menu_top.on_page(part)
        } else {
            mouse.menu_top.enabled(part)
        };
        let Some(from) = mouse.menu_top.parts.iter().position(|part|
            available(part) && !part.top && part.model.and_then(button_hash) == Some(hash)).or((screen == 5).then_some(usize::MAX)) else { return };
        match mouse.navigation_links.iter().find(|link|
            link.screen == screen && link.from == from && link.direction == direction) {
            Some(link) => {
                let Some(target) = mouse.menu_top.parts.get(link.to).filter(|part| available(part))
                    .and_then(|part| part.model).and_then(button_hash) else { return };
                target
            }
            None => {
                let Some(target) = (screen == 5).then(|| mouse.menu_top.controls_page.step(hash, direction)).flatten() else { return };
                target
            }
        }
    } else {
        // The generated Rows are parked below the native bottom screen, so
        // Up and Down step over a copy to its source or the Row below it.
        let Some(slot) = slot else { return };
        let next = read_word(system, record + slot);
        let Some(row) = GENERATED_ROWS.iter().find(|row| name_hash(row.body) == next) else { return };
        match pc {
            0x00293848 => name_hash(row.source_body),
            0x002938CC => name_hash(row.below_body),
            _ => return,
        }
    };
    // The graph is a bounded circular list; each node owns its current name
    // at +0xc and its next/previous pointers at +4/+8.
    let mut at = record;
    for _ in 0..128 {
        if at == 0 || !system.memory.is_readable(at, 0x38) { return; }
        if read_word(system, at + 0xc) == target {
            if matches!(pc, 0x002BC5A4 | 0x002BC618 | 0x002BC688 | 0x002BC6CC) {
                // A graph-slot substitution is insufficient here: Left/Right
                // also steps the book index. The native outline helper updates
                // the destination name, book index and animation together.
                let resume = if matches!(direction, NavigationDirection::Left | NavigationDirection::Right) {
                    0x002BC66C
                } else { 0x002BC6E8 };
                let resume = region::game(system, resume);
                if target == hash {
                    system.cpu.regs[15] = resume;
                } else {
                    system.cpu.regs[0] = system.cpu.regs[5];
                    system.cpu.regs[1] = at + 0xc;
                    system.cpu.regs[14] = resume;
                    system.cpu.regs[15] = region::game(system, OUTLINE_FILE_PART);
                }
                return;
            }
            if let Some(slot) = slot {
                // The caller loads the name at this directional slot.
                system.cpu.regs[0] = at + 0xc - slot;
            } else {
                system.cpu.regs[0] = at;
                system.cpu.regs[1] = 9; // native self-name lookup
            }
            return;
        }
        at = read_word(system, at + 4);
        if at == record { return; }
    }
}

impl AimMouse {
    /// A stationary pointer is normally re-tested as the artwork moves.
    /// Once the player navigates, leave focus with the game's Outline until
    /// the next pointer event. HID has already applied the stick threshold.
    pub(super) fn options_navigation(&mut self, buttons: crate::services::hid::PadState) {
        use crate::services::hid::PadState as Pad;
        let directions = Pad::UP | Pad::DOWN | Pad::LEFT | Pad::RIGHT
            | Pad::CIRCLE_UP | Pad::CIRCLE_DOWN | Pad::CIRCLE_LEFT | Pad::CIRCLE_RIGHT;
        if !buttons.intersects(directions) || self.menu_button_down || self.menu_click || self.menus_top_dragging() {
            return;
        }
        self.mouse_mode = false;
        self.clear_menus_top_pointer();
        self.menu_top.retrying_hit = false;
        self.pointer = None;
        self.menu_looked = None;
        self.menu_part = None;
    }

    pub fn bottom_controls_shown(&self, frame: u64) -> bool {
        !self.menus_on_top && self.menu_top.bottom_controls.is_some_and(|(drawn, owner)|
            frame.saturating_sub(drawn) <= 3 && self.menu_screen.is_some_and(|(index, object, seen)|
                index == 5 && owner == object && frame.saturating_sub(seen) <= 3))
    }

    fn mapped_menu(&self, frame: u64) -> bool {
        self.menus_on_top_shown(frame) || self.bottom_controls_shown(frame)
    }

    pub(super) fn menu_age(&self) -> u64 { 3 + if self.menus_on_top { self.menu_top.duration } else { 0 } }

    pub fn menus_top_dragging(&self) -> bool { self.menu_top.grab.is_some() || self.menu_top.controls_list.grabbed.is_some() || self.idol_view.dragging() || self.idol_view.panning() }

    pub(super) fn cancel_controls_scroll(&mut self) {
        self.menu_top.controls_list.grabbed = None;
    }

    pub(super) fn scroll_controls(&mut self, frame: u64, delta: f32) -> bool {
        let list = &self.menu_top.controls_list;
        if !self.mapped_menu(frame) || self.menu_top.blocked || self.menu_top.dialog.is_some()
            || list.track.is_none() || self.menu_top.pointer.is_none() || !delta.is_finite() || delta == 0.0 {
            return false;
        }
        self.menu_top.controls_list.scroll(delta);
        true
    }

    /// The rail and thumb in the active screen's pixel coordinates.
    pub fn controls_scrollbar(&self, frame: u64) -> Option<[[f32; 4]; 2]> {
        if !self.mapped_menu(frame) || self.menu_top.dialog.is_some() { return None; }
        self.menu_top.controls_list.scrollbar()
    }

    pub(super) fn invalidate_scripted_placement(&mut self) {
        self.menu_top.drawn = None;
        self.clear_menus_top_pointer();
    }

    pub fn clear_menus_top_pointer(&mut self) {
        self.cancel_controls_scroll();
        self.menu_top.pointer = None;
        self.menu_top.candidates.clear();
        self.menu_top.hit_frame = None;
    }

    pub fn menus_on_top_shown(&self, frame: u64) -> bool {
        let age = 3 + self.menu_top.duration;
        self.menus_on_top && self.menu_top.drawn.is_some_and(|(drawn, index, object, widen)|
            frame >= drawn && frame <= drawn + age && widen == self.widen
                && if index >= ScreenTransform::scripted_len() {
                    self.menu_screen.is_none_or(|(_, _, seen)| seen <= drawn)
                } else {
                    self.menu_screen.is_some_and(|(active, owner, seen)| (active == index && owner == object
                        || self.menu_top.dialog.is_some() && dialog_row(active)) && frame >= seen
                        && (self.menu_top.passthrough || frame <= seen + age))
                })
    }

    pub(super) fn native_menu_on_top(&self, frame: u64) -> bool {
        self.menus_on_top_shown(frame) && (self.menu_top.passthrough || self.menu_top.drawn.is_some_and(|(_, index, _, _)| index >= ScreenTransform::scripted_len()))
    }

    /// Frontend top-screen pixels (400 across), converted to native touch.
    pub fn menus_top_touch(&mut self, frame: u64, x: f32, y: f32, pressed: bool) -> Option<(f32, f32)> {
        let began = !std::mem::replace(&mut self.idol_view.held, pressed) && pressed;
        if !self.mapped_menu(frame) || self.menu_top.blocked {
            self.menu_top.grab = None;
            self.cancel_controls_scroll();
            self.idol_view.cancel();
            return None;
        }
        let point = [x * self.widen, y];
        // An Orbit owns its drag until release, wherever the pointer goes.
        if self.idol_view.dragging() {
            if pressed { self.idol_view.drag(point); return None; }
            self.idol_view.release(self.idol_orbit_gain);
        }
        if let Some([track, thumb]) = self.controls_scrollbar(frame) {
            let grabbed = self.menu_top.controls_list.grabbed.is_some();
            let over = inside(point, track);
            if grabbed || over {
                if pressed && (began || grabbed) {
                    self.menu_top.controls_list.drag(y, began, track, thumb);
                } else if !pressed {
                    self.cancel_controls_scroll();
                }
                self.menu_top.pointer = Some(point);
                self.menu_top.grab = None;
                self.menu_top.candidates.clear();
                self.menu_looked = None;
                self.menu_part = None;
                return None;
            }
        }
        if !pressed { self.menu_top.grab = None; }
        if self.menu_top.pointer != Some(point) {
            self.menu_top.pointer = Some(point);
            let file = self.menu_top.file_select();
            let cropped = self.menu_screen.is_some_and(|(index, ..)| board_cut(index));
            let on_screen = inside(point, self.top_size().bounds());
            let idols = self.menu_screen.is_some_and(|(index, ..)| ScreenTransform::scripted(index).id == super::screen_transform::Screen::Idols);
            let fuse = self.menu_screen.is_some_and(|(index, ..)| ScreenTransform::scripted(index).id == super::screen_transform::Screen::ArmoryFuseWeapons);
            // a Background takes no pointer
            let backgrounds = self.menu_screen.map_or_else(Vec::new, |(screen, ..)| background_parts(screen, &self.menu_top.overrides));
            self.menu_top.candidates = self.menu_top.parts.iter().enumerate().rev().filter_map(|(index, part)| {
                if !self.menu_top.enabled(part) || part.top || part.idol == Some(IdolGroup::Fountain) || backgrounds.contains(&index)
                    || (self.menu_top.dialog.is_some() && !part.dialog)
                    || self.menu_top.dialog_owners.contains(&index)
                    // a Dialog takes the pointer by its own rule, whichever Screen it is over
                    || (!part.dialog && idols && !idols_takes_pointer(part.model, self.menu_top.idols_list))
                    || (!part.dialog && fuse && !fuse_takes_pointer(part.model, self.menu_top.fuse_phase)) { return None; }
                let addressable = part.model.and_then(button_hash).is_some();
                if file && !addressable { return None; }
                // the Dialog takes the pointer over its window, and only there
                let hit = match self.menu_top.dialog.filter(|_| part.dialog) {
                    Some(dialog) => inside(point, dialog.shown),
                    None => part.hit(point),
                };
                if part.dialog && !hit { return None; }
                let isolated = addressable && !cropped && on_screen && (!file || part.file_book().is_some());
                if !hit && (!self.menus_on_top || !isolated || self.menu_top.controls_list.track.is_some()
                    && part.model.is_some_and(|model| self.menu_top.controls_list.rows.contains(&model))) { return None; }
                let native = mapped(point, part.place.to, part.place.from);
                if file && !hit && !inside([native.0, native.1], [0.0, 0.0, 320.0, 240.0]) { return None; }
                Some((index, native))
            }).collect();
            // with the layers arranged in the editor, the front-most Control
            // under the pointer takes it first, as it draws
            if self.menu_top.ordered {
                let order = &self.menu_top.layer_order;
                self.menu_top.candidates.sort_by_key(|&(index, _)| std::cmp::Reverse(order.iter().position(|&part| part == index)));
            }
            self.menu_top.candidate = 0;
        }
        // A press on the Idol View, off every Control, starts an Orbit.
        if began && self.menu_top.grab.is_none() && self.menu_top.candidates.is_empty() && self.idol_view_scale(point).is_some() {
            self.idol_view.press(frame, point);
            self.menu_part = None;
            return None;
        }
        let over = self.menu_top.candidates.get(self.menu_top.candidate).map(|&(index, _)| index);
        let grab = self.menu_top.grab.filter(|_| pressed).map(|grab| {
            // An egg crosses separately placed groups without releasing its native touch.
            if self.menu_top.parts[grab].idol == Some(IdolGroup::Eggs) {
                over.filter(|&index| self.menu_top.parts[index].idol == Some(IdolGroup::Launcher)).unwrap_or(grab)
            } else { grab }
        });
        let Some(index) = grab.or(over) else {
            self.menu_part = None;
            self.menu_looked = None;
            return None;
        };
        let part = &self.menu_top.parts[index];
        let validated = part.model.and_then(button_hash).is_none_or(|expected|
            self.menu_part.is_some_and(|found| found.hash == expected)
                && self.menu_looked.is_some_and(|(point, _)| Some(point) == self.pointer));
        self.menu_top.grab = (pressed && (self.menu_top.grab.is_some() || validated)).then_some(index);
        let native = mapped(point, part.place.to, part.place.from);
        Some(if part.model.and_then(button_hash).is_some() { native } else { touch_point(native) })
    }

    /// On Idols, over the Idol layer's Placement at a top-screen point: the
    /// native pixels a top-screen pixel there spans.
    fn idol_view_scale(&self, point: [f32; 2]) -> Option<[f32; 2]> {
        if !self.menu_screen.is_some_and(|(index, ..)| ScreenTransform::scripted(index).id == super::screen_transform::Screen::Idols) { return None; }
        let part = self.menu_top.parts.iter().find(|part| part.top && part.model == Some(IDOL_VIEW_LAYER)
            && self.menu_top.enabled(part) && inside(point, part.place.to))?;
        Some([part.place.from[2] / part.place.to[2], part.place.from[3] / part.place.to[3]])
    }

    /// what the pointer is doing with the Idol View, for its look: over it
    /// off every Control, Orbiting or Panning it; none elsewhere.
    pub fn idol_view_pointer(&self, frame: u64) -> Option<IdolPointer> {
        if self.idol_view.dragging() { return Some(IdolPointer::Orbit); }
        if self.idol_view.panning() { return Some(IdolPointer::Pan); }
        let point = self.menu_top.pointer.filter(|_| self.menus_on_top_shown(frame) && !self.menu_top.blocked)?;
        (self.menu_top.candidates.is_empty() && self.idol_view_scale(point).is_some()).then_some(IdolPointer::Hover)
    }

    /// A right-button event at a frontend top-screen point (400 across):
    /// a press over the Idol View starts a Pan that holds the pointer until
    /// release. Whether the Pan took it.
    pub fn idol_view_pan(&mut self, frame: u64, x: f32, y: f32, pressed: bool) -> bool {
        let point = [x * self.widen, y];
        if self.idol_view.panning() {
            if pressed { self.idol_view.pan_to(point); } else { self.idol_view.end_pan(); }
            return true;
        }
        if !pressed || !self.menus_on_top_shown(frame) || self.menu_top.blocked || self.idol_view.dragging() { return false; }
        let Some(scale) = self.idol_view_scale(point) else { return false };
        self.idol_view.begin_pan(point, scale);
        true
    }

    /// whether the Idol View takes input: Idols shows it and is not on its
    /// List.
    pub fn idol_view_shown(&self, frame: u64) -> bool {
        self.menus_on_top_shown(frame) && !self.menu_top.blocked
            && self.menu_screen.is_some_and(|(index, ..)| ScreenTransform::scripted(index).id == super::screen_transform::Screen::Idols)
            && self.menu_top.parts.iter().any(|part| part.top && part.model == Some(IDOL_VIEW_LAYER) && self.menu_top.enabled(part))
    }

    /// The Idol View Orbit binding's lean, right and up, past its dead zone.
    pub fn idol_view_stick(&mut self, lean: [f32; 2]) {
        self.idol_view.stick = lean;
    }

    /// Wheel steps over the Idol View, positive down, Zoom it; whether the
    /// Idol View took them.
    pub(super) fn idol_view_wheel(&mut self, frame: u64, steps: f32) -> bool {
        let Some(point) = self.menu_top.pointer.filter(|_| self.menus_on_top_shown(frame) && !self.menu_top.blocked) else { return false };
        if self.idol_view_scale(point).is_none() { return false; }
        self.idol_view.zoom_by(-steps * ZOOM_STEP);
        true
    }

    /// The corresponding top-screen point, useful to drive the same
    /// frontend mapping in the headless harness.
    pub fn menus_top_point(&self, frame: u64, x: f32, y: f32, button: Option<u32>) -> Option<(f32, f32)> {
        if !self.menus_on_top_shown(frame) { return None; }
        let part = self.menu_top.parts.iter().rev().find(|part| self.menu_top.enabled(part) && !part.top
            && (!self.menu_top.file_select() || part.model.and_then(button_hash).is_some())
            && (self.menu_top.dialog.is_none() || part.dialog)
            && (inside([x, y], part.place.from) || button.is_some())
            && button.is_none_or(|button| part.model.and_then(button_hash) == Some(button)))?;
        let [x, y] = part.place.map_point([x, y]);
        Some((x / self.widen, y))
    }

    /// whether the Idols List page, not one idol's description, is shown.
    pub(super) fn idols_list_shown(&self) -> bool { self.menu_top.idols_list }

    pub fn hovered_menu_part(&self) -> Option<u32> { self.menu_part.map(|part| part.hash) }

    /// The body hash of the generated Row under the pointer, if any. A
    /// Row with a button hash is a candidate wherever the pointer is, for
    /// the game's hit test to settle; a copy is settled here, by its part.
    pub(super) fn hovered_generated_row(&self) -> Option<u32> {
        let point = self.menu_top.pointer?;
        let &(index, _) = self.menu_top.candidates.get(self.menu_top.candidate)?;
        let part = self.menu_top.parts.get(index).filter(|part| part.hit(point))?;
        let row = generated_row(part.model?)?;
        Some(name_hash(row.body))
    }

    /// The chapter of the Chapter Select Row under the pointer, if any.
    pub(super) fn hovered_chapter_row(&self) -> Option<u32> {
        let &(index, _) = self.menu_top.candidates.get(self.menu_top.candidate)?;
        self.menu_top.row_chapter(index)
    }

    /// Scrolls Chapter Select's row by wheel steps, positive right. Only
    /// the view moves: the Outline stays on its chapter.
    pub(super) fn scroll_chapters(&mut self, steps: f32) {
        let menu_top = &mut self.menu_top;
        let (count, fit) = menu_top.chapter_span;
        menu_top.chapter_target = (menu_top.chapter_target + steps).clamp(0.0, count.saturating_sub(fit) as f32);
    }

    /// the edited Screen's layers: label and target box, in pixels as shown.
    /// the Cauldron's parts, the Loading's, Pause's or the active Scripted
    /// Menu's.
    pub fn editor_layers(&self) -> Vec<(String, [f32; 4])> {
        if let Some(which) = self.editing_ruled() { return self.ruled_editor_layers(which); }
        if !self.editing_scripted() { return Vec::new(); }
        self.menu_top.parts.iter().enumerate().map(|(index, part)| {
            let name = if self.menu_top.file_select() {
                match index {
                    0 => "Book I", 1 => "Book II", 2 => "Book III", 3 => "Back",
                    4 => "How to Play", 5 => "HOME hint", 6 => "Player information Board", 7 => "Bottom-screen background",
                    8 => "Paper background", 9 => "Coloured ribbons", 10 => "Top-left decoration",
                    11 => "Bottom-left decoration", 12 => "Bottom-right decoration", 13 => "Right-edge decoration",
                    14 => "Feather decoration", _ => "Coloured crest",
                }.to_owned()
            } else if part.dialog {
                "Dialog".to_owned()
            } else if part.backdrop {
                if self.edited_screen().is_some_and(details_of) { "Details card" } else { "Top screen" }.to_owned()
            } else if let Some(chapter) = self.menu_top.row_chapter(index) {
                format!("Chapter {chapter}")
            } else if part.chapter {
                CHAPTER_LAYERS.get(index).map_or("controls", |&(name, ..)| name).to_owned()
            } else if self.edited_screen() == Some(CHOICE_BOX) {
                match index { 0 => "Dialog", 1 => "No", 2 => "Yes", _ => part.model.unwrap_or("hint") }.to_owned()
            } else if let Some(group) = part.idol {
                group.name().to_owned()
            } else { part.model.map_or_else(|| if part.top { "hint" } else { "controls" }.to_owned(), str::to_owned) };
            let inactive = if self.menu_top.available(part) { "" } else { " (inactive)" };
            (format!("{name} #{index}{inactive}"), part.place.to)
        }).collect()
    }

    /// the Scripted Menu the editor's layers belong to, by registry index;
    /// none for the Cauldron, Pause and the Retreat Dialog.
    pub fn editor_scripted_index(&self) -> Option<usize> {
        if !self.editing_scripted() { return None; }
        self.edited_screen()
    }

    /// the Screen whose layers are shown: the one taking input, or the
    /// one drawn under a Dialog while it is up.
    fn edited_screen(&self) -> Option<usize> {
        let drawn = self.menu_top.drawn.map(|(_, screen, ..)| screen);
        if self.menu_top.dialog.is_some() { return drawn; }
        self.menu_screen.map(|(screen, ..)| screen).or(drawn)
    }

    /// the dev editor's saved moves, by screen and part index.
    pub fn editor_overrides(&self) -> Vec<(usize, usize, LayerRule)> {
        self.menu_top.overrides.clone()
    }

    pub fn set_editor_overrides(&mut self, overrides: Vec<(usize, usize, LayerRule)>) {
        self.menu_top.overrides = overrides;
    }

    /// the edited Scripted Menu's layers' Roles and Anchors, by the same
    /// indices as `editor_layers`: an edited layer's rule's, otherwise its
    /// inferred Role and the Anchor where the port puts it now (what a
    /// first drag keeps). Empty for the Cauldron, the Loading and Pause.
    pub fn editor_layer_rules(&self) -> Vec<(Role, Anchor)> {
        if let Some(which) = self.editing_ruled() { return self.ruled_rules(which).iter().map(|rule| (rule.role, rule.anchor)).collect(); }
        if !self.editing_scripted() { return Vec::new(); }
        let Some(screen) = self.edited_screen() else { return Vec::new() };
        let width = 400.0 * self.widen;
        let defaults = layout(screen, width).1;
        self.menu_top.parts.iter().enumerate().map(|(index, part)| {
            match self.menu_top.overrides.iter().find(|&&(kept, at, _)| (kept, at) == (screen, index)) {
                Some(&(_, _, rule)) => (rule.role, rule.anchor),
                None => {
                    let role = layer_role(screen, index);
                    (role, LayerRule::seated(role, defaults.get(index).map_or(part.place.to, |part| part.place.to), width).anchor)
                }
            }
        }).collect()
    }

    /// the edited Scripted Menu's layers' rules by the same indices as
    /// `editor_layers`: each edited layer's own (`Some`), what the
    /// inspector shows and undo restores. Empty for the Cauldron, the
    /// Loading and Pause; none for a Dialog.
    pub fn editor_edited_rules(&self) -> Vec<Option<LayerRule>> {
        if let Some(which) = self.editing_ruled() { return self.ruled_rules(which).into_iter().map(Some).collect(); }
        if !self.editing_scripted() { return Vec::new(); }
        let Some(screen) = self.edited_screen() else { return Vec::new() };
        (0..self.menu_top.parts.len()).map(|index| {
            let (screen, index) = self.menu_top.saved_as(screen, index)?;
            self.menu_top.overrides.iter().find(|&&(kept, at, _)| (kept, at) == (screen, index)).map(|&(.., rule)| rule)
        }).collect()
    }

    /// each layer's rule as the inspector shows it: its own, or for one not
    /// edited yet its inferred Role with the Anchor where the port puts it
    /// now (`LayerRule::seated`), which resolves to where it is.
    pub fn editor_effective_rules(&self) -> Vec<Option<LayerRule>> {
        if let Some(which) = self.editing_ruled() { return self.ruled_rules(which).into_iter().map(Some).collect(); }
        let edited = self.editor_edited_rules();
        let Some(screen) = self.edited_screen() else { return Vec::new() };
        let width = 400.0 * self.widen;
        edited.into_iter().enumerate().map(|(index, rule)| {
            let (screen, at) = self.menu_top.saved_as(screen, index)?;
            Some(rule.unwrap_or_else(|| {
                let shown = self.menu_top.parts.get(index).map_or([0.0, 0.0, 1.0, 1.0], |part| part.place.to);
                LayerRule::seated(layer_role(screen, at), shown, width)
            }))
        }).collect()
    }

    /// sets a Scripted Menu layer's rule, or with none returns it to the
    /// port's layout: what the inspector and undo write.
    pub fn set_editor_layer_rule(&mut self, index: usize, rule: Option<LayerRule>) {
        if let Some(which) = self.editing_ruled() {
            // a Rust-placed Screen's Layers always have a rule
            if let Some(rule) = rule { self.set_ruled_rule(which, index, rule); }
            return;
        }
        if !self.editing_scripted() { return; }
        let Some(screen) = self.edited_screen() else { return };
        let Some((screen, at)) = self.menu_top.saved_as(screen, index) else { return };
        let width = 400.0 * self.widen;
        self.menu_top.overrides.retain(|&(kept, part, _)| (kept, part) != (screen, at));
        // a layer back to the port's layout leaves its Board
        if rule.is_none() { self.menu_top.parents.retain(|&(kept, child, _)| (kept, child) != (screen, at)); }
        let to = match rule {
            Some(rule) => {
                self.menu_top.overrides.push((screen, at, rule));
                match self.board_box(screen, at) { Some((within, design)) => rule.resolve_in(within, design), None => rule.resolve_in(self.top_size().bounds(), [400.0, 240.0]) }
            }
            None => layout(screen, width).1.get(at).map_or([0.0; 4], |part| part.place.to),
        };
        if let Some(part) = self.menu_top.parts.get_mut(index) { part.place.to = to; }
        self.clear_menus_top_pointer();
    }

    /// the Board a Control of `screen` sits in, as its box now and its size
    /// at the design.
    fn board_box(&self, screen: usize, child: usize) -> Option<([f32; 4], [f32; 2])> {
        let (_, board) = boards_of(screen, &self.menu_top.parents).into_iter().find(|&(kept, _)| kept == child)?;
        Some((self.menu_top.parts.get(board)?.place.to, board_design(screen, board, &self.menu_top.overrides)))
    }

    /// each layer's Board by the same indices as `editor_layers`.
    pub fn editor_layer_parents(&self) -> Vec<Option<usize>> {
        if !self.editing_scripted() { return Vec::new(); }
        let Some(screen) = self.edited_screen() else { return Vec::new() };
        let boards = boards_of(screen, &self.menu_top.parents);
        (0..self.menu_top.parts.len()).map(|index| boards.iter().find(|&&(child, _)| child == index).map(|&(_, board)| board)).collect()
    }

    /// every Control's Board, by Screen and part index, to save.
    pub fn editor_parents(&self) -> Vec<(usize, usize, usize)> {
        self.menu_top.parents.clone()
    }

    pub fn set_editor_parents(&mut self, parents: Vec<(usize, usize, usize)>) {
        self.menu_top.parents = parents;
    }

    /// puts a Scripted Menu layer in a Board, or with none takes it out,
    /// where it is now: its rule is written again inside the Board's box
    /// (or the window's), its Anchor kept. A Board cannot go in a Board.
    pub fn set_editor_layer_parent(&mut self, index: usize, board: Option<usize>) {
        if !self.editing_scripted() { return; }
        let Some(screen) = self.edited_screen() else { return };
        let Some((screen, at)) = self.menu_top.saved_as(screen, index) else { return };
        if board == Some(at) || board.is_some_and(|board| self.menu_top.parents.iter().any(|&(kept, child, _)| (kept, child) == (screen, board))) { return; }
        let width = 400.0 * self.widen;
        let shown = self.menu_top.parts.get(index).map_or([0.0, 0.0, 1.0, 1.0], |part| part.place.to);
        let rule = self.editor_effective_rules().get(index).copied().flatten()
            .unwrap_or_else(|| LayerRule::seated(layer_role(screen, at), shown, width));
        self.menu_top.parents.retain(|&(kept, child, _)| (kept, child) != (screen, at));
        // the Controls it carried leave it, as it cannot be a Board in a Board
        if board.is_some() {
            let carried: Vec<usize> = self.menu_top.parents.iter().filter(|&&(kept, _, parent)| (kept, parent) == (screen, at)).map(|&(_, child, _)| child).collect();
            for child in carried { self.set_editor_layer_parent(child, None); }
        }
        if let Some(board) = board { self.menu_top.parents.push((screen, at, board)); }
        let rule = match self.board_box(screen, at) {
            Some((within, design)) => rule.moved_to_in(shown, within, design),
            None => rule.moved_to(shown, width),
        };
        self.menu_top.overrides.retain(|&(kept, part, _)| (kept, part) != (screen, at));
        self.menu_top.overrides.push((screen, at, rule));
    }

    /// Check all widths for the edited Scripted Menu, with its edits now;
    /// none for the Cauldron, the Loading and Pause.
    pub fn editor_check_widths(&self) -> Option<Vec<super::layout_check::Problem>> {
        if let Some(which) = self.editing_ruled() { return Some(self.check_ruled(which)); }
        if !self.editing_scripted() { return None; }
        let screen = self.edited_screen()?;
        Some(check_scripted_screen(screen, &self.menu_top.overrides, &self.menu_top.hidden, &self.menu_top.parents))
    }

    /// where the edited Scripted Menu's layer `index` is at each of
    /// `widths`, for the onion skin; empty for one the port does not lay
    /// out (a Dialog, a Row).
    pub fn editor_layer_at_widths(&self, index: usize, widths: &[f32]) -> Vec<(f32, [f32; 4])> {
        if let Some(which) = self.editing_ruled() {
            return self.ruled_at_widths(which, index, widths);
        }
        if !self.editing_scripted() { return Vec::new(); }
        let Some(screen) = self.edited_screen() else { return Vec::new() };
        widths.iter().filter_map(|&width| {
            let layers = scripted_layers_at(screen, width, &self.menu_top.overrides, &self.menu_top.hidden, &self.menu_top.parents);
            Some((width, layers.get(index)?.to))
        }).collect()
    }

    /// the edited Scripted Menu's layers' keys, by the same indices as
    /// `editor_layers`; the Dialog has none.
    pub fn editor_layer_keys(&self) -> Vec<Option<String>> {
        if let Some(which) = self.editing_ruled() { return Self::ruled_layers(which).iter().map(|&(key, _)| Some(key.to_owned())).collect(); }
        if !self.editing_scripted() { return Vec::new(); }
        let Some(screen) = self.edited_screen() else { return Vec::new() };
        (0..self.menu_top.parts.len()).map(|index| self.menu_top.saved_as(screen, index).and_then(|(screen, index)| scripted_layer_key(screen, index))).collect()
    }

    /// Visibility follows the same stable indices as `editor_layers`.
    pub fn editor_layer_visibility(&self) -> Vec<bool> {
        if let Some(which) = self.editing_ruled() { return self.ruled_rules(which).iter().map(|rule| rule.visible).collect(); }
        if !self.editing_scripted() { return Vec::new(); }
        self.menu_top.parts.iter().map(|part| part.visible).collect()
    }

    pub fn editor_hidden_layers(&self) -> Vec<(usize, usize)> {
        self.menu_top.hidden.clone()
    }

    pub fn set_editor_hidden_layers(&mut self, hidden: Vec<(usize, usize)>) {
        self.menu_top.hidden = hidden;
        if let Some(screen) = self.edited_screen() {
            let saved: Vec<_> = (0..self.menu_top.parts.len()).map(|index| self.menu_top.saved_as(screen, index)).collect();
            for (part, saved) in self.menu_top.parts.iter_mut().zip(saved) {
                part.visible = saved.is_none_or(|entry| !self.menu_top.hidden.contains(&entry));
            }
        }
        self.cancel_menu_touch();
        self.clear_menus_top_pointer();
    }

    /// The edited Screen's layers front to back, by the same indices as
    /// `editor_layers`; empty where it has no order (the Cauldron, the
    /// Loading, Pause).
    pub fn editor_layer_order(&self) -> Vec<usize> {
        if !self.editing_scripted() { return Vec::new(); }
        if self.menu_top.layer_order.len() != self.menu_top.parts.len() { return Vec::new(); }
        self.menu_top.layer_order.iter().rev().copied().collect()
    }

    pub fn editor_orders(&self) -> Vec<(usize, Vec<usize>)> {
        self.menu_top.orders.clone()
    }

    pub fn set_editor_orders(&mut self, orders: Vec<(usize, Vec<usize>)>) {
        self.menu_top.orders = orders;
    }

    /// arrange the edited Screen's layers, front to back by `editor_layers`
    /// index; an empty order goes back to the game's own.
    pub fn set_editor_layer_order(&mut self, front_to_back: Vec<usize>) {
        if !self.editing_scripted() { return; }
        let Some(screen) = self.edited_screen() else { return };
        self.menu_top.orders.retain(|&(kept, _)| kept != screen);
        if !front_to_back.is_empty() {
            let saved: Vec<usize> = front_to_back.iter().rev().filter_map(|&index| self.menu_top.saved_as(screen, index))
                .filter(|&(kept, _)| kept == screen).map(|(_, part)| part).collect();
            self.menu_top.orders.push((screen, saved));
            let parts = self.menu_top.parts.len();
            let back_to_front: Vec<usize> = front_to_back.iter().rev().copied().filter(|&index| index < parts).collect();
            self.menu_top.layer_order = merge_order(&self.menu_top.layer_order, Some(&back_to_front));
        }
        self.cancel_menu_touch();
        self.clear_menus_top_pointer();
    }

    pub fn set_editor_layer_visible(&mut self, index: usize, visible: bool) {
        if let Some(which) = self.editing_ruled() { return self.set_ruled_editor_visible(which, index, visible); }
        if !self.editing_scripted() { return; }
        let Some(screen) = self.edited_screen() else { return };
        let Some(part) = self.menu_top.parts.get_mut(index) else { return };
        part.visible = visible;
        let Some(entry) = self.menu_top.saved_as(screen, index) else { return };
        self.menu_top.hidden.retain(|&kept| kept != entry);
        if !visible { self.menu_top.hidden.push(entry); }
        self.cancel_menu_touch();
        self.clear_menus_top_pointer();
    }

    /// move one layer of the edited Screen, keeping the edit for the next
    /// frame.
    pub fn set_editor_layer(&mut self, index: usize, to: [f32; 4]) {
        if let Some(which) = self.editing_ruled() { return self.set_ruled_editor_layer(which, index, to); }
        if !self.editing_scripted() { return; }
        let screen = self.edited_screen();
        // A texture layer rides on the layer drawing its texture: moving
        // that owner moves and scales it the same way.
        if let (Some(screen), Some(owner)) = (screen, self.menu_top.parts.get(index).cloned()) {
            let owned_by = |model: &str| top_layers(screen).iter().find(|&&(_, owns, _)| owns == model).map(|&(layer, ..)| layer);
            let riders: Vec<(usize, [f32; 4])> = texture_layers(screen).iter()
                .filter(|&&(_, model, _)| match owned_by(model) { Some(layer) => owner.model == Some(layer), None => owner.backdrop })
                .filter_map(|&(label, ..)| self.menu_top.parts.iter().position(|part| part.model == Some(label)))
                .map(|rider| {
                    let moved = Placement { from: owner.place.to, to };
                    (rider, moved.to_box(self.menu_top.parts[rider].place.to))
                }).collect();
            if let Some(part) = self.menu_top.parts.get_mut(index) { part.place.to = to; }
            for (rider, box_) in riders { self.set_editor_layer(rider, box_); }
        }
        // A texture layer stays where its texture can draw.
        let to = match screen.and_then(|screen| Some((screen, texture_layer(screen, self.menu_top.parts.get(index)?.model)?))) {
            Some((screen, (_, owner, native))) => texture_owner(screen, &self.menu_top.parts, owner)
                .map_or(to, |place| clamp_texture_box(to, native, place)),
            None => to,
        };
        if let Some(part) = self.menu_top.parts.get_mut(index) {
            part.place.to = to;
        }
        self.clear_menus_top_pointer();
        let Some(screen) = screen else { return };
        // A widened Counters box (idol name bar) is saved at its normal width.
        let mut to = to;
        if let Some(part) = self.menu_top.parts.get(index).filter(|part| part.idol == Some(IdolGroup::Counters)) {
            to[2] *= IDOL_COUNTERS_WIDTH / part.place.from[2];
        }
        let width = 400.0 * self.widen;
        // a scrolled More Controls row saves as the slot it shows in
        let list = &self.menu_top.controls_list;
        let index = (!list.rows.is_empty()).then_some(()).and_then(|_| {
            let model = self.menu_top.parts.get(index)?.model?;
            let row = list.rows.iter().position(|&row| row == model)?;
            let slot = MORE_CONTROLS_ROWS.get(row.checked_sub(list.shown)?)?;
            self.menu_top.parts.iter().position(|part| part.model == Some(slot))
        }).unwrap_or(index);
        let Some((screen, index)) = self.menu_top.saved_as(screen, index) else { return };
        // offset and size move under the layer's Anchor: its rule's, or
        // for a layer not edited yet, where the port puts it now
        let board = self.board_box(screen, index);
        let bounds = self.top_size().bounds();
        match self.menu_top.overrides.iter_mut().find(|(kept, part, _)| *kept == screen && *part == index) {
            Some(entry) => entry.2 = match board {
                Some((within, design)) => entry.2.moved_to_in(to, within, design),
                None => entry.2.moved_to_in(to, bounds, [400.0, 240.0]),
            },
            None => {
                let role = layer_role(screen, index);
                let was = layout(screen, width).1.get(index).map_or(to, |part| part.place.to);
                self.menu_top.overrides.push((screen, index, LayerRule::seated(role, was, width).moved_to_in(to, bounds, [400.0, 240.0])));
            }
        }
    }

    pub fn widen(&self) -> f32 {
        self.widen
    }

    /// Host-only pointers and recorded drawings must never survive loading
    /// another console state. Enhancement settings stay with the host.
    pub(crate) fn reset_menu_after_load(&mut self) {
        self.cancel_menu_touch();
        self.menu_top = MenuTop {
            blocked: self.menu_top.blocked,
            overrides: std::mem::take(&mut self.menu_top.overrides),
            hidden: std::mem::take(&mut self.menu_top.hidden),
            parents: std::mem::take(&mut self.menu_top.parents),
            ..MenuTop::default()
        };
        self.pointer = None;
        self.menu_screen = None;
        self.menus_open.clear();
        self.menu_looked = None;
        self.menu_part = None;
        self.menu_calls.clear();
        self.menu_touch = None;
        self.menu_touched = None;
        self.bottom_scene = None;
        self.saved = None;
        self.top_viewport = None;
        self.top_projection = None;
        self.placed.clear();
        self.top_moved.clear();
        self.pause_drawn = Default::default();
        self.pause_settings.reset();
        self.transform.reset();
        self.battle_drawn = None;
    }
}

/// Transparent portions of overlapping button boxes must not steal the
/// pointer. Try the next box when the game's own hit test disagrees.
pub(super) fn refresh_hover(mouse: &mut AimMouse, frame: u64) {
    // Chapter selection scrolls its list as it outlines a thumbnail. Keep
    // that native selection until the pointer moves; re-querying every
    // refresh clears the completed hit before a click can consume it.
    if mouse.menu_top.drawn.is_some_and(|(_, index, _, _)| index == 1) { return; }
    // A hit query can span a refresh. Finish its candidate chain before
    // starting another query for the same stationary host pointer.
    if std::mem::take(&mut mouse.menu_top.retrying_hit) { return; }
    // An Orbit holds the button down; this re-query would read as a release.
    if mouse.menu_top.hit_frame == Some(frame) || !mouse.mouse_mode || mouse.menu_top.grab.is_some()
        || mouse.menu_top.controls_list.grabbed.is_some() || mouse.idol_view.dragging() || mouse.idol_view.panning() || mouse.menu_click || !mouse.mapped_menu(frame) { return; }
    mouse.menu_top.hit_frame = Some(frame);
    if let Some(point) = mouse.menu_top.pointer {
        mouse.menu_top.pointer = None;
        let pointer = mouse.menus_top_touch(frame, point[0] / mouse.widen, point[1], false);
        mouse.pointer = pointer;
        mouse.menu_looked = None;
    }
}

pub(super) fn accept_hit(system: &mut System, found: Option<u32>) -> bool {
    let Some(mouse) = system.aim_mouse.as_mut() else { return true };
    let Some(&(index, point)) = mouse.menu_top.candidates.get(mouse.menu_top.candidate) else { return true };
    let point = if mouse.menu_top.parts[index].model.and_then(button_hash).is_some() { point } else { touch_point(point) };
    if mouse.pointer != Some(point) || mouse.menu_top.grab.is_some() { return true; }
    let Some(expected) = mouse.menu_top.parts[index].model.and_then(button_hash) else { return true };
    log::debug!("menu hit {:?} at {point:?}: expected {expected:08X}, found {found:08X?}", mouse.menu_top.parts[index].model);
    if found == Some(expected) { return true; }
    // Back has two hashes: the Offering's CmnBack0000 reports the Options
    // pages' 928BEAA4 rather than 9A07E025
    if expected == BACK && found == Some(OPTIONS_BACK) { return true; }
    // the box's window part is named per use (B1EBC922 over Other, AAB3C02B
    // over Convert to Hearts); it is all the box hit-tests, and its No and
    // Yes are told apart by element (`outline_dialog`)
    if found.is_some() && mouse.menu_top.parts[index].dialog { return true; }
    mouse.menu_top.candidate += 1;
    mouse.menu_top.retrying_hit = true;
    mouse.pointer = mouse.menu_top.candidates.get(mouse.menu_top.candidate).map(|&(index, point)|
        if mouse.menu_top.parts[index].model.and_then(button_hash).is_some() { point } else { touch_point(point) });
    mouse.menu_looked = None;
    mouse.menu_part = None;
    if mouse.pointer.is_none() { mouse.menu_click = false; }
    false
}

fn prepare_controls(system: &mut System, object: u32, parts: &mut [Part], controls_more: bool, models: Option<&[(String, u32)]>) {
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

fn bottom_slots(parts: &mut [Part], count: usize) {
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
pub(super) fn begin_bottom_controls(system: &mut System, bottom: u32) {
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

pub(super) fn draw_bottom_controls(system: &mut System) -> bool {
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

fn scene(system: &mut System, top: u32) -> Option<(usize, u32, u32, bool)> {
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

pub(super) fn begin(system: &mut System) -> bool {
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
    let lens = if index == 1 { ListLens::of(system, bottom) } else { None };
    let chapters = lens.map_or_else(Vec::new, |lens| chapter_list(system, bottom, lens));
    let outlined = (index == 1 && object != 0).then(|| read_word(system, object + CHAPTER) + 1);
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
    seat_parts(index, mouse.top_size(), &mut parts, &mouse.menu_top.overrides, &mouse.menu_top.parents);
    for &(screen, part) in &mouse.menu_top.hidden {
        if screen == index {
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
    if index == 1 {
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
    let saved_order = mouse.menu_top.orders.iter().find(|&&(screen, _)| screen == index)
        .map(|(_, order)| order.clone());
    const FILE_SELECT_ORDER: [usize; 16] = [7, 8, 9, 10, 11, 12, 13, 14, 15, 6, 0, 1, 2, 3, 4, 5];
    let file_select = mouse.menu_top.file_select();
    let full: Vec<usize> = if file_select {
        // Background and information first; interactive Controls above them.
        FILE_SELECT_ORDER.into_iter().chain((0..parts.len()).filter(|index| !FILE_SELECT_ORDER.contains(index))).collect()
    } else {
        full_order(system, bottom, &parts, armory_board(index), bottom_layers(index))
    };
    // The editor's saved order comes over the game's; a part it does not
    // name (new since it was saved) keeps its place after its neighbour.
    let mut layer_order = merge_order(&full, saved_order.as_deref());
    // a layer given the Background Role draws at the back of its Screen
    let backgrounds: Vec<usize> = background_parts(index, &mouse_overrides(system));
    if !backgrounds.is_empty() {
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
    let (order, tile_places) = tile_order(index, width, order, &menu_top.overrides);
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
    let trace_models = std::env::var_os("KIUTRACE_MENU_MODELS").is_some();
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
    if index == 1 { chapter_models(system, top, true, false, None, &mut moved); }
    place_textures(system, index, top);
    let mouse = system.aim_mouse.as_mut().unwrap();
    mouse.menu_top.native = moved;
    // A hidden backdrop keeps the game's pass but clips all of it away.
    let clip = if !top_layers(index).is_empty() || backdrop.is_some_and(|(_, visible)| !visible) { Placement { from: native.from, to: [0.0; 4] } } else { native };
    mouse.menu_top.clip = Some((clip, true));
    set_clip(system, Drawing::MenuClip(START), Vec::new());
    true
}

fn place_scene(system: &mut System, top: u32, drawing: u32, place: Placement, top_camera: bool, isolated: bool, moved: &mut Vec<(u32, Vec<u8>)>) {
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

fn filter_models(system: &mut System, drawing: u32, top: bool, foreground: bool, moved: &mut Vec<(u32, Vec<u8>)>, keep: impl Fn(&str) -> bool) -> usize {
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

fn same_placement(a: Placement, b: Placement) -> bool {
    a.from.iter().zip(b.from).all(|(x, y)| (x - y).abs() < 0.01)
        && a.to.iter().zip(b.to).all(|(x, y)| (x - y).abs() < 0.01)
}

fn file_top_node(model: Option<&str>, node: &str) -> bool {
    match model {
        None => !node.starts_with("NN_U") && node != "fade" && !node.starts_with("RotObj"),
        Some("NN_U0000") => matches!(node, "NN_U0000" | "NN_U0001" | "NN_U0002" | "fade"),
        Some("NN_U0004") => matches!(node, "NN_U0004" | "NN_U0010"),
        Some(model) => node == model,
    }
}

// File Select's books are 3D meshes: keep their native depth and material
// ordering. The 2D foreground override flattens their covers behind other faces.
// Book meshes use the full shown viewport and a placed projection. Font
// ownership is checked in native coordinates, not projected coordinates.
fn file_models(system: &mut System, drawing: u32, part: Option<&Part>, top_batch: &[&str], moved: &mut Vec<(u32, Vec<u8>)>) -> bool {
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
struct RowDraw {
    chapter: u32,
    center: [f32; 2],
    outlined: bool,
    /// the List's camera as read before this drawing cropped it.
    lens: Option<ListLens>,
}

/// A model's world position (its 3x4 matrix's translation).
const MODEL_WORLD: [u32; 3] = [0x98, 0xA8, 0xB8];

// Chapter scenery and information share a model. Select mesh nodes so
// the scenery can fill the screen while the complete information shrinks.
// On the bottom, a Row draws only its own chapter's thumbnail, laurel and,
// when outlined, the cursor: replaying the whole List in every Row runs
// out of the game's drawing buffer by the fourth. The controls draw the rest.
fn chapter_models(system: &mut System, drawing: u32, top: bool, details: bool, row: Option<RowDraw>, moved: &mut Vec<(u32, Vec<u8>)>) {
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
fn log_model_nodes(system: &mut System, layer: u32, model: u32, name: &str) {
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

fn foreground_materials(system: &mut System, model: u32, moved: &mut Vec<(u32, Vec<u8>)>) {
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

fn set_clip(system: &mut System, drawing: Drawing, moved: Vec<(u32, Vec<u8>)>) {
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

pub(super) fn scissor(system: &mut System) {
    let Some(mouse) = system.aim_mouse.as_ref() else { return };
    let Some((place, top)) = mouse.menu_top.clip else { return };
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
    // An isolated hub model can animate outside its nominal hit box.
    // Only grouped lists/boards need their native scrolling clips.
    let isolated = if text_clip { !mouse.menu_top.drawing_text && mouse.menu_top.text_parent.as_ref().is_some_and(|saved| !matches!(saved.drawing, Drawing::MenuClip(_))) } else if mouse.menu_top.drawing_text { false } else if row { true } else { match drawing(system) {
        Some(Drawing::MenuTop(step)) => (!mouse.menu_top.file_select()
            || mouse.menu_top.part(step / 8).is_some_and(|part| part.file_book().is_some()))
            && mouse.menu_top.part(step / 8).is_some_and(|part| part.idol.is_some_and(IdolGroup::uncut)
                || part.model.is_some() && !mouse.menu_top.active.is_some_and(|(index, ..)| part_cut(index, part.model))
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
        let raw: Vec<f32> = old.as_chunks::<4>().0.iter().map(|word| i32::from_le_bytes(*word) as f32).collect();
        let width = if top { 400.0 } else { 320.0 };
        let from = [width - raw[1] - raw[3], 240.0 - raw[0] - raw[2]];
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

pub(super) fn scissor_done(system: &mut System) {
    if let Some((at, old)) = system.aim_mouse.as_mut().and_then(|mouse| mouse.menu_top.scissor_back.take()) {
        system.memory.write_bytes(at, &old);
    }
}

pub(super) fn text(system: &mut System, place: u32) -> bool {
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
            || mouse.menu_top.active.is_some_and(|(index, _, _, _)| index == 1))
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
            // File Select's backdrop groups are meshes too: the Board owns its words.
            if place == TOP_TEXT && (mouse.menu_top.file_select() || mouse.menu_top.active.is_some_and(|(index, ..)|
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
pub(super) fn font_draw(system: &mut System) {
    let back = system.cpu.regs[14];
    if !FONT_DONE.contains(&region::usa(system, back)) { return; }
    let site = back - 4;
    system.cpu.regs[15] = site;
    font(system);
    system.cpu.regs[15] = if system.cpu.regs[15] == site { region::game(system, FONT_DRAW) } else { back };
}

pub(super) fn font(system: &mut System) {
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
            mouse.menu_top.part(step / 8).filter(|part| armory_board(index) && !part.top
                && board_text_now(index, part.model, mouse.menu_top.idols_list, mouse.menu_top.fuse_phase)).cloned()
        });
        if let Some(part) = text_part {
            let at = system.cpu.regs[0] + 0x24;
            let point = [f32::from_bits(read_word(system, at + 8)), f32::from_bits(read_word(system, at + 12))];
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
            if !inside(point, part.place.from) || smaller {
                system.cpu.regs[15] += 4;
                return;
            }
        }
    }
    if let Some(Drawing::MenuTop(step)) = drawing(system) {
        if system.aim_mouse.as_ref().is_some_and(|mouse| mouse.menu_top.file_select()
            && mouse.menu_top.part(step / 8).is_some_and(|part| part.top && part.model.is_some())) {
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
    if !heart { return; }
    // The native number effect draws an offset copy before its main text.
    // At the compact scale it looks like a second count; keep only the main pass.
    if region::usa(system, system.cpu.regs[15]) == 0x00A36F74 {
        system.cpu.regs[15] = region::game(system, 0x00A36F78);
        return;
    }
    let at = system.cpu.regs[0] + 0x24;
    let mut old = [0; 16];
    system.memory.read_bytes(at, &mut old);
    let values: Vec<f32> = old.as_chunks::<4>().0.iter().map(|word| f32::from_le_bytes(*word)).collect();
    if values.iter().any(|value| !value.is_finite()) { return; }
    let values = [values[0] * 0.5, values[1] * 0.5, values[2], values[3]];
    let bytes: Vec<u8> = values.into_iter().flat_map(f32::to_le_bytes).collect();
    system.memory.write_bytes(at, &bytes);
    system.aim_mouse.as_mut().unwrap().menu_top.font_back = Some((at, old));
}

/// the game's menu slot: a holder whose +0xC is the menu, whose +0x72C is
/// its MENUID (analysis/FINDINGS.md, "The game's menu identity").
const MENU_SLOT: u32 = 0x00E6F98C;
const MENU_HOLDER: u32 = 0x00CFC5C0;
const MENU_BODY: u32 = 0x00CFC314;
const MENUID_HOME: u8 = 3;

/// each scripted Screen and the MENUIDs it is shown under, measured on the
/// trace states. Dialogs show under their parent's MENUID, and both Idol
/// Tosses under 44, so those take the Screen the input last confirmed.
const SCREEN_MENUS: [(usize, &[u8]); 34] = [
    (0, &[2]), (1, &[1]), (2, &[4]), (3, &[17]), (4, &[22]), (5, &[19]), (6, &[25]),
    (7, &[23]), (8, &[21]), (9, &[39]), (10, &[45]), (11, &[]), (12, &[3]), (13, &[11]),
    (14, &[14]), (15, &[12]), (16, &[37]), (17, &[26]), (18, &[18]), (19, &[43]),
    (20, &[42]), (21, &[10]), (22, &[44]), (23, &[13]), (24, &[16]), (25, &[44]), (26, &[46]), (27, &[47]), (28, &[34]), (29, &[38]), (30, &[48]), (31, &[36]), (32, &[51]),
    // Birthday Entry shows under Profile Yes/No's MENUID (45), which keeps it
    (33, &[]),
];

/// the MENUIDs a scripted Screen is shown under, empty for any.
fn menus_of(index: usize) -> &'static [u8] {
    SCREEN_MENUS.iter().find(|&&(at, _)| at == index).map_or(&[], |&(_, ids)| ids)
}

/// the one scripted Screen a MENUID shows, none when it shows several or
/// none (the Cauldron, Vault pages without a layout).
fn screen_of(id: u8) -> Option<usize> {
    let mut screens = SCREEN_MENUS.iter().filter(|&&(_, ids)| ids.contains(&id)).map(|&(index, _)| index);
    let first = screens.next()?;
    screens.next().is_none().then_some(first)
}

/// The game's current Scripted Menu when its MENUID identifies a single Screen.
pub fn current_scripted_screen(system: &mut System) -> Option<Screen> {
    let index = screen_of(current_menu(system)?)?;
    Some(ScreenTransform::scripted(index).id)
}

fn native_scripted_layout(system: &System, index: usize) -> bool {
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

pub(super) fn font_done(system: &mut System) {
    if let Some((at, old)) = system.aim_mouse.as_mut().and_then(|mouse| mouse.menu_top.font_back.take()) {
        system.memory.write_bytes(at, &old);
    }
}

pub(super) fn bottom_translucent(system: &mut System) {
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

pub(super) fn bottom_text(system: &mut System) {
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
        if row || menu_top.part(step / 8).is_some_and(|part| !part.top && (part.model.is_some() || part.idol.is_some_and(|group| group != IdolGroup::Counters)) && !part.dialog) {
            // Hub labels and chapter labels are textures in their meshes.
            // Unrelated text in the other groups must not be replayed with
            // them, and an uncut Row would show the hint enlarged.
            system.cpu.regs[15] = region::game(system, BOTTOM_TEXT + 4);
        }
    }
}

fn target(system: &mut System, eye: u32, step: usize, mut moved: Vec<(u32, Vec<u8>)>) {
    let manager = read_fixed(system, VSYNC_MANAGER);
    change(system, &mut moved, manager + 0x210, &eye.to_le_bytes());
    call_here(system, 0x00916588, manager, eye, Drawing::MenuTop(step), moved);
}

/// Circle shadows draw in every replay of a split top screen, at that
/// replay's Placement. Only the layer owning `CIRCLE_SHADOW` keeps them;
/// any other replay, and the clipped native pass, returns at once.
pub(super) fn circle_shadow(system: &mut System) {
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

pub(super) fn draw(system: &mut System) -> bool {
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
fn draw_part(system: &mut System, top: u32, next: usize) -> bool {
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
    if !node_layer && part.top && (part.model.is_some() || part.backdrop) && !system.aim_mouse.as_ref().unwrap().menu_top.file_select() {
        // A centered guard band extends the camera's clip planes without
        // changing its screen transform or the font renderer's alignment.
        let p = part.place;
        let scale = [p.to[2] / p.from[2], p.to[3] / p.from[3]];
        let from = [-200.0, -120.0, 800.0, 480.0];
        let to = [p.to[0] + (from[0] - p.from[0]) * scale[0], p.to[1] + (from[1] - p.from[1]) * scale[1], from[2] * scale[0], from[3] * scale[1]];
        place_scene(system, top, drawing, Placement { from, to }, true, true, &mut moved);
    } else if !node_layer && !part.dialog && (part.file_book().is_some() || row.is_some() || part.idol.is_some_and(IdolGroup::uncut) || part.model.is_some() && !part_cut(index, part.model)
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
        if part.top && part.model.is_some() && !part.dialog {
            let menu_top = &system.aim_mouse.as_ref().unwrap().menu_top;
            if let Some(first) = part.model {
                top_batch.push(first);
                while let Some(other) = menu_top.part(batch_end) {
                    let other_place = menu_top.tile_places.get(batch_end).copied().flatten()
                        .map_or(other.place, |to| Placement { from: other.place.from, to });
                    if other.top && !other.dialog && same_placement(part.place, other_place) {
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
        if !kept && !(part.top && part.model.is_none()) {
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
        let layers = read_word(system, scene + SCENE_LAYERS);
        for layer in 0..16 {
            let list = read_word(system, layers + layer * LAYER_SIZE + 4);
            let (start, end) = (read_word(system, list + 0x18), read_word(system, list + 0x1C));
            if list == 0 || end < start || end - start > 0x1000 { continue; }
            let mut kept = Vec::new();
            for at in (start..end).step_by(4) {
                let model = read_word(system, at);
                let name = model_name(system, model);
                let selected = part.model.is_some_and(|layer| layer == name);
                // A model that is its own top part (the heart counter) is
                // never also in the Details card.
                let own_part = heart_layout(index) && name == "MenCmnUpHeart0000";
                let shown = |node: &str| if part.backdrop {
                    !own_part && top_layer(top_layers(index), &name, node).is_none()
                } else if part.model.is_some_and(|layer| top_layers(index).iter().any(|&(name, ..)| name == layer)) {
                    top_layer(top_layers(index), &name, node) == part.model
                } else { selected && (part.model != Some("MenCmnUpHeart0000") || node != "capbase") };
                // A particle model has nothing to hide: it leaves the list.
                if read_code(system, model) == super::PARTICLE_MODEL {
                    if shown("") { kept.push(model); }
                    continue;
                }
                kept.push(model);
                show_parts(system, &mut moved, model, shown);
            }
            if kept.len() as u32 != (end - start) / 4 {
                let bytes: Vec<u8> = kept.iter().flat_map(|model| model.to_le_bytes()).collect();
                change(system, &mut moved, start, &bytes);
                change(system, &mut moved, list + 0x1C, &(start + bytes.len() as u32).to_le_bytes());
            }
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

#[cfg(test)]
mod tests {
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
        seat_parts(screen, size, &mut parts, &[(screen, corner, corner_rule)], &[]);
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
        assert_eq!(&keys[13..], ["MenTopUp0010:NN_U0008", "MenTopUp0000:NN_U0007", "MenTopUp0000:NN_U0009"]);
        for (model, title, silhouette) in [
            ("MenTopUp0000", "NN_U0007", "NN_U0009"),
            ("MenTopUp0001", "NN_U0007", "NN_U0300"),
            ("MenTopUp0002", "NN_U0007", "NN_U1005"),
            ("MenTopUp0003", "NN_U0000", "NN_U0107"),
            ("MenTopUp0004", "NN_U0007", "NN_U0009"),
        ] {
            assert_eq!(top_layer(layers, model, title), Some("Page title"));
            assert_eq!(top_layer(layers, model, silhouette), Some("Silhouette"));
            assert_eq!(top_layer(layers, model, "NN_U0000_1"), Some("Ornaments"));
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
        let layout: toml::Table = toml::from_str(include_str!("../../../../kiu/menu-layout.toml")).unwrap();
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
            assert_eq!(draw_order(&mut system, bottom, &parts, true, true, &[]).last(), Some(&details));
            assert!(!draw_order(&mut system, bottom, &parts, false, true, &[]).contains(&details));

            // A Group's leftover top (the Vault's item picture) stays behind
            // its Controls, over its own top layers.
            let parts = layout(24, 400.0).1;
            let order = draw_order(&mut system, bottom, &parts, true, armory_board(24), &[]);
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
        let order = full_order(&mut system, bottom, &parts, false, bottom_layers(26));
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
        for part in 5..11 {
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
                // Chapter Select's band and board and the Armory's paper are
                // scenery stretched across
                // Patrick's editor layout squeezes Chapter Select's records
                // across, which he chose, so they may change shape too
                let scenery = |at: usize, part: &Part| index == 1 && (chapter_scenery(at) || at == CHAPTER_STATS)
                    || armory_wide(index).is_some() && part.model == Some("Paper background");
                let places = parts.into_iter().enumerate().map(|(at, part)| (scenery(at, &part), part.place));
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

    /// Chapter Select's top-screen Layers sit where Patrick put them at the
    /// width he edited at; the Band and the Board are hidden and stay on the
    /// stretched backdrop; the rest keep their size and stay in the window.
    #[test]
    fn chapter_top_is_the_edited_layout() {
        for (key, want) in CHAPTER_EDITED {
            let rule = chapter_rules().into_iter().find(|&(kept, _)| kept == key).unwrap().1;
            let got = rule.resolve(CHAPTER_EDITED_WIDTH);
            assert!(want.iter().zip(got).all(|(a, b)| (a - b).abs() < 1e-3), "{key}: {want:?} {got:?}");
        }
        assert_eq!(chapter_top(400.0).len(), 6);
        for (key, rule) in chapter_rules() { assert_eq!(rule.visible, !matches!(key, "band" | "board"), "{key}"); }
        for width in (320..=853).map(|width| width as f32) {
            let places = chapter_top(width);
            for &(at, place) in &places {
                let [x, y, w, h] = place.to;
                if chapter_scenery(at) {
                    let stretch = width / 400.0;
                    let want = [place.from[0] * stretch, place.from[1], place.from[2] * stretch, place.from[3]];
                    assert!(want.iter().zip(place.to).all(|(a, b)| (a - b).abs() < 1e-3), "{at} at {width}: on the backdrop");
                } else {
                    assert!(x >= -1e-3 && x + w <= width + 1e-3 && y >= -1e-3 && y + h <= 240.0 + 1e-3, "{at} at {width}: in the window");
                }
            }
            let place = |index: usize| places.iter().find(|&&(at, _)| at == index).unwrap().1.to;
            let (label, title) = (place(CHAPTER_LABEL), place(CHAPTER_TITLE));
            assert!(label[0] + label[2] <= title[0] + 1e-3, "{width}: the label is left of the name");
            let (picture, stats) = (place(CHAPTER_PICTURE), place(CHAPTER_STATS));
            assert!(picture[0] + picture[2] <= stats[0] + 1e-3, "{width}: the picture is left of the records");
            assert!(place(CHAPTER_STATS)[1] + place(CHAPTER_STATS)[3] <= CHAPTER_ROW_BOTTOM - CHAPTER_ROW_SOURCE[1] * CHAPTER_ROW_SCALE, "{width}: the records are above the Rows");
        }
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
                for part in parts.iter().filter(|part| part.top && part.model != Some("Paper background")) {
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
        assert!(!part_cut(20, Some("MenEquipBt0102")), "category tiles' Outlines reach past their boxes");
        assert!(part_cut(19, Some("MenEquipBt0120")), "the weapon list keeps its text at its box");
        assert!(part_cut(8, Some("MenEquipBt0002")), "Volume stays cut");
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
        menu.overrides.push((1, CHAPTER_STATS, rule));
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
        mouse.menu_top.overrides[0].2.clip_padding = [0.0, 0.0, 48.0, 0.0];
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
        let [(screen, part, rule)] = mouse.menu_top.overrides[..] else { panic!("one edit: {:?}", mouse.menu_top.overrides) };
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
        mouse.menu_press = Some(MenuPress { pointer: (12.0, 60.0), object: 0x14050000, since: 10, dragging: Some(10) });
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
}

// Collision solving uses a shared, unscaled canvas. Each rendered button's
// translation is expressed in that canvas; the common artwork scale cancels.
struct PhysicsCall {
    return_pc: u32,
    bodies: Vec<(u32, [f32; 2])>,
    bounds: Vec<(u32, Vec<u8>)>,
}

fn collision_delta(system: &mut System, body: u32) -> Option<([f32; 2], f32)> {
    if body == 0 || !system.memory.is_readable(body, 0xdc) { return None; }
    let part = read_word(system, body + 0x50);
    let name_at = read_word(system, part + 0x24);
    let name = c_string(system, name_at);
    let place = system.aim_mouse.as_ref()?.menu_top.parts.iter()
        .find(|part| !part.top && part.model == Some(name.as_str()))?.place;
    let scale = place.to[2] / place.from[2];
    Some(([(place.to[0] - place.from[0] * scale) / (10.0 * scale),
        -(place.to[1] - place.from[1] * scale) / (10.0 * scale)], scale))
}

fn shift_collision_body(system: &mut System, body: u32, delta: [f32; 2]) {
    let shift = |system: &mut System, at: u32| {
        for axis in 0..2 {
            let at = at + axis as u32 * 4;
            let value = f32::from_bits(read_word(system, at)) + delta[axis];
            system.memory.write_bytes(at, &value.to_le_bytes());
        }
    };
    shift(system, body + 0x68);
    shift(system, body + 0x74);
    let mut vertex = read_word(system, body + 0x58);
    for _ in 0..128 {
        if vertex == 0 || !system.memory.is_readable(vertex, 0x4c) { break; }
        shift(system, vertex + 0x1c);
        shift(system, vertex + 0x28);
        vertex = read_word(system, vertex + 0x48);
    }
    let mut auxiliary = read_word(system, body + 0x4c);
    for _ in 0..128 {
        if auxiliary == 0 || !system.memory.is_readable(auxiliary, 0x4c) { break; }
        shift(system, auxiliary + 0x28);
        auxiliary = read_word(system, auxiliary + 0x48);
    }
    let mut joint = read_word(system, body + 0x64);
    for _ in 0..128 {
        if joint == 0 || !system.memory.is_readable(joint, 0x70) { break; }
        shift(system, joint + 0x58);
        joint = read_word(system, joint + 0x6c);
    }
}

pub(super) fn physics(system: &mut System, pc: u32) {
    // Native-to-interpreter calls consume the entry instruction. Stop
    // after the register push, where all arguments are still unchanged.
    let follow_drag = pc == 0x0025EF84;
    let return_pc = match pc { 0x002A3374 | 0x002A3470 | 0x002A34C8 => pc + 4, _ => region::usa(system, system.cpu.regs[14]) };
    let pc = match pc {
        0x0025EF84 => 0x00A38510,
        0x00A390F0 => 0x00A390EC, 0x00A3872C => 0x00A38728,
        0x00A38514 => 0x00A38510, 0x002A3374 | 0x002A3470 => 0x002F0770,
        0x002A34C8 => 0x002F0DEC,
        0x00A390EC | 0x00A38728 | 0x00A38510 | 0x002F0770 | 0x002F0DEC => return,
        _ => pc,
    };
    if matches!(pc, 0x00A390EC | 0x00A38728 | 0x00A38510) {
        log::debug!("drag hook {pc:08X}, screen {:?}", system.aim_mouse.as_ref().and_then(|mouse| mouse.menu_screen));
        let Some(mouse) = system.aim_mouse.as_ref().filter(|mouse| mouse.menus_on_top
            && mouse.menu_screen.is_some() && !mouse.menu_top.parts.is_empty()) else { return; };
        let host = if mouse.menu_top.grab.is_some() {
            if pc == 0x00A390EC || pc == 0x00A38728 {
                mouse.menu_press.as_ref().map(|press| press.pointer).or(mouse.pointer)
            } else { mouse.pointer }
        } else { None };
        if follow_drag && (host.is_none() || !mouse.menu_button_down) { return; }
        let (input, at) = (system.cpu.regs[0], system.cpu.regs[1]);
        let point = host.unwrap_or_else(|| (f32::from_bits(read_word(system, at)), f32::from_bits(read_word(system, at + 4))));
        if pc == 0x00A390EC {
            system.memory.write_bytes(at, &point.0.to_le_bytes());
            system.memory.write_bytes(at + 4, &point.1.to_le_bytes());
            return;
        }
        let body = read_word(system, input + 0x5fc);
        let joint = read_word(system, input + 0x600);
        if body == 0 || joint == 0 { return; }
        if collision_delta(system, body).is_none() { return; }
        let target = [(point.0 - 160.0) * 0.1, (120.0 - point.1) * 0.1];
        log::debug!("drag target {point:?} => {target:?}, body {body:08X}");
        let previous = system.aim_mouse.as_ref().unwrap().menu_top.drag_target;
        if pc == 0x00A38510 {
            if let Some((_, previous)) = previous.filter(|(old_joint, _)| *old_joint == joint) {
                for axis in 0..2 {
                    system.memory.write_bytes(body + 0x98 + axis as u32 * 4, &(previous[axis] - target[axis]).to_le_bytes());
                }
            }
        }
        system.aim_mouse.as_mut().unwrap().menu_top.drag_target = Some((joint, target));
        for axis in 0..2 {
            if pc == 0x00A38728 {
                let offset = target[axis] - f32::from_bits(read_word(system, body + 0x74 + axis as u32 * 4));
                system.memory.write_bytes(joint + 0xc + axis as u32 * 4, &offset.to_le_bytes());
            }
            for field in [0x5d8, 0x620, 0x62c] {
                system.memory.write_bytes(input + field + axis as u32 * 4, &target[axis].to_le_bytes());
            }
        }
        return;
    }
    if let Some(call) = system.aim_mouse.as_mut().and_then(|mouse|
        mouse.menu_top.physics.take_if(|call| call.return_pc == pc)) {
        for (body, delta) in call.bodies { shift_collision_body(system, body, [-delta[0], -delta[1]]); }
        put_back(system, &call.bounds);
        return;
    }
    if !matches!(pc, 0x002F0770 | 0x002F0DEC) { return; }
    let Some(mouse) = system.aim_mouse.as_ref().filter(|mouse| mouse.menus_on_top
        && mouse.menu_top.physics.is_none() && mouse.menu_screen.is_some()) else { return };
    let width = 400.0 * mouse.widen;
    let first = system.cpu.regs[1];
    let Some((delta, scale)) = collision_delta(system, first) else { return };
    let mut call = PhysicsCall { return_pc, bodies: vec![(first, delta)], bounds: Vec::new() };
    if pc == 0x002F0770 {
        let second = system.cpu.regs[2];
        let Some((delta, other_scale)) = collision_delta(system, second) else { return };
        if (scale - other_scale).abs() > 0.0001 { return; }
        call.bodies.push((second, delta));
    } else {
        let world = system.cpu.regs[0];
        let count = read_word(system, world + 4);
        if count > 32 { return; }
        for edge in 0..count {
            for offset in [0x3c, 0x48] {
                let at = world + edge * 0x24 + offset;
                let x = f32::from_bits(read_word(system, at));
                let y = f32::from_bits(read_word(system, at + 4));
                let values = [(x + 16.0) * width / (320.0 * scale) - 16.0,
                    y / scale + 12.0 - 12.0 / scale];
                let bytes: Vec<u8> = values.into_iter().flat_map(f32::to_le_bytes).collect();
                change(system, &mut call.bounds, at, &bytes);
            }
        }
    }
    for &(body, delta) in &call.bodies { shift_collision_body(system, body, delta); }
    system.aim_mouse.as_mut().unwrap().menu_top.physics = Some(call);
}

#[cfg(test)]
mod collision_tests {
    use super::*;

    #[test]
    fn explicit_navigation_uses_native_names_and_restores_defaults() {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x14000000, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let mut mouse = AimMouse { menus_on_top: true, menu_screen: Some((2, 1, 0)), ..AimMouse::default() };
        mouse.menu_top.parts = layout(2, 400.0).1;
        mouse.set_editor_navigation_link(7, NavigationDirection::Right, Some(2));
        system.aim_mouse = Some(mouse);
        for (node, next, hash) in [(0x14000100_u32, 0x14000300_u32, 0x2E49363F_u32),
            (0x14000300, 0x14000100, 0xE250C577)] {
            system.memory.write_bytes(node + 4, &next.to_le_bytes());
            system.memory.write_bytes(node + 0xc, &hash.to_le_bytes());
        }
        system.cpu.regs[0] = 0x14000100;
        system.cpu.regs[1] = 5;
        navigate(&mut system, 0x003506C4);
        assert_eq!((system.cpu.regs[0], system.cpu.regs[1]), (0x14000300, 9));
        system.aim_mouse.as_mut().unwrap().set_editor_navigation_link(7, NavigationDirection::Right, Some(7));
        system.cpu.regs[0] = 0x14000100;
        system.cpu.regs[1] = 5;
        navigate(&mut system, 0x003506C4);
        assert_eq!((system.cpu.regs[0], system.cpu.regs[1]), (0x14000100, 9));
        let mouse = system.aim_mouse.as_mut().unwrap();
        mouse.set_editor_navigation_link(7, NavigationDirection::Right, None);
        system.cpu.regs[0] = 0x14000100;
        system.cpu.regs[1] = 5;
        navigate(&mut system, 0x003506C4);
        assert_eq!((system.cpu.regs[0], system.cpu.regs[1]), (0x14000100, 5));
    }

    #[test]
    fn category_links_keep_back_return_and_locked_tiles() {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x14000000, 0x20000000, 0x1000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let object = 0x14000100;
        let mut mouse = AimMouse { menus_on_top: true, menu_screen: Some((20, object, 0)), ..AimMouse::default() };
        mouse.menu_top.parts = layout(20, 400.0).1;
        mouse.set_editor_navigation_link(CATEGORY_BACK, NavigationDirection::Up, Some(0));
        mouse.set_editor_navigation_link(0, NavigationDirection::Right, Some(1));
        mouse.set_editor_navigation_link(0, NavigationDirection::Down, Some(0));
        system.aim_mouse = Some(mouse);
        let step = |system: &mut System, from: u32, table: u32| {
            system.memory.write_bytes(object + CATEGORY, &from.to_le_bytes());
            system.cpu.regs[4] = u32::MAX;
            system.cpu.regs[5] = object;
            system.cpu.regs[6] = 0;
            system.cpu.regs[7] = table;
            system.cpu.regs[15] = CATEGORY_STEP;
            navigate(system, CATEGORY_STEP);
            (system.cpu.regs[4], system.cpu.regs[15])
        };
        // Back returns to its saved tile natively, so the link replaces that tile.
        assert_eq!(step(&mut system, CATEGORY_BACK as u32, 0x00CA2730), (0, CATEGORY_TAKE));
        assert_eq!(read_word(&mut system, object + CATEGORY_BEFORE), 0);
        // A tile the save has no weapons for stays unreachable.
        assert_eq!(step(&mut system, 0, 0x00CA2AA0), (u32::MAX, CATEGORY_STEP));
        assert_eq!(step(&mut system, 0, 0x00CA2E10), (u32::MAX, CATEGORY_NONE));
        assert_eq!(step(&mut system, 0, 0x00CA3180), (u32::MAX, CATEGORY_STEP));
    }

    #[test]
    fn main_board_collision_and_drag_follow_edited_placements() {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x14000000, 0x20000000, 0x10000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        let mut mouse = AimMouse { menus_on_top: true, menu_screen: Some((2, 1, 0)), ..AimMouse::default() };
        mouse.menu_top.parts = layout(2, 400.0).1;
        let index = mouse.menu_top.parts.iter().position(|part| part.model == Some("MenTopBt0001")).unwrap();
        let mut place = mouse.menu_top.parts[index].place;
        place.to[0] += 100.0;
        mouse.set_editor_layer(index, place.to);
        system.aim_mouse = Some(mouse);
        let (body, part, name_at, joint, input, point) = (0x14000100, 0x14001000, 0x14002000, 0x14003000, 0x14004000, 0x14005000);
        system.memory.write_bytes(body + 0x50, &u32::to_le_bytes(part));
        system.memory.write_bytes(part + 0x24, &u32::to_le_bytes(name_at));
        system.memory.write_bytes(name_at, b"MenTopBt0001\0");
        system.memory.write_bytes(body + 0x74, &2.0_f32.to_le_bytes());
        system.cpu.regs[1] = body;
        system.cpu.regs[2] = body;
        system.cpu.regs[14] = 0x002A34CC;
        physics(&mut system, 0x002A34C8);
        let delta = (place.to[0] - place.from[0] * place.to[2] / place.from[2]) / (10.0 * place.to[2] / place.from[2]);
        assert!((f32::from_bits(read_word(&mut system, body + 0x74)) - 2.0 - delta).abs() < 0.001,
            "collision must use the edited Main Menu placement");
        physics(&mut system, 0x002A34CC);
        system.memory.write_bytes(input + 0x5fc, &u32::to_le_bytes(body));
        system.memory.write_bytes(input + 0x600, &u32::to_le_bytes(joint));
        system.memory.write_bytes(point, &681.0_f32.to_le_bytes());
        system.memory.write_bytes(point + 4, &122.0_f32.to_le_bytes());
        system.cpu.regs[0] = input;
        system.cpu.regs[1] = point;
        physics(&mut system, 0x00A3872C);
        assert!((f32::from_bits(read_word(&mut system, input + 0x5d8)) - 52.1).abs() < 0.001,
            "Main Menu drags must extend beyond the native bottom screen");
    }
    #[test]
    fn collision_space_matches_artwork_and_preserves_solver_motion() {
        let mut system = System::new(crate::Config::default());
        system.memory.map(0x14000000, 0x20000000, 0x10000, crate::memory::Permission::RW, crate::memory::MemoryState::Private);
        system.aim_mouse = Some(AimMouse { menus_on_top: true, menu_screen: Some((12, 1, 0)), ..AimMouse::default() });
        system.aim_mouse.as_mut().unwrap().menu_top.parts = layout(12, 400.0).1;
        for (body, part, name_at, name) in [(0x14000100, 0x14001000, 0x14002000, "MenSgHomeBt0001"), (0x14000300, 0x14001200, 0x14002200, "MenSgHomeBt0003")] {
            system.memory.write_bytes(body + 0x50, &u32::to_le_bytes(part));
            system.memory.write_bytes(part + 0x24, &u32::to_le_bytes(name_at));
            system.memory.write_bytes(name_at, name.as_bytes());
            system.memory.write_bytes(body + 0x74, &2.0_f32.to_le_bytes());
        }
        system.memory.write_bytes(0x14000164, &0x14003000_u32.to_le_bytes());
        system.memory.write_bytes(0x14003058, &2.0_f32.to_le_bytes());
        system.cpu.regs[1] = 0x14000100;
        system.cpu.regs[2] = 0x14000300;
        system.cpu.regs[14] = 0x002A3378;
        physics(&mut system, 0x002A3374);
        for body in [0x14000100, 0x14000300] {
            let (delta, _) = collision_delta(&mut system, body).unwrap();
            assert!((f32::from_bits(read_word(&mut system, body + 0x74)) - 2.0 - delta[0]).abs() < 0.0001);
        }
        let moved = f32::from_bits(read_word(&mut system, 0x14000174)) + 3.0;
        system.memory.write_bytes(0x14000174, &moved.to_le_bytes());
        physics(&mut system, 0x002A3378);
        assert!((f32::from_bits(read_word(&mut system, 0x14000174)) - 5.0).abs() < 0.0001);
        assert!((f32::from_bits(read_word(&mut system, 0x14000374)) - 2.0).abs() < 0.0001);
        assert!(system.aim_mouse.as_ref().unwrap().menu_top.physics.is_none());
        assert!((f32::from_bits(read_word(&mut system, 0x14003058)) - 2.0).abs() < 0.0001,
            "drag/spring anchors must return to native space too");
        let input = 0x14004000;
        system.memory.write_bytes(input + 0x5fc, &0x14000100_u32.to_le_bytes());
        system.memory.write_bytes(input + 0x600, &0x14003000_u32.to_le_bytes());
        system.memory.write_bytes(0x14005000, &681.0_f32.to_le_bytes());
        system.memory.write_bytes(0x14005004, &122.0_f32.to_le_bytes());
        system.cpu.regs[0] = input;
        system.cpu.regs[1] = 0x14005000;
        physics(&mut system, 0x00A3872C);
        assert!((f32::from_bits(read_word(&mut system, input + 0x5d8)) - 52.1).abs() < 0.0001,
            "a long PC drag must reach beyond the original 320-pixel screen");
        assert!((f32::from_bits(read_word(&mut system, input + 0x5dc)) + 0.2).abs() < 0.0001);
        system.memory.write_bytes(0x14005000, &(-120.0_f32).to_le_bytes());
        physics(&mut system, 0x00A38514);
        assert!((f32::from_bits(read_word(&mut system, input + 0x5d8)) + 28.0).abs() < 0.0001,
            "the drag target must also support the expanded canvas to the left");
        let mouse = system.aim_mouse.as_mut().unwrap();
        mouse.menu_top.grab = Some(0);
        mouse.menu_button_down = true;
        mouse.pointer = Some((900.0, 80.0));
        system.memory.write_bytes(0x14005000, &319.0_f32.to_le_bytes());
        physics(&mut system, 0x0025EF84);
        assert!((f32::from_bits(read_word(&mut system, input + 0x5d8)) - 74.0).abs() < 0.0001,
            "held drags must keep updating when the physical touch has reached its edge");
    }
}
