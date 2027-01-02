//! Zakuro's frontend, a window showing the Setup Screen or the game w/ a menu over it,
//! plus the loop that drives the emulated console one frame at a time

mod app_dir;
pub mod archive;
pub mod audio;
pub mod bindings;
mod camera;
mod cli;
pub mod gamepad;
mod editor_window;
mod gui;
pub mod gyro;
pub mod input;
mod layout_file;
mod layout_storage;
mod library;
mod menu_pad;
mod menus;
pub mod mod_import;
mod move_data;
mod native_preview;
mod mouse_speed;
use mouse_speed::MouseSpeed;
pub mod preferences;
mod microphone;
mod pacing;
mod present;
mod recompile;
mod report;
pub mod save_transfer;
mod row_settings;
mod settings_registry;
mod setup_flow;
pub mod settings;
mod soft_raster;
pub mod voice_pack;
pub mod language_pack;
pub mod graphics_pack;
mod compiler;
#[cfg(any(windows, test))]
mod unzip;
#[cfg(windows)]
mod winhttp;
pub mod updater;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use zakuro_common::{slow_frames, Screen};
use zakuro_core::aim_mouse::{CauldronRules, DialogRules, LayerRule, LoadingRules, NavigationLink, PauseRules};
use zakuro_core::{loader, Config, FrameOutcome, System};
use zakuro_gpu::{layout, GpuScreen, Overlay, PresentError, RendererKind, ScreenImage, ScreenLayout, TopSize};

use gui::Gui;
use input::Keyboard;
use library::Library;
use menus::{Action, Menus};
use pacing::Pacing;
use present::Backend;
use recompile::{Job, Stage, Toolchain, Wanted};
use settings::{CameraSource, MicrophoneSource, Renderer, Screens, Settings};

pub use zakuro_core::memory::Memory;
pub use zakuro_core::recompiled::Linked;

use layout_storage::{
    default_layout, editor_layout, layout_path, save_layout, SavedLayout, StartLayout,
};
#[cfg(test)]
use zakuro_core::aim_mouse::{LegacyCauldronRules, LegacyDialogRules, LegacyLoadingRules};
#[cfg(test)]
use layout_storage::{
    full_layout_path, layout_sections, load_layout, over_defaults, section_hash, SavedLayer,
};

use crate::settings::Orientation;

/// what a program built on Zakuro shows over its game, worked out from the game's memory,
/// a line kept in a corner and a notice shown for a moment
/// a recompiled game can show what the game keeps hidden this way (its alignment, a timer) w/o drawing into the game's own screens
pub trait GameOverlay {
    /// called after each frame the game runs, w/ its memory
    fn frame(&mut self, memory: &mut Memory) -> OverlayText;
}

/// what a GameOverlay shows after a frame
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct OverlayText {
    /// a line in the bottom right corner while it's some
    pub corner: Option<String>,
    /// a notice at the top for a moment, like a save state's
    pub notice: Option<String>,
}

/// runs the emulator like the command line says, on recompiled code linked into the program when there's some
pub fn run(linked: Option<Linked>) {
    run_with(linked, None)
}

/// gives the settings the console's own number when they have none yet, true when it's new. made the first time and kept,
/// it tells this one apart from others over local wireless
fn give_console_id(settings: &mut Settings) -> bool {
    if settings.console_id != 0 {
        return false;
    }
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos()));
    settings.console_id = hasher.finish() | 1;
    true
}

/// shows or hides the console window the log scrolls in; only Windows has one.
/// Windows Terminal hosts it in a tab behind a pseudo window that ShowWindow can't hide, so hiding lets the console go
/// (its window closes once no program is left on it) and showing makes a new one
fn show_log_window(show: bool) {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetConsoleWindow() -> *mut std::ffi::c_void;
            fn AllocConsole() -> i32;
            fn FreeConsole() -> i32;
            fn SetStdHandle(which: u32, handle: *mut std::ffi::c_void) -> i32;
        }
        // STD_INPUT_HANDLE, STD_OUTPUT_HANDLE and STD_ERROR_HANDLE
        const STD_HANDLES: [u32; 3] = [-10i32 as u32, -11i32 as u32, -12i32 as u32];
        // SAFETY: none take pointers; the log writes to stderr by its handle each time, a gone console only loses lines
        unsafe {
            let attached = !GetConsoleWindow().is_null();
            if show && !attached {
                AllocConsole();
            } else if !show && attached && FreeConsole() != 0 {
                // FreeConsole leaves the standard handles pointing at the console it closed, and every program started
                // after inherits them, which fails to start w/ "the handle is invalid" (the compilers, curl, tar),
                // so they go to none instead; AllocConsole sets them again
                for which in STD_HANDLES {
                    SetStdHandle(which, std::ptr::null_mut());
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = show;
}

/// runs the emulator like run does, w/ an overlay over the game
pub fn run_with(linked: Option<Linked>, overlay: Option<Box<dyn GameOverlay>>) {
    report::init();

    let mut options = match cli::parse() {
        Ok(options) => options,
        Err(message) => {
            eprintln!("zakuro: {message}");
            std::process::exit(2);
        }
    };
    if options.rom.is_none() {
        if let (Some(code), Some(dir)) = (
            &linked,
            std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)),
        ) {
            options.rom = library::find_game_in(&dir, code.program_id());
        }
    }
    // a portable copy's first start, w/ the player's data still in the system's folders: the Move Data Window asks first.
    // runs that don't open the Setup Screen never ask, and leave UserData w/o settings.toml so the window still comes
    app_dir::keep_code_and_caches_here();
    let fresh = move_data::fresh_portable();
    let quiet = options.headless.is_some() || options.test_pattern || options.rom.is_some() || options.recompile || options.export_android;
    let offer = fresh
        .filter(|_| !quiet)
        .and_then(|root| Some(menus::MoveData::new(move_data::Plan::find(&move_data::Places::of_system())?, root.to_path_buf())));
    let mut settings = Settings::load();
    if give_console_id(&mut settings) && (fresh.is_none() || (offer.is_none() && !quiet)) {
        let _ = settings.save();
    }
    show_log_window(settings.show_log);

    let data_dir = options.data.clone().map(PathBuf::from).or_else(default_data_dir);
    // the editor works on the data folder's layout; a normal launch, the port's
    let (start_layout, layout_error) = match if options.menu_editor { editor_layout(&data_dir) } else { Ok(default_layout()) } {
        Ok(saved) => (StartLayout::of(saved), None),
        Err(error) => {
            log::warn!("{error}");
            (StartLayout::of(SavedLayout::default()), Some(error))
        }
    };
    let StartLayout { pause: pause_rules, dialog: dialog_rules, cauldron: cauldron_rules, loading: loading_rules, scripted, missing: layout_missing } = start_layout;
    let layout_file::Scripted { overrides: layout_overrides, hidden, orders, navigation, folders, names, margins, parents } = scripted;
    if let Some(dir) = &data_dir {
        report::to_file(dir);
        bring_saves(dir);
    }
    // RecompLauncher's setup step: the game gets recompiled, no window opens
    if let (true, Some(rom)) = (options.recompile, &options.rom) {
        match recompile::prepare(Path::new(rom), data_dir.as_deref()) {
            Ok(()) => std::process::exit(0),
            Err(error) => {
                eprintln!("UprisingHack could not recompile {}: {error}", rom.display());
                std::process::exit(1);
            }
        }
    }
    // Cross-compile an Android ARM64 .so for import into the Android app
    if let (true, Some(rom)) = (options.export_android, &options.rom) {
        let output = options.output.as_deref().map(Path::new);
        match recompile::export_android(Path::new(rom), output, data_dir.as_deref()) {
            Ok(path) => {
                println!("Exported Android ARM64 library: {}", path.display());
                std::process::exit(0);
            }
            Err(error) => {
                eprintln!("UprisingHack could not export Android library for {}: {error}", rom.display());
                std::process::exit(1);
            }
        }
    }

    let menu_editor = options.menu_editor;
    let mut app = App {
        keyboard: Keyboard::new(settings.keys.clone()),
        gamepads: gamepad::Gamepads::new(settings.pad.clone()),
        menu_pad: menu_pad::MenuPad::default(),
        gyro: gyro::Gyro::new(),
        prompt_faces: None,
        row_waiting: None,
        row_refused: None,
        prompts_shown: None,
        scale: options.scale.unwrap_or(settings.scale).max(1),
        layout: settings.layout,
        scripted_layout_fallback: false,
        orientation: settings.orientation,
        top_shape: settings.top_shape,
        options,
        active: settings.clone(),
        settings,
        linked,
        overlay,
        overlay_corner: None,
        library: Library::new(data_dir.clone()),
        data_dir,
        layout_overrides,
        layout_parents: parents,
        layout_missing,
        shown_top_size: TopSize::NATIVE,
        pause_rules,
        dialog_rules,
        cauldron_rules,
        loading_rules,
        navigation,
        hidden,
        orders,
        game: None,
        menus: {
            let mut menus = Menus::default();
            menus.slot = 1;
            menus.editor_open = menu_editor;
            menus.editor_folders = folders;
            menus.editor_names = names;
            menus.editor_margins = margins;
            menus
        },
        jobs: Vec::new(),
        android_export: None,
        waiting: Vec::new(),
        compiler_check: None,
        update_check: None,
        importing_languages: None,
        started_languages: Default::default(),
        setup_flow: setup_flow::SetupFlow::new(),
        compiler_choice: CompilerChoice::Ask,
        boot_when_built: false,
        adopting_dump: false,
        moving: None,
        gui: None,
        editor_window: None,
        editor_place: editor_window::EditorPlace::default(),
        backend: None,
        window: None,
        audio: None,
        mouse_down: false,
        wheel_rest: 0.0,
        modifiers: winit::keyboard::ModifiersState::empty(),
        tilting_from: None,
        idol_panning: false,
        idol_orbit_from: None,
        aim_captured: false,
        mouse_speed: MouseSpeed::default(),
        menu_chord: false,
        released_for_pause: false,
        battle_seen: false,
        focused: true,
        cursor: (0.0, 0.0),
        last_title_update: Instant::now(),
        next_frame: Instant::now(),
        pacing: Pacing::new(Instant::now()),
        shown: FrameRate::new(),
        spent: Spent::default(),
        paused: false,
        frame_steps: 0,
        fast_forward_key: false,
        texture_watch: TextureWatch::default(),
        fast_forwarding: false,
        display_step: Duration::from_nanos(1_000_000_000_000 / 60_000),
        display_checked: Instant::now(),
        host_step: Duration::from_nanos(1_000_000_000_000 / 60_000),
        next_host: Instant::now(),
        last_vblank: Instant::now(),
        variable_carry: 0.0,
        repeats_left: 0,
        slow_frame: 0,
        host_epoch: Instant::now(),
        frame_host: Duration::ZERO,
        older_frame_host: Duration::ZERO,
        shown_host: Duration::ZERO,
        high_refresh_applied: false,
        stop: false,
        camera: None,
        microphone: None,
        blowing: std::sync::Arc::default(),
        room_server: None,
        room: None,
        dlp_guest: None,
        dlp_own: None,
        wireless_reboot: None,
        maximized_before_full_screen: false,
        native: None,
        native_failure: None,
        resize_after_full_screen: false,
    };

    if let Some(error) = layout_error {
        app.menus.message = Some(error);
    }
    if let Some(offer) = offer {
        log::info!("{} of data in the system's folders, offering to move it into {}", move_data::size_text(offer.plan.bytes), offer.root.display());
        app.menus.move_data = Some(offer);
    }

    if let Some(frames) = app.options.headless {
        app.start();
        let top_size = app.top_size();
        if let Some(game) = &mut app.game {
            if let Some(mouse) = &mut game.system.aim_mouse {
                mouse.set_top_size(top_size);
            }
            run_headless(&mut game.system, frames);
            if let Some(file) = app.options.state_save.clone() {
                // written beside it first, so a state cut short never replaces a whole one
                let partial = PathBuf::from(format!("{file}.new"));
                let saved = game.system.save_state().and_then(|bytes| {
                    std::fs::write(&partial, &bytes).and_then(|()| std::fs::rename(&partial, &file)).map_err(|error| error.to_string())
                });
                match saved {
                    Ok(()) => println!("zakuro: state saved"),
                    Err(error) => {
                        eprintln!("zakuro: state not saved, {error}");
                        std::process::exit(3);
                    }
                }
            }
        }
        return;
    }

    // the library's games folder is only read for the dump in it, when none is remembered yet
    if let (None, Some(folder)) = (&app.settings.dump, app.settings.games.clone()) {
        app.library.scan(&folder);
        app.adopting_dump = true;
    }
    app.audio = if app.options.mute {
        None
    } else {
        audio::Audio::open(zakuro_core::AUDIO_SAMPLE_RATE).inspect_err(|error| log::warn!("no sound, {error}")).ok()
    };
    app.apply_volume();

    // the window's events and the game's frames both run on this thread
    slow_frames::start_from_env();
    let event_loop = EventLoop::new().expect("create an event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    if let Err(error) = event_loop.run_app(&mut app) {
        eprintln!("zakuro: {error}");
    }
}

/// opens a folder in the system's file manager, or a file in the program
/// the system opens its kind with
fn show_folder(path: &Path) {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    match std::process::Command::new(program).arg(path).spawn() {
        // waited for so it leaves nothing behind when it closes (no zombies here)
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(error) => log::warn!("opening {}: {error}", path.display()),
    }
}

/// how long a Solo Pause Row waits for a controller button.
const ROW_WAIT: Duration = Duration::from_secs(5);
/// how long it says that a button was refused.
const ROW_REFUSED: Duration = Duration::from_millis(1500);

/// how many of a layer's textures the menu editor opens one by one; more
/// and it shows their folder instead
const OPENED_TEXTURES: usize = 4;

/// the texture pack's folder the menu editor writes textures into, one
/// folder per model inside it
const EDITED_TEXTURES: &str = "menu-editor";

/// the pictures the menu editor opened from the texture pack, and when each
/// last changed: once they change and then stay put for a check, the pack
/// is read again so the game shows them.
#[derive(Default)]
struct TextureWatch {
    /// the running game's texture pack folder
    pack: PathBuf,
    files: Vec<(PathBuf, Option<std::time::SystemTime>)>,
    checked: Option<Instant>,
    /// a file changed at the last check
    changed: bool,
}

/// a picture named name anywhere in dir, as a texture pack finds them
fn find_named(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut folders = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            folders.push(path);
        } else if path.file_name().is_some_and(|file| file.eq_ignore_ascii_case(name)) {
            return Some(path);
        }
    }
    if depth == 0 { return None; }
    folders.into_iter().find_map(|folder| find_named(&folder, name, depth - 1))
}

/// the program's data folder: beside it when portable, else the system's place
fn default_data_dir() -> Option<PathBuf> {
    if let Some(root) = app_dir::portable() {
        return Some(root.to_path_buf());
    }
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
    };
    dir.map(|dir| app_dir::in_place(&dir))
}

/// how long ago a state was saved, like a person would say it
fn ago(time: std::time::SystemTime) -> String {
    let seconds = time.elapsed().map_or(0, |elapsed| elapsed.as_secs());
    match seconds {
        0..60 => "saved just now".into(),
        60..120 => "saved a minute ago".into(),
        120..3600 => format!("saved {} minutes ago", seconds / 60),
        3600..7200 => "saved an hour ago".into(),
        7200..86400 => format!("saved {} hours ago", seconds / 3600),
        86400..172800 => "saved yesterday".into(),
        _ => format!("saved {} days ago", seconds / 86400),
    }
}

