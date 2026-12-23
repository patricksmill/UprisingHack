//! Dev-only layout editor canvas, inspector, layer list, folders, undo/redo and navigation.

use super::*;
use zakuro_core::aim_mouse::{AimMouse, Placement};

/// the edited Screen as it was before one edit: every layer's box and
/// visibility, and its folders.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct EditorSnapshot {
    layers: Vec<[f32; 4]>,
    /// each Scripted Menu layer's own rule, none for one not edited.
    rules: Vec<Option<LayerRule>>,
    /// the Screen's Safe Margin.
    margin: f32,
    /// each layer's Board.
    parents: Vec<Option<usize>>,
    visibility: Vec<bool>,
    order: Vec<usize>,
    /// all open: folding one is no edit (`unfolded`).
    folders: Vec<EditorFolder>,
    names: Vec<EditorName>,
}

/// `folders` with none folded away, to tell an edit from looking inside one.
fn unfolded(folders: &[EditorFolder]) -> Vec<EditorFolder> {
    folders.iter().map(|folder| EditorFolder { collapsed: false, ..folder.clone() }).collect()
}

/// `folders`, each folded as the one of its name in `now` is.
fn folded_as(mut folders: Vec<EditorFolder>, now: &[EditorFolder]) -> Vec<EditorFolder> {
    for folder in &mut folders { folder.collapsed = now.iter().any(|kept| kept.name == folder.name && kept.collapsed); }
    folders
}

/// at most this many edits are kept to undo.
const UNDO_DEPTH: usize = 200;

/// the group with every linked folder that shares a member filled in.
fn linked_group(group: &[usize], folders: &[EditorFolder]) -> Vec<usize> {
    let mut whole = group.to_vec();
    for folder in folders.iter().filter(|folder| folder.linked && folder.parts.iter().any(|part| group.contains(part))) {
        for &part in &folder.parts {
            if !whole.contains(&part) { whole.push(part); }
        }
    }
    whole
}

/// what the layer list asked for besides layer actions.
#[derive(Default)]
struct LayerListResponse {
    /// the Visible checkboxes, for the interaction tests.
    boxes: Vec<egui::Response>,
    /// the New folder button, for the interaction tests.
    new_folder: Option<egui::Response>,
    /// a layer was shown or hidden: one edit to undo.
    edited: bool,
    undo: bool,
    redo: bool,
}

/// a layer a drag began on: its box and where its art showed.
#[derive(Clone, Copy)]
pub(super) struct DraggedLayer {
    index: usize,
    to: [f32; 4],
    art: [f32; 4],
}

impl DraggedLayer {
    /// the box that shows the art at `art`.
    fn box_at(&self, art: [f32; 4]) -> [f32; 4] {
        carried(self.to, self.art, art)
    }
}

/// `rect` moved and scaled as `from` was to become `to`.
fn carried(rect: [f32; 4], from: [f32; 4], to: [f32; 4]) -> [f32; 4] {
    // a move leaves the size as it is, to the last bit
    if [from[2], from[3]] == [to[2], to[3]] { return [rect[0] + to[0] - from[0], rect[1] + to[1] - from[1], rect[2], rect[3]]; }
    if rect == from { return to; }
    if from[2] <= 0.0 || from[3] <= 0.0 { return rect; }
    Placement { from, to }.to_box(rect)
}

/// the edited Screen's layers as the canvas and the panel show them, read
/// from the game once a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct EditorView {
    /// each layer's label and box, in pixels of the top screen.
    pub layers: Vec<(String, [f32; 4])>,
    pub visibility: Vec<bool>,
    pub navigation_controls: Vec<(usize, [Option<usize>; 4])>,
    pub navigation_directions: [bool; 4],
    /// the top screen's width, in 400s.
    pub widen: f32,
}

impl Default for EditorView {
    fn default() -> Self {
        EditorView { layers: Vec::new(), visibility: Vec::new(), navigation_controls: Vec::new(), navigation_directions: [true; 4], widen: 1.0 }
    }
}

impl EditorView {
    pub fn of(mouse: &AimMouse) -> Self {
        EditorView {
            layers: mouse.editor_layers(),
            visibility: mouse.editor_layer_visibility(),
            navigation_controls: mouse.editor_navigation_controls(),
            navigation_directions: mouse.editor_navigation_directions(),
            widen: mouse.widen(),
        }
    }
}

/// what the last `refresh_editor` read besides the fields it sets.
#[derive(Debug, PartialEq)]
pub(super) struct EditorSeen {
    view: EditorView,
    top_height: f32,
    screen: Option<usize>,
    layer: Option<usize>,
    group: Vec<usize>,
    onion: bool,
}

/// puts `now` in `kept`; whether it differed.
fn replace<T: PartialEq>(kept: &mut T, now: T) -> bool {
    let changed = *kept != now;
    if changed { *kept = now; }
    changed
}

/// the layout editor's panel as the canvas left it this frame, for the
/// popped-out window to show.
pub(super) struct PendingPanel {
    view: EditorView,
    folders: Vec<EditorFolder>,
    before: EditorSnapshot,
    edited: bool,
    undo: bool,
    redo: bool,
}

/// what the panel did this frame.
#[derive(Default)]
struct PanelResponse {
    list: LayerListResponse,
    navigation: NavigationEditorResponse,
    edited: bool,
    save: bool,
    export: bool,
}

impl Menus {
    /// reads the edited Screen from `mouse` (none while the editor is
    /// closed). Whether anything the editor shows changed, so the popped-out
    /// panel can keep its picture while nothing does. Everything is compared
    /// with what was shown, not with a count of edits: the game places
    /// layers and stacks them a frame after an edit, and Drivers, a Board
    /// and Preview Width move layers no edit touched.
    pub fn refresh_editor(&mut self, mouse: Option<&AimMouse>, missing: &[crate::layout_file::SavedScreen]) -> (EditorView, bool) {
        let read = |list: fn(&AimMouse) -> Vec<Option<LayerRule>>| mouse.map_or(Vec::new(), list);
        let mut changed = replace(&mut self.editor_rules, read(AimMouse::editor_edited_rules));
        changed |= replace(&mut self.editor_effective, read(AimMouse::editor_effective_rules));
        changed |= replace(&mut self.editor_order, mouse.map_or(Vec::new(), AimMouse::editor_layer_order));
        changed |= replace(&mut self.editor_text_sources, mouse.map_or(Vec::new(), AimMouse::editor_text_sources));
        changed |= replace(&mut self.editor_parents, mouse.map_or(Vec::new(), AimMouse::editor_layer_parents));
        let view = mouse.map_or_else(EditorView::default, EditorView::of);
        changed |= replace(&mut self.editor_shown, mouse.map(|_| EditorSeen {
            view: view.clone(),
            top_height: self.editor_top_height,
            screen: self.editor_screen.or(self.editor_ruled),
            layer: self.editor_layer,
            group: self.editor_group.clone(),
            onion: self.onion_skin,
        }));
        if changed {
            // each layer's Role and Anchor, and the saved keys the port lacks
            self.editor_layer_rules = mouse.map_or(Vec::new(), |mouse| mouse.editor_layer_rules().into_iter()
                .map(|(role, anchor)| format!("{} · {}", role.name(), anchor.label())).collect());
            self.editor_missing = self.folder_screen().map_or(Vec::new(), |screen| crate::layout_file::missing_keys(missing, screen));
            // the selected layer at the named widths, for the onion skin
            let named = zakuro_core::aim_mouse::layout_check::NAMED_WIDTHS.map(|(_, width)| width);
            self.editor_onion = match (mouse, self.editor_layer) {
                (Some(mouse), Some(index)) if self.onion_skin => mouse.editor_layer_at_widths(index, &named),
                _ => Vec::new(),
            };
        }
        (view, changed)
    }

    /// whether the canvas left the popped-out panel an edit, an undo or a
    /// redo to take: its window must run this frame even if nothing it
    /// shows changed.
    pub fn editor_panel_waits(&self) -> bool {
        self.editor_pending.as_ref().is_some_and(|pending| pending.edited || pending.undo || pending.redo)
    }

