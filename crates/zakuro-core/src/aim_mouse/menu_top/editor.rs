use super::*;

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
pub(super) fn layer_owns(screen: usize, label: &str, model: &str, node: &str) -> bool {
    if top_layers(screen).iter().any(|&(layer, ..)| layer == label) { return layer_draws(screen, label, model, node); }
    if bottom_layers(screen).iter().any(|&(layer, ..)| layer == label) { return top_layer(bottom_layers(screen), model, node) == Some(label); }
    if let Some((_, owner, _)) = texture_layer(screen, Some(label)) { return owner == model; }
    model == label || node == label
}

/// A scene model's mesh node names, by node index.
pub(super) fn node_names(system: &mut System, model: u32) -> Vec<String> {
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
pub(super) fn material_texture(system: &mut System, material: u32) -> Option<(String, u32, u32, u32, u32)> {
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
pub(super) const LABEL_MATERIALS: [&str; 2] = ["lm013", "lm014"];

/// Where a Row's label materials bind their atlas: the address command in
/// the runtime copy of each, which draws, and the atlas' own physical
/// address, from the menu's file.
pub(crate) fn label_addresses(system: &mut System, model: u32) -> Vec<(u32, u32)> {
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
        let meshes = super::meshes_up_to(system, model, 512);
        let nodeless = super::nodeless(system, &meshes);
        for (index, mesh) in meshes.into_iter().enumerate() {
            let node = read_word(system, mesh + 0x26) as i16;
            let node = if nodeless { super::mesh_label(index) } else {
                usize::try_from(node).ok().and_then(|node| nodes.get(node)).cloned().unwrap_or_default()
            };
            let material = read_word(system, mesh + 0x1C);
            if layer_owns(screen, label, &name, &node) && !materials.contains(&material) { materials.push(material); }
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

impl AimMouse {
    /// the edited Screen's layers: label and target box, in pixels as shown.
    /// the Cauldron's parts, the Loading's, Pause's or the active Scripted
    /// Menu's.
    pub fn editor_layers(&self) -> Vec<(String, [f32; 4])> {
        if let Some(which) = self.editing_ruled() { return self.ruled_editor_layers(which); }
        if !self.editing_scripted() { return Vec::new(); }
        self.menu_top.parts.iter().enumerate().map(|(index, part)| {
            let name = if self.menu_top.file_select() {
                FILE_SELECT_NAMES.get(index).copied().unwrap_or("Dialog").to_owned()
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

    /// Native dimensions for Layers with a separate top text clip.
    pub fn editor_text_sources(&self) -> Vec<Option<[f32; 2]>> {
        if !self.editing_scripted() { return Vec::new(); }
        self.menu_top.parts.iter().enumerate().map(|(i, part)| part.text_source(i)).collect()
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
        self.menu_screen
            .map(|(screen, ..)| screen)
            .or(drawn)
            .or_else(|| self.menu_top.active.map(|(screen, ..)| screen))
    }

    /// the dev editor's saved moves, by screen and part index.
    pub fn editor_overrides(&self) -> Vec<(usize, usize, LayerRule)> {
        self.menu_top.edits.overrides_vec()
    }

    pub fn set_editor_overrides(&mut self, overrides: Vec<(usize, usize, LayerRule)>) {
        self.menu_top.edits.set_overrides_vec(overrides);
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
        let edits = self.menu_top.edits.screen(screen);
        self.menu_top.parts.iter().enumerate().map(|(index, part)| {
            match edits.and_then(|e| e.rules.get(&index).copied()) {
                Some(rule) => (rule.role, rule.anchor),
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
            self.menu_top.edits.rule(screen, index)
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
            if let Some(rule) = rule {
                self.set_ruled_rule(which, index, rule);
            }
            return;
        }
        if !self.editing_scripted() { return; }
        let Some(screen) = self.edited_screen() else { return };
        let Some((screen, at)) = self.menu_top.saved_as(screen, index) else { return };
        let width = 400.0 * self.widen;
        // a layer back to the port's layout leaves its Board
        if rule.is_none() {
            self.menu_top.edits.remove_rule(screen, at);
            self.menu_top.edits.set_parent(screen, at, None);
        }
        let to = match rule {
            Some(rule) => {
                self.menu_top.edits.set_rule(screen, at, rule);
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
        let edits = self.menu_top.edits.screen(screen)?;
        let &board = edits.parents.get(&child)?;
        if child == board || edits.parents.contains_key(&board) { return None; }
        Some((self.menu_top.parts.get(board)?.place.to, edits.board_design(screen, board)))
    }

    /// each layer's Board by the same indices as `editor_layers`.
    pub fn editor_layer_parents(&self) -> Vec<Option<usize>> {
        if !self.editing_scripted() { return Vec::new(); }
        let Some(screen) = self.edited_screen() else { return Vec::new() };
        let edits = self.menu_top.edits.screen(screen);
        (0..self.menu_top.parts.len()).map(|index| {
            let edits = edits?;
            let &board = edits.parents.get(&index)?;
            (index != board && !edits.parents.contains_key(&board)).then_some(board)
        }).collect()
    }

    /// every Control's Board, by Screen and part index, to save.
    pub fn editor_parents(&self) -> Vec<(usize, usize, usize)> {
        self.menu_top.edits.parents_vec()
    }

    pub fn set_editor_parents(&mut self, parents: Vec<(usize, usize, usize)>) {
        self.menu_top.edits.set_parents_vec(parents);
    }

    /// puts a Scripted Menu layer in a Board, or with none takes it out,
    /// where it is now: its rule is written again inside the Board's box
    /// (or the window's), its Anchor kept. A Board cannot go in a Board.
    pub fn set_editor_layer_parent(&mut self, index: usize, board: Option<usize>) {
        if !self.editing_scripted() { return; }
        let Some(screen) = self.edited_screen() else { return };
        let Some((screen, at)) = self.menu_top.saved_as(screen, index) else { return };
        if board == Some(at) || board.is_some_and(|board| self.menu_top.edits.screen(screen).is_some_and(|e| e.parents.contains_key(&board))) { return; }
        let width = 400.0 * self.widen;
        let shown = self.menu_top.parts.get(index).map_or([0.0, 0.0, 1.0, 1.0], |part| part.place.to);
        let rule = self.editor_effective_rules().get(index).copied().flatten()
            .unwrap_or_else(|| LayerRule::seated(layer_role(screen, at), shown, width));
        self.menu_top.edits.set_parent(screen, at, None);
        // the Controls it carried leave it, as it cannot be a Board in a Board
        if board.is_some() {
            let carried: Vec<usize> = self.menu_top.edits.screen(screen)
                .map_or_else(Vec::new, |e| e.parents.iter().filter(|&(_, &parent)| parent == at).map(|(&child, _)| child).collect());
            for child in carried { self.set_editor_layer_parent(child, None); }
        }
        if let Some(board) = board { self.menu_top.edits.set_parent(screen, at, Some(board)); }
        let rule = match self.board_box(screen, at) {
            Some((within, design)) => rule.moved_to_in(shown, within, design),
            None => rule.moved_to(shown, width),
        };
        self.menu_top.edits.set_rule(screen, at, rule);
    }

    /// Check all widths for the edited Scripted Menu, with its edits now;
    /// none for the Cauldron, the Loading and Pause.
    pub fn editor_check_widths(&self) -> Option<Vec<super::layout_check::Problem>> {
        if let Some(which) = self.editing_ruled() { return Some(self.check_ruled(which)); }
        if !self.editing_scripted() { return None; }
        let screen = self.edited_screen()?;
        let edits = self.menu_top.edits.screen(screen);
        Some(super::layout_check::check(|width| scripted_layers_with_edits(screen, width, edits)))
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
        let edits = self.menu_top.edits.screen(screen);
        widths.iter().filter_map(|&width| {
            let layers = scripted_layers_with_edits(screen, width, edits);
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
        self.menu_top.edits.hidden_vec()
    }

    pub fn set_editor_hidden_layers(&mut self, hidden: Vec<(usize, usize)>) {
        self.menu_top.edits.set_hidden_vec(hidden);
        if let Some(screen) = self.edited_screen() {
            let saved: Vec<_> = (0..self.menu_top.parts.len()).map(|index| self.menu_top.saved_as(screen, index)).collect();
            for (part, saved) in self.menu_top.parts.iter_mut().zip(saved) {
                part.visible = saved.is_none_or(|(s, p)| !self.menu_top.edits.is_hidden(s, p));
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
        self.menu_top.edits.orders_vec()
    }

    pub fn set_editor_orders(&mut self, orders: Vec<(usize, Vec<usize>)>) {
        self.menu_top.edits.set_orders_vec(orders);
    }

    /// arrange the edited Screen's layers, front to back by `editor_layers`
    /// index; an empty order goes back to the game's own.
    pub fn set_editor_layer_order(&mut self, front_to_back: Vec<usize>) {
        if !self.editing_scripted() { return; }
        let Some(screen) = self.edited_screen() else { return };
        if front_to_back.is_empty() {
            self.menu_top.edits.set_order(screen, None);
        } else {
            let saved: Vec<usize> = front_to_back.iter().rev().filter_map(|&index| self.menu_top.saved_as(screen, index))
                .filter(|&(kept, _)| kept == screen).map(|(_, part)| part).collect();
            self.menu_top.edits.set_order(screen, Some(saved));
            let parts = self.menu_top.parts.len();
            let back_to_front: Vec<usize> = front_to_back.iter().rev().copied().filter(|&index| index < parts).collect();
            self.menu_top.layer_order = merge_order(&self.menu_top.layer_order, Some(&back_to_front));
        }
        self.cancel_menu_touch();
        self.clear_menus_top_pointer();
    }

    pub fn set_editor_layer_visible(&mut self, index: usize, visible: bool) {
        if let Some(which) = self.editing_ruled() {
            self.set_ruled_editor_visible(which, index, visible);
            return;
        }
        if !self.editing_scripted() { return; }
        let Some(screen) = self.edited_screen() else { return };
        let Some(part) = self.menu_top.parts.get_mut(index) else { return };
        part.visible = visible;
        let Some((s, p)) = self.menu_top.saved_as(screen, index) else { return };
        self.menu_top.edits.set_hidden(s, p, !visible);
        self.cancel_menu_touch();
        self.clear_menus_top_pointer();
    }

    /// move one layer of the edited Screen, keeping the edit for the next
    /// frame.
    pub fn set_editor_layer(&mut self, index: usize, to: [f32; 4]) {
        if let Some(which) = self.editing_ruled() {
            self.set_ruled_editor_layer(which, index, to);
            return;
        }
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
        let rule = match self.menu_top.edits.rule(screen, index) {
            Some(existing) => match board {
                Some((within, design)) => existing.moved_to_in(to, within, design),
                None => existing.moved_to_in(to, bounds, [400.0, 240.0]),
            },
            None => {
                let role = layer_role(screen, index);
                let was = layout(screen, width).1.get(index).map_or(to, |part| part.place.to);
                let mut rule = LayerRule::seated(role, was, width);
                // words follow the window as the art they lie on does
                let base = self.menu_top.parts.get(index).and_then(|part| word_base(screen, part.model?))
                    .and_then(|base| self.menu_top.parts.iter().position(|part| part.top && part.model == Some(base)))
                    .and_then(|base| self.menu_top.edits.rule(screen, base));
                if let Some(base) = base { (rule.anchor, rule.scale) = (base.anchor, base.scale); }
                rule.moved_to_in(to, bounds, [400.0, 240.0])
            }
        };
        self.menu_top.edits.set_rule(screen, index, rule);
    }

}
