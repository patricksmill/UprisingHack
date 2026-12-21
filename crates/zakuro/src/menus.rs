//! the Setup Screen, the menu over a game and the settings, drawn w/ egui

mod look;
mod move_data;
mod setup;
pub mod guides;

pub use move_data::{MoveData, MoveState};
pub use setup::{Built, Setup};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

use egui::{Align, Color32, Layout, RichText, Vec2};
use winit::keyboard::KeyCode;
use zakuro_core::aim_mouse::layer_rule::{Anchor, Horizontal, LayerRule, Role, Room, ScaleMode, Vertical, DESIGN_HEIGHT, DESIGN_WIDTH};
use zakuro_core::aim_mouse::NavigationDirection;
use zakuro_core::services::keyboard::Request;

use crate::library::{Game, Library, ICON_SIZE};
use crate::recompile::{Job, Stage, Wanted};
use crate::settings::{
    game_key, CameraSource, Filter, FrameRate, GameSettings, Language, MicrophoneSource, Orientation, Presentation, Renderer, Screens, Settings, Stereo3d, TopShape,
};

/// what the Debug window shows of the running game
pub struct DebugView {
    pub live: zakuro_core::aim_mouse::debug_tool::Live,
    pub invincible: bool,
    pub full_health: bool,
    /// each story chapter's parts, Chapter 1's first
    pub parts: Vec<Vec<zakuro_core::aim_mouse::debug_tool::Stage>>,
    /// the chapter the Fiend's Cauldron will start, while it's up
    pub cauldron: Option<u8>,
    /// why Warp can't go now
    pub refused: Option<&'static str>,
    pub warping: bool,
}

/// a game's Mods as its Mod List shows them
#[derive(Debug, Clone)]
pub struct ModList {
    pub wanted: Wanted,
    pub name: String,
    /// top of the Load Order first
    pub mods: Vec<zakuro_core::mods::Mod>,
    pub conflicts: Vec<zakuro_core::mods::Conflict>,
    /// the enabled Mods changing the code when the list was opened or last recompiled, to tell when a recompile is wanted
    pub code_at_open: Vec<String>,
    /// the name the loose files' Mod gets when they're moved into one
    pub gather_name: String,
}

impl ModList {
    pub fn new(wanted: Wanted, name: String, mods: Vec<zakuro_core::mods::Mod>) -> ModList {
        let conflicts = zakuro_core::mods::conflicts(&mods);
        let code_at_open = code_mods(&mods);
        ModList { wanted, name, mods, conflicts, code_at_open, gather_name: String::new() }
    }
}

/// how long Kid Icarus: Uprising's own code.bin is (USA). The C-Stick &
/// Gyro Patch's is longer, its code added after the game's.
const KIU_CODE_SIZE: u64 = 0x00C6_4000;

/// does a Kid Icarus Mod bring a code.bin longer than the game's, code
/// added to it, as the C-Stick & Gyro Patch does
fn grown_code(each: &zakuro_core::mods::Mod) -> bool {
    [each.dir.join("exefs").join("code.bin"), each.dir.join("code.bin")]
        .iter()
        .find_map(|path| std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file))
        .is_some_and(|metadata| metadata.len() > KIU_CODE_SIZE)
}

/// the enabled Mods changing the code, top first
fn code_mods(mods: &[zakuro_core::mods::Mod]) -> Vec<String> {
    mods.iter().filter(|each| each.enabled && each.changes_code()).map(|each| each.name.clone()).collect()
}

/// what the user asked for
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Play(PathBuf),
    /// pick the Kid Icarus dump to remember and boot
    ChooseDump,
    /// cross-compile the remembered dump into an Android ARM64 .so
    ExportAndroid,
    /// cancel the in-progress Android ARM64 export
    CancelAndroidExport,
    /// dismiss the finished Android ARM64 export dialog
    CloseAndroidExport,
    /// copy the data the Move Data Window found into UserData
    MoveData,
    /// stop that copy, leaving everything as it was
    CancelMoveData,
    /// leave the system's folders be and start with an empty UserData
    StartFresh,
    /// recompile these games of the library, one after another
    Recompile(Vec<Wanted>),
    /// download a compiler, then recompile these games of the library w/ it
    DownloadCompiler(Vec<Wanted>),
    /// recompile these games w/ the slower compiler there is, not downloading one
    KeepCompiler(Vec<Wanted>),
    /// open the Mod List of this game of the library
    Mods(Wanted),
    /// show the mods folder of the game w/ this program id
    ModsFolder(u64),
    /// keep these mods, top first, as the Load Order of the game w/ this program id
    SaveMods(u64, Vec<zakuro_core::mods::Mod>),
    /// move the loose files of this game's mods folder into a Mod of this name
    GatherLoose(Wanted, String),
    /// stop recompiling the game w/ this id, or waiting to
    CancelRecompile(u64),
    /// leave only the game recompiling now, none of those waiting
    #[allow(dead_code)]
    CancelWaiting,
    #[allow(dead_code)]
    ChooseFolder,
    /// the library's background, which only the hidden library showed
    #[allow(dead_code)]
    ChooseBackground,
    /// pick the picture the cameras see
    ChooseCameraPicture,
    /// save the game's state to the chosen slot, or load it from there
    SaveState,
    LoadState,
    /// open a room and join it, join someone else's, or leave the one joined
    HostRoom,
    JoinRoom,
    LeaveRoom,
    /// take part in the Download Play offer at this place in the list, or leave the one taken part in
    DlpJoin(usize),
    DlpLeave,
    #[allow(dead_code)]
    Rescan,
    Resume,
    Reset,
    Library,
    Fullscreen,
    /// copy what a report on the game needs
    CopyReport,
    Quit,
    /// the settings changed, to save and apply
    Settings,
    /// close the game's keyboard w/ this text and the button pressed
    Keyboard(String, usize),
    /// turn the running game's cheat at this index on or off
    Cheat(usize, bool),
    /// add a cheat, its name and its code, to the running game
    AddCheat(String, String),
    /// read the running game's cheats from their file again
    ReloadCheats,
    /// show the cheats folder (no judgment)
    CheatsFolder,
    /// the Debug window's invincibility, full health, banked hearts and warp
    DebugInvincible(bool),
    DebugFullHealth(bool),
    DebugHearts(u32),
    DebugWarp(zakuro_core::aim_mouse::debug_tool::Stage),
    DebugCauldronChapter(u8),
    /// a Scripted Menu layer moved by the editor.
    EditorLayer(usize, [f32; 4]),
    /// a Scripted Menu layer's rule from the inspector, a snap or undo;
    /// none returns it to the port's layout.
    EditorLayerRule(usize, Option<LayerRule>),
    /// puts a Scripted Menu Control in a Board, or takes it out.
    EditorLayerParent(usize, Option<usize>),
    /// a Scripted Menu layer hidden or shown again by the editor.
    EditorLayerVisible(usize, bool),
    /// a Scripted Menu's layers restacked by the editor, front to back by
    /// index: they draw in that order and the front-most takes the pointer.
    /// Empty goes back to the game's own order.
    EditorLayerOrder(Vec<usize>),
    /// an explicit navigation link set for a Control, or removed for the
    /// game's native behavior.
    EditorNavigationLink(usize, NavigationDirection, Option<usize>),
    /// write a Scripted Menu layer's textures into the texture pack folder
    /// and open them, to be painted over at a higher resolution.
    EditorOpenTexture(usize),
    /// keep the dev editor's Scripted Menu moves, hidden layers and
    /// navigation links.
    SaveLayout,
    /// Check all widths for the edited Scripted Menu (`Menus::width_problems`).
    CheckWidths,
}

pub use crate::layout_file::{EditorFolder, EditorName};

/// the edited Screen as it was before one edit: every layer's box and
/// visibility, and its folders.
#[derive(Clone, Debug, PartialEq)]
struct EditorSnapshot {
    layers: Vec<[f32; 4]>,
    /// each Scripted Menu layer's own rule, none for one not edited.
    rules: Vec<Option<LayerRule>>,
    /// the Screen's Safe Margin.
    margin: f32,
    /// each layer's Board.
    parents: Vec<Option<usize>>,
    visibility: Vec<bool>,
    order: Vec<usize>,
    folders: Vec<EditorFolder>,
    names: Vec<EditorName>,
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

/// the layout editor's panel as the canvas left it this frame, for the
/// popped-out window to show.
struct PendingPanel {
    layers: Vec<(String, [f32; 4])>,
    visibility: Vec<bool>,
    navigation_controls: Vec<(usize, [Option<usize>; 4])>,
    navigation_directions: [bool; 4],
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

/// what the frame rate over the game reads: the game's own frames a second,
/// or, in High Refresh Mode, the host's pictures and the game's frames
/// apart so dropped pictures and dropped frames can be told apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FpsReadout {
    /// the game's frames a second.
    Game(f32),
    /// pictures the host showed a second and frames the game ran.
    Split { shown: f32, game: f32 },
}

impl FpsReadout {
    /// the readout for a mode: High Refresh Mode shows the host's pictures
    /// and the game's frames apart.
    pub fn new(high_refresh: bool, shown: f32, game: f32) -> FpsReadout {
        if high_refresh { FpsReadout::Split { shown, game } } else { FpsReadout::Game(game) }
    }

