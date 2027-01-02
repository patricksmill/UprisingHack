//! what the Setup Screen's choices and the Graphics Pack do: the languages
//! copied, the graphics downloaded and the game recompiled at once, and the
//! game started when all of it is there or the player says so

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::graphics_pack::{self, Catalogue, Graphics, Source, Stage};
use crate::settings::Language;
use crate::{language_pack, library, menus, updater, App};

/// what is under way for the choices and the Graphics Pack
#[derive(Default)]
pub struct SetupFlow {
    source: Option<Source>,
    asking: Option<std::sync::mpsc::Receiver<Result<Catalogue, String>>>,
    /// what's new is downloaded when the answer comes, rather than offered
    then_get: bool,
    download: Option<graphics_pack::Job>,
    /// the download's end was told
    told: bool,
    /// the dumps still to copy languages from, and which
    imports: Vec<(PathBuf, Vec<Language>)>,
    /// the game starts once the copies and the download are done
    boot_when_ready: bool,
    /// whether the recompile the choices lead to starts without asking
    recompiles: bool,
}

impl SetupFlow {
    pub fn new() -> SetupFlow {
        SetupFlow { source: Source::find(), ..SetupFlow::default() }
    }
}

impl App {
    /// the dump the Setup Screen is about
    pub(crate) fn setup_dump(&self) -> Option<PathBuf> {
        self.menus.setup.launched.clone().or_else(|| self.settings.dump.clone())
    }

    fn display_lines(&self) -> u32 {
        let monitor = self.window.as_ref().and_then(|window| window.current_monitor());
        // the short side, a display can stand upright
        monitor.map_or(1080, |monitor| monitor.size().width.min(monitor.size().height))
    }

    /// asks which languages and graphics to play with. `offer` asks first whether to choose; says if there was something to ask
    fn open_choices(&mut self, offer: bool) -> bool {
        let Some(program_id) = self.check_dump() else { return false };
        let installed = self.data_dir.as_deref().map(language_pack::installed).unwrap_or_default();
        let choices = menus::Choices::new(program_id, &self.settings, installed, self.display_lines(), offer);
        if choices.empty(self.setup_flow.source.is_some()) {
            return false;
        }
        self.menus.setup.choices = Some(choices);
        self.ask_graphics();
        true
    }

    /// the choices for a dump just picked, once per player; says if they're open
    pub(crate) fn choose_first(&mut self, recompiles: bool) -> bool {
        self.setup_flow.recompiles = recompiles;
        self.setup_flow.boot_when_ready = false;
        self.menus.setup.choices = None;
        !self.settings.languages_chosen && self.open_choices(false)
    }

    /// offers the graphics, once, to a player with a game that's set up already; says if the offer is up
    fn offer_graphics(&mut self) -> bool {
        self.setup_flow.source.is_some() && !self.settings.graphics_offered && self.settings.graphics == Graphics::Original && self.open_choices(true)
    }

    /// boots the remembered dump as UprisingHack starts, after the offer when it's due
    pub(crate) fn boot_or_offer(&mut self) {
        self.setup_flow.recompiles = self.settings.recompile_on_startup;
        if !self.offer_graphics() {
            self.boot_dump(self.settings.recompile_on_startup);
        }
    }

    /// RecompLauncher hands the dump over and the Setup Screen never shows, so the offer comes over its first game
    pub(crate) fn offer_to_launcher(&mut self, rom: &Path) -> bool {
        if !updater::InstallManagement::detect().is_launcher_managed() || self.options.state_load.is_some() || self.options.headless.is_some() {
            return false;
        }
        self.menus.setup.launched = Some(rom.to_path_buf());
        let offered = self.offer_graphics();
        if !offered {
            self.menus.setup.launched = None;
        }
        offered
    }

    /// starts the game the choices were for
    fn boot_chosen(&mut self) {
        match self.menus.setup.launched.take() {
            Some(rom) => {
                if let Err(error) = self.play(&rom) {
                    self.menus.message = Some(error);
                }
            }
            None => self.boot_dump(self.setup_flow.recompiles),
        }
    }

    pub(crate) fn skip_choices(&mut self) {
        self.menus.setup.choices = None;
        self.settings.graphics_offered = true;
        self.save_settings();
        self.boot_chosen();
    }