    /// the dev-only layout editor: the edited Screen's layers on a canvas,
    /// and the edited Screen's rules, live, with reset and export.
    pub(super) fn layout_editor(
        &mut self,
        ctx: &egui::Context,
        view: &EditorView,
        canvas: Option<[f32; 4]>,
        open: bool,
        actions: &mut Vec<Action>,
    ) -> NavigationEditorResponse {
        if !open {
            self.editor_resizing = false;
            self.editor_drag.clear();
            // closing the editor shows the window's own width again
            self.preview_size = None;
            self.width_problems = None;
            self.editor_pending = None;
            return NavigationEditorResponse::default();
        }
        let EditorView { layers, visibility, navigation_controls, navigation_directions, widen } = view;
        let (navigation_directions, widen) = (*navigation_directions, *widen);
        // an index and a box belong to the layer list they were picked from
        if self.editor_seen.len() != layers.len() || self.editor_seen.iter().zip(layers).any(|(seen, (name, _))| seen != name) {
            self.editor_seen = layers.iter().map(|(name, _)| name.clone()).collect();
            self.editor_layer = None;
            self.editor_group.clear();
            self.editor_resizing = false;
            self.editor_drag.clear();
            // an edit of another layer list cannot be undone on this one
            self.editor_undo.clear();
            self.editor_redo.clear();
            self.editor_renaming = None;
            self.editor_naming = None;
            self.width_problems = None;
        }
        // this Screen's folders, kept to layers it has
        self.editor_layer_count = layers.len();
        let mut folders: Vec<EditorFolder> = self.folder_screen().map_or(Vec::new(), |screen| {
            self.editor_folders.iter().filter(|folder| folder.screen == screen).cloned().collect()
        });
        for folder in &mut folders { folder.parts.retain(|&part| part < layers.len()); }
        folders.retain(|folder| !folder.parts.is_empty());
        let before = EditorSnapshot {
            layers: layers.iter().map(|&(_, to)| to).collect(),
            rules: self.editor_rules.clone(),
            margin: self.safe_margin(),
            parents: self.editor_parents.clone(),
            visibility: visibility.clone(),
            order: self.editor_order.clone(),
            folders: unfolded(&folders),
            names: self.screen_names(),
        };
        // the canvas labels each layer by the name it was given
        let labels: Vec<String> = layers.iter().enumerate().map(|(index, (name, _))| self.layer_name(index).unwrap_or(name).to_owned()).collect();
        let order = self.editor_order.clone();
        let mut edited = false;
        let (mut undo, mut redo) = (false, false);
        if !ctx.text_edit_focused() {
            ctx.input_mut(|input| {
                let shortcut = |modifiers, key| egui::KeyboardShortcut::new(modifiers, key);
                // Shift first: a plain Ctrl+Z shortcut also matches Ctrl+Shift+Z
                redo = input.consume_shortcut(&shortcut(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z))
                    || input.consume_shortcut(&shortcut(egui::Modifiers::COMMAND, egui::Key::Y));
                undo = !redo && input.consume_shortcut(&shortcut(egui::Modifiers::COMMAND, egui::Key::Z));
            });
        }
        if self.editor_layer.is_some_and(|index| index >= layers.len()) {
            self.editor_layer = None;
            self.editor_group.clear();
            self.editor_resizing = false;
            self.editor_drag.clear();
        }
        // the list picks one layer; the group follows it unless it is a member
        if let Some(index) = self.editor_layer.filter(|index| !self.editor_group.contains(index)) {
            self.editor_group = vec![index];
        }
        if self.editor_layer.is_none() { self.editor_group.clear(); }
        self.editor_group = linked_group(&self.editor_group, &folders);
        if let Some([x, y, width, height]) = canvas.filter(|_| !layers.is_empty() && widen > 0.0) {
            let pixels = ctx.pixels_per_point();
            let area = egui::Rect::from_min_size(egui::pos2(x / pixels, y / pixels), egui::vec2(width / pixels, height / pixels));
            let scale_x = area.width() / (400.0 * widen);
            let top_height = self.editor_top_height.max(240.0);
            let scale_y = area.height() / top_height;
            let top_size = zakuro_gpu::TopSize { width: 400.0 * widen, height: top_height };
            let origin_y = -top_size.bounds()[1] * scale_y;
            let onion = if self.onion_skin && self.editor_layer.is_some() { self.editor_onion.clone() } else { Vec::new() };
            let effective = self.editor_effective.clone();
            // what the canvas outlines, picks, drags and snaps: the art, as
            // a box is often far larger than what it shows
            let arts: Vec<[f32; 4]> = (0..layers.len()).map(|index| self.art_of(index, layers)).collect();
            let text_sources = &self.editor_text_sources;
            let margin = self.safe_margin();
            let mut guides_now = std::mem::take(&mut self.editor_guides);
            let mut dropped: Option<(usize, LayerRule, [f32; 4])> = None;
            let mut selected = self.editor_layer;
            let mut group = std::mem::take(&mut self.editor_group);
            let mut resizing = self.editor_resizing;
            let mut drag = std::mem::take(&mut self.editor_drag);
            let mut moved = Vec::new();
            // a drag or nudge began: one edit to undo
            let mut started = false;
            let adding = ctx.input(|input| input.modifiers.command || input.modifiers.shift);
            // arrows pressed in the popped-out window, already stepped
            let window_nudge = self.editor_nudge.take();
            // below the windows, so their lists and buttons keep the pointer
            egui::Area::new(egui::Id::new("layout canvas")).order(egui::Order::Background).fixed_pos(area.min).show(ctx, |ui| {
                let (canvas, response) = ui.allocate_exact_size(area.size(), egui::Sense::click_and_drag());
                let painter = ui.painter();
                // the onion skin: the selected layer at the other named
                // widths, each fitted to this canvas's width
                for &(width, to) in &onion {
                    let [x, y, w, h] = selected.map_or(to, |index| carried(arts[index], layers[index].1, to));
                    if (width - 400.0 * widen).abs() < 0.5 || width <= 0.0 { continue; }
                    let across = canvas.width() / width;
                    let rect = egui::Rect::from_min_size(canvas.min + egui::vec2(x * across, origin_y + y * scale_y), egui::vec2(w * across, h * scale_y));
                    painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(120, 200, 255, 140)), egui::StrokeKind::Inside);
                    painter.text(rect.left_top() + egui::vec2(2.0, 1.0), egui::Align2::LEFT_TOP, format!("{width:.0}"), egui::FontId::proportional(10.0), Color32::from_rgba_unmultiplied(120, 200, 255, 200));
                }
                let rect_of = |to: [f32; 4]| egui::Rect::from_min_size(
                    canvas.min + egui::vec2(to[0] * scale_x, origin_y + to[1] * scale_y),
                    egui::vec2(to[2] * scale_x, to[3] * scale_y),
                );
                let handle_of = |to: [f32; 4]| egui::Rect::from_min_size(rect_of(to).max - egui::vec2(9.0, 9.0), egui::vec2(10.0, 10.0));
                let at = |index: usize| rect_of(arts[index]);
                let shown = |index: usize| visibility.get(index).copied().unwrap_or(true);
                // the front-most layer: first in the stacking, else the latest
                let front = |index: usize| order.iter().position(|&layer| layer == index).map_or(usize::MAX - index, |at| at);
                let under = |point: egui::Pos2| (0..layers.len())
                    .filter(|&index| shown(index) && at(index).contains(point))
                    .min_by_key(|&index| front(index));
                let hovered = response.hover_pos().filter(|_| drag.is_empty()).and_then(under);
                for (index, (_, to)) in layers.iter().enumerate() {
                    let rect = at(index);
                    let active = shown(index);
                    let picked = group.contains(&index);
                    if !picked && hovered != Some(index) {
                        // the rest stay out of the picture's way: a faint
                        // outline, light and dark to show on any picture,
                        // named once pointed at
                        let strength = if active { 90 } else { 35 };
                        let faint = Color32::from_rgba_unmultiplied(160, 200, 220, strength);
                        painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, Color32::from_black_alpha(strength)), egui::StrokeKind::Outside);
                        painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, faint), egui::StrokeKind::Inside);
                        continue;
                    }
                    let colour = if !active {
                        egui::Color32::from_gray(110)
                    } else if selected == Some(index) {
                        egui::Color32::from_rgb(0, 220, 255)
                    } else if picked {
                        egui::Color32::from_rgb(255, 200, 0)
                    } else {
                        egui::Color32::from_rgb(160, 200, 220)
                    };
                    painter.rect_stroke(rect, 0.0, egui::Stroke::new(if active && picked { 2.0 } else { 1.0 }, colour), egui::StrokeKind::Inside);
                    if selected == Some(index) && active {
                        if let (Some(source), Some(rule)) = (text_sources.get(index).copied().flatten(), effective.get(index).copied().flatten()) {
                            let clip = rule.text_clip(*to, source, top_size.bounds());
                            painter.rect_stroke(rect_of(clip), 0.0, egui::Stroke::new(1.5, Color32::from_rgb(255, 145, 50)), egui::StrokeKind::Outside);
                        }
                    }
                    painter.text(rect.min + egui::vec2(2.0, 2.0), egui::Align2::LEFT_TOP, &labels[index], egui::FontId::monospace(10.0), colour);
                    // a hidden layer has no handle: it cannot be dragged until shown
                    if active {
                        painter.rect_filled(egui::Rect::from_min_size(rect.max - egui::vec2(7.0, 7.0), egui::vec2(7.0, 7.0)), 0.0, colour);
                    }
                }
                if response.clicked() {
                    if let Some(point) = response.interact_pointer_pos() {
                        match under(point) {
                            Some(index) if adding && group.contains(&index) => {
                                // a linked folder leaves the selection whole
                                let leaving = linked_group(&[index], &folders);
                                group.retain(|member| !leaving.contains(member));
                                selected = group.last().copied();
                            }
                            Some(index) if adding => {
                                group.push(index);
                                selected = Some(index);
                            }
                            hit => {
                                selected = hit;
                                group = hit.into_iter().collect();
                            }
                        }
                        group = linked_group(&group, &folders);
                        if selected.is_none() { resizing = false; }
                    }
                }
                if response.drag_started() {
                    // where the button went down, not where the pointer is now:
                    // a corner drag leaves the layer before egui calls it a drag
                    let point = ctx.input(|input| input.pointer.press_origin());
                    // a selected layer under the press is dragged even when
                    // another covers it, so one picked in the list can be moved
                    let picked = |point: egui::Pos2| selected.into_iter().chain(group.iter().copied())
                        .find(|&index| shown(index) && at(index).contains(point));
                    let hit = point.and_then(|point| picked(point).or_else(|| under(point)));
                    resizing = match (hit, point) {
                        (Some(index), Some(point)) => handle_of(arts[index]).contains(point),
                        _ => false,
                    };
                    // dragging a member moves the whole group
                    match hit {
                        Some(index) if group.contains(&index) => {}
                        // Ctrl and Shift on a corner say how to resize, not to add
                        Some(index) if adding && !resizing => group.push(index),
                        _ => group = hit.into_iter().collect(),
                    }
                    group = linked_group(&group, &folders);
                    started = hit.is_some();
                    selected = hit;
                    drag = group.iter().filter(|&&index| shown(index)).map(|&index| DraggedLayer { index, to: layers[index].1, art: arts[index] }).collect();
                }
                if response.dragged() && selected.is_some() {
                    // the whole distance from the press, so a still pointer
                    // asks for the same boxes again and released moves stop
                    if let Some(by) = response.total_drag_delta() {
                        let start: Vec<_> = drag.iter().map(|layer| (layer.index, layer.art)).collect();
                        let mut shown_at = dragged(&start, [by.x / scale_x, by.y / scale_y], resizing, ctx.input(|i| i.modifiers));
                        // smart guides: the moved layers together snap to the
                        // window's edges (the Safe Margin in) and middle and to
                        // the other shown layers', unless Alt is held
                        guides_now.clear();
                        if !resizing && !ctx.input(|input| input.modifiers.alt) {
                            let boxes: Vec<[f32; 4]> = shown_at.iter().map(|&(_, art)| art).collect();
                            let others: Vec<[f32; 4]> = (0..layers.len())
                                .filter(|&index| shown(index) && !drag.iter().any(|layer| layer.index == index))
                                .map(|index| arts[index]).collect();
                            if let Some(around) = guides::bounds(&boxes) {
                                let snap = guides::snap(around, top_size.bounds(), margin, &others, [SNAP_DISTANCE / scale_x, SNAP_DISTANCE / scale_y]);
                                for (_, art) in &mut shown_at { art[0] += snap.by[0]; art[1] += snap.by[1]; }
                                guides_now = snap.guides;
                            }
                        }
                        moved = drag.iter().zip(shown_at).map(|(layer, (index, art))| (index, layer.box_at(art))).collect();
                    }
                }
                for guide in &guides_now {
                    let colour = if guide.window.is_some() { Color32::from_rgb(255, 90, 200) } else { Color32::from_rgb(90, 255, 160) };
                    let line = if guide.axis == 0 {
                        let x = canvas.min.x + guide.at * scale_x;
                        [egui::pos2(x, canvas.min.y), egui::pos2(x, canvas.max.y)]
                    } else {
                        let y = canvas.min.y + origin_y + guide.at * scale_y;
                        [egui::pos2(canvas.min.x, y), egui::pos2(canvas.max.x, y)]
                    };
                    painter.line_segment(line, egui::Stroke::new(1.0, colour));
                }
                if response.drag_stopped() {
                    // a layer dropped on the window's edge or middle line takes
                    // that Anchor on that axis, where it was dropped
                    if let Some(rule) = selected.and_then(|index| Some((index, effective.get(index).copied().flatten()?))).and_then(|(index, rule)| {
                        let to = moved.iter().find(|&&(moved, _)| moved == index).map_or(layers[index].1, |&(_, to)| to);
                        Some((index, anchor_from_guides(rule, &guides_now)?, to))
                    }) {
                        dropped = Some(rule);
                    }
                    guides_now.clear();
                    resizing = false;
                    drag.clear();
                }
                // the arrow keys nudge the selection, Shift by ten, unless a
                // text field has the keyboard or a drag is going on
                if selected.is_some() && drag.is_empty() && !ctx.text_edit_focused() {
                    let (by, step) = ctx.input(|input| {
                        let pressed = |key| input.key_pressed(key) as i32 as f32;
                        let by = [pressed(egui::Key::ArrowRight) - pressed(egui::Key::ArrowLeft), pressed(egui::Key::ArrowDown) - pressed(egui::Key::ArrowUp)];
                        (by, if input.modifiers.shift { 10.0 } else { 1.0 })
                    });
                    let (by, step) = match window_nudge { Some(by) if by != [0.0, 0.0] => (by, 1.0), _ => (by, step) };
                    if by != [0.0, 0.0] {
                        let start: Vec<_> = group.iter().filter(|&&index| shown(index)).map(|&index| (index, layers[index].1)).collect();
                        moved = dragged(&start, [by[0] * step, by[1] * step], false, egui::Modifiers::NONE);
                        started = true;
                    }
                }
            });
            edited |= started;
            self.editor_layer = selected;
            self.editor_group = group;
            self.editor_resizing = resizing;
            self.editor_drag = drag;
            self.editor_guides = guides_now;
            actions.extend(moved.into_iter().map(|(index, to)| Action::EditorLayer(index, to)));
            // the new Anchor, then the box again under it: the Screen moves its
            // Layer back to where it was dropped (inside its Board, or by what
            // the Layer draws)
            if let Some((index, rule, to)) = dropped { actions.extend([Action::EditorLayerRule(index, Some(rule)), Action::EditorLayer(index, to)]); }
        }
        if self.editor_popped {
            // the panel's own window shows it, after this pass
            self.editor_pending = Some(PendingPanel { view: view.clone(), folders, before, edited, undo, redo });
            return NavigationEditorResponse::default();
        }
        self.editor_pending = None;
        let mut window_open = true;
        let room = (ctx.content_rect().height() - 150.0).clamp(120.0, 420.0);
        let mut panel = PanelResponse::default();
        egui::Window::new("Menu editor").id(egui::Id::new("menu_editor")).open(&mut window_open).default_width(380.0).show(ctx, |ui| {
            panel = self.editor_panel(ui, layers, visibility, navigation_controls, navigation_directions, &mut folders, room, actions);
        });
        if !window_open { self.editor_open = false; }
        self.finish_panel(panel, layers, visibility, before, folders, edited, undo, redo, actions)
    }

    /// the popped-out editor window's pass: the panel the canvas left this
    /// frame, with the window's own shortcuts.
    pub fn editor_window(&mut self, ui: &mut egui::Ui) -> Vec<Action> {
        let mut actions = Vec::new();
        let Some(PendingPanel { view, mut folders, before, edited, mut undo, mut redo }) = self.editor_pending.take() else {
            ui.label("Open a Scripted Menu or the Pause menu to edit its layout.");
            if ui.button("Dock").on_hover_text("Put the editor back over the game.").clicked() { self.editor_popped = false; }
            return actions;
        };
        let EditorView { layers, visibility, navigation_controls, navigation_directions, .. } = &view;
        let ctx = ui.ctx().clone();
        if !ctx.text_edit_focused() {
            ctx.input_mut(|input| {
                let shortcut = |modifiers, key| egui::KeyboardShortcut::new(modifiers, key);
                let again = input.consume_shortcut(&shortcut(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z))
                    || input.consume_shortcut(&shortcut(egui::Modifiers::COMMAND, egui::Key::Y));
                redo |= again;
                undo |= !again && input.consume_shortcut(&shortcut(egui::Modifiers::COMMAND, egui::Key::Z));
                // the arrow keys nudge the selection here too, Shift by ten
                let pressed = |key| input.key_pressed(key) as i32 as f32;
                let by = [pressed(egui::Key::ArrowRight) - pressed(egui::Key::ArrowLeft), pressed(egui::Key::ArrowDown) - pressed(egui::Key::ArrowUp)];
                let step = if input.modifiers.shift { 10.0 } else { 1.0 };
                if by != [0.0, 0.0] { self.editor_nudge = Some([by[0] * step, by[1] * step]); }
            });
        }
        let room = (ui.available_height() - 60.0).max(120.0);
        let panel = self.editor_panel(ui, layers, visibility, navigation_controls, *navigation_directions, &mut folders, room, &mut actions);
        // egui draws the panel again at once when part of it is new (the
        // inspector's grids): the second pass shows the same layers, with
        // this pass's edit and undo already taken
        let again = ctx.will_discard().then(|| (before.clone(), folders.clone()));
        self.finish_panel(panel, layers, visibility, before, folders, edited, undo, redo, &mut actions);
        if let Some((before, folders)) = again {
            self.editor_pending = Some(PendingPanel { view, folders, before, edited: false, undo: false, redo: false });
        }
        actions
    }

    /// the panel's controls: Preview Width, the inspector, the layer list,
    /// navigation, Check all widths and the buttons along its foot.
    #[allow(clippy::too_many_arguments)]
    fn editor_panel(
        &mut self,
        ui: &mut egui::Ui,
        layers: &[(String, [f32; 4])],
        visibility: &[bool],
        navigation_controls: &[(usize, [Option<usize>; 4])],
        navigation_directions: [bool; 4],
        folders: &mut Vec<EditorFolder>,
        room: f32,
        actions: &mut Vec<Action>,
    ) -> PanelResponse {
        let mut panel = PanelResponse::default();
        self.preview_widths(ui);
        ui.label(if layers.is_empty() { "Open a Scripted Menu or the Pause menu to edit its layout." } else { "Select a layer on the canvas to move or resize it." });
        egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
            if !layers.is_empty() {
                panel.edited |= self.inspector(ui, layers, actions);
                panel.edited |= self.arrange(ui, layers, visibility, actions);
            }
            panel.list = self.editor_layer_list(ui, layers, visibility, folders, actions);
            panel.navigation = navigation_editor(ui, layers, navigation_controls, navigation_directions, self.editor_layer, actions);
            if !layers.is_empty() { self.width_check(ui, actions); }
        });
        ui.separator();
        ui.horizontal(|ui| {
            if !layers.is_empty() {
                if ui.button("Save layout").on_hover_text("Write the moved and hidden layers, folders and navigation links to menu-layout.toml.").clicked() {
                    panel.save = true;
                }
                if ui.button("Export layers").clicked() {
                    panel.export = true;
                }
                let texture = ui.add_enabled(self.editor_layer.is_some(), egui::Button::new("Open texture"))
                    .on_hover_text("Write the selected layer's textures into the texture pack folder at 4x and open them. Exporting over one shows it in the game straight away.")
                    .on_disabled_hover_text("Select a layer to open its textures.");
                if texture.clicked() {
                    if let Some(index) = self.editor_layer { actions.push(Action::EditorOpenTexture(index)); }
                }
                #[cfg(test)]
                { panel.navigation.open_texture = Some(texture); }
            }
            let (label, hover) = if self.editor_popped {
                ("Dock", "Put the editor back over the game.")
            } else {
                ("Pop out", "Move the editor into a window of its own, which can sit beside the game or on another screen.")
            };
            if ui.button(label).on_hover_text(hover).clicked() { self.editor_popped = !self.editor_popped; }
        });
        panel
    }

    /// after the panel: export, the undo history and Save layout.
    #[allow(clippy::too_many_arguments)]
    fn finish_panel(
        &mut self,
        panel: PanelResponse,
        layers: &[(String, [f32; 4])],
        visibility: &[bool],
        before: EditorSnapshot,
        folders: Vec<EditorFolder>,
        edited: bool,
        undo: bool,
        redo: bool,
        actions: &mut Vec<Action>,
    ) -> NavigationEditorResponse {
        #[cfg(test)]
        let mut panel = panel;
        #[cfg(test)]
        {
            panel.navigation.visibility = std::mem::take(&mut panel.list.boxes);
            panel.navigation.new_folder = panel.list.new_folder.take();
        }
        if panel.export {
            self.message = Some(match export_layers(layers, visibility) {
                Ok(()) => "Wrote editor-layers-export.txt".to_owned(),
                Err(error) => format!("Could not write editor-layers-export.txt: {error}"),
            });
        }
        self.editor_history(before, folders, edited || panel.list.edited || panel.edited, undo || panel.list.undo, redo || panel.list.redo, actions);
        if panel.save { actions.push(Action::SaveLayout); }
        panel.navigation
    }

    /// Preview Width: the named top widths and the window's own, and the
    /// onion skin.
    fn preview_widths(&mut self, ui: &mut egui::Ui) {
        use zakuro_core::aim_mouse::layout_check::NAMED_WIDTHS;
        ui.horizontal_wrapped(|ui| {
            ui.label("Preview:");
            let shapes = std::iter::once(("4:3", zakuro_gpu::TopSize::FOUR_THREE))
                .chain(NAMED_WIDTHS.into_iter().map(|(name, width)| (name, width.into())));
            for (name, size) in shapes {
                let on = self.preview_size == Some(size);
                if ui.selectable_label(on, name).on_hover_text(format!("Show the top screen at {:.0} × {:.0}, letterboxed in the window.", size.width, size.height)).clicked() {
                    self.preview_size = Some(size);
                }
            }
            if ui.selectable_label(self.preview_size.is_none(), "Window").on_hover_text("The window's own width, as without the editor.").clicked() {
                self.preview_size = None;
            }
            if let Some(width) = self.preview_size.filter(|size| size.height == 240.0 && !NAMED_WIDTHS.iter().any(|&(_, named)| (named - size.width).abs() < 0.01)).map(|size| size.width) {
                ui.label(RichText::new(format!("{width:.0} wide")).weak());
            }
            ui.checkbox(&mut self.onion_skin, "Onion skin").on_hover_text("Outline the selected layer where it is at the other named widths.");
        });
        ui.separator();
    }

    /// sets the edited Screen's Safe Margin.
    fn keep_margin(&mut self, margin: f32) {
        let Some(screen) = self.editor_screen else { return };
        self.editor_margins.retain(|&(kept, _)| kept != screen);
        if margin != crate::layout_file::SAFE_MARGIN { self.editor_margins.push((screen, margin)); }
    }

    /// the edited Screen's Safe Margin, the default when none is set.
    fn safe_margin(&self) -> f32 {
        self.editor_screen.and_then(|screen| self.editor_margins.iter().find(|&&(kept, _)| kept == screen).map(|&(_, margin)| margin))
            .unwrap_or(crate::layout_file::SAFE_MARGIN)
    }

    /// the inspector: the selected Scripted Menu layer's Role, Anchor,
    /// offset, size and Scale Mode as fields, and the Screen's Safe Margin.
    /// Whether an edit began this frame (one step to undo).
    fn inspector(&mut self, ui: &mut egui::Ui, layers: &[(String, [f32; 4])], actions: &mut Vec<Action>) -> bool {
        let mut keep_box = false;
        let mut across = None;
        let mut down = None;
        let mut began = false;
        if let Some(screen) = self.editor_screen {
            let mut margin = self.safe_margin();
            ui.horizontal(|ui| {
                ui.label("Safe Margin");
                let field = ui.add(egui::DragValue::new(&mut margin).range(0.0..=40.0).speed(0.25).suffix(" px")).on_hover_text("Edge snapping lands this far in from the window's edges, on this Screen.");
                began |= starts_edit(&field);
                if field.changed() { let _ = screen; self.keep_margin(margin); }
            });
        }
        let Some(index) = self.editor_layer else { return false };
        let Some(rule) = self.editor_effective.get(index).copied().flatten() else { return false };
        let edited = self.editor_rules.get(index).copied().flatten().is_some();
        let mut next = rule;
        egui::CollapsingHeader::new(if edited { "Inspector" } else { "Inspector (the port's place; an edit keeps it)" }).id_salt("layer inspector").default_open(true).show(ui, |ui| {
            if self.editor_group.len() > 1 {
                ui.label(RichText::new("Anchor applies to the selection. Role, Scale, Offset, Size, Room and Board edit the active Layer.").weak());
            }
            ui.horizontal(|ui| {
                ui.label("Role");
                egui::ComboBox::from_id_salt("inspector role").selected_text(next.role.name()).show_ui(ui, |ui| {
                    for role in Role::ALL {
                        if ui.selectable_label(next.role == role, role.name()).clicked() {
                            next = LayerRule { room: next.room, clip_padding: next.clip_padding, ..LayerRule::new(role, next.anchor, next.offset, next.size, next.scale, next.visible) };
                            began = true;
                        }
                    }
                });
                ui.label("Scale");
                egui::ComboBox::from_id_salt("inspector scale").selected_text(next.scale.name()).show_ui(ui, |ui| {
                    for scale in ScaleMode::ALL {
                        let allowed = !scale.background_only() || next.role == Role::Background;
                        let label = ui.add_enabled(allowed, egui::Button::selectable(next.scale == scale, scale.name()))
                            .on_hover_text(match scale {
                                ScaleMode::Fixed => "Its own size at every width.",
                                ScaleMode::Fit => "Shrinks evenly when its Room is narrower than at the design.",
                                ScaleMode::FitBoth => "Shrinks evenly when its Room is narrower or shorter than at the design, never past its own size.",
                                ScaleMode::Grow => "Grows and shrinks evenly with its Room across, without limit.",
                                _ => "",
                            })
                            .on_disabled_hover_text("Stretch, Cover and Tile are for Backgrounds.");
                        if label.clicked() { next.scale = scale; began = true; }
                    }
                });
            });
            // the 3x3 picker: a new Anchor keeps the box where it is
            ui.horizontal(|ui| {
                egui::Grid::new("inspector anchor").spacing([2.0, 2.0]).show(ui, |ui| {
                    for (v, row) in [(Vertical::Top, ["↖", "↑", "↗"]), (Vertical::Middle, ["←", "·", "→"]), (Vertical::Bottom, ["↙", "↓", "↘"])] {
                        for (h, label) in [Horizontal::Left, Horizontal::Centre, Horizontal::Right].into_iter().zip(row) {
                            let on = next.anchor == Anchor { h, v };
                            if ui.selectable_label(on, label).on_hover_text(Anchor { h, v }.label()).clicked() {
                                next.anchor = Anchor { h, v };
                                across = Some((h, true));
                                down = Some((v, true));
                                began = true;
                            }
                        }
                        ui.end_row();
                    }
                });
                ui.vertical(|ui| {
                    ui.label(RichText::new(next.anchor.label()).strong());
                    let mut across_span = next.anchor.h == Horizontal::Span;
                    let mut down_span = next.anchor.v == Vertical::Span;
                    let mut across_share = matches!(next.anchor.h, Horizontal::Share(_));
                    let mut down_share = matches!(next.anchor.v, Vertical::Share(_));
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut across_span, "Span across").changed() {
                            let h = if across_span { Horizontal::Span } else { Horizontal::Left };
                            next.anchor.h = h;
                            across = Some((h, true));
                            began = true;
                        }
                        if ui.checkbox(&mut across_share, "Share").on_hover_text("At a share of the room beside it, kept at every width.").changed() {
                            let h = if across_share { Horizontal::Share(0.0) } else { Horizontal::Left };
                            next.anchor.h = h;
                            across = Some((h, true));
                            began = true;
                        }
                        if let Horizontal::Share(share) = next.anchor.h {
                            let mut percent = share * 100.0;
                            let field = ui.add(egui::DragValue::new(&mut percent).speed(0.5).suffix("%"));
                            began |= starts_edit(&field);
                            if field.changed() { across = Some((Horizontal::Share(percent / 100.0), false)); }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut down_span, "Span down").changed() {
                            let v = if down_span { Vertical::Span } else { Vertical::Top };
                            next.anchor.v = v;
                            down = Some((v, true));
                            began = true;
                        }
                        if ui.checkbox(&mut down_share, "Share").changed() {
                            let v = if down_share { Vertical::Share(0.0) } else { Vertical::Top };
                            next.anchor.v = v;
                            down = Some((v, true));
                            began = true;
                        }
                        if let Vertical::Share(share) = next.anchor.v {
                            let mut percent = share * 100.0;
                            let field = ui.add(egui::DragValue::new(&mut percent).speed(0.5).suffix("%"));
                            began |= starts_edit(&field);
                            if field.changed() { down = Some((Vertical::Share(percent / 100.0), false)); }
                        }
                    });
                });
            });
            let source = self.editor_text_sources.get(index).copied().flatten();
            egui::Grid::new("inspector numbers").num_columns(3).show(ui, |ui| {
                ui.label("Offset");
                for value in &mut next.offset { let field = ui.add(egui::DragValue::new(value).speed(0.25)); began |= starts_edit(&field); }
                ui.end_row();
                ui.label("Size");
                for axis in 0..2 {
                    let field = ui.add(egui::DragValue::new(&mut next.size[axis]).speed(0.25).range(1.0..=2000.0));
                    began |= starts_edit(&field);
                    if field.changed() && source.is_some() && !ui.input(|i| i.modifiers.alt) {
                        next.size[1-axis] = (rule.size[1-axis] * next.size[axis] / rule.size[axis].max(1.0)).clamp(1.0, 2000.0);
                    }
                }
                ui.end_row();
            });
            if let Some([w, h]) = source {
                if ui.button("Restore text proportions").on_hover_text("Keep the height and use the original width-to-height ratio. Hold Alt to edit one size independently.").clicked() {
                    next.size[0] = (next.size[1] * w / h.max(1.0)).clamp(1.0, 2000.0);
                    began = true;
                }
                ui.label(RichText::new("Text clip padding").color(Color32::from_rgb(255, 145, 50)))
                    .on_hover_text("Extra native pixels outside the blue box. Large values may reveal nearby text. The hit area stays the same.");
                egui::Grid::new("text padding").num_columns(4).show(ui, |ui| {
                    for (i, label) in ["Left", "Top", "Right", "Bottom"].iter().enumerate() {
                        ui.label(*label);
                        let field = ui.add(egui::DragValue::new(&mut next.clip_padding[i]).speed(0.5).range(0.0..=400.0));
                        began |= starts_edit(&field);
                        if i % 2 == 1 { ui.end_row(); }
                    }
                });
                if ui.button("Reset text clip").clicked() {
                    next.clip_padding = [0.0; 4];
                    began = true;
                }
            }
            // the Room: the part of the window (or Board) it is placed in
            ui.horizontal(|ui| {
                let mut in_room = next.room.is_some();
                if ui.checkbox(&mut in_room, "In a Room").on_hover_text("Placed in part of the window instead of all of it: each edge a share of the window plus pixels. A Span in a Room keeps pixel margins; Fit, Fit both and Grow follow the Room.").changed() {
                    next.room = in_room.then(|| Room::whole([DESIGN_WIDTH, DESIGN_HEIGHT]));
                    keep_box = true;
                    began = true;
                }
            });
            if let Some(mut room) = next.room {
                egui::Grid::new("inspector room").num_columns(3).show(ui, |ui| {
                    for (name, edge) in [("Left", &mut room.left), ("Top", &mut room.top), ("Right", &mut room.right), ("Bottom", &mut room.bottom)] {
                        ui.label(name);
                        let mut percent = edge.share * 100.0;
                        let field = ui.add(egui::DragValue::new(&mut percent).speed(0.5).suffix("%")).on_hover_text("A share of the window's length.");
                        began |= starts_edit(&field);
                        if field.changed() { edge.share = percent / 100.0; }
                        let field = ui.add(egui::DragValue::new(&mut edge.px).speed(0.25).suffix(" px")).on_hover_text("Pixels from there.");
                        began |= starts_edit(&field);
                        ui.end_row();
                    }
                    ui.label("Own size in").on_hover_text("The Room's size where the Layer is drawn at its own size; Fit, Fit both and Grow compare the Room with it.");
                    for value in &mut room.size { let field = ui.add(egui::DragValue::new(value).speed(0.25).range(1.0..=4000.0)); began |= starts_edit(&field); }
                    ui.end_row();
                });
                next.room = Some(room);
            }
            // a Control sits in a Board: its rule is then inside the Board's box
            if next.role != Role::Board {
                let boards: Vec<usize> = self.editor_effective.iter().enumerate()
                    .filter(|&(at, rule)| at != index && rule.is_some_and(|rule| rule.role == Role::Board) && self.editor_parents.get(at).copied().flatten().is_none())
                    .map(|(at, _)| at).collect();
                let current = self.editor_parents.get(index).copied().flatten();
                let label = |at: Option<usize>| at.map_or_else(|| "None (the window)".to_owned(), |at| self.layer_name(at).map(str::to_owned)
                    .or_else(|| self.editor_seen.get(at).cloned()).unwrap_or_else(|| format!("#{at}")));
                ui.horizontal(|ui| {
                    ui.label("Board");
                    let mut picked = current;
                    egui::ComboBox::from_id_salt("inspector board").selected_text(label(current)).show_ui(ui, |ui| {
                        ui.selectable_value(&mut picked, None, label(None));
                        for &board in &boards { ui.selectable_value(&mut picked, Some(board), label(Some(board))); }
                    }).response.on_hover_text("A Control in a Board is placed inside the Board's box, and moves and resizes with it. Boards are the way to move a group.");
                    if picked != current {
                        actions.push(Action::EditorLayerParent(index, picked));
                        began = true;
                    }
                });
            }
            ui.label(RichText::new("At the 400×240 design (inside its Board when it has one); edits keep this layer's rule, saved by its key.").weak());
        });
        if across.is_some() || down.is_some() {
            self.edit_selection_anchor(index, next, across, down, layers, actions);
        } else if next != rule {
            actions.push(Action::EditorLayerRule(index, Some(next)));
            if keep_box {
                if let Some(&(_, shown)) = layers.get(index) {
                    actions.push(Action::EditorLayer(index, shown));
                }
            }
        }
        began
    }

    fn edit_selection_anchor(
        &self,
        index: usize,
        next: LayerRule,
        across: Option<(Horizontal, bool)>,
        down: Option<(Vertical, bool)>,
        layers: &[(String, [f32; 4])],
        actions: &mut Vec<Action>,
    ) {
        let mut selected = self.editor_group.clone();
        if !selected.contains(&index) { selected.push(index); }
        // Preserve a Board's box before resolving its selected children.
        selected.sort_by_key(|&layer| self.editor_parents.get(layer).copied().flatten().is_some());
        for layer in selected {
            let Some(before) = self.editor_effective.get(layer).copied().flatten() else { continue };
            let mut edited = if layer == index { next } else { before };
            if let Some((anchor, preserve)) = across {
                edited.anchor.h = anchor;
                if !preserve { edited.offset[0] = 0.0; }
            }
            if let Some((anchor, preserve)) = down {
                edited.anchor.v = anchor;
                if !preserve { edited.offset[1] = 0.0; }
            }
            if edited != before {
                actions.push(Action::EditorLayerRule(layer, Some(edited)));
                if across.is_some_and(|(_, preserve)| preserve) || down.is_some_and(|(_, preserve)| preserve) {
                    if let Some(&(_, shown)) = layers.get(layer) {
                        actions.push(Action::EditorLayer(layer, shown));
                    }
                }
            }
        }
    }

    /// where a layer shows its art: its whole box unless the app read less.
    fn art_of(&self, index: usize, layers: &[(String, [f32; 4])]) -> [f32; 4] {
        self.editor_art.get(index).copied().flatten().unwrap_or(layers[index].1)
    }

    /// Align and Distribute evenly for two or more selected layers, each one
    /// step to undo. Whether one was pressed.
    fn arrange(&mut self, ui: &mut egui::Ui, layers: &[(String, [f32; 4])], visibility: &[bool], actions: &mut Vec<Action>) -> bool {
        use guides::Edge;
        let picked: Vec<DraggedLayer> = self.editor_group.iter()
            .filter(|&&index| visibility.get(index).copied().unwrap_or(true))
            .filter_map(|&index| Some(DraggedLayer { index, to: layers.get(index)?.1, art: self.art_of(index, layers) })).collect();
        if picked.len() < 2 { return false; }
        let arts: Vec<_> = picked.iter().map(|layer| (layer.index, layer.art)).collect();
        let mut moved = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("Align");
            for (label, axis, edge) in [("Left", 0, Edge::Start), ("Centre", 0, Edge::Middle), ("Right", 0, Edge::End), ("Top", 1, Edge::Start), ("Middle", 1, Edge::Middle), ("Bottom", 1, Edge::End)] {
                if ui.small_button(label).clicked() { moved = Some(guides::align(&arts, axis, edge)); }
            }
            let enough = picked.len() >= 3;
            if ui.add_enabled(enough, egui::Button::new("Distribute across").small()).on_disabled_hover_text("Select three layers or more.").clicked() { moved = Some(guides::distribute(&arts, 0)); }
            if ui.add_enabled(enough, egui::Button::new("Distribute down").small()).on_disabled_hover_text("Select three layers or more.").clicked() { moved = Some(guides::distribute(&arts, 1)); }
        });
        let Some(moved) = moved else { return false };
        for (index, art) in moved {
            if let Some(layer) = picked.iter().find(|layer| layer.index == index && layer.art != art) { actions.push(Action::EditorLayer(index, layer.box_at(art))); }
        }
        true
    }

    /// Check all widths: the button, and each problem found, which shows
    /// its first width and selects its layers when clicked.
    fn width_check(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Check all widths").on_hover_text("Look at this Screen at top widths from the console’s 5:3 to 32:9 for overlapping Controls and layers off the screen.").clicked() {
                actions.push(Action::CheckWidths);
            }
            if let Some(problems) = &self.width_problems {
                ui.label(if problems.is_empty() { "No problems at any width.".to_owned() } else { format!("{} problems", problems.len()) });
            }
        });
        let mut picked = None;
        if let Some(problems) = &self.width_problems {
            for problem in problems {
                if ui.link(problem.describe()).on_hover_text("Preview its first width and select its layers.").clicked() {
                    picked = Some((problem.widths[0], problem.layers.iter().map(|&(index, _)| index).collect::<Vec<_>>()));
                }
            }
        }
        if let Some((width, layers)) = picked {
            self.preview_size = Some(width.into());
            self.editor_layer = layers.first().copied();
            self.editor_group = layers;
        }
    }

    /// the layer list with this editor's selection and folder state.
    fn editor_layer_list(
        &mut self,
        ui: &mut egui::Ui,
        layers: &[(String, [f32; 4])],
        visibility: &[bool],
        folders: &mut Vec<EditorFolder>,
        actions: &mut Vec<Action>,
    ) -> LayerListResponse {
        let can_undo = !self.editor_undo.is_empty();
        let can_redo = !self.editor_redo.is_empty();
        let mut names = self.screen_names();
        let screens = [self.editor_screen, self.folder_screen()];
        let list = layer_list(ui, layers, visibility, &self.editor_layer_rules, &self.editor_order, &mut self.editor_layer, &mut self.editor_group, folders, &mut names, screens, &mut self.editor_renaming, &mut self.editor_naming, [can_undo, can_redo], actions);
        self.keep_names(names);
        if !self.editor_missing.is_empty() {
            ui.separator();
            ui.label(RichText::new("Missing").strong()).on_hover_text("Saved layers this port no longer has. They stay in menu-layout.toml and apply to nothing.");
            for key in &self.editor_missing {
                ui.label(RichText::new(key).small().color(look::SOFT));
            }
        }
        list
    }

    /// keep this frame's folders, then step back or forward through the
    /// edits, or remember how the Screen was before an edit made now.
    /// `before` is the Screen as this frame found it, before its actions.
    fn editor_history(&mut self, before: EditorSnapshot, folders: Vec<EditorFolder>, edited: bool, undo: bool, redo: bool, actions: &mut Vec<Action>) {
        let edited = edited || unfolded(&folders) != before.folders || self.screen_names() != before.names;
        if undo || redo {
            // this frame's own edits give way to the step
            let (from, to) = if undo { (&mut self.editor_undo, &mut self.editor_redo) } else { (&mut self.editor_redo, &mut self.editor_undo) };
            // a snapshot like the Screen now (a drag that never moved) is no step
            while let Some(snapshot) = from.pop() {
                if snapshot == before { continue; }
                to.push(before.clone());
                // a layer whose rule changed gets its rule back, which puts
                // its box back too; any other its box
                // a Board first, so the rule given back is read inside it
                if snapshot.parents.len() == before.parents.len() {
                    for (index, (&was, &is)) in snapshot.parents.iter().zip(&before.parents).enumerate() {
                        if was != is { actions.push(Action::EditorLayerParent(index, was)); }
                    }
                }
                let ruled = |index: usize| snapshot.rules.get(index) != before.rules.get(index) && snapshot.rules.len() == before.rules.len();
                for index in (0..snapshot.rules.len()).filter(|&index| ruled(index)) {
                    actions.push(Action::EditorLayerRule(index, snapshot.rules[index]));
                }
                for (index, (&was, &is)) in snapshot.layers.iter().zip(&before.layers).enumerate() {
                    if was != is && !ruled(index) { actions.push(Action::EditorLayer(index, was)); }
                }
                for (index, (&was, &is)) in snapshot.visibility.iter().zip(&before.visibility).enumerate() {
                    if was != is { actions.push(Action::EditorLayerVisible(index, was)); }
                }
                if snapshot.order != before.order { actions.push(Action::EditorLayerOrder(snapshot.order.clone())); }
                if snapshot.margin != before.margin { self.keep_margin(snapshot.margin); }
                self.keep_folders(folded_as(snapshot.folders, &folders));
                self.keep_names(snapshot.names);
                return;
            }
            self.keep_folders(folded_as(before.folders, &folders));
            self.keep_names(before.names);
            return;
        }
        if edited && self.editor_undo.last() != Some(&before) {
            self.editor_undo.push(before);
            if self.editor_undo.len() > UNDO_DEPTH { self.editor_undo.remove(0); }
            self.editor_redo.clear();
        }
        self.keep_folders(folders);
    }

    /// the names given to this Screen's layers.
    fn screen_names(&self) -> Vec<EditorName> {
        let Some(screen) = self.editor_screen else { return Vec::new() };
        self.editor_names.iter().filter(|name| name.screen == screen).cloned().collect()
    }

    /// the name given to a layer of this Screen, if any.
    fn layer_name(&self, index: usize) -> Option<&str> {
        let screen = self.editor_screen?;
        self.editor_names.iter().find(|name| name.screen == screen && name.part == index).map(|name| name.name.as_str())
    }

    /// this Screen's names in place of the ones kept for it.
    fn keep_names(&mut self, names: Vec<EditorName>) {
        let Some(screen) = self.editor_screen else { return };
        self.editor_names.retain(|name| name.screen != screen);
        self.editor_names.extend(names);
    }

    /// the index the edited Screen's folders are kept under, a Rust-placed
    /// Screen's too (`layout_file::folder_screen`).
    fn folder_screen(&self) -> Option<usize> {
        self.editor_screen.or(self.editor_ruled)
    }

    /// this Screen's folders in place of the ones kept for it.
    fn keep_folders(&mut self, mut folders: Vec<EditorFolder>) {
        let Some(screen) = self.folder_screen() else { return };
        // a frame with fewer layers, as while the Screen loads, saw only
        // part of a folder: the parts past them come back with the layers
        let count = self.editor_layer_count;
        let kept: Vec<EditorFolder> = self.editor_folders.iter().filter(|folder| folder.screen == screen).cloned().collect();
        for (at, old) in kept.iter().enumerate() {
            let away: Vec<usize> = old.parts.iter().copied().filter(|&part| part >= count).collect();
            if away.is_empty() { continue; }
            let same = folders.iter().position(|folder| folder.name == old.name)
                .or_else(|| folders.iter().position(|folder| folder.parts.iter().any(|part| old.parts.contains(part))));
            match same {
                Some(same) => {
                    for part in away {
                        if !folders.iter().any(|folder| folder.parts.contains(&part)) { folders[same].parts.push(part); }
                    }
                }
                None if away.len() == old.parts.len() => folders.insert(at.min(folders.len()), old.clone()),
                None => {}
            }
        }
        self.editor_folders.retain(|folder| folder.screen != screen);
        self.editor_folders.extend(folders);
        if self.editor_renaming.is_some_and(|folder| folder >= self.editor_folders.iter().filter(|folder| folder.screen == screen).count()) {
            self.editor_renaming = None;
        }
    }
}

