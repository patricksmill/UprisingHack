//! Scripted Menu edits in `menu-layout.toml`, saved by name (ADR 0019): a
//! Screen by its GLOSSARY.md name and a Layer by its stable key
//! (`scripted_layer_keys`), never by index. The game works on indices,
//! so a layout is turned into them on load (`to_runtime`) and back on save
//! (`from_runtime`). The data folder's file holds only what was edited over
//! the port's layout (`diff`); the port's own, `kiu/menu-layout.toml`,
//! holds it all, and `overlay` puts the two together. A key the port no
//! longer has stays in the file and applies to nothing.

use std::collections::BTreeMap;

use zakuro_core::aim_mouse::{
    scripted_layer_index, scripted_layer_roles, scripted_split_layers, scripted_word_bases, scripted_screen_name, scripted_screen_named, Anchor, CauldronRules, DialogRules, LayerRule,
    LoadingRules, NavigationDirection, NavigationLink, PauseRules, Role, Room, RuledLayers, ScaleMode,
};

/// a name the editor gave one Screen's layer, in place of the one the
/// port lists it by.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EditorName {
    pub screen: usize,
    /// the layer's index, as the editor lists it.
    pub part: usize,
    pub name: String,
}

/// a named group of one Screen's editor layers. Linked, picking any member
/// picks them all, so they move, scale and nudge together.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EditorFolder {
    pub screen: usize,
    pub name: String,
    /// layer indices, as the editor lists them.
    pub parts: Vec<usize>,
    #[serde(default)]
    pub linked: bool,
    /// its members are left out of the list.
    #[serde(default)]
    pub collapsed: bool,
}

/// one Scripted Menu's layout: in the port's file all of it, in the data
/// folder's only what was changed over the port's.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SavedScreen {
    /// its name in GLOSSARY.md's Screens table.
    pub screen: String,
    /// the layers back to front, by key. Absent: the game's order (in the
    /// data folder's file, the port's); empty: the game's order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    /// the editor's folders. Absent: none (in the data folder's file, the
    /// port's); empty: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folders: Option<Vec<SavedFolder>>,
    /// the Safe Margin edge snapping lands on, in pixels. Absent: the
    /// default (`SAFE_MARGIN`; in the data folder's file, the port's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safe_margin: Option<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<SavedLayerEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub navigation: Vec<SavedLink>,
}

/// one Layer's edits: its rule when it was moved, its visibility, and the
/// name the editor gave it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SavedLayerEntry {
    pub key: String,
    /// the editor's name; empty gives back the port's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<ScaleMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_padding: Option<[f32; 4]>,
    /// the part of the window it is placed in (ADR 0019); none, all of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<Room>,
    /// in the data folder's file, `true` takes the port's rule away: the
    /// layer follows the port's layout again (an edit undone).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unmoved: Option<bool>,
    /// the key of the Board it sits in (ADR 0019); its rule is inside the
    /// Board's box. In the data folder's file, empty takes it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
}

/// the rule fields of an entry, all or none.
type Geometry = (Option<Role>, Anchor, [f32; 2], [f32; 2], Option<ScaleMode>, Option<Room>, Option<[f32; 4]>);

impl SavedLayerEntry {
    fn geometry(&self) -> Option<Geometry> {
        Some((self.role, self.anchor?, self.offset?, self.size?, self.scale, self.room, self.clip_padding))
    }

    fn set_geometry(&mut self, geometry: Option<Geometry>) {
        let (role, anchor, offset, size, scale, room, padding) = match geometry {
            Some((role, anchor, offset, size, scale, room, padding)) => (role, Some(anchor), Some(offset), Some(size), scale, room, padding),
            None => (None, None, None, None, None, None, None),
        };
        self.clip_padding = padding;
        (self.role, self.anchor, self.offset, self.size, self.scale, self.room) = (role, anchor, offset, size, scale, room);
    }

    /// a rule's fields, all of them.
    pub(crate) fn set_rule(&mut self, rule: LayerRule) {
        let padding = (rule.clip_padding != [0.0; 4]).then_some(rule.clip_padding);
        self.set_geometry(Some((Some(rule.role), rule.anchor, rule.offset, rule.size, Some(rule.scale), rule.room, padding)));
    }

    fn is_empty(&self) -> bool {
        self.name.is_none() && self.visible.is_none() && self.geometry().is_none() && self.unmoved.is_none() && self.board.is_none()
    }

    /// its rule, with the Role the port gives the layer when it names none.
    fn rule(&self, role: Role) -> Option<LayerRule> {
        let (saved_role, anchor, offset, size, scale, room, padding) = self.geometry()?;
        let rule = LayerRule::new(saved_role.unwrap_or(role), anchor, offset, size, scale.unwrap_or(ScaleMode::Fit), self.visible.unwrap_or(true));
        Some(LayerRule { room, clip_padding: padding.unwrap_or_default(), ..rule })
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SavedFolder {
    pub name: String,
    pub parts: Vec<String>,
    #[serde(default)]
    pub linked: bool,
    #[serde(default)]
    pub collapsed: bool,
}

/// an explicit navigation link between two Layers; in the data folder's
/// file, no `to` puts the port's back (its link or the game's own).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SavedLink {
    pub from: String,
    pub direction: NavigationDirection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// a layout's Scripted Menu edits as the game keeps them: by Screen and
/// part index.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scripted {
    pub overrides: Vec<(usize, usize, LayerRule)>,
    pub hidden: Vec<(usize, usize)>,
    pub orders: Vec<(usize, Vec<usize>)>,
    pub navigation: Vec<NavigationLink>,
    pub folders: Vec<EditorFolder>,
    pub names: Vec<EditorName>,
    /// each Screen's Safe Margin where it is not the default.
    pub margins: Vec<(usize, f32)>,
    /// each Control's Board: Screen, Control and Board part index.
    pub parents: Vec<(usize, usize, usize)>,
}

/// a Screen's Safe Margin when none is saved, in pixels.
pub const SAFE_MARGIN: f32 = 4.0;

fn role_of(screen: usize, index: usize) -> Role {
    scripted_layer_roles(screen).get(index).copied().unwrap_or(Role::Control)
}

/// where the Rust-placed Screens' folders are kept beside the Scripted
/// Menus' by index: past any Scripted Menu, in `RULED_SCREENS`' order.
const RULED_AT: usize = 1000;

/// each Rust-placed Screen's Layers, in `RULED_SCREENS`' order.
const RULED_LAYERS: [&[(&str, &str)]; 4] = [PauseRules::LAYERS, LoadingRules::LAYERS, DialogRules::LAYERS, CauldronRules::LAYERS];

/// the index a Screen's folders are kept under: a Scripted Menu's own, or a
/// Rust-placed Screen's, whose other edits are its rules.
pub fn folder_screen(name: &str) -> Option<usize> {
    scripted_screen_named(name).or_else(|| Some(RULED_AT + RULED_SCREENS.iter().position(|&ruled| ruled == name)?))
}

fn folder_screen_name(screen: usize) -> Option<&'static str> {
    scripted_screen_name(screen).or_else(|| RULED_SCREENS.get(screen.checked_sub(RULED_AT)?).copied())
}

fn ruled_layers(screen: usize) -> Option<&'static [(&'static str, &'static str)]> {
    RULED_LAYERS.get(screen.checked_sub(RULED_AT)?).copied()
}

fn folder_part(screen: usize, key: &str) -> Option<usize> {
    match ruled_layers(screen) {
        Some(layers) => layers.iter().position(|&(kept, _)| kept == key),
        None => scripted_layer_index(screen, key),
    }
}

/// one Screen's folders as indices, and those naming a Layer it has not.
fn folders_from(screen: usize, saved: &SavedScreen) -> (Vec<EditorFolder>, Option<Vec<SavedFolder>>) {
    let (mut folders, mut lost) = (Vec::new(), None);
    for folder in saved.folders.iter().flatten() {
        folders.push(EditorFolder {
            screen,
            name: folder.name.clone(),
            parts: folder.parts.iter().filter_map(|key| folder_part(screen, key)).collect(),
            linked: folder.linked,
            collapsed: folder.collapsed,
        });
        if folder.parts.iter().any(|key| folder_part(screen, key).is_none()) { lost.get_or_insert_with(Vec::new).push(folder.clone()); }
    }
    (folders, lost)
}