/// saves Zakuro kept in the cwd b4 it had a place for them, copied there the first time, the old ones stay as they were
fn bring_saves(data: &Path) {
    let (old, new) = (Path::new("user"), data.join("user"));
    if new.exists() || !old.is_dir() {
        return;
    }
    // a copy cut short is left under another name, and tried again
    let partial = data.join("user.copying");
    let copied = std::fs::remove_dir_all(&partial)
        .or_else(|error| if error.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(error) })
        .and_then(|()| copy_dir(old, &partial))
        .and_then(|()| std::fs::rename(&partial, &new));
    match copied {
        Ok(()) => log::info!("copied the saves in ./user to {}, the old ones stay as they were", new.display()),
        Err(error) => log::warn!("could not copy the saves in ./user to {}, {error}", new.display()),
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// builds a System w/ no title loaded and both screens filled w/ a solid color,
/// to check the presentation path (framebuffer config => guest memory => window) apart from any title's boot
/// logic, and that the GPU starts, a packed release gets tried w/ it
fn paint_test_pattern(config: Config) -> System {
    use zakuro_core::memory::{MemoryRegion, MemoryState, Permission};

    let mut system = System::new(config);
    if system.config.hardware_renderer {
        match system.gpu.enable_hardware_renderer(system.config.resolution, system.config.device.clone(), None) {
            Ok(name) => log::info!("the 3D draws on {name}"),
            Err(error) => log::warn!("the 3D can't draw on the GPU, {error}"),
        }
    }

    // ABGR in memory for format 0 (Rgba8), red = 00 00 00 FF?
    let paint = |system: &mut System, screen: Screen, rgba: [u8; 4]| {
        let width = screen.width();
        let height = screen.height();
        let stride = height * 4;
        let size = stride * width;

        let block = system
            .memory
            .phys
            .allocate(MemoryRegion::Base, size)
            .expect("allocate test pattern framebuffer");

        let vaddr = zakuro_core::services::gsp::physical_to_virtual(system, block.addr);
        system.memory.map(
            vaddr,
            block.addr,
            size,
            Permission::READ | Permission::WRITE,
            MemoryState::Shared,
        );

        let mut pixel = [0u8; 4];
        pixel[3] = rgba[0]; // r
        pixel[2] = rgba[1]; // g
        pixel[1] = rgba[2]; // b
        pixel[0] = rgba[3]; // a
        let mut data = Vec::with_capacity(size as usize);
        for _ in 0..(size / 4) {
            data.extend_from_slice(&pixel);
        }
        system.memory.write_physical(block.addr, &data);

        let index = match screen {
            Screen::Top => 0,
            Screen::Bottom => 1,
        };
        system.set_framebuffer(index, 0, block.addr, block.addr, stride, 0);
    };

    paint(&mut system, Screen::Top, [220, 40, 40, 255]); // red
    paint(&mut system, Screen::Bottom, [40, 90, 220, 255]); // blue
    system
}

fn run_headless(system: &mut System, frames: u64) {
    let start = Instant::now();
    let mut outcome = FrameOutcome::Completed;
    let mut ran = 0;
    for _ in 0..frames {
        outcome = system.run_frame();
        ran += 1;
        if outcome != FrameOutcome::Completed {
            break;
        }
    }
    let elapsed = start.elapsed();
    println!("{outcome:?} after {ran} frames in {elapsed:.2?}");
    println!(
        "{:.1} MIPS, {}",
        system.cpu.cycles as f64 / elapsed.as_secs_f64() / 1e6,
        system.status_line()
    );
    if !system.fatal_errors.is_empty() {
        println!("fatal errors: {}", system.fatal_errors.join("; "));
    }
    for (thread, pc, hits) in system.hot_spots(10) {
        println!("  hot {thread:<8} 0x{pc:08X} {hits}");
    }
}

/// a game being played
struct Running {
    system: System,
    path: PathBuf,
    name: String,
    /// the inputs written down, ZAKURO_RECORD=file, for playing the run back
    recorder: Option<zakuro_core::replay::Recorder>,
    /// the inputs a recording wrote down, ZAKURO_REPLAY=file,
    /// played back in place of the keyboard's and the controllers', and the frames run
    replay: Option<zakuro_core::replay::Replay>,
    frame: u64,
    /// the game's own frames a second, counted as they run.
    rate: FrameRate,
    /// the last rate the game's count read, kept for the menu.
    fps: f32,
}

impl Running {
    fn new(mut system: System, path: PathBuf, name: String) -> Running {
        if std::env::var("KIU_HOST_TIMING").as_deref() == Ok("1") {
            system.host_timings = Some(Default::default());
        }
        Running {
            system,
            path,
            name,
            recorder: None,
            replay: None,
            frame: 0,
            rate: FrameRate::new(),
            fps: 0.0,
        }
    }

    fn count_frame(&mut self) {
        self.rate.count();
    }
}

struct App {
    options: cli::Options,
    /// the settings as the user left them, those get saved
    settings: Settings,
    /// the settings in force, what the running game has of its own over the general ones, which is all there is w/o a game
    active: Settings,
    linked: Option<Linked>,
    /// what the program built on Zakuro shows over the game, and the line it keeps in the corner now
    overlay: Option<Box<dyn GameOverlay>>,
    overlay_corner: Option<String>,
    data_dir: Option<PathBuf>,
    layout_overrides: Vec<(usize, usize, LayerRule)>,
    /// each Control's Board, by Screen and part index (ADR 0019).
    layout_parents: Vec<(usize, usize, usize)>,
    /// what the saved layout names that the port no longer has, kept to be
    /// written again (ADR 0019).
    layout_missing: Vec<layout_file::SavedScreen>,
    /// the top width the backend was last given, so a Preview Width or its
    /// end reaches it.
    shown_top_size: TopSize,
    /// the editor's Pause rules, kept across a game restart.
    pause_rules: PauseRules,
    /// the editor's Retreat Dialog rules, kept across a game restart.
    dialog_rules: DialogRules,
    /// the editor's Fiend's Cauldron rules, kept across a game restart.
    cauldron_rules: CauldronRules,
    /// the editor's Midstage Loading rules, kept across a game restart.
    loading_rules: LoadingRules,
    /// the editor's explicit navigation links, kept across a restart and a
    /// console state load.
    navigation: Vec<NavigationLink>,
    /// the editor's hidden Scripted Menu parts, by screen and part, kept
    /// across a restart and a console state load.
    hidden: Vec<(usize, usize)>,
    /// the editor's Scripted Menu layer orders, by screen, kept like the
    /// hidden parts.
    orders: Vec<(usize, Vec<usize>)>,
    /// textures the menu editor opened, reloaded into the game as they change.
    texture_watch: TextureWatch,
    game: Option<Running>,
    library: Library,
    menus: Menus,
    jobs: Vec<Job>,
    /// active or recently finished Android ARM64 `.so` export
    android_export: Option<recompile::AndroidExportJob>,
    /// the games waiting for their turn to recompile, the next one first
    waiting: Vec<Wanted>,
    compiler_check: Option<std::thread::JoinHandle<Result<compiler::Found, String>>>,
    /// the languages of the text and voices the running game was started with, which it keeps
    started_languages: (settings::Language, voice_pack::VoiceSelection),
    setup_flow: setup_flow::SetupFlow,
    /// another dump's languages being copied, `language_pack::import`
    importing_languages: Option<std::thread::JoinHandle<Result<Vec<settings::Language>, String>>>,
    update_check: Option<std::sync::mpsc::Receiver<Result<updater::UpdateCheck, updater::UpdaterError>>>,
    /// what the player answered the compiler download offer w/, for the next recompile
    compiler_choice: CompilerChoice,
    /// the remembered dump boots once its recompile is done
    boot_when_built: bool,
    /// the library is scanning the games folder for a dump to remember, for a player from b4 UprisingHack remembered one
    adopting_dump: bool,
    /// the Move Data Window's copy, on a thread of its own
    moving: Option<std::thread::JoinHandle<Result<(), move_data::Failure>>>,
    gui: Option<Gui>,
    /// the layout editor's panel popped out into a window of its own, and
    /// where it was last this run.
    editor_window: Option<editor_window::EditorWindow>,
    editor_place: editor_window::EditorPlace,
    // backend must be declared (and so dropped) b4 window, Rust drops struct fields in declaration order,
    // and the GL surface's Drop calls eglDestroySurface,
    // which on Wayland does a protocol round trip against the window's wl_surface
    backend: Option<Backend>,
    window: Option<Window>,
    keyboard: Keyboard,
    gamepads: gamepad::Gamepads,
    /// a controller moving around the Frontend Menu and its windows.
    menu_pad: menu_pad::MenuPad,
    /// a controller's gyroscope, for aiming with it.
    gyro: gyro::Gyro,
    /// the controller whose buttons the game's prompts show, none for the
    /// keyboard and mouse: whichever the player used last.
    prompt_faces: Option<gamepad::Faces>,
    /// the Solo Pause Row waiting for a controller button, and since when.
    row_waiting: Option<(&'static str, Instant)>,
    /// the Row whose button was refused, and when: it says so for a moment.
    row_refused: Option<(&'static str, Instant)>,
    /// what the running game's prompts were last made for, none when they
    /// are due again: a new game, or bindings changed.
    prompts_shown: Option<Option<gamepad::Faces>>,
    audio: Option<audio::Audio>,
    /// the window's size, times the console's
    scale: u32,
    /// how the screens are arranged
    layout: Screens,
    /// the current Scripted Menu temporarily needs the native screens
    scripted_layout_fallback: bool,
    orientation: Orientation,
    /// how wide the top screen shows
    top_shape: settings::TopShape,
    /// the left button is down, and where the pointer is, in window pixels
    mouse_down: bool,
    /// the part of a Wheel Notch the wheel has turned in a battle, toward
    /// the next one.
    wheel_rest: f32,
    modifiers: winit::keyboard::ModifiersState,
    /// where the pointer was when the right button went down, which tilts
    /// the console while held.
    tilting_from: Option<(f32, f32)>,
    /// a right-drag Panning the Idol View on Idols, in place of the tilt.
    idol_panning: bool,
    /// while an Orbit holds the pointer: where it was pressed, in window
    /// pixels. The pointer is hidden and held there; raw motion moves a
    /// stand-in cursor that drives the drag, and the pointer comes back
    /// where it was pressed.
    idol_orbit_from: Option<(f32, f32)>,
    /// the mouse aims in Kid Icarus: Uprising, F6 turns it on and off: the
    /// pointer is held in the window, its movement moves the reticle, the
    /// bottom screen is held touched in its middle and the left button
    /// fires.
    aim_captured: bool,
    mouse_speed: MouseSpeed,
    /// whether a controller held Select and Start together at the last poll,
    /// with no button of the player's own for the Frontend Menu.
    menu_chord: bool,
    /// the mouse was let go for the pause menu on the top screen, and is
    /// held again once it is gone.
    released_for_pause: bool,
    /// whether a battle was being played when last looked: mouse aiming is
    /// taken up as one starts and let go as it ends. F6 still turns it off
    /// and on in between; leaving the window or opening a menu forgets it,
    /// so coming back to the battle takes the mouse again.
    battle_seen: bool,
    /// the window has the keyboard and pointer, and with --focus-pad the controllers too.
    focused: bool,
    cursor: (f32, f32),
    last_title_update: Instant,
    /// when the next frame is due
    /// frames run to a schedule instead of one after another,
    /// so a slow one gets made up by the ones after it and the sound (made as the console runs) keeps up
    next_frame: Instant,
    /// which frames get shown
    pacing: Pacing,
    /// the pictures shown a second, the host's in High Refresh Mode.
    shown: FrameRate,
    /// how long emulating and showing frames took since the title was last
    /// updated, for the frame rate's log.
    spent: Spent,
    /// stopped w/ F1, w/o the menu
    paused: bool,
    frame_steps: u32,
    /// Tab is held down, for fast forward
    fast_forward_key: bool,
    /// the game runs as fast as it can, its sound left out
    fast_forwarding: bool,
    /// the display's own refresh interval, before the High Refresh Mode cap.
    display_step: Duration,
    /// when the variable step last read the display's refresh rate again: it changes without a window event when the
    /// player sets the monitor to another rate
    display_checked: Instant,
    /// the refresh interval High Refresh Mode shows a picture at, the
    /// display's own or the cap's, whichever is slower.
    host_step: Duration,
    /// when High Refresh Mode shows its next picture.
    next_host: Instant,
    /// High Refresh Mode by a variable step: when the last guest frame ended, the next one lasts until the coming refresh
    last_vblank: Instant,
    /// a refresh lock's real time not yet given to the game, in seconds: frames are whole refreshes long
    variable_carry: f64,
    /// a refresh lock's refreshes the last game frame is still shown for
    repeats_left: u32,
    /// the game's frame the slow frame recorder saw last
    slow_frame: u64,
    /// the host time the picture clock counts from, so a picture in
    /// between can be drawn at the fraction of the way it belongs at.
    host_epoch: Instant,
    /// the host time the last console frame started at, and the one before
    /// it: the two a picture in between is drawn between.
    frame_host: Duration,
    older_frame_host: Duration,
    /// the host time the next picture is drawn at, a console frame behind
    /// the frames' own so both of the last two are there to draw between.
    shown_host: Duration,
    /// the High Refresh Mode setting last put to the running game.
    high_refresh_applied: bool,
    stop: bool,
    /// what the running game's cameras were given to see, to give them another only when the settings change it
    camera: Option<(CameraSource, Option<PathBuf>)>,
    /// what the running game's mic was given to hear, same way
    microphone: Option<MicrophoneSource>,
    /// set while the blowing key is held, the mic hears it
    blowing: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// the room this program holds open, and the one it's in
    room_server: Option<zakuro_core::room::Server>,
    room: Option<zakuro_core::room::Connection>,
    /// Download Play as a guest, while in a room w/ no game running
    dlp_guest: Option<zakuro_core::download_play::Guest>,
    /// the player's own copy of the child joined for, played instead of one sent
    dlp_own: Option<PathBuf>,
    /// the network the next game joins as it starts, the host's of a Download Play child
    wireless_reboot: Option<[u8; 16]>,
    /// the window was maximized when it went full screen, leaving full screen brings that back
    maximized_before_full_screen: bool,
    /// the layout or the scale changed while the window was full screen, which kept its size,
    /// so leaving full screen fits the window to them
    resize_after_full_screen: bool,
    /// the native renderer's preview while it runs, and why it stopped until
    /// it is turned on again (ADR 0023)
    native: Option<native_preview::NativePreview>,
    native_failure: Option<String>,
}

/// a screen's pixels, or where they are on the GPU
type Picture = (zakuro_core::Screen, Option<GpuScreen>);

/// how long each step of the loop took, its mean and its longest
#[derive(Default)]
struct Spent {
    emulating: Times,
    showing: Times,
    /// the part of showing them that was the display or the driver holding them back
    held: Times,
}

#[derive(Default)]
struct Times {
    total: Duration,
    longest: Duration,
    count: u32,
}

impl Times {
    fn add(&mut self, time: Duration) {
        self.total += time;
        self.longest = self.longest.max(time);
        self.count += 1;
    }
}

impl std::fmt::Display for Times {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mean = self.total.as_secs_f64() * 1e3 / self.count.max(1) as f64;
        write!(f, "{mean:.1} ms, at most {:.1}", self.longest.as_secs_f64() * 1e3)
    }
}

/// how many of something go by a second, counted between reads, the game's
/// own frames and the host's pictures kept apart.
struct FrameRate {
    /// counted since the last read.
    counted: u32,
    /// when the count started.
    since: Instant,
    /// what the last read gave a second.
    rate: f32,
}

impl FrameRate {
    fn new() -> FrameRate {
        FrameRate { counted: 0, since: Instant::now(), rate: 0.0 }
    }

    /// one more went by.
    fn count(&mut self) {
        self.counted += 1;
    }

    /// what went by a second since the last read, once half a second has
    /// gone by, and the last rate before that.
    fn read(&mut self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.since);
        if elapsed < Duration::from_millis(500) {
            return self.rate;
        }
        self.rate = self.counted as f32 / elapsed.as_secs_f32();
        self.counted = 0;
        self.since = now;
        self.rate
    }

    /// the rate the last read gave.
    fn rate(&self) -> f32 {
        self.rate
    }
}

/// one 3DS frame, about 16.71 ms.
const FRAME_TIME: Duration =
    Duration::from_nanos(zakuro_core::CYCLES_PER_FRAME * 1_000_000_000 / zakuro_core::kernel::thread::CPU_CLOCK_HZ);

/// one guest frame at the running game's refresh rate, FRAME_TIME unless ZAKURO_REFRESH_HZ changed it
fn frame_time(game: Option<&Running>) -> Duration {
    game.map_or(FRAME_TIME, |game| {
        Duration::from_nanos(game.system.cycles_per_frame() * 1_000_000_000 / zakuro_core::kernel::thread::CPU_CLOCK_HZ)
    })
}
/// how often the variable step reads the display's refresh rate again
const DISPLAY_CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// a refresh lock's game frame: the time owed in whole refreshes, the rest carried to the next frame. Under half a
/// refresh owed, the display refreshes faster than it was read as (set to 144 Hz from 60, say): the frame is the time
/// itself, never a refresh the display didn't take, which ran the game 2.4 times fast
fn lock_length(owed: f64, refresh: f64, carry: &mut f64) -> f64 {
    let refreshes = (owed / refresh).round();
    if refreshes < 1.0 {
        *carry = 0.0;
        return owed.max(0.0);
    }
    let length = refreshes * refresh;
    *carry = (owed - length).clamp(-refresh, refresh);
    length
}

/// the display's refresh rate from the length of its refresh
fn display_hz(step: Duration) -> f64 {
    1.0 / step.as_secs_f64().max(1e-4)
}

/// the shortest guest frame the variable step runs, 1/480 s: a refresh can't be shorter than the guest needs to present
/// only a frame that started early comes near it, next_start keeps them a 240th apart
const VARIABLE_SHORTEST_CYCLES: u64 = zakuro_core::kernel::thread::CPU_CLOCK_HZ / 480;

/// when the variable step's next frame may start: at `due`, but never sooner than the shortest update after the last
/// one began, or a display that takes every picture ran the game fast in scenes the machine draws quicker than that
fn next_start(due: Instant, began: Instant, now: Instant) -> Instant {
    due.max(now).max(began + Duration::from_secs_f64(1.0 / settings::FASTEST_FPS))
}

/// how far behind the schedule may fall b4 it starts over instead of running fast to catch up, after a pause say
const CATCH_UP_LIMIT: Duration = Duration::from_millis(200);

/// does what the actions a press started do outside the console's buttons:
/// a power, or a vehicle's ability or exit.
pub fn do_actions(mouse: &mut zakuro_core::aim_mouse::AimMouse, frame: u64, started: Vec<bindings::Action>) {
    for action in started {
        match action {
            bindings::Action::Dodge => mouse.dodge(frame),
            bindings::Action::UsePower => mouse.use_power(frame),
            bindings::Action::VehicleAbility => _ = mouse.use_vehicle(frame, false),
            bindings::Action::ExitVehicle => _ = mouse.use_vehicle(frame, true),
            _ => {}
        }
    }
}

/// takes the aiming stick out of a battle's input, and gives what it and
/// the gyroscope's turning aim by.
pub fn take_analog_aim(aim: &preferences::Aim, input: &mut zakuro_core::services::hid::InputState, turning: [f32; 3]) -> zakuro_core::aim_mouse::AnalogAim {
    let lean = gamepad::stick_response([input.c_stick_x, input.c_stick_y]);
    (input.c_stick_x, input.c_stick_y) = (0.0, 0.0);
    // the console's y is up and its gyro turns left and
    // up positive; the reticle's go right and down
    let [pitch, yaw, _] = turning;
    zakuro_core::aim_mouse::AnalogAim {
        stick: [lean[0], -lean[1]],
        stick_sensitivity: [aim.air_stick_sensitivity, aim.land_stick_sensitivity],
        gyro: [-yaw, -pitch],
    }
}

/// Winit reports content motion; menus take viewport motion, down/right positive.
fn menu_wheel_delta(delta: MouseScrollDelta, shift: bool) -> [f32; 2] {
    let (x, y) = match delta {
        MouseScrollDelta::LineDelta(x, y) => (x, y),
        MouseScrollDelta::PixelDelta(position) => (position.x as f32 / 40.0, position.y as f32 / 40.0),
    };
    if shift { [-x - y, 0.0] } else { [-x, -y] }
}

/// the way the wheel turns, up being away from the player, and how far,
/// in notches.
pub fn wheel_turn(delta: MouseScrollDelta) -> f32 {
    match delta {
        MouseScrollDelta::LineDelta(_, y) => y,
        MouseScrollDelta::PixelDelta(position) => position.y as f32 / 40.0,
    }
}

/// the whole Wheel Notches a turn completes, with rest the part of one
/// turned before it; a turn the other way starts over.
fn wheel_notches(rest: &mut f32, delta: MouseScrollDelta) -> (bindings::Wheel, u32) {
    let turn = wheel_turn(delta);
    if *rest * turn < 0.0 {
        *rest = 0.0;
    }
    *rest += turn;
    let whole = rest.trunc();
    *rest -= whole;
    let way = if whole > 0.0 || (whole == 0.0 && turn > 0.0) { bindings::Wheel::Up } else { bindings::Wheel::Down };
    (way, whole.abs() as u32)
}

/// whether a picture goes in between the title's own, one on every refresh
/// of the display, rather than the title's own at the console's rate. fast
/// forward shows real frames only, so no GPU time goes on pictures nobody
/// needs.
fn draws_in_between(high_refresh: bool, fast_forwarding: bool) -> bool {
    high_refresh && !fast_forwarding
}

/// when the next picture is due, a display refresh after the one scheduled,
/// or a refresh on from now when that has already passed: the refreshes a
/// slow picture missed go unshown rather than pile up.
fn next_host_time(scheduled: Instant, step: Duration, now: Instant) -> Instant {
    let next = scheduled + step;
    if next <= now { now + step } else { next }
}

/// the display's refresh interval, one picture a refresh in High Refresh
/// Mode, 60 a second when it can't be read.
fn monitor_step(window: &Window) -> Duration {
    let millihertz = window
        .current_monitor()
        .and_then(|monitor| monitor.refresh_rate_millihertz())
        .filter(|&millihertz| millihertz > 0)
        .unwrap_or(60_000);
    Duration::from_nanos((1_000_000_000_000 / u64::from(millihertz)).max(1))
}

/// what the player is told when the 3D can't be drawn on the GPU.
const GPU_FALLBACK: &str = "The 3D can't be drawn on the GPU, as Vulkan isn't working on this computer, so it's drawn in software. \
Games run much slower that way, and texture packs are left out. Updating the graphics driver usually fixes it; the log says \
what went wrong. To draw in software without this message, turn off \"Draw the 3D on the GPU\" in Settings, Graphics.";

/// the title bar and taskbar icon; the exe's own icon (build.rs) only shows in Explorer
fn window_icon() -> Option<winit::window::Icon> {
    let png = include_bytes!("../../../kiu/branding/icon.png");
    let image = image::load_from_memory(png).ok()?.into_rgba8();
    let (width, height) = image.dimensions();
    winit::window::Icon::from_rgba(image.into_raw(), width, height).ok()
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let size = self.window_size();
        let mut attributes = Window::default_attributes()
            .with_title("UprisingHack")
            .with_inner_size(size)
            .with_window_icon(window_icon());
        if let Some((x, y)) = self.options.at {
            attributes = attributes.with_position(winit::dpi::PhysicalPosition::new(x, y));
        }
        let renderer = self.options.renderer.unwrap_or(match self.settings.renderer {
            Renderer::Vulkan => RendererKind::Vulkan,
            Renderer::OpenGl => RendererKind::OpenGl,
        });

        let backend = Backend::create(event_loop, attributes.clone(), renderer).or_else(|error| {
            if renderer != RendererKind::Vulkan {
                return Err(error);
            }
            // a machine w/o a working Vulkan driver still gets a window
            log::warn!("could not start the Vulkan backend, {error}, presenting with OpenGL instead");
            Backend::create(event_loop, attributes, RendererKind::OpenGl)
        });
        match backend {
            Ok((window, mut backend)) => {
                log::info!("presenting with the {} backend", backend.name());
                backend.set_present_mode(self.present_mode());
                backend.set_layout(self.layout.screens());
                backend.set_second_display(self.layout.second_display());
                backend.set_orientation(self.orientation.screen_orientation());
                backend.set_top_size(self.top_size());
                backend.set_scaling(self.active.filter.screens(), self.active.integer_scale);
                backend.set_stereo(self.active.stereo());
                self.gui = Some(Gui::new(&window));
                self.display_step = monitor_step(&window);
                self.host_step = self.settings.high_refresh_cap.step(self.display_step);
                self.next_host = Instant::now();
                self.window = Some(window);
                self.backend = Some(backend);
                if self.options.fullscreen {
                    self.toggle_fullscreen();
                }
                // the game the command line names starts on the device the presenter may lend the renderer, once there's one
                self.start();
            }
            Err(error) => {
                eprintln!("zakuro: could not start the {renderer:?} backend: {error}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // A window gaining focus while F2 is held can replay the press that moved focus.
        if self.options.menu_editor && matches!(
            &event,
            WindowEvent::KeyboardInput { event: key, is_synthetic: true, .. }
                if key.state == ElementState::Pressed && key.physical_key == PhysicalKey::Code(KeyCode::F2)
        ) {
            return;
        }
        // the popped-out layout editor's own window: its events are its panel's, and F2 closes the editor from it too
        if let Some(editor) = self.editor_window.as_mut().filter(|editor| editor.id() == id) {
            if let WindowEvent::KeyboardInput { event: key, .. } = &event {
                if key.state == ElementState::Pressed && !key.repeat && key.physical_key == PhysicalKey::Code(KeyCode::F2) {
                    self.menus.editor_open = false;
                    return;
                }
            }
            editor.event(&event);
            return;
        }
        // Tab is fast forward while a game runs, not a key for moving the UI's focus around
        let (tab, repeat) = match &event {
            WindowEvent::KeyboardInput { event, .. } => (event.physical_key == PhysicalKey::Code(KeyCode::Tab), event.repeat),
            _ => (false, false),
        };
        let in_game = self.game.as_ref().is_some_and(|game| game.system.keyboard_request().is_none())
            && !self.menus.over_game();
        // a Tab held down keeps repeating over a message too
        let withheld = tab && (in_game || (repeat && self.game.is_some()));
        // a Wheel Notch a Tap Action waits for binds it rather than scrolling
        let withheld = withheld || (matches!(event, WindowEvent::MouseWheel { .. }) && self.rebinding_tap());
        let consumed = match (&mut self.gui, &self.window) {
            (Some(gui), Some(window)) if !withheld => gui.event(window, &event),
            _ => false,
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            // keys let go while another window has the keyboard never come
            WindowEvent::Focused(true) => {
                self.focused = true;
                // HDR may have been turned on or off for the display meanwhile
                if self.backend.as_mut().is_some_and(Backend::check_hdr_support) {
                    self.apply_native_hdr();
                }
            }
            WindowEvent::Focused(false) => {
                self.focused = false;
                self.battle_seen = false;
                self.fast_forward_key = false;
                self.released_for_pause = false;
                self.set_aim_captured(false);
                self.blow(false);
                self.keyboard.release();
                self.mouse_down = false;
                self.modifiers = winit::keyboard::ModifiersState::empty();
                if let Some(aim_mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                    aim_mouse.cancel_menu_touch();
                    aim_mouse.menu_touch(0, false);
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                    mouse.cancel_menu_touch();
                }
                let top_size = self.top_size();
                if let Some(backend) = &mut self.backend {
                    backend.resize(size.width, size.height);
                    backend.set_top_size(top_size);
                }
            }
            // another display can refresh at another rate, which High
            // Refresh Mode follows
            WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => self.measure_host_step(),
            WindowEvent::KeyboardInput { event, .. } => self.key(event, consumed),
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::MouseWheel { delta, .. } if self.capture_wheel(delta) => {}
            WindowEvent::MouseWheel { delta, .. } if self.aim_captured => {
                let (way, notches) = wheel_notches(&mut self.wheel_rest, delta);
                for _ in 0..notches {
                    self.keyboard.notch(bindings::Source::Wheel(way));
                }
            }
            WindowEvent::MouseWheel { delta, .. } if !self.aim_captured && !self.pointer_taken(consumed) => {
                self.touch();
                let delta = menu_wheel_delta(delta, self.modifiers.shift_key());
                if let Some(game) = &mut self.game {
                    if let Some(mouse) = &mut game.system.aim_mouse {
                        mouse.scroll_menu(game.system.frames, delta);
                    }
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. }
                if self.capture_binding(bindings::Source::Mouse(button)) => {}
            WindowEvent::MouseInput { state, button, .. } if self.aim_captured => {
                let pressed = state == ElementState::Pressed;
                if self.keyboard.acting() {
                    let started = self.keyboard.source(bindings::Source::Mouse(button), pressed);
                    self.do_actions(started);
                    self.prompt_faces = None;
                } else if button == MouseButton::Left {
                    self.keyboard.mouse_button(zakuro_core::services::hid::PadState::L, pressed);
                    self.prompt_faces = None;
                }
            }
            WindowEvent::CursorMoved { .. } if self.aim_captured => {}
            // an Orbit holds the pointer still; raw motion drives it
            WindowEvent::CursorMoved { .. } if self.idol_orbit_from.is_some() => {}
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Left {
                    let pressed = state == ElementState::Pressed && !self.pointer_taken(consumed);
                    self.mouse_down = pressed;
                    self.touch();
                }
                if button == MouseButton::Right {
                    let pressed = state == ElementState::Pressed && !self.pointer_taken(consumed);
                    if (pressed || self.idol_panning) && self.idol_pan(pressed) {
                        self.idol_panning = pressed;
                    } else {
                        self.idol_panning = false;
                        self.tilting_from = pressed.then_some(self.cursor);
                        self.tilt();
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                self.touch();
                if self.idol_panning { self.idol_pan(true); }
                self.tilt();
            }
            WindowEvent::HoveredFile(_) => self.menus.setup.dropping = self.game.is_none() && self.menus.mod_list.is_none(),
            WindowEvent::HoveredFileCancelled => self.menus.setup.dropping = false,
            WindowEvent::DroppedFile(path) => {
                self.menus.setup.dropping = false;
                if let Some(wanted) = self.menus.mod_list.as_ref().map(|list| list.wanted.clone()) {
                    self.preview_mod_import(&wanted, &path);
                } else if self.game.is_none() && self.menus.move_data.is_none() && !self.give_language_dump(&path) {
                    self.choose_dump(path, true);
                }
            }
            WindowEvent::RedrawRequested => self.step(event_loop),
            _ => {}
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let (Some(_), DeviceEvent::MouseMotion { delta }) = (self.idol_orbit_from, &event) {
            self.cursor = (self.cursor.0 + delta.0 as f32, self.cursor.1 + delta.1 as f32);
            self.touch();
            return;
        }
        if let (true, DeviceEvent::MouseMotion { delta }) = (self.aim_captured, event) {
            let aim = &self.settings.pc.aim;
            if let Some(aim_mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                // scaled as the game takes it, by the kind of battle then
                aim_mouse.sensitivity = [aim.air_mouse_sensitivity, aim.land_mouse_sensitivity];
                let flip = |invert: bool| if invert { -1.0 } else { 1.0 };
                let (dx, dy) = (delta.0 as f32, delta.1 as f32);
                let gain = if aim.mouse_acceleration {
                    self.mouse_speed.gain(dx.hypot(dy), Instant::now())
                } else {
                    self.mouse_speed = MouseSpeed::default();
                    1.0
                };
                aim_mouse.add(dx * gain * flip(aim.mouse_invert_x), dy * gain * flip(aim.mouse_invert_y));
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

/// the player's answer to the compiler download offer
#[derive(Debug, Clone, Copy, PartialEq)]
enum CompilerChoice {
    /// none yet, the offer shows if the check finds downloading worth it
    Ask,
    Download,
    /// recompile w/ the slower compiler the offer named
    Keep,
}

impl App {
    /// the id of the running game, none w/o one or w/ the test pattern
    fn program_id(&self) -> Option<u64> {
        Some(self.game.as_ref()?.system.title.as_ref()?.program_id())
    }

    /// the console's settings for a game, from the command line and the settings it plays w/
    fn config(&self, settings: &Settings, program_id: Option<u64>) -> Config {
        let interpret = self.options.interpreter || !settings.recompiled;
        let voices = self.data_dir.as_deref().zip(program_id).map(|(data_dir, id)| voice_pack::resolve_overlay(data_dir, id, &settings.voice_pack));
        let (voice_pack_dir, voices_dir) = voices.map_or((None, None), |voices| (voices.pack_dir, voices.japanese_dir));
        let (language, language_pack_dir) = language_pack::playing(self.data_dir.as_deref(), program_id, settings.language);
        Config {
            new3ds: self.options.new3ds,
            data_dir: self.data_dir.clone(),
            voice_pack_dir,
            voices_dir,
            // the language the Settings Window shows it playing in, a Kid Icarus dump's own when it has no text for the one picked.
            // an imported one stands in for the English, so that's what the console speaks
            language: if language_pack_dir.is_some() { settings::Language::English } else { language }.code(),
            language_pack_dir,
            recompiled: self.options.recompiled.clone().filter(|_| !interpret).map(Into::into),
            linked: self.linked.filter(|_| !interpret),
            find_recompiled: !interpret,
            hardware_renderer: self.options.hardware_rasterizer.unwrap_or(settings.hardware_rasterizer),
            texture_packs: settings.texture_packs,
            interpolate: self.settings.high_refresh_mode,
            enhancements: settings
                .enhancements
                .iter()
                .filter_map(|(id, names)| Some((u64::from_str_radix(id, 16).ok()?, names.clone())))
                .collect(),
            resolution: settings.resolution,
            device: self.backend.as_ref().and_then(Backend::shared_device),
            username: self.nickname(),
            console_id: settings.console_id,
            slider_3d: settings.slider_3d(),
            read_speed: settings.read_speed.read_speed(),
            ..Config::default()
        }
    }

    /// reads the remembered dump again, and how far its recompiled code is, for the Setup Screen; its program id when it boots
    fn check_dump(&mut self) -> Option<u64> {
        let found = self.read_dump();
        self.read_menu_art();
        found
    }

    /// the Frontend Menu's art, from the running game or the remembered dump, w/ the texture packs of the Mods switched on over it
    fn read_menu_art(&mut self) {
        // the game running may be one a launcher named, which Setup hasn't seen
        let running = self.game.as_ref().zip(self.program_id()).filter(|(_, id)| zakuro_core::aim_mouse::kid_icarus(*id)).map(|(game, id)| (id, game.path.clone()));
        let found = running.or_else(|| self.menus.setup.program_id.zip(self.setup_dump()));
        let packs = match (&self.data_dir, found.as_ref()) {
            (Some(data_dir), Some((program_id, _))) if self.settings.texture_packs => zakuro_core::mods::texture_packs(data_dir, *program_id),
            _ => Vec::new(),
        };
        self.menus.art.want(found.map(|(_, dump)| dump), packs);
        self.menus.art.packs_on = self.settings.texture_packs;
    }

    fn read_dump(&mut self) -> Option<u64> {
        let path = self.setup_dump()?;
        match library::read_dump(&path) {
            Ok(program_id) => {
                self.menus.setup.problem = None;
                self.menus.setup.program_id = Some(program_id);
                // the log says why it isn't current, so a recompile nobody expected can be traced
                self.menus.setup.built = match zakuro_core::recompiled::installed(program_id) {
                    Some(code) if zakuro_core::recompiled::outdated(&code) => {
                        log::info!("the recompiled build at {} is from an older 3dsrecomp, or doesn't load", code.display());
                        menus::Built::Outdated
                    }
                    Some(code) if !recompile::stamped(&code) => menus::Built::Outdated,
                    Some(_) => menus::Built::Current,
                    None => {
                        let dir = zakuro_core::recompiled::library_dir().map_or_else(|| "nowhere".to_owned(), |dir| dir.display().to_string());
                        log::info!("{program_id:016X} has no recompiled build in {dir}");
                        menus::Built::No
                    }
                };
                Some(program_id)
            }
            Err(problem) => {
                self.menus.setup.problem = Some(format!("{}: {problem}", path.display()));
                self.menus.setup.program_id = None;
                self.menus.setup.built = menus::Built::No;
                None
            }
        }
    }

    /// boots the remembered dump with a compatible build, optionally recompiling it when needed
    fn boot_dump(&mut self, allow_recompile: bool) {
        let Some(program_id) = self.check_dump() else { return };
        let Some(path) = self.settings.dump.clone() else { return };
        let built = self.menus.setup.built;
        let runs = built == menus::Built::Current || (built == menus::Built::Outdated
            && zakuro_core::recompiled::installed(program_id).is_some_and(|code| !zakuro_core::recompiled::outdated(&code)));
        if built == menus::Built::Current || !allow_recompile {
            if runs {
                if let Err(error) = self.play(&path) {
                    self.menus.message = Some(error);
                }
            }
            return;
        }
        let wanted = Wanted { program_id, path: path.clone() };
        match built {
            menus::Built::Outdated if runs => match self.play(&path) {
                Ok(()) => {
                    log::info!("playing on the recompiled build there is, recompiling it for this UprisingHack meanwhile");
                    self.recompile(vec![wanted], CompilerChoice::Ask);
                }
                Err(error) => {
                    log::warn!("the recompiled build there is didn't boot, {error}, recompiling it first");
                    self.boot_when_built = true;
                    self.recompile(vec![wanted], CompilerChoice::Ask);
                }
            },
            _ => {
                self.boot_when_built = true;
                self.recompile(vec![wanted], CompilerChoice::Ask);
            }
        }
    }

    /// remembers the dump at path when it's Kid Icarus, and boots it; says why on the Setup Screen when it isn't
    fn choose_dump(&mut self, path: PathBuf, allow_recompile: bool) {
        let program_id = match library::read_dump(&path) {
            Ok(program_id) => program_id,
            Err(problem) => {
                self.menus.setup.problem = Some(problem);
                return;
            }
        };
        // the other game being recompiled stops, it's not the one wanted any more
        if let Some(old) = self.menus.setup.program_id.filter(|&old| old != program_id) {
            self.waiting.retain(|waiting| waiting.program_id != old);
            for job in self.jobs.iter().filter(|job| job.program_id == old) {
                job.cancel();
            }
        }
        self.settings.dump = Some(path);
        // remembered once the choices are made, so one left halfway starts over
        if !self.choose_first(allow_recompile) {
            self.save_settings();
            self.boot_dump(allow_recompile);
        }
    }

    /// starts copying the data the Move Data Window found into UserData
    fn move_data(&mut self) {
        let Some(data) = &mut self.menus.move_data else { return };
        if self.moving.is_some() {
            return;
        }
        // what's there now, not when the window opened
        match data.plan.again() {
            Some(plan) => data.plan = std::sync::Arc::new(plan),
            None => {
                data.state = menus::MoveState::Failed("the system's folders have nothing to move any more".to_owned());
                return;
            }
        }
        data.free = move_data::free_space(&data.root);
        if data.short_by().is_some() {
            // the window says how much more it needs
            data.state = menus::MoveState::Asking;
            return;
        }
        let progress = std::sync::Arc::new(move_data::Progress::default());
        let (plan, root, delete, shared) = (data.plan.clone(), data.root.clone(), data.delete, progress.clone());
        data.state = menus::MoveState::Moving(progress);
        self.moving = Some(std::thread::spawn(move || move_data::move_into(&plan, &root, delete, &shared)));
    }

    /// once the Move Data Window's copy is done: the moved settings put to use and the remembered dump booted,
    /// or the window back w/ what went wrong
    fn poll_move_data(&mut self) {
        if !self.moving.as_ref().is_some_and(std::thread::JoinHandle::is_finished) {
            return;
        }
        let Some(moving) = self.moving.take() else { return };
        let result = moving.join().unwrap_or_else(|_| Err(move_data::Failure::Failed("the copy stopped unexpectedly".to_owned())));
        let Some(data) = &mut self.menus.move_data else { return };
        match result {
            Ok(()) => {
                self.menus.move_data = None;
                self.settings = Settings::load();
                give_console_id(&mut self.settings);
                self.apply_settings();
                show_log_window(self.settings.show_log);
                if self.settings.dump.is_some() {
                    self.boot_or_offer();
                } else if let Some(folder) = self.settings.games.clone() {
                    self.library.scan(&folder);
                    self.adopting_dump = true;
                }
            }
            Err(move_data::Failure::Cancelled) => data.state = menus::MoveState::Asking,
            Err(move_data::Failure::Failed(error)) => {
                log::warn!("could not move the data into {}, {error}", data.root.display());
                data.state = menus::MoveState::Failed(error);
            }
        }
    }

    /// starts what the command line asks for, the test pattern or a game, or else boots the remembered dump
    fn start(&mut self) {
        if self.options.test_pattern {
            // the test pattern has no CPU program to run, paused keeps just presenting what's there
            let system = paint_test_pattern(self.config(&self.settings, None));
            self.game = Some(Running::new(system, PathBuf::new(), "test pattern".to_owned()));
            self.paused = true;
        } else if let Some(rom) = self.options.rom.clone().filter(|rom| !self.offer_to_launcher(rom)) {
            if let Err(error) = self.play(&rom) {
                eprintln!("zakuro: {error}");
                std::process::exit(1);
            }
            if let (Some(file), Some(game)) = (self.options.state_load.clone(), &mut self.game) {
                // a state that doesn't load leaves the game booting as usual
                match std::fs::read(&file).map_err(|error| error.to_string()).and_then(|bytes| game.system.load_state(&bytes)) {
                    Ok(()) => {
                        self.sync_scripted_layout();
                        println!("zakuro: state loaded");
                    }
                    Err(error) => println!("zakuro: state not loaded, {error}"),
                }
            }
        } else if self.menus.setup.launched.is_none() {
            self.boot_or_offer();
        }
        self.look_for_graphics();
        if self.options.profile {
            if let Some(game) = &mut self.game {
                game.system.enable_profiler();
            }
        }
    }

    /// starts the game at path in place of any other, w/ what it has of its own in the settings
    fn play(&mut self, path: &Path) -> Result<(), String> {
        // the old game and what it holds on the GPU go first, its sound too, and the overlay's line about it
        self.native = None;
        self.native_failure = None;
        self.game = None;
        self.menus.stop_behind();
        self.scripted_layout_fallback = false;
        self.overlay_corner = None;
        self.setup_over();
        // no game reads the pictures now
        if self.data_dir.as_deref().is_some_and(graphics_pack::activate) {
            // the menu's art comes from them too
            self.menus.art.stale();
        }
        if let Some(audio) = &self.audio {
            audio.clear();
        }
        // a Download Play guest goes with the game
        self.dlp_guest = None;
        // one from the command line isn't in the library (or not yet),
        // and a Download Play child listed apart from its game is there w/ no id
        let known = self.library.games.iter().find(|game| game.path == path && game.problem.is_none()).map(|game| game.program_id);
        let program_id = known.or_else(|| Some(zakuro_fs::Title::load(path).ok()?.program_id()));
        self.active = self.settings.for_game(program_id);
        let started = self.start_game(path, program_id);
        if started.is_err() {
            self.active = self.settings.clone();
        }
        self.started_languages = (self.active.language, self.active.voice_pack.clone());
        self.apply_layout();
        self.read_menu_art();
        started
    }

    /// loads the game at path, the settings in force are for it
    fn start_game(&mut self, path: &Path, program_id: Option<u64>) -> Result<(), String> {
        let mut config = self.config(&self.active, program_id);
        config.wireless_reboot = self.wireless_reboot.take();
        // the update, DLC and Download Play child found w/ the game in the library
        if let Some(game) = self.library.games.iter().find(|game| game.path == path) {
            config.update = game.update.as_ref().map(|update| update.path.clone());
            config.dlc = game.dlc.iter().map(|dlc| dlc.path.clone()).collect();
            config.dlp_child = game.dlp_child.as_ref().map(|child| child.path.clone());
        } else if let Some((update, dlc, dlp_child)) = library::addons_beside(path) {
            // one from the command line starts b4 the library's scan is in, or isn't in its folder, what's next to it goes w/ it
            config.update = update.map(|update| update.path);
            config.dlc = dlc.into_iter().map(|dlc| dlc.path).collect();
            config.dlp_child = dlp_child.map(|child| child.path);
        }
        // a recording starts the clock at a known time, for playing it back
        let record = std::env::var_os("ZAKURO_RECORD").map(PathBuf::from);
        let clock = zakuro_core::memory::config::host_clock();
        if record.is_some() {
            config.clock = Some(clock);
        }
        // and plays back from the clock it was made at
        let replay = match std::env::var_os("ZAKURO_REPLAY").map(PathBuf::from) {
            Some(file) => {
                let replay = zakuro_core::replay::Replay::open(&file).map_err(|error| format!("could not read {}, {error}", file.display()))?;
                log::info!("playing back the inputs in {}", file.display());
                config.clock = Some(replay.clock());
                Some(replay)
            }
            None => None,
        };
        let mut system = loader::load(path, config).map_err(|error| format!("could not open {}, {error}", path.display()))?;
        if system.title.as_ref().is_some_and(|title| zakuro_core::aim_mouse::ported(title.program_id())) {
            interpret_aim_stops(&mut system);
            // the HUD, reticle and portraits at the PC Preferences' scales
            system.gpu.set_target_markers(self.settings.pc.presentation.target_markers);
            let hud_scale = self.settings.pc.presentation.hud_scale;
            let portrait_scale = self.settings.pc.presentation.portrait_scale;
            // and its options lit by the mouse over them, as on a PC, ZAKURO_MENU_HOVER=0 as a stylus
            let menu_hover = std::env::var("ZAKURO_MENU_HOVER").map_or(true, |value| value != "0");
            let mut aim_mouse = zakuro_core::aim_mouse::AimMouse::new(hud_scale, false, portrait_scale, false, false, menu_hover);
            aim_mouse.native_unfinished_menus = !self.options.menu_editor;
            aim_mouse.flick_to_dash = self.settings.pc.movement.flick_to_dash;
            aim_mouse.modern_aim.enabled = self.settings.pc.aim.modern_aiming;
            aim_mouse.modern_aim.aim_assist = self.settings.pc.aim.aim_assist;
            // the bottom screen's parts on the top one, unless Dual Screen Mode shows both
            set_screen_mode(&mut aim_mouse, self.settings.dual_screen);
            aim_mouse.replace_settings_pages();
            aim_mouse.land_camera_distance = self.settings.pc.presentation.land_camera_distance();
            aim_mouse.field_of_view = self.settings.pc.presentation.field_of_view();
            system.aim_mouse = Some(aim_mouse);
            if let Some(mouse) = system.aim_mouse.as_mut() {
                mouse.set_editor_overrides(self.layout_overrides.clone());
                mouse.set_editor_parents(self.layout_parents.clone());
                mouse.set_pause_rules(self.pause_rules);
                mouse.set_dialog_rules(self.dialog_rules);
                mouse.set_cauldron_rules(self.cauldron_rules);
                mouse.set_loading_rules(self.loading_rules);
                mouse.set_editor_navigation(self.navigation.clone());
                mouse.set_editor_hidden_layers(self.hidden.clone());
                mouse.set_editor_orders(self.orders.clone());
            }
            // at 60 FPS the game has half a 3DS's time for each frame, which
            // its busiest scenes need more than: ZAKURO_OVERCLOCK times the
            // instructions in the same time, 1 as the console
            system.cpu.overclock = std::env::var("ZAKURO_OVERCLOCK").ok().and_then(|value| value.parse().ok()).unwrap_or(2).max(1);
            log::info!("mouse aiming available, F6 captures the mouse, HUD drawn at {hud_scale}, CPU at {}x", system.cpu.overclock);
        }
        // research: the screens refresh ZAKURO_REFRESH_HZ times a guest second, the game updating once per vblank (High Refresh Mode by a variable step)
        if let Some(hz) = std::env::var("ZAKURO_REFRESH_HZ").ok().and_then(|value| value.parse::<f64>().ok()) {
            system.set_refresh_hz(hz);
            log::info!("screens refresh at {hz} Hz");
        }
        // Kid Icarus runs a guest frame a host refresh, the game moving by the time it lasted, with the 60 FPS patch
        // written in for it: no Mod needed
        // a build the patch doesn't match keeps the game's own timing (ADR 0016)
        if system.aim_mouse.is_some() {
            system.set_variable_step(true);
            if system.variable_step() {
                // no pictures in between: the game draws one a refresh itself, and recording draws to redraw them is ADR 0006's cost
                system.set_interpolation(false);
                log::info!("High Refresh Mode by a variable step, a guest frame a host refresh");
            }
        }
        let outdated = system.recompiled.as_ref().is_some_and(|code| code.outdated());
        // the settings ask for the 3D on the GPU but Vulkan didn't start, only the log said so while the game ran slow
        let in_software = system.config.hardware_renderer && !system.gpu.draws_on_gpu();
        let name = self
            .library
            .games
            .iter()
            .find(|game| game.path == path)
            .map(|game| game.name.clone())
            .or_else(|| Some(library::Smdh::parse(system.title.as_ref()?.exefs_file("icon")?)?.name).filter(|name| !name.is_empty()))
            .or_else(|| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let mut game = Running::new(system, path.to_owned(), name);
        game.replay = replay;
        if let Some(record) = record {
            match zakuro_core::replay::Recorder::create(&record, clock) {
                Ok(recorder) => {
                    log::info!("recording the inputs to {}", record.display());
                    game.recorder = Some(recorder);
                }
                Err(error) => log::warn!("could not record to {}, {error}", record.display()),
            }
        }
        // both can be true, and the GPU's is what explains a slow game
        let notes: Vec<String> = [
            in_software.then(|| GPU_FALLBACK.to_owned()),
            outdated.then(|| {
                format!(
                    "{} was recompiled by an older version of UprisingHack. Back to setup, in the menu, recompiles it for the newest improvements.",
                    game.name
                )
            }),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !notes.is_empty() {
            self.menus.message = Some(notes.join("\n\n"));
        }
        self.game = Some(game);
        self.prompts_shown = None;
        // the new game's cameras see what the settings say, and it plays
        // in the room the player is in
        self.camera = None;
        self.apply_camera();
        self.microphone = None;
        self.apply_microphone();
        self.link_room();
        // nothing left open holds the game back
        self.menus.menu_open = false;
        self.menus.settings_open = false;
        self.menus.game_settings = None;
        self.keyboard.release();
        self.apply_bindings();
        self.paused = false;
        self.next_frame = Instant::now();
        if let Some(window) = &self.window {
            self.display_step = monitor_step(window);
            self.host_step = self.settings.high_refresh_cap.step(self.display_step);
        }
        self.high_refresh_applied = self.settings.high_refresh_mode;
        self.reset_host_pace();
        self.apply_present_mode();
        Ok(())
    }

    /// remembers the Kid Icarus dump the library found in the games folder, once its scan is in, and boots it
    fn adopt_dump(&mut self) {
        if !self.adopting_dump || self.library.is_scanning() {
            return;
        }
        self.adopting_dump = false;
        if let (None, Some(found)) = (&self.settings.dump, library::ported_dump(&self.library.games)) {
            let path = found.path.clone();
            log::info!("remembering {} as the dump to boot", path.display());
            self.choose_dump(path, self.settings.recompile_on_startup);
        }
    }

    /// the Setup Screen in place of the game
    fn back_to_library(&mut self) {
        self.native = None;
        self.game = None;
        self.scripted_layout_fallback = false;
        self.apply_present_mode();
        self.overlay_corner = None;
        if let Some(room) = &self.room {
            room.playing("");
        }
        if let Some(audio) = &self.audio {
            audio.clear();
        }
        self.menus.menu_open = false;
        self.keyboard.release();
        // what the game had of its own goes w/ it
        self.active = self.settings.clone();
        self.apply_layout();
        self.check_dump();
    }

    /// arranges the screens another way, for the running game alone when it has an arrangement of its own
    fn set_layout(&mut self, layout: Screens) {
        let own = self.program_id().and_then(|id| self.settings.per_game.get_mut(&settings::game_key(id)));
        match own.filter(|own| own.layout.is_some()) {
            Some(own) => own.layout = Some(layout),
            None => self.settings.layout = layout,
        }
        self.save_settings();
        self.active = self.settings.for_game(self.program_id());
        show_log_window(self.settings.show_log);
        self.apply_layout();
    }

    fn key(&mut self, event: KeyEvent, consumed: bool) {
        let pressed = event.state == ElementState::Pressed;
        let PhysicalKey::Code(code) = event.physical_key else { return };
        // Escape leaves a binding waiting for an input as it was
        if pressed && code == KeyCode::Escape && self.menus.rebinding_action.take().is_some() {
            return;
        }
        if pressed && code == KeyCode::Escape && self.end_row_wait() {
            return;
        }
        if pressed && !event.repeat && self.capture_binding(bindings::Source::Key(code)) {
            return;
        }
        let tab_bound = match self.keyboard.acting() {
            true => self.settings.pc.bindings.binds(bindings::Source::Key(KeyCode::Tab)),
            false => self.settings.keys.binds(KeyCode::Tab),
        };
        if code == KeyCode::Tab && !event.repeat && !tab_bound {
            // fast forward while it is held; a Zakuro window owns the keyboard
            self.fast_forward_key = pressed && self.game.is_some() && !self.menus.any_open() && !self.in_multiplayer();
        }
        if pressed && !event.repeat {
            match code {
                KeyCode::F6 if !self.menus.any_open() && self.game.as_ref().is_some_and(|game| game.system.aim_mouse.is_some()) => {
                    self.released_for_pause = false;
                    self.set_aim_captured(!self.aim_captured);
                    return;
                }
                KeyCode::F2 if self.options.menu_editor => {
                    self.released_for_pause = false;
                    self.set_aim_captured(false);
                    self.menus.editor_open = !self.menus.editor_open;
                    self.menus.toast = Some((format!("Layout editor {}", if self.menus.editor_open { "on" } else { "off" }), Instant::now()));
                    self.keyboard.release();
                    return;
                }
                // the Frontend Menu: F12 and Escape always; Kid Icarus's
                // own Pause is on Enter in a battle
                KeyCode::F12 | KeyCode::Escape if self.game.is_some() => {
                    self.toggle_frontend_menu();
                    return;
                }
                KeyCode::F7 if self.settings.developer_tools && self.game.as_ref().is_some_and(|game| game.system.aim_mouse.is_some()) => {
                    self.released_for_pause = false;
                    self.set_aim_captured(false);
                    self.menus.debug_open = !self.menus.debug_open;
                    self.keyboard.release();
                    return;
                }
                KeyCode::F1 => {
                    if self.in_multiplayer() {
                        self.paused = false;
                        self.menus.toast = Some(("Pause is disabled in multiplayer.".into(), Instant::now()));
                    } else {
                        self.paused = !self.paused;
                        log::info!("{}", if self.paused { "paused" } else { "resumed" });
                    }
                }
                KeyCode::F9 => self.set_layout(self.active.layout.next()),
                KeyCode::F10 if self.active.layout.other_screen() != self.active.layout => self.set_layout(self.active.layout.other_screen()),
                KeyCode::F11 => self.toggle_fullscreen(),
                KeyCode::F5 if self.game.is_some() => self.save_state(),
                KeyCode::F8 if self.game.is_some() => self.load_state(),
                _ => {}
            }
        }
        let to_game = self.game.is_some()
            && !self.menus.any_open()
            && !consumed
            && !self.gui.as_ref().is_some_and(Gui::wants_keyboard);
        // blowing into the mic while M is held
        if code == KeyCode::KeyM && !event.repeat && !self.settings.keys.binds(KeyCode::KeyM) && (to_game || !pressed) {
            self.blow(pressed);
        }
        // Delete on File Select opens the native "Delete this file?" Dialog for the outlined book
        if pressed && !event.repeat && code == KeyCode::Delete && to_game {
            if let Some(game) = self.game.as_mut() {
                let frame = game.system.frames;
                if let Some(mouse) = game.system.aim_mouse.as_mut() {
                    mouse.request_file_delete(frame);
                }
            }
        }
        if self.keyboard.acting() {
            // letting go always gets through, so that no action stays held
            if (to_game && !event.repeat) || !pressed {
                let started = self.keyboard.key(event.physical_key, pressed);
                self.do_actions(started);
            }
            if to_game && pressed {
                self.prompt_faces = None;
            }
            return;
        }
        // letting go always gets through, so that no button stays held
        if to_game || !pressed {
            self.keyboard.key(event.physical_key, pressed);
        }
        if to_game && pressed {
            self.prompt_faces = None;
        }
    }

    /// opens or closes the Frontend Menu over the game.
    fn toggle_frontend_menu(&mut self) {
        self.released_for_pause = false;
        self.set_aim_captured(false);
        // the game stands still under the menu and the windows it opens, so
        // nothing looks at the battle meanwhile: forget it here, and the
        // battle takes the mouse again once they are all closed and any
        // pause menu is gone
        self.battle_seen = false;
        // a window the menu opened closes with it, the game going on
        if self.menus.menu_open || self.menus.child_open() {
            self.menus.close_over_game();
            if let Some(gui) = &self.gui {
                menus::sounds::play(&gui.ctx, menus::sounds::Sound::Back);
            }
        } else {
            self.menus.menu_open = true;
        }
        self.keyboard.release();
        self.menu_pad.release();
    }

    /// whether a controller moves around Zakuro's windows rather than
    /// playing: the library, or a window over the game other than the
    /// layout editor, which the mouse alone works.
    fn pad_navigates(&self) -> bool {
        self.game.is_none() || (self.menus.any_open() && !self.menus.editor_open)
    }

    /// the buttons that press and go back in Zakuro's windows: the player's
    /// Confirm and Back with Action Bindings, the console's A and B without.
    fn menu_buttons(&self) -> (Vec<gamepad::Button>, Vec<gamepad::Button>) {
        if !self.keyboard.acting() {
            return (vec![self.settings.pad.a], vec![self.settings.pad.b]);
        }
        let bindings = &self.settings.pc.bindings;
        (bindings.buttons(bindings::Action::Confirm), bindings.buttons(bindings::Action::Back))
    }

    /// does what a controller asks of Zakuro's windows, thru egui's own
    /// keyboard focus: arrows move it, Enter presses the focused widget.
    fn menu_nav(&mut self, nav: menu_pad::Nav) {
        let Some(gui) = &mut self.gui else { return };
        match nav {
            // nothing focused yet, Tab takes the first widget
            menu_pad::Nav::Move(_) | menu_pad::Nav::Confirm if !gui.has_focus() => gui.press_key(egui::Key::Tab),
            menu_pad::Nav::Move(direction) => gui.press_key(direction.key()),
            menu_pad::Nav::Confirm => gui.press_key(egui::Key::Enter),
            // an open list or a text being typed in lets go first
            menu_pad::Nav::Back if egui::Popup::is_any_open(&gui.ctx) || gui.ctx.text_edit_focused() => gui.press_key(egui::Key::Escape),
            menu_pad::Nav::Back => {
                menus::sounds::play(&gui.ctx, menus::sounds::Sound::Back);
                if self.menus.back() && !self.menus.over_game() {
                    // the game goes on, as Resume has it
                    self.keyboard.release();
                    self.menu_pad.release();
                }
            }
        }
    }

    /// does what the actions a press started do outside the console's
    /// buttons: Dodge, Use Power, and the vehicle actions.
    fn do_actions(&mut self, started: Vec<bindings::Action>) {
        if let Some(game) = self.game.as_mut() {
            let frame = game.system.frames;
            if let Some(mouse) = game.system.aim_mouse.as_mut() {
                do_actions(mouse, frame, started);
            }
        }
    }

    /// whether a keyboard and mouse Tap Action waits for an input, which
    /// the wheel can be.
    fn rebinding_tap(&self) -> bool {
        self.menus.rebinding_action.is_some_and(|(action, device, _)| device == bindings::Device::KeyboardMouse && action.tap())
    }

    /// gives a Tap Action waiting for an input the Wheel Notch delta
    /// turns. One waiting that is held says the wheel cannot hold it, and
    /// the wheel goes on scrolling.
    fn capture_wheel(&mut self, delta: MouseScrollDelta) -> bool {
        let Some((action, bindings::Device::KeyboardMouse, _)) = self.menus.rebinding_action else { return false };
        let turn = wheel_turn(delta);
        if turn == 0.0 {
            return false;
        }
        if !action.tap() {
            self.menus.message = Some(format!("The wheel taps, so it cannot hold {}.", action.name()));
            return false;
        }
        let way = if turn > 0.0 { bindings::Wheel::Up } else { bindings::Wheel::Down };
        self.capture_binding(bindings::Source::Wheel(way))
    }

    /// gives a Kid Icarus action waiting for an input this one, when it is
    /// the device's, asking first when another action already uses it.
    fn capture_binding(&mut self, source: bindings::Source) -> bool {
        let Some((action, device, slot)) = self.menus.rebinding_action else { return false };
        if source.device() != device {
            return false;
        }
        self.menus.rebinding_action = None;
        let conflicts = self.settings.pc.bindings.conflicts(action, source);
        if conflicts.is_empty() {
            if let Err(error) = self.settings.pc.bindings.assign(action, slot, source, bindings::Resolve::Replace) {
                log::warn!("binding {} refused: {error:?}", action.name());
            }
            self.apply_settings();
        } else {
            self.menus.binding_conflict = Some((action, slot, source, conflicts));
        }
        true
    }

    /// the Solo Pause Row waiting for a controller button, unless it waited
    /// long enough or a window opened over the game, which give it up.
    fn row_waiting(&mut self) -> Option<&'static str> {
        let mouse = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut());
        let waiting = mouse.as_ref().and_then(|mouse| mouse.waiting_row());
        match (waiting, self.row_waiting) {
            (None, _) => self.row_waiting = None,
            (Some(row), Some((since_row, _))) if row == since_row => {}
            (Some(row), _) => self.row_waiting = Some((row, Instant::now())),
        }
        let (row, since) = self.row_waiting?;
        if since.elapsed() >= ROW_WAIT || self.menus.any_open() {
            self.end_row_wait();
            return None;
        }
        Some(row)
    }

    /// leaves a waiting Row's button as it is, and says whether one waited.
    fn end_row_wait(&mut self) -> bool {
        if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
            mouse.end_row_wait();
        }
        self.row_waiting.take().is_some()
    }

    /// gives the waiting Solo Pause Row the button pressed; Home gives up.
    fn capture_row(&mut self, button: gamepad::Button) -> bool {
        // with --focus-pad, a window in front of the game keeps the controller
        if self.options.focus_pad && !self.focused {
            return false;
        }
        let Some(row) = self.row_waiting() else { return false };
        self.end_row_wait();
        let Some(action) = bindings::Action::of_row(row).filter(|_| button != gamepad::Button::Mode) else { return true };
        match self.settings.pc.bindings.assign_row(action, button) {
            Ok(()) => {
                self.row_refused = None;
                self.apply_settings();
            }
            Err(error) => {
                log::warn!("binding {} refused: {error:?}", action.name());
                self.row_refused = Some((row, Instant::now()));
            }
        }
        true
    }

    /// what Solo Pause's Bindings Rows say: each action's first button.
    fn show_row_bindings(&mut self) {
        let waiting = self.row_waiting();
        let faces = self.prompt_faces.or(self.gamepads.faces()).unwrap_or(gamepad::Faces::Letters);
        let refused = self.row_refused.filter(|(_, since)| since.elapsed() < ROW_REFUSED).map(|(row, _)| row);
        let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) else { return };
        for (row, _) in zakuro_core::aim_mouse::BINDING_ROWS {
            let Some(action) = bindings::Action::of_row(row) else { continue };
            let bound = self.settings.pc.bindings.sources(bindings::Device::Controller, action).first();
            mouse.set_row_text(row, match bound {
                _ if waiting == Some(row) => "Press...",
                _ if refused == Some(row) => "In use",
                Some(&bindings::Source::Pad(button)) => gamepad::short_name(button, faces),
                _ => "None",
            });
        }
    }

    /// takes in the controllers' buttons, a binding waiting for one takes it, and Home opens and closes the menu over the game
    fn poll_gamepads(&mut self) {
        if std::mem::take(&mut self.menus.calibrate_gyro) {
            self.gyro.calibrate();
        }
        let buttons = self.gamepads.poll();
        self.gyro.update(self.gamepads.gyroscope());
        self.menus.gyro_status = match (self.gyro.status(), self.gyro.controller()) {
            (gyro::Status::Ready, Some(name)) => format!("Gyroscope: {name}, turning {:.0}°/s", self.gyro.speed()),
            (gyro::Status::Calibrating, _) => "Gyroscope: calibrating, keep the controller still".to_owned(),
            (gyro::Status::NoGyroscope, _) => "Gyro unavailable for this controller".to_owned(),
            (gyro::Status::NoController, _) => "No controller connected".to_owned(),
            (gyro::Status::Unavailable, _) | (gyro::Status::Ready, None) => "Controller gyroscopes can't be read on this system".to_owned(),
        };
        if self.menus.rebinding_action.is_some_and(|(action, ..)| action.stick()) {
            if let Some(stick) = self.gamepads.stick_leaning() {
                self.capture_binding(bindings::Source::Stick(stick));
            }
        }
        let navigating = self.pad_navigates();
        let (confirm, back) = self.menu_buttons();
        // the buttons that open and close the Frontend Menu besides Home,
        // which can be the system's: the player's own, or else Select and
        // Start together
        let menu = if self.keyboard.acting() { self.settings.pc.bindings.buttons(bindings::Action::OpenMenu) } else { Vec::new() };
        let chord = menu.is_empty() && self.gamepads.holding(gamepad::Button::Select) && self.gamepads.holding(gamepad::Button::Start);
        let chord_started = chord && !self.menu_chord;
        self.menu_chord = chord;
        for (button, pressed) in buttons {
            // the second of the two going down is the chord's, not a press
            if pressed && chord && matches!(button, gamepad::Button::Select | gamepad::Button::Start) {
                continue;
            }
            if let Some((action, device, _)) = self.menus.rebinding_action.filter(|_| pressed) {
                // what a waiting binding is offered, should one never take
                log::info!("{} waits for a {device:?} input, the controller pressed {button:?}", action.name());
            }
            if pressed && button == gamepad::Button::Mode && self.menus.rebinding_action.take().is_some() {
                continue;
            }
            if pressed && self.menus.rebinding_action.is_some_and(|(action, ..)| action.stick()) {
                // a stick's action waits for a stick, not a button
                continue;
            }
            if pressed && self.capture_binding(bindings::Source::Pad(button)) {
                continue;
            }
            if pressed && self.capture_row(button) {
                continue;
            }
            if pressed && menu.contains(&button) && self.game.is_some() {
                self.toggle_frontend_menu();
                continue;
            }
            if navigating && button != gamepad::Button::Mode {
                if let Some(nav) = self.menu_pad.button(button, pressed, &confirm, &back) {
                    self.menu_nav(nav);
                    continue;
                }
            }
            if pressed && button == gamepad::Button::Mode && self.game.is_some() {
                self.toggle_frontend_menu();
            } else if self.keyboard.acting() {
                let to_game = !self.menus.any_open();
                if to_game || !pressed {
                    let started = self.keyboard.source(bindings::Source::Pad(button), pressed);
                    self.do_actions(started);
                }
            }
        }
        if chord_started && self.game.is_some() && self.menus.rebinding_action.is_none() {
            self.toggle_frontend_menu();
        }
        if navigating && self.menus.rebinding_action.is_none() {
            if let Some(nav) = self.menu_pad.tick(self.gamepads.stick(bindings::Stick::Left), Instant::now()) {
                self.menu_nav(nav);
            }
            if let Some(gui) = &mut self.gui {
                gui.stick = self.gamepads.stick(bindings::Stick::Right);
            }
        } else {
            self.menu_pad.release();
        }
        if self.gamepads.disconnected() {
            self.menu_pad.release();
            self.keyboard.release_where(|source| matches!(source, bindings::Source::Pad(_)));
        }
        if let Some(faces) = self.gamepads.used() {
            self.prompt_faces = Some(faces);
            if let Some(gui) = &self.gui {
                menus::cursor::to_keys(&gui.ctx);
            }
            if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                mouse.modern_aim.controller_aiming = true;
            }
        }
    }

    /// shows the game's button prompts as the keys, mouse or controller the
    /// player used last, bound as the settings have them, when that changed.
    fn update_prompts(&mut self) {
        let Some(game) = &mut self.game else { return };
        if self.prompts_shown == Some(self.prompt_faces) {
            return;
        }
        let bindings = &self.settings.pc.bindings;
        let mut prompts = match (self.prompt_faces, self.keyboard.acting()) {
            // Kid Icarus shows the inputs on its actions
            (Some(faces), true) => bindings.prompts(bindings::Device::Controller, |source| match source {
                bindings::Source::Pad(button) => gamepad::label(button, faces),
                other => input::label(other),
            }),
            (None, true) => bindings.prompts(bindings::Device::KeyboardMouse, input::label),
            (Some(faces), false) => self.gamepads.prompts(faces),
            (None, false) => input::prompts(&self.settings.keys),
        };
        // the Dynamic Input Textures pick each device's own pictures
        prompts.set_host(match self.prompt_faces {
            Some(_) => zakuro_core::services::prompts::Host::Controller,
            None => zakuro_core::services::prompts::Host::KeyboardMouse,
        });
        if self.keyboard.acting() {
            bindings::action_prompts(&mut prompts, bindings, self.prompt_faces);
        }
        game.system.set_prompts(prompts);
        self.prompts_shown = Some(self.prompt_faces);
    }

    /// holds the pointer for aiming or lets it go back to touching.
    fn set_aim_captured(&mut self, captured: bool) {
        if captured == self.aim_captured {
            return;
        }
        let Some(window) = &self.window else { return };
        if captured {
            if window.set_cursor_grab(CursorGrabMode::Locked).or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined)).is_err() {
                log::warn!("could not hold the pointer in the window");
                return;
            }
            window.set_cursor_visible(false);
            // held still, the touch moves nothing, but the game keeps the
            // reticle where the mouse put it instead of easing it back
            self.keyboard.touch(Some((160, 120)));
        } else {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
            self.keyboard.touch(None);
            self.keyboard.mouse_button(zakuro_core::services::hid::PadState::L, false);
            // a mouse button held into the release lets go of its actions
            // now, as its own release no longer reaches them
            self.keyboard.release_where(|source| matches!(source, bindings::Source::Mouse(_)));
            self.keyboard.release_notches();
            self.wheel_rest = 0.0;
        }
        self.mouse_speed = MouseSpeed::default();
        self.aim_captured = captured;
        self.mouse_down = false;
        if let Some(aim_mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
            aim_mouse.cancel_menu_touch();
            aim_mouse.menu_touch(0, false);
            aim_mouse.pending = [0.0; 2];
            aim_mouse.captured = captured;
        }
        log::info!("mouse aiming {}", if captured { "on, F6 lets go" } else { "off" });
    }

    /// whether Kid Icarus: Uprising shows its pause menu, or the Fiend's
    /// Cauldron, on the top screen, for the mouse to touch there.
    fn pause_menu_shown(&self) -> bool {
        self.game.as_ref().is_some_and(|game| {
            let frames = game.system.frames;
            game.system.aim_mouse.as_ref().is_some_and(|aim_mouse| aim_mouse.pause_menu_shown(frames) || aim_mouse.cauldron_on_top_shown(frames) || aim_mouse.menus_on_top_shown(frames))
        })
    }

    /// lets the mouse go while the pause menu is on the top screen, for
    /// touching it there, and holds it again once the menu is gone, when it
    /// was let go for it.
    fn follow_pause_menu(&mut self) {
        // a Zakuro window has the mouse: aiming lets go of it until the
        // window closes, and a battle under it takes the mouse again then
        if self.menus.any_open() {
            if self.aim_captured { self.set_aim_captured(false); }
            self.released_for_pause = false;
            self.battle_seen = false;
            return;
        }
        let shown = self.pause_menu_shown();
        self.follow_battle(shown);
        if shown && self.aim_captured {
            self.set_aim_captured(false);
            self.released_for_pause = true;
        } else if !shown && self.released_for_pause {
            self.released_for_pause = false;
            // the click that closed it is not still touching
            self.mouse_down = false;
            self.set_aim_captured(true);
        }
    }

    /// takes the mouse for aiming as a battle starts and lets it go as the
    /// battle ends; a pause is neither.
    fn follow_battle(&mut self, paused: bool) {
        if paused || self.released_for_pause { return; }
        if !self.focused || self.menus.any_open() {
            self.battle_seen = false;
            return;
        }
        let battle = self.game.as_ref().is_some_and(|game| {
            game.system.aim_mouse.as_ref().is_some_and(|aim_mouse| aim_mouse.in_battle(game.system.frames))
        });
        if battle && !self.battle_seen {
            self.mouse_down = false;
            self.set_aim_captured(true);
        } else if !battle && self.battle_seen && self.aim_captured {
            self.set_aim_captured(false);
        }
        self.battle_seen = battle;
    }

    /// is the pointer busy w/ something other than the game
    fn pointer_taken(&self, consumed: bool) -> bool {
        consumed || self.game.is_none() || self.menus.any_open() || self.gui.as_ref().is_some_and(Gui::wants_pointer)
    }

    /// touches the bottom screen while the button is down over it, and
    /// tells the game's menus where over it the mouse is, for them to light
    /// what is under it.
    fn touch(&mut self) {
        if self.pointer_taken(false) {
            if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                mouse.cancel_menu_touch();
                mouse.clear_menus_top_pointer();
                if !self.mouse_down { mouse.menu_touch(0, false); }
            }
            self.keyboard.touch(None);
            return;
        }
        let Some(window) = &self.window else { return };
        let size = window.inner_size();
        // in side by side or top and bottom, the pointer over either eye's half
        let (width, height, cursor) = self.eye_cursor(size);
        let (top, bottom) = layout(width, height, self.window_screens(), self.orientation.screen_orientation(), self.top_size(), self.active.integer_scale);
        if top.is_none() {
            if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                mouse.clear_menus_top_pointer();
            }
        }
        let orbit = self.settings.pc.aim.idol_view_sensitivity;
        let top_size = self.top_size();
        let rotated = self.orientation.screen_orientation().is_portrait();
        let top_pointer = top.and_then(|top| {
            let [x, y] = self.screen_point(cursor, top, [400.0, 240.0]);
            let game = self.game.as_mut()?;
            let frames = game.system.frames;
            let mouse = game.system.aim_mouse.as_mut()?;
            mouse.set_top_size(top_size);
            if mouse.bottom_controls_shown(frames) { return None; }
            // 0.3° a window pixel; a top-screen pixel is height / 240 of them.
            let vertical = if rotated { top.width } else { top.height };
            mouse.idol_orbit_gain = 0.3 * orbit * vertical / top_size.height;
            let dragging = self.mouse_down && mouse.menus_top_dragging();
            if !dragging && (!(0.0..400.0).contains(&x) || !(0.0..240.0).contains(&y)) {
                mouse.clear_menus_top_pointer();
                return None;
            }
            mouse.top_screen_touch(frames, x, y, self.mouse_down)
        });
        let top_dragging = self.mouse_down && self.game.as_ref().and_then(|game| game.system.aim_mouse.as_ref()).is_some_and(|mouse| mouse.menus_top_dragging());
        let pointer = top_pointer.or_else(|| {
            let bottom = bottom?;
            let [x, y] = self.screen_point(cursor, bottom, [320.0, 240.0]);
            let inside = (0.0..320.0).contains(&x) && (0.0..240.0).contains(&y);
            if let Some(game) = &mut self.game {
                let frame = game.system.frames;
                if let Some(mouse) = game.system.aim_mouse.as_mut().filter(|mouse| mouse.bottom_controls_shown(frame)) {
                    if !top_dragging && !inside {
                        mouse.clear_menus_top_pointer();
                        return None;
                    }
                    return mouse.menus_top_touch(frame, x / mouse.widen(), y, self.mouse_down);
                }
            }
            (!top_dragging && inside).then_some((x, y))
        });
        let pointer = pointer.filter(|_| !self.pointer_taken(false));
        let touch = if let Some(game) = &mut self.game {
            if let Some(aim_mouse) = &mut game.system.aim_mouse {
                aim_mouse.hover(pointer);
                aim_mouse.menu_touch(game.system.frames, self.mouse_down)
            } else {
                pointer.filter(|_| self.mouse_down)
            }
        } else {
            None
        };
        self.keyboard.touch(touch.map(|(x, y)| (x.clamp(0.0, 319.0) as u16, y.clamp(0.0, 239.0) as u16)));
    }

    /// the screens the window shows, the top one alone while the bottom one is on the second display
    fn window_screens(&self) -> ScreenLayout {
        match self.backend.as_ref().is_some_and(Backend::second_display_shown) {
            true => ScreenLayout::TopOnly,
            false => self.layout.screens(),
        }
    }

    /// the window size each eye's screens are laid out in, and the cursor
    /// in that layout: side by side and top and bottom lay each eye out in
    /// its half, so either half takes the pointer.
    fn screen_point(&self, cursor: (f32, f32), viewport: zakuro_gpu::Viewport, [width, height]: [f32; 2]) -> [f32; 2] {
        use zakuro_gpu::ScreenOrientation::*;
        let x = (cursor.0 - viewport.x) / viewport.width;
        let y = (cursor.1 - viewport.y) / viewport.height;
        let [x, y] = match self.orientation.screen_orientation() {
            North => [x, y],
            East => [y, 1.0 - x],
            South => [1.0 - x, 1.0 - y],
            West => [1.0 - y, x],
        };
        [x * width, y * height]
    }

    fn eye_cursor(&self, size: winit::dpi::PhysicalSize<u32>) -> (u32, u32, (f32, f32)) {
        let (width, height, x, y) = zakuro_gpu::eye_point(self.active.stereo.mode(), size.width, size.height, self.cursor.0, self.cursor.1);
        (width, height, (x, y))
    }

    /// tilts the console while the right button is held, toward where the
    /// pointer went and by how far, as Citra's motion emulation does,
    /// which titles were tried with. letting go stands it upright again.
    /// the right button at the cursor, to the Idol View's Pan; whether the
    /// Pan took it.
    fn idol_pan(&mut self, pressed: bool) -> bool {
        let Some(window) = &self.window else { return false };
        let size = window.inner_size();
        let (width, height, cursor) = self.eye_cursor(size);
        let (Some(top), _) = layout(width, height, self.window_screens(), self.orientation.screen_orientation(), self.top_size(), self.active.integer_scale) else { return false };
        let [x, y] = self.screen_point(cursor, top, [400.0, 240.0]);
        let y = self.top_size().layout_y(y);
        let Some(game) = self.game.as_mut() else { return false };
        let frames = game.system.frames;
        game.system.aim_mouse.as_mut().is_some_and(|mouse| mouse.idol_view_pan(frames, x, y, pressed))
    }

    /// the pointer's look over the Idol View: a grab hand over it, hidden
    /// and held while Orbiting, a held hand while Panning. Starts and ends
    /// the Orbit's hold of the pointer.
    fn idol_pointer_look(&mut self) -> Option<egui::CursorIcon> {
        use zakuro_core::aim_mouse::IdolPointer;
        let look = (!self.pointer_taken(false)).then(|| {
            let game = self.game.as_ref()?;
            game.system.aim_mouse.as_ref()?.idol_view_pointer(game.system.frames)
        }).flatten();
        let window = self.window.as_ref()?;
        let orbiting = look == Some(IdolPointer::Orbit) && self.mouse_down;
        match (orbiting, self.idol_orbit_from) {
            (true, None) => {
                if window.set_cursor_grab(CursorGrabMode::Locked).or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined)).is_ok() {
                    self.idol_orbit_from = Some(self.cursor);
                }
            }
            (false, Some(from)) => {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                let _ = window.set_cursor_position(winit::dpi::PhysicalPosition::new(from.0 as f64, from.1 as f64));
                self.idol_orbit_from = None;
                self.cursor = from;
            }
            _ => {}
        }
        // a confined pointer would stop at the window's edge: keep it put
        if let Some(from) = self.idol_orbit_from {
            let _ = window.set_cursor_position(winit::dpi::PhysicalPosition::new(from.0 as f64, from.1 as f64));
        }
        if !orbiting && look == Some(IdolPointer::Orbit) { self.touch(); }
        match look? {
            IdolPointer::Hover => Some(egui::CursorIcon::Grab),
            IdolPointer::Orbit => Some(egui::CursorIcon::None),
            IdolPointer::Pan => Some(egui::CursorIcon::Grabbing),
        }
    }

    fn tilt(&mut self) {
        // radians a pixel, and the furthest it goes, a quarter turn
        const PER_PIXEL: f32 = 0.01;
        let tilt = match (self.tilting_from, &self.window) {
            (Some((x, y)), Some(window)) => {
                let scale = window.scale_factor() as f32;
                let (dx, dy) = ((self.cursor.0 - x) / scale, (self.cursor.1 - y) / scale);
                let distance = dx.hypot(dy);
                let angle = (distance * PER_PIXEL).min(std::f32::consts::FRAC_PI_2);
                if distance > 0.0 { [dx / distance * angle, dy / distance * angle] } else { [0.0; 2] }
            }
            _ => [0.0; 2],
        };
        self.keyboard.tilt(tilt);
    }

    fn toggle_fullscreen(&mut self) {
        if let Some(window) = &self.window {
            let full = window.fullscreen().is_some();
            if !full {
                self.maximized_before_full_screen = window.is_maximized();
                self.resize_after_full_screen = false;
            }
            window.set_fullscreen((!full).then_some(Fullscreen::Borderless(None)));
            // the layout may have changed meanwhile, full screen kept the window's size thru it
            // a window maximized b4 comes back maximized, resizing it would take it out of that
            if full && self.resize_after_full_screen && !self.maximized_before_full_screen {
                let _ = window.request_inner_size(self.window_size());
            }
        }
    }

    fn apply_volume(&self) {
        if let Some(audio) = &self.audio {
            audio.set_volume(if self.settings.mute { 0.0 } else { self.settings.volume });
        }
    }

    /// whether the running game shows a picture on every refresh of the
    /// display.
    fn high_refresh(&self) -> bool {
        self.game.as_ref().is_some_and(|game| game.system.gpu.interpolates())
    }

    /// the host time now, on the clock the console's frames are timed by.
    fn host_time(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.host_epoch)
    }

    /// reads the display's refresh rate again, after moving to another.
    fn measure_host_step(&mut self) {
        let Some(window) = &self.window else { return };
        self.display_step = monitor_step(window);
        self.host_step = self.settings.high_refresh_cap.step(self.display_step);
        self.next_host = Instant::now();
    }

    /// starts the pictures and the frame pair over, a toggle's say.
    fn reset_host_pace(&mut self) {
        self.next_host = Instant::now();
        self.shown_host = self.older_frame_host;
        self.frame_host = Duration::ZERO;
        self.older_frame_host = Duration::ZERO;
    }

    /// saves the settings, telling the player when they could not be.
    fn save_settings(&mut self) {
        if let Err(error) = self.settings.save() {
            self.menus.message = Some(format!("The settings can't be saved: {error}"));
        }
    }

    /// whether the game running moves by a variable step, Kid Icarus does
    fn variable_step(&self) -> bool {
        self.game.as_ref().is_some_and(|game| game.system.variable_step())
    }

    /// the present mode the Presentation setting asks for: under Auto, what the variable step's frame rate needs, or
    /// the backend's default
    fn present_mode(&self) -> Option<zakuro_gpu::PresentMode> {
        self.settings.presentation.mode().or_else(|| self.variable_step().then(|| self.settings.frame_rate.present_mode()))
    }

    /// presents as present_mode says, after a game starts or stops changed what Auto picks
    fn apply_present_mode(&mut self) {
        let mode = self.present_mode();
        if let Some(backend) = &mut self.backend {
            backend.set_present_mode(mode);
        }
    }

    /// saves the settings and puts to use what can change right away.
    fn apply_settings(&mut self) {
        if !self.settings.developer_tools {
            self.menus.debug_open = false;
            if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                mouse.debug.disable();
            }
        }
        self.save_settings();
        let mode = self.present_mode();
        if let Some(backend) = &mut self.backend {
            backend.set_present_mode(mode);
        }
        self.active = self.settings.for_game(self.program_id());
        if let Some(game) = &mut self.game {
            if game.system.gpu.draws_on_gpu() && game.system.gpu.scale() != self.active.resolution {
                let scale = game.system.set_resolution(self.active.resolution);
                log::info!("resolution changed to {scale}x");
            }
        }
        // a cap change takes effect at once, and the pacer starts over so
        // no picture keeps the old pace
        let host_step = self.settings.high_refresh_cap.step(self.display_step);
        if host_step != self.host_step {
            self.host_step = host_step;
            self.reset_host_pace();
            log::info!("High Refresh Mode cap {}", self.settings.high_refresh_cap.name());
        }
        if self.high_refresh_applied != self.settings.high_refresh_mode {
            self.high_refresh_applied = self.settings.high_refresh_mode;
            self.reset_host_pace();
            if let Some(game) = self.game.as_mut().filter(|game| !game.system.variable_step()) {
                // a fresh pacer and matcher history, so pictures in between
                // never come from before the switch
                let on = game.system.set_interpolation(self.settings.high_refresh_mode);
                log::info!("High Refresh Mode {}", if on { "on" } else { "off" });
            }
        }
        if let Some(game) = &mut self.game {
            // games read the 3D slider every frame
            let slider = self.active.slider_3d();
            if game.system.config.slider_3d != slider {
                game.system.set_slider_3d(slider);
            }
            game.system.gpu.set_target_markers(self.settings.pc.presentation.target_markers);
            if let Some(mouse) = game.system.aim_mouse.as_mut() {
                mouse.flick_to_dash = self.settings.pc.movement.flick_to_dash;
                mouse.modern_aim.enabled = self.settings.pc.aim.modern_aiming;
                mouse.modern_aim.aim_assist = self.settings.pc.aim.aim_assist;
                if !mouse.modern_aim.enabled {
                    mouse.modern_aim.reset();
                }
                show_view(mouse, &self.settings.pc.presentation);
                // Dual Screen Mode switched at once: what the top screen was showing goes back below, or comes up
                if set_screen_mode(mouse, self.settings.dual_screen || self.scripted_layout_fallback) {
                    mouse.clear_menus_top_pointer();
                    log::info!("Dual Screen Mode {}", if self.settings.dual_screen { "on" } else { "off" });
                }
            }
            game.system.config.read_speed = self.active.read_speed.read_speed();
        }
        self.apply_camera();
        self.apply_microphone();
        self.keyboard.set_keys(self.settings.keys.clone());
        self.apply_bindings();
        self.gamepads.set_buttons(self.settings.pad.clone());
        self.prompts_shown = None;
        self.apply_volume();
        self.apply_layout();
    }

    /// Kid Icarus takes its input through its Action Bindings; any other
    /// title through the console's buttons.
    fn apply_bindings(&mut self) {
        let kiu = self.game.as_ref().is_some_and(|game| game.system.aim_mouse.is_some());
        self.keyboard.set_bindings(kiu.then(|| self.settings.pc.bindings.clone()));
    }

    /// gives the running game's cameras what the settings say they see,
    /// when it is not what they have.
    fn apply_camera(&mut self) {
        let wanted = (self.settings.camera, self.settings.camera_picture.clone());
        let Some(game) = &mut self.game else { return };
        if self.camera.as_ref() == Some(&wanted) {
            return;
        }
        game.system.camera = match &wanted {
            (CameraSource::Webcam, _) => Some(Box::new(camera::Webcam::default())),
            (CameraSource::Picture, Some(path)) => match camera::picture(path) {
                Ok(picture) => {
                    log::info!("the cameras see {}", path.display());
                    Some(Box::new(picture))
                }
                Err(error) => {
                    self.menus.message = Some(error);
                    None
                }
            },
            _ => None,
        };
        self.camera = Some(wanted);
    }

    /// gives the running game's mic what the settings say it hears, when it isn't what it has
    fn apply_microphone(&mut self) {
        let wanted = self.settings.microphone;
        let Some(game) = &mut self.game else { return };
        if self.microphone == Some(wanted) {
            return;
        }
        let device = wanted == MicrophoneSource::Computer;
        let mut microphone = microphone::HostMicrophone::new(device, self.blowing.clone());
        // a game already listening goes on listening to the new one
        if game.system.services.mic.is_sampling() {
            zakuro_core::microphone::Microphone::sampling(&mut microphone, true);
        }
        game.system.microphone = Some(Box::new(microphone));
        self.microphone = Some(wanted);
    }

    /// starts or stops blowing into the mic
    fn blow(&mut self, on: bool) {
        if self.blowing.swap(on, std::sync::atomic::Ordering::Relaxed) != on {
            log::debug!("{} into the microphone", if on { "blowing" } else { "no longer blowing" });
        }
    }

    /// puts the screens' arrangement and the window scale to use, sizing the window to them
    fn apply_layout(&mut self) {
        if let Some(backend) = &mut self.backend {
            backend.set_scaling(self.active.filter.screens(), self.active.integer_scale);
            backend.set_stereo(self.active.stereo());
        }
        let scale = if self.options.scale.is_none() { self.active.scale.max(1) } else { self.scale };
        let layout = scripted_screen_arrangement(self.active.layout, self.scripted_layout_fallback);
        if scale != self.scale || layout != self.layout || self.active.orientation != self.orientation || self.active.top_shape != self.top_shape {
            // a window the top screen fits keeps the top screen's width, so another
            // arrangement, Dual Screen Mode's say, leaves a wide one as wide
            let top = if self.active.top_shape == self.top_shape { self.window_top_size() } else { self.active.top_shape.size() };
            self.scale = scale;
            self.layout = layout;
            self.orientation = self.active.orientation;
            self.top_shape = self.active.top_shape;
            if let Some(backend) = &mut self.backend {
                backend.set_layout(self.layout.screens());
                backend.set_second_display(self.layout.second_display());
                backend.set_orientation(self.orientation.screen_orientation());
            }
            // a full screen or maximized window keeps its size, resizing it would take it out of that, full screen fits it on leaving
            match &self.window {
                Some(window) if window.fullscreen().is_some() => self.resize_after_full_screen = true,
                Some(window) if !window.is_maximized() => {
                    let _ = window.request_inner_size(self.window_size_for(top));
                }
                _ => {}
            }
        }
        let top_size = self.top_size();
        if let Some(backend) = &mut self.backend {
            backend.set_top_size(top_size);
        }
    }

    /// Switch the live arrangement and input together when the game changes Screens.
    /// the settings the game's generated menu Rows show: a Row the player
    /// toggled is saved, and otherwise the Rows show what the settings say
    fn sync_row_settings(&mut self) {
        let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) else { return };
        let (mut changed, mut apply) = (false, false);
        if let Some(enabled) = mouse.take_changed_flick_to_dash() {
            if self.settings.pc.movement.flick_to_dash != enabled {
                self.settings.pc.movement.flick_to_dash = enabled;
                changed = true;
            }
        }
        match mouse.take_changed_row_settings() {
            Some(rows) => {
                if self.settings.show_fps != rows.show_fps {
                    self.settings.show_fps = rows.show_fps;
                    changed = true;
                }
                // Motion Control On aims with the gyro always; Off turns
                // it off; Hold to aim shows On and stays until turned Off
                let aim = &mut self.settings.pc.aim;
                use crate::preferences::GyroMode;
                if (aim.gyro != GyroMode::Off) != rows.motion_control {
                    aim.gyro = if rows.motion_control { GyroMode::Always } else { GyroMode::Off };
                    changed = true;
                }
                changed |= settings_registry::receive(&mut self.settings.pc.presentation, &rows);
                changed |= row_settings::receive(&mut self.settings.pc, &rows);
                // the Rows that change the window or the sound put the
                // settings to use as the app's own window does
                if self.settings.mute != rows.mute {
                    self.settings.mute = rows.mute;
                    apply = true;
                }
                if self.settings.dual_screen != rows.dual_screen {
                    self.settings.set_dual_screen(rows.dual_screen);
                    apply = true;
                }
                if self.active.integer_scale != rows.integer_scale {
                    // this game's own Integer Scale, when it has one
                    let own = self.program_id().and_then(|id| self.settings.per_game.get_mut(&settings::game_key(id)));
                    match own.and_then(|own| own.integer_scale.as_mut()) {
                        Some(own) => *own = rows.integer_scale,
                        None => self.settings.integer_scale = rows.integer_scale,
                    }
                    apply = true;
                }
            }
            None => {
                mouse.row_settings.show_fps = self.settings.show_fps;
                mouse.row_settings.motion_control = self.settings.pc.aim.gyro != crate::preferences::GyroMode::Off;
                settings_registry::send(&self.settings.pc.presentation, &mut mouse.row_settings);
                row_settings::send(&self.settings.pc, &mut mouse.row_settings);
                mouse.row_settings.mute = self.settings.mute;
                mouse.row_settings.dual_screen = self.settings.dual_screen;
                mouse.row_settings.integer_scale = self.active.integer_scale;
            }
        }
        if apply {
            self.apply_settings();
        } else if changed {
            self.save_settings();
        }
    }

    /// Solo Pause's Rows of settings with more than two values: takes the
    /// steps the player gave them, saved and in use at once, and shows what
    /// each setting is.
    fn sync_setting_rows(&mut self) {
        use row_settings::Effect;
        let program_id = self.program_id();
        let display_hz = display_hz(self.display_step);
        let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) else { return };
        let mut effect = None;
        for (row, step) in mouse.take_row_steps() {
            effect = effect.max(row_settings::step(row, step, &mut self.settings, program_id, display_hz));
        }
        match effect {
            Some(Effect::Everything) => self.apply_settings(),
            Some(Effect::View) => {
                show_view(mouse, &self.settings.pc.presentation);
                self.save_settings();
            }
            Some(Effect::Saved) => self.save_settings(),
            None => {}
        }
        let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) else { return };
        for row in zakuro_core::aim_mouse::SETTING_ROWS {
            let Some(shown) = row_settings::shown(row, &self.settings, &self.active, display_hz) else { continue };
            mouse.set_row_text(row, &shown.text);
            mouse.set_row_arrows(row, shown.before, shown.after);
        }
    }

    fn sync_scripted_layout(&mut self) {
        let Some(game) = &mut self.game else { return };
        let fallback = zakuro_core::aim_mouse::scripted_layout_fallback(&mut game.system);
        if self.scripted_layout_fallback == fallback { return; }
        self.scripted_layout_fallback = fallback;
        let mouse = game.system.aim_mouse.as_mut().unwrap();
        if set_screen_mode(mouse, self.settings.dual_screen || fallback) {
            mouse.cancel_menu_touch();
            mouse.clear_menus_top_pointer();
            self.mouse_down = false;
            self.keyboard.touch(None);
        }
        self.apply_layout();
    }

    /// the top screen's logical size: the layout editor's
    /// Preview Width while it is open, otherwise the window's
    /// (`window_top_size`). A preview is letterboxed in the window, and the
    /// game, the pointer and the editor's canvas all follow it as they
    /// follow a resize.
    fn top_size(&self) -> TopSize {
        match self.menus.preview_size.filter(|_| self.menus.editor_open && self.options.menu_editor) {
            Some(size) => size,
            None => self.window_top_size(),
        }
    }

    /// the chosen top-screen shape or the size that fits the arrangement.
    fn window_top_size(&self) -> TopSize {
        if self.top_shape != settings::TopShape::Fit {
            return self.top_shape.size();
        }
        let Some(size) = self.window.as_ref().map(|window| window.inner_size()) else { return TopSize::NATIVE };
        let (width, height, _) = self.eye_cursor(size);
        fit_top_size(width, height, self.layout.screens(), self.orientation.screen_orientation())
    }

    /// the window size that fits the screens at the chosen scale
    fn window_size(&self) -> winit::dpi::Size {
        self.window_size_for(self.top_shape.size())
    }

    /// the window size that fits the screens at the chosen scale, the top
    /// one top wide at its height of 240
    fn window_size_for(&self, top: TopSize) -> winit::dpi::Size {
        let (width, height) = self.layout.screens().size(top);
        let (width, height) = match self.orientation.screen_orientation().is_portrait() {
            true => (height, width),
            false => (width, height)
        };
        // scaled by whole numbers, a desktop scaled by 125% say would leave a border,
        // so the window gets whole multiples of the screens' pixels
        if let (true, Some(window)) = (self.active.integer_scale, &self.window) {
            let times = (self.scale as f64 * window.scale_factor()).round().max(1.0) as u32;
            return winit::dpi::PhysicalSize::new(width * times, height * times).into();
        }
        winit::dpi::LogicalSize::new(width * self.scale, height * self.scale).into()
    }

    /// puts games in line to recompile after the ones already there, each getting its turn once the one b4 it is done
    /// choice is the player's answer to the compiler download offer, Ask when there's been none
    fn recompile(&mut self, games: Vec<Wanted>, choice: CompilerChoice) {
        if choice != CompilerChoice::Ask {
            self.compiler_choice = choice;
        }
        for game in games {
            let running = self.jobs.iter().any(|job| job.program_id == game.program_id && !job.stage().finished());
            if !running && !self.waiting.iter().any(|waiting| waiting.program_id == game.program_id) {
                self.waiting.push(game);
            }
        }
        self.next_recompile();
    }

    /// starts the game next in line, when none is recompiling
    fn next_recompile(&mut self) {
        if self.waiting.is_empty() {
            self.compiler_choice = CompilerChoice::Ask;
            return;
        }
        if self.jobs.iter().any(|job| !job.stage().finished()) {
            return;
        }
        let result = match self.compiler_check.as_ref() {
            Some(check) if check.is_finished() => self.compiler_check.take().unwrap().join()
                .unwrap_or_else(|_| Err("The compiler check stopped unexpectedly.".to_owned())),
            Some(_) => return,
            None => {
                let data_dir = self.data_dir.clone();
                match std::thread::Builder::new().name("compiler-check".into()).spawn(move || {
                    compiler::find(compiler::tools_dir(data_dir.as_deref()).as_deref())
                }) {
                    Ok(check) => {
                        self.compiler_check = Some(check);
                        return;
                    }
                    Err(error) => Err(format!("Could not start the compiler check: {error}.")),
                }
            }
        };
        // the answer stands for the whole line, so it's asked once
        let toolchain = match (result, self.compiler_choice) {
            (Ok(compiler::Found::Use(compiler)), _) => Toolchain::Ready(compiler),
            (Ok(compiler::Found::Offer { tools, .. }), CompilerChoice::Download) => Toolchain::Download(tools),
            (Ok(compiler::Found::Offer { instead: Some((compiler, _)), .. }), CompilerChoice::Keep) => Toolchain::Ready(compiler),
            (Ok(compiler::Found::Offer { instead, .. }), _) => {
                let instead = instead.map(|(_, name)| name);
                self.menus.compiler_offer = Some((std::mem::take(&mut self.waiting), instead));
                return;
            }
            (Err(error), _) => {
                self.menus.message = Some(error);
                self.waiting.clear();
                return;
            }
        };
        let wanted = self.waiting.remove(0);
        self.jobs.retain(|job| job.program_id != wanted.program_id);
        let playing = self.game.is_some();
        match self.library.games.iter().find(|game| game.path == wanted.path) {
            Some(game) => {
                let update = game.update.as_ref().map(|update| update.path.as_path());
                self.jobs.push(Job::start(&game.path, update, game.program_id, &game.name, self.data_dir.as_deref(), toolchain, playing));
            }
            // the remembered dump, w/ the update next to it
            None => {
                let update = library::addons_beside(&wanted.path).and_then(|(update, _, _)| update).map(|update| update.path);
                self.jobs.push(Job::start(&wanted.path, update.as_deref(), wanted.program_id, "Kid Icarus: Uprising", self.data_dir.as_deref(), toolchain, playing));
            }
        }
    }

    /// tells about recompiles as they finish, and starts the next
    fn poll_jobs(&mut self) {
        let mut finished = Vec::new();
        for job in &mut self.jobs {
            job.set_playing(self.game.is_some());
            if !job.announced && job.stage().finished() {
                job.announced = true;
                finished.push((job.program_id, job.name.clone(), job.stage()));
            }
        }
        for (program_id, name, stage) in finished {
            match &stage {
                Stage::Done => {
                    self.library.recompiled(program_id);
                    // a game told to run on the interpreter stays on it
                    let playing = self.game.as_ref().is_some_and(|game| {
                        game.system.config.find_recompiled && game.system.title.as_ref().is_some_and(|title| title.program_id() == program_id)
                    });
                    let installed = zakuro_core::recompiled::installed(program_id);
                    if let (true, Some(game), Some(path)) = (playing, self.game.as_mut(), installed) {
                        // from here on the game runs on the new code, no reset needed
                        let swapped = zakuro_core::loader::swap_recompiled(&mut game.system, &path).and_then(|()| {
                            // the new code has to stop where mouse aiming
                            // does too, or its hooks, the reticle's among
                            // them, go quiet until a reset
                            match game.system.aim_mouse.is_none() || interpret_aim_stops(&mut game.system) {
                                true => Ok(()),
                                false => Err("it lacks a function mouse aiming stops in".to_owned()),
                            }
                        });
                        match swapped {
                            Ok(()) => self.menus.toast = Some(("Recompiled, now running the new code".to_owned(), Instant::now())),
                            Err(error) => {
                                log::warn!("could not switch {name} to its new code, {error}");
                                self.menus.message = Some(format!("{name} is recompiled. Reset it from the menu, Esc, to run it on the new code."));
                            }
                        }
                    }
                }
                // others can fail b4 anyone reads this, in a long line; the Setup Screen says it for the dump when it shows
                Stage::Failed(error) if error != "cancelled" && (self.game.is_some() || self.menus.setup.program_id != Some(program_id)) => {
                    let failed = format!("Recompiling {name} failed, {error}");
                    self.menus.message = Some(self.menus.message.take().map_or(failed.clone(), |earlier| format!("{earlier}\n\n{failed}")));
                }
                _ => {}
            }
            if self.menus.setup.program_id == Some(program_id) {
                self.check_dump();
                let boot = std::mem::take(&mut self.boot_when_built);
                if boot && stage == Stage::Done && self.game.is_none() {
                    self.boot_when_set_up();
                }
            }
        }
        self.next_recompile();
    }

    /// writes a Scripted Menu layer's textures into the running game's
    /// texture pack folder at 4x and opens them, to be painted over at a
    /// higher resolution; one the pack has already (maybe painted over) is
    /// opened as it is. They are watched, and reloaded once changed.
    fn open_layer_textures(&mut self, index: usize) {
        let Some(game) = self.game.as_mut() else { return };
        let (Some(data_dir), Some(program_id)) = (self.data_dir.as_ref(), game.system.title.as_ref().map(|title| title.program_id())) else {
            self.menus.message = Some("Opening a texture needs a data folder and a running game.".to_owned());
            return;
        };
        let textures = match zakuro_core::aim_mouse::layer_textures(&mut game.system, index) {
            Ok(textures) => textures,
            Err(error) => {
                self.menus.message = Some(format!("No texture to open: {error}."));
                return;
            }
        };
        let pack = zakuro_core::mods::textures(data_dir, program_id);
        let upright = zakuro_gpu::pack::upright(&pack);
        if self.texture_watch.pack != pack {
            self.texture_watch = TextureWatch { pack: pack.clone(), ..TextureWatch::default() };
        }
        let (mut files, mut errors, mut written) = (Vec::new(), Vec::new(), 0);
        for texture in &textures {
            let Some(name) = zakuro_gpu::pack::export_name(&texture.data, texture.format, texture.width, texture.height) else { continue };
            let path = match find_named(&pack, &name, 8) {
                Some(path) => path,
                None => match zakuro_gpu::pack::export(&pack.join(EDITED_TEXTURES).join(&texture.model), &texture.data, texture.format, texture.width, texture.height, 4, upright) {
                    Ok(path) => {
                        written += 1;
                        path
                    }
                    Err(error) => {
                        errors.push(format!("{name}: {error}"));
                        continue;
                    }
                },
            };
            if !files.contains(&path) { files.push(path); }
        }
        for path in &files {
            if !self.texture_watch.files.iter().any(|(watched, _)| watched == path) {
                let modified = std::fs::metadata(path).and_then(|metadata| metadata.modified()).ok();
                self.texture_watch.files.push((path.clone(), modified));
            }
        }
        if files.len() > OPENED_TEXTURES {
            let folders: Vec<&Path> = files.iter().filter_map(|path| path.parent()).fold(Vec::new(), |mut folders, folder| {
                if !folders.contains(&folder) { folders.push(folder); }
                folders
            });
            folders.into_iter().take(OPENED_TEXTURES).for_each(show_folder);
        } else {
            files.iter().for_each(|path| show_folder(path));
        }
        let shown = game.system.config.texture_packs && game.system.gpu.draws_on_gpu();
        let mut lines = vec![match (files.len(), written) {
            (0, _) => "No texture was written.".to_owned(),
            (1, 1) => format!("Wrote and opened {}.", files[0].display()),
            (1, _) => format!("Opened {}, already in the texture pack.", files[0].display()),
            (count, _) if count > OPENED_TEXTURES => format!("This layer draws {count} textures ({written} new); their folder is open."),
            (count, _) => format!("Opened {count} textures ({written} new)."),
        }];
        if !files.is_empty() {
            lines.push(if shown {
                "Export over a file at any size and the game shows it in a second.".to_owned()
            } else {
                "The game shows texture pack pictures only with texture packs on and the 3D drawn on the GPU.".to_owned()
            });
        }
        lines.extend(errors);
        self.menus.message = Some(lines.join("\n"));
    }

    /// reads the texture pack again once a picture the menu editor opened
    /// changed and then stayed put for a check, so a half-written export is
    /// not read.
    fn watch_textures(&mut self) {
        let watch = &mut self.texture_watch;
        if watch.files.is_empty() || watch.checked.is_some_and(|checked| checked.elapsed() < Duration::from_millis(500)) { return; }
        watch.checked = Some(Instant::now());
        let mut changed = false;
        for (path, seen) in &mut watch.files {
            let modified = std::fs::metadata(&*path).and_then(|metadata| metadata.modified()).ok();
            if modified != *seen {
                *seen = modified;
                changed = true;
            }
        }
        if changed {
            watch.changed = true;
            return;
        }
        if !std::mem::take(&mut watch.changed) { return; }
        self.reload_textures();
    }

    fn reload_textures(&mut self) {
        let Some(game) = self.game.as_mut() else { return };
        if !game.system.config.texture_packs { return; }
        let Some(program_id) = game.system.title.as_ref().map(|title| title.program_id()) else { return };
        // the edited pack, with every enabled mod's, in the Load Order
        let dirs = self.data_dir.as_deref().map(|data_dir| zakuro_core::mods::texture_packs(data_dir, program_id)).unwrap_or_default();
        let pack = zakuro_gpu::pack::Pack::stack(&dirs).map(std::sync::Arc::new);
        if game.system.gpu.set_texture_pack(pack) {
            self.menus.toast = Some(("Texture pack reloaded".to_owned(), Instant::now()));
        }
    }

    fn act(&mut self, action: Action, event_loop: &ActiveEventLoop) {
        match action {
            Action::CheckWidths => {
                self.menus.width_problems = self.game.as_ref().and_then(|game| game.system.aim_mouse.as_ref())
                    .and_then(|mouse| mouse.editor_check_widths()).map(|mut problems| {
                        problems.retain_mut(|problem| {
                            problem.widths[0] = problem.widths[0].max(400.0);
                            problem.widths[1] >= problem.widths[0]
                        });
                        problems
                    });
            }
            Action::SaveLayout => {
                let (layers, pause, dialog, cauldron, loading, navigation, hidden, orders) = match self.game.as_ref().and_then(|game| game.system.aim_mouse.as_ref()) {
                    Some(mouse) => (mouse.editor_overrides(), mouse.pause_rules(), mouse.dialog_rules(), mouse.cauldron_rules(), mouse.loading_rules(), mouse.editor_navigation(), mouse.editor_hidden_layers(), mouse.editor_orders()),
                    None => (self.layout_overrides.clone(), self.pause_rules, self.dialog_rules, self.cauldron_rules, self.loading_rules, self.navigation.clone(), self.hidden.clone(), self.orders.clone()),
                };
                let scripted = layout_file::Scripted {
                    overrides: layers.clone(),
                    hidden: hidden.clone(),
                    orders: orders.clone(),
                    navigation: navigation.clone(),
                    folders: self.menus.editor_folders.clone(),
                    names: self.menus.editor_names.clone(),
                    margins: self.menus.editor_margins.clone(),
                    parents: self.layout_parents.clone(),
                };
                let written = save_layout(&self.data_dir, pause, dialog, cauldron, loading, &scripted, &self.layout_missing);
                let path = layout_path(&self.data_dir);
                self.menus.message = Some(match written {
                    Ok(path) => {
                        self.layout_overrides = layers;
                        self.pause_rules = pause;
                        self.dialog_rules = dialog;
                        self.cauldron_rules = cauldron;
                        self.loading_rules = loading;
                        self.navigation = navigation;
                        self.hidden = hidden;
                        self.orders = orders;
                        format!("Saved the layout to {}", path.display())
                    }
                    Err(error) => format!("Could not save {}: {error}", path.display()),
                });
            }
            Action::EditorOpenTexture(index) => self.open_layer_textures(index),
            Action::EditorNavigationLink(from, direction, to) => {
                if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                    mouse.set_editor_navigation_link(from, direction, to);
                    self.navigation = mouse.editor_navigation();
                }
            }
            Action::EditorLayer(index, to) => {
                let overrides = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()).map(|mouse| {
                    mouse.set_editor_layer(index, to);
                    self.pause_rules = mouse.pause_rules();
                    self.cauldron_rules = mouse.cauldron_rules();
                    self.loading_rules = mouse.loading_rules();
                    self.dialog_rules = mouse.dialog_rules();
                    mouse.editor_overrides()
                });
                if let Some(overrides) = overrides {
                    self.layout_overrides = overrides;
                }
            }
            Action::EditorLayerRule(index, rule) => {
                if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                    mouse.set_editor_layer_rule(index, rule);
                    self.pause_rules = mouse.pause_rules();
                    self.cauldron_rules = mouse.cauldron_rules();
                    self.loading_rules = mouse.loading_rules();
                    self.dialog_rules = mouse.dialog_rules();
                    self.layout_overrides = mouse.editor_overrides();
                    self.layout_parents = mouse.editor_parents();
                }
            }
            Action::EditorLayerParent(index, board) => {
                if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                    mouse.set_editor_layer_parent(index, board);
                    self.layout_overrides = mouse.editor_overrides();
                    self.layout_parents = mouse.editor_parents();
                }
            }
            Action::EditorLayerVisible(index, visible) => {
                if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                    mouse.set_editor_layer_visible(index, visible);
                    self.pause_rules = mouse.pause_rules();
                    self.cauldron_rules = mouse.cauldron_rules();
                    self.loading_rules = mouse.loading_rules();
                    self.dialog_rules = mouse.dialog_rules();
                    self.hidden = mouse.editor_hidden_layers();
                }
            }
            Action::EditorLayerOrder(order) => {
                if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                    mouse.set_editor_layer_order(order);
                    self.orders = mouse.editor_orders();
                }
            }
            Action::Play(path) => {
                if let Err(error) = self.play(&path) {
                    self.menus.message = Some(error);
                }
            }
            Action::MoveData => self.move_data(),
            Action::CancelMoveData => {
                if let Some(menus::MoveData { state: menus::MoveState::Moving(progress), .. }) = &self.menus.move_data {
                    progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Action::StartFresh => {
                log::info!("starting fresh, the system's folders stay as they are");
                self.menus.move_data = None;
                self.save_settings();
            }
            Action::ChooseDump => {
                let picked = rfd::FileDialog::new()
                    .set_title("Your Kid Icarus: Uprising dump")
                    .add_filter("3DS games", &library::GAME_FILES)
                    .pick_file();
                if let Some(path) = picked {
                    self.choose_dump(path, true);
                }
            }
            Action::ChooseLanguageDump(program_id) => self.choose_language_dump(program_id),
            Action::FinishChoices => self.finish_choices(),
            Action::SkipChoices => self.skip_choices(),
            Action::AskGraphics => self.ask_graphics(),
            Action::SetGraphics(graphics) => self.set_graphics(graphics),
            Action::GetGraphics => self.get_graphics(),
            Action::CancelGraphics => self.cancel_graphics(),
            Action::ExportAndroid => {
                if self.android_export.as_ref().is_some_and(|job| !job.stage().finished()) {
                    return;
                }
                let Some(rom) = self.settings.dump.clone() else {
                    self.menus.message = Some("Choose your Kid Icarus: Uprising dump first.".to_owned());
                    return;
                };
                let stem = rom
                    .file_stem()
                    .map_or_else(|| "UprisingHack".to_owned(), |s| s.to_string_lossy().into_owned());
                let picked = rfd::FileDialog::new()
                    .set_title("Save Android ARM64 library (.so)")
                    .add_filter("Android shared library", &["so"])
                    .set_file_name(format!("{stem}-android-arm64.so"))
                    .save_file();
                if let Some(output) = picked {
                    self.android_export = Some(recompile::AndroidExportJob::start(
                        rom,
                        output,
                        self.data_dir.clone(),
                    ));
                }
            }
            Action::CancelAndroidExport => {
                if let Some(job) = &self.android_export {
                    job.cancel();
                }
            }
            Action::CloseAndroidExport => {
                self.android_export = None;
            }
            Action::Recompile(games) => self.recompile(games, CompilerChoice::Ask),
            Action::DownloadCompiler(games) => self.recompile(games, CompilerChoice::Download),
            Action::KeepCompiler(games) => self.recompile(games, CompilerChoice::Keep),
            Action::ManageSaves(program_id) => {
                let Some(data_dir) = &self.data_dir else {
                    self.menus.message = Some("Save management needs a data folder.".to_owned());
                    return;
                };
                let save_dir = save_transfer::save_dir(data_dir, program_id);
                let backups_dir = save_transfer::backups_dir(data_dir, program_id);
                let backups = save_transfer::list_backups(&backups_dir).unwrap_or_default();
                self.menus.save_manager = Some(menus::SaveManager {
                    program_id,
                    save_dir,
                    backups_dir,
                    backups,
                    pending_source: None,
                    pending_preview: None,
                    status: None,
                });
            }
            Action::SavePickImportFolder(program_id) => {
                let Some(folder) = rfd::FileDialog::new().set_title("Choose a save folder to import").pick_folder() else { return };
                self.preview_save_import(program_id, save_transfer::SaveSource::folder(folder));
            }
            Action::SavePickImportFiles(program_id) => {
                let Some(files) = rfd::FileDialog::new().set_title("Choose save file(s) to import").pick_files() else { return };
                self.preview_save_import(program_id, save_transfer::SaveSource::files(files));
            }
            Action::SavePickImportZip(program_id) => {
                let Some(zip_path) = rfd::FileDialog::new()
                    .set_title("Choose a save ZIP archive to import")
                    .add_filter("ZIP archives", &["zip"])
                    .pick_file()
                else {
                    return;
                };
                match self.load_zip_save_entries(&zip_path) {
                    Ok(entries) => self.preview_save_import(program_id, save_transfer::SaveSource::entries(entries)),
                    Err(error) => {
                        if let Some(manager) = self.menus.save_manager.as_mut().filter(|m| m.program_id == program_id) {
                            manager.status = Some(format!("Could not read save ZIP: {error}"));
                        }
                    }
                }
            }
            Action::ImportLanguages => {
                if self.importing_languages.is_some() {
                    return;
                }
                let Some(data_dir) = self.data_dir.clone() else {
                    self.menus.message = Some("Languages need a data folder.".to_owned());
                    return;
                };
                let Some(source) = rfd::FileDialog::new()
                    .set_title("Choose a European or Japanese Kid Icarus: Uprising dump")
                    .add_filter("3DS games", &library::GAME_FILES)
                    .pick_file()
                else {
                    return;
                };
                self.menus.languages.importing = true;
                self.importing_languages = Some(std::thread::spawn(move || language_pack::import(&source, &data_dir)));
            }
            Action::VoicePackPickZip => {
                let Some(zip_path) = rfd::FileDialog::new()
                    .set_title("Choose a voice pack ZIP archive")
                    .add_filter("ZIP archives", &["zip"])
                    .pick_file()
                else {
                    return;
                };
                self.install_voice_pack_from(&zip_path);
            }
            Action::VoicePackPickFolder => {
                let Some(folder) = rfd::FileDialog::new().set_title("Choose a voice pack folder").pick_folder() else { return };
                self.install_voice_pack_from(&folder);
            }
            Action::VoicePackRemove(name) => {
                let Some(data_dir) = &self.data_dir else { return };
                match voice_pack::remove_pack(data_dir, &name) {
                    Ok(()) => {
                        if self.settings.voice_pack.pack_name() == Some(name.as_str()) {
                            self.settings.voice_pack = voice_pack::VoiceSelection::Original;
                            self.save_settings();
                        }
                        self.refresh_voice_packs();
                        self.menus.toast = Some((format!("Removed voice pack {name}"), Instant::now()));
                    }
                    Err(error) => self.menus.message = Some(format!("Could not remove voice pack: {error}")),
                }
            }
            Action::CheckForUpdates => {
                if self.menus.update_checking {
                    return;
                }
                let channel = self.settings.update_channel;
                let Some(target) = updater::PlatformTarget::current() else {
                    self.menus.update_status = Some("Automatic update checks are not supported on this platform.".into());
                    return;
                };
                self.menus.update_checking = true;
                self.menus.update_status = Some("Checking for updates…".into());
                self.menus.update_notes = None;
                let (tx, rx) = std::sync::mpsc::channel();
                self.update_check = Some(rx);
                std::thread::spawn(move || {
                    let source = updater::GitHubReleaseSource::default();
                    let _ = tx.send(updater::discover_release(&source, channel, target, env!("CARGO_PKG_VERSION")));
                });
            }
            Action::RollbackUpdate => {
                match updater::InstallPaths::for_current_exe(self.data_dir.clone())
                    .and_then(|paths| updater::rollback(&paths, &updater::InstallManagement::detect()))
                {
                    Ok(report) => {
                        self.menus.update_can_rollback = false;
                        self.menus.update_status = Some(format!("Rolled back update ({}). Restart to use the restored build.", report.restored_path.display()));
                    }
                    Err(error) => {
                        self.menus.update_status = Some(format!("Rollback failed: {error}"));
                    }
                }
            }
            Action::SaveConfirmImport(program_id) => {
                let is_playing = self.game.is_some();
                let Some(manager) = self.menus.save_manager.as_mut().filter(|m| m.program_id == program_id) else { return };
                let Some(source) = manager.pending_source.clone() else { return };
                match save_transfer::import_saves(&source, &manager.save_dir, &manager.backups_dir, is_playing, None) {
                    Ok(report) => {
                        manager.pending_source = None;
                        manager.pending_preview = None;
                        manager.backups = save_transfer::list_backups(&manager.backups_dir).unwrap_or_default();
                        let backed = report.backup_created.as_ref().map(|p| format!(" (backup: {})", p.file_name().and_then(|n| n.to_str()).unwrap_or("saved"))).unwrap_or_default();
                        manager.status = Some(format!("Imported {} file(s) ({} B){backed}.", report.files_imported, report.total_bytes));
                    }
                    Err(error) => {
                        manager.status = Some(format!("Import failed: {error}"));
                    }
                }
            }
            Action::SaveExport(program_id) => {
                let Some(manager) = self.menus.save_manager.as_mut().filter(|m| m.program_id == program_id) else { return };
                let Some(dest) = rfd::FileDialog::new().set_title("Choose where to export saves").pick_folder() else { return };
                match save_transfer::export_saves(&manager.save_dir, &dest) {
                    Ok(report) => {
                        manager.status = Some(format!("Exported {} file(s) ({} B) to {}.", report.files_exported, report.total_bytes, report.destination.display()));
                    }
                    Err(error) => {
                        manager.status = Some(format!("Export failed: {error}"));
                    }
                }
            }
            Action::SaveRestoreBackup(program_id, backup_path) => {
                let is_playing = self.game.is_some();
                let Some(manager) = self.menus.save_manager.as_mut().filter(|m| m.program_id == program_id) else { return };
                match save_transfer::restore_backup(&backup_path, &manager.save_dir, is_playing) {
                    Ok(report) => {
                        manager.status = Some(format!("Restored {} file(s) ({} B).", report.files_restored, report.total_bytes));
                    }
                    Err(error) => {
                        manager.status = Some(format!("Restore failed: {error}"));
                    }
                }
            }
            Action::RunningMods => {
                if let (Some(game), Some(program_id)) = (&self.game, self.program_id()) {
                    let wanted = recompile::Wanted { program_id, path: game.path.clone() };
                    self.act(Action::Mods(wanted), event_loop);
                }
            }
            Action::RefreshModTextures(id) => {
                if self.program_id() == Some(id) {
                    self.reload_textures();
                }
            }
            Action::Mods(wanted) => {
                let Some(data_dir) = &self.data_dir else {
                    self.menus.message = Some("Mods need a data folder.".to_owned());
                    return;
                };
                let name = self.library.games.iter().find(|game| game.program_id == wanted.program_id).map_or_else(|| format!("{:016X}", wanted.program_id), |game| game.name.clone());
                let mods = zakuro_core::mods::list(data_dir, wanted.program_id);
                // a refresh keeps what the open list knew changed the code, so a recompile is still asked for
                let code_at_open = self.menus.mod_list.as_ref().filter(|list| list.wanted.program_id == wanted.program_id).map(|list| list.code_at_open.clone());
                let gather_name = zakuro_core::mods::loose_name(data_dir, wanted.program_id);
                let mut list = menus::ModList::new(wanted, name, mods, data_dir);
                list.gather_name = gather_name;
                if let Some(code_at_open) = code_at_open {
                    list.code_at_open = code_at_open;
                }
                self.menus.mod_list = Some(list);
            }
            Action::SaveMods(program_id, mods) => {
                let Some(data_dir) = &self.data_dir else { return };
                if let Err(error) = zakuro_core::mods::save(data_dir, program_id, &mods) {
                    self.menus.message = Some(format!("The Load Order can't be kept: {error}"));
                }
                if let Some(list) = self.menus.mod_list.as_mut().filter(|list| list.wanted.program_id == program_id) {
                    list.conflicts = zakuro_core::mods::conflicts(&mods);
                }
                let modded = zakuro_core::mods::present(data_dir, program_id);
                for game in self.library.games.iter_mut().filter(|game| game.program_id == program_id) {
                    game.modded = modded;
                }
                if self.program_id() == Some(program_id) {
                    self.reload_textures();
                }
                self.read_menu_art();
            }
            Action::GatherLoose(wanted, name) => {
                let Some(data_dir) = &self.data_dir else { return };
                match zakuro_core::mods::gather_loose(data_dir, wanted.program_id, &name) {
                    // the code is the same, only where it comes from moved, so the list doesn't take the new name for a change
                    Ok(()) => {
                        if let Some(list) = self.menus.mod_list.as_mut() {
                            for known in list.code_at_open.iter_mut().filter(|known| *known == zakuro_core::mods::LOOSE) {
                                known.clone_from(&name);
                            }
                        }
                        self.act(Action::Mods(wanted), event_loop);
                    }
                    Err(error) => self.menus.message = Some(format!("The loose files can't be moved: {error}")),
                }
            }
            Action::ModsFolder(program_id) => {
                if let Some(data_dir) = &self.data_dir {
                    let folder = zakuro_core::mods::dir(data_dir, program_id);
                    // each Mod gets a folder of its own, so none are made for loose files
                    match std::fs::create_dir_all(&folder) {
                        Ok(()) => show_folder(&folder),
                        Err(error) => self.menus.message = Some(format!("The mods folder can't be made: {error}")),
                    }
                }
            }
            Action::ImportModPickZip(wanted) => {
                let picked = rfd::FileDialog::new()
                    .set_title("Choose a Mod ZIP archive")
                    .add_filter("ZIP archives", &["zip"])
                    .pick_file();
                if let Some(path) = picked {
                    self.preview_mod_import(&wanted, &path);
                }
            }
            Action::ImportModPickFolder(wanted) => {
                if let Some(path) = rfd::FileDialog::new().set_title("Choose a Mod folder").pick_folder() {
                    self.preview_mod_import(&wanted, &path);
                }
            }
            Action::ConfirmModImport(wanted, preview, choice) => {
                let Some(data_dir) = self.data_dir.clone() else {
                    self.menus.message = Some("Mods need a data folder.".to_owned());
                    return;
                };
                match mod_import::install_mod(&preview, &choice, &data_dir, wanted.program_id) {
                    Ok(report) => {
                        self.act(Action::Mods(wanted.clone()), event_loop);
                        let modded = zakuro_core::mods::present(&data_dir, wanted.program_id);
                        self.menus.art.stale();
                        self.read_menu_art();
                        for game in self.library.games.iter_mut().filter(|game| game.program_id == wanted.program_id) {
                            game.modded = modded;
                        }
                        if report.reload_textures {
                            if let Some(game) = &mut self.game {
                                if game.system.title.as_ref().map(|t| t.program_id()) == Some(wanted.program_id)
                                    && game.system.config.texture_packs
                                {
                                    let dirs = zakuro_core::mods::texture_packs(&data_dir, wanted.program_id);
                                    let pack = zakuro_gpu::pack::Pack::stack(&dirs).map(std::sync::Arc::new);
                                    if game.system.gpu.set_texture_pack(pack) {
                                        self.menus.toast = Some((format!("Imported {} — texture pack reloaded", report.mod_name), Instant::now()));
                                        return;
                                    }
                                }
                            }
                        }
                        self.menus.toast = Some((format!("Imported {}", report.mod_name), Instant::now()));
                    }
                    Err(error) => {
                        self.menus.message = Some(format!("Could not import Mod: {error}"));
                    }
                }
            }
            Action::CancelRecompile(program_id) => {
                self.waiting.retain(|waiting| waiting.program_id != program_id);
                for job in self.jobs.iter().filter(|job| job.program_id == program_id) {
                    job.cancel();
                }
            }
            Action::CancelWaiting => self.waiting.clear(),
            Action::ChooseFolder => {
                if let Some(folder) = rfd::FileDialog::new().set_title("Where your games are").pick_folder() {
                    self.settings.games = Some(folder.clone());
                    self.save_settings();
                    self.library.scan(&folder);
                }
            }
            Action::SaveState => self.save_state(),
            Action::LoadState => self.load_state(),
            Action::HostRoom => self.host_room(),
            Action::JoinRoom => {
                let address = self.settings.room_address.clone();
                self.join_room(&address);
            }
            Action::LeaveRoom => self.leave_room(),
            Action::DlpJoin(index) => self.join_download_play(index),
            Action::DlpLeave => {
                if let Some(guest) = &mut self.dlp_guest {
                    guest.leave();
                }
                self.dlp_own = None;
            }
            Action::ChooseCameraPicture => {
                let picked = rfd::FileDialog::new()
                    .set_title("A picture for the cameras")
                    .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp"])
                    .pick_file();
                if let Some(file) = picked {
                    self.settings.camera = CameraSource::Picture;
                    self.settings.camera_picture = Some(file);
                    self.apply_settings();
                }
            }
            Action::ChooseBackground => {
                let picked = rfd::FileDialog::new()
                    .set_title("A picture for the library")
                    .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp"])
                    .pick_file();
                if let Some(file) = picked {
                    self.settings.background = Some(file);
                    self.save_settings();
                }
            }
            Action::Rescan => {
                if let Some(folder) = self.settings.games.clone() {
                    self.library.scan(&folder);
                }
            }
            Action::Resume => {
                self.menus.menu_open = false;
                self.keyboard.release();
            }
            Action::Reset => {
                if let Some(path) = self.game.as_ref().map(|game| game.path.clone()) {
                    if let Err(error) = self.play(&path) {
                        self.menus.message = Some(error);
                    }
                }
            }
            Action::GameOptions => {
                self.menus.close_over_game();
                self.keyboard.release();
                if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                    mouse.open_game_options();
                }
            }
            Action::Library => self.back_to_library(),
            Action::Fullscreen => self.toggle_fullscreen(),
            Action::CopyReport => {
                if let (Some(game), Some(gui)) = (&self.game, &self.gui) {
                    gui.ctx.copy_text(report::text(&game.name, &game.system));
                    self.menus.message = Some("The game's details and the end of the log are copied. Paste them in your report and fill in what happens.".into());
                }
            }
            Action::Cheat(index, on) => {
                let Some(game) = &mut self.game else { return };
                let program_id = game.system.title.as_ref().map_or(0, |title| title.program_id());
                let Some(cheat) = game.system.cheats.get_mut(index) else { return };
                cheat.enabled = on;
                log::info!("{} {} {}", if cheat.builtin { "enhancement" } else { "cheat" }, cheat.name, if on { "on" } else { "off" });
                if cheat.builtin {
                    // an enhancement stays on for the game in the settings
                    let names = self.settings.enhancements.entry(format!("{program_id:016X}")).or_default();
                    names.retain(|name| *name != cheat.name);
                    if on {
                        names.push(cheat.name.clone());
                    }
                    self.save_settings();
                } else {
                    self.save_cheats();
                }
            }
            Action::AddCheat(name, code) => {
                let lines: Vec<String> = code.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect();
                if lines.iter().any(|line| !zakuro_core::cheats::is_code(line)) {
                    self.menus.message = Some("Some of those lines aren't codes like 00000000 00000000, the cheat skips them.".into());
                }
                if let Some(game) = &mut self.game {
                    let name = match name.trim() {
                        "" => format!("Cheat {}", game.system.cheats.len() + 1),
                        name => name.to_owned(),
                    };
                    let mut cheat = zakuro_core::cheats::Cheat::new(&name, lines, Vec::new());
                    cheat.enabled = true;
                    game.system.cheats.push(cheat);
                }
                self.save_cheats();
            }
            Action::DebugInvincible(on) | Action::DebugFullHealth(on) => {
                let invincible = matches!(action, Action::DebugInvincible(_));
                if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                    if invincible {
                        mouse.debug.invincible = on;
                    } else {
                        mouse.debug.full_health = on;
                    }
                    log::info!("debug {} {}", if invincible { "invincible" } else { "full health" }, if on { "on" } else { "off" });
                }
            }
            Action::DebugPause(paused) => {
                self.paused = paused;
                if !paused {
                    self.frame_steps = 0;
                }
            }
            Action::DebugStepFrames(count) => {
                self.paused = true;
                self.frame_steps = self.frame_steps.saturating_add(count);
            }
            Action::DebugHearts(hearts) => {
                if let Some(game) = &mut self.game {
                    zakuro_core::aim_mouse::debug_tool::set_total_hearts(&mut game.system, hearts);
                    log::info!("debug hearts set to {hearts}");
                }
            }
            Action::DebugCauldronChapter(chapter) => {
                if let Some(game) = &mut self.game {
                    zakuro_core::aim_mouse::debug_tool::set_cauldron_chapter(&mut game.system, chapter);
                }
            }
            Action::DebugWarp(stage) => {
                if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                    mouse.debug.warp(stage);
                }
            }
            Action::Native(on) => {
                self.settings.native_preview = on;
                self.native_failure = None;
                self.save_settings();
            }
            Action::NativeOnly(only) => {
                self.settings.native_only = only;
                if let Some(native) = &mut self.native {
                    native.set_only(only);
                }
                self.save_settings();
            }
            Action::NativeQuality(quality) => {
                quality.apply(&mut self.settings);
                if let Some(native) = &mut self.native {
                    native.set_anisotropy(quality.filtering);
                    native.set_antialiasing(quality.samples);
                    native.set_ao(quality.ao);
                    native.set_shadows(quality.shadows);
                    native.set_rt_reflections(quality.reflections);
                }
                self.save_settings();
            }
            Action::NativeAnisotropy(af) => {
                self.settings.native_anisotropy = af;
                if let Some(native) = &mut self.native {
                    native.set_anisotropy(af);
                }
                self.save_settings();
            }
            Action::NativeLodBias(bias) => {
                self.settings.native_lod_bias = bias;
                if let Some(native) = &mut self.native {
                    native.set_lod_bias(bias);
                }
                self.save_settings();
            }
            Action::NativeAo(ao) => {
                self.settings.native_ao = ao;
                if let Some(native) = &mut self.native {
                    native.set_ao(ao);
                }
                self.save_settings();
            }
            Action::NativeAntialiasing(samples) => {
                self.settings.native_antialiasing = samples;
                if let Some(native) = &mut self.native {
                    native.set_antialiasing(samples);
                }
                self.save_settings();
            }
            Action::NativeShadows(res) => {
                self.settings.native_shadows = res;
                if let Some(native) = &mut self.native {
                    native.set_shadows(res);
                }
                self.save_settings();
            }
            Action::NativeRtReflections(strength) => {
                self.settings.native_rt_reflections = strength;
                if let Some(native) = &mut self.native {
                    native.set_rt_reflections(strength);
                }
                self.save_settings();
            }
            Action::NativeMotionBlur(enabled) => {
                self.settings.native_motion_blur = enabled;
                if let Some(native) = &mut self.native {
                    native.set_motion_blur(enabled);
                }
                self.save_settings();
            }
            Action::NativeUpscaling(mode) => {
                self.settings.native_upscaling = mode;
                if let Some(native) = &mut self.native {
                    native.set_upscaling(mode);
                }
                self.save_settings();
            }
            Action::NativeChromaticAberration(enabled) => {
                self.settings.native_chromatic_aberration = enabled;
                if let Some(native) = &mut self.native {
                    native.set_chromatic_aberration(enabled);
                }
                self.save_settings();
            }
            Action::NativeFilmGrain(enabled) => {
                self.settings.native_film_grain = enabled;
                if let Some(native) = &mut self.native {
                    native.set_film_grain(enabled);
                }
                self.save_settings();
            }
            Action::NativeHdr(enabled) => {
                self.settings.native_hdr = enabled;
                self.apply_native_hdr();
                self.save_settings();
            }
            Action::NativeHdrPeak(nits) => {
                self.settings.native_hdr_peak_nits = nits;
                self.apply_native_hdr();
                self.save_settings();
            }
            Action::NativeHdrPaperWhite(nits) => {
                self.settings.native_hdr_paper_white_nits = nits;
                self.apply_native_hdr();
                self.save_settings();
            }
            Action::NativeHdrUi(nits) => {
                self.settings.native_hdr_ui_nits = nits;
                self.apply_native_hdr();
                self.save_settings();
            }
            Action::NativeHdrBoost(boost) => {
                self.settings.native_hdr_boost = boost;
                self.apply_native_hdr();
                self.save_settings();
            }
            Action::ReloadCheats => {
                if let (Some(path), Some(game)) = (self.cheats_path(), &mut self.game) {
                    let enhancements: Vec<_> = game.system.cheats.drain(..).filter(|cheat| cheat.builtin).collect();
                    game.system.cheats = zakuro_core::cheats::load(&path);
                    game.system.cheats.extend(enhancements);
                }
            }
            Action::CheatsFolder => {
                if let Some(folder) = self.cheats_path().and_then(|path| path.parent().map(Path::to_owned)) {
                    match std::fs::create_dir_all(&folder) {
                        Ok(()) => show_folder(&folder),
                        Err(error) => self.menus.message = Some(format!("The cheats folder can't be made: {error}")),
                    }
                }
            }
            Action::Quit => event_loop.exit(),
            Action::Settings => {
                self.apply_settings();
                if self.menus.art.packs_on != self.settings.texture_packs {
                    self.read_menu_art();
                }
            }
            Action::Keyboard(text, button) => {
                if let Some(game) = &mut self.game {
                    game.system.answer_keyboard(&text, button);
                }
            }
        }
    }

    fn step(&mut self, event_loop: &ActiveEventLoop) {
        if self.stop {
            event_loop.exit();
            return;
        }
        let now = Instant::now();
        if now > self.next_frame + CATCH_UP_LIMIT {
            self.next_frame = now;
        }
        self.library.poll();
        self.adopt_dump();
        self.poll_jobs();
        self.poll_update_check();
        self.poll_language_import();
        self.poll_setup_flow();
        self.watch_textures();
        self.poll_gamepads();
        self.update_prompts();
        // a room that went away takes the game's local wireless with it
        if self.room.as_ref().is_some_and(|room| !room.open()) {
            self.leave_room();
            self.menus.message = Some("The room closed, or the connection to it was lost.".into());
        }
        self.download_play();

        // a game waiting on its keyboard waits for the user, not running
        let typing = self.game.as_ref().is_some_and(|game| game.system.keyboard_request().is_some());
        let multiplayer = self.in_multiplayer();
        if multiplayer {
            self.paused = false;
            self.fast_forward_key = false;
        }
        let stepping = self.game.is_some()
            && self.paused
            && !multiplayer
            && self.frame_steps > 0
            && !self.menus.over_game()
            && !typing;
        if stepping {
            self.frame_steps -= 1;
        }
        // Settings in place of the Main Menu's Options leaves its music on
        let behind = self.menus.plays_on();
        let playing = (self.game.is_some()
            && !(self.paused && !multiplayer)
            && (!self.menus.over_game() || multiplayer || behind)
            && !typing)
            || stepping;
        // Tab or a controller's right trigger, or the right stick's click
        // while ZR has the trigger, whichever no binding is on
        let free = |button: gamepad::Button| match self.keyboard.acting() {
            true => !self.settings.pc.bindings.binds(bindings::Source::Pad(button)),
            false => self.settings.pad.map().iter().all(|&(_, bound)| bound != button),
        };
        let trigger = [gamepad::Button::RightTrigger2, gamepad::Button::RightThumb].into_iter().find(|&button| free(button));
        let pad = self.focused || !self.options.focus_pad;
        let fast = playing && !multiplayer && !behind && (self.fast_forward_key || (pad && trigger.is_some_and(|trigger| self.gamepads.holding(trigger))));
        if fast {
            // the output waits out fast forward instead of running dry
            if let Some(audio) = &self.audio {
                audio.hold();
            }
        }
        if fast != self.fast_forwarding {
            self.fast_forwarding = fast;
            if !fast {
                // back at the console's pace, w/ no sound piled up
                if let Some(audio) = &self.audio {
                    audio.clear();
                }
                self.next_frame = Instant::now();
                self.next_host = Instant::now();
            }
        }

        // a picture on every refresh of the display, or one a console frame
        let variable = playing && !stepping && !fast && self.game.as_ref().is_some_and(|game| game.system.variable_step());
        if !variable {
            // fast forward and pauses run the console's fixed frames, not the last refresh's length: fast forward
            // ran n refreshes, not n console frames, in a frame's time
            if let Some(game) = &mut self.game {
                game.system.restore_frame_cycles();
            }
            // and the variable step starts over when it comes back, not owing the time it was away
            self.last_vblank = Instant::now();
            self.variable_carry = 0.0;
            self.repeats_left = 0;
        }
        let host_rate = !variable && !stepping && playing && draws_in_between(self.high_refresh(), fast);
        if variable {
            self.step_at_variable_rate(event_loop);
        } else if host_rate {
            self.step_at_host_rate(event_loop);
        } else {
            self.step_at_console_rate(event_loop, playing, fast);
        }
        self.report(playing);

        let now = Instant::now();
        let due = if host_rate || variable { self.next_frame.min(self.next_host) } else { self.next_frame };
        if now < due {
            let _span = slow_frames::span(slow_frames::Kind::Sleep, 0, 0);
            std::thread::sleep(due - now);
        }
        self.end_slow_frame(playing);
    }

    /// ends the frame the slow frame recorder watches, which goes from one of the game's to the next, with what the
    /// window did between them. A pause isn't one.
    fn end_slow_frame(&mut self, playing: bool) {
        if !slow_frames::on() {
            return;
        }
        match self.game.as_mut().filter(|_| playing) {
            // a step the game didn't run in belongs to the frame after
            Some(game) if game.frame == self.slow_frame => return,
            Some(game) => {
                self.slow_frame = game.frame;
                slow_frames::end_frame(game.frame, || game.system.slow_frame_context());
            }
            None => slow_frames::drop_frame(),
        }
        slow_frames::begin_frame();
    }

    /// the console's own pace, one picture a console frame, a few skipped
    /// while the game runs behind a presenter that waits for the display.
    fn step_at_console_rate(&mut self, event_loop: &ActiveEventLoop, playing: bool, fast: bool) {
        let frame_time = frame_time(self.game.as_ref());
        if playing {
            if self.mouse_down && !self.aim_captured {
                self.touch();
            }
            let start = Instant::now();
            self.emulate();
            self.spent.emulating.add(start.elapsed());
            self.follow_pause_menu();
        } else if let Some(audio) = &self.audio {
            // the sound stops w/ the game, which isn't falling behind
            audio.hold();
        }

        self.next_frame += frame_time;
        if fast {
            self.next_frame = match self.options.fast_forward {
                // n frames in one frame's time, never more than a frame behind
                Some(times) => (self.next_frame - frame_time + frame_time / times).max(Instant::now() - frame_time),
                // nothing to wait for
                None => Instant::now(),
            };
        }
        let now = Instant::now();
        let waits = self.backend.as_ref().is_some_and(Backend::waits_for_display);
        self.pacing.frame_time = frame_time;
        let shows = if fast { self.pacing.shows_fast(now) } else { !playing || now <= self.next_frame || self.pacing.shows_late(now, waits) };
        if shows {
            self.present(event_loop, false);
            let took = now.elapsed();
            let waited = self.backend.as_ref().map(Backend::waited).unwrap_or_default();
            self.pacing.shown(now + took, took, waited);
            self.spent.showing.add(took);
            self.spent.held.add(waited.display);
            self.shown.count();
        }
    }

    /// High Refresh Mode's pace: the console keeps its 59.83 Hz schedule,
    /// and the display gets a picture on every one of its own refreshes.
    fn step_at_host_rate(&mut self, event_loop: &ActiveEventLoop) {
        let frame_time = frame_time(self.game.as_ref());
        let now = Instant::now();
        if now >= self.next_frame {
            if self.mouse_down && !self.aim_captured {
                self.touch();
            }
            let start = Instant::now();
            self.emulate();
            self.spent.emulating.add(start.elapsed());
            self.follow_pause_menu();
            // the picture clock goes on across the console's frames, a
            // host refresh at a time, so an interval that is not a whole
            // number of refreshes keeps its phase instead of starting over
            // at the older frame on every frame.
            self.next_frame += frame_time;
        }
        let now = Instant::now();
        if now >= self.next_host {
            let start = Instant::now();
            self.present(event_loop, true);
            self.spent.showing.add(start.elapsed());
            self.spent.held.add(self.backend.as_ref().map(Backend::waited).unwrap_or_default().display);
            self.shown.count();
            self.next_host = next_host_time(self.next_host, self.host_step, Instant::now());
        }
    }

    /// High Refresh Mode by a variable step: a guest frame a host refresh,
    /// as long in guest time as the refresh was in real time, so the guest's
    /// clock and sound keep the real pace whatever the refresh rate. The
    /// game moves each update by that time (zakuro_core's variable_step).
    /// Pictures come at the display's rate, or the High Refresh Mode cap's;
    /// a display that doesn't wait (VRR, mailbox) gets them as fast as the
    /// game runs, up to the cap.
    fn step_at_variable_rate(&mut self, event_loop: &ActiveEventLoop) {
        let rate = self.settings.frame_rate;
        if self.display_checked.elapsed() >= DISPLAY_CHECK_INTERVAL {
            self.display_checked = Instant::now();
            if let Some(window) = &self.window {
                let step = monitor_step(window);
                if step != self.display_step {
                    log::info!("the display refreshes at {:.2} Hz now", display_hz(step));
                    self.display_step = step;
                    self.host_step = self.settings.high_refresh_cap.step(step);
                }
            }
        }
        let refreshes = rate.refreshes_at(display_hz(self.display_step));
        // a lock counts the display's refreshes, which only a presenter that waits for them can
        let lock = refreshes.filter(|_| self.backend.as_ref().is_some_and(Backend::waits_for_display));
        if lock.is_some() && self.repeats_left > 0 {
            // the last game frame stays up another refresh, the present waiting for it
            self.repeats_left -= 1;
            let start = Instant::now();
            self.present(event_loop, false);
            self.spent.showing.add(start.elapsed());
            self.spent.held.add(self.backend.as_ref().map(Backend::waited).unwrap_or_default().display);
            self.shown.count();
            self.next_host = Instant::now();
            self.next_frame = self.next_host;
            return;
        }
        let now = Instant::now();
        if lock.is_none() && now < self.next_host {
            return;
        }
        // a frame never covers more than the catch-up limit, after a pause or a stall
        let real = now.saturating_duration_since(self.last_vblank).min(CATCH_UP_LIMIT).as_secs_f64();
        self.last_vblank = now;
        let length = match lock {
            // whole refreshes, the presents' jitter carried to the next frame, so the game moves exactly as long
            // as each picture stays up
            Some(_) => {
                let refresh = self.display_step.as_secs_f64();
                let owed = real + self.variable_carry;
                lock_length(owed, refresh, &mut self.variable_carry)
            }
            None => {
                self.variable_carry = 0.0;
                real
            }
        };
        if let Some(game) = &mut self.game {
            let cycles = (length * zakuro_core::kernel::thread::CPU_CLOCK_HZ as f64) as u64;
            game.system.set_next_frame_cycles(cycles.max(VARIABLE_SHORTEST_CYCLES));
        }
        if self.mouse_down && !self.aim_captured {
            self.touch();
        }
        let start = Instant::now();
        self.emulate();
        self.spent.emulating.add(start.elapsed());
        self.follow_pause_menu();
        let start = Instant::now();
        self.present(event_loop, false);
        self.spent.showing.add(start.elapsed());
        self.spent.held.add(self.backend.as_ref().map(Backend::waited).unwrap_or_default().display);
        self.shown.count();
        self.next_host = match (lock, rate.cap()) {
            // the presents keep the pace
            (Some(refreshes), _) => {
                self.repeats_left = refreshes - 1;
                Instant::now()
            }
            // the next on the cap's schedule, or at once when this one ran past it: waiting a whole step more
            // idled ~7 ms after every late frame at 144 Hz
            (None, Some(hz)) => next_start(self.next_host + Duration::from_secs_f64(1.0 / f64::from(hz)), self.last_vblank, Instant::now()),
            // Uncapped, or a lock without a presenter that waits: as soon as the last is done, 240 times a second at most
            // a lock without one keeps the lock's rate on a timer, a picture every n refreshes' time
            (None, None) => next_start(self.next_host + self.display_step * refreshes.unwrap_or(0), self.last_vblank, Instant::now()),
        };
        self.next_frame = self.next_host;
    }

    /// the frame rate's log and the window's title, every half second.
    fn report(&mut self, playing: bool) {
        let now = Instant::now();
        if now.saturating_duration_since(self.last_title_update) < Duration::from_millis(500) {
            return;
        }
        let shown = self.shown.read(now);
        self.last_title_update = now;
        if let Some(game) = &mut self.game {
            // read even when no frame ran, so a stall drops the game's rate
            game.fps = game.rate.read(now);
            if let Some(native) = &mut self.native {
                native.report_timing();
            }
            let Spent { emulating, showing, held } = std::mem::take(&mut self.spent);
            if let Some(host) = &mut game.system.host_timings {
                let h = std::mem::take(host);
                let calls: Duration = h.syscalls.values().map(|span| span.elapsed).sum();
                let ms = |elapsed: Duration| elapsed.as_secs_f64() * 1000.0 / emulating.count.max(1) as f64;
                if emulating.count > 0 {
                    log::info!(
                        target: "zakuro::host",
                        "frames={} ms/frame compiled={:.3} interpreted={:.3} hooks={:.3} audio={:.3} end={:.3} syscalls={:.3} gpu_in_syscalls={:.3}",
                        emulating.count, ms(h.compiled.elapsed), ms(h.interpreted.elapsed), ms(h.hooks.elapsed),
                        ms(h.audio.elapsed), ms(h.frame.elapsed), ms(calls), ms(h.gpu_commands.elapsed)
                    );
                }
            }
            // the variable step's research build logs its pace to the file, where the player can send it
            let level = if game.system.variable_step() { log::Level::Info } else { log::Level::Debug };
            log::log!(
                target: "zakuro::fps",
                level,
                "{:.1} frames emulated and {shown:.1} shown a second, emulating took {emulating}, showing {showing}, held back {held}",
                game.fps
            );
        }
        if let Some(window) = &self.window {
            let title = match &self.game {
                Some(game) => format!("UprisingHack - {} - {}", game.name, game.system.status_line()),
                None => "UprisingHack".to_owned(),
            };
            window.set_title(&title);
        }
        let underruns = self.audio.as_ref().map_or(0, |audio| audio.take_underruns());
        if underruns > 0 && playing {
            log::warn!("the sound ran dry {underruns} times, the emulation is falling behind");
        }
    }

    /// runs one frame of the game
    fn emulate(&mut self) {
        // a finger on the second display touches the bottom screen, read right b4 the frame for the least delay
        if let Some(backend) = self.backend.as_ref().filter(|backend| backend.second_display_shown()) {
            self.keyboard.touch(backend.second_display_touch());
        }
        let top_size = self.top_size();
        // when the frame started on the host's clock, which the pictures in
        // between the last two are drawn at a fraction of
        let host_clock = self.host_time(Instant::now());
        self.older_frame_host = self.frame_host;
        self.frame_host = host_clock;
        let high_refresh = self.high_refresh();
        self.update_native();
        let Some(game) = &mut self.game else { return };
        game.system.host_clock = host_clock;
        // Kid Icarus: Uprising draws a view as wide as the top screen shows
        // and its inputs act in the context it is in, a battle or a Screen
        let battle = game.system.aim_mouse.as_ref().is_some_and(|mouse| mouse.in_battle(game.system.frames));
        let screen = match game.system.aim_mouse {
            Some(_) if !battle => zakuro_core::aim_mouse::current_scripted_screen(&mut game.system),
            _ => None,
        };
        let context = bindings::Context::of(battle, screen);
        if let Some(aim_mouse) = &mut game.system.aim_mouse {
            aim_mouse.set_top_size(top_size);
            self.keyboard.set_context(context);
            self.keyboard.set_in_vehicle(aim_mouse.in_vehicle(game.system.frames));
            let started = self.keyboard.step_notches();
            do_actions(aim_mouse, game.system.frames, started);
            let movement = &self.settings.pc.movement;
            self.keyboard.set_walk(movement.walk_lean(), movement.walk_by_default);
            self.keyboard.set_on_land(aim_mouse.on_land());
        }
        let aim = &self.settings.pc.aim;
        let sticks = match self.keyboard.acting() {
            true => gamepad::Sticks {
                dead_zone: aim.dead_zone,
                right_scale: 1.0,
                right_invert: [aim.stick_invert_x, aim.stick_invert_y],
            },
            false => gamepad::Sticks::default(),
        };
        // Stick Aim and Gyro Aim are set again every frame, nothing when
        // they are not aiming
        let analog_battle = battle && self.keyboard.acting() && !self.menus.any_open();
        if let Some(mouse) = game.system.aim_mouse.as_mut() {
            mouse.analog = zakuro_core::aim_mouse::AnalogAim::default();
            mouse.modern_aim.enabled = aim.modern_aiming;
            mouse.modern_aim.aim_assist = aim.aim_assist;
            if analog_battle {
                mouse.modern_aim.aim_held = self.keyboard.aim_held();
            } else {
                mouse.modern_aim.aim_held = false;
                if !battle {
                    mouse.modern_aim.reset();
                }
            }
        }
        let input = match &mut game.replay {
            Some(replay) => replay.input(game.frame),
            // the menu has the input, not the game behind it
            None if self.menus.plays_on() => zakuro_core::services::hid::InputState::default(),
            // with --focus-pad, a window in front of the game keeps the controller
            None if self.options.focus_pad && !self.focused => self.keyboard.state(),
            None => {
                let mut input = self.gamepads.apply(self.keyboard.state(), sticks, self.keyboard.acting());
                let turning = self.gyro.turning(aim, battle, self.keyboard.gyro_held());
                match game.system.aim_mouse.as_mut() {
                    // in Kid Icarus's battles the aiming stick (and the Aim
                    // keys) and the gyro aim through the port's own hooks,
                    // and the game sees neither: the C-stick and gyroscope
                    // would only aim again through a patch made for them
                    Some(mouse) if analog_battle => {
                        mouse.analog = take_analog_aim(aim, &mut input, turning);
                        if mouse.analog.stick != [0.0, 0.0] || mouse.analog.gyro != [0.0, 0.0] {
                            mouse.modern_aim.controller_aiming = true;
                        }
                    }
                    Some(_) => {}
                    None if self.keyboard.acting() => input.gyro = turning,
                    None => {}
                }
                // on Idols the Idol View Orbit binding's stick Orbits in
                // place of what the game makes of it
                let frame = game.system.frames;
                let shown = self.keyboard.acting() && !self.menus.any_open()
                    && game.system.aim_mouse.as_ref().is_some_and(|mouse| mouse.idol_view_shown(frame));
                let mut orbit = [0.0f32; 2];
                if shown {
                    for &source in self.settings.pc.bindings.sources(bindings::Device::Controller, bindings::Action::IdolViewOrbit) {
                        let bindings::Source::Stick(stick) = source else { continue };
                        let Some(lean) = gamepad::lean_past(self.gamepads.stick(stick), aim.dead_zone) else { continue };
                        orbit = [(orbit[0] + lean[0]).clamp(-1.0, 1.0), (orbit[1] + lean[1]).clamp(-1.0, 1.0)];
                        match stick {
                            bindings::Stick::Left => (input.circle_x, input.circle_y) = (0.0, 0.0),
                            bindings::Stick::Right => (input.c_stick_x, input.c_stick_y) = (0.0, 0.0),
                        }
                    }
                }
                if let Some(mouse) = game.system.aim_mouse.as_mut() {
                    mouse.idol_view_stick(orbit);
                    mouse.birthday_input(frame, &mut input);
                }
                // the controls video before Chapter 1 ends on Start, which
                // Skip holds there; Back, Backspace on a keyboard, ends it too
                use zakuro_core::services::hid::PadState;
                if input.buttons.contains(PadState::B) && game.system.aim_mouse.as_ref().is_some_and(|mouse| mouse.quit_shown(frame)) {
                    input.buttons.set(PadState::START, true);
                }
                input
            }
        };
        game.frame += 1;
        if let Some(recorder) = &mut game.recorder {
            recorder.record(input);
        }
        game.system.set_input(input);
        let pictures = game.system.pictures();
        let outcome = match &mut self.native {
            Some(native) => native.run_frame(&mut game.system, game.frame),
            None => game.system.run_frame(),
        };
        // the overlay reads the game the program was built on, not another one its library opened
        let ours = self.linked.as_ref().is_none_or(|linked| game.system.title.as_ref().is_some_and(|title| title.program_id() == linked.program_id()));
        if let Some(overlay) = self.overlay.as_mut().filter(|_| ours) {
            let text = overlay.frame(&mut game.system.memory);
            self.overlay_corner = text.corner;
            if let Some(notice) = text.notice {
                self.menus.toast = Some((notice, Instant::now()));
            }
        }
        // the game's own frames are the pictures it drew, which a title
        // drawing every other console refresh has half as often. without
        // High Refresh Mode the console's frames are all the readout counts,
        // as they always have been.
        if !high_refresh || game.system.pictures() != pictures {
            game.count_frame();
        }
        let sound = game.system.take_audio();
        // fast forward plays no sound, there's too much of it too soon
        if let (Some(audio), false) = (&self.audio, self.fast_forwarding) {
            audio.push(&sound);
        }
        match outcome {
            FrameOutcome::Completed => {
                self.sync_scripted_layout();
                self.sync_row_settings();
                self.sync_setting_rows();
                self.show_row_bindings();
            }
            FrameOutcome::Exited => {
                log::info!("the title exited");
                self.back_to_library();
            }
            FrameOutcome::Faulted => {
                log::error!("the title stopped on a fault");
                let errors = game.system.fatal_errors.join("; ");
                if !errors.is_empty() {
                    log::error!("{errors}");
                }
                let message = format!("The game stopped on a fault. {errors}");
                self.menus.report = Some((message.clone(), report::text(&game.name, &game.system)));
                self.menus.message = Some(message);
                self.back_to_library();
            }
        }
    }

    /// why the native renderer's preview can't run now, if it can't.
    fn native_refused(&self) -> Option<&'static str> {
        native_preview::refused(&native_preview::Situation {
            shares_device: self.backend.as_ref().is_some_and(|backend| backend.shared_device().is_some()),
            multiplayer: self.in_multiplayer(),
            stereo: self.active.stereo != settings::Stereo3d::Off,
            in_between: self.high_refresh(),
            program_id: self.program_id(),
        })
    }

    /// starts and stops the native renderer's preview between two frames, as
    /// the settings and what else is going on say.
    fn update_native(&mut self) {
        let wanted = self.settings.native_preview;
        if !wanted {
            self.native_failure = None;
        }
        let runs = wanted && self.native_failure.is_none() && self.native_refused().is_none();
        if runs == self.native.is_some() {
            return;
        }
        let Some(game) = &mut self.game else { return };
        if let Some(native) = self.native.take() {
            native.stop(&mut game.system);
            if let Some(backend) = &mut self.backend {
                backend.set_hdr(zakuro_gpu::HdrConfig::default());
            }
            log::info!("native renderer preview off");
            return;
        }
        let Some(device) = self.backend.as_ref().and_then(Backend::shared_device) else { return };
        let hdr_supported = self.backend.as_ref().is_some_and(Backend::hdr_supported);
        let mut hdr_settings = self.settings.native_hdr_settings();
        if !hdr_supported {
            hdr_settings.enabled = false;
        }
        match native_preview::NativePreview::start(
            &mut game.system,
            device,
            self.settings.native_anisotropy,
            self.settings.native_lod_bias,
            self.settings.native_antialiasing,
            self.settings.native_ao,
            self.settings.native_shadows,
            self.settings.native_rt_reflections,
            self.settings.native_motion_blur,
            self.settings.native_upscaling,
            self.settings.native_chromatic_aberration,
            self.settings.native_film_grain,
            hdr_settings,
            self.settings.native_only,
        ) {
            Ok(native) => {
                let hdr_on = native.hdr_enabled() && hdr_supported;
                self.native = Some(native);
                if let Some(backend) = &mut self.backend {
                    let mut cfg = self.settings.presenter_hdr_config(true);
                    cfg.enabled = hdr_on;
                    backend.set_hdr(cfg);
                }
                log::info!("native renderer preview on");
            }
            Err(error) => {
                log::warn!("the native renderer preview could not start: {error}");
                self.native_failure = Some(error);
            }
        }
    }

    fn apply_native_hdr(&mut self) {
        let supported = self.backend.as_ref().is_some_and(Backend::hdr_supported);
        let mut hdr = self.settings.native_hdr_settings();
        if !supported {
            hdr.enabled = false;
        }
        if let Some(native) = &mut self.native {
            native.set_hdr(hdr);
        }
        let active = self.native.as_ref().is_some_and(native_preview::NativePreview::hdr_enabled) && supported;
        if let Some(backend) = &mut self.backend {
            let mut cfg = self.settings.presenter_hdr_config(active);
            cfg.enabled = active;
            backend.set_hdr(cfg);
        }
    }

    /// why the native renderer is off though the game runs and the setting is on
    fn native_off(&self) -> Option<String> {
        if self.game.is_none() || !self.settings.native_preview || self.native.is_some() {
            return None;
        }
        self.native_failure.as_deref().or(self.native_refused()).map(|why| format!("Off: {why}"))
    }

    /// what the Debug window says of the native renderer, nothing while the setting is off
    fn native_state(&self) -> Vec<String> {
        match &self.native {
            Some(native) => native.routes(),
            None if self.settings.native_preview => vec![self.native_off().unwrap_or_else(|| "Starts with the next frame".into())],
            None => Vec::new(),
        }
    }

    /// the name the player goes by, the console's too
    fn nickname(&self) -> String {
        match self.settings.nickname.trim() {
            "" => "Player".into(),
            name => name.chars().take(10).collect(),
        }
    }

    /// gives the running game the room the player's in, and tells the room the game
    fn link_room(&mut self) {
        let Some(game) = &mut self.game else { return };
        game.system.room = self.room.as_ref().map(|room| room.link());
        if let Some(room) = &self.room {
            self.paused = false;
            self.fast_forward_key = false;
            room.playing(&game.name);
        }
    }

    fn in_multiplayer(&self) -> bool {
        self.game.as_ref().is_some_and(|game| game.system.session_state().is_multiplayer())
    }

    fn refresh_languages(&mut self) {
        self.menus.languages.program_id = self.program_id().or(self.menus.setup.program_id);
        self.menus.languages.installed = self.data_dir.as_deref().map(language_pack::installed).unwrap_or_default();
        self.menus.languages.voices = self.data_dir.as_deref().is_some_and(|data_dir| language_pack::voices(data_dir, zakuro_core::aim_mouse::PROGRAM_ID).is_some());
    }

    /// once the languages of another dump are copied: says which there are now, or what went wrong
    fn poll_language_import(&mut self) {
        if !self.importing_languages.as_ref().is_some_and(std::thread::JoinHandle::is_finished) {
            return;
        }
        let Some(importing) = self.importing_languages.take() else { return };
        self.menus.languages.importing = false;
        self.refresh_languages();
        match importing.join().unwrap_or_else(|_| Err("The copy stopped unexpectedly.".to_owned())) {
            Ok(added) => {
                let names: Vec<&str> = added.iter().map(|language| language.name()).collect();
                let voices = if added.contains(&settings::Language::Japanese) { " Its voices are under Voice language, below it." } else { "" };
                self.menus.toast = Some((format!("Added {}. Pick it under Subtitles and menus.{voices}", names.join(" and ")), Instant::now()));
            }
            Err(error) => self.menus.message = Some(format!("No languages were added. {error}")),
        }
        self.next_language_import();
        self.letter_new_languages();
    }

    fn refresh_voice_packs(&mut self) {
        let Some(data_dir) = &self.data_dir else {
            self.menus.voice_packs.clear();
            self.menus.voice_pack_note = None;
            self.menus.language_restart = false;
            return;
        };
        self.menus.voice_packs = voice_pack::list_packs(data_dir);
        let program_id = self.program_id().or(self.menus.setup.program_id);
        self.menus.voice_pack_note = program_id.and_then(|id| {
            let resolved = voice_pack::resolve_overlay(data_dir, id, &self.settings.voice_pack);
            if !resolved.mod_conflicts.is_empty() {
                Some(format!("{} voice file(s) overlap enabled Mods.", resolved.mod_conflicts.len()))
            } else {
                resolved.note
            }
        });
        let running = self.game.is_some();
        let (text, voices) = &self.started_languages;
        self.menus.language_restart = running && self.active.language != *text
            || voice_pack::selection_change_requires_restart(voices, &self.settings.voice_pack, running);
    }

    fn install_voice_pack_from(&mut self, source: &Path) {
        let Some(data_dir) = self.data_dir.clone() else {
            self.menus.message = Some("Voice packs need a data folder.".to_owned());
            return;
        };
        if let Err(error) = voice_pack::inspect_archive(source) {
            self.menus.message = Some(format!("Could not read voice pack: {error}"));
            return;
        }
        let name = voice_pack::suggest_pack_name(source);
        match voice_pack::install_pack(source, &data_dir, &name, true) {
            Ok(info) => {
                self.settings.voice_pack = voice_pack::VoiceSelection::Pack(info.name.clone());
                self.save_settings();
                self.refresh_voice_packs();
                self.menus.toast = Some((format!("Installed voice pack {}", info.name), Instant::now()));
            }
            Err(error) => {
                self.menus.message = Some(format!("Could not install voice pack: {error}"));
            }
        }
    }

    fn load_zip_save_entries(&self, zip_path: &Path) -> Result<Vec<save_transfer::SaveEntryData>, String> {
        let limits = archive::ExtractLimits::default();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let staging = std::env::temp_dir().join(format!("uprisinghack-save-zip-{}-{nonce}", std::process::id()));
        archive::extract_to(zip_path, &staging, &limits).map_err(|e| e.to_string())?;
        let mut entries = Vec::new();
        fn walk(root: &Path, dir: &Path, out: &mut Vec<save_transfer::SaveEntryData>) -> std::io::Result<()> {
            for item in std::fs::read_dir(dir)? {
                let item = item?;
                let path = item.path();
                if item.file_type()?.is_dir() {
                    walk(root, &path, out)?;
                } else if item.file_type()?.is_file() {
                    let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                    out.push(save_transfer::SaveEntryData { relative_path: rel, data: std::fs::read(&path)? });
                }
            }
            Ok(())
        }
        let res = walk(&staging, &staging, &mut entries);
        let _ = std::fs::remove_dir_all(&staging);
        res.map_err(|e| e.to_string())?;
        Ok(entries)
    }

    fn poll_update_check(&mut self) {
        let Some(rx) = &self.update_check else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.update_check = None;
        self.menus.update_checking = false;
        self.menus.update_can_rollback = updater::InstallPaths::for_current_exe(self.data_dir.clone())
            .is_ok_and(|paths| paths.backup_executable().is_file());
        match result {
            Ok(updater::UpdateCheck::UpToDate { current, .. }) => {
                self.menus.update_status = Some(format!("UprisingHack {current} is up to date."));
                self.menus.update_notes = None;
            }
            Ok(updater::UpdateCheck::Available { release, .. }) => {
                self.menus.update_status = Some(format!(
                    "Update available: {} (download at {}; automatic replacement awaits signed releases).",
                    release.tag, release.html_url
                ));
                self.menus.update_notes = Some(release.notes);
            }
            Ok(updater::UpdateCheck::UnsupportedPlatform { release, target, .. }) => {
                self.menus.update_status = Some(format!("Release {} has no asset for {}.", release.tag, target.package_id()));
                self.menus.update_notes = None;
            }
            Err(error) => {
                self.menus.update_status = Some(format!("Could not check for updates: {error}"));
                self.menus.update_notes = None;
            }
        }
    }

    /// opens a room on the port chosen, and joins it
    fn host_room(&mut self) {
        let name = match self.settings.room_name.trim() {
            "" => format!("{}'s room", self.nickname()),
            name => name.to_owned(),
        };
        let password = self.menus.room_password.clone();
        match zakuro_core::room::Server::start(self.settings.room_port, &name, &password, 16) {
            Ok(server) => {
                let address = format!("127.0.0.1:{}", server.port());
                self.room_server = Some(server);
                self.join_room(&address);
                if self.room.is_none() {
                    self.room_server = None;
                }
            }
            Err(error) => self.menus.message = Some(format!("The room could not be opened on port {}, {error}", self.settings.room_port)),
        }
    }

    /// joins the room at address
    fn join_room(&mut self, address: &str) {
        let password = self.menus.room_password.clone();
        match zakuro_core::room::Connection::join(address.trim(), &self.nickname(), &password) {
            Ok(room) => {
                self.room = Some(room);
                self.link_room();
            }
            Err(error) => self.menus.message = Some(format!("Could not join the room, {error}.")),
        }
    }

    /// leaves the room, and closes it when it's this program's
    fn leave_room(&mut self) {
        self.dlp_guest = None;
        self.room = None;
        self.room_server = None;
        if let Some(game) = &mut self.game {
            game.system.room = None;
        }
    }

    /// Download Play as a guest, hears the offers in the room while no game runs and starts the child once the host's game begins
    fn download_play(&mut self) {
        let Some(room) = self.room.as_ref().filter(|_| self.game.is_none()) else {
            self.dlp_guest = None;
            return;
        };
        let guest = self.dlp_guest.get_or_insert_with(|| zakuro_core::download_play::Guest::new(room.link()));
        guest.poll();
        match guest.end() {
            Some(zakuro_core::download_play::Phase::Begun { child, reboot }) => {
                let own = self.dlp_own.take();
                let path = match child {
                    Some(child) => self.keep_child(&child),
                    None => own.ok_or_else(|| "the game to download went missing".to_owned()),
                };
                let started = path.and_then(|path| {
                    self.wireless_reboot = Some(reboot);
                    self.play(&path)
                });
                if let Err(error) = started {
                    self.wireless_reboot = None;
                    self.menus.message = Some(format!("Download Play could not start the game, {error}."));
                }
            }
            Some(zakuro_core::download_play::Phase::Failed(why)) => {
                self.dlp_own = None;
                self.menus.message = Some(format!("Download Play stopped, {why}."));
            }
            _ => {}
        }
    }

    /// takes part in the Download Play offer at index, w/ the player's own copy of the child when the folder has one
    fn join_download_play(&mut self, index: usize) {
        let node = zakuro_core::download_play::node(self.settings.console_id, &self.nickname());
        let Some(guest) = &mut self.dlp_guest else { return };
        let Some(heard) = guest.offers().get(index) else { return };
        let (host, child) = (heard.host, heard.offer.child);
        self.dlp_own = self.library.children.iter().find(|own| own.title_id == child).map(|own| own.path.clone());
        guest.join(host, node, self.dlp_own.is_some());
    }

    /// keeps a child the host sent, for it to run from
    fn keep_child(&self, child: &[u8]) -> Result<PathBuf, String> {
        let cia = zakuro_fs::Cia::read(child).map_err(|_| "the host sent something that isn't a game".to_owned())?;
        let folder = self.data_dir.clone().unwrap_or_else(std::env::temp_dir).join("dlp");
        let path = folder.join(format!("{:016X}.cia", cia.title_id));
        std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, child)).map_err(|error| error.to_string())?;
        Ok(path)
    }

    /// the file of a slot of the running game's save states
    fn state_path(&self, slot: u8) -> Option<PathBuf> {
        let program_id = self.game.as_ref()?.system.title.as_ref()?.program_id();
        Some(self.data_dir.as_ref()?.join("states").join(format!("{program_id:016X}")).join(format!("{slot}.state")))
    }

    /// inspects a local Mod folder or ZIP and opens the inline preview inside the Mod List
    fn preview_mod_import(&mut self, wanted: &recompile::Wanted, source: &Path) {
        let Some(data_dir) = &self.data_dir else {
            self.menus.message = Some("Mods need a data folder.".to_owned());
            return;
        };
        match mod_import::preview_import(source, data_dir, wanted.program_id) {
            Ok(preview) => {
                if let Some(list) = self.menus.mod_list.as_mut().filter(|list| list.wanted.program_id == wanted.program_id) {
                    list.pending_import = Some(menus::PendingModImport::new(preview));
                }
            }
            Err(error) => {
                self.menus.message = Some(format!("Could not read Mod: {error}"));
            }
        }
    }

    /// previews a save import inside the open Manage saves Frontend Menu window
    fn preview_save_import(&mut self, program_id: u64, source: save_transfer::SaveSource) {
        let Some(manager) = self.menus.save_manager.as_mut().filter(|m| m.program_id == program_id) else { return };
        match save_transfer::preview_import(&source, &manager.save_dir) {
            Ok(preview) => {
                manager.pending_source = Some(source);
                manager.pending_preview = Some(preview);
                manager.status = None;
            }
            Err(error) => {
                manager.pending_source = None;
                manager.pending_preview = None;
                manager.status = Some(format!("Could not preview saves: {error}"));
            }
        }
    }

    /// saves the running game's state to the slot chosen
    fn save_state(&mut self) {
        if self.in_multiplayer() {
            self.menus.toast = Some(("Save states are disabled in multiplayer.".into(), Instant::now()));
            return;
        }
        let slot = self.menus.slot;
        let Some(path) = self.state_path(slot) else { return };
        let Some(game) = &mut self.game else { return };
        let started = Instant::now();
        let saved = game.system.save_state().and_then(|bytes| {
            let parent = path.parent().expect("a state's file is in a folder");
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            // written beside it first, so a state cut short never replaces a whole one
            let partial = path.with_extension("state.new");
            std::fs::write(&partial, &bytes).and_then(|()| std::fs::rename(&partial, &path)).map_err(|error| error.to_string())
        });
        match saved {
            Ok(()) => {
                log::info!("saved the state to {} in {:?}", path.display(), started.elapsed());
                self.menus.toast = Some((format!("Saved to slot {slot}"), Instant::now()));
            }
            Err(error) => self.menus.message = Some(format!("The state could not be saved, {error}")),
        }
        // the time it took isn't the game's to make up
        self.next_frame = Instant::now();
        self.next_host = self.next_frame;
        self.last_vblank = self.next_frame;
        self.variable_carry = 0.0;
        self.repeats_left = 0;
    }

    /// loads the running game's state from the slot chosen
    fn load_state(&mut self) {
        if self.in_multiplayer() {
            self.menus.toast = Some(("Save states are disabled in multiplayer.".into(), Instant::now()));
            return;
        }
        let slot = self.menus.slot;
        let Some(path) = self.state_path(slot) else { return };
        let Some(game) = &mut self.game else { return };
        let loaded = std::fs::read(&path)
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound => format!("Slot {slot} has no state saved."),
                _ => format!("The state could not be read, {error}"),
            })
            .and_then(|bytes| game.system.load_state(&bytes).map_err(|error| format!("The state could not be loaded, {error}.")));
        match loaded {
            Ok(()) => {
                log::info!("loaded the state from {}", path.display());
                if let Some(native) = &mut self.native {
                    native.restart(&mut game.system);
                }
                if self.options.menu_editor {
                    if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) {
                        mouse.set_editor_navigation(self.navigation.clone());
                        mouse.set_editor_hidden_layers(self.hidden.clone());
                        mouse.set_editor_orders(self.orders.clone());
                    }
                }
                self.menus.toast = Some((format!("Loaded slot {slot}"), Instant::now()));
                self.menus.menu_open = false;
                self.menus.stop_behind();
                // the overlay's line was about the memory b4, the next frame gives the one about the state
                self.overlay_corner = None;
                if let Some(audio) = &self.audio {
                    audio.clear();
                }
                self.sync_scripted_layout();
            }
            Err(error) => self.menus.message = Some(error),
        }
        self.next_frame = Instant::now();
        self.next_host = self.next_frame;
        self.last_vblank = self.next_frame;
        self.variable_carry = 0.0;
        self.repeats_left = 0;
    }

    /// the file of the running game's cheats
    fn cheats_path(&self) -> Option<PathBuf> {
        let program_id = self.game.as_ref()?.system.title.as_ref()?.program_id();
        Some(zakuro_core::cheats::path(self.data_dir.as_ref()?, program_id))
    }

    /// writes the running game's cheats to their file
    fn save_cheats(&mut self) {
        let (Some(path), Some(game)) = (self.cheats_path(), &self.game) else { return };
        if let Err(error) = zakuro_core::cheats::save(&path, &game.system.cheats) {
            self.menus.message = Some(format!("The cheats can't be saved: {error}"));
        }
    }

    /// the menus, and the actions they asked for, done
    fn interface(&mut self, event_loop: &ActiveEventLoop) -> Overlay {
        self.poll_move_data();
        if self.game.as_mut().and_then(|g| g.system.aim_mouse.as_mut()).is_some_and(|m| m.take_open_bindings()) {
            self.set_aim_captured(false);
            self.keyboard.release();
            self.menu_pad.release();
            self.menus.open_bindings(self.prompt_faces.is_some());
        }
        // the game's Options and Pause → Options are this menu (ADR 0027)
        if let Some(doorway) = self.game.as_mut().and_then(|g| g.system.aim_mouse.as_mut()).and_then(|m| m.take_doorway()) {
            self.set_aim_captured(false);
            self.keyboard.release();
            self.menu_pad.release();
            self.menus.open_doorway(doorway, self.prompt_faces.is_some());
            // the game's own page would have been heard opening
            if let Some(gui) = &self.gui {
                menus::sounds::play(&gui.ctx, menus::sounds::Sound::Confirm);
            }
        }
        if let Some(command) = self.game.as_mut().and_then(|g| g.system.aim_mouse.as_mut()).and_then(|m| m.take_pause_command()) {
            use zakuro_core::aim_mouse::PauseCommand;
            self.set_aim_captured(false);
            self.keyboard.release();
            self.menu_pad.release();
            match command {
                PauseCommand::Mods => self.act(Action::RunningMods, event_loop),
                PauseCommand::PcSettings => self.menus.open_doorway(zakuro_core::aim_mouse::Doorway::Pause, false),
            }
        }
        if self.menus.settings_open || self.menus.menu_open || self.menus.game_settings.is_some() {
            self.refresh_languages();
        }
        if self.menus.settings_open || self.menus.menu_open {
            self.refresh_voice_packs();
        }
        // while the mouse aims the pointer stays hidden; the overlay would
        // otherwise show it again whenever it sets its own cursor
        let idol_icon = if self.aim_captured { Some(egui::CursorIcon::None) } else { self.idol_pointer_look() };
        // when the slot chosen was saved to, while the menu shows it
        let saved = self
            .menus
            .menu_open
            .then(|| self.state_path(self.menus.slot))
            .flatten()
            .and_then(|path| std::fs::metadata(path).ok()?.modified().ok())
            .map(ago);
        // the host's pictures read apart from the game's own frames, so a
        // dropped picture and a dropped frame can be told apart
        let high_refresh = self.high_refresh();
        let shown = self.shown.rate();
        let top_size = self.top_size();
        self.menus.editor_top_height = top_size.height;
        let (canvas, bottom_canvas) = {
            let screens = self.window_screens();
            let integer = self.active.integer_scale;
            let orientation = self.orientation.screen_orientation();
            self.window.as_ref().map_or((None, None), |window| {
                let size = window.inner_size();
                let (top, bottom) = layout(size.width, size.height, screens, orientation, top_size, integer);
                (top.map(|r| [r.x, r.y, r.width, r.height]), bottom.map(|r| [r.x, r.y, r.width, r.height]))
            })
        };
        let program_id = self.program_id();
        if self.game.is_none() || self.menus.graphics_open() {
            self.show_setup_flow();
        }
        if self.menus.graphics_open() {
            self.menus.graphics = menus::GraphicsView {
                ray_tracing: self.native.as_ref().map_or_else(
                    || self.backend.as_ref().and_then(Backend::shared_device).is_some_and(|device| device.raw().ray_tracing),
                    native_preview::NativePreview::supports_ray_tracing,
                ),
                upscaling: self.native.as_ref().map_or_else(
                    || self.backend.as_ref().and_then(Backend::shared_device).is_some_and(|device| device.raw().storage_formats),
                    native_preview::NativePreview::supports_upscaling,
                ),
                hdr_supported: self.backend.as_ref().is_some_and(Backend::hdr_supported),
                hdr_mode: self.backend.as_ref().map_or(zakuro_gpu::HdrOutputMode::Sdr, Backend::hdr_output_mode),
                off: self.native_off(),
            };
        }
        let shows_debug = self.menus.debug_open && self.settings.developer_tools;
        let renderer = if shows_debug { self.native_state() } else { Vec::new() };
        let preferences = self.game.as_mut().filter(|_| self.menus.settings_open || self.menus.menu_open)
            .and_then(|game| zakuro_core::aim_mouse::game_preferences(&mut game.system));
        self.menus.game_preferences = preferences;
        let (Some(gui), Some(window)) = (&mut self.gui, &self.window) else { return Overlay::default() };
        let show_fps = self.settings.show_fps;
        let editor_open = self.menus.editor_open;
        // folders and undo follow the Screen being edited
        let mouse = self.game.as_ref().and_then(|game| game.system.aim_mouse.as_ref());
        self.menus.editor_screen = mouse.and_then(|mouse| mouse.editor_scripted_index());
        self.menus.editor_ruled = mouse.and_then(|mouse| mouse.editor_ruled_screen()).and_then(layout_file::folder_screen);
        self.menus.editor_art = self.game.as_mut().filter(|_| editor_open).map_or(Vec::new(), |game| zakuro_core::aim_mouse::art_rects(&mut game.system));
        let edited = self.game.as_ref().filter(|_| editor_open).and_then(|game| game.system.aim_mouse.as_ref());
        let editor_enabled = self.options.menu_editor;
        let (editor_view, editor_changed) = self.menus.refresh_editor(edited, &self.layout_missing);
        let game = self.game.as_ref().map(|game| {
            let fps = menus::FpsReadout::new(high_refresh, shown, game.fps);
            (game.name.clone(), fps)
        });
        let fast = self.fast_forwarding;
        let keyboard = self.game.as_ref().and_then(|game| game.system.keyboard_request().cloned());
        let room = self.room.as_ref().filter(|_| self.menus.multiplayer_open).map(|connection| {
            let members = connection.members();
            menus::RoomView {
                name: connection.room().to_owned(),
                download_play: self.dlp_guest.as_ref().map(|guest| download_play_view(guest, &members, &self.library)),
                members: members.into_iter().map(|member| (member.nickname, member.game)).collect(),
                port: self.room_server.as_ref().map(|server| server.port()),
            }
        });
        let cheats = self.game.as_ref().filter(|_| self.menus.cheats_open).map(|game| {
            game.system.cheats.iter().map(|cheat| (cheat.name.clone(), cheat.enabled, cheat.notes.join("\n"), cheat.builtin)).collect::<Vec<_>>()
        });
        let paused = self.paused;
        let debug = self.game.as_mut().filter(|_| shows_debug).and_then(|game| {
            use zakuro_core::aim_mouse::debug_tool;
            let frame = game.frame;
            let system = &mut game.system;
            let (invincible, full_health, warping) = system.aim_mouse.as_ref().map(|mouse| (mouse.debug.invincible, mouse.debug.full_health, mouse.debug.warping()))?;
            Some(menus::DebugView {
                live: debug_tool::live(system),
                invincible,
                full_health,
                paused,
                frame,
                parts: (0..debug_tool::CHAPTERS).map(|chapter| debug_tool::chapter_parts(system, chapter)).collect(),
                cauldron: debug_tool::cauldron_chapter(system),
                refused: debug_tool::warp_refused(system),
                warping,
                renderer,
            })
        });
        let corner = self.overlay_corner.clone().filter(|_| game.is_some());
        let frame_rate_display_hz = self.game.as_ref().is_none_or(|game| game.system.variable_step())
            .then(|| 1.0 / self.display_step.as_secs_f64().max(1e-3));
        let controls_scrollbar = self.game.as_ref().and_then(|game| {
            let mouse = game.system.aim_mouse.as_ref()?;
            let (bounds, width) = if mouse.bottom_controls_shown(game.system.frames) {
                (bottom_canvas?, 320.0)
            } else {
                (canvas?, 400.0 * mouse.widen())
            };
            Some((bounds, mouse.controls_scrollbar(game.system.frames)?, width))
        });
        let memory_diag = self.game.as_ref().filter(|_| self.menus.memory_open).map(|game| {
            let mem = game.system.memory.stats();
            let gpu = game.system.gpu.memory_stats();
            let partitions = game
                .system
                .aim_mouse
                .as_ref()
                .map(|m| m.partitions.clone())
                .unwrap_or_default();
            (mem, gpu, partitions)
        });
        let (menus, settings, jobs, waiting, android_export) = (
            &mut self.menus,
            &mut self.settings,
            &self.jobs,
            &self.waiting,
            self.android_export.as_ref(),
        );
        let checking = self.compiler_check.is_some();
        let mut actions = Vec::new();
        let overlay = gui.frame(window, |ui| {
            if let Some(([x, y, w, h], [track, thumb], width)) = controls_scrollbar {
                let pixels = ui.ctx().pixels_per_point();
                let rect = |bounds| controls_rect([x, y, w, h], width, pixels, bounds);
                let rail = rect(track).shrink2(egui::vec2(3.0 * w / width / pixels, 0.0));
                ui.painter().rect_filled(rail, 2.0, egui::Color32::from_gray(52));
                ui.painter().rect_filled(rect(thumb), 3.0, egui::Color32::from_rgb(234, 213, 164));
            }
            match &game {
                Some((name, fps)) => {
                    actions.extend(menus.game(
                    ui, name, program_id, show_fps.then_some(*fps), fast, jobs, waiting.len(), saved.as_deref(),
                    &editor_view, canvas, editor_open, editor_enabled,
                    settings, program_id.is_some_and(|id| settings.has_own(id)), frame_rate_display_hz,
                ));
                    if let Some(text) = &corner {
                        menus::corner(ui.ctx(), text);
                    }
                    if let Some((mem, gpu, partitions)) = &memory_diag {
                        menus.memory_diagnostics(ui.ctx(), *mem, *gpu, partitions);
                    }
                }
                None => actions.extend(menus.setup(ui, settings, jobs, waiting, checking)),
            }
            actions.extend(menus.move_data(ui.ctx()));
            let own = program_id.is_some_and(|id| settings.has_own(id));
            actions.extend(menus.settings(ui.ctx(), settings, own, frame_rate_display_hz));
            actions.extend(menus.game_settings(ui.ctx(), settings));
            actions.extend(menus.mod_list(ui.ctx(), settings));
            actions.extend(menus.save_manager(ui.ctx(), game.is_some()));
            if menus.multiplayer_open {
                actions.extend(menus.multiplayer(ui.ctx(), settings, room.as_ref()));
            }
            if let Some(cheats) = &cheats {
                actions.extend(menus.cheats(ui.ctx(), cheats));
            }
            actions.extend(menus.debug(ui.ctx(), debug.as_ref().filter(|_| settings.developer_tools)));
            if let Some(request) = &keyboard {
                actions.extend(menus.keyboard(ui.ctx(), request));
            }
            actions.extend(menus.compiler_offer(ui.ctx(), settings));
            actions.extend(menus.android_export(ui.ctx(), android_export));
            menus.message(ui.ctx());
            if let Some(icon) = idol_icon { ui.ctx().set_cursor_icon(icon); }
        });
        // the editor's panel in a window of its own, opened as it pops out
        // and closed as it docks, the editor closes or the game ends
        let popped = editor_open && menus.editor_popped && game.is_some();
        if popped && self.editor_window.is_none() {
            match editor_window::EditorWindow::open(event_loop, self.editor_place, &gui.ctx) {
                Ok(opened) => self.editor_window = Some(opened),
                Err(error) => {
                    log::warn!("{error}");
                    menus.editor_popped = false;
                }
            }
        }
        if let Some(opened) = &mut self.editor_window {
            if opened.closing { menus.editor_popped = false; }
            if popped && !opened.closing {
                let panel_changed = editor_changed || !actions.is_empty() || menus.editor_panel_waits();
                opened.frame(&gui.ctx, panel_changed, |ui| actions.extend(menus.editor_window(ui)));
            } else {
                self.editor_place = opened.place();
                self.editor_window = None;
            }
        }
        self.library.changed = false;
        // what was pressed is heard as in the game's own menus, as loud as its effects are set
        let sound = gui.sound.take().filter(|_| !menus.editor_open);
        if let (Some(sound), Some(audio), Some(art)) = (sound, &self.audio, menus.art.get(&gui.ctx)) {
            if let Some(sounds) = &art.sounds {
                log::debug!("menu sound {sound:?}");
                let clip = sounds.clip(sound);
                audio.play(&clip.samples, clip.rate, menus.game_preferences.map_or(1.0, |game| game.sfx));
            }
        }
        if let (Some(game), Some(to)) = (&mut self.game, self.menus.game_preferences.filter(|to| Some(*to) != preferences)) {
            zakuro_core::aim_mouse::set_game_preferences(&mut game.system, &to);
        }
        for action in actions {
            self.act(action, event_loop);
        }
        // a Preview Width picked or ended reaches the backend and the game
        // as a resize would
        let top_size = self.top_size();
        if top_size != self.shown_top_size {
            self.shown_top_size = top_size;
            if let Some(backend) = &mut self.backend { backend.set_top_size(top_size); }
            if let Some(mouse) = self.game.as_mut().and_then(|game| game.system.aim_mouse.as_mut()) { mouse.cancel_menu_touch(); }
        }
        overlay
    }

    /// the screens with the native renderer's pictures where it has them.
    fn with_native(&mut self, top: Picture, bottom: Picture) -> (Picture, Picture) {
        let (Some(native), Some(game)) = (&mut self.native, &mut self.game) else { return (top, bottom) };
        let scale = game.system.gpu.scale();
        let layout = self.layout.screens();
        let mut screens = [(Screen::Bottom, bottom), (Screen::Top, top)];
        for (screen, picture) in &mut screens {
            let hidden = if *screen == Screen::Top { zakuro_gpu::ScreenLayout::BottomOnly } else { zakuro_gpu::ScreenLayout::TopOnly };
            if layout == hidden {
                continue;
            }
            // as large as the emulator's, so the presenter treats both the same
            let size = [screen.width() * scale, screen.height() * scale];
            let is_old = game.system.gpu.is_old(*screen);
            match native.picture(*screen, size, is_old) {
                Ok(Some(gpu)) => *picture = ((std::sync::Arc::new(Vec::new()), size[0], size[1]), Some(gpu)),
                // `present` did not ask for one that isn't drawn
                Ok(None) if game.system.gpu.is_undrawn() => *picture = shown(&mut game.system, *screen),
                Ok(None) => {}
                Err(error) => {
                    log::error!("the native renderer preview failed: {error}");
                    self.native_failure = Some(error);
                    break;
                }
            }
        }
        let [(_, bottom), (_, top)] = screens;
        (top, bottom)
    }

    fn present(&mut self, event_loop: &ActiveEventLoop, host_rate: bool) {
        let _span = slow_frames::span(slow_frames::Kind::Present, 0, 0);
        let overlay = self.interface(event_loop);
        let blank = |screen: Screen| ((std::sync::Arc::new(Vec::new()), screen.width(), screen.height()), None);
        // the right eye's picture only while the 3D shows
        let stereo = self.active.stereo != settings::Stereo3d::Off;
        // the title's own at a frame's time, or one drawn in between the
        // last two, on every refresh of the display; fast forward shows the
        // title's own only
        let high_refresh = self.high_refresh();
        let in_between = host_rate;
        let real_only = high_refresh && self.fast_forwarding;
        let host_time = self.shown_host;
        let (top, bottom, right) = match &mut self.game {
            Some(game) if in_between => (
                shown_at_host_time(&mut game.system, Screen::Top, host_time),
                shown_at_host_time(&mut game.system, Screen::Bottom, host_time),
                stereo.then(|| shown_right_at_host_time(&mut game.system, host_time)).flatten(),
            ),
            Some(game) if real_only => (
                shown_real(&mut game.system, Screen::Top),
                shown_real(&mut game.system, Screen::Bottom),
                stereo.then(|| shown_right_real(&mut game.system)).flatten(),
            ),
            // the native renderer has both
            Some(game) if game.system.gpu.is_undrawn() => (blank(Screen::Top), blank(Screen::Bottom), None),
            Some(game) => (
                shown(&mut game.system, Screen::Top),
                shown(&mut game.system, Screen::Bottom),
                stereo.then(|| shown_right(&mut game.system)).flatten(),
            ),
            None => (blank(Screen::Top), blank(Screen::Bottom), None),
        };
        if in_between {
            // the next refresh a display's interval further through the
            // last two frames
            self.shown_host += self.host_step;
        }
        let right = right.unwrap_or_else(|| blank(Screen::Top));
        let (top, bottom) = self.with_native(top, bottom);
        let Some(backend) = &mut self.backend else { return };
        let (((top, top_width, top_height), top_gpu), ((bottom, bottom_width, bottom_height), bottom_gpu)) = (top, bottom);
        let ((right, right_width, right_height), right_gpu) = right;
        let result = backend.present(
            ScreenImage { width: top_width, height: top_height, pixels: &top, gpu: top_gpu },
            ScreenImage { width: bottom_width, height: bottom_height, pixels: &bottom, gpu: bottom_gpu },
            ScreenImage { width: right_width, height: right_height, pixels: &right, gpu: right_gpu },
            &overlay,
        );
        match result {
            Ok(()) | Err(PresentError::OutOfDate) => {}
            Err(error) => {
                log::error!("presentation failed: {error}");
                event_loop.exit();
            }
        }
    }
}

