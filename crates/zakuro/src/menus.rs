//! the Setup Screen, the menu over a game and the settings, drawn w/ egui

mod look;
mod move_data;
mod setup;
pub mod guides;
mod layout_editor;
#[cfg(test)]
pub(crate) use layout_editor::anchor_from_guides;
pub use layout_editor::EditorView;
use layout_editor::{DraggedLayer, EditorSeen, EditorSnapshot, PendingPanel};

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
    editor_drag: Vec<DraggedLayer>,
    /// where each layer shows its art, by layer index, usually inside its box; none
    /// or missing: the whole box. Read every frame by the app, as it follows
    /// the game's animations.
    pub editor_art: Vec<Option<[f32; 4]>>,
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
    /// what the editor showed last, so a frame like it is told apart.
    editor_shown: Option<EditorSeen>,
    /// arrow keys pressed in that window, nudging the selection next frame.
    editor_nudge: Option<[f32; 2]>,
    /// the selected layer's boxes at the named widths, for the onion skin.
    pub editor_onion: Vec<(f32, [f32; 4])>,
    /// each Scripted Menu layer's own rule (none: not edited), and the rule
    /// the inspector shows for each, by layer index; set by the app.
    pub editor_rules: Vec<Option<LayerRule>>,
    pub editor_effective: Vec<Option<LayerRule>>,
    pub editor_text_sources: Vec<Option<[f32; 2]>>,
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
        editor_view: &EditorView,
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
        self.layout_editor(&ctx, editor_view, canvas, editor_open, &mut actions);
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
        use crate::preferences::{Aim, GyroMode, Movement};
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
                ui.add(egui::Slider::new(&mut aim.air_mouse_sensitivity, Aim::MOUSE_SENSITIVITY.0..=Aim::MOUSE_SENSITIVITY.1).text("Air Battle mouse sensitivity"));
                ui.add(egui::Slider::new(&mut aim.land_mouse_sensitivity, Aim::MOUSE_SENSITIVITY.0..=Aim::MOUSE_SENSITIVITY.1).text("Land Battle mouse sensitivity"));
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
                ui.add(egui::Slider::new(&mut aim.air_stick_sensitivity, Aim::STICK_SENSITIVITY.0..=Aim::STICK_SENSITIVITY.1).text("Air Battle stick sensitivity"));
                ui.add(egui::Slider::new(&mut aim.land_stick_sensitivity, Aim::STICK_SENSITIVITY.0..=Aim::STICK_SENSITIVITY.1).text("Land Battle stick sensitivity"));
                ui.add(egui::Slider::new(&mut aim.dead_zone, Aim::DEAD_ZONE.0..=Aim::DEAD_ZONE.1).text("Stick dead zone"));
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
                ui.add_enabled(aim.gyro != GyroMode::Off, egui::Slider::new(&mut aim.gyro_sensitivity, Aim::GYRO_SENSITIVITY.0..=Aim::GYRO_SENSITIVITY.1).text("Gyro sensitivity"));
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

}