    /// the line the overlay shows.
    pub fn text(self) -> String {
        match self {
            FpsReadout::Game(fps) => format!("{fps:.0} fps"),
            FpsReadout::Split { shown, game } => format!("{shown:.0} shown / {game:.0} game"),
        }
    }
}

#[derive(Default)]
pub struct Menus {
    /// the menu over a running game
    pub menu_open: bool,
    /// the Paused menu was drawn last frame, so a fresh opening starts on its Paused tab
    pause_shown: bool,
    /// the developer layout editor over the game.
    pub editor_open: bool,
    /// live guest FCRAM & Vulkan VRAM diagnostics overlay.
    pub memory_open: bool,
    /// the selected Scripted Menu layer and whether its corner is dragged.
    pub editor_layer: Option<usize>,
    /// every selected layer, the primary one included; Ctrl or Shift adds.
    editor_group: Vec<usize>,
    editor_resizing: bool,
    /// the boxes the dragged layers started at, and the layer names the
    /// selection was picked from, so another screen forgets both.
    editor_drag: Vec<(usize, [f32; 4])>,
    editor_seen: Vec<String>,
    /// the Scripted Menu the editor's layers belong to; folders are kept
    /// by it, so the Cauldron and Pause have none.
    pub editor_screen: Option<usize>,
    /// the edited layers front to back, by their indices, as the game
    /// stacks them; empty where the Screen cannot be rearranged.
    pub editor_order: Vec<usize>,
    /// every Screen's layer folders, saved with the layout.
    pub editor_folders: Vec<EditorFolder>,
    /// how many layers the edited Screen has this frame; folder parts past
    /// it are out of sight, not gone.
    editor_layer_count: usize,
    /// every Screen's layer names, saved with the layout.
    pub editor_names: Vec<EditorName>,
    /// each edited layer's Role and Anchor, as a label, by layer index.
    pub editor_layer_rules: Vec<String>,
    /// the edited Screen's saved keys the port no longer has.
    pub editor_missing: Vec<String>,
    /// the layer whose name is being written, and the words so far.
    editor_naming: Option<(usize, String)>,
    /// the edits to step back through and forward again, the latest last.
    editor_undo: Vec<EditorSnapshot>,
    editor_redo: Vec<EditorSnapshot>,
    /// the folder whose name is being written, by its place on the Screen.
    editor_renaming: Option<usize>,
    /// the top width the editor previews the Screen at, letterboxed in the
    /// window; none for the window's own (ADR 0019, Preview Width).
    pub preview_size: Option<zakuro_gpu::TopSize>,
    pub editor_top_height: f32,
    /// Check all widths' problems for the edited Screen, once checked.
    pub width_problems: Option<Vec<zakuro_core::aim_mouse::layout_check::Problem>>,
    /// whether the selected layer's outlines at the other named widths show.
    pub onion_skin: bool,
    /// the layout editor's panel is in a window of its own, beside the game's.
    pub editor_popped: bool,
    /// the panel's part of this frame, waiting for that window's pass.
    editor_pending: Option<PendingPanel>,
    /// arrow keys pressed in that window, nudging the selection next frame.
    editor_nudge: Option<[f32; 2]>,
    /// the selected layer's boxes at the named widths, for the onion skin.
    pub editor_onion: Vec<(f32, [f32; 4])>,
    /// each Scripted Menu layer's own rule (none: not edited), and the rule
    /// the inspector shows for each, by layer index; set by the app.
    pub editor_rules: Vec<Option<LayerRule>>,
    pub editor_effective: Vec<Option<LayerRule>>,
    /// each Scripted Menu layer's Board, by layer index; set by the app.
    pub editor_parents: Vec<Option<usize>>,
    /// every Screen's Safe Margin that is not the default, saved with the layout.
    pub editor_margins: Vec<(usize, f32)>,
    /// the guides that caught the dragged layers this drag, drawn on the
    /// canvas; the window's set the primary layer's Anchor when it drops.
    editor_guides: Vec<guides::Guide>,
    /// the cheats window, and the cheat being written in it.
    pub cheats_open: bool,
    /// the Debug window (Developer tools), and the chapter its Warp lists, Chapter 1 being 0.
    pub debug_open: bool,
    debug_chapter: u8,
    debug_hearts: u32,
    cheat_name: String,
    cheat_code: String,
    /// the Settings window: the emulator's settings and Kid Icarus's PC Preferences.
    pub settings_open: bool,
    /// which tab of the Settings window is shown.
    settings_tab: SettingsTab,
    /// the game whose own settings are open, its id and its name
    pub game_settings: Option<(u64, String)>,
    /// the Mod List open over the library
    pub mod_list: Option<ModList>,
    /// Kid Icarus's Action Binding waiting for an input: the action, the
    /// device and the slot, 0 primary or 1 secondary.
    pub rebinding_action: Option<(crate::bindings::Action, crate::bindings::Device, usize)>,
    /// an input another action already uses, waiting for Swap, Replace or
    /// Cancel.
    pub binding_conflict: Option<(crate::bindings::Action, usize, crate::bindings::Source, Vec<crate::bindings::Action>)>,
    /// asks for the controller's gyroscope to be calibrated.
    pub calibrate_gyro: bool,
    /// what the controller's gyroscope can do, to show.
    pub gyro_status: String,
    /// a Kid Icarus category waiting for Restore Defaults to be confirmed.
    pending_reset: Option<crate::preferences::Category>,
    /// something to tell the user, until they close it.
    pub message: Option<String>,
    /// something to tell the user for a moment, over the game, and since when
    pub toast: Option<(String, std::time::Instant)>,
    /// the slot states get saved to and loaded from, 1 to 9
    pub slot: u8,
    /// the multiplayer window, and the password typed in it
    pub multiplayer_open: bool,
    pub room_password: String,
    /// the icons of the games offered for Download Play
    dlp_icons: HashMap<u64, egui::TextureHandle>,
    /// a report on the game, to copy from the message it goes w/, and from no other
    pub report: Option<(String, String)>,
    /// what's being typed into the game's keyboard, and what it asked for
    typing: Option<(Request, String)>,
    /// the library's games to recompile once the player answers the compiler download offer, and the name of the
    /// slower compiler there is meanwhile, if any
    pub compiler_offer: Option<(Vec<Wanted>, Option<String>)>,
    /// the Move Data Window, on a portable copy's first start while there's data to bring over
    pub move_data: Option<MoveData>,
    #[allow(dead_code)]
    icons: HashMap<PathBuf, egui::TextureHandle>,
    background: Background,
    /// the Setup Screen, shown while no game runs
    pub setup: Setup,
}

/// the room the player is in, as the multiplayer window shows it
pub struct RoomView {
    pub name: String,
    /// each member's nickname and the game they play
    pub members: Vec<(String, String)>,
    /// the port of the room this program holds open, when it's its own
    pub port: Option<u16>,
    /// Download Play, while no game runs
    pub download_play: Option<DlpView>,
}

/// the Download Play offers in the room, and where the guest is
pub struct DlpView {
    pub offers: Vec<OfferView>,
    /// what the guest is doing, and how far along, while it takes part
    pub doing: Option<(String, Option<f32>)>,
}

pub struct OfferView {
    pub child: u64,
    pub title: String,
    pub host: String,
    /// RGBA, ICON_SIZE square
    pub icon: Option<Vec<u8>>,
    pub guests: u8,
    pub most: u8,
    /// why the player can't take part, when they can't
    pub blocked: Option<String>,
}

/// the picture behind the library, decoded away from the UI
#[derive(Default)]
struct Background {
    /// the file shown or being read
    path: Option<PathBuf>,
    texture: Option<egui::TextureHandle>,
    loading: Option<Receiver<Result<egui::ColorImage, String>>>,
}

/// the longest side a background gets kept at, bigger ones get scaled down
const BACKGROUND_SIDE: u32 = 2560;

impl Background {
    /// the texture for path, starting to read it when it changed, none till it's ready or when there's no picture
    fn get(&mut self, ctx: &egui::Context, path: Option<&Path>) -> Result<Option<&egui::TextureHandle>, String> {
        if self.path.as_deref() != path {
            self.path = path.map(Path::to_owned);
            self.texture = None;
            self.loading = path.map(|path| {
                let (send, receive) = channel();
                let path = path.to_owned();
                std::thread::spawn(move || {
                    let _ = send.send(decode(&path));
                });
                receive
            });
        }
        if let Some(receive) = &self.loading {
            match receive.try_recv() {
                Ok(image) => {
                    self.loading = None;
                    self.texture = Some(ctx.load_texture("library background", image?, egui::TextureOptions::LINEAR));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint(),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.loading = None,
            }
        }
        Ok(self.texture.as_ref())
    }
}

fn decode(path: &Path) -> Result<egui::ColorImage, String> {
    let image = image::open(path).map_err(|error| format!("could not open {}, {error}", path.display()))?;
    let image = if image.width().max(image.height()) > BACKGROUND_SIDE {
        image.resize(BACKGROUND_SIDE, BACKGROUND_SIDE, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// the part of a picture that fills an area w/o stretching it, cutting off what sticks out on either side
fn cover(area: Vec2, picture: [usize; 2]) -> egui::Rect {
    let (width, height) = (picture[0].max(1) as f32, picture[1].max(1) as f32);
    let area_ratio = area.x / area.y.max(1.0);
    let picture_ratio = width / height;
    if area_ratio > picture_ratio {
        // wider area, the picture's top and bottom are cut
        let shown = picture_ratio / area_ratio;
        egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - shown) / 2.0), egui::pos2(1.0, (1.0 + shown) / 2.0))
    } else {
        let shown = area_ratio / picture_ratio;
        egui::Rect::from_min_max(egui::pos2((1.0 - shown) / 2.0, 0.0), egui::pos2((1.0 + shown) / 2.0, 1.0))
    }
}

/// the tabs of the Settings window, down its side.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum SettingsTab {
    /// over the game only: resume, save states, quit
    Paused,
    #[default]
    Game,
    Display,
    KeyboardMouse,
    Controller,
    SoundInterface,
    /// over the game only: cheats, multiplayer and the rest
    More,
}

impl SettingsTab {
    const ALL: [(Self, &'static str); 5] = [
        (Self::Game, "Game"),
        (Self::Display, "Display"),
        (Self::KeyboardMouse, "Keyboard and mouse"),
        (Self::Controller, "Controller"),
        (Self::SoundInterface, "Sound and interface"),
    ];

    /// the Settings window's tabs w/ the Paused menu's around them
    const PAUSED: [(Self, &'static str); 7] = [
        (Self::Paused, "Paused"),
        (Self::Game, "Game"),
        (Self::Display, "Display"),
        (Self::KeyboardMouse, "Keyboard and mouse"),
        (Self::Controller, "Controller"),
        (Self::SoundInterface, "Sound and interface"),
        (Self::More, "More"),
    ];

    fn name(self) -> &'static str {
        Self::PAUSED.iter().find(|(tab, _)| *tab == self).map_or("", |(_, name)| name)
    }

    /// a game's own settings can go over this tab's
    fn has_own(self) -> bool {
        matches!(self, Self::Game | Self::Display)
    }
}

impl Menus {
    /// is something open that stops the game while it is
    pub fn over_game(&self) -> bool {
        self.menu_open || self.settings_open || self.game_settings.is_some() || self.mod_list.is_some()
    }

    /// whether a window the Frontend Menu opens is open, which hides the
    /// menu until it closes, so a controller moves around that window alone.
    pub fn child_open(&self) -> bool {
        self.settings_open || self.game_settings.is_some() || self.cheats_open || self.multiplayer_open
    }

    /// Back on a controller: closes what is on top, a binding conflict's
    /// question, then a window the menu opened, then the menu itself. false
    /// when nothing was open to close.
    pub fn back(&mut self) -> bool {
        // the first open one closes, the rest stay
        self.binding_conflict.take().is_some()
            || self.message.take().is_some()
            || self.game_settings.take().is_some()
            || self.mod_list.take().is_some()
            || std::mem::take(&mut self.settings_open)
            || std::mem::take(&mut self.cheats_open)
            || std::mem::take(&mut self.debug_open)
            || std::mem::take(&mut self.multiplayer_open)
            || std::mem::take(&mut self.menu_open)
    }

    /// closes the Frontend Menu and every window over the game it opened.
    pub fn close_over_game(&mut self) {
        self.menu_open = false;
        self.settings_open = false;
        self.game_settings = None;
        self.cheats_open = false;
        self.multiplayer_open = false;
    }

    /// whether any Zakuro window is open over the game, the ones the game
    /// keeps running under included: the mouse is theirs, not the aim's.
    pub fn any_open(&self) -> bool {
        self.over_game() || self.editor_open || self.cheats_open || self.debug_open || self.multiplayer_open || self.message.is_some()
    }