/// what the multiplayer window shows of Download Play, the offers in the room and where the guest is
fn download_play_view(guest: &zakuro_core::download_play::Guest, members: &[zakuro_core::room::Member], library: &Library) -> menus::DlpView {
    use zakuro_core::download_play::Phase;
    let offers = guest
        .offers()
        .iter()
        .map(|heard| {
            let offer = &heard.offer;
            let smdh = library::Smdh::parse(&offer.smdh);
            let own = library.children.iter().any(|own| own.title_id == offer.child);
            let blocked = if offer.guests >= offer.most {
                Some("The host's game takes no more guests.".to_owned())
            } else if !offer.sends_child && !own {
                Some(
                    "The game to download is encrypted on the card, so either player needs a decrypted copy of it: \
                     decrypt the .cia in the card's Download Play partition with GodMode9 and put it in the games folder."
                        .to_owned(),
                )
            } else {
                None
            };
            menus::OfferView {
                child: offer.child,
                title: smdh.as_ref().map(|smdh| smdh.name.clone()).filter(|name| !name.is_empty()).unwrap_or_else(|| format!("{:016X}", offer.child)),
                host: members.iter().find(|member| member.mac == heard.host).map(|member| member.nickname.clone()).unwrap_or_default(),
                icon: smdh.map(|smdh| smdh.icon),
                guests: offer.guests,
                most: offer.most,
                blocked,
            }
        })
        .collect();
    let doing = guest.phase().map(|phase| match phase {
        Phase::Asking => ("Asking the host to join.".to_owned(), None),
        Phase::Waiting => ("Joined. The game downloads once the host starts it.".to_owned(), None),
        Phase::Receiving { got, total } => ("Downloading the game.".to_owned(), Some(*got as f32 / (*total).max(1) as f32)),
        Phase::Ready => ("Ready. Waiting for the host to start the game.".to_owned(), None),
        Phase::Begun { .. } => ("Starting the game.".to_owned(), None),
        Phase::Failed(why) => (why.clone(), None),
    });
    menus::DlpView { offers, doing }
}