/// each layer's name and whether it is drawn, with a Visible checkbox that
/// hides it and keeps it listed for showing again. Ctrl or Shift on a name
/// adds it to the selection or takes it out. Layers can be put in folders
/// (`folder_screen`), and on a Scripted Menu (`screen`) renamed: a folder lists its layers under it where its first
/// one would be, selects them all, shows or hides them all, and, linked,
/// keeps them selected together. Undo and Redo step through the edits.
#[allow(clippy::too_many_arguments)]
fn layer_list(
    ui: &mut egui::Ui,
    layers: &[(String, [f32; 4])],
    visibility: &[bool],
    rules: &[String],
    stacking: &[usize],
    selected: &mut Option<usize>,
    group: &mut Vec<usize>,
    folders: &mut Vec<EditorFolder>,
    names: &mut Vec<EditorName>,
    [screen, folder_screen]: [Option<usize>; 2],
    renaming: &mut Option<usize>,
    naming: &mut Option<(usize, String)>,
    [can_undo, can_redo]: [bool; 2],
    actions: &mut Vec<Action>,
) -> LayerListResponse {
    let mut response = LayerListResponse::default();
    if layers.is_empty() { return response; }
    // listed front to back, as the game stacks them, when it can be
    // rearranged; otherwise by index
    let can_order = stacking.len() == layers.len();
    let order: Vec<usize> = if can_order { stacking.to_vec() } else { (0..layers.len()).collect() };
    let place = |index: usize| order.iter().position(|&layer| layer == index).unwrap_or(index);
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Layers").strong());
        response.undo = ui.add_enabled(can_undo, egui::Button::new("Undo").small()).on_hover_text("Step back one edit (Ctrl+Z).").clicked();
        response.redo = ui.add_enabled(can_redo, egui::Button::new("Redo").small()).on_hover_text("Step forward again (Ctrl+Shift+Z or Ctrl+Y).").clicked();
        if can_order && ui.small_button("Game order").on_hover_text("Put the layers back in the game's own stacking.").clicked() {
            actions.push(Action::EditorLayerOrder(Vec::new()));
            response.edited = true;
        }
        if let Some(screen) = folder_screen {
            let new = ui.add_enabled(!group.is_empty(), egui::Button::new("New folder").small())
                .on_hover_text("Put the selected layers in a new folder.");
            response.new_folder = Some(new.clone());
            if new.clicked() {
                let mut parts = group.clone();
                parts.sort_unstable();
                for folder in folders.iter_mut() { folder.parts.retain(|part| !parts.contains(part)); }
                folders.retain(|folder| !folder.parts.is_empty());
                let name = (1..).map(|number| format!("Folder {number}")).find(|name| !folders.iter().any(|folder| &folder.name == name)).unwrap_or_default();
                folders.push(EditorFolder { screen, name, parts, linked: false, collapsed: false });
            }
        }
    });
    ui.label(RichText::new("Ctrl or Shift selects several to move or scale together. A linked folder's layers always move together.").small().weak());
    ui.label(RichText::new("Drag a corner with Shift to stretch, Ctrl to resize from the center, or both.").small().weak());
    if screen.is_some() {
        ui.label(RichText::new("Double-click a layer to rename it; an empty name gives back the one it had.").small().weak());
    }
    // a layer's name as listed: the one it was given, else the port's
    let label = |names: &[EditorName], index: usize| names.iter().find(|name| name.part == index).map_or_else(|| layers[index].0.clone(), |name| name.name.clone());
    // the words written for a layer, once its name field lets go
    let mut named = None;
    if can_order {
        ui.label(RichText::new("The top of the list is in front. Drag \u{2630} to restack; Ctrl+] and Ctrl+[ step the selection forward and back, with Shift to the front or back.").small().weak());
        if !group.is_empty() && !ui.ctx().text_edit_focused() {
            let step = ui.input_mut(|input| {
                let shortcut = |modifiers, key| egui::KeyboardShortcut::new(modifiers, key);
                let both = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
                // Shift first: a plain Ctrl shortcut also matches Ctrl+Shift
                if input.consume_shortcut(&shortcut(both, egui::Key::CloseBracket)) { Some(Restack::Front) }
                else if input.consume_shortcut(&shortcut(both, egui::Key::OpenBracket)) { Some(Restack::Back) }
                else if input.consume_shortcut(&shortcut(egui::Modifiers::COMMAND, egui::Key::CloseBracket)) { Some(Restack::Forward) }
                else if input.consume_shortcut(&shortcut(egui::Modifiers::COMMAND, egui::Key::OpenBracket)) { Some(Restack::Backward) }
                else { None }
            });
            if let Some(step) = step {
                let restacked = restack(&order, group, step);
                if restacked != order {
                    actions.push(Action::EditorLayerOrder(restacked));
                    response.edited = true;
                }
            }
        }
    }
    let adding = ui.input(|input| input.modifiers.command || input.modifiers.shift);
    let shown = |index: usize| visibility.get(index).copied().unwrap_or(true);
    let mut boxes: Vec<Option<egui::Response>> = vec![None; layers.len()];
    let mut listed = vec![false; folders.len()];
    // what a folder's buttons asked for, done after the list is drawn
    let (mut take_out, mut ungroup, mut add_to) = (None, None, None);
    // a layer dropped on a row: which, onto which, and whether below it
    let mut dropped = None;
    for &index in &order {
        let Some(at) = folders.iter().position(|folder| folder.parts.contains(&index)) else {
            let (_, row, done) = layer_row(ui, index, &label(names, index), &layers[index].0, rules.get(index).map(String::as_str), shown(index), false, can_order, adding, screen.is_some(), naming, selected, group, actions, &mut boxes, &mut response.edited);
            if done { named = naming.take(); }
            dropped = dropped.or(drop_on(ui, &row, index));
            continue;
        };
        if listed[at] { continue; }
        listed[at] = true;
        let mut members = folders[at].parts.clone();
        members.sort_by_key(|&member| place(member));
        ui.horizontal(|ui| {
            let folder = &mut folders[at];
            let arrow = if folder.collapsed { "\u{25B6}" } else { "\u{25BC}" };
            if ui.small_button(arrow).on_hover_text(if folder.collapsed { "Show this folder's layers." } else { "Fold this folder's layers away." }).clicked() {
                folder.collapsed = !folder.collapsed;
            }
            let all_shown = members.iter().all(|&member| shown(member));
            let mut show = all_shown;
            if ui.checkbox(&mut show, "").on_hover_text("Draw and use every layer in this folder.").changed() {
                for &member in members.iter().filter(|&&member| shown(member) != show) {
                    actions.push(Action::EditorLayerVisible(member, show));
                }
                *group = members.clone();
                *selected = members.first().copied();
                response.edited = true;
            }
            if *renaming == Some(at) {
                let edit = ui.add(egui::TextEdit::singleline(&mut folder.name).desired_width(120.0));
                if edit.lost_focus() {
                    *renaming = None;
                    if folder.name.trim().is_empty() { folder.name = "Folder".to_owned(); }
                } else if !edit.has_focus() {
                    edit.request_focus();
                }
            } else {
                let picked = members.iter().all(|member| group.contains(member));
                let name = ui.selectable_label(picked, RichText::new(&folder.name).strong())
                    .on_hover_text("Click to select this folder's layers; double-click to rename it.");
                if name.double_clicked() {
                    *renaming = Some(at);
                } else if name.clicked() {
                    if adding && picked {
                        group.retain(|member| !members.contains(member));
                        *selected = group.last().copied();
                    } else {
                        if !adding { group.clear(); }
                        for &member in &members {
                            if !group.contains(&member) { group.push(member); }
                        }
                        *selected = members.first().copied();
                    }
                }
            }
            ui.checkbox(&mut folder.linked, "Linked")
                .on_hover_text("Picking any layer in this folder picks them all, so they move and scale together.");
            let outside = group.iter().any(|member| !members.contains(member));
            if ui.add_enabled(outside, egui::Button::new("Add").small()).on_hover_text("Move the selected layers into this folder.").clicked() {
                add_to = Some(at);
            }
            if ui.small_button("Ungroup").on_hover_text("Remove the folder and keep its layers.").clicked() {
                ungroup = Some(at);
            }
        });
        if !folders[at].collapsed {
            for &member in &members {
                let (out, row, done) = layer_row(ui, member, &label(names, member), &layers[member].0, rules.get(member).map(String::as_str), shown(member), true, can_order, adding, screen.is_some(), naming, selected, group, actions, &mut boxes, &mut response.edited);
                if out { take_out = Some(member); }
                if done { named = naming.take(); }
                dropped = dropped.or(drop_on(ui, &row, member));
            }
        }
    }
    if let (Some((index, written)), Some(screen)) = (named, screen) {
        // an empty name, or the port's own, gives the layer back its own
        let written = written.trim();
        names.retain(|name| name.part != index);
        if !written.is_empty() && written != layers[index].0 {
            names.push(EditorName { screen, part: index, name: written.to_owned() });
        }
    }
    if let Some((moving, onto, below)) = dropped {
        // a selected layer takes the whole selection with it
        let moving = if group.contains(&moving) { group.clone() } else { vec![moving] };
        let restacked = restack(&order, &moving, Restack::Onto(onto, below));
        if restacked != order {
            actions.push(Action::EditorLayerOrder(restacked));
            response.edited = true;
        }
    }
    if let Some(at) = add_to {
        let joining: Vec<usize> = group.clone();
        for folder in folders.iter_mut() { folder.parts.retain(|part| !joining.contains(part)); }
        for part in joining {
            if !folders[at].parts.contains(&part) { folders[at].parts.push(part); }
        }
    }
    if let Some(member) = take_out {
        for folder in folders.iter_mut() { folder.parts.retain(|&part| part != member); }
    }
    if let Some(at) = ungroup {
        folders.remove(at);
        *renaming = None;
    }
    if add_to.is_some() || take_out.is_some() {
        // a folder left empty goes; folders after it move up a place
        let before = folders.len();
        folders.retain(|folder| !folder.parts.is_empty());
        if folders.len() != before { *renaming = None; }
    }
    response.boxes = boxes.into_iter().flatten().collect();
    response
}