    /// the library, filling the window, waiting are the games waiting for their turn to recompile
    // the library stays for clean upstream merges, the port opens the Setup Screen instead (ADR 0013)
    #[allow(dead_code)]
    pub fn library(&mut self, ui: &mut egui::Ui, library: &Library, settings: &Settings, jobs: &[Job], waiting: &[Wanted]) -> Vec<Action> {
        let mut actions = Vec::new();
        if library.changed {
            self.icons.clear();
        }
        egui::Panel::top("library bar").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading("UprisingHack");
                ui.separator();
                match &settings.games {
                    Some(folder) => ui.label(folder.display().to_string()),
                    None => ui.label(RichText::new("no games folder yet").weak()),
                };
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Settings").clicked() {
                        self.settings_open = true;
                    }
                    if ui.button("Multiplayer").clicked() {
                        self.multiplayer_open = true;
                    }
                    if ui.add_enabled(settings.games.is_some(), egui::Button::new("Refresh")).clicked() {
                        actions.push(Action::Rescan);
                    }
                    if ui.button("Choose folder…").clicked() {
                        actions.push(Action::ChooseFolder);
                    }
                    let outdated = idle(library.games.iter().filter(|game| game.outdated).map(Game::wanted), jobs, waiting);
                    if !outdated.is_empty() {
                        let recompile = ui.button(format!("Recompile outdated ({})", outdated.len())).on_hover_text(
                            "These games were recompiled by an older version of UprisingHack. Recompiling them again gives them its improvements. They go one at a time, a few minutes each, and games can be played meanwhile.",
                        );
                        if recompile.clicked() {
                            actions.push(Action::Recompile(outdated));
                        }
                    }
                    if !waiting.is_empty() && ui.button(format!("Cancel the {} waiting", waiting.len())).on_hover_text("The game recompiling now carries on.").clicked() {
                        actions.push(Action::CancelWaiting);
                    }
                });
            });
            ui.add_space(6.0);
        });
        let background = match self.background.get(ui.ctx(), settings.background.as_deref()) {
            Ok(texture) => texture.map(|texture| (texture.id(), texture.size())),
            Err(error) => {
                self.message = Some(error);
                None
            }
        };
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some((texture, size)) = background {
                let area = ui.clip_rect();
                let alpha = (settings.background_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
                ui.painter().image(texture, area, cover(area.size(), size), Color32::from_white_alpha(alpha));
            }
            if settings.games.is_none() {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() / 3.0);
                    ui.label("Pick the folder your games are in to see them here.");
                    if ui.button("Choose folder…").clicked() {
                        actions.push(Action::ChooseFolder);
                    }
                });
                return;
            }
            if library.is_scanning() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Looking for games…");
                });
                return;
            }
            if library.games.is_empty() {
                ui.label("No .3ds, .cci, .cxi or .cia files (or compressed .zcci, .zcxi or .zcia) in that folder.");
                return;
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                for game in &library.games {
                    let job = jobs.iter().find(|job| job.program_id == game.program_id);
                    // over a picture, each game gets a backing to keep it readable
                    let mut frame = egui::Frame::group(ui.style());
                    if background.is_some() {
                        frame = frame.fill(ui.visuals().panel_fill.gamma_multiply(0.85));
                    }
                    frame.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let icon = game.icon.as_ref().map(|pixels| {
                                self.icons.entry(game.path.clone()).or_insert_with(|| {
                                    let image = egui::ColorImage::from_rgba_unmultiplied([ICON_SIZE, ICON_SIZE], pixels);
                                    ui.ctx().load_texture(game.path.display().to_string(), image, egui::TextureOptions::LINEAR)
                                })
                            });
                            match icon {
                                Some(texture) => {
                                    ui.add(egui::Image::new(&*texture).fit_to_exact_size(Vec2::splat(ICON_SIZE as f32)));
                                }
                                None => {
                                    ui.allocate_space(Vec2::splat(ICON_SIZE as f32));
                                }
                            }
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&game.name).strong().size(16.0));
                                if !game.publisher.is_empty() {
                                    ui.label(&game.publisher);
                                }
                                if let Some(problem) = &game.problem {
                                    ui.label(RichText::new(problem).color(Color32::from_rgb(230, 160, 80)));
                                    return;
                                }
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{:016X}", game.program_id)).weak().monospace());
                                    if game.outdated {
                                        ui.label(RichText::new("recompiled by an older version").color(Color32::from_rgb(220, 180, 100)));
                                    } else if game.recompiled {
                                        ui.label(RichText::new("recompiled").color(Color32::from_rgb(110, 200, 120)));
                                    }
                                    if game.modded {
                                        ui.label(RichText::new("mods").color(Color32::from_rgb(120, 170, 230)));
                                    }
                                    if settings.has_own(game.program_id) {
                                        ui.label(RichText::new("own settings").color(Color32::from_rgb(120, 170, 230)));
                                    }
                                    if let Some(update) = &game.update {
                                        let version = zakuro_fs::version_name(update.version);
                                        ui.label(RichText::new(format!("update {version}")).color(Color32::from_rgb(220, 180, 100)));
                                    }
                                    if !game.dlc.is_empty() {
                                        ui.label(RichText::new("DLC").color(Color32::from_rgb(220, 180, 100)));
                                    }
                                });
                            });
                            if game.problem.is_some() {
                                return;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button(RichText::new("▶ Play").size(15.0)).clicked() {
                                    actions.push(Action::Play(game.path.clone()));
                                }
                                match job {
                                    Some(job) if !job.stage().finished() => {
                                        if ui.button("Cancel").clicked() {
                                            actions.push(Action::CancelRecompile(job.program_id));
                                        }
                                        progress(ui, job);
                                    }
                                    _ if waiting.iter().any(|wanted| wanted.program_id == game.program_id) => {
                                        if ui.button("Cancel").clicked() {
                                            actions.push(Action::CancelRecompile(game.program_id));
                                        }
                                        ui.label(RichText::new("waiting to recompile").weak());
                                    }
                                    _ => {
                                        let label = if game.recompiled { "Recompile again" } else { "Recompile" };
                                        if ui.button(label).on_hover_text("Turn the game's code into native code with 3dsrecomp. UprisingHack can download a C compiler if needed.").clicked() {
                                            actions.push(Action::Recompile(vec![game.wanted()]));
                                        }
                                        if let Some(Stage::Failed(error)) = job.map(Job::stage) {
                                            ui.label(RichText::new(format!("failed, {error}")).color(Color32::LIGHT_RED));
                                        }
                                    }
                                }
                                if ui.button("Mods").on_hover_text("The game's Mods: switch each on or off and set which one wins where two change the same thing.").clicked() {
                                    actions.push(Action::Mods(game.wanted()));
                                }
                                if ui.button("Settings").on_hover_text("What this game has of its own, over the general settings.").clicked() {
                                    self.game_settings = Some((game.program_id, game.name.clone()));
                                }
                            });
                        });
                    });
                }
            });
        });
        actions
    }

    /// what goes over a running game, the menu when it's open and the frame rate when asked for
    #[allow(clippy::too_many_arguments)]
    pub fn game(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        program_id: Option<u64>,
        fps: Option<FpsReadout>,
        recompiled: bool,
        fast: bool,
        jobs: &[Job],
        waiting: usize,
        saved: Option<&str>,
        editor_layers: Vec<(String, [f32; 4])>,
        editor_visibility: Vec<bool>,
        navigation_controls: Vec<(usize, [Option<usize>; 4])>,
        navigation_directions: [bool; 4],
        editor_widen: f32,
        canvas: Option<[f32; 4]>,
        editor_open: bool,
        editor_enabled: bool,
        settings: &mut Settings,
        own: bool,
        frame_rate_display_hz: Option<f64>,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        let ctx = ui.ctx().clone();
        if let Some((text, since)) = &self.toast {
            if since.elapsed() < std::time::Duration::from_millis(2500) {
                egui::Area::new(egui::Id::new("toast"))
                    .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 8.0))
                    .interactable(false)
                    .show(&ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.label(text);
                        });
                    });
                ctx.request_repaint();
            } else {
                self.toast = None;
            }
        }
        if fast {
            egui::Area::new(egui::Id::new("fast forward"))
                .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-8.0, 8.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(RichText::new("» fast forward").monospace());
                    });
                });
        }
        if let Some(fps) = fps {
            // clicks go thru to the screen under it
            egui::Area::new(egui::Id::new("fps")).fixed_pos(egui::pos2(8.0, 8.0)).interactable(false).show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new(fps.text()).monospace());
                });
            });
        }
        // a window it opened stands in for it until it closes
        let paused = self.menu_open && !self.child_open();
        if paused && !self.pause_shown {
            self.settings_tab = SettingsTab::Paused;
        }
        self.pause_shown = paused;
        if paused {
            let resume = self.tabbed(&ctx, &SettingsTab::PAUSED, "Resume", own, |menus, ui, tab| match tab {
                SettingsTab::Paused => {
                    ui.label(RichText::new(name).strong());
                    ui.label(RichText::new(if recompiled { "Running its recompiled code" } else { "Interpreted" }).color(look::SOFT));
                    ui.add_space(8.0);
                    let wide = Vec2::new(220.0, 32.0);
                    if look::button(ui, "Reset", wide, false).clicked() {
                        actions.push(Action::Reset);
                    }
                    if look::button(ui, "Fullscreen", wide, false).clicked() {
                        actions.push(Action::Fullscreen);
                    }
                    heading(ui, "Save states");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut menus.slot).range(1..=9).prefix("Slot "));
                        ui.label(RichText::new(saved.unwrap_or("empty")).color(look::SOFT));
                    });
                    ui.horizontal(|ui| {
                        if look::button(ui, "Save state", Vec2::new(106.0, 32.0), false).on_hover_text("F5 saves to this slot while playing.").clicked() {
                            actions.push(Action::SaveState);
                        }
                        ui.add_enabled_ui(saved.is_some(), |ui| {
                            if look::button(ui, "Load state", Vec2::new(106.0, 32.0), false).on_hover_text("F8 loads this slot while playing.").clicked() {
                                actions.push(Action::LoadState);
                            }
                        });
                    });
                    for job in jobs.iter().filter(|job| !job.stage().finished()) {
                        heading(ui, &job.name);
                        progress(ui, job);
                    }
                    if waiting > 0 {
                        ui.label(RichText::new(format!("{waiting} more waiting to recompile")).color(look::SOFT));
                    }
                    ui.add_space(12.0);
                    if look::button(ui, "Back to setup", wide, false).clicked() {
                        actions.push(Action::Library);
                    }
                    if look::button(ui, "Quit", wide, false).clicked() {
                        actions.push(Action::Quit);
                    }
                }
                SettingsTab::More => {
                    let wide = Vec2::new(240.0, 32.0);
                    if let Some(program_id) = program_id.filter(|_| look::button(ui, "Settings for this game", wide, false).clicked()) {
                        menus.game_settings = Some((program_id, name.to_owned()));
                    }
                    if look::button(ui, "Cheats", wide, false).clicked() {
                        menus.cheats_open = true;
                    }
                    if settings.developer_tools && look::button(ui, "Debug", wide, false).on_hover_text("Warp, invincibility and hearts. F7 opens it while playing.").clicked() {
                        menus.menu_open = false;
                        menus.debug_open = true;
                    }
                    if look::button(ui, "Multiplayer", wide, false).clicked() {
                        menus.multiplayer_open = true;
                    }
                    if look::button(ui, "Show the camera a picture", wide, false)
                        .on_hover_text("Pick a picture for the console's cameras to see, a QR code's say, in place of the computer's camera.")
                        .clicked()
                    {
                        actions.push(Action::ChooseCameraPicture);
                    }
                    if look::button(ui, "Copy info for a report", wide, false).clicked() {
                        actions.push(Action::CopyReport);
                    }
                    if look::button(ui, if menus.memory_open { "Hide memory diagnostics" } else { "Memory diagnostics" }, wide, false).clicked() {
                        menus.memory_open = !menus.memory_open;
                    }
                    if editor_enabled && look::button(ui, "Layout editor", wide, false).clicked() {
                        menus.editor_open = !menus.editor_open;
                    }
                }
                tab => menus.settings_page(ui, settings, tab, frame_rate_display_hz, &mut actions),
            });
            if resume {
                actions.push(Action::Resume);
            }
        }
        self.layout_editor(&ctx, editor_layers, editor_visibility, navigation_controls, navigation_directions, editor_widen, canvas, editor_open, &mut actions);
        actions
    }

    /// Lightweight non-blocking overlay showing live guest FCRAM, KIU partition scaling,
    /// and Vulkan sub-allocator usage.
    pub fn memory_diagnostics(
        &self,
        ctx: &egui::Context,
        mem: zakuro_core::memory::MemoryStats,
        gpu: Option<zakuro_gpu::GpuMemoryStats>,
        partitions: &[zakuro_core::aim_mouse::PartitionInfo],
    ) {
        if !self.memory_open {
            return;
        }
        let mib = |b: u64| b as f64 / (1024.0 * 1024.0);
        egui::Area::new(egui::Id::new("memory_diagnostics"))
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-8.0, -8.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new("Memory & VRAM").strong().monospace());
                    ui.label(
                        RichText::new(format!(
                            "App  {:5.1} / {:5.1} MiB (max {:4.1}M)\nSys  {:5.1} / {:5.1} MiB\nBase {:5.1} / {:5.1} MiB ({} maps, {} flt)",
                            mib(mem.app.used as u64),
                            mib(mem.app.total as u64),
                            mib(mem.app.largest_contiguous as u64),
                            mib(mem.system.used as u64),
                            mib(mem.system.total as u64),
                            mib(mem.base.used as u64),
                            mib(mem.base.total as u64),
                            mem.mappings,
                            mem.faults,
                        ))
                        .monospace(),
                    );
                    if !partitions.is_empty() {
                        let scaled: Vec<String> = partitions
                            .iter()
                            .filter(|p| p.scaled_bytes > p.native_bytes)
                            .map(|p| format!("{} {:.1}M", p.name.trim_end_matches("Partition"), mib(p.scaled_bytes as u64)))
                            .collect();
                        if !scaled.is_empty() {
                            ui.label(RichText::new(format!("KIU  {}", scaled.join("  "))).monospace());
                        }
                    }
                    if let Some(gpu) = gpu {
                        ui.label(
                            RichText::new(format!(
                                "Vk   {} allocs ({} blks)\nPool {:5.1} / {:5.1} MiB  Ded {:5.1} MiB\nRing {:4.1}M (pk {:4.1}M, {}f/{}hf)\nPeak {:5.1} MiB  Surf {}  Tex {}",
                                gpu.vk_allocations,
                                gpu.pool_blocks,
                                mib(gpu.pool_used_bytes),
                                mib(gpu.pool_bytes),
                                mib(gpu.dedicated_bytes),
                                mib(gpu.ring_bytes),
                                mib(gpu.ring_peak_used),
                                gpu.ring_flushes,
                                gpu.heap_flushes,
                                mib(gpu.peak_bytes),
                                gpu.surfaces,
                                gpu.textures,
                            ))
                            .monospace(),
                        );
                    }
                });
            });
    }

    /// the dev-only layout editor: the edited Screen's layers on a canvas,
    /// and the edited Screen's rules, live, with reset and export.
    #[allow(clippy::too_many_arguments)]
    fn layout_editor(
        &mut self,
        ctx: &egui::Context,
        layers: Vec<(String, [f32; 4])>,
        visibility: Vec<bool>,
        navigation_controls: Vec<(usize, [Option<usize>; 4])>,
        navigation_directions: [bool; 4],
        widen: f32,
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
        // an index and a box belong to the layer list they were picked from
        if self.editor_seen.len() != layers.len() || self.editor_seen.iter().zip(&layers).any(|(seen, (name, _))| seen != name) {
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
        let mut folders: Vec<EditorFolder> = self.editor_screen.map_or(Vec::new(), |screen| {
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
            folders: folders.clone(),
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
                for &(width, [x, y, w, h]) in &onion {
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
                let shown = |index: usize| visibility.get(index).copied().unwrap_or(true);
                // the front-most layer: first in the stacking, else the latest
                let front = |index: usize| order.iter().position(|&layer| layer == index).map_or(usize::MAX - index, |at| at);
                let under = |point: egui::Pos2| layers.iter().enumerate()
                    .filter(|(index, (_, to))| shown(*index) && rect_of(*to).contains(point))
                    .min_by_key(|(index, _)| front(*index))
                    .map(|(index, _)| index);
                for (index, (_, to)) in layers.iter().enumerate() {
                    let rect = rect_of(*to);
                    let active = shown(index);
                    let picked = group.contains(&index);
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
                        .find(|&index| shown(index) && rect_of(layers[index].1).contains(point));
                    let hit = point.and_then(|point| picked(point).or_else(|| under(point)));
                    // dragging a member moves the whole group
                    match hit {
                        Some(index) if group.contains(&index) => {}
                        Some(index) if adding => group.push(index),
                        _ => group = hit.into_iter().collect(),
                    }
                    group = linked_group(&group, &folders);
                    started = hit.is_some();
                    selected = hit;
                    resizing = match (hit, point) {
                        (Some(index), Some(point)) => handle_of(layers[index].1).contains(point),
                        _ => false,
                    };
                    drag = group.iter().filter(|&&index| shown(index)).map(|&index| (index, layers[index].1)).collect();
                }
                if response.dragged() && selected.is_some() {
                    // the whole distance from the press, so a still pointer
                    // asks for the same boxes again and released moves stop
                    if let Some(by) = response.total_drag_delta() {
                        moved = dragged(&drag, [by.x / scale_x, by.y / scale_y], resizing);
                        // smart guides: the moved layers together snap to the
                        // window's edges (the Safe Margin in) and middle and to
                        // the other shown layers', unless Alt is held
                        guides_now.clear();
                        if !resizing && !ctx.input(|input| input.modifiers.alt) {
                            let boxes: Vec<[f32; 4]> = moved.iter().map(|&(_, to)| to).collect();
                            let others: Vec<[f32; 4]> = layers.iter().enumerate()
                                .filter(|&(index, _)| shown(index) && !drag.iter().any(|&(dragged, _)| dragged == index))
                                .map(|(_, &(_, to))| to).collect();
                            if let Some(around) = guides::bounds(&boxes) {
                                let snap = guides::snap(around, top_size.bounds(), margin, &others, [SNAP_DISTANCE / scale_x, SNAP_DISTANCE / scale_y]);
                                for (_, to) in &mut moved { to[0] += snap.by[0]; to[1] += snap.by[1]; }
                                guides_now = snap.guides;
                            }
                        }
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
                        moved = dragged(&start, [by[0] * step, by[1] * step], false);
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
            self.editor_pending = Some(PendingPanel { layers, visibility, navigation_controls, navigation_directions, folders, before, edited, undo, redo });
            return NavigationEditorResponse::default();
        }
        self.editor_pending = None;
        let mut window_open = true;
        let room = (ctx.content_rect().height() - 150.0).clamp(120.0, 420.0);
        let mut panel = PanelResponse::default();
        egui::Window::new("Menu editor").id(egui::Id::new("menu_editor")).open(&mut window_open).default_width(380.0).show(ctx, |ui| {
            panel = self.editor_panel(ui, &layers, &visibility, &navigation_controls, navigation_directions, &mut folders, room, actions);
        });
        if !window_open { self.editor_open = false; }
        self.finish_panel(panel, &layers, &visibility, before, folders, edited, undo, redo, actions)
    }

    /// the popped-out editor window's pass: the panel the canvas left this
    /// frame, with the window's own shortcuts.
    pub fn editor_window(&mut self, ui: &mut egui::Ui) -> Vec<Action> {
        let mut actions = Vec::new();
        let Some(PendingPanel { layers, visibility, navigation_controls, navigation_directions, mut folders, before, edited, mut undo, mut redo }) = self.editor_pending.take() else {
            ui.label("Open a Scripted Menu or the Pause menu to edit its layout.");
            if ui.button("Dock").on_hover_text("Put the editor back over the game.").clicked() { self.editor_popped = false; }
            return actions;
        };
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
        let panel = self.editor_panel(ui, &layers, &visibility, &navigation_controls, navigation_directions, &mut folders, room, &mut actions);
        self.finish_panel(panel, &layers, &visibility, before, folders, edited, undo, redo, &mut actions);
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
            egui::Grid::new("inspector numbers").num_columns(3).show(ui, |ui| {
                ui.label("Offset");
                for value in &mut next.offset { let field = ui.add(egui::DragValue::new(value).speed(0.25)); began |= starts_edit(&field); }
                ui.end_row();
                ui.label("Size");
                for value in &mut next.size { let field = ui.add(egui::DragValue::new(value).speed(0.25).range(1.0..=2000.0)); began |= starts_edit(&field); }
                ui.end_row();
            });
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

    /// Align and Distribute evenly for two or more selected layers, each one
    /// step to undo. Whether one was pressed.
    fn arrange(&mut self, ui: &mut egui::Ui, layers: &[(String, [f32; 4])], visibility: &[bool], actions: &mut Vec<Action>) -> bool {
        use guides::Edge;
        let picked: Vec<(usize, [f32; 4])> = self.editor_group.iter()
            .filter(|&&index| visibility.get(index).copied().unwrap_or(true))
            .filter_map(|&index| Some((index, layers.get(index)?.1))).collect();
        if picked.len() < 2 { return false; }
        let mut moved = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("Align");
            for (label, axis, edge) in [("Left", 0, Edge::Start), ("Centre", 0, Edge::Middle), ("Right", 0, Edge::End), ("Top", 1, Edge::Start), ("Middle", 1, Edge::Middle), ("Bottom", 1, Edge::End)] {
                if ui.small_button(label).clicked() { moved = Some(guides::align(&picked, axis, edge)); }
            }
            let enough = picked.len() >= 3;
            if ui.add_enabled(enough, egui::Button::new("Distribute across").small()).on_disabled_hover_text("Select three layers or more.").clicked() { moved = Some(guides::distribute(&picked, 0)); }
            if ui.add_enabled(enough, egui::Button::new("Distribute down").small()).on_disabled_hover_text("Select three layers or more.").clicked() { moved = Some(guides::distribute(&picked, 1)); }
        });
        let Some(moved) = moved else { return false };
        for (index, to) in moved {
            if picked.iter().any(|&(kept, was)| kept == index && was != to) { actions.push(Action::EditorLayer(index, to)); }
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
        let list = layer_list(ui, layers, visibility, &self.editor_layer_rules, &self.editor_order, &mut self.editor_layer, &mut self.editor_group, folders, &mut names, self.editor_screen, &mut self.editor_renaming, &mut self.editor_naming, [can_undo, can_redo], actions);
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
        let edited = edited || folders != before.folders || self.screen_names() != before.names;
        let now = EditorSnapshot { folders, ..before.clone() };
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
                self.keep_folders(snapshot.folders);
                self.keep_names(snapshot.names);
                return;
            }
            self.keep_folders(before.folders);
            self.keep_names(before.names);
            return;
        }
        if edited && self.editor_undo.last() != Some(&before) {
            self.editor_undo.push(before);
            if self.editor_undo.len() > UNDO_DEPTH { self.editor_undo.remove(0); }
            self.editor_redo.clear();
        }
        self.keep_folders(now.folders);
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

    /// this Screen's folders in place of the ones kept for it.
    fn keep_folders(&mut self, mut folders: Vec<EditorFolder>) {
        let Some(screen) = self.editor_screen else { return };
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

    /// the cheats window over a game, when open, its cheats by name, if each is on, and their notes
    pub fn cheats(&mut self, ctx: &egui::Context, cheats: &[(String, bool, String, bool)]) -> Vec<Action> {
        let mut actions = Vec::new();
        let mut open = self.cheats_open;
        egui::Window::new("Cheats").open(&mut open).default_width(380.0).show(ctx, |ui| {
            let mut checkbox = |ui: &mut egui::Ui, index: usize, name: &str, enabled: bool, notes: &str| {
                let mut on = enabled;
                let mut response = ui.checkbox(&mut on, name);
                if !notes.is_empty() {
                    response = response.on_hover_text(notes);
                }
                if response.changed() {
                    actions.push(Action::Cheat(index, on));
                }
            };
            // Zakuro's own, tested on this build of the game
            if cheats.iter().any(|cheat| cheat.3) {
                ui.label(RichText::new("Enhancements").strong());
                for (index, (name, enabled, notes, _)) in cheats.iter().enumerate().filter(|(_, cheat)| cheat.3) {
                    checkbox(ui, index, name, *enabled, "");
                    // what it does to the game and who made it, in sight b4 it gets turned on
                    ui.indent(index, |ui| ui.label(RichText::new(notes).weak().small()));
                }
                ui.separator();
            }
            if !cheats.iter().any(|cheat| !cheat.3) {
                ui.label(RichText::new("No cheats yet. Add one below, or put the cheat file Citra or Azahar has for this game in the cheats folder.").weak());
            }
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (index, (name, enabled, notes, _)) in cheats.iter().enumerate().filter(|(_, cheat)| !cheat.3) {
                    checkbox(ui, index, name, *enabled, notes);
                }
            });
            ui.separator();
            ui.label("Add a cheat");
            ui.add(egui::TextEdit::singleline(&mut self.cheat_name).hint_text("Name"));
            ui.add(egui::TextEdit::multiline(&mut self.cheat_code).hint_text("00000000 00000000").desired_rows(4).font(egui::TextStyle::Monospace));
            ui.horizontal(|ui| {
                if ui.button("Add").clicked() && !self.cheat_code.trim().is_empty() {
                    actions.push(Action::AddCheat(std::mem::take(&mut self.cheat_name), std::mem::take(&mut self.cheat_code)));
                }
                if ui.button("Reload").on_hover_text("Read the cheats again from their file, after changing it.").clicked() {
                    actions.push(Action::ReloadCheats);
                }
                if ui.button("Open the cheats folder").clicked() {
                    actions.push(Action::CheatsFolder);
                }
            });
        });
        self.cheats_open = open;
        actions
    }

    /// the Debug window over a game, when open: what's on, the game as it is now, and the chapters' parts to warp to
    pub fn debug(&mut self, ctx: &egui::Context, view: &DebugView) -> Vec<Action> {
        use zakuro_core::aim_mouse::debug_tool::{CHAPTERS, MOST_HEARTS};
        let mut actions = Vec::new();
        let mut open = self.debug_open;
        egui::Window::new("Debug").open(&mut open).default_width(340.0).show(ctx, |ui| {
            let live = &view.live;
            match live.stage {
                Some(stage) => ui.label(format!("Chapter {}, {}", stage.chapter + 1, stage.label())),
                None => ui.label(RichText::new("Not in a chapter").weak()),
            };
            if let Some((now, most)) = live.health {
                ui.label(format!("Health {now:.1} / {most:.0}"));
            }
            match (live.total_hearts, live.chapter_hearts) {
                (Some(total), Some(chapter)) => ui.label(format!("Hearts {total} banked, {chapter} this chapter")),
                (Some(total), None) => ui.label(format!("Hearts {total}")),
                _ => ui.label(""),
            };
            heading(ui, "Cheats");
            let mut invincible = view.invincible;
            if ui.checkbox(&mut invincible, "Invincible").on_hover_text("Pit takes no damage.").changed() {
                actions.push(Action::DebugInvincible(invincible));
            }
            let mut full_health = view.full_health;
            if ui.checkbox(&mut full_health, "Full health").on_hover_text("Pit's health is kept full. Hits still land.").changed() {
                actions.push(Action::DebugFullHealth(full_health));
            }
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut self.debug_hearts).range(0..=MOST_HEARTS).speed(100.0).prefix("Hearts "));
                if ui.button("Set").on_hover_text("Sets the banked hearts.").clicked() {
                    actions.push(Action::DebugHearts(self.debug_hearts));
                }
            });
            heading(ui, "Warp");
            egui::ComboBox::from_id_salt("debug chapter")
                .selected_text(format!("Chapter {}", self.debug_chapter + 1))
                .show_ui(ui, |ui| {
                    for chapter in 0..CHAPTERS {
                        ui.selectable_value(&mut self.debug_chapter, chapter, format!("Chapter {}", chapter + 1));
                    }
                });
            if let Some(chapter) = view.cauldron {
                ui.horizontal(|ui| {
                    ui.label(format!("The Cauldron starts Chapter {}", chapter + 1));
                    if chapter != self.debug_chapter && ui.button(format!("Make it Chapter {}", self.debug_chapter + 1)).on_hover_text("Then Move Out, with this intensity and bet.").clicked() {
                        actions.push(Action::DebugCauldronChapter(self.debug_chapter));
                    }
                });
            }
            let parts = view.parts.get(usize::from(self.debug_chapter)).map_or(&[][..], Vec::as_slice);
            ui.add_enabled_ui(view.refused.is_none() && !view.warping, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for stage in parts {
                        if ui.button(stage.label()).clicked() {
                            actions.push(Action::DebugWarp(*stage));
                        }
                    }
                });
            });
            if let Some(why) = view.refused.filter(|_| view.cauldron.is_none()) {
                ui.label(RichText::new(why).color(look::SOFT));
            } else {
                ui.label(RichText::new("Warping loads through the game's own loading screen. Hearts picked up so far this chapter are lost.").weak().small());
            }
        });
        self.debug_open = open;
        actions
    }

    /// the multiplayer window, when open, the room the player's in, or joining one and opening one
    pub fn multiplayer(&mut self, ctx: &egui::Context, settings: &mut Settings, room: Option<&RoomView>) -> Vec<Action> {
        let mut actions = Vec::new();
        let before = settings.clone();
        let mut open = self.multiplayer_open;
        egui::Window::new("Multiplayer").open(&mut open).default_width(380.0).show(ctx, |ui| {
            ui.label(
                RichText::new("Local wireless play with others goes through a room, which one of you opens and the others join over the network.")
                    .weak(),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Nickname");
                ui.add(egui::TextEdit::singleline(&mut settings.nickname).char_limit(10).hint_text("Player"))
                    .on_hover_text("The name others see, and the console's own, which games show. It changes with the next game started.");
            });
            ui.separator();
            match room {
                Some(room) => {
                    ui.label(RichText::new(format!("In the room {}", room.name)).strong());
                    if let Some(port) = room.port {
                        ui.label(format!("Open on port {port}. Others join with this computer's address and that port. Over the internet the router has to let that port through."));
                    }
                    ui.add_space(4.0);
                    for (nickname, game) in &room.members {
                        match game.is_empty() {
                            true => ui.label(nickname),
                            false => ui.label(format!("{nickname}, playing {game}")),
                        };
                    }
                    ui.add_space(4.0);
                    let leave = if room.port.is_some() { "Close the room" } else { "Leave the room" };
                    if ui.button(leave).clicked() {
                        actions.push(Action::LeaveRoom);
                    }
                    if let Some(download_play) = &room.download_play {
                        ui.separator();
                        ui.label(RichText::new("Download Play").strong());
                        match &download_play.doing {
                            Some((doing, progress)) => {
                                ui.label(doing);
                                if let Some(progress) = progress {
                                    ui.add(egui::ProgressBar::new(*progress).show_percentage());
                                }
                                if ui.button("Leave").clicked() {
                                    actions.push(Action::DlpLeave);
                                }
                            }
                            None if download_play.offers.is_empty() => {
                                ui.label(RichText::new("No one in the room offers a game to download. A game offers one from its own Download Play menu.").weak());
                            }
                            None => {
                                for (index, offer) in download_play.offers.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        if let Some(pixels) = &offer.icon {
                                            let texture = self.dlp_icons.entry(offer.child).or_insert_with(|| {
                                                let image = egui::ColorImage::from_rgba_unmultiplied([ICON_SIZE, ICON_SIZE], pixels);
                                                ui.ctx().load_texture(format!("download play {:016X}", offer.child), image, egui::TextureOptions::LINEAR)
                                            });
                                            ui.add(egui::Image::new(&*texture).fit_to_exact_size(Vec2::splat(32.0)));
                                        }
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(&offer.title).strong());
                                            ui.label(RichText::new(format!("from {}, {} of {} joined", offer.host, offer.guests, offer.most)).weak());
                                        });
                                        if ui.add_enabled(offer.blocked.is_none(), egui::Button::new("Join")).clicked() {
                                            actions.push(Action::DlpJoin(index));
                                        }
                                    });
                                    if let Some(why) = &offer.blocked {
                                        ui.label(RichText::new(why).weak());
                                    }
                                }
                            }
                        }
                    }
                }
                None => {
                    ui.label(RichText::new("Join a room").strong());
                    ui.horizontal(|ui| {
                        ui.label("Address");
                        ui.add(egui::TextEdit::singleline(&mut settings.room_address).hint_text("192.168.0.10:24873"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Password");
                        ui.add(egui::TextEdit::singleline(&mut self.room_password).password(true).hint_text("none"));
                    });
                    if ui.add_enabled(!settings.room_address.trim().is_empty(), egui::Button::new("Join")).clicked() {
                        actions.push(Action::JoinRoom);
                    }
                    ui.separator();
                    ui.label(RichText::new("Open a room").strong());
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.add(egui::TextEdit::singleline(&mut settings.room_name).hint_text("UprisingHack"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Port");
                        ui.add(egui::DragValue::new(&mut settings.room_port).range(1024..=65535));
                    });
                    ui.label(RichText::new("The password above, when there is one, is the room's.").weak());
                    if ui.button("Open").clicked() {
                        actions.push(Action::HostRoom);
                    }
                }
            }
        });
        self.multiplayer_open = open;
        if *settings != before {
            actions.push(Action::Settings);
        }
        actions
    }

    /// the Settings window, when open: the emulator's settings and Kid Icarus's
    /// PC Preferences together, a tab each down the side. own says the running
    /// game has settings of its own, which go over these
    pub fn settings(&mut self, ctx: &egui::Context, settings: &mut Settings, own: bool, frame_rate_display_hz: Option<f64>) -> Vec<Action> {
        let mut actions = Vec::new();
        if !self.settings_open {
            return actions;
        }
        if matches!(self.settings_tab, SettingsTab::Paused | SettingsTab::More) {
            self.settings_tab = SettingsTab::Game;
        }
        let before = settings.clone();
        if self.tabbed(ctx, &SettingsTab::ALL, "Done", own, |menus, ui, tab| {
            menus.settings_page(ui, settings, tab, frame_rate_display_hz, &mut actions)
        }) {
            self.settings_open = false;
        }
        if !self.settings_open {
            self.rebinding_action = None;
            self.binding_conflict = None;
            self.pending_reset = None;
        }
        if *settings != before {
            actions.push(Action::Settings);
        }
        actions
    }

    /// a settings tab's page; the Paused menu's own tabs are drawn by it
    fn settings_page(&mut self, ui: &mut egui::Ui, settings: &mut Settings, tab: SettingsTab, frame_rate_display_hz: Option<f64>, actions: &mut Vec<Action>) {
        let before = settings.clone();
        match tab {
            SettingsTab::Game => game_tab(ui, settings, self.setup.program_id, actions),
            SettingsTab::Display => {
                display_tab(ui, settings, frame_rate_display_hz);
                self.presentation(ui, settings);
            }
            SettingsTab::KeyboardMouse => self.controls(ui, settings, crate::bindings::Device::KeyboardMouse),
            SettingsTab::Controller => self.controls(ui, settings, crate::bindings::Device::Controller),
            SettingsTab::SoundInterface => sound_interface_tab(ui, settings),
            SettingsTab::Paused | SettingsTab::More => {}
        }
        if *settings != before && self.menu_open && !self.settings_open {
            actions.push(Action::Settings);
        }
    }

    /// the navy window w/ its tabs down the left and `close` at their foot;
    /// true when `close` is pressed
    fn tabbed(&mut self, ctx: &egui::Context, tabs: &[(SettingsTab, &str)], close: &str, own: bool, mut page: impl FnMut(&mut Self, &mut egui::Ui, SettingsTab)) -> bool {
        let mut closed = false;
        let screen = ctx.content_rect();
        let size = Vec2::new((screen.width() - 32.0).min(760.0), (screen.height() - 32.0).min(600.0));
        let side = 190.0;
        egui::Window::new("Settings")
            .id(egui::Id::new("settings"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(look::card(0))
            .fixed_size(size)
            .show(ctx, |ui| {
                look::visuals(ui.visuals_mut());
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                let whole = ui.max_rect();
                let left = egui::Rect::from_min_size(whole.min, Vec2::new(side, size.y));
                let right = egui::Rect::from_min_max(egui::pos2(left.right(), whole.top()), egui::pos2(whole.left() + size.x, whole.top() + size.y));
                ui.painter().rect_filled(left, egui::CornerRadius { nw: 10, sw: 10, ne: 0, se: 0 }, look::DEEP);
                ui.allocate_rect(egui::Rect::from_min_size(whole.min, size), egui::Sense::hover());
                // the tabs, down the side
                ui.scope_builder(egui::UiBuilder::new().max_rect(left.shrink2(Vec2::new(10.0, 16.0))).layout(Layout::top_down(Align::Min)), |ui| {
                    ui.label(RichText::new(if tabs.len() > SettingsTab::ALL.len() { "Menu" } else { "Settings" }).strong().size(20.0));
                    ui.add_space(10.0);
                    for &(tab, name) in tabs {
                        if look::tab(ui, name, self.settings_tab == tab).clicked() && self.settings_tab != tab {
                            self.settings_tab = tab;
                            self.rebinding_action = None;
                            self.binding_conflict = None;
                            self.pending_reset = None;
                        }
                        ui.add_space(2.0);
                    }
                    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                        if look::button(ui, close, Vec2::new(ui.available_width(), 34.0), true).clicked() {
                            closed = true;
                        }
                    });
                });
                // the tab shown
                ui.scope_builder(egui::UiBuilder::new().max_rect(right.shrink2(Vec2::new(22.0, 16.0))).layout(Layout::top_down(Align::Min)), |ui| {
                    look::title(ui, self.settings_tab.name());
                    if own && self.settings_tab.has_own() {
                        ui.label(RichText::new("This game has settings of its own, which go over these. They are in More, Settings for this game.").color(look::SOFT));
                    }
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        let tab = self.settings_tab;
                        page(self, ui, tab);
                    });
                });
            });
        closed
    }

    /// a device's Action Bindings, section by section, w/ each section's other choices
    fn controls(&mut self, ui: &mut egui::Ui, settings: &mut Settings, device: crate::bindings::Device) {
        use crate::bindings::{Device, Resolve, Section};
        use crate::preferences::Category;
        ui.label(RichText::new("Click a binding, then press its new input. Escape cancels; right-click clears.").color(look::SOFT));
        if !settings.pc.review.is_empty() {
            ui.label(
                RichText::new(format!(
                    "Your old {} bindings have no single action now; check the actions below.",
                    settings.pc.review.join(", ")
                ))
                .color(Color32::YELLOW),
            );
            if ui.button("Got it").clicked() {
                settings.pc.review.clear();
            }
        }
        if let Some((action, slot, source, others)) = self.binding_conflict.clone() {
            let names: Vec<&str> = others.iter().map(|other| other.name()).collect();
            ui.label(RichText::new(format!("{} is already {}.", source.name(), names.join(", "))).color(Color32::YELLOW));
            ui.horizontal(|ui| {
                let mut resolve = None;
                if ui.button("Swap").clicked() {
                    resolve = Some(Resolve::Swap);
                }
                if ui.button("Replace").clicked() {
                    resolve = Some(Resolve::Replace);
                }
                if ui.button("Cancel").clicked() {
                    self.binding_conflict = None;
                }
                if let Some(resolve) = resolve {
                    self.binding_conflict = None;
                    if let Err(error) = settings.pc.bindings.assign(action, slot, source, resolve) {
                        self.message = Some(binding_refused(error));
                    }
                }
            });
        }
        let (key, category, reset) = match device {
            Device::KeyboardMouse => ("keyboard_mouse", Category::KeyboardMouse, "Default keyboard and mouse"),
            Device::Controller => ("controller", Category::Controller, "Default controller"),
        };
        for section in Section::ALL {
            let id = format!("{key}/{}", section.name().to_lowercase());
            let folded = settings.folded_sections.contains(&id);
            let response = egui::CollapsingHeader::new(RichText::new(section.name()).strong().color(look::SKY))
                .id_salt(&id)
                .open(Some(!folded))
                .show(ui, |ui| {
                    self.binding_rows(ui, settings, device, section, &id);
                    if matches!(section, Section::Movement) {
                        ui.checkbox(&mut settings.pc.movement.flick_to_dash, "Flick to Dash")
                            .on_hover_text("Turn off to dash and dodge only with the Dodge binding.");
                    }
                    self.section_settings(ui, settings, device, section);
                });
            // the folds are kept with the settings, across runs
            if response.header_response.clicked() {
                if folded {
                    settings.folded_sections.retain(|shut| shut != &id);
                } else {
                    settings.folded_sections.push(id);
                }
            }
        }
        ui.add_space(6.0);
        self.reset_button(ui, settings, category, reset);
    }

    /// Kid Icarus's Presentation preferences: HUD, portraits, camera
    fn presentation(&mut self, ui: &mut egui::Ui, settings: &mut Settings) {
        use crate::preferences::{Category, Presentation};
        heading(ui, "Kid Icarus: Uprising");
        let shown = &mut settings.pc.presentation;
        ui.add(egui::Slider::new(&mut shown.hud_scale, Presentation::HUD.0..=Presentation::HUD.1).text("HUD and reticle size"));
        ui.add(egui::Slider::new(&mut shown.portrait_scale, Presentation::PORTRAIT.0..=Presentation::PORTRAIT.1).text("Portrait size"));
        ui.add(
            egui::Slider::new(&mut shown.land_camera_distance, Presentation::LAND_CAMERA.0..=Presentation::LAND_CAMERA.1)
                .text("Land Battle camera distance")
                .custom_formatter(|scale, _| format!("{:.0}%", scale * 100.0)),
        )
        .on_hover_text("How far behind Pit the camera stays on the ground. 100% is the game's own.");
        ui.add(
            egui::Slider::new(&mut shown.field_of_view, Presentation::FIELD_OF_VIEW.0..=Presentation::FIELD_OF_VIEW.1)
                .text("Field of view")
                .custom_formatter(|scale, _| format!("{:.0}%", scale * 100.0)),
        )
        .on_hover_text("How much of the scene the top screen's 3D view takes in during battles; menus keep the game's. 100% is the game's own; the game's zooms still apply on top.");
        let shown = &mut settings.pc.presentation;
        ui.label("Battle display (also on the game's More Controls)");
        ui.checkbox(&mut shown.show_health, "Health").on_hover_text("Pit's health and, in Together, your name with it.");
        ui.checkbox(&mut shown.show_score, "Score").on_hover_text("The score's label and number. Points still count.");
        ui.checkbox(&mut shown.show_battery, "Battery").on_hover_text("The console's battery indicator.");
        ui.checkbox(&mut shown.show_wifi, "Wi-Fi").on_hover_text("The console's Wi-Fi connection indicator, in lobbies, transitions and Together.");
        ui.checkbox(&mut shown.show_view, "Change View prompt");
        ui.checkbox(&mut shown.show_autosave, "Autosave").on_hover_text("The yellow autosave indicator. The game still saves.");
        ui.checkbox(&mut shown.show_portraits, "Portraits").on_hover_text("The talking characters' portraits, on either screen. Their lines still show.");
        ui.checkbox(&mut shown.show_special_orb, "Special Attack orb").on_hover_text("The blue orb that fills for a Special Attack. It still charges and fires.");
        ui.checkbox(&mut shown.show_powers, "Powers list").on_hover_text("The list of Powers on the bottom screen. Only its drawing is hidden.");
        ui.checkbox(&mut shown.show_hearts, "Hearts").on_hover_text("The box beside the chapter title with the intensity and the hearts collected, on either screen. Hearts are still collected.");
        self.reset_button(ui, settings, Category::Presentation, "Default presentation");
    }

    /// one section's actions on a device: the name, then the primary and
    /// secondary input, each a button to rebind and right-click to clear.
    fn binding_rows(&mut self, ui: &mut egui::Ui, settings: &mut Settings, device: crate::bindings::Device, section: crate::bindings::Section, id: &str) {
        use crate::bindings::Action as Act;
        // every section's columns as wide, so the inputs line up
        egui::Grid::new(id).num_columns(3).spacing([12.0, 4.0]).min_col_width(120.0).show(ui, |ui| {
            for action in section.actions(device) {
                // held, Walk runs when the keys walk by themselves
                let reversed = action == Act::Walk && settings.pc.movement.walk_by_default;
                ui.label(if reversed { "Run (hold)" } else { action.name() });
                for slot in 0..2 {
                    let bound = settings.pc.bindings.sources(device, action).get(slot).copied();
                    let text = match (self.rebinding_action == Some((action, device, slot)), bound) {
                        (true, _) if action.stick() => "move a stick…".to_owned(),
                        (true, _) if device == crate::bindings::Device::Controller => "press a button…".to_owned(),
                        (true, _) => "press…".to_owned(),
                        (false, Some(source)) => source.name(),
                        (false, None) => "—".to_owned(),
                    };
                    let button = ui.add_sized([120.0, 20.0], egui::Button::new(text));
                    if button.clicked() {
                        self.rebinding_action = Some((action, device, slot));
                        self.binding_conflict = None;
                    }
                    if button.secondary_clicked() && bound.is_some() {
                        if let Err(error) = settings.pc.bindings.clear(device, action, slot) {
                            self.message = Some(binding_refused(error));
                        }
                    }
                }
                ui.end_row();
            }
        });
    }

    /// the choices a section has on a device besides its bindings: Walk's
    /// on the keyboard's Movement, each device's aim feel in its Aim, the
    /// Idol View's orbit in the keyboard's Idols.
    fn section_settings(&mut self, ui: &mut egui::Ui, settings: &mut Settings, device: crate::bindings::Device, section: crate::bindings::Section) {
        use crate::bindings::{Device, Section};
        use crate::preferences::{GyroMode, Movement};
        let aim = &mut settings.pc.aim;
        match (device, section) {
            (Device::KeyboardMouse, Section::Movement) => {
                let (low, high) = Movement::WALK_LEAN;
                ui.add(
                    egui::Slider::new(&mut settings.pc.movement.walk_lean, low..=high)
                        .text("Walk speed")
                        .custom_formatter(|lean, _| format!("{:.0}%", lean * 100.0)),
                )
                .on_hover_text("How far the movement keys push the stick while walking. Higher is faster; Pit never dashes while walking.");
                ui.checkbox(&mut settings.pc.movement.walk_by_default, "Walk by default")
                    .on_hover_text("The movement keys walk by themselves, and holding Run makes Pit run, dash and sprint.");
            }
            (Device::KeyboardMouse, Section::Aim) => {
                ui.add(egui::Slider::new(&mut aim.air_mouse_sensitivity, 0.1..=3.0).text("Air Battle mouse sensitivity"));
                ui.add(egui::Slider::new(&mut aim.land_mouse_sensitivity, 0.1..=3.0).text("Land Battle mouse sensitivity"));
                ui.horizontal(|ui| {
                    ui.checkbox(&mut aim.mouse_invert_x, "Invert mouse horizontally");
                    ui.checkbox(&mut aim.mouse_invert_y, "Invert mouse vertically");
                });
            }
            (Device::KeyboardMouse, Section::Idols) => {
                ui.add(egui::Slider::new(&mut aim.idol_view_sensitivity, 0.25..=3.0).text("Idol View orbit sensitivity"));
            }
            (Device::Controller, Section::Movement) => {
                ui.label(RichText::new("The left stick always moves Pit. These add buttons that move him too.").weak());
            }
            (Device::Controller, Section::Aim) => {
                ui.label(RichText::new("The right stick always aims. These add buttons that aim too.").weak());
                ui.add(egui::Slider::new(&mut aim.air_stick_sensitivity, 0.25..=3.0).text("Air Battle stick sensitivity"));
                ui.add(egui::Slider::new(&mut aim.land_stick_sensitivity, 0.25..=3.0).text("Land Battle stick sensitivity"));
                ui.add(egui::Slider::new(&mut aim.dead_zone, 0.0..=0.5).text("Stick dead zone"));
                ui.horizontal(|ui| {
                    ui.checkbox(&mut aim.stick_invert_x, "Invert right stick horizontally");
                    ui.checkbox(&mut aim.stick_invert_y, "Invert right stick vertically");
                });
                ui.horizontal(|ui| {
                    ui.label("Gyro aim");
                    for (mode, name) in [(GyroMode::Off, "Off"), (GyroMode::Always, "Always on"), (GyroMode::Hold, "Hold to aim")] {
                        ui.radio_value(&mut aim.gyro, mode, name);
                    }
                });
                ui.add_enabled(aim.gyro != GyroMode::Off, egui::Slider::new(&mut aim.gyro_sensitivity, 0.25..=4.0).text("Gyro sensitivity"));
                ui.horizontal(|ui| {
                    ui.checkbox(&mut aim.gyro_invert_x, "Invert gyro horizontally");
                    ui.checkbox(&mut aim.gyro_invert_y, "Invert gyro vertically");
                    if ui.button("Calibrate").on_hover_text("Lay the controller still for a second").clicked() {
                        self.calibrate_gyro = true;
                    }
                });
                ui.label(RichText::new(&self.gyro_status).weak());
            }
            _ => {}
        }
    }

    /// a Restore Defaults button for one category, asking before it does.
    fn reset_button(&mut self, ui: &mut egui::Ui, settings: &mut Settings, category: crate::preferences::Category, text: &str) {
        if self.pending_reset != Some(category) {
            if ui.button(text).clicked() {
                self.pending_reset = Some(category);
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.label(format!("{text}?"));
            if ui.button("Restore").clicked() {
                category.restore_defaults(settings);
                self.rebinding_action = None;
                self.pending_reset = None;
            }
            if ui.button("Cancel").clicked() {
                self.pending_reset = None;
            }
        });
    }
}