/// a screen's picture at a host time, straight from the GPU when it shares
/// the renderer's device: the title's own at a frame's time, or one drawn in
/// between the last two at the fraction of the way from the older.
fn shown_at_host_time(system: &mut System, screen: Screen, host_time: Duration) -> (zakuro_core::Screen, Option<GpuScreen>) {
    let (gpu, _) = system.gpu_picture_at_host_time(screen, false, host_time);
    if let Some(gpu) = gpu {
        let scale = system.gpu.scale();
        return ((std::sync::Arc::new(Vec::new()), screen.width() * scale, screen.height() * scale), Some(gpu));
    }
    (system.read_screen_scaled(screen), None)
}

/// the top screen's picture at a host time for the right eye, when the
/// title draws that picture in 3D: none, and so the left eye's picture to
/// both, while a menu is shown flat or the right eye was not drawn.
fn shown_right_at_host_time(system: &mut System, host_time: Duration) -> Option<(zakuro_core::Screen, Option<GpuScreen>)> {
    if !system.draws_in_3d_at_host_time(host_time) {
        return None;
    }
    let (gpu, _) = system.gpu_picture_at_host_time(Screen::Top, true, host_time);
    if let Some(gpu) = gpu {
        let scale = system.gpu.scale();
        return Some(((std::sync::Arc::new(Vec::new()), Screen::Top.width() * scale, Screen::Top.height() * scale), Some(gpu)));
    }
    system.read_right_eye_scaled().map(|screen| (screen, None))
}