/// one layer's row: its Visible checkbox and its name, and, in a folder,
/// indented with a button taking it out, which returns true when pressed.
#[allow(clippy::too_many_arguments)]
fn layer_row(
    ui: &mut egui::Ui,
    index: usize,
    name: &str,
    original: &str,
    rule: Option<&str>,
    visible: bool,
    nested: bool,
    draggable: bool,
    adding: bool,
    nameable: bool,
    naming: &mut Option<(usize, String)>,
    selected: &mut Option<usize>,
    group: &mut Vec<usize>,
    actions: &mut Vec<Action>,
    boxes: &mut [Option<egui::Response>],
    edited: &mut bool,
) -> (bool, egui::Response, bool) {
    let mut take_out = false;
    let mut done = false;
    let row = ui.horizontal(|ui| {
        if nested { ui.add_space(18.0); }
        if draggable {
            ui.dnd_drag_source(egui::Id::new(("editor layer", index)), index, |ui| ui.label("\u{2630}"))
                .response.on_hover_text("Drag onto another layer to draw in front of it (upper half) or behind it (lower half).");
        }
        let mut visible = visible;
        let response = ui.checkbox(&mut visible, "").on_hover_text("Draw and use this layer in the game.");
        if response.changed() {
            // the toggled layer is the one the editor is about now, so
            // it can be shown again or checked on the canvas deliberately.
            *selected = Some(index);
            *group = vec![index];
            actions.push(Action::EditorLayerVisible(index, visible));
            *edited = true;
        }
        boxes[index] = Some(response);
        if let Some((_, written)) = naming.as_mut().filter(|(layer, _)| *layer == index) {
            let edit = ui.add(egui::TextEdit::singleline(written).desired_width(160.0));
            if edit.lost_focus() {
                done = true;
            } else if !edit.has_focus() {
                edit.request_focus();
            }
            return;
        }
        let label = ui.selectable_label(group.contains(&index), name);
        let label = if name != original { label.on_hover_text(format!("{original}. Double-click to rename.")) } else if nameable { label.on_hover_text("Double-click to rename.") } else { label };
        if nameable && label.double_clicked() {
            *naming = Some((index, name.to_owned()));
        } else if label.clicked() {
            if !adding {
                *group = vec![index];
                *selected = Some(index);
            } else if group.contains(&index) {
                group.retain(|&member| member != index);
                *selected = group.last().copied();
            } else {
                group.push(index);
                *selected = Some(index);
            }
        }
        if let Some(rule) = rule {
            ui.label(RichText::new(rule).small().color(look::SOFT)).on_hover_text("Role · Anchor");
        }
        if nested && ui.small_button("Take out").on_hover_text("Take this layer out of its folder.").clicked() {
            take_out = true;
        }
    });
    (take_out, row.response, done)
}