fn key_of(screen: usize, index: usize) -> Option<String> {
    if let Some(layers) = ruled_layers(screen) { return layers.get(index).map(|&(key, _)| key.to_owned()); }
    let key = zakuro_core::aim_mouse::scripted_layer_key(screen, index);
    if key.is_none() { log::warn!("layer {index} of Screen {screen} has no key; its edit is not saved"); }
    key
}

/// a whole layout (the port's, or the port's with the data folder's over
/// it) as indices, and what of it the port no longer has: whole Screens and
/// keys, as they were saved.
pub fn to_runtime(screens: &[SavedScreen]) -> (Scripted, Vec<SavedScreen>) {
    let mut scripted = Scripted::default();
    let mut missing = Vec::new();
    for saved in screens {
        // a Rust-placed Screen's Layers are read by `ruled_from`
        if RULED_SCREENS.contains(&saved.screen.as_str()) {
            let Some(screen) = folder_screen(&saved.screen) else { continue };
            let (folders, lost) = folders_from(screen, saved);
            scripted.folders.extend(folders);
            if lost.is_some() { missing.push(SavedScreen { screen: saved.screen.clone(), folders: lost, ..SavedScreen::default() }); }
            continue;
        }
        let Some(screen) = scripted_screen_named(&saved.screen) else {
            log::warn!("menu-layout.toml names a Screen the port has not, {:?}; kept, applied to nothing", saved.screen);
            missing.push(saved.clone());
            continue;
        };
        let index = |key: &str| scripted_layer_index(screen, key);
        let mut lost = SavedScreen { screen: saved.screen.clone(), ..SavedScreen::default() };
        for entry in &saved.layers {
            let Some(part) = index(&entry.key) else {
                lost.layers.push(entry.clone());
                continue;
            };
            if let Some(rule) = entry.rule(role_of(screen, part)) { scripted.overrides.push((screen, part, rule)); }
            if entry.visible == Some(false) { scripted.hidden.push((screen, part)); }
            if let Some(board) = entry.board.as_deref().filter(|board| !board.is_empty()) {
                match index(board) {
                    Some(board) => scripted.parents.push((screen, part, board)),
                    None => log::warn!("{}'s {} sits in a Board the port has not, {board:?}", saved.screen, entry.key),
                }
            }
            if let Some(name) = entry.name.clone().filter(|name| !name.is_empty()) { scripted.names.push(EditorName { screen, part, name }); }
        }
        if let Some(order) = saved.order.as_ref().filter(|order| !order.is_empty()) {
            scripted.orders.push((screen, order.iter().filter_map(|key| index(key)).collect()));
            if order.iter().any(|key| index(key).is_none()) { lost.order = Some(order.clone()); }
        }
        if let Some(margin) = saved.safe_margin { scripted.margins.push((screen, margin)); }
        let (folders, lost_folders) = folders_from(screen, saved);
        scripted.folders.extend(folders);
        lost.folders = lost_folders;
        for link in &saved.navigation {
            match (index(&link.from), link.to.as_deref().map(index)) {
                (Some(from), Some(Some(to))) => scripted.navigation.push(NavigationLink { screen, from, direction: link.direction, to }),
                (_, None) => {}
                _ => lost.navigation.push(link.clone()),
            }
        }
        if lost != (SavedScreen { screen: saved.screen.clone(), ..SavedScreen::default() }) { missing.push(lost); }
    }
    (scripted, missing)
}

/// the keys a layout names on a Screen that the port no longer has, for
/// the editor's list.
pub fn missing_keys(missing: &[SavedScreen], screen: usize) -> Vec<String> {
    let Some(name) = folder_screen_name(screen) else { return Vec::new() };
    let mut keys: Vec<String> = Vec::new();
    for lost in missing.iter().filter(|lost| lost.screen == name) {
        let index = |key: &String| folder_part(screen, key);
        let all = lost.layers.iter().map(|entry| &entry.key)
            .chain(lost.order.iter().flatten())
            .chain(lost.folders.iter().flatten().flat_map(|folder| folder.parts.iter()))
            .chain(lost.navigation.iter().flat_map(|link| std::iter::once(&link.from).chain(link.to.as_ref())));
        for key in all.filter(|key| index(key).is_none()) {
            if !keys.contains(key) { keys.push(key.clone()); }
        }
    }
    keys
}

/// the game's edits as a whole layout by name, with what the port no
/// longer has (`to_runtime`'s second half) kept where it was.
pub fn from_runtime(scripted: &Scripted, missing: &[SavedScreen]) -> Vec<SavedScreen> {
    let mut screens: BTreeMap<usize, SavedScreen> = BTreeMap::new();
    let mut entries: BTreeMap<(usize, usize), SavedLayerEntry> = BTreeMap::new();
    fn entry(entries: &mut BTreeMap<(usize, usize), SavedLayerEntry>, screen: usize, part: usize) -> Option<&mut SavedLayerEntry> {
        let key = key_of(screen, part)?;
        Some(entries.entry((screen, part)).or_insert_with(|| SavedLayerEntry { key, ..SavedLayerEntry::default() }))
    }
    for &(screen, part, rule) in &scripted.overrides {
        if let Some(entry) = entry(&mut entries, screen, part) {
            entry.set_rule(rule);
        }
    }
    for &(screen, part) in &scripted.hidden {
        if let Some(entry) = entry(&mut entries, screen, part) { entry.visible = Some(false); }
    }
    for &(screen, part, board) in &scripted.parents {
        let Some(board) = key_of(screen, board) else { continue };
        if let Some(entry) = entry(&mut entries, screen, part) { entry.board = Some(board); }
    }
    for name in &scripted.names {
        if let Some(entry) = entry(&mut entries, name.screen, name.part) { entry.name = Some(name.name.clone()); }
    }
    fn saved(screens: &mut BTreeMap<usize, SavedScreen>, screen: usize) -> Option<&mut SavedScreen> {
        let name = folder_screen_name(screen)?;
        Some(screens.entry(screen).or_insert_with(|| SavedScreen { screen: name.to_owned(), ..SavedScreen::default() }))
    }
    for ((screen, _), entry) in entries {
        if let Some(saved) = saved(&mut screens, screen) { saved.layers.push(entry); }
    }
    for (screen, order) in &scripted.orders {
        let keys: Vec<String> = order.iter().filter_map(|&part| key_of(*screen, part)).collect();
        if let (Some(saved), false) = (saved(&mut screens, *screen), keys.is_empty()) { saved.order = Some(keys); }
    }
    for folder in &scripted.folders {
        let parts = folder.parts.iter().filter_map(|&part| key_of(folder.screen, part)).collect();
        if let Some(saved) = saved(&mut screens, folder.screen) {
            saved.folders.get_or_insert_with(Vec::new).push(SavedFolder { name: folder.name.clone(), parts, linked: folder.linked, collapsed: folder.collapsed });
        }
    }
    for &(screen, margin) in &scripted.margins {
        if let Some(saved) = saved(&mut screens, screen) { saved.safe_margin = Some(margin); }
    }
    for link in &scripted.navigation {
        let (Some(from), Some(to)) = (key_of(link.screen, link.from), key_of(link.screen, link.to)) else { continue };
        if let Some(saved) = saved(&mut screens, link.screen) { saved.navigation.push(SavedLink { from, direction: link.direction, to: Some(to) }); }
    }
    let mut screens: Vec<SavedScreen> = screens.into_values().collect();
    for lost in missing {
        let Some(at) = screens.iter().position(|saved| saved.screen == lost.screen).or_else(|| {
            // a Screen the port has with nothing else edited, or one it has not
            folder_screen(&lost.screen).map_or(true, |_| lost.layers.len() + lost.navigation.len() > 0).then(|| {
                screens.push(SavedScreen { screen: lost.screen.clone(), ..SavedScreen::default() });
                screens.len() - 1
            })
        }) else { continue };
        let saved = &mut screens[at];
        if folder_screen(&lost.screen).is_none() {
            *saved = lost.clone();
            continue;
        }
        saved.layers.extend(lost.layers.iter().cloned());
        saved.navigation.extend(lost.navigation.iter().cloned());
        // missing keys keep their place in an order the Screen still has
        if let (Some(order), Some(was)) = (saved.order.as_mut(), lost.order.as_ref()) {
            *order = splice(order, was);
        }
        // and their folder, while it is still there
        for was in lost.folders.iter().flatten() {
            if let Some(folder) = saved.folders.iter_mut().flatten().find(|folder| folder.name == was.name) {
                for key in &was.parts {
                    if !folder.parts.contains(key) { folder.parts.push(key.clone()); }
                }
            }
        }
    }
    screens
}