/// a heading inside a Settings tab: sky blue, w/ a little room above
fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).strong().size(15.0).color(look::SKY));
}

/// the Game tab: the dump and how the console is emulated
fn game_tab(ui: &mut egui::Ui, settings: &mut Settings, program_id: Option<u64>, actions: &mut Vec<Action>) {
    heading(ui, "Dump");
    ui.horizontal(|ui| {
        match &settings.dump {
            Some(dump) => ui.label(dump.display().to_string()),
            None => ui.label(RichText::new("none").color(look::SOFT)),
        };
        if ui.button("Choose…").clicked() {
            actions.push(Action::ChooseDump);
        }
        if settings.dump.is_some()
            && ui
                .button("Export for Android…")
                .on_hover_text("Compile an Android ARM64 .so from your dump to import into the Android app.")
                .clicked()
        {
            actions.push(Action::ExportAndroid);
        }
    });
    ui.checkbox(&mut settings.recompile_on_startup, "Automatically recompile on startup")
        .on_hover_text("When off, startup uses a compatible build or opens the Setup Screen, where you can recompile manually.");
    heading(ui, "Emulation");
    language(ui, &mut settings.language, program_id);
    egui::ComboBox::from_label("Cameras")
        .selected_text(settings.camera.name())
        .show_ui(ui, |ui| {
            for source in CameraSource::ALL {
                ui.selectable_value(&mut settings.camera, source, source.name());
            }
        })
        .response
        .on_hover_text("What the console's cameras see. The computer's camera turns on only while a game takes pictures.");
    if settings.camera == CameraSource::Picture {
        ui.horizontal(|ui| {
            ui.label("Picture");
            match &settings.camera_picture {
                Some(path) => ui.label(path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()),
                None => ui.label(RichText::new("none").color(look::SOFT)),
            };
            if ui.button("Choose…").clicked() {
                actions.push(Action::ChooseCameraPicture);
            }
        });
    }
    egui::ComboBox::from_label("Microphone")
        .selected_text(settings.microphone.name())
        .show_ui(ui, |ui| {
            for source in MicrophoneSource::ALL {
                ui.selectable_value(&mut settings.microphone, source, source.name());
            }
        })
        .response
        .on_hover_text("What the console's microphone hears. The computer's microphone is open only while the game listens. Holding M blows into it either way.");
    code(ui, &mut settings.recompiled);
    ui.label(RichText::new("It changes with the next game started, or Reset.").color(look::SOFT));
}

