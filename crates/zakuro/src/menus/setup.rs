//! the Setup Screen: the card UprisingHack opens on when it can't boot the game yet. it takes the player's dump,
//! recompiles it and starts the game, and is where Back to setup goes from the menu over the game

use std::path::Path;

use egui::{Color32, RichText, Vec2};

use super::look::{self, NIGHT, PROBLEM, SKY, SOFT};
use super::{cover, Action, Menus};
use crate::recompile::{Job, Stage, Wanted};
use crate::settings::Settings;

/// how far the remembered dump's recompiled code is
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Built {
    #[default]
    No,
    /// by an older UprisingHack, recompiling again makes it run better
    Outdated,
    Current,
}

/// what the Setup Screen knows between frames
#[derive(Default)]
pub struct Setup {
    /// why the dump given can't be booted, until another is
    pub problem: Option<String>,
    /// a file is held over the window
    pub dropping: bool,
    /// the remembered dump's program id, once it's been read
    pub program_id: Option<u64>,
    pub built: Built,
    /// UprisingHack's icon, once it's on the GPU
    logo: Option<egui::TextureHandle>,
}

/// what the card says, from the dump, its recompile and its code
enum Step<'a> {
    /// no dump yet
    Choose,
    Recompiling(&'a Job),
    /// in line to recompile, and what it waits on
    Waiting(Wait),
    Failed(String),
    Ready(Built),
}

/// what a recompile in line waits on, so the card says the right thing
#[derive(Debug, Clone, Copy, PartialEq)]
enum Wait {
    /// another game's recompile, or nothing yet
    Turn,
    /// UprisingHack looking for a C compiler it can use, which takes a while
    Checking,
    /// the player saying yes to downloading a compiler
    Offer,
}

/// what the card says for the dump at `dump`, its recompile `job` and how built it is
fn step<'a>(dump: Option<&Path>, job: Option<&'a Job>, waiting: Option<Wait>, built: Built) -> Step<'a> {
    if dump.is_none() {
        return Step::Choose;
    }
    match (job.map(|job| (job, job.stage())), waiting) {
        (Some((job, stage)), _) if !stage.finished() => Step::Recompiling(job),
        (_, Some(wait)) => Step::Waiting(wait),
        (Some((_, Stage::Failed(error))), None) if error != "cancelled" && built != Built::Current => Step::Failed(error),
        _ => Step::Ready(built),
    }
}

/// a stage of the recompile as the bar says it
fn stage_text(job: &Job) -> String {
    let text = match job.stage() {
        Stage::Downloading(arrived) => format!("Downloading the C compiler, {:.0}%", arrived * 100.0),
        Stage::Generating => "Finding the game's code".to_owned(),
        Stage::Compiling { done, total } => format!("Compiling {done} of {total}"),
        Stage::Installing => "Installing".to_owned(),
        Stage::Done => "Done".to_owned(),
        Stage::Failed(error) => format!("Failed, {error}"),
    };
    let elapsed = job.elapsed().as_secs();
    format!("{text} · {}:{:02}", elapsed / 60, elapsed % 60)
}

const WIDTH: f32 = 520.0;
const BUTTON: Vec2 = Vec2::new(360.0, 34.0);
const SMALL: Vec2 = Vec2::new(112.0, 30.0);