/// a screen's own newest picture with none drawn in between, for fast
/// forward, which shows the title's frames only.
fn shown_real(system: &mut System, screen: Screen) -> (zakuro_core::Screen, Option<GpuScreen>) {
    if let Some(gpu) = system.gpu_screen_real(screen) {
        let scale = system.gpu.scale();
        return ((std::sync::Arc::new(Vec::new()), screen.width() * scale, screen.height() * scale), Some(gpu));
    }
    (system.read_screen_scaled(screen), None)
}

/// the top screen's own newest picture for the right eye, with none drawn
/// in between.
fn shown_right_real(system: &mut System) -> Option<(zakuro_core::Screen, Option<GpuScreen>)> {
    if let Some(gpu) = system.gpu_right_eye_real() {
        let scale = system.gpu.scale();
        return Some(((std::sync::Arc::new(Vec::new()), Screen::Top.width() * scale, Screen::Top.height() * scale), Some(gpu)));
    }
    system.read_right_eye_scaled().map(|screen| (screen, None))
}

/// a screen as the presenter takes it, straight from the GPU when it shares
/// the renderer's device and the GPU drew what the screen shows, else its
/// pixels.
fn shown(system: &mut System, screen: Screen) -> (zakuro_core::Screen, Option<GpuScreen>) {
    if let Some(gpu) = system.gpu_screen(screen) {
        let scale = system.gpu.scale();
        return ((std::sync::Arc::new(Vec::new()), screen.width() * scale, screen.height() * scale), Some(gpu));
    }
    (system.read_screen_scaled(screen), None)
}