    /// puts the choices to use: saves them, and sets the copies, the download and the recompile going
    pub(crate) fn finish_choices(&mut self) {
        let Some(choices) = self.menus.setup.choices.take() else { return };
        self.settings.language = choices.language;
        self.settings.voice_pack = choices.voices.clone();
        self.settings.languages_chosen = true;
        self.setup_flow.imports = choices.imports();
        // a host that can't be reached now is no answer, so they're offered again another time
        if let Some(graphics) = choices.graphics_to_get(&self.menus.graphics_pack).filter(|_| self.setup_flow.source.is_some()) {
            self.settings.graphics_offered = true;
            self.settings.graphics = graphics;
            if let Some(resolution) = graphics.resolution() {
                self.settings.resolution = resolution;
                self.settings.hardware_rasterizer = true;
                self.settings.texture_packs = true;
            }
        }
        self.apply_settings();
        self.save_settings();
        self.next_language_import();
        if self.settings.graphics != Graphics::Original {
            self.get_graphics();
        }
        let runs = self.check_dump().and_then(zakuro_core::recompiled::installed).is_some_and(|code| !zakuro_core::recompiled::outdated(&code));
        if self.setting_up() && (runs || self.menus.setup.launched.is_some()) {
            self.setup_flow.boot_when_ready = true;
        } else {
            self.boot_chosen();
        }
    }

    /// whether languages are being copied or graphics downloaded for the first start
    fn setting_up(&self) -> bool {
        self.importing_languages.is_some() || !self.setup_flow.imports.is_empty() || self.setup_flow.download.as_ref().is_some_and(graphics_pack::Job::going)
    }

    /// the recompile is done: starts the game, or has it start when the rest is
    pub(crate) fn boot_when_set_up(&mut self) {
        if self.setting_up() {
            self.setup_flow.boot_when_ready = true;
        } else {
            self.boot_dump(true);
        }
    }

    /// a game started, whatever the Setup Screen waited for
    pub(crate) fn setup_over(&mut self) {
        self.setup_flow.boot_when_ready = false;
        self.menus.setup.launched = None;
        self.menus.setup.choices = None;
    }

    /// takes a dump for the languages being chosen; says if it was for them
    pub(crate) fn give_language_dump(&mut self, path: &Path) -> bool {
        let Some(choices) = self.menus.setup.choices.as_mut().filter(|choices| choices.page == menus::ChoicesPage::Languages) else { return false };
        choices.give(path.to_owned(), library::read_dump(path));
        true
    }

    pub(crate) fn choose_language_dump(&mut self, program_id: u64) {
        let region = if program_id == zakuro_core::aim_mouse::JPN_PROGRAM_ID { "Japanese" } else { "European" };
        let picked = rfd::FileDialog::new()
            .set_title(format!("Your {region} Kid Icarus: Uprising dump"))
            .add_filter("3DS games", &library::GAME_FILES)
            .pick_file();
        if let Some(path) = picked {
            self.give_language_dump(&path);
        }
    }

    /// copies the languages of the next dump in line
    pub(crate) fn next_language_import(&mut self) {
        if self.importing_languages.is_some() {
            return;
        }
        self.menus.setup.copying = self.setup_flow.imports.iter().flat_map(|(_, wanted)| wanted).copied().collect();
        if self.setup_flow.imports.is_empty() {
            return;
        }
        let (source, wanted) = self.setup_flow.imports.remove(0);
        let Some(data_dir) = self.data_dir.clone() else {
            self.menus.message = Some("Languages need a data folder.".to_owned());
            self.setup_flow.imports.clear();
            self.menus.setup.copying.clear();
            return;
        };
        self.menus.languages.importing = true;
        self.importing_languages = Some(std::thread::spawn(move || language_pack::import_only(&source, &data_dir, &|language| wanted.contains(&language))));
    }

    /// the languages the graphics have to letter: the game's, those copied and those about to be
    fn lettered_languages(&self) -> Vec<Language> {
        let program_id = self.program_id().or(self.menus.setup.program_id);
        let mut languages: Vec<Language> = program_id.map(|id| Language::of_title(Some(id)).to_vec()).unwrap_or_default();
        languages.extend(self.data_dir.as_deref().map(language_pack::installed).unwrap_or_default());
        languages.extend(&self.menus.setup.copying);
        languages
    }