impl Menus {
    /// the Setup Screen, over the picture the settings name or the night
    /// checking says UprisingHack is looking for a C compiler for the recompile next in line
    pub fn setup(&mut self, ui: &mut egui::Ui, settings: &Settings, jobs: &[Job], waiting: &[Wanted], checking: bool) -> Vec<Action> {
        let mut actions = Vec::new();
        let ctx = ui.ctx().clone();
        let background = match self.background.get(&ctx, settings.background.as_deref()) {
            Ok(texture) => texture.map(|texture| (texture.id(), texture.size())),
            Err(error) => {
                self.message = Some(error);
                None
            }
        };
        egui::CentralPanel::default().frame(egui::Frame::new().fill(NIGHT)).show(ui, |ui| {
            if let Some((texture, size)) = background {
                let area = ui.clip_rect();
                let alpha = (settings.background_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
                ui.painter().image(texture, area, cover(area.size(), size), Color32::from_white_alpha(alpha));
            }
        });

        let dump = settings.dump.as_deref();
        let program_id = self.setup.program_id;
        let job = program_id.and_then(|id| jobs.iter().find(|job| job.program_id == id));
        let in_line = program_id.is_some_and(|id| waiting.iter().any(|wanted| wanted.program_id == id));
        let wait = if self.compiler_offer.is_some() {
            Some(Wait::Offer)
        } else if in_line && checking {
            Some(Wait::Checking)
        } else {
            in_line.then_some(Wait::Turn)
        };
        let step = step(dump, job, wait, self.setup.built);
        let wanted = dump.zip(program_id).map(|(path, program_id)| Wanted { program_id, path: path.to_owned() });

        let screen = ctx.content_rect();
        let width = (screen.width() - 32.0).clamp(280.0, WIDTH);
        egui::Window::new("Setup")
            .id(egui::Id::new("setup screen"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(look::card(20))
            .min_width(width)
            .max_width(width)
            .show(&ctx, |ui| {
                look::visuals(ui.visuals_mut());
                let logo = self.setup.logo.get_or_insert_with(|| {
                    let image = image::load_from_memory(look::LOGO).map(|image| image.to_rgba8()).unwrap_or_default();
                    let pixels = egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw());
                    ctx.load_texture("uprisinghack logo", pixels, egui::TextureOptions::LINEAR)
                });
                let logo = logo.id();
                ui.scope(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.add(egui::Image::new((logo, Vec2::splat(48.0))).corner_radius(12));
                        ui.add_space(6.0);
                        look::title(ui, "Kid Icarus: Uprising");
                        ui.add_space(4.0);
                        ui.label(RichText::new("UprisingHack setup").size(14.0).color(SOFT));
                    });
                    ui.add_space(10.0);

                    if let Some(problem) = &self.setup.problem {
                        look::panel(ui, PROBLEM, |ui| {
                            ui.label(RichText::new("That file can't be booted").strong().size(14.0).color(PROBLEM));
                            ui.add_space(4.0);
                            ui.label(problem);
                        });
                        ui.add_space(12.0);
                    }
                    if self.setup.dropping {
                        look::panel(ui, SKY, |ui| {
                            ui.vertical_centered(|ui| ui.label(RichText::new("Drop your dump to use it").strong()));
                        });
                        ui.add_space(12.0);
                    }

                    match &step {
                        Step::Choose => {
                            ui.label("UprisingHack needs your own decrypted dump of Kid Icarus: Uprising (USA, Europe or Japan), or the homuhomu Undub: a .3ds, .cci, .cxi or .cia file, or one compressed by Azahar (.zcci, .zcxi, .zcia).");
                            ui.add_space(4.0);
                            ui.label(RichText::new("Drop it on this window or choose it below. UprisingHack remembers where it is, so leave it there. Its update can sit next to it.").color(SOFT));
                            ui.add_space(10.0);
                            if centred(ui, |ui| look::button(ui, "Choose your dump…", BUTTON, true)).clicked() {
                                actions.push(Action::ChooseDump);
                            }
                        }
                        Step::Recompiling(job) => {
                            ui.label(RichText::new("Recompiling the game").strong().size(14.0));
                            ui.add_space(4.0);
                            ui.label("UprisingHack turns the game's code into native code once, and again after each update. It takes a few minutes, and the game starts when it's done.");
                            ui.add_space(12.0);
                            look::progress(ui, job.stage().fraction(), &stage_text(job));
                            ui.add_space(10.0);
                            if let Some(wanted) = &wanted {
                                if centred(ui, |ui| look::button(ui, "Play now, slower until it's done", BUTTON, false)).clicked() {
                                    actions.push(Action::Play(wanted.path.clone()));
                                }
                                ui.add_space(8.0);
                                if centred(ui, |ui| look::button(ui, "Cancel", SMALL, false)).clicked() {
                                    actions.push(Action::CancelRecompile(wanted.program_id));
                                }
                            }
                        }
                        Step::Waiting(Wait::Checking) => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new("Looking for a C compiler").strong().size(14.0));
                            });
                            ui.add_space(4.0);
                            ui.label("UprisingHack tries the C compilers on this computer, and one it downloaded before. This can take a minute, and the recompile starts after.");
                        }
                        Step::Waiting(Wait::Offer) => {
                            ui.label(RichText::new("Waiting to recompile").strong().size(14.0));
                            ui.add_space(4.0);
                            ui.label("Choose a C compiler in the Recompile window and the recompile starts.");
                        }
                        Step::Waiting(Wait::Turn) => {
                            ui.label(RichText::new("Waiting to recompile").strong().size(14.0));
                            ui.add_space(4.0);
                            ui.label("The recompile starts once the one before it is done.");
                        }
                        Step::Failed(error) => {
                            look::panel(ui, PROBLEM, |ui| {
                                ui.label(RichText::new("Recompiling failed").strong().size(14.0).color(PROBLEM));
                                ui.add_space(4.0);
                                ui.label(error.as_str());
                            });
                            ui.add_space(10.0);
                            if let Some(wanted) = &wanted {
                                if centred(ui, |ui| look::button(ui, "Try again", BUTTON, true)).clicked() {
                                    actions.push(Action::Recompile(vec![wanted.clone()]));
                                }
                                ui.add_space(8.0);
                                if centred(ui, |ui| look::button(ui, "Play without recompiling (slower)", BUTTON, false)).clicked() {
                                    actions.push(Action::Play(wanted.path.clone()));
                                }
                            }
                        }
                        Step::Ready(built) => {
                            if let Some(wanted) = &wanted {
                                let (line, play, recompile) = match built {
                                    Built::Current => ("Recompiled and ready to play.", "Play", "Recompile again"),
                                    Built::Outdated => ("Recompiled by an older UprisingHack. Recompiling it again, a few minutes, makes it run better.", "Recompile", "Play anyway"),
                                    Built::No => ("Not recompiled yet. Recompiling takes a few minutes, and the game runs much slower without it.", "Recompile", "Play without recompiling (slower)"),
                                };
                                ui.label(line);
                                ui.add_space(10.0);
                                let (first, second) = if *built == Built::Current {
                                    (Action::Play(wanted.path.clone()), Action::Recompile(vec![wanted.clone()]))
                                } else {
                                    (Action::Recompile(vec![wanted.clone()]), Action::Play(wanted.path.clone()))
                                };
                                if centred(ui, |ui| look::button(ui, play, BUTTON, true)).clicked() {
                                    actions.push(first);
                                }
                                ui.add_space(8.0);
                                if centred(ui, |ui| look::button(ui, recompile, BUTTON, false)).clicked() {
                                    actions.push(second);
                                }
                            }
                        }
                    }