/// the Display tab's emulator half: how the screens are drawn and laid out
fn display_tab(ui: &mut egui::Ui, settings: &mut Settings, frame_rate_display_hz: Option<f64>) {
    heading(ui, "Graphics");
    egui::ComboBox::from_label("Presented with")
        .selected_text(match settings.renderer {
            Renderer::Vulkan => "Vulkan",
            Renderer::OpenGl => "OpenGL",
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut settings.renderer, Renderer::Vulkan, "Vulkan");
            ui.selectable_value(&mut settings.renderer, Renderer::OpenGl, "OpenGL");
        });
    rasterizer(ui, &mut settings.hardware_rasterizer);
    ui.add_enabled_ui(settings.hardware_rasterizer, |ui| {
        resolution(ui, &mut settings.resolution);
        texture_packs(ui, &mut settings.texture_packs);
    });
    egui::ComboBox::from_label("Presentation")
        .selected_text(settings.presentation.name())
        .show_ui(ui, |ui| {
            for presentation in Presentation::ALL {
                ui.selectable_value(&mut settings.presentation, presentation, presentation.name());
            }
        })
        .response
        .on_hover_text("V-Sync waits for each refresh. Adaptive V-Sync lets a late picture through at once and can tear. Fast V-Sync shows the newest picture at each refresh without waiting. Off shows each picture at once and can tear. Auto chooses based on the frame rate when High Refresh Mode is active. OpenGL supports V-Sync on or off.");
    if let Some(display_hz) = frame_rate_display_hz {
        egui::ComboBox::from_label("Frame rate")
            .selected_text(settings.frame_rate.name(display_hz))
            .show_ui(ui, |ui| {
                // a lock under 30 fps would slow the game, the step being at most two console frames
                for rate in FrameRate::ALL.into_iter().filter(|rate| rate.fits(display_hz)) {
                    ui.selectable_value(&mut settings.frame_rate, rate, rate.name(display_hz));
                }
            })
            .response
            .on_hover_text("How often the game updates and shows a picture. Refresh locks need V-Sync, which Auto picks. A cap or Uncapped can judder on displays without variable refresh.");
    }
    heading(ui, "Screens");
    dual_screen(ui, settings);
    window_scale(ui, &mut settings.scale);
    screens(ui, &mut settings.layout);
    rotation(ui, &mut settings.orientation);
    filter(ui, &mut settings.filter);
    integer_scale(ui, &mut settings.integer_scale);
    top_shape(ui, &mut settings.top_shape);
    heading(ui, "3D");
    stereo_3d(ui, &mut settings.stereo);
    ui.add_enabled_ui(settings.stereo != Stereo3d::Off, |ui| {
        depth_3d(ui, &mut settings.depth_3d);
        ui.checkbox(&mut settings.swap_eyes, "Swap eyes").on_hover_text("Each eye gets the other's picture, for cross-eyed viewing, glasses worn backwards or a display that counts its halves or rows the other way.");
    });
    ui.label(RichText::new("F9 switches layouts while playing, F10 between the top and the bottom screen alone. The presenter changes the next time UprisingHack starts.").color(look::SOFT));
}