/// the top screen's picture for the right eye, like shown gives the screens, when the game draws in 3D
fn shown_right(system: &mut System) -> Option<(zakuro_core::Screen, Option<GpuScreen>)> {
    if let Some(gpu) = system.gpu_right_eye() {
        let scale = system.gpu.scale();
        return Some(((std::sync::Arc::new(Vec::new()), Screen::Top.width() * scale, Screen::Top.height() * scale), Some(gpu)));
    }
    system.read_right_eye_scaled().map(|screen| (screen, None))
}

/// keeps the renderer kind referenced even when a backend feature is off
const _: RendererKind = RendererKind::Software;

/// the top screen's width at its height of 240 that fills a window w/ the
/// screens laid out as arrangement says, from the console's 5:3 to 32:9.
/// the bottom screen alone keeps the console's.
fn fit_top_size(width: u32, height: u32, arrangement: zakuro_gpu::ScreenLayout, orientation: zakuro_gpu::ScreenOrientation) -> TopSize {
    use zakuro_gpu::{ScreenLayout, ScreenOrientation};
    if width == 0 || height == 0 || arrangement == ScreenLayout::BottomOnly {
        return TopSize::NATIVE;
    }
    let (width, height) = match orientation {
        ScreenOrientation::East | ScreenOrientation::West => (height as f32, width as f32),
        _ => (width as f32, height as f32),
    };
    let aspect = width / height;
    let across = 240.0 * aspect;
    let (wide, tall) = match arrangement {
        ScreenLayout::TopOnly => (across, 400.0 / aspect),
        ScreenLayout::Stacked => (2.0 * across, 400.0 / aspect - 240.0),
        ScreenLayout::SideBySide => (across - 320.0, 720.0 / aspect),
        ScreenLayout::LargeTop => (across - 160.0, 560.0 / aspect),
        ScreenLayout::BottomOnly => return TopSize::NATIVE,
    };
    if wide >= TopSize::NATIVE.width {
        wide.min(240.0 * 32.0 / 9.0).into()
    } else {
        TopSize { height: tall.clamp(240.0, 300.0), ..TopSize::NATIVE }
    }
}