                    if let Some(dump) = dump {
                        ui.add_space(10.0);
                        look::panel(ui, Color32::TRANSPARENT, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Dump").strong());
                                    let shown = dump.display().to_string();
                                    ui.add(egui::Label::new(RichText::new(&shown).size(11.5).color(SOFT)).truncate()).on_hover_text(shown);
                                });
                                if !matches!(step, Step::Recompiling(_)) && ui.link("Choose another dump…").clicked() {
                                    actions.push(Action::ChooseDump);
                                }
                            });
                    }

                    ui.add_space(12.0);
                    let (rule, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
                    ui.painter().hline(rule.x_range(), rule.center().y, egui::Stroke::new(1.0, Color32::from_white_alpha(40)));
                    ui.add_space(12.0);
                    let count = if wanted.is_some() { 3.0 } else { 2.0 };
                    let gap = 10.0;
                    let lead = ((ui.available_width() - (SMALL.x * count + gap * (count - 1.0))) / 2.0).max(0.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.add_space(lead);
                        if let Some(wanted) = &wanted {
                            if look::button(ui, "Mods", SMALL, false).on_hover_text("Switch the game's Mods on or off, and set which wins where two change the same thing.").clicked() {
                                actions.push(Action::Mods(wanted.clone()));
                            }
                        }
                        if look::button(ui, "Settings", SMALL, false).clicked() {
                            self.settings_open = true;
                        }
                        if look::button(ui, "Quit", SMALL, false).clicked() {
                            actions.push(Action::Quit);
                        }
                    });
                    ui.add_space(4.0);
                });
            });
        actions
    }
}