/// the Sound & interface tab
fn sound_interface_tab(ui: &mut egui::Ui, settings: &mut Settings) {
    heading(ui, "Sound");
    ui.add(egui::Slider::new(&mut settings.volume, 0.0..=1.0).text("Volume").show_value(false));
    ui.checkbox(&mut settings.mute, "Mute");
    heading(ui, "Interface");
    ui.checkbox(&mut settings.show_fps, "Show the frame rate");
    ui.checkbox(&mut settings.developer_tools, "Developer tools")
        .on_hover_text("The Debug window, on F7 while playing: warp to any part of a chapter, invincibility and hearts. The game saves what it changes.");
    if cfg!(windows) {
        ui.checkbox(&mut settings.show_log, "Show the log window").on_hover_text("The console window beside the game. The log is still written to its file.");
    }
}

/// why an Action Binding was not changed.
fn binding_refused(error: crate::bindings::BindError) -> String {
    match error {
        crate::bindings::BindError::Required(action) => format!("{} must keep an input on each device.", action.name()),
        crate::bindings::BindError::NotOnDevice(action) => format!("{} takes keyboard and mouse inputs only.", action.name()),
        crate::bindings::BindError::WrongKind(action) if action.stick() => format!("{} takes a stick.", action.name()),
        crate::bindings::BindError::WrongKind(action) => format!("{} takes a button, not a stick.", action.name()),
        crate::bindings::BindError::NotTap(action) => format!("The wheel taps, so it cannot hold {}.", action.name()),
        crate::bindings::BindError::NoSuchSlot => "There are two inputs an action.".to_owned(),
    }
}

impl Menus {