/// a layer dragged over a row: a line where it would go, and on release
/// the dragged layer, the row's, and whether it goes below (behind) it.
fn drop_on(ui: &egui::Ui, row: &egui::Response, index: usize) -> Option<(usize, usize, bool)> {
    let pointer = ui.ctx().pointer_interact_pos()?;
    let below = pointer.y > row.rect.center().y;
    if row.dnd_hover_payload::<usize>().is_some_and(|moving| *moving != index) {
        let y = if below { row.rect.bottom() } else { row.rect.top() };
        ui.painter().hline(row.rect.x_range(), y, egui::Stroke::new(2.0, egui::Color32::from_rgb(0, 220, 255)));
    }
    let moving = row.dnd_release_payload::<usize>()?;
    (*moving != index).then_some((*moving, index, below))
}

/// how the selection is restacked in a front-to-back layer list.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Restack {
    /// one place forward or back, past the next layer not selected
    Forward,
    Backward,
    /// to the very front or back, keeping the selection's own order
    Front,
    Back,
    /// just in front of a layer, or behind it when the flag is set
    Onto(usize, bool),
}

/// `order` (front to back) with `moving` restacked; the selection keeps
/// its own order.
fn restack(order: &[usize], moving: &[usize], how: Restack) -> Vec<usize> {
    let mut order = order.to_vec();
    let picked = |layer: &usize| moving.contains(layer);
    match how {
        Restack::Forward => for at in 1..order.len() {
            if picked(&order[at]) && !picked(&order[at - 1]) { order.swap(at - 1, at); }
        },
        Restack::Backward => for at in (0..order.len().saturating_sub(1)).rev() {
            if picked(&order[at]) && !picked(&order[at + 1]) { order.swap(at, at + 1); }
        },
        Restack::Front | Restack::Back | Restack::Onto(..) => {
            let (chosen, mut rest): (Vec<usize>, Vec<usize>) = order.iter().partition(|layer| picked(layer));
            let at = match how {
                Restack::Front => 0,
                Restack::Back => rest.len(),
                Restack::Onto(onto, below) => match rest.iter().position(|&layer| layer == onto) {
                    Some(at) => at + usize::from(below),
                    None => return order,
                },
                _ => unreachable!(),
            };
            rest.splice(at..at, chosen);
            order = rest;
        }
    }
    order
}

/// whether a number field's edit began this frame: a drag starting, or a
/// typed or stepped change.
fn starts_edit(response: &egui::Response) -> bool {
    response.drag_started() || (response.changed() && !response.dragged())
}

/// how near a guide catches a dragged layer, in screen points.
const SNAP_DISTANCE: f32 = 4.0;

/// `rule` with the Anchor the window's guides that caught it give: its
/// left, middle or right on that axis, unless it spans there. None when no
/// window guide caught it.
pub(crate) fn anchor_from_guides(rule: LayerRule, caught: &[guides::Guide]) -> Option<LayerRule> {
    use guides::Edge;
    let mut anchor = rule.anchor;
    let mut changed = false;
    for guide in caught {
        let Some(edge) = guide.window else { continue };
        let spans_across = anchor.h == Horizontal::Span || matches!(rule.scale, ScaleMode::Stretch | ScaleMode::Tile { .. });
        if guide.axis == 0 && !spans_across {
            anchor.h = match edge { Edge::Start => Horizontal::Left, Edge::Middle => Horizontal::Centre, Edge::End => Horizontal::Right };
            changed = true;
        }
        if guide.axis == 1 && anchor.v != Vertical::Span {
            anchor.v = match edge { Edge::Start => Vertical::Top, Edge::Middle => Vertical::Middle, Edge::End => Vertical::Bottom };
            changed = true;
        }
    }
    changed.then_some(LayerRule { anchor, ..rule })
}

/// Recompute from the press so modifiers can change during a corner drag.
fn dragged(start: &[(usize, [f32; 4])], by: [f32; 2], resizing: bool, keys: egui::Modifiers) -> Vec<(usize, [f32; 4])> {
    if !resizing {
        return start.iter().map(|&(index, to)| (index, [to[0] + by[0], to[1] + by[1], to[2], to[3]])).collect();
    }
    let Some(&(_, first)) = start.first() else { return Vec::new() };
    let bounds = start.iter().fold(first, |b, &(_, to)| {
        let (x, y) = (b[0].min(to[0]), b[1].min(to[1]));
        [x, y, (b[0] + b[2]).max(to[0] + to[2]) - x, (b[1] + b[3]).max(to[1] + to[3]) - y]
    });
    let (width, height) = (bounds[2].max(1.0), bounds[3].max(1.0));
    // the axis the pointer moved further along, for its size, sets the scale
    let factor = if keys.ctrl { 2.0 } else { 1.0 };
    let across = 1.0 + factor * by[0] / width;
    let down = 1.0 + factor * by[1] / height;
    // no layer shrinks below one unit on either side
    let least = |axis: usize| start.iter().fold(0.0f32, |min, &(_, to)| min.max(1.0 / to[axis].max(1.0)));
    let (sx, sy) = if keys.shift {
        (across.max(least(2)), down.max(least(3)))
    } else {
        let scale = if (across - 1.0).abs() >= (down - 1.0).abs() { across } else { down };
        let scale = scale.max(least(2)).max(least(3));
        (scale, scale)
    };
    let mut x = bounds[0];
    let mut y = bounds[1];
    if keys.ctrl {
        x += width * 0.5;
        y += height * 0.5;
    }
    start.iter().map(|&(index, to)| (index, [
        x + (to[0] - x) * sx,
        y + (to[1] - y) * sy,
        to[2] * sx,
        to[3] * sy,
    ])).collect()
}

const NAVIGATION_DIRECTIONS: [(NavigationDirection, &str); 4] = [
    (NavigationDirection::Up, "Up"),
    (NavigationDirection::Down, "Down"),
    (NavigationDirection::Left, "Left"),
    (NavigationDirection::Right, "Right"),
];

/// the widgets the navigation section drew, for the interaction test to
/// press them as a player would.
#[derive(Default)]
pub(super) struct NavigationEditorResponse {
    /// each direction's combo box button, in Up Down Left Right order.
    #[cfg(test)]
    directions: Vec<(NavigationDirection, egui::Response)>,
    /// the open combo's options, as the value each would pick.
    #[cfg(test)]
    options: Vec<(Option<usize>, egui::Response)>,
    /// each layer's Visible checkbox, in the layer list's order.
    #[cfg(test)]
    visibility: Vec<egui::Response>,
    /// the Open texture button.
    #[cfg(test)]
    open_texture: Option<egui::Response>,
    /// the New folder button.
    #[cfg(test)]
    new_folder: Option<egui::Response>,
}

/// the selected Control's explicit Up, Down, Left and Right links, each
/// either the game's native behavior or another active Control.
fn navigation_editor(
    ui: &mut egui::Ui,
    layers: &[(String, [f32; 4])],
    controls: &[(usize, [Option<usize>; 4])],
    directions: [bool; 4],
    selected: Option<usize>,
    actions: &mut Vec<Action>,
) -> NavigationEditorResponse {
    #[cfg(test)]
    let mut drawn = NavigationEditorResponse::default();
    #[cfg(not(test))]
    let drawn = NavigationEditorResponse::default();
    ui.separator();
    ui.label(RichText::new("Navigation").strong());
    let Some(selected) = selected.filter(|index| *index < layers.len()) else {
        ui.label(RichText::new("Select a Control on the canvas to set its Up, Down, Left and Right links.").weak());
        return drawn;
    };
    let Some((_, destinations)) = controls.iter().find(|(index, _)| *index == selected) else {
        ui.label(
            RichText::new("This layer has no editable native navigation binding. Select an active Control; background layers and inactive Controls retain native navigation.")
                .weak(),
        );
        return drawn;
    };
    ui.label(RichText::new(layers[selected].0.clone()).small().weak());
    for (slot, (direction, label)) in NAVIGATION_DIRECTIONS.iter().enumerate() {
        if !directions[slot] {
            ui.label(RichText::new(format!("{label}: native direction unavailable")).small().weak());
            continue;
        }
        let current = destinations[slot];
        let mut destination = current;
        let text = match current {
            None => "Native default".to_owned(),
            Some(to) if to == selected => "Stay on this Control (self-link)".to_owned(),
            Some(to) => layers.get(to).map_or_else(|| format!("Control #{to}"), |(name, _)| name.clone()),
        };
        #[cfg(test)]
        let mut options = Vec::new();
        let combo = ui.horizontal(|ui| {
            ui.label(*label);
            egui::ComboBox::from_id_salt(("editor_navigation", selected, slot))
                .width(190.0)
                .selected_text(text)
                .show_ui(ui, |ui| {
                    #[cfg(test)]
                    options.push((None, ui.selectable_value(&mut destination, None, "Native default")));
                    #[cfg(not(test))]
                    ui.selectable_value(&mut destination, None, "Native default");
                    for (index, (name, _)) in layers.iter().enumerate() {
                        if !controls.iter().any(|(control, _)| *control == index) {
                            continue;
                        }
                        let text = if index == selected { "Stay on this Control (self-link)".to_owned() } else { name.clone() };
                        #[cfg(test)]
                        options.push((Some(index), ui.selectable_value(&mut destination, Some(index), text)));
                        #[cfg(not(test))]
                        ui.selectable_value(&mut destination, Some(index), text);
                    }
                })
        });
        #[cfg(test)]
        {
            drawn.directions.push((*direction, combo.inner.response));
            drawn.options.extend(options);
        }
        #[cfg(not(test))]
        let _ = combo;
        if destination != current {
            actions.push(Action::EditorNavigationLink(selected, *direction, destination));
        }
    }
    ui.label(
        RichText::new(
            "Links are explicit and replace only that direction; Native default follows the game's own behavior. Moving or resizing layers does not rewrite them. F2 closes the editor to test the game's keyboard, D-pad, stick and A.",
        )
        .weak()
        .small(),
    );
    drawn
}