/// a button in the middle of the card
fn centred(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> egui::Response) -> egui::Response {
    ui.vertical_centered(add).inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_asks_for_a_dump_first() {
        assert!(matches!(step(None, None, None, Built::No), Step::Choose));
        assert!(matches!(step(None, None, Some(Wait::Checking), Built::Current), Step::Choose));
    }

    #[test]
    fn a_dump_w_no_recompile_going_is_ready_as_built() {
        let dump = Some(Path::new("kiu.cia"));
        assert!(matches!(step(dump, None, None, Built::No), Step::Ready(Built::No)));
        assert!(matches!(step(dump, None, None, Built::Outdated), Step::Ready(Built::Outdated)));
        assert!(matches!(step(dump, None, None, Built::Current), Step::Ready(Built::Current)));
        assert!(matches!(step(dump, None, Some(Wait::Checking), Built::No), Step::Waiting(Wait::Checking)));
        assert!(matches!(step(dump, None, Some(Wait::Offer), Built::No), Step::Waiting(Wait::Offer)));
    }

    #[test]
    fn a_failed_recompile_says_so_until_one_goes_through() {
        let dump = Some(Path::new("kiu.cia"));
        let failed = Job::at_stage(0x0004_0000_0003_0100, Stage::Failed("the compiler stopped".to_owned()));
        assert!(matches!(step(dump, Some(&failed), None, Built::No), Step::Failed(error) if error == "the compiler stopped"));
        // an older build still there plays, so the card says so instead
        assert!(matches!(step(dump, Some(&failed), None, Built::Current), Step::Ready(Built::Current)));
        let cancelled = Job::at_stage(0x0004_0000_0003_0100, Stage::Failed("cancelled".to_owned()));
        assert!(matches!(step(dump, Some(&cancelled), None, Built::No), Step::Ready(Built::No)));
    }

    /// each step of the card draws, whole and w/o scrolling, inside a 640 by 480 window
    #[test]
    fn every_step_draws_inside_a_small_window() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(640.0, 480.0));
        let id = 0x0004_0000_0003_0100;
        let jobs = [
            vec![],
            vec![Job::at_stage(id, Stage::Downloading(0.4))],
            vec![Job::at_stage(id, Stage::Compiling { done: 3, total: 9 })],
            vec![Job::at_stage(id, Stage::Failed("the compiler stopped".to_owned()))],
        ];
        for (dump, built, problem) in [
            (None, Built::No, None),
            (None, Built::No, Some("That's an update or DLC.")),
            (Some("kiu.cia"), Built::No, None),
            (Some("kiu.cia"), Built::Outdated, None),
            (Some("kiu.cia"), Built::Current, None),
        ] {
            for jobs in &jobs {
                let setup = Setup { problem: problem.map(str::to_owned), dropping: false, program_id: dump.map(|_| id), built, ..Setup::default() };
                let mut menus = Menus { setup, ..Menus::default() };
                let settings = Settings { dump: dump.map(std::path::PathBuf::from), ..Settings::default() };
                for _ in 0..3 {
                    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                    ctx.run_ui(input, |ui| drop(menus.setup(ui, &settings, jobs, &[], false))).drop_without_applying_deltas();
                }
                let card = ctx.memory(|memory| memory.area_rect(egui::Id::new("setup screen"))).unwrap();
                assert!(screen.contains_rect(card), "{card:?} in {screen:?}");
            }
        }
    }

    #[test]
    fn a_recompile_going_shows_its_bar() {
        let dump = Some(Path::new("kiu.cia"));
        let going = Job::at_stage(0x0004_0000_0003_0100, Stage::Compiling { done: 3, total: 9 });
        assert!(matches!(step(dump, Some(&going), None, Built::Outdated), Step::Recompiling(_)));
    }
}