    /// the Mod List, when open: each Mod switched on or off and moved in the Load Order, the top one winning
    pub fn mod_list(&mut self, ctx: &egui::Context) -> Vec<Action> {
        let mut actions = Vec::new();
        let Some(list) = self.mod_list.as_mut() else { return actions };
        let before = list.mods.clone();
        let mut open = true;
        let room = ctx.content_rect().height() - 16.0;
        egui::Window::new(format!("Mods for {}", list.name))
            .id(egui::Id::new("mod list"))
            .open(&mut open)
            .vscroll(true)
            .default_size([460.0, room.min(480.0)])
            .max_height(room)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Each folder in the game's mods folder is a Mod, laid out the way Luma3DS and Citra take one. Where two change the same thing, the higher one wins.").weak(),
                );
                ui.separator();
                if list.mods.is_empty() {
                    ui.label(RichText::new("No Mods yet. Open the folder and put each Mod in a folder of its own.").weak());
                }
                let count = list.mods.len();
                let mut moved = None;
                for (at, each) in list.mods.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.add_enabled(at > 0, egui::Button::new("▲").small()).on_hover_text("Higher, so it wins over the one above").clicked() {
                            moved = Some((at, at - 1));
                        }
                        if ui.add_enabled(at + 1 < count, egui::Button::new("▼").small()).on_hover_text("Lower").clicked() {
                            moved = Some((at, at + 1));
                        }
                        ui.checkbox(&mut each.enabled, &each.name);
                        if each.changes_code() {
                            ui.label(RichText::new("code").color(Color32::from_rgb(220, 180, 100))).on_hover_text("Changes the game's code, so switching it on or off asks for a recompile.");
                        }
                    });
                }
                if let Some((from, to)) = moved {
                    list.mods.swap(from, to);
                }
                if list.mods.iter().any(zakuro_core::mods::Mod::loose) {
                    ui.separator();
                    ui.label(
                        RichText::new("The loose files are the files at the top of the mods folder, put there the way Mods went before. Move them into a Mod of their own so they can be named and ordered like the rest.")
                            .weak(),
                    );
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut list.gather_name).desired_width(160.0).hint_text("Mod name"));
                        if ui.add_enabled(!list.gather_name.trim().is_empty(), egui::Button::new("Move into its own Mod")).clicked() {
                            actions.push(Action::GatherLoose(list.wanted.clone(), list.gather_name.trim().to_owned()));
                        }
                    });
                }
                let patches: Vec<&str> = match zakuro_core::aim_mouse::ported(list.wanted.program_id) {
                    true => list.mods.iter().filter(|each| each.enabled && grown_code(each)).map(|each| each.name.as_str()).collect(),
                    false => Vec::new(),
                };
                if !patches.is_empty() {
                    ui.separator();
                    ui.label(RichText::new(format!(
                        "{} adds code to the game, as the C-Stick & Gyro Patch does. Stick Aim and Gyro Aim are built in now and don't need it, and it keeps code patches such as 60 FPS from working: switch it off unless you want it for something else.",
                        patches.join(", ")
                    )).color(Color32::from_rgb(220, 180, 100)));
                }
                if !list.conflicts.is_empty() {
                    ui.separator();
                    ui.label(RichText::new("Replaced by more than one enabled Mod, the top one's is taken:").color(Color32::from_rgb(230, 160, 80)));
                    for conflict in list.conflicts.iter().take(12) {
                        ui.label(RichText::new(format!("{}: {}", conflict.path, conflict.mods.join(" over "))).weak());
                    }
                    if list.conflicts.len() > 12 {
                        ui.label(RichText::new(format!("and {} more", list.conflicts.len() - 12)).weak());
                    }
                }
                ui.separator();
                let code_changed = code_mods(&list.mods) != list.code_at_open;
                if code_changed {
                    ui.label(RichText::new("The Mods changing the code are different now. Recompile the game so they run at full speed: until then the code they change runs in the interpreter.").color(Color32::from_rgb(220, 180, 100)));
                }
                ui.label(RichText::new("Changes take effect the next time the game starts.").weak());
                ui.horizontal(|ui| {
                    if ui.button("Open folder").clicked() {
                        actions.push(Action::ModsFolder(list.wanted.program_id));
                    }
                    if ui.button("Refresh").on_hover_text("Read the mods folder again, after adding or removing a Mod.").clicked() {
                        actions.push(Action::Mods(list.wanted.clone()));
                    }
                    if code_changed && ui.button("Recompile").clicked() {
                        actions.push(Action::Recompile(vec![list.wanted.clone()]));
                        list.code_at_open = code_mods(&list.mods);
                    }
                });
            });
        if list.mods != before {
            actions.push(Action::SaveMods(list.wanted.program_id, list.mods.clone()));
        }
        if !open {
            self.mod_list = None;
        }
        actions
    }

    /// the window of what a game has of its own, when open
    pub fn game_settings(&mut self, ctx: &egui::Context, settings: &mut Settings) -> Vec<Action> {
        let mut actions = Vec::new();
        let Some((program_id, name)) = self.game_settings.clone() else { return actions };
        let key = game_key(program_id);
        let mut game = settings.per_game.get(&key).cloned().unwrap_or_default();
        let before = game.clone();
        let general: &Settings = settings;
        let mut open = true;
        let room = ctx.content_rect().height() - 16.0;
        egui::Window::new(format!("Settings for {name}"))
            .id(egui::Id::new("game settings"))
            .open(&mut open)
            .vscroll(true)
            .default_size([420.0, room.min(540.0)])
            .max_height(room)
            .show(ctx, |ui| {
                ui.label(RichText::new("Tick what this game is to have of its own. The rest follows the general settings.").weak());
                ui.separator();
                ui.heading("Graphics");
                own(ui, &mut game.hardware_rasterizer, &general.hardware_rasterizer, rasterizer);
                own(ui, &mut game.resolution, &general.resolution, resolution);
                own(ui, &mut game.texture_packs, &general.texture_packs, texture_packs);
                own(ui, &mut game.scale, &general.scale, window_scale);
                own(ui, &mut game.layout, &general.layout, screens);
                own(ui, &mut game.orientation, &general.orientation, rotation);
                own(ui, &mut game.filter, &general.filter, filter);
                own(ui, &mut game.integer_scale, &general.integer_scale, integer_scale);
                own(ui, &mut game.top_shape, &general.top_shape, top_shape);
                own(ui, &mut game.stereo, &general.stereo, stereo_3d);
                own(ui, &mut game.depth_3d, &general.depth_3d, depth_3d);
                ui.separator();
                ui.heading("Emulation");
                own(ui, &mut game.language, &general.language, |ui, value| language(ui, value, Some(program_id)));
                own(ui, &mut game.recompiled, &general.recompiled, code);
                ui.separator();
                ui.label(RichText::new("Where the 3D is drawn, its resolution, the texture packs, the language and what runs the code change the next time the game starts, or with Reset.").weak());
                if ui.add_enabled(game != GameSettings::default(), egui::Button::new("Follow the general settings in everything")).clicked() {
                    game = GameSettings::default();
                }
            });
        if !open {
            self.game_settings = None;
        }
        if game != before {
            match game == GameSettings::default() {
                true => drop(settings.per_game.remove(&key)),
                false => drop(settings.per_game.insert(key, game)),
            }
            actions.push(Action::Settings);
        }
        actions
    }

    /// a message box, when there's something to tell
    /// the keyboard a game opened to get text typed in, it waits till a button closes it
    pub fn keyboard(&mut self, ctx: &egui::Context, request: &Request) -> Option<Action> {
        let fresh = self.typing.as_ref().is_none_or(|(asked, _)| asked != request);
        if fresh {
            self.typing = Some((request.clone(), request.text.clone()));
        }
        let (_, text) = self.typing.as_mut()?;
        let confirm = request.buttons.len() - 1;
        let mut action = None;
        egui::Window::new("Keyboard")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(text)
                        .hint_text(&request.hint)
                        .char_limit(request.max_length)
                        .desired_width(260.0),
                );
                if fresh {
                    field.request_focus();
                }
                let valid = request.accepts(text);
                ui.horizontal(|ui| {
                    for (button, label) in request.buttons.iter().enumerate() {
                        // Kid Icarus names its confirm button DUMMY; the console's keyboard draws its own OK
                        let label = if label.eq_ignore_ascii_case("dummy") { "Submit" } else { label.as_str() };
                        if ui.add_enabled(button != confirm || valid, egui::Button::new(label)).clicked() {
                            action = Some(Action::Keyboard(text.clone(), button));
                        }
                    }
                });
                // enter confirms, when the text will do
                if valid && field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    action = Some(Action::Keyboard(text.clone(), confirm));
                }
            });
        if action.is_some() {
            self.typing = None;
        }
        action
    }

    /// asks whether to download a compiler, since there's none to recompile w/, or only a slower one
    pub fn compiler_offer(&mut self, ctx: &egui::Context, settings: &mut Settings) -> Vec<Action> {
        let Some((games, instead)) = self.compiler_offer.clone() else { return Vec::new() };
        let compiler = crate::compiler::download_name();
        let size = crate::compiler::download_size().map_or_else(String::new, |size| format!(" ({} MB download)", size / 1_000_000));
        let mut actions = Vec::new();
        egui::Window::new("Recompile")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                match &instead {
                    Some(found) => ui.label(format!(
                        "UprisingHack found {found} on this computer, and can recompile the game with it. {compiler} recompiles faster, and UprisingHack can download it{size} into its own tools folder."
                    )),
                    None => ui.label(format!(
                        "UprisingHack can download {compiler}{size} into its own tools folder to recompile the game."
                    )),
                };
                if ui
                    .checkbox(&mut settings.recompile_on_startup, "Ask to recompile at launch")
                    .on_hover_text("When off, launch uses a compatible build or opens the Setup Screen without prompting to recompile.")
                    .changed()
                {
                    actions.push(Action::Settings);
                }
                ui.horizontal(|ui| {
                    let download = if instead.is_some() { format!("Download {compiler} and recompile") } else { "Download it and recompile".to_owned() };
                    if ui.button(download).clicked() {
                        actions.push(Action::DownloadCompiler(games.clone()));
                        self.compiler_offer = None;
                    }
                    if let Some(found) = &instead {
                        if ui.button(format!("Use {found}")).clicked() {
                            actions.push(Action::KeepCompiler(games));
                            self.compiler_offer = None;
                        }
                    }
                    if ui.button("Not now").clicked() {
                        self.compiler_offer = None;
                    }
                });
            });
        actions
    }

    /// shows live progress while exporting an Android ARM64 `.so`
    pub fn android_export(
        &mut self,
        ctx: &egui::Context,
        job: Option<&crate::recompile::AndroidExportJob>,
    ) -> Option<Action> {
        let job = job?;
        let stage = job.stage();
        let elapsed = job.elapsed().as_secs();
        let mut action = None;
        egui::Window::new("Export for Android")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(360.0);
                match &stage {
                    crate::recompile::AndroidExportStage::Done(path) => {
                        ui.label("Android ARM64 library exported.");
                        ui.add_space(4.0);
                        ui.label(RichText::new(path.display().to_string()).monospace());
                        ui.add_space(6.0);
                        ui.label("Copy this .so file to your phone and tap \"Import compiled code (.so)\" in the Android app.");
                        ui.add_space(8.0);
                        if ui.button("OK").clicked() {
                            action = Some(Action::CloseAndroidExport);
                        }
                    }
                    crate::recompile::AndroidExportStage::Failed(error) => {
                        ui.label(RichText::new("Android export failed").strong().color(look::PROBLEM));
                        ui.add_space(4.0);
                        ui.label(error.as_str());
                        ui.add_space(8.0);
                        if ui.button("OK").clicked() {
                            action = Some(Action::CloseAndroidExport);
                        }
                    }
                    _ => {
                        let text = match &stage {
                            crate::recompile::AndroidExportStage::Downloading(f) => {
                                format!("Downloading compiler, {:.0}%", f * 100.0)
                            }
                            crate::recompile::AndroidExportStage::Generating(desc) => {
                                format!("Finding the game's code ({desc})")
                            }
                            crate::recompile::AndroidExportStage::Compiling { done, total } => {
                                format!("Compiling {done} of {total}")
                            }
                            crate::recompile::AndroidExportStage::Linking => {
                                "Linking Android ARM64 library".to_owned()
                            }
                            _ => String::new(),
                        };
                        let label = format!("{text} · {}:{:02}", elapsed / 60, elapsed % 60);
                        look::progress(ui, stage.fraction(), &label);
                        ui.add_space(8.0);
                        if ui.button("Cancel").clicked() {
                            action = Some(Action::CancelAndroidExport);
                        }
                    }
                }
            });
        action
    }

    pub fn message(&mut self, ctx: &egui::Context) {
        let Some(text) = self.message.clone() else { return };
        // a line of recompiles that all fail makes it long, and it scrolls to keep the OK that closes it on the screen
        let room = (ctx.content_rect().height() - 120.0).max(60.0);
        egui::Window::new("UprisingHack")
            .id(egui::Id::new("message"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(room).show(ui, |ui| ui.label(text.as_str()));
                ui.horizontal(|ui| {
                    if let Some((_, report)) = self.report.as_ref().filter(|(about, _)| *about == text) {
                        if ui.button("Copy info for a report").clicked() {
                            ui.ctx().copy_text(report.clone());
                        }
                    }
                    if ui.button("OK").clicked() {
                        self.message = None;
                        self.report = None;
                    }
                });
            });
    }
}

/// a row of a game's own settings
/// ticked, the game has a value of its own, starting from the general one
/// unticked, it follows the general one, which shows greyed out
fn own<T: Clone>(ui: &mut egui::Ui, own: &mut Option<T>, general: &T, row: impl FnOnce(&mut egui::Ui, &mut T)) {
    ui.horizontal(|ui| {
        let mut ticked = own.is_some();
        if ui.checkbox(&mut ticked, "").on_hover_text("This game's own, rather than the general setting.").changed() {
            *own = ticked.then(|| general.clone());
        }
        let mut value = own.clone().unwrap_or_else(|| general.clone());
        ui.add_enabled_ui(ticked, |ui| row(ui, &mut value));
        if ticked {
            *own = Some(value);
        }
    });
}

fn rasterizer(ui: &mut egui::Ui, value: &mut bool) {
    ui.checkbox(value, "Draw the 3D on the GPU");
}

fn resolution(ui: &mut egui::Ui, value: &mut u32) {
    ui.add(egui::Slider::new(value, 1..=8).text("Resolution").suffix("x"))
        .on_hover_text("How many times the console's resolution the 3D is drawn at. Past what the window shows, the extra pixels smooth the edges, at a cost to the GPU that grows fast.");
}

fn texture_packs(ui: &mut egui::Ui, value: &mut bool) {
    ui.checkbox(value, "Texture packs")
        .on_hover_text("Draw a game's texture pack, made for Citra or Azahar, put in the textures folder of the game's mods folder, and its Dynamic Input Textures: the button pictures in its textures drawn as your keys and controller buttons.");
}

/// Dual Screen Mode, which brings the bottom screen back into the window
/// as it goes on and leaves the top screen alone as it goes off
fn dual_screen(ui: &mut egui::Ui, settings: &mut Settings) {
    let response = ui
        .checkbox(&mut settings.dual_screen, "Dual screen mode")
        .on_hover_text("Shows both screens as the 3DS does: the menus, pause menu, Fiend's Cauldron, hearts and narration stay on the bottom screen, where the mouse touches them. The top screen stays as wide as before. Turning it on shows the top over the bottom, and Screens picks another arrangement.");
    if response.changed() {
        settings.layout = match (settings.dual_screen, settings.layout) {
            (true, Screens::TopOnly | Screens::BottomOnly) => Screens::Stacked,
            (false, _) => Screens::TopOnly,
            (true, both) => both,
        };
    }
}

fn window_scale(ui: &mut egui::Ui, value: &mut u32) {
    ui.add(egui::Slider::new(value, 1..=6).text("Window scale"));
}

fn screens(ui: &mut egui::Ui, value: &mut Screens) {
    egui::ComboBox::from_label("Screens").selected_text(value.name()).show_ui(ui, |ui| {
        for layout in Screens::ALL {
            ui.selectable_value(value, layout, layout.name());
        }
    });
}

fn rotation(ui: &mut egui::Ui, value: &mut Orientation) {
    egui::ComboBox::from_label("Rotation").selected_text(value.name()).show_ui(ui, |ui| {
        for orientation in Orientation::ALL {
            ui.selectable_value(value, orientation, orientation.name());
        }
    });
}

fn filter(ui: &mut egui::Ui, value: &mut Filter) {
    egui::ComboBox::from_label("Filter")
        .selected_text(value.name())
        .show_ui(ui, |ui| {
            for filter in Filter::ALL {
                ui.selectable_value(value, filter, filter.name());
            }
        })
        .response
        .on_hover_text("How the screens' pixels look scaled up: smooth, sharp with soft edges, or plain squares.");
}

fn integer_scale(ui: &mut egui::Ui, value: &mut bool) {
    ui.checkbox(value, "Scale by whole numbers only").on_hover_text("Every pixel gets the same size, with a border around the screens.");
}

fn top_shape(ui: &mut egui::Ui, value: &mut TopShape) {
    egui::ComboBox::from_label("Top screen shape")
        .selected_text(value.name())
        .show_ui(ui, |ui| {
            for shape in TopShape::ALL {
                ui.selectable_value(value, shape, shape.name());
            }
        })
        .response
        .on_hover_text("Shows the top screen wider than the console's. Games still draw it at the console's shape, so only turn this on with a widescreen code for the game, which draws a wider scene to match. Kid Icarus: Uprising draws a wider view by itself. Fit the window makes the top screen as wide as the window leaves it beside or over the bottom screen, up to 32:9.");
}

/// Stereo 3D's output (ADR 0020)
fn stereo_3d(ui: &mut egui::Ui, value: &mut Stereo3d) {
    egui::ComboBox::from_label("Stereo 3D")
        .selected_text(value.name())
        .show_ui(ui, |ui| {
            for mode in Stereo3d::ALL {
                ui.selectable_value(value, mode, mode.name());
            }
        })
        .response
        .on_hover_text("Shows the top screen in 3D, a picture for each eye, as the console's 3D screen does. Side by side and top and bottom are for 3D TVs and for VR headsets through an app that shows a 3D desktop or window. Only while it is on does the game draw the top screen twice. Menus stay flat for now.");
}