fn export_layers(layers: &[(String, [f32; 4])], visibility: &[bool]) -> std::io::Result<()> {
    let mut text = String::from("// Scripted Menu layers: name, target x y width height on the top screen, visible.\n[\n");
    for (index, (name, to)) in layers.iter().enumerate() {
        let visible = visibility.get(index).copied().unwrap_or(true);
        text.push_str(&format!("    ({name:?}, {:?}, {visible}),\n", to));
    }
    text.push_str("]\n\n// Change request\n");
    for (index, (name, to)) in layers.iter().enumerate() {
        if visibility.get(index).copied().unwrap_or(true) {
            text.push_str(&format!("Move the {name} layer: target now {:?}.\n", to));
        } else {
            text.push_str(&format!("Hide the {name} layer: it stays in the editor list to show again.\n"));
        }
    }
    text.push_str("Acceptance: on a Scripted Menu capture the named layers sit at the exported boxes, hit-testing follows the same boxes, and hidden layers are neither drawn nor hit.\n");
    std::fs::write("editor-layers-export.txt", text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the layout editor driven through the egui frames and pointer events
    /// the app feeds it, with each frame's moves applied the way `act` does.
    struct Editor {
        ctx: egui::Context,
        menus: Menus,
        layers: Vec<(String, [f32; 4])>,
        visibility: Vec<bool>,
        canvas: [f32; 4],
        screen: egui::Rect,
        controls: Vec<(usize, [Option<usize>; 4])>,
        drawn: NavigationEditorResponse,
        time: f64,
        /// the keys held, as Ctrl adding to the selection.
        modifiers: egui::Modifiers,
    }

    fn layer(name: &str, to: [f32; 4]) -> (String, [f32; 4]) {
        (name.to_owned(), to)
    }

    fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::default() }
    }

    /// the move an editor frame asked for, if it asked for one.
    fn editor_move(actions: &[Action]) -> Option<(usize, [f32; 4])> {
        actions.iter().find_map(|action| match action {
            Action::EditorLayer(index, to) => Some((*index, *to)),
            _ => None,
        })
    }

    #[test]
    fn reanchoring_the_selection_keeps_each_layers_box_and_rule() {
        let layers = vec![layer("Solo", [12.0, 80.0, 90.0, 50.0]), layer("Title", [20.0, 12.0, 180.0, 50.0])];
        let mut editor = Editor::new(layers.clone(), [500.0, 0.0, 400.0, 240.0]);
        let solo = LayerRule::seated(Role::Control, layers[0].1, 400.0);
        let title = LayerRule::seated(Role::Information, layers[1].1, 400.0);
        editor.menus.editor_effective = vec![Some(solo), Some(title)];
        editor.menus.editor_group = vec![0, 1];
        let centred_solo = LayerRule { anchor: Anchor { h: Horizontal::Centre, ..solo.anchor }, ..solo };
        let centred_title = LayerRule { anchor: Anchor { h: Horizontal::Centre, ..title.anchor }, ..title };
        let mut actions = Vec::new();
        editor.menus.edit_selection_anchor(0, solo, Some((Horizontal::Centre, true)), None, &layers, &mut actions);
        assert_eq!(actions, vec![
            Action::EditorLayerRule(0, Some(centred_solo)),
            Action::EditorLayer(0, layers[0].1),
            Action::EditorLayerRule(1, Some(centred_title)),
            Action::EditorLayer(1, layers[1].1),
        ]);

        // A mixed selection can use the Anchor the active Layer already has.
        editor.menus.editor_effective[0] = Some(centred_solo);
        actions.clear();
        editor.menus.edit_selection_anchor(0, centred_solo, Some((Horizontal::Centre, true)), None, &layers, &mut actions);
        assert_eq!(actions, vec![
            Action::EditorLayerRule(1, Some(centred_title)),
            Action::EditorLayer(1, layers[1].1),
        ]);
    }

    impl Editor {
        fn new(layers: Vec<(String, [f32; 4])>, canvas: [f32; 4]) -> Self {
            Self::on(layers, canvas, egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 600.0)))
        }

        fn on(layers: Vec<(String, [f32; 4])>, canvas: [f32; 4], screen: egui::Rect) -> Self {
            let visibility = vec![true; layers.len()];
            let mut editor = Editor {
                ctx: egui::Context::default(),
                menus: Menus { editor_open: true, ..Menus::default() },
                layers,
                visibility,
                canvas,
                screen,
                controls: Vec::new(),
                drawn: NavigationEditorResponse::default(),
                time: 0.0,
                modifiers: egui::Modifiers::default(),
            };
            // egui hit-tests against the frame before the pointer arrives
            editor.frame(Vec::new());
            editor.frame(Vec::new());
            editor
        }

        /// the canvas point that a layer box coordinate lands on.
        fn point(&self, x: f32, y: f32) -> egui::Pos2 {
            egui::pos2(self.canvas[0] + x, self.canvas[1] + y)
        }

        /// the middle of the words `text` as the panel draws them.
        fn text_at(&mut self, text: &str) -> egui::Pos2 {
            fn find(shape: &egui::Shape, text: &str) -> Option<egui::Pos2> {
                match shape {
                    egui::Shape::Text(drawn) if drawn.galley.text() == text => Some(drawn.visual_bounding_rect().center()),
                    egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, text)),
                    _ => None,
                }
            }
            let input = egui::RawInput { screen_rect: Some(self.screen), time: Some(self.time), ..Default::default() };
            self.time += 1.0 / 60.0;
            let view = EditorView { layers: self.layers.clone(), visibility: self.visibility.clone(), navigation_controls: self.controls.clone(), ..EditorView::default() };
            let (menus, canvas) = (&mut self.menus, self.canvas);
            let output = self.ctx.run_ui(input, |ui| { menus.layout_editor(ui.ctx(), &view, Some(canvas), true, &mut Vec::new()); });
            let at = output.shapes.iter().find_map(|clipped| find(&clipped.shape, text));
            output.drop_without_applying_deltas();
            at.unwrap_or_else(|| panic!("{text} is not drawn"))
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> Vec<Action> {
            let events = std::iter::once(egui::Event::ModifiersChanged(self.modifiers)).chain(events).collect();
            let input = egui::RawInput { screen_rect: Some(self.screen), time: Some(self.time), events, ..Default::default() };
            self.time += 1.0 / 60.0;
            let mut actions = Vec::new();
            let menus = &mut self.menus;
            let view = EditorView { layers: self.layers.clone(), visibility: self.visibility.clone(), navigation_controls: self.controls.clone(), ..EditorView::default() };
            let canvas = self.canvas;
            let mut drawn = NavigationEditorResponse::default();
            self.ctx
                .run_ui(input, |ui| {
                    drawn = menus.layout_editor(ui.ctx(), &view, Some(canvas), true, &mut actions);
                })
                .drop_without_applying_deltas();
            self.drawn = drawn;
            for action in &actions {
                match action {
                    Action::EditorLayer(index, to) => {
                        if let Some(layer) = self.layers.get_mut(*index) {
                            layer.1 = *to;
                        }
                    }
                    Action::EditorLayerVisible(index, visible) => {
                        if let Some(shown) = self.visibility.get_mut(*index) {
                            *shown = *visible;
                        }
                    }
                    Action::EditorLayerOrder(order) => {
                        self.menus.editor_order = if order.is_empty() { (0..self.layers.len()).rev().collect() } else { order.clone() };
                    }
                    _ => {}
                }
            }
            actions
        }

        fn click(&mut self, pos: egui::Pos2) -> Vec<Action> {
            let mut actions = self.frame(vec![egui::Event::PointerMoved(pos)]);
            actions.extend(self.frame(vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)]));
            actions.extend(self.frame(vec![pointer_button(pos, false)]));
            actions
        }

        fn press(&mut self, pos: egui::Pos2) {
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.frame(vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)]);
        }

        /// open a direction's dropdown, as a click on its button does.
        fn click_combo(&mut self, slot: usize) -> Vec<Action> {
            self.frame(Vec::new());
            let rect = self.drawn.directions.get(slot).expect("the direction's combo box").1.rect;
            let actions = self.click(rect.center());
            if self.drawn.options.is_empty() {
                self.frame(Vec::new());
            }
            assert!(!self.drawn.options.is_empty(), "the combo box's menu did not open");
            actions
        }

        /// pick an option from the dropdown open in the last frame.
        fn click_option(&mut self, value: Option<usize>) -> Vec<Action> {
            self.frame(Vec::new());
            let rect = self
                .drawn
                .options
                .iter()
                .find(|(option, _)| *option == value)
                .expect("the option in the open menu")
                .1
                .rect;
            self.click(rect.center())
        }

        /// click a layer's Visible checkbox, as a player would.
        fn click_visibility(&mut self, index: usize) -> Vec<Action> {
            self.frame(Vec::new());
            let rect = self.drawn.visibility.get(index).expect("the layer's Visible checkbox").rect;
            self.click(rect.center())
        }

        /// apply the link actions the frame asked for, as `App::act` does.
        fn apply_links(&mut self, actions: &[Action]) {
            for action in actions {
                if let Action::EditorNavigationLink(from, direction, to) = action {
                    let slot = match *direction {
                        NavigationDirection::Up => 0,
                        NavigationDirection::Down => 1,
                        NavigationDirection::Left => 2,
                        NavigationDirection::Right => 3,
                    };
                    if let Some(entry) = self.controls.iter_mut().find(|(index, _)| *index == *from) {
                        entry.1[slot] = *to;
                    }
                }
            }
        }
    }

    #[test]
    fn cauldron_canvas_drag_updates_the_live_rule() {
        use zakuro_core::aim_mouse::{CauldronRole, Screen};
        let mut mouse = AimMouse::default();
        mouse.cauldron_on_top = true;
        mouse.show_screen(Screen::FiendsCauldron, 10);
        let mut editor = Editor::on(mouse.editor_layers(), [1000.0, 0.0, 400.0, 240.0], egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1600.0, 600.0)));
        // the hidden ring covers the picture: as in the app, it is not hit
        editor.visibility = mouse.editor_layer_visibility();
        editor.frame(Vec::new());
        editor.frame(Vec::new());
        assert!(editor.ctx.memory(|memory| memory.area_rect(egui::Id::new("menu_editor"))).is_some(), "the Cauldron is edited in the one Menu editor window");
        let before = editor.layers[0].1;
        let start = editor.point(before[0] + 20.0, before[1] + 20.0);
        // Alt: no smart guide catches it, so it moves by the pointer's distance
        editor.modifiers = egui::Modifiers::ALT;
        editor.press(start);
        let target = start + egui::vec2(25.0, 10.0);
        let actions = editor.frame(vec![egui::Event::PointerMoved(target)]);
        let (index, to) = editor_move(&actions).expect("dragging the picture moves it");
        assert_eq!(index, CauldronRole::PictureShading as usize);
        mouse.set_editor_layer(index, to);
        let after = mouse.editor_layers()[index].1;
        assert!((after[0] - before[0] - 25.0).abs() < 0.001);
        assert!((after[1] - before[1] - 10.0).abs() < 0.001);
        mouse.set_editor_layer_visible(4, false);
        assert!(!mouse.cauldron_rules().rule(CauldronRole::Back).visible);
        mouse.show_screen(Screen::Pause, 11);
        assert!(mouse.editor_layers().is_empty(), "Pause must not expose stale Cauldron layers");
        println!("Menu editor window opened on the Cauldron; live picture moved by (25, 10); Back hidden; Pause has no stale layers");
    }

    /// a press picks the layer under it, moving and resizing it by the
    /// distance from the press, and letting go ends the drag.
    #[test]
    fn dragging_moves_resizes_and_stops_for_the_layer_that_was_pressed() {
        let mut editor = Editor::new(
            vec![layer("left #0", [10.0, 10.0, 50.0, 20.0]), layer("right #1", [200.0, 10.0, 50.0, 20.0])],
            [500.0, 0.0, 400.0, 240.0],
        );
        let right = editor.point(210.0, 20.0);
        editor.click(right);
        println!("after clicking the right layer: selected {:?}", editor.menus.editor_layer);
        assert_eq!(editor.menus.editor_layer, Some(1));
        let start = editor.point(20.0, 20.0);
        editor.press(start);
        let target = editor.point(40.0, 20.0);
        let actions = editor.frame(vec![egui::Event::PointerMoved(target)]);
        println!("dragging the left layer {start:?} to {target:?} gave {actions:?}");
        assert_eq!(editor_move(&actions), Some((0, [30.0, 10.0, 50.0, 20.0])), "{actions:?}");
        assert_eq!(editor.menus.editor_layer, Some(0));
        // a still pointer asks for the same box, not the drag again
        let actions = editor.frame(Vec::new());
        println!("the drag held still gave {actions:?}");
        assert_eq!(editor_move(&actions), Some((0, [30.0, 10.0, 50.0, 20.0])), "a still pointer moved the layer: {actions:?}");
        // letting go ends it: moving the pointer afterwards moves nothing
        editor.frame(vec![pointer_button(target, false)]);
        let away = editor.point(120.0, 20.0);
        let actions = editor.frame(vec![egui::Event::PointerMoved(away)]);
        println!("after letting go and moving to {away:?}: {actions:?}");
        assert_eq!(editor_move(&actions), None, "the drag outlived the release: {actions:?}");
        // the bottom right corner resizes the layer instead of moving it,
        // evenly: the 50% taller drag wins over the 20% wider one
        let handle = editor.point(75.0, 25.0);
        editor.press(handle);
        let corner = editor.point(85.0, 35.0);
        let actions = editor.frame(vec![egui::Event::PointerMoved(corner)]);
        println!("resizing from {handle:?} to {corner:?} gave {actions:?}");
        assert_eq!(editor_move(&actions), Some((0, [30.0, 10.0, 75.0, 30.0])), "{actions:?}");
    }

    #[test]
    fn corner_resize_modifiers() {
        use egui::Modifiers;
        let start = [(0, [10., 20., 20., 10.]), (1, [30., 20., 20., 10.])];
        let resize = |keys| super::dragged(&start, [10., 0.], true, keys);
        assert_eq!(resize(Modifiers::SHIFT)[1].1, [35., 20., 25., 10.]);
        assert_eq!(resize(Modifiers::CTRL)[0].1, [0., 17.5, 30., 15.]);
        assert_eq!(resize(Modifiers::CTRL | Modifiers::SHIFT)[0].1, [0., 20., 30., 10.]);
    }

    /// Ctrl adds a layer to the selection; dragging any member moves them
    /// all, and a member's corner scales the group about its top left.
    #[test]
    fn a_ctrl_selection_moves_and_scales_together() {
        let mut editor = Editor::new(
            vec![layer("left #0", [10.0, 10.0, 50.0, 20.0]), layer("right #1", [100.0, 10.0, 50.0, 20.0]), layer("other #2", [10.0, 100.0, 50.0, 20.0])],
            [500.0, 0.0, 400.0, 240.0],
        );
        editor.click(editor.point(20.0, 20.0));
        editor.modifiers = egui::Modifiers::COMMAND;
        editor.click(editor.point(110.0, 20.0));
        editor.modifiers = egui::Modifiers::default();
        let moves = |actions: &[Action]| {
            let mut moves: Vec<_> = actions.iter().filter_map(|action| match action {
                Action::EditorLayer(index, to) => Some((*index, *to)),
                _ => None,
            }).collect();
            moves.sort_by_key(|(index, _)| *index);
            moves
        };
        let start = editor.point(20.0, 20.0);
        editor.press(start);
        let actions = editor.frame(vec![egui::Event::PointerMoved(editor.point(40.0, 20.0))]);
        assert_eq!(moves(&actions), vec![(0, [30.0, 10.0, 50.0, 20.0]), (1, [120.0, 10.0, 50.0, 20.0])], "{actions:?}");
        editor.frame(vec![pointer_button(editor.point(40.0, 20.0), false)]);
        // the group spans 30..170 by 10..30; its right member's corner grows
        // it evenly, by the doubled height over the 10% wider width
        let handle = editor.point(168.0, 28.0);
        editor.press(handle);
        let actions = editor.frame(vec![egui::Event::PointerMoved(editor.point(182.0, 48.0))]);
        let scaled = moves(&actions);
        assert_eq!(scaled.len(), 2, "{actions:?}");
        for ((index, got), want) in scaled.iter().zip([[30.0, 10.0, 100.0, 40.0], [210.0, 10.0, 100.0, 40.0]]) {
            assert!(got.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.01), "layer {index}: {got:?}, expected {want:?}");
        }
        // a plain click starts over with one layer
        editor.frame(vec![pointer_button(editor.point(182.0, 48.0), false)]);
        editor.click(editor.point(20.0, 110.0));
        assert_eq!(editor.menus.editor_group, vec![2]);
    }

    /// the layer follows the pointer from where the button went down, past
    /// the frames egui waits before it calls the press a drag.
    #[test]
    fn a_drag_moves_the_layer_from_where_the_press_began() {
        let mut editor = Editor::new(vec![layer("layer #0", [10.0, 10.0, 50.0, 20.0])], [500.0, 0.0, 400.0, 240.0]);
        let start = editor.point(20.0, 20.0);
        editor.press(start);
        // four points stays inside egui's click slop; the rest starts the drag
        let early = editor.point(24.0, 20.0);
        editor.frame(vec![egui::Event::PointerMoved(early)]);
        let target = editor.point(32.0, 20.0);
        let actions = editor.frame(vec![egui::Event::PointerMoved(target)]);
        println!("a 12 point drag from {start:?} to {target:?} gave {actions:?}");
        assert_eq!(editor_move(&actions).map(|(_, to)| to[0]), Some(22.0), "{actions:?}");
    }

    /// a layer whose art fills part of its box is picked, dragged, resized
    /// and snapped by the art; the box follows, as the game places that.
    #[test]
    fn a_layer_is_handled_by_its_art_and_its_box_follows() {
        let boxes = [[0.0, 0.0, 200.0, 100.0], [100.0, 0.0, 200.0, 100.0]];
        let mut editor = Editor::new(vec![layer("weapon #0", boxes[0]), layer("cover #1", boxes[1])], [500.0, 0.0, 400.0, 240.0]);
        editor.menus.editor_art = vec![Some([110.0, 20.0, 40.0, 20.0]), Some([200.0, 50.0, 50.0, 25.0])];
        // the front layer's empty part of the box takes no click
        editor.click(editor.point(130.0, 30.0));
        assert_eq!(editor.menus.editor_layer, Some(0));
        editor.click(editor.point(50.0, 80.0));
        assert_eq!(editor.menus.editor_layer, None);
        // art moved to the middle of the 400 wide window: x 180, 70 across
        editor.press(editor.point(130.0, 30.0));
        let actions = editor.frame(vec![egui::Event::PointerMoved(editor.point(198.0, 90.0))]);
        assert_eq!(editor_move(&actions), Some((0, [70.0, 60.0, 200.0, 100.0])), "{actions:?}");
        editor.menus.editor_art[0] = Some([180.0, 80.0, 40.0, 20.0]);
        editor.frame(vec![pointer_button(editor.point(198.0, 90.0), false)]);
        // its corner doubles the box about the art's top left
        editor.press(editor.point(217.0, 97.0));
        let actions = editor.frame(vec![egui::Event::PointerMoved(editor.point(257.0, 117.0))]);
        assert_eq!(editor_move(&actions), Some((0, [-40.0, 40.0, 400.0, 200.0])), "{actions:?}");
    }

    /// a layer selected in the list is dragged even where another covers
    /// it, and the arrow keys nudge the selection, Shift by ten.
    #[test]
    fn a_covered_selection_drags_and_the_arrow_keys_nudge_it() {
        let mut editor = Editor::new(
            vec![layer("below #0", [10.0, 10.0, 80.0, 40.0]), layer("above #1", [10.0, 10.0, 80.0, 40.0])],
            [500.0, 0.0, 400.0, 240.0],
        );
        // picked in the list, as its row would
        editor.menus.editor_layer = Some(0);
        editor.menus.editor_group = vec![0];
        let start = editor.point(30.0, 20.0);
        editor.press(start);
        let actions = editor.frame(vec![egui::Event::PointerMoved(editor.point(50.0, 20.0))]);
        assert_eq!(editor_move(&actions), Some((0, [30.0, 10.0, 80.0, 40.0])), "{actions:?}");
        editor.frame(vec![pointer_button(editor.point(50.0, 20.0), false)]);
        let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        let actions = editor.frame(vec![key(egui::Key::ArrowRight, egui::Modifiers::default())]);
        assert_eq!(editor_move(&actions), Some((0, [31.0, 10.0, 80.0, 40.0])), "{actions:?}");
        editor.modifiers = egui::Modifiers::SHIFT;
        let actions = editor.frame(vec![key(egui::Key::ArrowUp, egui::Modifiers::SHIFT)]);
        assert_eq!(editor_move(&actions), Some((0, [31.0, 0.0, 80.0, 40.0])), "{actions:?}");
    }

    /// popped out, the canvas stays over the game while the panel runs in
    /// its own window: its arrow keys nudge the selection, and Dock brings
    /// the panel back.
    #[test]
    fn a_popped_out_editor_keeps_the_canvas_and_its_keys_nudge() {
        let mut editor = Editor::new(vec![layer("book #0", [10.0, 10.0, 80.0, 40.0])], [500.0, 0.0, 400.0, 240.0]);
        editor.menus.editor_popped = true;
        editor.menus.editor_layer = Some(0);
        editor.menus.editor_group = vec![0];
        editor.frame(Vec::new());
        assert!(editor.menus.editor_pending.is_some(), "the panel waits for its own window");
        // the editor window's pass, with an arrow key pressed there
        let panel = egui::Context::default();
        let key = egui::Event::Key { key: egui::Key::ArrowRight, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::default() };
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(420.0, 640.0))), events: vec![key], ..Default::default() };
        let menus = &mut editor.menus;
        panel.run_ui(input, |ui| { menus.editor_window(ui); }).drop_without_applying_deltas();
        assert!(editor.menus.editor_pending.is_none(), "the window took the panel");
        let actions = editor.frame(Vec::new());
        assert_eq!(editor_move(&actions), Some((0, [11.0, 10.0, 80.0, 40.0])), "{actions:?}");
        // Dock: the panel is over the game again
        editor.menus.editor_popped = false;
        editor.frame(Vec::new());
        editor.frame(Vec::new());
        assert!(editor.menus.editor_pending.is_none(), "docked, the panel is drawn over the game");
    }

    /// dragging one layer of a linked folder drags the whole folder.
    #[test]
    fn a_linked_folder_moves_together() {
        let mut editor = Editor::new(
            vec![layer("backdrop #0", [10.0, 10.0, 80.0, 40.0]), layer("emblem #1", [100.0, 10.0, 20.0, 20.0]), layer("other #2", [200.0, 10.0, 20.0, 20.0])],
            [500.0, 0.0, 400.0, 240.0],
        );
        editor.menus.editor_screen = Some(26);
        editor.menus.editor_folders = vec![EditorFolder { screen: 26, name: "Top".to_owned(), parts: vec![0, 1], linked: true, collapsed: false }];
        editor.press(editor.point(30.0, 20.0));
        let actions = editor.frame(vec![egui::Event::PointerMoved(editor.point(50.0, 20.0))]);
        editor.frame(vec![pointer_button(editor.point(50.0, 20.0), false)]);
        let moved: Vec<_> = actions.iter().filter_map(|action| match action { Action::EditorLayer(index, to) => Some((*index, *to)), _ => None }).collect();
        assert!(moved.contains(&(0, [30.0, 10.0, 80.0, 40.0])), "{moved:?}");
        assert!(moved.contains(&(1, [120.0, 10.0, 20.0, 20.0])), "{moved:?}");
        assert!(!moved.iter().any(|&(index, _)| index == 2), "{moved:?}");
        // unlinked, the same drag moves only the layer under the pointer
        editor.menus.editor_folders[0].linked = false;
        editor.click(editor.point(300.0, 200.0));
        editor.press(editor.point(50.0, 20.0));
        let actions = editor.frame(vec![egui::Event::PointerMoved(editor.point(70.0, 20.0))]);
        assert_eq!(editor_move(&actions), Some((0, [50.0, 10.0, 80.0, 40.0])), "{actions:?}");
        assert!(!actions.iter().any(|action| matches!(action, Action::EditorLayer(1, _))), "{actions:?}");
    }

    /// New folder puts the selected layer in a folder of its own.
    #[test]
    fn new_folder_holds_the_selected_layer() {
        let mut editor = Editor::new(vec![layer("a #0", [10.0, 10.0, 80.0, 40.0]), layer("b #1", [200.0, 10.0, 20.0, 20.0])], [500.0, 0.0, 400.0, 240.0]);
        editor.menus.editor_screen = Some(26);
        // the game lists its stacking, as it does for every Scripted Menu
        editor.menus.editor_order = vec![1, 0];
        editor.click(editor.point(30.0, 20.0));
        editor.frame(Vec::new());
        let button = editor.drawn.new_folder.clone().expect("the New folder button");
        assert!(button.enabled(), "a selected layer enables New folder");
        editor.click(button.rect.center());
        for _ in 0..10 { editor.frame(vec![egui::Event::PointerMoved(editor.point(300.0, 200.0))]); }
        assert_eq!(editor.menus.editor_folders.iter().map(|folder| folder.parts.clone()).collect::<Vec<_>>(), vec![vec![0]]);
    }

    /// a Rust-placed Screen such as Pause, listed by index, has folders too;
    /// its layers keep the port's names.
    #[test]
    fn a_rust_placed_screens_layers_go_in_folders() {
        let mut editor = Editor::new(vec![layer("Resume", [10.0, 10.0, 80.0, 40.0]), layer("Loot", [200.0, 10.0, 20.0, 20.0])], [500.0, 0.0, 400.0, 240.0]);
        let pause = crate::layout_file::folder_screen("Pause").expect("Pause keeps folders");
        editor.menus.editor_ruled = Some(pause);
        editor.click(editor.point(30.0, 20.0));
        editor.frame(Vec::new());
        let button = editor.drawn.new_folder.clone().expect("the New folder button");
        editor.click(button.rect.center());
        for _ in 0..10 { editor.frame(vec![egui::Event::PointerMoved(editor.point(300.0, 200.0))]); }
        assert_eq!(editor.menus.editor_folders, vec![EditorFolder { screen: pause, name: "Folder 1".to_owned(), parts: vec![0], linked: false, collapsed: false }]);
        // linked, its layers are picked together
        editor.menus.editor_folders[0] = EditorFolder { parts: vec![0, 1], linked: true, ..editor.menus.editor_folders[0].clone() };
        editor.click(editor.point(30.0, 20.0));
        assert_eq!(editor.menus.editor_group.len(), 2);
    }

    /// with nothing selected, a click on a closed folder's name selects its
    /// layers, on a Rust-placed Screen as on a Scripted Menu.
    #[test]
    fn a_folder_name_click_selects_its_layers_from_nothing() {
        let layers: Vec<_> = (0..19).map(|index| layer(&format!("part {index}"), [10.0 * index as f32, 10.0, 8.0, 8.0])).collect();
        for scripted in [true, false] {
            let screen = if scripted { 26 } else { crate::layout_file::folder_screen("Pause").expect("Pause keeps folders") };
            let mut editor = Editor::on(layers.clone(), [500.0, 0.0, 400.0, 240.0], egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 900.0)));
            if scripted { editor.menus.editor_screen = Some(screen); } else { editor.menus.editor_ruled = Some(screen); }
            editor.menus.editor_folders = vec![EditorFolder { screen, name: "Buttons".to_owned(), parts: vec![2, 3, 4], linked: false, collapsed: true }];
            // the inspector opens with the selection
            editor.menus.editor_effective = layers.iter().map(|&(_, to)| Some(LayerRule::seated(Role::Control, to, 400.0))).collect();
            editor.frame(Vec::new());
            assert!(editor.menus.editor_layer.is_none() && editor.menus.editor_group.is_empty());
            // looking inside a folder is no edit to undo
            let arrow = editor.text_at("\u{25B6}");
            editor.click(arrow);
            assert!(!editor.menus.editor_folders[0].collapsed, "the arrow opens it");
            assert!(editor.menus.editor_undo.is_empty(), "opening a folder is no step");
            let name = editor.text_at("Buttons");
            editor.click(name);
            editor.frame(Vec::new());
            assert_eq!(editor.menus.editor_group, vec![2, 3, 4], "scripted: {scripted}");
            assert_eq!(editor.menus.editor_layer, Some(2));
        }
    }

    /// a frame that finds the Screen's layers missing, as while it loads,
    /// keeps its folders for when they are back.
    #[test]
    fn folders_outlast_a_frame_without_their_layers() {
        let layers = vec![layer("a #0", [10.0, 10.0, 80.0, 40.0]), layer("b #1", [200.0, 10.0, 20.0, 20.0]), layer("c #2", [300.0, 10.0, 20.0, 20.0])];
        let mut editor = Editor::new(layers.clone(), [500.0, 0.0, 400.0, 240.0]);
        editor.menus.editor_screen = Some(26);
        editor.menus.editor_folders = vec![
            EditorFolder { screen: 26, name: "Both".to_owned(), parts: vec![0, 1], linked: false, collapsed: false },
            EditorFolder { screen: 26, name: "Third".to_owned(), parts: vec![2], linked: false, collapsed: false },
        ];
        let saved = editor.menus.editor_folders.clone();
        editor.layers = Vec::new();
        editor.visibility = Vec::new();
        editor.frame(Vec::new());
        editor.layers = layers[..1].to_vec();
        editor.visibility = vec![true];
        editor.frame(Vec::new());
        editor.layers = layers;
        editor.visibility = vec![true; 3];
        editor.frame(Vec::new());
        assert_eq!(editor.menus.editor_folders, saved);
    }

    /// Ctrl+Z puts a dragged layer and a hidden one back; Ctrl+Shift+Z
    /// does them again.
    #[test]
    fn undo_and_redo_step_through_edits() {
        let mut editor = Editor::new(vec![layer("a #0", [10.0, 10.0, 80.0, 40.0]), layer("b #1", [200.0, 10.0, 20.0, 20.0])], [500.0, 0.0, 400.0, 240.0]);
        editor.press(editor.point(30.0, 20.0));
        editor.frame(vec![egui::Event::PointerMoved(editor.point(50.0, 20.0))]);
        editor.frame(vec![pointer_button(editor.point(50.0, 20.0), false)]);
        assert_eq!(editor.layers[0].1, [30.0, 10.0, 80.0, 40.0]);
        editor.click_visibility(1);
        assert!(!editor.visibility[1]);
        let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        editor.modifiers = egui::Modifiers::COMMAND;
        editor.frame(vec![key(egui::Key::Z, egui::Modifiers::COMMAND)]);
        assert!(editor.visibility[1], "the last edit, hiding, is undone first");
        assert_eq!(editor.layers[0].1, [30.0, 10.0, 80.0, 40.0]);
        editor.frame(vec![key(egui::Key::Z, egui::Modifiers::COMMAND)]);
        assert_eq!(editor.layers[0].1, [10.0, 10.0, 80.0, 40.0], "then the drag");
        editor.modifiers = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        editor.frame(vec![key(egui::Key::Z, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT)]);
        assert_eq!(editor.layers[0].1, [30.0, 10.0, 80.0, 40.0], "redo drags it again");
        assert!(editor.visibility[1]);
    }

    /// a layer index means nothing once another screen fills the list.
    #[test]
    fn a_screen_change_forgets_the_selected_layer_index() {
        let mut editor = Editor::new(
            vec![layer("left #0", [10.0, 10.0, 50.0, 20.0]), layer("right #1", [200.0, 10.0, 50.0, 20.0])],
            [500.0, 0.0, 400.0, 240.0],
        );
        let right = editor.point(210.0, 20.0);
        editor.click(right);
        assert_eq!(editor.menus.editor_layer, Some(1));
        // the game moves to a menu whose only layer sits where the left one was
        editor.layers = vec![layer("other #0", [10.0, 10.0, 50.0, 20.0])];
        editor.frame(Vec::new());
        println!("after the screen changed: selected {:?}", editor.menus.editor_layer);
        assert_eq!(editor.menus.editor_layer, None);
        let start = editor.point(20.0, 20.0);
        editor.press(start);
        let target = editor.point(40.0, 20.0);
        let actions = editor.frame(vec![egui::Event::PointerMoved(target)]);
        println!("dragging the new screen's only layer {start:?} to {target:?} gave {actions:?}");
        assert_eq!(editor_move(&actions), Some((0, [30.0, 10.0, 50.0, 20.0])), "{actions:?}");
    }

    /// F2 opens the editor over a running game, with the pause menu shut.
    #[test]
    fn the_editor_shows_over_a_game_without_the_pause_menu() {
        let ctx = egui::Context::default();
        let mut menus = Menus { editor_open: true, ..Menus::default() };
        let view = EditorView { layers: vec![layer("layer #0", [10.0, 10.0, 50.0, 20.0])], visibility: vec![true], ..EditorView::default() };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 600.0));
        for _ in 0..2 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| {
                menus.game(ui, "Game", None, None, false, false, &[], 0, None, &view, Some([500.0, 0.0, 400.0, 240.0]), true, true, &mut Settings::default(), false, None);
            })
            .drop_without_applying_deltas();
        }
        let editor = ctx.memory(|memory| memory.area_rect(egui::Id::new("menu_editor")));
        let paused = ctx.memory(|memory| memory.area_rect(egui::Id::new("Paused")));
        println!("editor window {editor:?}, pause window {paused:?}");
        assert!(editor.is_some(), "the editor window is missing over a running game");
        assert!(paused.is_none(), "the pause menu must stay closed");
    }

    /// the canvas outlines layers without taking the editor window's input.
    #[test]
    fn the_editor_window_is_above_the_canvas() {
        let mut editor = Editor::new(vec![layer("layer #0", [10.0, 10.0, 50.0, 20.0])], [0.0, 0.0, 400.0, 240.0]);
        editor.frame(Vec::new());
        editor.frame(Vec::new());
        let window = editor.ctx.memory(|memory| memory.area_rect(egui::Id::new("menu_editor"))).expect("editor window");
        let point = window.min + Vec2::new(20.0, 10.0);
        let layer = editor.ctx.layer_id_at(point).expect("a layer under the window");
        println!("editor window {window:?}, layer at {point:?} is {layer:?}");
        assert_eq!(layer.id, egui::Id::new("menu_editor"), "{layer:?}");
        assert_eq!(layer.order, egui::Order::Middle, "{layer:?}");
    }

    /// a long layer list scrolls instead of running past a short screen.
    #[test]
    fn the_editor_fits_a_short_screen() {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 360.0));
        let layers: Vec<_> = (0..60)
            .map(|index| layer(&format!("part #{index}"), [4.0 * index as f32 % 400.0, 8.0 * index as f32 % 240.0, 14.0, 8.0]))
            .collect();
        for scripted in [None, Some(0)] {
            let mut editor = Editor::on(layers.clone(), [0.0, 0.0, 400.0, 240.0], screen);
            editor.menus.editor_screen = scripted;
            for _ in 0..3 {
                editor.frame(Vec::new());
            }
            let (title, id) = ("Menu editor", "menu_editor");
            let window = editor.ctx.memory(|memory| memory.area_rect(egui::Id::new(id))).expect(title);
            println!("{title:?} on an 800x360 screen: {window:?}");
            assert!(screen.contains_rect(window), "{title:?} {window:?} does not fit {screen:?}");
        }
    }

    /// a layer list too long for the window scrolls to the layers below.
    #[test]
    fn the_layer_list_scrolls_in_the_editor() {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 360.0));
        let layers: Vec<_> = (0..80).map(|index| layer(&format!("part #{index}"), [0.0, 0.0, 10.0, 10.0])).collect();
        let mut editor = Editor::on(layers, [0.0, 0.0, 400.0, 240.0], screen);
        for _ in 0..3 {
            editor.frame(Vec::new());
        }
        let window = editor.ctx.memory(|memory| memory.area_rect(egui::Id::new("menu_editor"))).expect("editor window");
        // a little way into the first row's name, past its Visible checkbox
        let row = editor.drawn.visibility[0].rect;
        let list = egui::pos2(row.max.x + 25.0, row.center().y);
        editor.click(list);
        let before = editor.menus.editor_layer.expect("a layer above the fold");
        for _ in 0..16 {
            editor.frame(vec![
                egui::Event::PointerMoved(list),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(0.0, -120.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::default(),
                },
            ]);
        }
        editor.click(list);
        let after = editor.menus.editor_layer.expect("a layer after scrolling");
        println!("layer at {list:?} in {window:?} was #{before}, after scrolling is #{after}");
        assert!(after > before, "the layer list did not scroll: #{before} then #{after}");
    }

    /// a pointer selects a Control on the canvas, picks a direction's target
    /// and Native default through the real combo boxes, and the action names
    /// the selected Control and direction each time. A decorative layer
    /// offers no dead links.
    #[test]
    fn navigation_dropdown_sets_direction_targets_and_restores_native() {
        let layers = vec![
            layer("Main Solo #0", [10.0, 10.0, 60.0, 20.0]),
            layer("Vault2 #1", [200.0, 10.0, 60.0, 20.0]),
            layer("hint #2", [10.0, 120.0, 60.0, 20.0]),
        ];
        let mut editor = Editor::new(layers, [500.0, 0.0, 400.0, 240.0]);
        editor.controls = vec![(0, [None; 4]), (1, [None; 4])];
        // the editor selects the layer the canvas click is over.
        editor.click(editor.point(20.0, 20.0));
        assert_eq!(editor.menus.editor_layer, Some(0));
        assert_eq!(editor.drawn.directions.len(), 4, "the selected Control has four direction menus");

        // Down on Main Solo points at Vault2.
        let actions = editor.click_combo(1);
        assert!(actions.is_empty(), "opening a direction menu chose a link");
        let actions = editor.click_option(Some(1));
        assert_eq!(
            actions,
            vec![Action::EditorNavigationLink(0, NavigationDirection::Down, Some(1))],
            "the chosen target did not name Main Solo's Down link"
        );
        editor.apply_links(&actions);
        // the snapshot now holds the link, so reopening the menu changes nothing.
        assert!(editor.frame(Vec::new()).is_empty(), "applying a link emitted another action");
        let actions = editor.click_combo(1);
        assert!(actions.is_empty(), "reopening a restored link emitted a stale action");
        let actions = editor.click_option(None);
        assert_eq!(
            actions,
            vec![Action::EditorNavigationLink(0, NavigationDirection::Down, None)],
            "Native default did not remove only Main Solo's Down link"
        );
        editor.apply_links(&actions);

        // the other Control links Up to itself: the action names it, not Main Solo.
        editor.click(editor.point(210.0, 20.0));
        assert_eq!(editor.menus.editor_layer, Some(1));
        let actions = editor.click_combo(0);
        assert!(actions.is_empty(), "opening a direction menu chose a link");
        let actions = editor.click_option(Some(1));
        assert_eq!(
            actions,
            vec![Action::EditorNavigationLink(1, NavigationDirection::Up, Some(1))],
            "the self-link named the wrong Control or direction"
        );
        editor.apply_links(&actions);

        // the decorative hint is not offered links at all.
        editor.menus.editor_layer = Some(2);
        assert!(editor.frame(Vec::new()).is_empty(), "a decorative hint emitted a link");
        assert!(editor.drawn.directions.is_empty(), "a decorative hint was offered direction menus");
        assert!(editor.drawn.options.is_empty(), "a decorative hint was offered link targets");
    }

    #[test]
    fn open_texture_asks_for_the_selected_layer_only() {
        let mut editor = Editor::new(vec![layer("Frame", [10.0, 10.0, 80.0, 60.0]), layer("Back", [200.0, 150.0, 40.0, 30.0])], [100.0, 100.0, 400.0, 240.0]);
        let button = editor.drawn.open_texture.clone().expect("the Open texture button");
        assert!(!button.enabled(), "Open texture works without a selected layer");
        let actions = editor.click(button.rect.center());
        assert!(!actions.iter().any(|action| matches!(action, Action::EditorOpenTexture(_))), "{actions:?}");
        editor.menus.editor_layer = Some(1);
        editor.frame(Vec::new());
        let button = editor.drawn.open_texture.clone().expect("the Open texture button");
        assert!(button.enabled());
        let actions = editor.click(button.rect.center());
        assert!(actions.contains(&Action::EditorOpenTexture(1)), "{actions:?}");
    }

    #[test]
    fn a_double_clicked_layer_takes_the_name_written_and_an_empty_one_gives_its_own_back() {
        let layers = vec![layer("MenColViewBt0003 #0", [10.0, 10.0, 50.0, 20.0]), layer("hint #1", [100.0, 10.0, 50.0, 20.0])];
        let mut editor = Editor::new(layers, [500.0, 0.0, 400.0, 240.0]);
        editor.menus.editor_screen = Some(24);
        editor.frame(Vec::new());
        let name_at = |editor: &Editor| {
            let checkbox = editor.drawn.visibility[0].rect;
            egui::pos2(checkbox.max.x + 30.0, checkbox.center().y)
        };
        let rename = |editor: &mut Editor, words: &str| {
            let at = name_at(editor);
            editor.click(at);
            editor.click(at);
            editor.frame(Vec::new());
            let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
            editor.frame(vec![key(egui::Key::A), egui::Event::Text(words.to_owned())]);
            editor.frame(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]);
            editor.frame(Vec::new());
        };
        rename(&mut editor, "Palutena");
        assert_eq!(editor.menus.editor_names, vec![EditorName { screen: 24, part: 0, name: "Palutena".to_owned() }]);
        assert_eq!(editor.menus.layer_name(0), Some("Palutena"), "the canvas does not show the name");
        // the rename is one edit to undo
        let undo = egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
        editor.modifiers = egui::Modifiers::COMMAND;
        editor.frame(vec![undo]);
        editor.modifiers = egui::Modifiers::default();
        assert!(editor.menus.editor_names.is_empty(), "undo kept the name: {:?}", editor.menus.editor_names);

        rename(&mut editor, "Palutena");
        rename(&mut editor, "  ");
        assert!(editor.menus.editor_names.is_empty(), "an empty name was kept: {:?}", editor.menus.editor_names);
    }

    #[test]
    fn restacking_keeps_the_selection_s_own_order() {
        let order = [0, 1, 2, 3, 4];
        assert_eq!(restack(&order, &[3], Restack::Forward), [0, 1, 3, 2, 4]);
        assert_eq!(restack(&order, &[0], Restack::Forward), order, "the front layer stays at the front");
        assert_eq!(restack(&order, &[2, 3], Restack::Forward), [0, 2, 3, 1, 4]);
        assert_eq!(restack(&order, &[1, 2], Restack::Backward), [0, 3, 1, 2, 4]);
        assert_eq!(restack(&order, &[1, 3], Restack::Front), [1, 3, 0, 2, 4]);
        assert_eq!(restack(&order, &[1, 3], Restack::Back), [0, 2, 4, 1, 3]);
        assert_eq!(restack(&order, &[4], Restack::Onto(1, false)), [0, 4, 1, 2, 3], "dropped on a row's upper half: in front of it");
        assert_eq!(restack(&order, &[0], Restack::Onto(3, true)), [1, 2, 3, 0, 4], "dropped on a row's lower half: behind it");
        assert_eq!(restack(&order, &[1, 2], Restack::Onto(2, true)), order, "dropped on itself: nothing moves");
    }

    #[test]
    fn the_list_runs_front_to_back_and_ctrl_bracket_steps_the_selection() {
        let layers = vec![layer("a #0", [10.0, 10.0, 50.0, 20.0]), layer("b #1", [100.0, 10.0, 50.0, 20.0]), layer("c #2", [200.0, 10.0, 50.0, 20.0])];
        let mut editor = Editor::new(layers, [500.0, 0.0, 400.0, 240.0]);
        editor.menus.editor_order = vec![2, 0, 1];
        editor.frame(Vec::new());
        let top = |editor: &Editor, index: usize| editor.drawn.visibility[index].rect.top();
        assert!(top(&editor, 2) < top(&editor, 0) && top(&editor, 0) < top(&editor, 1), "the list is not front to back");

        editor.menus.editor_layer = Some(1);
        let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        editor.modifiers = egui::Modifiers::COMMAND;
        let actions = editor.frame(vec![key(egui::Key::CloseBracket, egui::Modifiers::COMMAND)]);
        assert!(actions.contains(&Action::EditorLayerOrder(vec![2, 1, 0])), "Ctrl+] did not bring it forward: {actions:?}");
        editor.modifiers = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        let actions = editor.frame(vec![key(egui::Key::CloseBracket, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT)]);
        assert!(actions.contains(&Action::EditorLayerOrder(vec![1, 2, 0])), "Ctrl+Shift+] did not bring it to the front: {actions:?}");
        editor.modifiers = egui::Modifiers::COMMAND;
        let actions = editor.frame(vec![key(egui::Key::OpenBracket, egui::Modifiers::COMMAND)]);
        assert!(actions.contains(&Action::EditorLayerOrder(vec![2, 1, 0])), "Ctrl+[ did not send it back: {actions:?}");
    }

    #[test]
    fn the_front_layer_takes_the_canvas_click_where_two_overlap() {
        let overlapping = || vec![layer("below #0", [10.0, 10.0, 50.0, 20.0]), layer("above #1", [10.0, 10.0, 50.0, 20.0])];
        let mut editor = Editor::new(overlapping(), [500.0, 0.0, 400.0, 240.0]);
        editor.click(editor.point(20.0, 20.0));
        assert_eq!(editor.menus.editor_layer, Some(1), "the later layer is in front by default");

        let mut editor = Editor::new(overlapping(), [500.0, 0.0, 400.0, 240.0]);
        editor.menus.editor_order = vec![0, 1];
        editor.click(editor.point(20.0, 20.0));
        assert_eq!(editor.menus.editor_layer, Some(0), "the layer stacked in front did not take the click");
    }

    /// a layer's Visible checkbox hides it from the canvas while keeping it
    /// listed, and showing it again restores the same box and pointer.
    #[test]
    fn a_hidden_layer_stays_listed_but_takes_no_canvas_pointer() {
        let mut editor = Editor::new(
            vec![layer("left #0", [10.0, 10.0, 50.0, 20.0]), layer("right #1", [200.0, 10.0, 50.0, 20.0])],
            [500.0, 0.0, 400.0, 240.0],
        );
        editor.menus.editor_layer = Some(1);
        let actions = editor.click_visibility(0);
        assert_eq!(actions, vec![Action::EditorLayerVisible(0, false)], "the checkbox did not hide the layer: {actions:?}");
        assert_eq!(editor.menus.editor_layer, Some(0), "the toggle did not select the layer it hid");
        assert_eq!(editor.visibility, vec![false, true]);
        assert_eq!(editor.layers.len(), 2, "a hidden layer left the list");
        assert_eq!(editor.drawn.visibility.len(), 2, "a hidden layer lost its checkbox");
        // the list still selects it, for showing it again.
        let checkbox = editor.drawn.visibility[0].rect;
        editor.click(egui::pos2(checkbox.max.x + 30.0, checkbox.center().y));
        assert_eq!(editor.menus.editor_layer, Some(0), "a hidden layer is not selectable in the list");

        // a click over the hidden box selects nothing on the canvas.
        editor.menus.editor_layer = Some(1);
        editor.click(editor.point(20.0, 20.0));
        assert_eq!(editor.menus.editor_layer, None, "a hidden layer took a canvas click");
        // and a press over it moves nothing, though the list can still
        // select it to show it again.
        editor.menus.editor_layer = Some(0);
        editor.press(editor.point(20.0, 20.0));
        let target = editor.point(60.0, 30.0);
        let actions = editor.frame(vec![egui::Event::PointerMoved(target)]);
        editor.frame(vec![pointer_button(target, false)]);
        assert_eq!(editor_move(&actions), None, "a hidden layer moved: {actions:?}");
        assert_eq!(editor.layers[0].1, [10.0, 10.0, 50.0, 20.0]);

        // showing it again keeps its box and makes it draggable.
        let actions = editor.click_visibility(0);
        assert_eq!(actions, vec![Action::EditorLayerVisible(0, true)], "the checkbox did not show the layer: {actions:?}");
        assert!(editor.visibility[0]);
        editor.click(editor.point(20.0, 20.0));
        assert_eq!(editor.menus.editor_layer, Some(0));
        editor.press(editor.point(20.0, 20.0));
        let actions = editor.frame(vec![egui::Event::PointerMoved(editor.point(40.0, 20.0))]);
        assert_eq!(editor_move(&actions), Some((0, [30.0, 10.0, 50.0, 20.0])), "{actions:?}");
    }

    /// hiding the layer over another lets the one under the pointer take
    /// the press, and only that one moves.
    #[test]
    fn hiding_an_obscuring_layer_lets_the_one_below_take_the_pointer() {
        let mut editor = Editor::new(
            vec![layer("below #0", [10.0, 10.0, 80.0, 40.0]), layer("above #1", [10.0, 10.0, 80.0, 40.0])],
            [500.0, 0.0, 400.0, 240.0],
        );
        editor.click(editor.point(20.0, 20.0));
        assert_eq!(editor.menus.editor_layer, Some(1), "the upper layer should take the press first");
        let actions = editor.click_visibility(1);
        assert_eq!(actions, vec![Action::EditorLayerVisible(1, false)], "{actions:?}");

        editor.click(editor.point(20.0, 20.0));
        assert_eq!(editor.menus.editor_layer, Some(0), "the hidden upper layer still took the press");
        editor.press(editor.point(20.0, 20.0));
        let actions = editor.frame(vec![egui::Event::PointerMoved(editor.point(40.0, 20.0))]);
        assert_eq!(editor_move(&actions), Some((0, [30.0, 10.0, 80.0, 40.0])), "{actions:?}");
        assert_eq!(editor.layers[1].1, [10.0, 10.0, 80.0, 40.0], "the hidden layer moved");
    }

    fn panel_input() -> egui::RawInput {
        egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(420.0, 640.0))), ..Default::default() }
    }

    fn editor_with_a_rule() -> Editor {
        let to = [10.0, 10.0, 80.0, 40.0];
        let mut editor = Editor::new(vec![layer("book #0", to)], [500.0, 0.0, 400.0, 240.0]);
        editor.menus.editor_effective = vec![Some(LayerRule::seated(Role::Control, to, 400.0))];
        editor
    }

    /// egui draws a frame twice when the inspector's grids are new: the
    /// second pass has the same layers, so the click that opened the
    /// inspector still selects and nothing to undo is lost.
    #[test]
    fn the_inspector_opening_keeps_the_selection_and_the_undo_steps() {
        let mut editor = editor_with_a_rule();
        editor.click_visibility(0);
        editor.click_visibility(0);
        let steps = editor.menus.editor_undo.len();
        assert!(steps > 0);
        editor.click(editor.point(20.0, 20.0));
        assert_eq!(editor.menus.editor_layer, Some(0));
        assert_eq!(editor.menus.editor_undo.len(), steps);
    }

    /// the popped-out window's second pass shows the panel too, and takes
    /// the canvas's undo once.
    #[test]
    fn a_popped_out_panel_survives_a_second_pass() {
        let mut editor = editor_with_a_rule();
        editor.click_visibility(0);
        editor.click_visibility(0);
        let steps = editor.menus.editor_undo.len();
        editor.menus.editor_popped = true;
        editor.menus.editor_layer = Some(0);
        editor.frame(Vec::new());
        assert!(!editor.menus.editor_panel_waits(), "an idle canvas leaves the panel nothing to take");
        editor.modifiers = egui::Modifiers::COMMAND;
        editor.frame(vec![egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
        assert!(editor.menus.editor_panel_waits(), "Ctrl+Z over the game waits for the panel's window");
        let menus = &mut editor.menus;
        let mut passes = Vec::new();
        egui::Context::default().run_ui(panel_input(), |ui| {
            passes.push(menus.editor_pending.is_some());
            menus.editor_window(ui);
        }).drop_without_applying_deltas();
        assert_eq!(passes, [true, true], "the new inspector is drawn twice, with the panel both times");
        assert_eq!(menus.editor_undo.len(), steps - 1, "one undo, not one a pass");
        assert!(menus.editor_pending.is_none(), "the last pass took the panel");
    }

    /// what moves a layer without an edit still reaches the editor.
    #[test]
    fn the_editor_follows_moves_no_edit_made() {
        use zakuro_core::aim_mouse::{RuledLayers, Screen};
        let mut mouse = AimMouse::default();
        mouse.cauldron_on_top = true;
        mouse.show_screen(Screen::FiendsCauldron, 10);
        let mut menus = Menus { editor_layer: Some(0), onion_skin: true, ..Menus::default() };
        assert!(menus.refresh_editor(Some(&mouse), &[]).1);
        assert!(!menus.refresh_editor(Some(&mouse), &[]).1, "nothing changed: the panel keeps its picture");
        assert!(!menus.editor_onion.is_empty());
        let mut rules = mouse.cauldron_rules();
        let moved = LayerRule { offset: [7.0, 9.0], ..RuledLayers::rule(&rules, 0) };
        RuledLayers::set_rule(&mut rules, 0, moved);
        mouse.set_cauldron_rules(rules);
        assert!(menus.refresh_editor(Some(&mouse), &[]).1);
        assert_eq!(menus.editor_effective[0], Some(moved));
        // 5:3 to 4:3 keeps the width: only the height tells them apart
        menus.editor_top_height = 300.0;
        assert!(menus.refresh_editor(Some(&mouse), &[]).1);
        assert!(menus.refresh_editor(None, &[]).1, "closed");
        assert!(menus.editor_effective.is_empty());
    }

    /// Ctrl on another layer's corner resizes that layer from its middle,
    /// and leaves the layer selected before alone.
    #[test]
    fn ctrl_on_a_corner_resizes_only_its_layer() {
        let mut editor = Editor::new(vec![layer("a #0", [10.0, 10.0, 80.0, 40.0]), layer("b #1", [200.0, 100.0, 40.0, 20.0])], [500.0, 0.0, 400.0, 240.0]);
        editor.click(editor.point(20.0, 20.0));
        editor.modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
        editor.press(editor.point(238.0, 118.0));
        let actions = editor.frame(vec![egui::Event::PointerMoved(editor.point(248.0, 118.0))]);
        assert_eq!(actions, vec![Action::EditorLayer(1, [190.0, 95.0, 60.0, 30.0])]);
        assert_eq!(editor.menus.editor_group, vec![1]);
    }
}
