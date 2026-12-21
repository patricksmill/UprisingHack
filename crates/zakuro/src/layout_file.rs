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
    scripted_layer_index, scripted_layer_roles, scripted_screen_name, scripted_screen_named, Anchor, CauldronRules, DialogRules, LayerRule,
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

fn key_of(screen: usize, index: usize) -> Option<String> {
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
        if RULED_SCREENS.contains(&saved.screen.as_str()) { continue; }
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
        for folder in saved.folders.iter().flatten() {
            scripted.folders.push(EditorFolder {
                screen,
                name: folder.name.clone(),
                parts: folder.parts.iter().filter_map(|key| index(key)).collect(),
                linked: folder.linked,
                collapsed: folder.collapsed,
            });
            if folder.parts.iter().any(|key| index(key).is_none()) { lost.folders.get_or_insert_with(Vec::new).push(folder.clone()); }
        }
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
    let Some(name) = scripted_screen_name(screen) else { return Vec::new() };
    let mut keys: Vec<String> = Vec::new();
    for lost in missing.iter().filter(|lost| lost.screen == name) {
        let index = |key: &String| scripted_layer_index(screen, key);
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
        let name = scripted_screen_name(screen)?;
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
            scripted_screen_named(&lost.screen).map_or(true, |_| lost.layers.len() + lost.navigation.len() > 0).then(|| {
                screens.push(SavedScreen { screen: lost.screen.clone(), ..SavedScreen::default() });
                screens.len() - 1
            })
        }) else { continue };
        let saved = &mut screens[at];
        if scripted_screen_named(&lost.screen).is_none() {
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
        if now.folders.clone().unwrap_or_default() != was.folders.clone().unwrap_or_default() {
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
}