/// `now` with the keys of `was` it lacks put back, each after the key
/// before it in `was` (at the front when none is).
fn splice(now: &[String], was: &[String]) -> Vec<String> {
    let mut order = now.to_vec();
    for (at, key) in was.iter().enumerate() {
        if order.contains(key) { continue; }
        let after = was[..at].iter().rev().find_map(|before| order.iter().position(|kept| kept == before));
        order.insert(after.map_or(0, |after| after + 1), key.clone());
    }
    order
}

fn by_key(layers: &[SavedLayerEntry]) -> BTreeMap<&str, &SavedLayerEntry> {
    layers.iter().map(|entry| (entry.key.as_str(), entry)).collect()
}

/// what `full` changes over `base`, both whole layouts: per Layer its rule,
/// visibility and name, per Screen its order and folders, per Control and
/// direction its link.
pub fn diff(full: &[SavedScreen], base: &[SavedScreen]) -> Vec<SavedScreen> {
    let empty = SavedScreen::default();
    let mut names: Vec<&str> = full.iter().map(|saved| saved.screen.as_str()).collect();
    for saved in base { if !names.contains(&saved.screen.as_str()) { names.push(&saved.screen); } }
    let mut edits = Vec::new();
    for name in names {
        let now = full.iter().find(|saved| saved.screen == name).unwrap_or(&empty);
        let was = base.iter().find(|saved| saved.screen == name).unwrap_or(&empty);
        let mut edit = SavedScreen { screen: name.to_owned(), ..SavedScreen::default() };
        let (now_layers, was_layers) = (by_key(&now.layers), by_key(&was.layers));
        let mut keys: Vec<&str> = now.layers.iter().map(|entry| entry.key.as_str()).collect();
        for entry in &was.layers { if !keys.contains(&entry.key.as_str()) { keys.push(&entry.key); } }
        for key in keys {
            let blank = SavedLayerEntry::default();
            let (a, b) = (now_layers.get(key).copied().unwrap_or(&blank), was_layers.get(key).copied().unwrap_or(&blank));
            let mut entry = SavedLayerEntry { key: key.to_owned(), ..SavedLayerEntry::default() };
            // a rule is only ever replaced: the editor has no way back to none
            if a.geometry().is_some() && a.geometry() != b.geometry() { entry.set_geometry(a.geometry()); }
            // an edit undone back to the port's layout
            if a.geometry().is_none() && b.geometry().is_some() { entry.unmoved = Some(true); }
            if a.visible.unwrap_or(true) != b.visible.unwrap_or(true) { entry.visible = Some(a.visible.unwrap_or(true)); }
            if a.name != b.name { entry.name = Some(a.name.clone().unwrap_or_default()); }
            if a.board != b.board { entry.board = Some(a.board.clone().unwrap_or_default()); }
            if !entry.is_empty() { edit.layers.push(entry); }
        }
        if now.order != was.order { edit.order = Some(now.order.clone().unwrap_or_default()); }
        // a folder only opened or closed is no edit: the list still follows
        // the port's
        let unfolded = |saved: &SavedScreen| -> Vec<SavedFolder> {
            saved.folders.iter().flatten().map(|folder| SavedFolder { collapsed: false, ..folder.clone() }).collect()
        };
        if unfolded(now) != unfolded(was) {
            edit.folders = Some(now.folders.clone().unwrap_or_default());
        }
        if now.safe_margin.unwrap_or(SAFE_MARGIN) != was.safe_margin.unwrap_or(SAFE_MARGIN) {
            edit.safe_margin = Some(now.safe_margin.unwrap_or(SAFE_MARGIN));
        }
        for link in &now.navigation {
            if !was.navigation.contains(link) { edit.navigation.push(link.clone()); }
        }
        for link in &was.navigation {
            if !now.navigation.iter().any(|kept| kept.from == link.from && kept.direction == link.direction) {
                edit.navigation.push(SavedLink { from: link.from.clone(), direction: link.direction, to: None });
            }
        }
        if edit != (SavedScreen { screen: name.to_owned(), ..SavedScreen::default() }) { edits.push(edit); }
    }
    edits
}

/// `edits` of an index-keyed file without the pieces, which it could not
/// have named: the port's own rules for them read as taken away.
pub fn forget_pieces(edits: &mut Vec<SavedScreen>) {
    for saved in edits.iter_mut() {
        let Some(screen) = scripted_screen_named(&saved.screen) else { continue };
        let pieces = scripted_split_layers(screen);
        saved.layers.retain(|entry| !pieces.iter().any(|(piece, _)| *piece == entry.key));
    }
    edits.retain(|saved| *saved != SavedScreen { screen: saved.screen.clone(), ..SavedScreen::default() });
}

/// `base`, a whole layout, with `edits` (`diff`'s) over it.
pub fn overlay(base: &[SavedScreen], edits: &[SavedScreen]) -> Vec<SavedScreen> {
    let mut screens = base.to_vec();
    for edit in edits {
        let at = screens.iter().position(|saved| saved.screen == edit.screen).unwrap_or_else(|| {
            screens.push(SavedScreen { screen: edit.screen.clone(), ..SavedScreen::default() });
            screens.len() - 1
        });
        let saved = &mut screens[at];
        for change in &edit.layers {
            let at = saved.layers.iter().position(|entry| entry.key == change.key).unwrap_or_else(|| {
                saved.layers.push(SavedLayerEntry { key: change.key.clone(), ..SavedLayerEntry::default() });
                saved.layers.len() - 1
            });
            let entry = &mut saved.layers[at];
            if change.geometry().is_some() { entry.set_geometry(change.geometry()); }
            if change.unmoved == Some(true) { entry.set_geometry(None); }
            if let Some(visible) = change.visible { entry.visible = (!visible).then_some(false); }
            if let Some(name) = &change.name { entry.name = Some(name.clone()).filter(|name| !name.is_empty()); }
            if let Some(board) = &change.board { entry.board = Some(board.clone()).filter(|board| !board.is_empty()); }
        }
        saved.layers.retain(|entry| !entry.is_empty());
        if let Some(order) = &edit.order { saved.order = Some(order.clone()).filter(|order| !order.is_empty()); }
        if let Some(folders) = &edit.folders { saved.folders = Some(folders.clone()).filter(|folders| !folders.is_empty()); }
        if let Some(margin) = edit.safe_margin { saved.safe_margin = Some(margin).filter(|&margin| margin != SAFE_MARGIN); }
        for link in &edit.navigation {
            saved.navigation.retain(|kept| !(kept.from == link.from && kept.direction == link.direction));
            if link.to.is_some() { saved.navigation.push(link.clone()); }
        }
    }
    screens.retain(|saved| *saved != SavedScreen { screen: saved.screen.clone(), ..SavedScreen::default() });
    screens
}

/// Layers split off an older one, which drew their picture until then: an
/// older file's edit of that one still places them (`inherit_splits`).
struct Split {
    screen: &'static str,
    /// the Layer that drew them.
    from: &'static str,
    /// the paper that hides `from` where the port puts it at the back of the
    /// Screen: a file that moves or hides the paper shows `from` again.
    under: Option<&'static str>,
    new: &'static [&'static str],
}