/// how deep the 3D is, the console's 3D slider
fn depth_3d(ui: &mut egui::Ui, value: &mut u32) {
    ui.add(egui::Slider::new(value, 0..=100).text("Depth"))
        .on_hover_text("How far apart the eyes' pictures are, the console's 3D slider. 0 is flat.");
}

/// the console's language, offering only the languages the Kid Icarus dump
/// of program_id has text for; one it lacks shows the language it plays in
fn language(ui: &mut egui::Ui, value: &mut Language, program_id: Option<u64>) {
    let has = Language::of_title(program_id);
    let plays = value.for_title(program_id);
    let shown = if plays == *value { plays.name().to_owned() } else { format!("{} (the game has no {})", plays.name(), value.name()) };
    let hover = match has {
        [only] => format!("The Japanese game is always in {}.", only.name()),
        _ if has.len() < Language::ALL.len() => {
            let names: Vec<&str> = has.iter().map(|language| language.name()).collect();
            let (last, rest) = names.split_last().expect("a dump has a language");
            format!("The console's system language. Your dump has text in {} and {last}. It changes with the next game started, or Reset.", rest.join(", "))
        }
        _ => "The console's system language, which titles pick their localised text and files by. It changes with the next game started, or Reset.".to_owned(),
    };
    ui.add_enabled_ui(has.len() > 1, |ui| {
        egui::ComboBox::from_label("Language")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for &language in has {
                    ui.selectable_value(value, language, language.name());
                }
            })
            .response
            .on_hover_text(&hover)
            .on_disabled_hover_text(&hover);
    });
}

/// what runs the game's code
fn code(ui: &mut egui::Ui, recompiled: &mut bool) {
    ui.radio_value(recompiled, true, "Recompiled code when there is some");
    ui.radio_value(recompiled, false, "Interpreter only");
}

/// a line a GameOverlay keeps over the game, in the bottom right corner
pub fn corner(ctx: &egui::Context, text: &str) {
    egui::Area::new(egui::Id::new("overlay corner"))
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-8.0, -8.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(text);
            });
        });
}

/// the games that aren't recompiling or waiting to, each once, the same game being in the folder twice as a .3ds and a .cci say
#[allow(dead_code)]
fn idle(games: impl Iterator<Item = Wanted>, jobs: &[Job], waiting: &[Wanted]) -> Vec<Wanted> {
    let busy = |id: u64| waiting.iter().any(|wanted| wanted.program_id == id) || jobs.iter().any(|job| job.program_id == id && !job.stage().finished());
    let mut idle: Vec<Wanted> = Vec::new();
    for game in games {
        if !busy(game.program_id) && !idle.iter().any(|wanted| wanted.program_id == game.program_id) {
            idle.push(game);
        }
    }
    idle
}

/// a recompile's progress bar w/ where it is
fn progress(ui: &mut egui::Ui, job: &Job) {
    let stage = job.stage();
    let text = match &stage {
        Stage::Downloading(arrived) => format!("downloading the compiler, {:.0}%", arrived * 100.0),
        Stage::Generating => "finding the code".to_owned(),
        Stage::Compiling { done, total } => format!("compiling {done} of {total}"),
        Stage::Installing => "installing".to_owned(),
        Stage::Done => "done".to_owned(),
        Stage::Failed(error) => format!("failed, {error}"),
    };
    let minutes = job.elapsed().as_secs() / 60;
    let seconds = job.elapsed().as_secs() % 60;
    ui.add(egui::ProgressBar::new(stage.fraction()).desired_width(220.0).text(format!("{text}, {minutes}:{seconds:02}")));
}

/// a key as a person would call it
pub fn key_name(key: KeyCode) -> String {
    let name = format!("{key:?}");
    for prefix in ["Key", "Digit", "Arrow"] {
        if let Some(rest) = name.strip_prefix(prefix) {
            return rest.to_owned();
        }
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_background_fills_the_area_without_stretching() {
        // a square picture in a wide area loses its top and bottom
        let wide = cover(Vec2::new(200.0, 100.0), [100, 100]);
        assert_eq!((wide.min.x, wide.max.x), (0.0, 1.0));
        assert_eq!((wide.min.y, wide.max.y), (0.25, 0.75));
        // and in a tall one its sides
        let tall = cover(Vec2::new(100.0, 200.0), [100, 100]);
        assert_eq!((tall.min.x, tall.max.x), (0.25, 0.75));
        assert_eq!((tall.min.y, tall.max.y), (0.0, 1.0));
    }

    #[test]
    fn big_pictures_are_scaled_down_keeping_their_shape() {
        let path = std::env::temp_dir().join(format!("zakuro-background-{}.png", std::process::id()));
        image::RgbaImage::from_pixel(BACKGROUND_SIDE * 2, BACKGROUND_SIDE, image::Rgba([10, 20, 30, 255])).save(&path).unwrap();
        let decoded = decode(&path);
        std::fs::remove_file(&path).ok();
        let decoded = decoded.unwrap();
        assert_eq!(decoded.size, [BACKGROUND_SIDE as usize, BACKGROUND_SIDE as usize / 2]);
        assert_eq!(decoded.pixels[0].to_array(), [10, 20, 30, 255]);
        assert!(decode(Path::new("/nowhere/at/all.png")).is_err());
    }

    /// the settings stay inside a short screen, scrolling in it instead of running past its bottom
    #[test]
    fn the_settings_fit_a_short_screen() {
        let ctx = egui::Context::default();
        let mut menus = Menus { settings_open: true, ..Menus::default() };
        let mut settings = Settings::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 360.0));
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| {
                menus.settings(ui.ctx(), &mut settings, false, None);
            })
            .drop_without_applying_deltas();
        }
        let window = ctx.memory(|memory| memory.area_rect(egui::Id::new("settings"))).unwrap();
        assert!(screen.contains_rect(window), "{window:?} in {screen:?}");
    }

    /// a controller's Tab, Down and Enter move egui's focus into a window,
    /// down its buttons, and press the one focused, as they do in the
    /// Frontend Menu's windows.
    #[test]
    fn controller_keys_focus_and_press_a_window_button() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 300.0));
        let mut pressed = Vec::new();
        // Tab takes the title bar's collapse button first, then Down goes into the window
        let keys = [egui::Key::Tab, egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::Enter];
        for key in [None].into_iter().chain(keys.map(Some)) {
            let events = key.map(|key| crate::gui::tap(key).to_vec()).unwrap_or_default();
            let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            ctx.run_ui(input, |ui| {
                egui::Window::new("menu").show(ui.ctx(), |ui| {
                    for name in ["Resume", "Settings", "UprisingHack"] {
                        if ui.button(name).clicked() {
                            pressed.push(name);
                        }
                    }
                });
            })
            .drop_without_applying_deltas();
        }
        assert_eq!(pressed, ["Settings"]);
    }

    /// Back closes the window the Frontend Menu opened before the menu,
    /// which shows again under it, and then the menu.
    #[test]
    fn back_closes_the_window_on_top_first() {
        let mut menus = Menus { menu_open: true, settings_open: true, ..Menus::default() };
        assert!(menus.child_open());
        assert!(menus.back());
        assert!(menus.menu_open && !menus.settings_open && !menus.child_open());
        assert!(menus.back());
        assert!(!menus.over_game());
        assert!(!menus.back());
    }

    /// runs a frame of a panel w/ one row of a game's settings, clicking where the row starts when asked to
    fn frame_of_a_row(ctx: &egui::Context, click: bool, mut row: impl FnMut(&mut egui::Ui)) {
        let at = egui::pos2(16.0, 16.0);
        let mut events = vec![egui::Event::PointerMoved(at)];
        if click {
            let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            events.extend([press(true), press(false)]);
        }
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 200.0));
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        let panel = egui::Frame::NONE.inner_margin(8.0);
        ctx.run_ui(input, |ui| drop(panel.show(ui, |ui| row(ui)))).drop_without_applying_deltas();
    }

    /// ticking a row gives the game the general value to start from, and unticking it has the game follow the general setting again
    #[test]
    fn ticking_a_row_gives_the_game_a_value_of_its_own() {
        let ctx = egui::Context::default();
        let mut value = None;
        for expected in [Some(3), None] {
            frame_of_a_row(&ctx, false, |ui| own(ui, &mut value, &3u32, resolution));
            frame_of_a_row(&ctx, true, |ui| own(ui, &mut value, &3u32, resolution));
            assert_eq!(value, expected);
        }
    }

    /// a game's settings only go in the file while it has some of its own, and fit a short screen like the general ones do
    #[test]
    fn a_games_settings_fit_a_short_screen() {
        let ctx = egui::Context::default();
        let mut menus = Menus { game_settings: Some((0x0004_0000_0012_3400, "A game".to_owned())), ..Menus::default() };
        let mut settings = Settings::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 360.0));
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| {
                menus.game_settings(ui.ctx(), &mut settings);
            })
            .drop_without_applying_deltas();
        }
        let window = ctx.memory(|memory| memory.area_rect(egui::Id::new("game settings"))).unwrap();
        assert!(screen.contains_rect(window), "{window:?} in {screen:?}");
        assert!(settings.per_game.is_empty(), "opening the window gives the game nothing");
    }

    /// however long a message gets, its OK stays on the screen
    #[test]
    fn a_long_message_can_still_be_closed() {
        let ctx = egui::Context::default();
        let mut menus = Menus { message: Some("Recompiling a game failed, it did.\n\n".repeat(200)), ..Menus::default() };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 480.0));
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| menus.message(ui.ctx())).drop_without_applying_deltas();
        }
        let window = ctx.memory(|memory| memory.area_rect(egui::Id::new("message"))).unwrap();
        assert!(screen.contains_rect(window), "{window:?} in {screen:?}");
    }

    /// a game in line, or having its turn, doesn't get offered again
    #[test]
    fn games_already_in_line_are_left_out() {
        let wanted = |program_id, path: &str| Wanted { program_id, path: path.into() };
        let games = || [wanted(1, "a"), wanted(2, "b"), wanted(3, "c")].into_iter();
        let ids = |games: Vec<Wanted>| games.into_iter().map(|game| game.program_id).collect::<Vec<_>>();
        assert_eq!(ids(idle(games(), &[], &[])), [1, 2, 3]);
        let twice = idle([wanted(1, "a.3ds"), wanted(2, "b"), wanted(1, "a.cci")].into_iter(), &[], &[]);
        assert_eq!(twice, [wanted(1, "a.3ds"), wanted(2, "b")], "the same game twice in the folder");
        assert_eq!(ids(idle(games(), &[], &[wanted(2, "b")])), [1, 3]);
        let job = Job::at_stage(1, Stage::Compiling { done: 1, total: 2 });
        assert_eq!(ids(idle(games(), std::slice::from_ref(&job), &[wanted(2, "b")])), [3]);
        let job = Job::at_stage(1, Stage::Failed("no".to_owned()));
        assert_eq!(ids(idle(games(), std::slice::from_ref(&job), &[])), [1, 2, 3]);
    }

    #[test]
    fn keys_have_short_names() {
        assert_eq!(key_name(KeyCode::KeyX), "X");
        assert_eq!(key_name(KeyCode::ArrowUp), "Up");
        assert_eq!(key_name(KeyCode::Digit1), "1");
        assert_eq!(key_name(KeyCode::Enter), "Enter");
    }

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

        fn frame(&mut self, events: Vec<egui::Event>) -> Vec<Action> {
            let events = std::iter::once(egui::Event::ModifiersChanged(self.modifiers)).chain(events).collect();
            let input = egui::RawInput { screen_rect: Some(self.screen), time: Some(self.time), events, ..Default::default() };
            self.time += 1.0 / 60.0;
            let mut actions = Vec::new();
            let menus = &mut self.menus;
            let layers = self.layers.clone();
            let visibility = self.visibility.clone();
            let canvas = self.canvas;
            let controls = self.controls.clone();
            let mut drawn = NavigationEditorResponse::default();
            self.ctx
                .run_ui(input, |ui| {
                    drawn = menus.layout_editor(ui.ctx(), layers.clone(), visibility.clone(), controls.clone(), [true; 4], 1.0, Some(canvas), true, &mut actions);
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
        use zakuro_core::aim_mouse::{AimMouse, CauldronRole, Screen};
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
        assert_eq!(index, 0);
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
        let layers = vec![layer("layer #0", [10.0, 10.0, 50.0, 20.0])];
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 600.0));
        for _ in 0..2 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| {
                menus.game(ui, "Game", None, None, false, false, &[], 0, None, layers.clone(), vec![true], Vec::new(), [true; 4], 1.0, Some([500.0, 0.0, 400.0, 240.0]), true, true, &mut Settings::default(), false, None);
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

}

/// each layer's name and whether it is drawn, with a Visible checkbox that
/// hides it and keeps it listed for showing again. Ctrl or Shift on a name
/// adds it to the selection or takes it out. On a Scripted Menu, layers can
/// be put in folders: a folder lists its layers under it where its first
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
    screen: Option<usize>,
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
        if let Some(screen) = screen {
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

/// the boxes a drag asks for, by `by` layer units from where each began:
/// moved together, or scaled evenly about the group's top left corner, so
/// each layer keeps its aspect ratio and a group its arrangement.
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

fn dragged(start: &[(usize, [f32; 4])], by: [f32; 2], resizing: bool) -> Vec<(usize, [f32; 4])> {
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
    let (across, down) = ((width + by[0]) / width, (height + by[1]) / height);
    let scale = if (across - 1.0).abs() >= (down - 1.0).abs() { across } else { down };
    // no layer shrinks below one unit on either side
    let least = start.iter().fold(0.0f32, |least, &(_, to)| least.max(1.0 / to[2].max(1.0)).max(1.0 / to[3].max(1.0)));
    let scale = scale.max(least);
    start.iter().map(|&(index, to)| (index, [
        bounds[0] + (to[0] - bounds[0]) * scale,
        bounds[1] + (to[1] - bounds[1]) * scale,
        to[2] * scale,
        to[3] * scale,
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
struct NavigationEditorResponse {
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