fn scripted_screen_arrangement(layout: Screens, fallback: bool) -> Screens {
    if fallback { Screens::LargeTop } else { layout }
}

/// gives the running game the HUD's and portraits' size and the camera's place.
fn show_view(mouse: &mut zakuro_core::aim_mouse::AimMouse, shown: &preferences::Presentation) {
    mouse.hud_scale = shown.hud_scale;
    mouse.portrait_scale = shown.portrait_scale;
    mouse.land_camera_distance = shown.land_camera_distance();
    mouse.field_of_view = shown.field_of_view();
}

/// turns Kid Icarus's bottom-screen parts on the top screen off for Dual
/// Screen Mode, which shows the console's two screens, or on, each unless
/// its environment flag is 0 (ADR 0004); whether any changed.
fn set_screen_mode(mouse: &mut zakuro_core::aim_mouse::AimMouse, dual: bool) -> bool {
    let on = |flag: &str| !dual && std::env::var(flag).map_or(true, |value| value != "0");
    let before = (mouse.narration_on_top, mouse.mirror_bottom, mouse.pause_on_top, mouse.cauldron_on_top, mouse.menus_on_top);
    // the narration, the hearts, item box and power icon, the pause menu, the Fiend's Cauldron's two
    // screens and the Scripted Menus' controls, where the mouse touches them
    mouse.narration_on_top = on("ZAKURO_NARRATION_TOP");
    mouse.mirror_bottom = on("ZAKURO_MIRROR_BOTTOM");
    mouse.pause_on_top = on("ZAKURO_PAUSE_TOP");
    mouse.cauldron_on_top = on("ZAKURO_CAULDRON_TOP");
    mouse.menus_on_top = on("ZAKURO_MENUS_TOP");
    before != (mouse.narration_on_top, mouse.mirror_bottom, mouse.pause_on_top, mouse.cauldron_on_top, mouse.menus_on_top)
}

/// wires mouse-aiming and port hooks to the recompiled library.
/// hooks natively compiled into the library (ABI >= 9) run in-place inside
/// recompiled code without forcing their functions into the interpreter;
/// older libraries or uncompiled hook addresses fall back to `interpret_at`.
/// a lib missing a fallback hook's function is dropped and all of the game
/// interpreted; returns whether the recompiled code is kept.
fn interpret_aim_stops(system: &mut zakuro_core::System) -> bool {
    let build = system.build;
    let Some(library) = &mut system.recompiled else { return false };
    let mut native = 0usize;
    let mut interpreted = 0usize;
    let mut unplaced = Vec::new();
    for address in zakuro_core::aim_mouse::hook_addresses(build) {
        let game = build.game(address);
        if library.has_hook(game) {
            native += 1;
        } else if library.interpret_at(game) == 0 {
            unplaced.push(format!("USA {address:#010X} (game {game:#010X})"));
        } else {
            interpreted += 1;
        }
    }
    if unplaced.is_empty() {
        log::info!("recompiled hooks: {native} native in-place, {interpreted} via interpreter fallback");
        return true;
    }
    log::warn!("the recompiled code lacks a function mouse aiming stops in, interpreting all of it: {}", unplaced.join(", "));
    system.recompiled = None;
    false
}