/// the number of a file whose Layers are split as below: 1 for `SPLITS`, 2
/// for the pieces the game side names (`scripted_split_layers`), 3 for those
/// of `SPLIT_AT_3` too, 4 for words placed with the art they lie on
/// (`scripted_word_bases`), 5 for `SPLIT_AT_5` (the Options family), 6 for
/// `SPLIT_AT_6` (the hubs), 7 for `SPLIT_AT_7` (File Select and Power
/// Portrait), 8 for Fiend's Cauldron's top picture pieces, 9 for Chapter
/// Results. Add one
/// when a later split needs an older file's edits carried over, and have
/// `inherit_splits` pass over what the file's number already covers.
pub const SPLITS_KNOWN: u32 = 9;
/// the Screens whose pieces came after a file numbered 2.
const SPLIT_AT_3: [&str; 2] = ["Profile Yes/No", "Birthday Entry"];
/// the Screens whose pieces came after a file numbered 4.
const SPLIT_AT_5: [&str; 7] = [
    "Options", "Other", "Controls", "Reticle/Camera", "Volume", "Profile", "SpotPass Dialog",
];
/// the Screens whose pieces came after a file numbered 5.
const SPLIT_AT_6: [&str; 5] = [
    "Solo Hub", "Arms Altar", "Practice Range", "Vault", "Armory — Gear",
];
/// the Screens whose pieces came after a file numbered 6.
const SPLIT_AT_7: [&str; 2] = [
    "File Select", "Power Portrait",
];
/// the Screens whose pieces came after a file numbered 8.
const SPLIT_AT_9: [&str; 1] = ["Chapter Results"];

/// Each outlined Control's top picture, until then the leftover's.
const SPLITS: &[Split] = &[
    Split { screen: "Options", from: "top-screen", under: Some("MenOptionTopUp0000:NN_U1000"), new: &["MenOptionTopUp0002", "MenOptionTopUp0003", "MenOptionTopUp0004"] },
    Split { screen: "Other", from: "top-screen", under: None, new: &["MenOptionOtherUp0002", "MenOptionOtherUp0003", "MenOptionOtherUp0004", "MenOptionOtherUp0005"] },
    Split { screen: "Controls", from: "top-screen", under: None, new: &["MenOptionControlUp0002", "MenOptionControlUp0003", "MenOptionControlUp0004",
        "MenOptionControlUp0005", "MenOptionControlUp0006", "MenOptionControlUp0007", "MenOptionControlUp0008", "MenOptionControlUp0009"] },
    Split { screen: "Reticle/Camera", from: "top-screen", under: None, new: &["MenOptionCtlTpnUp0003"] },
    Split { screen: "Volume", from: "top-screen", under: Some("MenOptionSoundUp0000:NN_U1000"), new: &["MenOptionSoundUp0002", "MenOptionSoundUp0003"] },
    Split { screen: "Profile", from: "top-screen", under: None, new: &["MenOptionNameUp0002"] },
    Split { screen: "Arms Altar", from: "top-screen", under: None, new: &["MenAlterUp0002", "MenAlterUp0003", "MenAlterUp0004", "MenAlterUp0005"] },
    Split { screen: "Armory — Gear", from: "details-card", under: None, new: &["MenEquipUp0003"] },
    Split { screen: "Practice Range", from: "top-screen", under: None, new: &["MenTrymissionUp0001", "MenTrymissionUp0005", "MenTrymissionUp0003"] },
    Split { screen: "Vault", from: "top-screen", under: None, new: &["MenCollectionTopUp0002", "MenCollectionTopUp0003", "MenCollectionTopUp0004",
        "MenCollectionTopUp0007", "MenCollectionTopUp0008", "MenCollectionTopUp0009", "MenCollectionTopUp0010"] },
    // titles and separate things drawn in one model with a picture or ornaments
    Split { screen: "Options", from: "MenOptionTopUp0000", under: None, new: &["MenOptionTopUp0000:PN_U00035", "MenOptionTopUp0000:NN_U00058+NN_U00060+NN_U00059+NN_U0009"] },
    Split { screen: "Other", from: "MenOptionTopUp0000", under: None, new: &["MenOptionTopUp0000:PN_U00035", "MenOptionTopUp0000:NN_U00058+NN_U00060+NN_U00059+NN_U0009"] },
    Split { screen: "Profile", from: "MenOptionTopUp0000", under: None, new: &["MenOptionTopUp0000:PN_U00035", "MenOptionTopUp0000:NN_U00058+NN_U00060+NN_U00059+NN_U0009"] },
    Split { screen: "Profile", from: "MenOptionNameUp0001", under: None, new: &["MenOptionNameUp0001:Book01"] },
    Split { screen: "Controls", from: "MenOptionControlUp0000", under: None, new: &["MenOptionControlUp0000:PN_U0003", "MenOptionControlUp0000:NN_U00058+NN_U00060+NN_U00059+NN_U0009"] },
    Split { screen: "Reticle/Camera", from: "MenOptionCtlTpnUp0000", under: None, new: &["MenOptionCtlTpnUp0000:PN_U0003", "MenOptionCtlTpnUp0000:NN_U00058+NN_U00060+NN_U00059+NN_U0009"] },
    Split { screen: "Volume", from: "MenOptionSoundUp0000", under: None, new: &["MenOptionSoundUp0000:PN_U0003", "MenOptionSoundUp0000:NN_U00058+NN_U00060+NN_U00059+NN_U0009"] },
    Split { screen: "Arms Altar", from: "MenAlterUp0001", under: None, new: &["MenAlterUp0001:NN_U0000"] },
    Split { screen: "Arms Altar", from: "top-screen", under: None, new: &["MenAlterUp0002:NN_U001", "MenAlterUp0003:NN_U0000", "MenAlterUp0004:NN_U0000"] },
    Split { screen: "Practice Range", from: "MenTrymissionUp0002", under: None, new: &["MenTrymissionUp0002:NN_U0022"] },
    Split { screen: "Practice Range", from: "top-screen", under: None, new: &["MenTrymissionUp0001:NN_U0004", "MenTrymissionUp0003:NN_U0022"] },
];

/// gives the Layers split off since a data-folder file was saved (`edits`,
/// over the port's `port`, by a build that knew the splits up to `known`)
/// the place, visibility and stacking of the Layer that drew them, so the
/// file looks as it did. A split Layer the file already names is left alone.
pub fn inherit_splits(edits: &mut [SavedScreen], port: &[SavedScreen], known: u32) {
    if known < 1 {
        for split in SPLITS {
            for edit in edits.iter_mut().filter(|edit| edit.screen == split.screen) {
                inherit(edit, port, split.from, split.under, split.new);
                // The leftover draws over the pictures named beside it, a
                // piece over the rest of its model.
                let leftover = matches!(split.from, "top-screen" | "details-card");
                if let Some(order) = &mut edit.order { list_beside(order, split.from, split.new, leftover); }
                for folder in edit.folders.iter_mut().flatten() { list_beside(&mut folder.parts, split.from, split.new, leftover); }
            }
        }
    }
    // before the pieces below: words on a moved card go with it, not with
    // the leftover they were drawn by
    if known < 4 {
        for edit in edits.iter_mut() { words_follow(edit, port, known); }
    } else if known < 9 {
        for edit in edits.iter_mut().filter(|edit| SPLIT_AT_9.contains(&edit.screen.as_str())) {
            words_follow(edit, port, known);
        }
    }
    if known < 9 {
        for edit in edits.iter_mut().filter(|edit| {
            known < 2
                || (known < 3 && SPLIT_AT_3.contains(&edit.screen.as_str()))
                || (known < 5 && SPLIT_AT_5.contains(&edit.screen.as_str()))
                || (known < 6 && SPLIT_AT_6.contains(&edit.screen.as_str()))
                || (known < 7 && SPLIT_AT_7.contains(&edit.screen.as_str()))
                || SPLIT_AT_9.contains(&edit.screen.as_str())
        }) {
            let Some(screen) = scripted_screen_named(&edit.screen) else { continue };
            let mut parents: Vec<(String, Vec<String>)> = Vec::new();
            for (piece, parent) in scripted_split_layers(screen) {
                match parents.iter_mut().find(|(known, _)| *known == parent) {
                    Some((_, pieces)) => pieces.push(piece),
                    None => parents.push((parent, vec![piece])),
                }
            }
            for (parent, pieces) in &parents {
                let pieces: Vec<&str> = pieces.iter().map(String::as_str).collect();
                inherit(edit, port, parent, None, &pieces);
                // Some pieces go under the rest and some over it: an order
                // that does not name them leaves that to the game side.
                for folder in edit.folders.iter_mut().flatten() { list_beside(&mut folder.parts, parent, &pieces, false); }
            }
        }
    }
    if known < 8 {
        const CAULDRON_PIECES: &[&str] = &["picture_paper", "picture_shading"];
        for edit in edits.iter_mut().filter(|edit| edit.screen == "Fiend's Cauldron") {
            inherit(edit, port, "top", None, CAULDRON_PIECES);
            for folder in edit.folders.iter_mut().flatten() {
                list_beside(&mut folder.parts, "top", CAULDRON_PIECES, false);
            }
        }
    }
}