    /// asks the host what it has
    pub(crate) fn ask_graphics(&mut self) {
        let Some(source) = self.setup_flow.source.clone().filter(|_| self.setup_flow.asking.is_none()) else { return };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(source.catalogue()));
        self.menus.graphics_pack.catalogue = None;
        self.setup_flow.asking = Some(rx);
    }

    /// gets the lettering of languages just copied, when the graphics have some
    pub(crate) fn letter_new_languages(&mut self) {
        if self.settings.graphics != Graphics::Original && !self.setup_flow.download.as_ref().is_some_and(graphics_pack::Job::going) {
            self.setup_flow.then_get = true;
            self.ask_graphics();
        }
    }

    /// looks for newer graphics as UprisingHack starts
    pub(crate) fn look_for_graphics(&mut self) {
        if self.settings.graphics_updates && self.settings.graphics != Graphics::Original {
            self.ask_graphics();
        }
    }

    /// downloads the graphics the settings name, or what's new of them
    pub(crate) fn get_graphics(&mut self) {
        let (Some(source), Some(data_dir)) = (self.setup_flow.source.clone(), self.data_dir.clone()) else { return };
        if self.settings.graphics == Graphics::Original || self.setup_flow.download.as_ref().is_some_and(graphics_pack::Job::going) {
            return;
        }
        self.setup_flow.told = false;
        self.setup_flow.download = Some(graphics_pack::Job::start(source, data_dir, self.settings.graphics, self.lettered_languages()));
    }

    pub(crate) fn cancel_graphics(&mut self) {
        if let Some(job) = &self.setup_flow.download {
            job.cancel();
        }
    }

    /// plays with other graphics from the next start
    pub(crate) fn set_graphics(&mut self, graphics: Graphics) {
        self.settings.graphics = graphics;
        self.settings.graphics_offered = true;
        self.save_settings();
        self.cancel_graphics();
        self.setup_flow.download = None;
        let Some(data_dir) = self.data_dir.clone() else { return };
        if graphics != Graphics::Original {
            self.get_graphics();
        } else if let Err(error) = graphics_pack::remove(&data_dir) {
            self.menus.message = Some(format!("The graphics can't be removed: {error}"));
        }
    }

    /// what came of the copies, the download and the question to the host, and the game when it waited for them
    pub(crate) fn poll_setup_flow(&mut self) {
        if let Some(answer) = self.setup_flow.asking.as_ref().and_then(|asking| asking.try_recv().ok()) {
            self.setup_flow.asking = None;
            let installed = self.data_dir.as_deref().and_then(graphics_pack::installed);
            let behind = answer.as_ref().is_ok_and(|list| match &installed {
                Some(pack) if pack.size == self.settings.graphics => list.adds_to(pack, &self.lettered_languages()),
                _ => self.settings.graphics != Graphics::Original && list.bytes(self.settings.graphics, &[]).is_some(),
            });
            self.menus.graphics_pack.behind = behind;
            self.menus.graphics_pack.catalogue = Some(answer);
            if std::mem::take(&mut self.setup_flow.then_get) {
                if behind {
                    self.get_graphics();
                }
            } else if behind && self.menus.setup.choices.is_none() && !self.setting_up() {
                self.menus.toast = Some(("There are new HD graphics. Download them in Settings, under Graphics.".to_owned(), Instant::now()));
            }
        }
        let stage = self.setup_flow.download.as_ref().map(graphics_pack::Job::stage);
        if matches!(stage, Some(Stage::Done | Stage::Failed(_))) && !std::mem::replace(&mut self.setup_flow.told, true) {
            match &stage {
                Some(Stage::Failed(error)) if error == "cancelled" => self.setup_flow.download = None,
                Some(Stage::Done) => {
                    self.menus.graphics_pack.behind = false;
                    if self.game.is_some() {
                        self.menus.toast = Some(("The HD graphics are ready, for the game's next start.".to_owned(), Instant::now()));
                    }
                }
                _ => {}
            }
        }
        if self.setup_flow.boot_when_ready && self.game.is_none() && !self.setting_up() {
            self.setup_flow.boot_when_ready = false;
            // one that failed is for the player to see, Play is beside it
            if !matches!(stage, Some(Stage::Failed(_))) {
                self.boot_chosen();
            }
        }
    }

    /// what the menus show of it
    pub(crate) fn show_setup_flow(&mut self) {
        let pack = menus::GraphicsPack {
            offered: self.setup_flow.source.is_some(),
            asking: self.setup_flow.asking.is_some(),
            installed: self.data_dir.as_deref().and_then(graphics_pack::installed).map(|pack| pack.size),
            download: self.setup_flow.download.as_ref().map(|job| (job.size, job.stage())),
            languages: self.lettered_languages(),
            catalogue: self.menus.graphics_pack.catalogue.take(),
            behind: self.menus.graphics_pack.behind,
            starts_after: self.setup_flow.boot_when_ready,
        };
        self.menus.graphics_pack = pack;
    }
}