/// Convert the same logical bounds used by Controls hit testing into egui points.
fn controls_rect([x, y, w, h]: [f32; 4], screen_width: f32, pixels: f32, [left, top, width, height]: [f32; 4]) -> egui::Rect {
    let sx = w / screen_width / pixels;
    let sy = h / 240.0 / pixels;
    egui::Rect::from_min_size(egui::pos2(x / pixels + left * sx, y / pixels + top * sy), egui::vec2(width * sx, height * sy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zakuro_core::aim_mouse::{NavigationDirection, NavigationLink, QuadRole};

    #[test]
    fn controls_scrollbar_uses_the_canvas_width_on_both_screens() {
        for width in [320.0, 400.0, 480.0] {
            let rect = controls_rect([10.0, 40.0, 3.0 * width, 720.0], width, 2.0, [180.0, 50.0, 12.0, 60.0]);
            assert_eq!(rect.min, egui::pos2(275.0, 95.0));
            assert_eq!(rect.size(), egui::vec2(18.0, 90.0));
        }
    }

    #[test]
    fn scripted_fallback_places_the_small_touch_screen_at_the_lower_right() {
        for layout in Screens::ALL {
            assert_eq!(scripted_screen_arrangement(layout, false), layout);
            assert_eq!(scripted_screen_arrangement(layout, true), Screens::LargeTop);
        }
        let arrangement = scripted_screen_arrangement(Screens::TopOnly, true).screens();
        let (top, bottom) = layout(1120, 480, arrangement, zakuro_gpu::ScreenOrientation::North, 400.0, false);
        let (top, bottom) = (top.unwrap(), bottom.unwrap());
        assert_eq!([top.x, top.y, top.width, top.height], [0.0, 0.0, 800.0, 480.0]);
        assert_eq!([bottom.x, bottom.y, bottom.width, bottom.height], [800.0, 240.0, 320.0, 240.0]);
    }

    /// a fresh folder for one test's `menu-layout.toml`.
    fn temp_data_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zakuro-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder for the test's layout");
        dir
    }

    /// a layout's Scripted Menu edits as indices, from the editor's view of
    /// the data folder: the port's with the saved edits over it.
    /// the port's Retreat Dialog and Midstage Loading, as saving them
    /// writes nothing.
    fn port_dialog() -> DialogRules {
        layout_file::ruled_from(&default_layout().screens)
    }

    fn port_loading() -> LoadingRules {
        layout_file::ruled_from(&default_layout().screens)
    }

    fn editor_start(dir: &Path) -> StartLayout {
        StartLayout::of(editor_layout(&Some(dir.to_path_buf())).expect("the layout is read"))
    }

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
    }

    /// the port's Pause rules, as the editor starts with them.
    fn port_pause() -> PauseRules {
        layout_file::ruled_from(&default_layout().screens)
    }

    /// the port's Scripted Menu edits, as the editor starts with them.
    fn port_scripted() -> layout_file::Scripted {
        StartLayout::of(default_layout()).scripted
    }

    #[test]
    fn saved_layout_round_trips_rules_layers_navigation_and_hidden() {
        let dir = temp_data_dir("layout-round-trip");
        let mut rules = PauseRules::default();
        rules.rule_mut(QuadRole::Center).offset[0] = 60.0;
        rules.rule_mut(QuadRole::LeftButton).scale = zakuro_core::aim_mouse::ScaleMode::Fit;
        rules.rule_mut(QuadRole::Corner).visible = false;
        let mut scripted = port_scripted();
        let moved = layout_file::legacy_rule(13, 0, [7.0, 8.0, 90.0, 40.0]);
        scripted.overrides.retain(|&(screen, part, _)| (screen, part) != (13, 0));
        scripted.overrides.push((13, 0, moved));
        scripted.navigation = vec![
            NavigationLink { screen: 13, from: 0, direction: NavigationDirection::Up, to: 2 },
            NavigationLink { screen: 13, from: 2, direction: NavigationDirection::Left, to: 2 },
            NavigationLink { screen: 5, from: 1, direction: NavigationDirection::Down, to: 0 },
        ];
        scripted.hidden = vec![(13, 5), (5, 2)];
        let mut cauldron = CauldronRules::default();
        cauldron.rule_mut(zakuro_core::aim_mouse::CauldronRole::Back).visible = false;
        let top = cauldron.rule_mut(zakuro_core::aim_mouse::CauldronRole::Top);
        (top.offset, top.size) = ([20.0, 30.0], [150.0, 100.0]);
        let mut dialog = DialogRules::default();
        dialog.panel.offset = [20.0, 20.0];
        dialog.panel.size = [160.0, 120.0];
        dialog.span.visible = false;
        let path = save_layout(&Some(dir.clone()), rules, dialog, cauldron, port_loading(), &scripted, &[]).expect("the layout is written");
        assert_eq!(path, layout_path(&Some(dir.clone())));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("screen = \"Arms Altar\"") && !text.contains("part ="), "the edits are saved by name: {text}");
        let loaded = load_layout(&Some(dir.clone())).expect("the layout is read");
        assert!(loaded.dialog.is_none() && loaded.pause.is_none() && loaded.cauldron.is_none(), "the Rust-placed Screens' Layers are kept by name");
        let start = editor_start(&dir);
        assert_eq!(start.pause, rules);
        assert_eq!(start.cauldron, cauldron);
        assert_eq!(start.dialog, dialog);
        assert!(start.scripted.overrides.iter().any(|&(screen, part, rule)| (screen, part) == (13, 0) && rule == moved));
        let mut hidden = start.scripted.hidden.clone();
        hidden.sort_unstable();
        assert_eq!(hidden, vec![(5, 2), (13, 5)]);
        let mut links = start.scripted.navigation.clone();
        let mut wanted = scripted.navigation.clone();
        links.sort_by_key(|link| (link.screen, link.from, link.to));
        wanted.sort_by_key(|link| (link.screen, link.from, link.to));
        assert_eq!(links, wanted);
        assert!(full_layout_path(&Some(dir.clone())).exists(), "the whole layout is written beside it");
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    /// the Midstage Loading's Layers are kept by name with the layout, only
    /// what differs from the port's; a file without them follows the port.
    #[test]
    fn a_layout_keeps_the_midstage_loading_rules() {
        use zakuro_core::aim_mouse::LoadingRole;
        let dir = temp_data_dir("layout-loading");
        let port: LoadingRules = layout_file::ruled_from(&default_layout().screens);
        let mut loading = port;
        loading.rule_mut(LoadingRole::Orb).visible = false;
        loading.rule_mut(LoadingRole::Progress).offset = [10.0, 20.0];
        let path = save_layout(&Some(dir.clone()), PauseRules::default(), port_dialog(), CauldronRules::default(), loading, &port_scripted(), &[]).expect("the layout is written");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("screen = \"Midstage Loading\"") && text.contains("key = \"loading-orb\"") && !text.contains("key = \"tip-bar\""), "{text}");
        assert_eq!(editor_start(&dir).loading, loading);
        let mut file: toml::Table = text.parse().unwrap();
        file["screens"].as_array_mut().unwrap().retain(|screen| screen["screen"].as_str() != Some("Midstage Loading"));
        std::fs::write(&path, toml::to_string(&file).unwrap()).unwrap();
        assert_eq!(editor_start(&dir).loading, port, "a file without them follows the port");
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    /// a file from before ADR 0019's step 5 kept the Loading's and the
    /// Dialog's rules whole: edited ones are read as Layer rules placing
    /// them the same, unedited ones follow the port.
    #[test]
    fn an_older_layouts_loading_and_dialog_rules_are_converted() {
        use zakuro_core::aim_mouse::{LoadingRole, PlacementRule, RuleScale};
        let dir = temp_data_dir("layout-legacy-ruled");
        let moved = PlacementRule { from: [164.6, 73.3, 64.0, 64.0], to: [300.0, 100.0, 40.0, 40.0], anchor: 1.0, anchor_y: 0.0, scale: RuleScale::Narrow, visible: true };
        let defaults = LegacyLoadingRules::default();
        let old = LegacyLoadingRules::from(vec![defaults.rule(LoadingRole::TipBar), defaults.rule(LoadingRole::Tip), moved]);
        #[derive(serde::Serialize)]
        struct Old { loading: LegacyLoadingRules, dialog: LegacyDialogRules }
        std::fs::write(layout_path(&Some(dir.clone())), toml::to_string(&Old { loading: old, dialog: LegacyDialogRules::default() }).unwrap()).unwrap();
        let start = editor_start(&dir);
        for widen in [0.8, 1.0, 1.0675, 1.4, 2.1325] {
            let want = moved.placement(widen).to;
            let got = start.loading.rule(LoadingRole::Orb).squeezed(widen);
            assert!(want.iter().zip(got).all(|(a, b)| (a - b).abs() < 1e-3), "{widen}: {want:?} {got:?}");
        }
        assert_eq!(start.dialog, layout_file::ruled_from::<DialogRules>(&default_layout().screens), "an unedited dialog follows the port");
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    /// an older layout's Cauldron rules, saved before its hearts had a
    /// role and with Back hidden, load with the hearts' default, and the
    /// edit becomes the Fiend's Cauldron's Layers' (ADR 0019, step 5).
    #[test]
    fn an_older_cauldron_layout_without_the_hearts_still_loads() {
        use zakuro_core::aim_mouse::CauldronRole;
        let dir = temp_data_dir("layout-before-hearts");
        let mut cauldron = LegacyCauldronRules::default();
        cauldron.rule_mut(CauldronRole::Back).visible = false;
        #[derive(serde::Serialize)]
        struct Older { cauldron: LegacyCauldronRules }
        let mut file: toml::Table = toml::to_string(&Older { cauldron }).unwrap().parse().unwrap();
        file["cauldron"].as_array_mut().expect("the Cauldron's rules are a list").pop();
        std::fs::write(layout_path(&Some(dir.clone())), toml::to_string(&file).unwrap()).unwrap();
        let loaded = load_layout(&Some(dir.clone())).expect("the old layout is read").cauldron.expect("its Cauldron rules are kept");
        assert!(!loaded.rule(CauldronRole::Back).visible);
        assert_eq!(loaded.rule(CauldronRole::Hearts), LegacyCauldronRules::default().rule(CauldronRole::Hearts));
        let start = editor_start(&dir).cauldron;
        assert!(!start.rule(CauldronRole::Back).visible, "the edit is kept");
        // an edited set is kept whole, so the hearts go where that layout's
        // other parts leave room for them, not to the port's corner now
        assert_eq!(start.rule(CauldronRole::Hearts), LegacyCauldronRules::default().rules().rule(CauldronRole::Hearts));
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    /// a layout that leaves the Retreat Dialog as the port has it writes
    /// nothing of it, and loads the port's.
    #[test]
    fn a_layout_without_retreat_dialog_edits_follows_the_port() {
        let dir = temp_data_dir("layout-before-dialog");
        let mut pause = PauseRules::default();
        pause.rule_mut(QuadRole::Center).offset[0] = 60.0;
        let path = save_layout(&Some(dir.clone()), pause, port_dialog(), CauldronRules::default(), port_loading(), &port_scripted(), &[]).expect("the layout is written");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("Retreat Dialog") && !text.contains("[dialog"), "{text}");
        let start = editor_start(&dir);
        assert_eq!(start.pause, pause);
        assert_eq!(start.dialog, port_dialog());
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    #[test]
    fn layer_orders_and_names_are_saved_with_the_layout() {
        let dir = temp_data_dir("layout-orders");
        let mut scripted = port_scripted();
        let orders = vec![(24, vec![3, 0, 1, 2]), (12, vec![1, 0])];
        scripted.orders.retain(|(screen, _)| ![24, 12].contains(screen));
        scripted.orders.extend(orders.iter().cloned());
        scripted.names.retain(|name| name.screen != 24);
        scripted.names.push(menus::EditorName { screen: 24, part: 3, name: "Palutena".to_owned() });
        save_layout(&Some(dir.clone()), PauseRules::default(), port_dialog(), CauldronRules::default(), port_loading(), &scripted, &[])
            .expect("the layout with orders is written");
        let start = editor_start(&dir);
        assert!(start.scripted.names.contains(&menus::EditorName { screen: 24, part: 3, name: "Palutena".to_owned() }), "the layer name did not come back");
        for order in orders {
            assert!(start.scripted.orders.contains(&order), "the order {order:?} did not come back");
        }
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    /// a Scripted layer hidden without ever being moved is saved on its
    /// own, by name, without a rule.
    #[test]
    fn a_hidden_layer_is_saved_without_a_move() {
        let dir = temp_data_dir("layout-hidden");
        let mut scripted = port_scripted();
        scripted.hidden.push((4, 1));
        save_layout(&Some(dir.clone()), port_pause(), port_dialog(), layout_file::ruled_from(&default_layout().screens), port_loading(), &scripted, &[])
            .expect("the layout with only a hidden layer is written");
        let saved = load_layout(&Some(dir.clone())).expect("the layout is read");
        assert_eq!(saved.screens.len(), 1, "only the edit is kept: {:?}", saved.screens);
        let entry = &saved.screens[0].layers[0];
        assert_eq!(saved.screens[0].screen, "Other");
        assert_eq!((entry.visible, entry.anchor), (Some(false), None), "hiding a layer wrote a move");
        assert!(editor_start(&dir).scripted.hidden.contains(&(4, 1)), "the hidden layer did not come back");
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    /// every Screen's Layers are grouped in the editor's list: each is
    /// in one folder, but for the hint, the leftover the pieces were cut from,
    /// and Together's Back picture.
    #[test]
    fn every_menus_layers_are_in_folders() {
        use zakuro_core::aim_mouse::{scripted_layer_keys, scripted_screen_named, scripted_screen_name, RuledLayers};
        const ALONE: &[&str] = &["hint", "hint-strip", "MenDemoBt0000", "top-screen", "details-card", "MenOnlineTopUp0004"];
        // folders from before the rest were sorted, whose Layers move together
        const LINKED: &[&str] = &["Toggles", "Volume Sliders", "Tile board"];
        let (scripted, missing) = layout_file::to_runtime(&default_layout().screens);
        assert!(missing.is_empty(), "a folder names a Layer the port does not have: {missing:?}");
        fn ruled<T: RuledLayers>() -> (&'static str, Vec<String>) {
            (T::SCREEN, T::LAYERS.iter().map(|&(key, _)| key.to_owned()).collect())
        }
        // Idol Toss is registered twice and saved once
        let mut screens: Vec<(&str, Vec<String>)> = (0..).map_while(|screen| Some((screen, scripted_screen_name(screen)?)))
            .filter(|&(screen, name)| scripted_screen_named(name) == Some(screen))
            .map(|(screen, name)| (name, scripted_layer_keys(screen))).collect();
        screens.extend([ruled::<PauseRules>(), ruled::<DialogRules>(), ruled::<LoadingRules>(), ruled::<CauldronRules>()]);
        for (name, keys) in screens {
            let screen = layout_file::folder_screen(name).expect("it keeps folders");
            let folders: Vec<_> = scripted.folders.iter().filter(|folder| folder.screen == screen).collect();
            for (at, folder) in folders.iter().enumerate() {
                assert!(!folder.linked || LINKED.contains(&folder.name.as_str()), "{name}: {}'s pieces still move alone", folder.name);
                assert!(!folders[..at].iter().any(|other| other.name == folder.name), "{name} has two folders named {}", folder.name);
            }
            for (part, key) in keys.into_iter().enumerate() {
                let count = folders.iter().filter(|folder| folder.parts.contains(&part)).count();
                assert!(count == 1 || (count == 0 && ALONE.contains(&key.as_str())), "{name}: {key} is in {count} folders");
            }
        }
    }

    /// the editor's layer folders come back with the layout they were saved in.
    #[test]
    fn layer_folders_are_saved_with_the_layout() {
        let dir = temp_data_dir("layout-folders");
        let mut scripted = port_scripted();
        let pause = layout_file::folder_screen("Pause").expect("Pause keeps folders");
        let folders = vec![
            menus::EditorFolder { screen: 26, name: "Top".to_owned(), parts: vec![12, 15], linked: true, collapsed: false },
            menus::EditorFolder { screen: 14, name: "Folder 1".to_owned(), parts: vec![3], linked: false, collapsed: true },
            menus::EditorFolder { screen: pause, name: "Rows".to_owned(), parts: vec![8, 9], linked: true, collapsed: false },
        ];
        scripted.folders.retain(|folder| ![26, 14, pause].contains(&folder.screen));
        scripted.folders.extend(folders.iter().cloned());
        save_layout(&Some(dir.clone()), PauseRules::default(), port_dialog(), CauldronRules::default(), port_loading(), &scripted, &[])
            .expect("the layout with folders is written");
        let start = editor_start(&dir);
        for folder in folders {
            assert!(start.scripted.folders.contains(&folder), "the folder {folder:?} did not come back");
        }
        let saved = load_layout(&Some(dir.clone())).expect("the layout is read");
        assert_eq!(saved.screens.iter().filter(|saved| saved.screen == "Pause").count(), 1, "Pause's rules and folders are one entry");
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    /// opening a folder and saving keeps the port's folders the port's.
    #[test]
    fn an_opened_folder_is_no_edit() {
        let dir = temp_data_dir("layout-open-folder");
        let mut scripted = port_scripted();
        for folder in &mut scripted.folders { folder.collapsed = false; }
        save_layout(&Some(dir.clone()), port_pause(), port_dialog(), layout_file::ruled_from(&default_layout().screens), port_loading(), &scripted, &[])
            .expect("the layout is written");
        let saved = load_layout(&Some(dir.clone())).expect("the layout is read");
        assert!(saved.screens.is_empty(), "nothing was edited: {:?}", saved.screens);
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    /// an index-keyed file, written before Pause rules were kept, is
    /// converted once: its edited Screen's moves by key, the rest the port's.
    #[test]
    fn an_index_keyed_layout_is_converted_once() {
        let dir = temp_data_dir("layout-legacy");
        std::fs::write(
            layout_path(&Some(dir.clone())),
            "[[layers]]\nscreen = 13\npart = 0\nto = [1.0, 2.0, 3.0, 4.0]\n",
        )
        .expect("the old layout is written");
        let loaded = load_layout(&Some(dir.clone())).expect("the old layout is read");
        assert!(loaded.legacy() && loaded.pause.is_none());
        let start = editor_start(&dir);
        let &(.., rule) = start.scripted.overrides.iter().find(|&&(screen, part, _)| (screen, part) == (13, 0)).expect("the move is kept");
        assert!(close(rule.resolve(400.0), [1.0, 2.0, 3.0, 4.0]));
        assert_eq!(start.pause, layout_file::ruled_from(&default_layout().screens), "the port's Pause rules");
        assert!(start.scripted.overrides.iter().any(|&(screen, ..)| screen == 2), "the untouched Main Menu is the port's");
        // the next Save writes names only
        save_layout(&Some(dir.clone()), start.pause, start.dialog, start.cauldron, start.loading, &start.scripted, &start.missing).expect("saved again");
        let again = load_layout(&Some(dir.clone())).unwrap();
        assert!(!again.legacy() && again.screens.iter().any(|saved| saved.screen == "Arms Altar"));
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    /// Pause rules written before visibility existed load every rule shown.
    #[test]
    fn old_pause_rules_without_visibility_stay_visible() {
        let dir = temp_data_dir("layout-legacy-pause");
        let rule = "from = [0.0, 0.0, 320.0, 240.0]\nto = [0.0, 0.0, 400.0, 240.0]\nanchor = 0.5\nscale = \"Narrow\"\n";
        let mut text = String::new();
        for name in ["span", "center", "left", "right", "corner"] {
            text.push_str(&format!("[pause.{name}]\n{rule}\n"));
        }
        std::fs::write(layout_path(&Some(dir.clone())), text).expect("the old layout is written");
        let loaded = load_layout(&Some(dir.clone())).expect("the old layout is read");
        let rules = loaded.pause.expect("the old Pause rules");
        assert!([rules.span, rules.center, rules.left, rules.right, rules.corner].iter().all(|rule| rule.visible), "old rules were hidden");
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    /// the port's layout is built in, by name, and moves the Main Menu's buttons.
    #[test]
    fn the_ports_layout_is_the_default() {
        let layout = default_layout();
        assert!(!layout.legacy(), "kiu/menu-layout.toml is saved by name");
        assert_eq!(layout.splits, Some(layout_file::SPLITS_KNOWN), "it places the split Layers itself");
        assert!(layout.screens.iter().any(|saved| saved.screen == "Main Menu" && saved.layers.iter().any(|entry| entry.anchor.is_some())), "the Main Menu keeps its moves");
        assert!(layout.pause.is_none() && layout.cauldron.is_none() && layout.loading.is_none() && layout.dialog.is_none());
        for screen in layout_file::RULED_SCREENS {
            assert!(layout.screens.iter().any(|saved| saved.screen == screen), "{screen} is kept by name");
        }
        let (_, missing) = layout_file::to_runtime(&layout.screens);
        assert!(missing.is_empty(), "the port's layout names only what the port has: {missing:?}");
    }

    /// an editor with no saved layout yet starts from the port's.
    #[test]
    fn a_missing_layout_is_the_ports() {
        let dir = std::env::temp_dir().join(format!("zakuro-layout-missing-{}", std::process::id()));
        assert_eq!(editor_start(&dir).scripted, port_scripted());
    }

    /// an index-keyed layout saved from the editor before the Cauldron,
    /// Chapter Select and the Armory changed shows the port's layout for
    /// them in the editor, and keeps a Screen the user moved.
    #[test]
    fn an_old_saved_layout_follows_the_ports_new_screens() {
        let screen = |layout: &SavedLayout, name: &str| layout.screens.iter().find(|saved| saved.screen == name).cloned();
        let defaults = over_defaults(SavedLayout::default(), default_layout());
        for edit in [false, true] {
            let mut old: SavedLayout = toml::from_str(include_str!("testdata/menu-layout-before-pr61.toml")).expect("the old layout parses");
            if edit { old.layers.push(SavedLayer { screen: 2, part: 0, to: [1.0, 2.0, 3.0, 4.0] }); }
            let merged = over_defaults(old, default_layout());
            for name in ["Chapter Select", "Armory — Powers", "Armory — Weapons", "Armory — Categories"] {
                assert_eq!(screen(&merged, name).map(|saved| saved.layers), screen(&defaults, name).map(|saved| saved.layers), "{name} follows the port");
            }
            assert_eq!(screen(&merged, "Fiend's Cauldron").map(|saved| saved.layers), screen(&defaults, "Fiend's Cauldron").map(|saved| saved.layers), "the Cauldron follows the port");
            let (scripted, _) = layout_file::to_runtime(&merged.screens);
            let kept = scripted.overrides.iter().any(|&(at, part, rule)| (at, part) == (2, 0) && close(rule.resolve(400.0), [1.0, 2.0, 3.0, 4.0]));
            assert_eq!(kept, edit, "an edited Screen is kept");
        }
    }

    /// a layout saved now keeps its untouched layers following the port
    /// when the port's layout changes again, and its edits as they are.
    #[test]
    fn a_saved_layout_follows_later_port_changes_where_unedited() {
        let dir = temp_data_dir("layout-base");
        let defaults = default_layout();
        let mut cauldron: CauldronRules = layout_file::ruled_from(&defaults.screens);
        cauldron.rule_mut(zakuro_core::aim_mouse::CauldronRole::Top).offset[0] += 7.0;
        let mut scripted = port_scripted();
        // the user moves one Main Menu layer
        let (_, _, rule) = scripted.overrides.iter_mut().find(|(screen, ..)| *screen == 2).unwrap();
        rule.offset[0] += 3.0;
        let edited = *rule;
        save_layout(&Some(dir.clone()), layout_file::ruled_from(&defaults.screens), layout_file::ruled_from(&defaults.screens), cauldron, layout_file::ruled_from(&defaults.screens), &scripted, &[])
            .expect("the layout is saved");
        // the port moves every other Main Menu layer and its Cauldron later
        let mut later = default_layout();
        let main = later.screens.iter_mut().find(|saved| saved.screen == "Main Menu").unwrap();
        for entry in main.layers.iter_mut().filter_map(|entry| entry.offset.as_mut()) { entry[1] += 5.0; }
        let pot = later.screens.iter_mut().find(|saved| saved.screen == "Fiend's Cauldron").unwrap();
        pot.layers.iter_mut().find(|entry| entry.key == "bar").and_then(|entry| entry.offset.as_mut()).unwrap()[1] += 3.0;
        let later_cauldron: CauldronRules = layout_file::ruled_from(&later.screens);
        let (later_scripted, _) = layout_file::to_runtime(&later.screens);
        let merged = over_defaults(load_layout(&Some(dir.clone())).unwrap(), later);
        let (merged_scripted, _) = layout_file::to_runtime(&merged.screens);
        let main_menu = |scripted: &layout_file::Scripted| -> Vec<(usize, LayerRule)> {
            scripted.overrides.iter().filter(|(screen, ..)| *screen == 2).map(|&(_, part, rule)| (part, rule)).collect()
        };
        for (part, rule) in main_menu(&merged_scripted) {
            if rule == edited { continue; }
            assert!(main_menu(&later_scripted).contains(&(part, rule)), "the untouched layer {part} follows the port");
        }
        assert!(main_menu(&merged_scripted).iter().any(|&(_, rule)| rule == edited), "the edited layer is kept");
        use zakuro_core::aim_mouse::CauldronRole;
        let merged_cauldron: CauldronRules = layout_file::ruled_from(&merged.screens);
        assert_eq!(merged_cauldron.rule(CauldronRole::Top), cauldron.rule(CauldronRole::Top), "the edited Cauldron Layer is kept");
        assert_eq!(merged_cauldron.rule(CauldronRole::Bar), later_cauldron.rule(CauldronRole::Bar), "an untouched Cauldron Layer follows the port");
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    /// the committed layout, saved by name, is the index-keyed one it was
    /// converted from: the same box at 400 wide for every edit and where
    /// `seat_override` put it at 16:9 (427), 21:9 (560) and 32:9 (853), the
    /// same hidden layers, orders, links, folders and names. Chapter Select
    /// has been arranged anew in the Layout editor since, so it is left out:
    /// where its Layers go is the committed file's to say.
    #[test]
    fn the_committed_layout_is_the_index_keyed_one_by_name() {
        let mut old: SavedLayout = toml::from_str(include_str!("testdata/menu-layout-index-keyed.toml")).expect("the old layout parses");
        let new = default_layout();
        let (mut scripted, missing) = layout_file::to_runtime(&new.screens);
        assert!(missing.is_empty());
        let rearranged = [
            zakuro_core::aim_mouse::scripted_screen_named("Chapter Select").expect("Chapter Select"),
            zakuro_core::aim_mouse::scripted_screen_named("Chapter Results").expect("Chapter Results"),
            zakuro_core::aim_mouse::scripted_screen_named("I'm Finished!").expect("I'm Finished!"),
        ];
        old.layers.retain(|layer| !rearranged.contains(&layer.screen));
        old.hidden.retain(|&(screen, _)| !rearranged.contains(&screen));
        old.orders.retain(|order| !rearranged.contains(&order.screen));
        old.navigation.retain(|link| !rearranged.contains(&link.screen));
        old.folders.retain(|folder| !rearranged.contains(&folder.screen));
        old.names.retain(|name| !rearranged.contains(&name.screen));
        scripted.overrides.retain(|&(screen, ..)| !rearranged.contains(&screen));
        scripted.hidden.retain(|&(screen, _)| !rearranged.contains(&screen));
        scripted.orders.retain(|&(screen, _)| !rearranged.contains(&screen));
        scripted.navigation.retain(|link| !rearranged.contains(&link.screen));
        scripted.folders.retain(|folder| !rearranged.contains(&folder.screen));
        scripted.names.retain(|name| !rearranged.contains(&name.screen));
        assert!(new.pause.is_none() && new.cauldron.is_none(), "Pause and the Cauldron are kept by name");
        // Check conversion separately from the redesigned Cauldron layout.
        let old_cauldron = old.cauldron.clone().expect("the old Cauldron");
        let cauldron = old_cauldron.rules();
        for role in zakuro_core::aim_mouse::CauldronRole::ALL {
            // Legacy files centred the dial at 33. The live source follows the
            // measured zero mark, independent of saved offsets and sizes.
            // They cut the board at the sides too; it is shown whole now.
            let source = match role {
                zakuro_core::aim_mouse::CauldronRole::Dial => [6.0, 30.0, 54.0, 54.0],
                zakuro_core::aim_mouse::CauldronRole::Top => [36.0, 22.0, 328.0, 190.0],
                _ => role.from(),
            };
            assert_eq!(old_cauldron.rule(role).from, source);
            for width in [320.0, 400.0, 427.0, 560.0, 853.0] {
                let widen: f32 = width / 400.0;
                let (want, got) = (old_cauldron.rule(role).placement(widen).to, cauldron.boxes(widen, 0.0)[role as usize].to);
                let first = if role.rides_the_bar() { 1 } else { 0 };
                assert!((first..4).all(|at| (want[at] - got[at]).abs() < 1e-3), "{role:?} at {width}: {want:?} {got:?}");
            }
        }
        // the Rust-placed Screens moved onto Layer rules place their
        // Layers where their older rules did, at every width (except Pause's
        // Back arrow, which was moved to the bottom-left corner with padding,
        // and Remove Display, which was moved right into the other)
        let (pause, dialog, loading): (PauseRules, DialogRules, LoadingRules) =
            (layout_file::ruled_from(&new.screens), layout_file::ruled_from(&new.screens), layout_file::ruled_from(&new.screens));
        let (old_pause, old_dialog, old_loading) = (old.pause.expect("the old Pause"), old.dialog.expect("the old dialog"), old.loading.expect("the old loading"));
        let mut expected_pause = old_pause.rules();
        expected_pause.rule_mut(QuadRole::Back).anchor = zakuro_core::aim_mouse::Anchor::try_from("bottom-left".to_string()).unwrap();
        expected_pause.rule_mut(QuadRole::Back).offset = [8.0, -6.0];
        expected_pause.rule_mut(QuadRole::Corner).anchor = zakuro_core::aim_mouse::Anchor::try_from("bottom-right".to_string()).unwrap();
        expected_pause.rule_mut(QuadRole::Corner).offset = [0.0, 0.0];
        let default_pause = PauseRules::default();
        for role in QuadRole::ROWS {
            *expected_pause.rule_mut(role) = default_pause.rule(role);
        }
        assert_eq!((pause, dialog, loading), (expected_pause, old_dialog.rules(), old_loading.rules()));
        // Pause's non-row parts are drawn from the same boxes as before; Option
        // rows were proportionally shrunk to fit seven visible rows.
        for role in zakuro_core::aim_mouse::QuadRole::ALL {
            if !QuadRole::ROWS.contains(&role) {
                assert_eq!(old_pause.rule(role).from, role.from(), "{role:?}");
            }
        }
        let unchanged = |role: &QuadRole| !matches!(role, QuadRole::Back | QuadRole::Corner) && !QuadRole::ROWS.contains(role);
        let old_rules: Vec<_> = zakuro_core::aim_mouse::QuadRole::ALL.into_iter().filter(unchanged).map(|role| old_pause.rule(role))
            .chain([old_dialog.span, old_dialog.panel])
            .chain(zakuro_core::aim_mouse::LoadingRole::ALL.map(|role| old_loading.rule(role))).collect();
        use zakuro_core::aim_mouse::RuledLayers;
        let new_rules: Vec<_> = QuadRole::ALL.into_iter().filter(unchanged).map(|role| pause.rule(role))
            .chain(dialog.rules()).chain(loading.rules()).collect();
        for width in [320.0, 400.0, 427.0, 560.0, 853.0] {
            let widen: f32 = width / 400.0;
            for (old, new) in old_rules.iter().zip(&new_rules) {
                let (want, got) = (old.placement(widen).to, new.squeezed(widen));
                assert!(want.iter().zip(got).all(|(a, b)| (a - b).abs() < 1e-3), "{width}: {want:?} {got:?}");
            }
        }
        let mut moved = Vec::new();
        // Other gained Hidden Options (MenOptionOtherBt0003) after its 4 Controls (0..4).
        // Controls gained 13 generated rows (MenOptionControlBt0010..=0022) after its 9 native Controls (0..9).
        let shift = |screen, part| match (screen, part) {
            (4, p) if p >= 4 => Some(p + 1),
            (5, p) if p >= 9 => Some(p + 13),
            _ => Some(part),
        };
        for layer in &old.layers {
            let Some(part) = shift(layer.screen, layer.part) else { continue };
            let &(.., rule) = scripted.overrides.iter().find(|&&(screen, kept, _)| (screen, kept) == (layer.screen, part))
                .unwrap_or_else(|| panic!("Screen {} layer {} lost its edit", layer.screen, layer.part));
            assert!(close(rule.resolve(400.0), layer.to), "Screen {} layer {}: {:?} is not {:?} at 400", layer.screen, layer.part, rule.resolve(400.0), layer.to);
            for width in [240.0 * 16.0 / 9.0, 560.0, 853.0] {
                let (now, was) = (rule.resolve(width), zakuro_core::aim_mouse::seat_override(layer.to, width));
                let most = now.iter().zip(was).map(|(a, b)| (a - b).abs()).fold(0.0_f32, f32::max);
                let screen = zakuro_core::aim_mouse::scripted_screen_name(layer.screen).unwrap_or("?");
                let key = zakuro_core::aim_mouse::scripted_layer_key(layer.screen, part).unwrap_or_default();
                if most > 0.05 {
                    moved.push(format!("{screen} | {key} | {:.0} | {} {} | {} | was x {:.1} w {:.1} → now x {:.1} w {:.1} (Δ {most:.1})",
                        width, rule.role.name(), rule.anchor.name(), rule.scale.name(), was[0], was[2], now[0], now[2]));
                }
            }
        }
        // and the Armory's Layers have the rules armory_rules gives
        let mut armory = 0;
        for name in ["Armory — Convert to Hearts", "Armory — Fuse Weapons", "Armory — Powers", "Armory — Weapons", "Armory — Categories"] {
            let screen = zakuro_core::aim_mouse::scripted_screen_named(name).expect("an Armory Screen");
            let keys = zakuro_core::aim_mouse::scripted_layer_keys(screen);
            for (key, rule) in zakuro_core::aim_mouse::armory_rules(screen) {
                let part = keys.iter().position(|kept| *kept == key).expect("an Armory Layer");
                assert!(scripted.overrides.contains(&(screen, part, rule)), "{name}'s {key} has the rule armory_rules gives");
                armory += 1;
            }
        }
        // Other also gained Hidden Options (MenOptionOtherBt0003, part 4).
        let other = zakuro_core::aim_mouse::scripted_screen_named("Other").expect("Other");
        let hidden_options = zakuro_core::aim_mouse::scripted_layer_keys(other)
            .iter().position(|key| key == "MenOptionOtherBt0003").expect("Hidden Options");
        assert!(scripted.overrides.iter().any(|&(screen, part, _)| (screen, part) == (other, hidden_options)));
        // and Controls' HUD and System buttons, added since
        let added = ["MenOptionControlBt0021", "MenOptionControlBt0022"].map(|key| {
            let part = zakuro_core::aim_mouse::scripted_layer_keys(5).iter().position(|kept| *kept == key).expect("a Controls button");
            assert!(scripted.overrides.iter().any(|&(screen, kept, _)| (screen, kept) == (5, part)), "{key} is placed");
        });
        // and Together (Screen 34), added since the index-keyed snapshot
        let together = zakuro_core::aim_mouse::scripted_screen_named("Together").expect("Together");
        let together_layers = scripted.overrides.iter().filter(|&&(screen, _, _)| screen == together).count();
        assert!(together_layers > 0, "Together has committed layout rules");
        // and Armory Gear's Powers art, once left to its hidden Details card
        let gear = zakuro_core::aim_mouse::scripted_screen_named("Armory — Gear").expect("Armory Gear");
        let powers = ["MenEquipUp0002:NN_U0000+NN_U0001", "MenEquipUp0002"].map(|key| {
            let part = zakuro_core::aim_mouse::scripted_layer_keys(gear).iter().position(|kept| *kept == key).expect("a Powers layer");
            assert!(scripted.overrides.iter().any(|&(screen, kept, _)| (screen, kept) == (gear, part)), "{key} is placed");
            assert!(!scripted.hidden.contains(&(gear, part)), "{key} shows");
        });
        // and Other's page title and its gears, placed as the ornaments they were split off
        let other_title = ["MenOptionTopUp0000:PN_U00035", "MenOptionTopUp0000:NN_U00058+NN_U00060+NN_U00059+NN_U0009"].map(|key| {
            let rule = |key| scripted.overrides.iter().find(|&&(screen, part, _)| Some(part) == zakuro_core::aim_mouse::scripted_layer_index(other, key) && screen == other)
                .unwrap_or_else(|| panic!("{key} is placed")).2;
            assert_eq!(rule(key), rule("MenOptionTopUp0000"), "{key}");
        });
        // and the pieces other Layers were split into, each placed and shown as
        // the one it came from; the Armory's and Together's are counted above
        let mut split_pieces = 0;
        let mut split_hidden_pieces = Vec::new();
        for screen in 0..zakuro_core::aim_mouse::scripted_screens() {
            if screen == together || rearranged.contains(&screen) { continue; }
            let counted = !zakuro_core::aim_mouse::armory_rules(screen).is_empty();
            for (piece, parent) in zakuro_core::aim_mouse::scripted_split_layers(screen) {
                let part = |key: &str| zakuro_core::aim_mouse::scripted_layer_index(screen, key).expect("a split Layer");
                let rule = |key: &str| scripted.overrides.iter().find(|&&(at, kept, _)| (at, kept) == (screen, part(key))).map(|&(.., rule)| rule);
                if scripted.hidden.contains(&(screen, part(&piece))) {
                    assert!(scripted.hidden.contains(&(screen, part(&parent))), "{piece} hides with {parent}");
                    split_hidden_pieces.push((screen, part(&piece)));
                }
                if counted { continue; }
                assert_eq!(rule(&piece), rule(&parent), "{piece} is placed as {parent}");
                split_pieces += usize::from(rule(&piece).is_some());
            }
        }
        assert_eq!(scripted.overrides.len(), old.layers.len() + armory + 1 + added.len() + powers.len() + together_layers + other_title.len() + split_pieces);
        let sorted = |mut list: Vec<(usize, usize)>| { list.sort_unstable(); list };
        // and the pictures split off a leftover Top screen or Details card,
        // drawn right under it: Other's Hidden Options and Gear's Back stay hidden
        let picture = |name: &str, key: &str| {
            let screen = zakuro_core::aim_mouse::scripted_screen_named(name).expect(name);
            (screen, zakuro_core::aim_mouse::scripted_layer_index(screen, key).unwrap_or_else(|| panic!("{name}: {key}")))
        };
        let split_hidden = [
            ("Other", "MenOptionOtherUp0003"),
            ("Armory — Gear", "MenEquipUp0003"),
        ].map(|(name, key)| picture(name, key));
        let split_order: Vec<(usize, Vec<usize>)> = [
            ("Options", &["MenOptionTopUp0002", "MenOptionTopUp0003", "MenOptionTopUp0004"][..]),
            ("Other", &["MenOptionOtherUp0002", "MenOptionOtherUp0003", "MenOptionOtherUp0004", "MenOptionOtherUp0005"]),
            ("Controls", &["MenOptionControlUp0002", "MenOptionControlUp0003", "MenOptionControlUp0004", "MenOptionControlUp0005",
                "MenOptionControlUp0006", "MenOptionControlUp0007", "MenOptionControlUp0008", "MenOptionControlUp0009"]),
            ("Vault", &["MenCollectionTopUp0002", "MenCollectionTopUp0003", "MenCollectionTopUp0004", "MenCollectionTopUp0007",
                "MenCollectionTopUp0008", "MenCollectionTopUp0009", "MenCollectionTopUp0010"]),
        ].into_iter().map(|(name, keys)| (picture(name, keys[0]).0, keys.iter().map(|key| picture(name, key).1).collect())).collect();
        // and Medusa behind Solo's title, hidden once, which shows as in the game
        let medusa = picture("Main Menu", "MenTopUp0000:NN_U0006");
        assert!(!scripted.hidden.contains(&medusa), "Medusa shows");
        let hidden = old.hidden.iter().filter_map(|&(screen, part)| Some((screen, shift(screen, part)?)))
            .filter(|&layer| layer != medusa).chain(split_hidden).chain(split_hidden_pieces);
        assert_eq!(sorted(scripted.hidden.clone()), sorted(hidden.collect()));
        let mut orders: Vec<_> = scripted.orders.iter().filter(|&&(screen, _)| screen != together).cloned().collect();
        let mut old_orders: Vec<_> = old.orders.iter()
            .map(|order| {
                let mut parts: Vec<_> = order.parts.iter().filter_map(|&p| shift(order.screen, p)).collect();
                if order.screen == other {
                    let after_back = parts.iter().position(|&p| p == 3).expect("Other's Back") + 1;
                    parts.insert(after_back, hidden_options);
                }
                // the page title and its gears, split off the ornaments
                if let Some(ornaments) = ["MenOptionTopUp0000", "MenOptionControlUp0000"].iter()
                    .find_map(|key| zakuro_core::aim_mouse::scripted_layer_index(order.screen, key)).filter(|_| (3..=5).contains(&order.screen)) {
                    let keys = zakuro_core::aim_mouse::scripted_layer_keys(order.screen);
                    let pieces = keys.iter().enumerate().filter(|(_, key)| key.contains(":PN_U0003") || key.contains(":NN_U00058")).map(|(part, _)| part);
                    let after = parts.iter().position(|&p| p == ornaments).expect("the ornaments") + 1;
                    parts.splice(after..after, pieces);
                }
                if let Some((_, pictures)) = split_order.iter().find(|&&(screen, _)| screen == order.screen) {
                    let leftover = zakuro_core::aim_mouse::scripted_layer_index(order.screen, "top-screen").expect("the leftover");
                    let under = parts.iter().position(|&p| p == leftover).expect("its place");
                    parts.splice(under..under, pictures.iter().copied());
                }
                (order.screen, parts)
            })
            .collect();
        orders.sort();
        old_orders.sort();
        assert_eq!(orders, old_orders);
        let key = |link: &NavigationLink| (link.screen, link.from, link.to, format!("{:?}", link.direction));
        let mut links: Vec<_> = scripted.navigation.iter().map(key).collect();
        let mut old_links: Vec<_> = old.navigation.iter().map(key).collect();
        links.sort();
        old_links.sort();
        assert_eq!(links, old_links);
        // the rest of the folders came later; what was together still is
        for folder in &old.folders {
            assert!(scripted.folders.iter().any(|now| now.screen == folder.screen && now.linked == folder.linked && folder.parts.iter().all(|part| now.parts.contains(part))), "{folder:?}");
        }
        for name in &old.names {
            let name = menus::EditorName { part: shift(name.screen, name.part).expect("named layer"), ..name.clone() };
            assert!(scripted.names.contains(&name), "{name:?}");
        }
        assert!(scripted.names.iter().any(|n| n.screen == other && n.part == hidden_options && n.name == "Hidden Options"));
        // Together was added after the indexed snapshot. Its editor labels
        // are independent of the names migrated from that snapshot.
        assert_eq!(scripted.names.iter().filter(|n| n.screen != together).count(), old.names.len() + 1 + added.len());
        assert!(moved.is_empty(), "Layers away from seat_override's place:
{}", moved.join("
"));
    }

    /// the committed layout has a rule for every one of Chapter Select's
    /// Layers: nothing in Rust arranges them for a window.
    #[test]
    fn the_committed_layout_places_every_chapter_select_layer() {
        use zakuro_core::aim_mouse::{scripted_layer_keys, scripted_screen_named};
        let chapter = scripted_screen_named("Chapter Select").expect("Chapter Select");
        let scripted = StartLayout::of(default_layout()).scripted;
        for (part, key) in scripted_layer_keys(chapter).iter().enumerate() {
            assert!(scripted.overrides.iter().any(|&(screen, kept, _)| (screen, kept) == (chapter, part)), "Chapter Select's {key} has no rule");
        }
    }

    #[test]
    fn the_committed_cauldron_keeps_the_dial_and_panel_clear_of_the_pot() {
        use zakuro_core::aim_mouse::CauldronRole::*;
        let rules = StartLayout::of(default_layout()).cauldron;
        assert!(rules.rule(Ring).visible);
        for width in [320.0, 400.0, 427.0, 560.0, 853.0] {
            for value in [0.0, 2.0, 4.5, 9.0] {
                let boxes = rules.boxes(width / 400.0, value);
                let [x, _, w, _] = boxes[Ring as usize].to;
                assert!(x <= 0.01 && x + w >= 399.99);
                // the board at its own proportions, not stretched
                let board = boxes[Top as usize];
                let across = board.to[2] * width / 400.0 / board.from[2];
                assert!((across / (board.to[3] / board.from[3]) - 1.0).abs() < 0.002, "{width}: {board:?}");
                let [dx, dy, dw, dh] = boxes[Dial as usize].to;
                let [px, py, pw, ph] = boxes[Panel as usize].to;
                assert!((dx + dw * 0.5 - px - pw * 0.5).abs() < 0.01);
                assert!(px >= 0.0 && px + pw <= 400.0);
                assert!(dy + dh <= py + 0.01);
                // The pan itself begins below the empty top of its source box.
                assert!(py + ph <= boxes[Rest as usize].map_point([160.0, 46.0])[1]);
            }
        }
    }

    /// Check all widths over the committed layout: every Scripted Menu at
    /// every top width from 4:3 to 32:9 has only the problems listed in
    /// `kiu/layout-check-baseline.txt`, and each listed one still happens,
    /// so the list only shrinks. `ZAKURO_WRITE_BASELINE=1` rewrites it.
    #[test]
    fn the_committed_layout_has_only_the_known_width_problems() {
        use zakuro_core::aim_mouse::{check_scripted_screen, scripted_screen_name, scripted_screen_named, scripted_screens};
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kiu/layout-check-baseline.txt");
        let scripted = StartLayout::of(default_layout()).scripted;
        let mut found = std::collections::BTreeSet::new();
        for screen in 0..scripted_screens() {
            let Some(name) = scripted_screen_name(screen) else { continue };
            // Idol Toss's two rows share one Screen and its edits
            if scripted_screen_named(name) != Some(screen) { continue; }
            let overrides: Vec<_> = scripted.overrides.iter().copied().filter(|&(kept, ..)| kept == screen).collect();
            let hidden: Vec<_> = scripted.hidden.iter().copied().filter(|&(kept, _)| kept == screen).collect();
            for problem in check_scripted_screen(screen, &overrides, &hidden, &scripted.parents) {
                found.insert(format!("{name} | {}", problem.describe()));
            }
        }
        // and the Rust-placed Screens whose Layers have rules (ADR 0019, step 5)
        let start = StartLayout::of(default_layout());
        fn ruled<T: zakuro_core::aim_mouse::RuledLayers>(rules: &T, found: &mut std::collections::BTreeSet<String>) {
            for problem in zakuro_core::aim_mouse::layout_check::check_rules(rules) {
                found.insert(format!("{} | {}", T::SCREEN, problem.describe()));
            }
        }
        ruled(&start.pause, &mut found);
        ruled(&start.dialog, &mut found);
        ruled(&start.loading, &mut found);
        ruled(&start.cauldron, &mut found);
        if std::env::var_os("ZAKURO_WRITE_BASELINE").is_some() {
            let mut text = String::from("# Check all widths' problems in the committed layout (ADR 0019, step 2), by Screen.\n# the_committed_layout_has_only_the_known_width_problems fails on a new one and on one fixed but still listed.\n");
            for line in &found { text.push_str(line); text.push('\n'); }
            std::fs::write(&path, text).expect("the baseline is written");
            return;
        }
        let text = std::fs::read_to_string(&path).expect("kiu/layout-check-baseline.txt is read");
        let known: std::collections::BTreeSet<String> = text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).map(str::to_owned).collect();
        let new: Vec<_> = found.difference(&known).collect();
        let gone: Vec<_> = known.difference(&found).collect();
        assert!(new.is_empty() && gone.is_empty(), "new problems:\n{}\nlisted but no longer found (take them out):\n{}",
            new.iter().map(|line| line.as_str()).collect::<Vec<_>>().join("\n"), gone.iter().map(|line| line.as_str()).collect::<Vec<_>>().join("\n"));
    }

    /// lists the committed layout's Controls inside a Board at 400 wide,
    /// and which of them would stay where they are at 427, 560 and 853 with
    /// that Board as their parent (ADR 0019, step 4).
    #[test]
    #[ignore]
    fn print_board_candidates() {
        use zakuro_core::aim_mouse::{scripted_layers_at, scripted_screen_name, scripted_screen_named, scripted_screens, Role};
        let scripted = StartLayout::of(default_layout()).scripted;
        let inside = |a: [f32; 4], b: [f32; 4]| a[0] >= b[0] - 0.5 && a[1] >= b[1] - 0.5 && a[0] + a[2] <= b[0] + b[2] + 0.5 && a[1] + a[3] <= b[1] + b[3] + 0.5;
        for screen in 0..scripted_screens() {
            let Some(name) = scripted_screen_name(screen) else { continue };
            if scripted_screen_named(name) != Some(screen) { continue; }
            let at = |width: f32, parents: &[(usize, usize, usize)], overrides: &[(usize, usize, LayerRule)]| scripted_layers_at(screen, width, overrides, &scripted.hidden, parents);
            let base = at(400.0, &[], &scripted.overrides);
            for control in base.iter().filter(|layer| layer.role == Role::Control && layer.visible) {
                let Some(rule) = scripted.overrides.iter().find(|&&(kept, part, _)| (kept, part) == (screen, control.index)).map(|&(.., rule)| rule) else { continue };
                for board in base.iter().filter(|layer| layer.role == Role::Board && layer.index != control.index && inside(control.to, layer.to)) {
                    let design = scripted.overrides.iter().find(|&&(kept, part, _)| (kept, part) == (screen, board.index)).map_or([board.to[2], board.to[3]], |&(.., rule)| rule.size);
                    let inner = rule.moved_to_in(control.to, board.to, design);
                    let mut overrides = scripted.overrides.clone();
                    overrides.retain(|&(kept, part, _)| (kept, part) != (screen, control.index));
                    overrides.push((screen, control.index, inner));
                    let parents = [(screen, control.index, board.index)];
                    let same = [427.0_f32, 560.0, 240.0 * 32.0 / 9.0].iter().all(|&width| {
                        let (was, now) = (at(width, &[], &scripted.overrides), at(width, &parents, &overrides));
                        was[control.index].to.iter().zip(now[control.index].to).all(|(a, b)| (a - b).abs() < 0.05)
                    });
                    println!("{} | {name} | {} in {}", if same { "SAME" } else { "moves" }, control.key, board.key);
                }
            }
        }
    }

    /// writes `kiu/menu-layout.toml` by name from the index-keyed one in
    /// `testdata`: run once with ZAKURO_CONVERT_OUT naming the file.
    #[test]
    #[ignore]
    fn convert_committed_layout() {
        let out = std::env::var("ZAKURO_CONVERT_OUT").expect("ZAKURO_CONVERT_OUT names the file to write");
        let old: SavedLayout = toml::from_str(include_str!("testdata/menu-layout-index-keyed.toml")).expect("the old layout parses");
        let screens = old.keyed_screens();
        let new = SavedLayout { pause: old.pause, dialog: old.dialog, cauldron: old.cauldron.clone(), loading: old.loading.clone(), screens, ..SavedLayout::default() };
        std::fs::write(out, toml::to_string_pretty(&new).expect("the layout writes")).expect("the layout is written");
    }

    /// prints `SHIPPED_SECTIONS` from every `*.toml` in `ZAKURO_SHIPPED`,
    /// the port's past `kiu/menu-layout.toml`s (`git show <commit>:kiu/menu-layout.toml`).
    #[test]
    #[ignore]
    fn print_shipped_sections() {
        let dir = std::env::var("ZAKURO_SHIPPED").expect("ZAKURO_SHIPPED names the folder of past layouts");
        let mut hashes = std::collections::BTreeSet::new();
        for entry in std::fs::read_dir(dir).expect("the folder is read") {
            let text = std::fs::read_to_string(entry.expect("an entry").path()).expect("a layout");
            let layout = toml::from_str::<SavedLayout>(&text).expect("a past layout still parses");
            for key in layout_sections(&layout) { hashes.insert(section_hash(&key, &layout)); }
        }
        let default = default_layout();
        for key in layout_sections(&default) { hashes.insert(section_hash(&key, &default)); }
        for hash in hashes { println!("    0x{hash},"); }
    }

    /// a damaged layout is reported, not silently treated as the default.
    #[test]
    fn a_malformed_layout_is_reported() {
        let dir = temp_data_dir("layout-malformed");
        std::fs::write(layout_path(&Some(dir.clone())), "layers = [").expect("the damaged layout is written");
        assert!(load_layout(&Some(dir.clone())).is_err());
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    /// a save that cannot be written says so instead of claiming success.
    #[test]
    fn a_layout_that_cannot_be_written_reports_an_error() {
        let dir = temp_data_dir("layout-error");
        let blocked = dir.join("not-a-folder");
        std::fs::write(&blocked, b"").expect("a file stands where the folder would go");
        assert!(save_layout(&Some(blocked), PauseRules::default(), port_dialog(), CauldronRules::default(), port_loading(), &layout_file::Scripted::default(), &[]).is_err());
        std::fs::remove_dir_all(&dir).expect("the test's folder goes");
    }

    #[test]
    fn wheel_turns_count_whole_notches() {
        let mut rest = 0.0;
        assert_eq!(wheel_notches(&mut rest, MouseScrollDelta::LineDelta(0.0, -2.0)), (bindings::Wheel::Down, 2));
        assert_eq!(wheel_notches(&mut rest, MouseScrollDelta::LineDelta(0.0, 0.5)).1, 0);
        assert_eq!(wheel_notches(&mut rest, MouseScrollDelta::LineDelta(0.0, 0.5)), (bindings::Wheel::Up, 1));
        // half a notch one way, then the other, starts over
        wheel_notches(&mut rest, MouseScrollDelta::LineDelta(0.0, 0.5));
        assert_eq!(wheel_notches(&mut rest, MouseScrollDelta::LineDelta(0.0, -0.75)).1, 0);
        assert_eq!(wheel_notches(&mut rest, MouseScrollDelta::PixelDelta((0.0, -10.0).into())), (bindings::Wheel::Down, 1));
    }

    #[test]
    fn wheel_scrolls_vertically_and_shift_scrolls_horizontally() {
        assert_eq!(menu_wheel_delta(MouseScrollDelta::LineDelta(0.0, -1.0), false), [0.0, 1.0]);
        assert_eq!(menu_wheel_delta(MouseScrollDelta::LineDelta(0.0, -1.0), true), [1.0, 0.0]);
        assert_eq!(menu_wheel_delta(MouseScrollDelta::LineDelta(1.0, 0.0), false), [-1.0, 0.0]);
        assert_eq!(menu_wheel_delta(MouseScrollDelta::PixelDelta((0.0, 10.0).into()), false), [0.0, -0.25]);
    }

    /// a picture on the refresh after the one scheduled, or a refresh on
    /// from now when it is late, so missed refreshes never pile up.
    #[test]
    fn a_late_picture_does_not_show_a_burst_of_them() {
        let now = Instant::now();
        let step = Duration::from_millis(8);
        assert_eq!(next_host_time(now, step, now), now + step);
        assert_eq!(next_host_time(now - Duration::from_secs(1), step, now), now + step);
    }

    /// fast forward shows the title's own frames only, never a picture
    /// drawn in between, whether the mode was on or off.
    /// an update covers at least a 240th of a second, so frames any closer ran the game fast
    #[test]
    fn frames_start_no_closer_than_the_shortest_update() {
        let began = Instant::now();
        let ms = Duration::from_millis;
        let shortest = Duration::from_secs_f64(1.0 / settings::FASTEST_FPS);
        // Uncapped, a scene drawn in a millisecond, and one that took longer than an update
        assert_eq!(next_start(began, began, began + ms(1)), began + shortest);
        assert_eq!(next_start(began, began, began + ms(9)), began + ms(9));
        // a cap's schedule, on time and catching up after a late frame
        assert_eq!(next_start(began + ms(8), began, began + ms(1)), began + ms(8));
        assert_eq!(next_start(began - ms(2), began, began + ms(1)), began + shortest);
    }

    #[test]
    fn a_lock_never_runs_the_game_faster_than_the_display() {
        // read as 60 Hz, the display at 144: each frame is the time it took, not a 60th
        let (refresh, real) = (1.0 / 60.0, 1.0 / 144.0);
        let mut carry = 0.0;
        let mut game = 0.0;
        for _ in 0..144 {
            game += lock_length(real + carry, refresh, &mut carry);
        }
        assert!((game - 1.0).abs() < 0.02, "{game}");
        // at the rate it was read as, whole refreshes with the jitter carried
        let mut carry = 0.0;
        assert_eq!(lock_length(refresh * 1.1, refresh, &mut carry), refresh);
        assert!((carry - refresh * 0.1).abs() < 1e-9);
    }

    #[test]
    fn fast_forward_shows_real_frames_only() {
        assert!(draws_in_between(true, false));
        assert!(!draws_in_between(true, true), "fast forward skips the pictures in between");
        assert!(!draws_in_between(false, false));
        assert!(!draws_in_between(false, true));
    }

    /// without High Refresh Mode the readout is the game's own rate.
    #[test]
    fn the_frame_rate_is_the_game_rate_with_high_refresh_off() {
        assert_eq!(menus::FpsReadout::new(false, 144.0, 60.0).text(), "60 fps");
    }

    /// with High Refresh Mode on the readout keeps the shown pictures and
    /// the game's frames apart.
    #[test]
    fn the_frame_rate_tells_shown_pictures_and_game_frames_apart() {
        assert_eq!(menus::FpsReadout::new(true, 144.0, 60.0).text(), "144 shown / 60 game");
    }

    /// a stall runs no game frame while the display keeps its pictures
    /// coming, so the game's number drops and the shown one stays.
    #[test]
    fn a_stall_drops_the_game_rate_and_keeps_the_shown_rate() {
        let start = Instant::now();
        let mut shown = FrameRate { counted: 0, since: start, rate: 0.0 };
        let mut game = FrameRate { counted: 0, since: start, rate: 0.0 };
        for _ in 0..144 {
            shown.count();
        }
        for _ in 0..60 {
            game.count();
        }
        assert_eq!(shown.read(start + Duration::from_secs(1)), 144.0);
        assert_eq!(game.read(start + Duration::from_secs(1)), 60.0);

        // the game stalls: a second goes by with no frame, the pictures
        // carry on
        for _ in 0..144 {
            shown.count();
        }
        let second = start + Duration::from_secs(2);
        assert_eq!(shown.read(second), 144.0);
        assert_eq!(game.read(second), 0.0);
        let readout = menus::FpsReadout::new(true, shown.rate(), game.rate());
        assert_eq!(readout.text(), "144 shown / 0 game");
    }

    #[test]
    fn a_fit_top_screen_fills_the_window_beside_or_over_the_bottom_one() {
        use zakuro_gpu::{ScreenLayout, ScreenOrientation::{East, North}};
        // 16:9 alone, and a stacked window as tall as two 16:9 tops
        assert!((fit_top_size(1920, 1080, ScreenLayout::TopOnly, North).width - 426.67).abs() < 0.01);
        assert!((fit_top_size(854, 960, ScreenLayout::Stacked, North).width - 427.0).abs() < 0.01);
        // the bottom screen's 320 beside it, or its half
        assert!((fit_top_size(2988, 960, ScreenLayout::SideBySide, North).width - 427.0).abs() < 0.01);
        assert!((fit_top_size(2348, 960, ScreenLayout::LargeTop, North).width - 427.0).abs() < 0.01);
        // never narrower than the console's, nor wider than 32:9
        assert_eq!(fit_top_size(800, 960, ScreenLayout::Stacked, North).width, 400.0);
        assert_eq!(fit_top_size(4000, 480, ScreenLayout::Stacked, North).width, 240.0 * 32.0 / 9.0);
        assert_eq!(fit_top_size(1920, 1080, ScreenLayout::BottomOnly, North).width, 400.0);
        // turned on its side, the window's height runs across the screens
        assert!((fit_top_size(1080, 1920, ScreenLayout::TopOnly, East).width - 426.67).abs() < 0.01);
        assert_eq!(fit_top_size(0, 1080, ScreenLayout::TopOnly, North).width, 400.0);
    }

    #[test]
    fn four_three_fit_expands_the_top_vertically_from_its_native_width() {
        use zakuro_gpu::{ScreenLayout::*, ScreenOrientation::*};
        for (width, height, layout, orientation) in [
            (400, 300, TopOnly, North),
            (400, 540, Stacked, North),
            (720, 300, SideBySide, North),
            (560, 300, LargeTop, North),
            (300, 400, TopOnly, East),
            (400, 500, TopOnly, North),
        ] {
            assert_eq!(fit_top_size(width, height, layout, orientation), TopSize::FOUR_THREE);
        }
        assert_eq!(fit_top_size(400, 240, TopOnly, North), TopSize::NATIVE);
        assert_eq!(fit_top_size(400, 270, TopOnly, North), TopSize { width: 400.0, height: 270.0 });
        assert_eq!(fit_top_size(320, 500, BottomOnly, North), TopSize::NATIVE);
    }

    #[test]
    fn dual_screen_mode_leaves_the_bottom_screens_parts_below() {
        let mut mouse = zakuro_core::aim_mouse::AimMouse::new(1.0, false, 1.0, false, false, true);
        let moved = |mouse: &zakuro_core::aim_mouse::AimMouse| [mouse.narration_on_top, mouse.mirror_bottom, mouse.pause_on_top, mouse.cauldron_on_top, mouse.menus_on_top];
        assert!(set_screen_mode(&mut mouse, false));
        assert_eq!(moved(&mouse), [true; 5]);
        assert!(!set_screen_mode(&mut mouse, false), "nothing changed");
        assert!(set_screen_mode(&mut mouse, true));
        assert_eq!(moved(&mouse), [false; 5]);
        assert!(mouse.menu_hover, "the mouse still lights the options under it");
    }
}