/// gives each of `new` that `edit` does not name the place and visibility of
/// `from`, if `edit` names that one or the paper it is `under`.
fn inherit(edit: &mut SavedScreen, port: &[SavedScreen], from: &str, under: Option<&str>, new: &[&str]) {
    let names = |key: &str| edit.layers.iter().any(|entry| entry.key == key);
    if !names(from) && !under.is_some_and(names) { return; }
    let missing: Vec<&str> = new.iter().copied().filter(|key| !names(key)).collect();
    let whole = overlay(port, std::slice::from_ref(edit));
    let from = whole.iter().find(|saved| saved.screen == edit.screen)
        .and_then(|saved| saved.layers.iter().find(|entry| entry.key == from)).cloned().unwrap_or_default();
    for key in missing {
        let mut entry = SavedLayerEntry { key: key.to_owned(), visible: Some(from.visible != Some(false)), board: from.board.clone(), ..SavedLayerEntry::default() };
        entry.set_geometry(from.geometry());
        if from.geometry().is_none() { entry.unmoved = Some(true); }
        edit.layers.push(entry);
    }
}

/// gives the words `edit` does not name the place and visibility it gives
/// the art they lie on: Together's stats stayed where they were when the
/// card under them was moved. In a file from before the pieces (`known`
/// below 2) that art is still in the Layer it was split from.
fn words_follow(edit: &mut SavedScreen, port: &[SavedScreen], known: u32) {
    let Some(screen) = scripted_screen_named(&edit.screen) else { return };
    let bases = scripted_word_bases(screen);
    if bases.is_empty() { return; }
    let split = scripted_split_layers(screen);
    let whole = overlay(port, std::slice::from_ref(edit));
    for (word, base) in bases {
        let parent = split.iter().find(|(piece, _)| known < 2 && *piece == base).map(|(_, parent)| parent);
        // and into its folder, unless they are in one
        if let Some(folders) = edit.folders.as_mut().filter(|folders| !folders.iter().any(|folder| folder.parts.contains(&word))) {
            let beside = |folder: &SavedFolder| std::iter::once(&base).chain(parent).find(|key| folder.parts.contains(key)).cloned();
            if let Some((folder, key)) = folders.iter_mut().find_map(|folder| beside(folder).map(|key| (folder, key))) {
                list_beside(&mut folder.parts, &key, &[&word], false);
            }
        }
        if edit.layers.iter().any(|entry| entry.key == word) { continue; }
        let Some(from) = std::iter::once(&base).chain(parent).find_map(|key| edit.layers.iter().find(|entry| entry.key == *key)) else { continue };
        let mut entry = SavedLayerEntry { key: word, visible: from.visible, ..SavedLayerEntry::default() };
        // moved, or put back where the game has it
        if from.geometry().is_some() || from.unmoved == Some(true) {
            entry.board = from.board.clone();
            let placed = whole.iter().find(|saved| saved.screen == edit.screen).and_then(|saved| saved.layers.iter().find(|entry| entry.key == from.key));
            entry.set_geometry(placed.and_then(SavedLayerEntry::geometry));
            if entry.geometry().is_none() { entry.unmoved = Some(true); }
        }
        if entry != (SavedLayerEntry { key: entry.key.clone(), ..SavedLayerEntry::default() }) { edit.layers.push(entry); }
    }
}

/// names those of `new` that `list` leaves out right before or after `from`.
fn list_beside(list: &mut Vec<String>, from: &str, new: &[&str], before: bool) {
    let Some(at) = list.iter().position(|key| key == from) else { return };
    let new: Vec<String> = new.iter().filter(|&&key| !list.iter().any(|kept| kept == key)).map(|&key| key.to_owned()).collect();
    let at = if before { at } else { at + 1 };
    list.splice(at..at, new);
}

/// the Rust-placed Screens kept by name beside the Scripted Menus, each
/// Layer a whole rule (ADR 0019, step 5).
pub const RULED_SCREENS: [&str; 4] = [PauseRules::SCREEN, LoadingRules::SCREEN, DialogRules::SCREEN, CauldronRules::SCREEN];

/// a Rust-placed Screen's Layers as a whole layout entry, every Layer's
/// rule by key.
pub fn ruled_saved<T: RuledLayers>(rules: &T) -> SavedScreen {
    let layers = T::LAYERS.iter().zip(rules.rules()).map(|(&(key, _), rule)| SavedLayerEntry {
        key: key.to_owned(),
        visible: (!rule.visible).then_some(false),
        role: Some(rule.role),
        anchor: Some(rule.anchor),
        offset: Some(rule.offset),
        size: Some(rule.size),
        scale: Some(rule.scale),
        room: rule.room,
        ..SavedLayerEntry::default()
    }).collect();
    SavedScreen { screen: T::SCREEN.to_owned(), layers, ..SavedScreen::default() }
}

/// a Rust-placed Screen's rules from a whole layout: each Layer's saved
/// rule by key, the port's own default where it has none.
pub fn ruled_from<T: RuledLayers>(screens: &[SavedScreen]) -> T {
    let mut rules = T::default();
    let Some(saved) = screens.iter().find(|saved| saved.screen == T::SCREEN) else { return rules };
    for entry in &saved.layers {
        let Some(index) = T::LAYERS.iter().position(|&(key, _)| key == entry.key) else {
            log::warn!("menu-layout.toml names a Layer {} has not, {:?}; applied to nothing", T::SCREEN, entry.key);
            continue;
        };
        let port = rules.rule(index);
        let rule = entry.rule(port.role).unwrap_or(LayerRule { visible: entry.visible.unwrap_or(port.visible), ..port });
        rules.set_rule(index, rule);
    }
    rules
}

/// an index-keyed layout's 400-wide box as the rule it is now (ADR 0019).
pub fn legacy_rule(screen: usize, part: usize, to: [f32; 4]) -> LayerRule {
    LayerRule::from_box(role_of(screen, part), to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zakuro_core::aim_mouse::scripted_layer_keys;

    /// the Main Menu, its first two layers.
    fn main_menu() -> (usize, String, String) {
        let screen = scripted_screen_named("Main Menu").unwrap();
        let keys = scripted_layer_keys(screen);
        (screen, keys[0].clone(), keys[1].clone())
    }

    /// The committed layout, read here and not through layout_storage: the
    /// Android crate builds this file alone.
    fn port_layout() -> Vec<SavedScreen> {
        #[derive(serde::Deserialize)]
        struct Layout { screens: Vec<SavedScreen> }
        toml::from_str::<Layout>(include_str!("../../../kiu/menu-layout.toml")).expect("the port's layout reads").screens
    }

    /// a file saved before Together's Stats card was split, moving, hiding
    /// and foldering it, places its pieces with it; once saved again, the
    /// card moves alone.
    #[test]
    fn a_split_layers_pieces_follow_what_it_was_given_until_edited() {
        let port = port_layout();
        let card = "MenOnlineTopUp9999";
        let old: Wrapper = toml::from_str(r#"
            [[screens]]
            screen = "Together"
            folders = [{ name = "Stats", parts = ["MenOnlineTopUp9999"] }]
            [[screens.layers]]
            key = "MenOnlineTopUp9999"
            name = "My card"
            visible = false
            role = "Information"
            anchor = "top-left"
            offset = [20.0, 30.0]
            size = [200.0, 120.0]
            scale = "Fit"
        "#).unwrap();
        let screen = scripted_screen_named("Together").unwrap();
        let pieces: Vec<String> = scripted_split_layers(screen).into_iter().filter(|(_, parent)| parent == card).map(|(piece, _)| piece).collect();
        assert_eq!(pieces.len(), 8);
        let mut edits = old.screens;
        inherit_splits(&mut edits, &port, 1);
        let runtime = to_runtime(&overlay(&port, &edits)).0;
        let index = |key: &str| scripted_layer_index(screen, key).unwrap();
        let rule = |scripted: &Scripted, key: &str| scripted.overrides.iter().find(|&&(at, part, _)| (at, part) == (screen, index(key))).unwrap().2;
        assert_eq!(rule(&runtime, card).offset, [20.0, 30.0]);
        for piece in &pieces {
            assert_eq!(rule(&runtime, piece), rule(&runtime, card), "{piece}");
            assert!(runtime.hidden.contains(&(screen, index(piece))), "{piece}");
            assert!(runtime.folders.iter().any(|folder| folder.parts.contains(&index(piece))), "{piece}");
            assert!(!runtime.names.iter().any(|name| name.part == index(piece)), "{piece} keeps its own name");
        }
        // the words lie on the card: they go with it, though the leftover drew them
        let words: Vec<String> = scripted_word_bases(screen).into_iter().map(|(word, _)| word).collect();
        assert_eq!(words.len(), 6);
        for word in &words {
            assert_eq!(rule(&runtime, word), rule(&runtime, card), "{word}");
            assert!(runtime.hidden.contains(&(screen, index(word))), "{word}");
            assert!(runtime.folders.iter().any(|folder| folder.parts.contains(&index(word))), "{word}");
        }

        // Profile Yes/No and Birthday Entry were split after files numbered 2
        for name in SPLIT_AT_3 {
            let screen = scripted_screen_named(name).unwrap();
            let (card, words) = ("MenSelFileUp0001", "top-screen");
            let mut edits = vec![edited(name, card, Some(false), Some([20.0, 30.0])), edited("Together", "MenOnlineTopUp9999", None, Some([50.0, 60.0]))];
            let together = edits[1].clone();
            inherit_splits(&mut edits, &port, 2);
            assert_eq!(edits[1], together, "a file numbered 2 knows Together's pieces");
            let runtime = to_runtime(&overlay(&port, &edits)).0;
            let pieces = scripted_split_layers(screen);
            assert_eq!(pieces.iter().filter(|(_, parent)| parent == card).count(), 8, "{name}");
            assert_eq!(pieces.iter().filter(|(_, parent)| parent == words).count(), 6, "{name}");
            for (piece, parent) in &pieces {
                let at = (screen, scripted_layer_index(screen, piece).unwrap());
                let placed = runtime.overrides.iter().any(|&(at_screen, part, rule)| (at_screen, part) == at && rule.offset == [20.0, 30.0]);
                assert_eq!((runtime.hidden.contains(&at), placed), (parent == card, parent == card), "{name}: {piece}");
            }
        }

        // Options family screens were split after files numbered 4
        for name in SPLIT_AT_5 {
            let screen = scripted_screen_named(name).unwrap();
            let ornaments = match name {
                "Controls" => "MenOptionControlUp0000",
                "Reticle/Camera" => "MenOptionCtlTpnUp0000",
                "Volume" => "MenOptionSoundUp0000",
                _ => "MenOptionTopUp0000",
            };
            let mut edits = vec![
                edited(name, ornaments, Some(false), Some([15.0, 25.0])),
                edited("Together", "MenOnlineTopUp9999", None, Some([50.0, 60.0])),
            ];
            let together = edits[1].clone();
            inherit_splits(&mut edits, &port, 4);
            assert_eq!(edits[1], together, "a file numbered 4 knows Together's pieces");
            let runtime = to_runtime(&overlay(&port, &edits)).0;
            for (piece, parent) in scripted_split_layers(screen) {
                if parent != ornaments { continue; }
                let at = (screen, scripted_layer_index(screen, &piece).unwrap());
                assert!(runtime.hidden.contains(&at), "{name}: {piece} hides with {ornaments}");
                assert!(runtime.overrides.iter().any(|&(at_screen, part, rule)| (at_screen, part) == at && rule.offset == [15.0, 25.0]), "{name}: {piece} moves with {ornaments}");
            }
        }

        // Hub screens were split after files numbered 5
        for name in SPLIT_AT_6 {
            let screen = scripted_screen_named(name).unwrap();
            let parent_key = match name {
                "Solo Hub" => "MenSgHomeUp0001",
                "Arms Altar" => "MenAlterUp0000",
                "Practice Range" => "MenTrymissionUp0002",
                "Vault" => "MenCollectionTopUp0000",
                _ => "MenEquipUp0000",
            };
            let mut edits = vec![
                edited(name, parent_key, Some(false), Some([12.0, 18.0])),
                edited("Options", "MenOptionTopUp0000", None, Some([30.0, 40.0])),
            ];
            let options = edits[1].clone();
            inherit_splits(&mut edits, &port, 5);
            assert_eq!(edits[1], options, "a file numbered 5 knows Options' pieces");
            let runtime = to_runtime(&overlay(&port, &edits)).0;
            for (piece, parent) in scripted_split_layers(screen) {
                if parent != parent_key { continue; }
                let at = (screen, scripted_layer_index(screen, &piece).unwrap());
                assert!(runtime.hidden.contains(&at), "{name}: {piece} hides with {parent_key}");
                assert!(runtime.overrides.iter().any(|&(at_screen, part, rule)| (at_screen, part) == at && rule.offset == [12.0, 18.0]), "{name}: {piece} moves with {parent_key}");
            }
        }

        // a file that knows the pieces moves the card alone
        let mut edits = vec![edited("Together", card, None, Some([50.0, 60.0]))];
        let before = edits.clone();
        inherit_splits(&mut edits, &port, SPLITS_KNOWN);
        assert_eq!(edits, before);
    }

    /// Together's stats words go where a file puts the bar they lie on,
    /// unless it places them itself.
    #[test]
    fn stats_words_follow_the_bars_a_file_moved_without_them() {
        let port = port_layout();
        let screen = scripted_screen_named("Together").unwrap();
        let bases = scripted_word_bases(screen);
        let (card, leftover) = ("MenOnlineTopUp9999", "top-screen");
        let find = |screens: &[SavedScreen], key: &str| screens.iter().find(|saved| saved.screen == "Together")
            .and_then(|saved| saved.layers.iter().find(|entry| entry.key == key)).cloned().unwrap_or_default();
        let entry = |key: &str, visible, offset| edited("Together", key, visible, offset).layers.remove(0);
        let file = |layers: Vec<SavedLayerEntry>| vec![SavedScreen { screen: "Together".to_owned(), layers, ..SavedScreen::default() }];
        // a build that knew the pieces but left the words saved the bars alone
        for known in 1..4 {
            let mut layers = vec![entry(card, None, Some([190.0, 62.0]))];
            for (_, base) in bases.iter().filter(|_| known >= 2) {
                if !layers.iter().any(|entry| entry.key == *base) { layers.push(entry(base, None, Some([190.0, 62.0]))); }
            }
            // the one word it does place stays there
            layers.push(entry("words:stats-label-2", None, Some([7.0, 8.0])));
            let mut edits = file(layers);
            inherit_splits(&mut edits, &port, known);
            let whole = overlay(&port, &edits);
            for (word, base) in &bases {
                let to = if word == "words:stats-label-2" { [7.0, 8.0] } else { [190.0, 62.0] };
                assert_eq!(find(&whole, word).offset, Some(to), "{known}: {word}");
                assert_eq!(find(&whole, base).offset, Some([190.0, 62.0]), "{known}: {base}");
            }
            // done once
            let again = edits.clone();
            inherit_splits(&mut edits, &port, known);
            assert_eq!(edits, again);
        }
        // hidden bars hide their words, which are not moved by it
        let mut edits = file(vec![entry(&bases[0].1, Some(false), None)]);
        inherit_splits(&mut edits, &port, 3);
        for (word, base) in &bases {
            let kept = find(&edits, word);
            assert_eq!((kept.visible, kept.geometry()), ((*base == bases[0].1).then_some(false), None), "{word}");
        }
        // the card's paper moved alone, by a build that knew the bars, leaves them
        let mut edits = file(vec![entry(card, None, Some([190.0, 62.0]))]);
        let before = edits.clone();
        inherit_splits(&mut edits, &port, 3);
        assert_eq!(edits, before);
        // an old file that moved the leftover and the card: the words go with the card
        let mut edits = file(vec![entry(leftover, None, Some([1.0, 2.0])), entry(card, None, Some([190.0, 62.0]))]);
        inherit_splits(&mut edits, &port, 1);
        assert_eq!(find(&edits, "words:stats-number-3").offset, Some([190.0, 62.0]));
        // and with the leftover where only it moved
        let mut edits = file(vec![entry(leftover, None, Some([1.0, 2.0]))]);
        inherit_splits(&mut edits, &port, 1);
        assert_eq!(find(&edits, "words:stats-number-3").offset, Some([1.0, 2.0]));
        // the default has nothing to follow
        let mut edits = Vec::new();
        inherit_splits(&mut edits, &port, 0);
        assert!(edits.is_empty());
    }

    fn edited(screen: &str, key: &str, visible: Option<bool>, offset: Option<[f32; 2]>) -> SavedScreen {
        let mut entry = SavedLayerEntry { key: key.to_owned(), visible, ..SavedLayerEntry::default() };
        if let Some(offset) = offset { entry.set_rule(LayerRule::new(Role::Background, Anchor::TOP_LEFT, offset, [200.0, 120.0], ScaleMode::Fit, true)); }
        SavedScreen { screen: screen.to_owned(), layers: vec![entry], ..SavedScreen::default() }
    }

    /// every split names Layers the port has, each split off once.
    #[test]
    fn splits_name_layers_the_port_has() {
        for split in SPLITS {
            let screen = scripted_screen_named(split.screen).expect(split.screen);
            for key in split.new.iter().chain([&split.from]).chain(split.under.iter()) {
                assert!(scripted_layer_index(screen, key).is_some(), "{}: {key}", split.screen);
            }
        }
    }

    #[test]
    fn split_layers_take_an_older_files_edit_of_the_layer_that_drew_them() {
        let port = port_layout();
        let find = |screens: &[SavedScreen], screen: &str, key: &str| screens.iter().find(|saved| saved.screen == screen)
            .and_then(|saved| saved.layers.iter().find(|entry| entry.key == key)).cloned().unwrap_or_default();
        // moved: they move with it
        let mut edits = vec![edited("Vault", "top-screen", None, Some([10.0, 20.0]))];
        inherit_splits(&mut edits, &port, 0);
        let whole = overlay(&port, &edits);
        for key in ["MenCollectionTopUp0002", "MenCollectionTopUp0010"] {
            assert_eq!(find(&whole, "Vault", key).geometry(), find(&whole, "Vault", "top-screen").geometry(), "{key}");
            assert_eq!(find(&whole, "Vault", key).visible, None, "{key} shows");
        }
        // hidden, and shown again where the port hides it
        for (screen, key, visible) in [("Controls", "MenOptionControlUp0002", false), ("Other", "MenOptionOtherUp0002", true)] {
            let mut edits = vec![edited(screen, "top-screen", Some(visible), None)];
            inherit_splits(&mut edits, &port, 0);
            assert_eq!(find(&overlay(&port, &edits), screen, key).visible, (!visible).then_some(false), "{screen}");
        }
        // the paper that covered them is moved: they show where they were
        let mut edits = vec![edited("Options", "MenOptionTopUp0000:NN_U1000", None, Some([0.0, 0.0]))];
        inherit_splits(&mut edits, &port, 0);
        let whole = overlay(&port, &edits);
        assert_eq!(find(&whole, "Options", "MenOptionTopUp0002").geometry(), find(&port, "Options", "top-screen").geometry());
        assert_eq!(find(&whole, "Options", "MenOptionTopUp0002").visible, None);
        // an unrelated edit, or one that names an unsplit Layer itself, is left as it is
        for mut edits in [vec![edited("Vault", "hint", Some(false), None)], vec![edited("Vault", "MenCollectionTopUp0004", Some(false), None)]] {
            let before = edits.clone();
            inherit_splits(&mut edits, &port, 0);
            assert_eq!(edits, before);
        }
        // a title drawn in one model with its picture moves and hides with it
        let mut edits = vec![edited("Arms Altar", "MenAlterUp0001", Some(false), Some([10.0, 20.0]))];
        inherit_splits(&mut edits, &port, 0);
        let whole = overlay(&port, &edits);
        assert_eq!(find(&whole, "Arms Altar", "MenAlterUp0001:NN_U0000").geometry(), find(&whole, "Arms Altar", "MenAlterUp0001").geometry());
        assert_eq!(find(&whole, "Arms Altar", "MenAlterUp0001:NN_U0000").visible, Some(false));
        // stacked right under the leftover, once
        let mut edits = vec![SavedScreen { screen: "Profile".into(), order: Some(vec!["hint".into(), "top-screen".into()]), ..SavedScreen::default() }];
        inherit_splits(&mut edits, &port, 0);
        inherit_splits(&mut edits, &port, 0);
        assert_eq!(edits[0].order.as_deref().unwrap(), ["hint", "MenOptionNameUp0002", "top-screen"]);
    }

    fn sample() -> Scripted {
        let (screen, ..) = main_menu();
        Scripted {
            overrides: vec![(screen, 0, legacy_rule(screen, 0, [10.0, 20.0, 60.0, 40.0]))],
            hidden: vec![(screen, 1)],
            orders: vec![(screen, vec![1, 0, 2])],
            navigation: vec![NavigationLink { screen, from: 0, direction: NavigationDirection::Up, to: 1 }],
            folders: vec![EditorFolder { screen, name: "Pair".to_owned(), parts: vec![0, 1], linked: true, collapsed: false }],
            names: vec![EditorName { screen, part: 0, name: "Solo".to_owned() }],
            margins: vec![(screen, 6.0)],
            parents: vec![(screen, 2, 1)],
        }
    }

    #[test]
    fn a_layout_goes_by_name_and_comes_back_by_index() {
        let scripted = sample();
        let saved = from_runtime(&scripted, &[]);
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].screen, "Main Menu");
        let text = toml::to_string_pretty(&Wrapper { screens: saved.clone() }).expect("a layout writes");
        assert!(!text.contains("part ="), "indices were written: {text}");
        let read: Wrapper = toml::from_str(&text).expect("a layout reads");
        assert_eq!(read.screens, saved);
        let (back, missing) = to_runtime(&read.screens);
        assert!(missing.is_empty());
        assert_eq!(back, scripted);
    }

    #[derive(serde::Serialize, serde::Deserialize)]
    struct Wrapper { screens: Vec<SavedScreen> }

    #[test]
    fn only_changes_are_kept_over_the_ports_layout() {
        let base = from_runtime(&sample(), &[]);
        assert!(diff(&base, &base).is_empty(), "an untouched layout holds nothing");
        let (screen, first, second) = main_menu();
        let mut edited = sample();
        edited.hidden.clear();
        edited.overrides[0].2.offset[0] += 5.0;
        edited.navigation.clear();
        edited.orders.clear();
        let full = from_runtime(&edited, &[]);
        let edits = diff(&full, &base);
        assert_eq!(edits.len(), 1);
        let layers = &edits[0].layers;
        assert_eq!(layers.len(), 2, "{layers:?}");
        assert_eq!(layers.iter().find(|entry| entry.key == second).unwrap().visible, Some(true));
        assert!(layers.iter().find(|entry| entry.key == first).unwrap().offset.is_some());
        assert_eq!(edits[0].order, Some(Vec::new()), "back to the game's order");
        assert_eq!(edits[0].navigation, vec![SavedLink { from: first.clone(), direction: NavigationDirection::Up, to: None }]);
        assert_eq!(overlay(&base, &edits), full);
        // untouched layers follow the port when it changes
        let mut later = sample();
        later.overrides.push((screen, 2, legacy_rule(screen, 2, [1.0, 2.0, 3.0, 4.0])));
        let later = from_runtime(&later, &[]);
        let (merged, _) = to_runtime(&overlay(&later, &edits));
        assert!(merged.overrides.iter().any(|&(at, part, _)| (at, part) == (screen, 2)), "the port's new move is kept");
        assert!(merged.overrides.iter().any(|&(at, part, rule)| (at, part) == (screen, 0) && rule.offset == edited.overrides[0].2.offset));
    }

    #[test]
    fn text_padding_survives_a_layout_edit_and_reset() {
        let mut scripted = sample();
        let base = from_runtime(&scripted, &[]);
        assert!(!toml::to_string(&Wrapper { screens: base.clone() }).unwrap().contains("clip_padding"));
        scripted.overrides[0].2.clip_padding = [1.0, 2.0, 48.0, 0.0];
        let padded = from_runtime(&scripted, &[]);
        let text = toml::to_string(&Wrapper { screens: diff(&padded, &base) }).unwrap();
        let edits: Wrapper = toml::from_str(&text).unwrap();
        assert_eq!(to_runtime(&overlay(&base, &edits.screens)).0, scripted);
        assert_eq!(overlay(&padded, &diff(&base, &padded)), base);
    }

    /// a rule in a Room, with Fit both or Grow, is written and read back
    /// whole, and an edit to its Room alone is kept over the port's.
    #[test]
    fn a_rule_in_a_room_is_saved_whole() {
        use zakuro_core::aim_mouse::{Edge, Room};
        let room = Room { left: Edge { share: 0.5, px: 6.0 }, top: Edge { share: 0.0, px: 6.0 }, right: Edge { share: 1.0, px: -6.0 }, bottom: Edge::END, size: [400.0, 234.0] };
        for scale in [ScaleMode::FitBoth, ScaleMode::Grow] {
            let mut scripted = sample();
            scripted.overrides[0].2 = LayerRule { scale, ..scripted.overrides[0].2 }.in_room(room);
            let saved = from_runtime(&scripted, &[]);
            let text = toml::to_string_pretty(&Wrapper { screens: saved.clone() }).expect("a layout writes");
            assert!(text.contains("[screens.layers.room]") && text.contains(scale.name()), "{text}");
            let read: Wrapper = toml::from_str(&text).expect("a layout reads");
            assert_eq!(to_runtime(&read.screens).0, scripted);
            // the Room moved alone is an edit
            let mut edited = scripted.clone();
            edited.overrides[0].2.room = Some(Room { right: Edge { share: 1.0, px: -20.0 }, ..room });
            let edits = diff(&from_runtime(&edited, &[]), &saved);
            assert_eq!(to_runtime(&overlay(&saved, &edits)).0.overrides, edited.overrides);
        }
    }

    /// an edit undone back to the port's layout is saved as such, and the
    /// port's rule is gone from the merged layout.
    #[test]
    fn an_undone_edit_takes_the_ports_rule_away() {
        let base = from_runtime(&sample(), &[]);
        let (screen, first, _) = main_menu();
        let mut undone = sample();
        undone.overrides.clear();
        let full = from_runtime(&undone, &[]);
        let edits = diff(&full, &base);
        assert_eq!(edits[0].layers.iter().find(|entry| entry.key == first).unwrap().unmoved, Some(true));
        let (merged, _) = to_runtime(&overlay(&base, &edits));
        assert!(!merged.overrides.iter().any(|&(at, part, _)| (at, part) == (screen, 0)));
    }

    #[test]
    fn a_key_the_port_has_not_is_kept_and_listed() {
        let (screen, first, _) = main_menu();
        let mut saved = from_runtime(&sample(), &[]);
        saved[0].layers.push(SavedLayerEntry { key: "MenGoneBt0000".to_owned(), visible: Some(false), ..SavedLayerEntry::default() });
        saved[0].order.as_mut().unwrap().insert(1, "MenGoneBt0000".to_owned());
        saved.push(SavedScreen { screen: "A Screen long gone".to_owned(), order: Some(vec!["x".to_owned()]), ..SavedScreen::default() });
        let (scripted, missing) = to_runtime(&saved);
        assert_eq!(scripted, sample(), "the missing key applies to nothing");
        assert_eq!(missing_keys(&missing, screen), vec!["MenGoneBt0000".to_owned()]);
        let again = from_runtime(&scripted, &missing);
        assert_eq!(again, saved, "the missing key and Screen were written again");
        let _ = first;
    }

    #[test]
    fn rest_splits_carry_edits_from_a_splits_6_file_only_for_split_at_7() {
        let mut edits = vec![
            SavedScreen {
                screen: "File Select".to_owned(),
                layers: vec![SavedLayerEntry {
                    key: "player-information-board".to_owned(),
                    visible: Some(false),
                    ..SavedLayerEntry::default()
                }],
                ..SavedScreen::default()
            },
            SavedScreen {
                screen: "Power Portrait".to_owned(),
                layers: vec![SavedLayerEntry {
                    key: "MenColPazUp0000:NN_U1101".to_owned(),
                    visible: Some(false),
                    ..SavedLayerEntry::default()
                }],
                ..SavedScreen::default()
            },
            SavedScreen {
                screen: "Vault".to_owned(),
                layers: vec![SavedLayerEntry {
                    key: "MenCollectionTopUp0000".to_owned(),
                    visible: Some(false),
                    ..SavedLayerEntry::default()
                }],
                ..SavedScreen::default()
            },
        ];
        inherit_splits(&mut edits, &[], 6);
        let keys = |name: &str| -> Vec<&str> {
            edits.iter().find(|s| s.screen == name).unwrap().layers.iter().map(|e| e.key.as_str()).collect()
        };
        for piece in ["words:play-time", "words:player-name", "words:completion", "words:current-chapter"] {
            assert!(keys("File Select").contains(&piece), "File Select inherited {piece}");
        }
        for piece in [
            "MenColPazUp0000:NN_U1101@frame-right",
            "MenColPazUp0000:NN_U1101@frame-top",
            "MenColPazUp0000:NN_U1101@frame-bottom",
            "MenColPazUp0000:NN_U1101@green-board",
        ] {
            assert!(keys("Power Portrait").contains(&piece), "Power Portrait inherited {piece}");
        }
        assert_eq!(keys("Vault"), vec!["MenCollectionTopUp0000"], "other screens are not touched at known=6");
    }

    #[test]
    fn cauldron_splits_carry_edits_from_a_splits_7_file() {
        let mut edits = vec![
            SavedScreen {
                screen: "Fiend's Cauldron".to_owned(),
                layers: vec![SavedLayerEntry {
                    key: "top".to_owned(),
                    visible: Some(false),
                    ..SavedLayerEntry::default()
                }],
                ..SavedScreen::default()
            },
            SavedScreen {
                screen: "File Select".to_owned(),
                layers: vec![SavedLayerEntry {
                    key: "player-information-board".to_owned(),
                    visible: Some(false),
                    ..SavedLayerEntry::default()
                }],
                ..SavedScreen::default()
            },
        ];
        inherit_splits(&mut edits, &[], 7);
        let keys = |name: &str| -> Vec<&str> {
            edits.iter().find(|s| s.screen == name).unwrap().layers.iter().map(|e| e.key.as_str()).collect()
        };
        assert!(keys("Fiend's Cauldron").contains(&"picture_paper"));
        assert!(keys("Fiend's Cauldron").contains(&"picture_shading"));
        assert_eq!(keys("File Select"), vec!["player-information-board"], "other screens are not touched at known=7");
    }

    #[test]
    fn chapter_results_splits_carry_edits_from_a_splits_8_file() {
        let mut edits = vec![
            SavedScreen {
                screen: "Chapter Results".to_owned(),
                layers: vec![
                    SavedLayerEntry {
                        key: "MenOnlineRsltteUp0001:bg_play+kazari".to_owned(),
                        visible: Some(false),
                        ..SavedLayerEntry::default()
                    },
                    SavedLayerEntry {
                        key: "MenOnlineRsltteUp*".to_owned(),
                        visible: Some(false),
                        ..SavedLayerEntry::default()
                    },
                    SavedLayerEntry {
                        key: "details-card".to_owned(),
                        visible: Some(false),
                        ..SavedLayerEntry::default()
                    },
                ],
                ..SavedScreen::default()
            },
            SavedScreen {
                screen: "File Select".to_owned(),
                layers: vec![SavedLayerEntry {
                    key: "player-information-board".to_owned(),
                    visible: Some(false),
                    ..SavedLayerEntry::default()
                }],
                ..SavedScreen::default()
            },
        ];
        inherit_splits(&mut edits, &[], 8);
        let keys = |name: &str| -> Vec<&str> {
            edits.iter().find(|s| s.screen == name).unwrap().layers.iter().map(|e| e.key.as_str()).collect()
        };
        for piece in [
            "MenOnlineRsltteUp0001:kazari",
            "MenOnlineRsltteUp0002:bg_special+spark_02+waku",
            "MenOnlineRsltteUp0003:NN_U3001+NN_U9003",
            "MenOnlineRsltteUp0010:help",
            "words:reward-kind",
            "words:reward-name",
            "words:reward-value",
        ] {
            assert!(keys("Chapter Results").contains(&piece), "Chapter Results inherited {piece}");
        }
        assert_eq!(keys("File Select"), vec!["player-information-board"], "other screens are not touched at known=8");
    }
}
