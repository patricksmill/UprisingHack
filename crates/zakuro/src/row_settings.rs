//! the settings Solo Pause's Rows step through with Left, Right and A
//! (`aim_mouse::SETTING_ROWS`): what each shows, and the value before and
//! after it. The ranges are the UprisingHack Window's own.

use zakuro_core::aim_mouse::RowStep;
use zakuro_core::settings_schema::{Control, Value};
use crate::menus::look::{self, Hint, Slide};
use crate::settings_registry::lookup;

use crate::preferences::{Aim, Movement, Presentation};
use crate::settings::{self, Filter, FrameRate, GameSettings, Presentation as VSyncMode, Screens, Settings, Stereo3d};

/// what a Row says, and whether it has a value before and after that one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub text: String,
    pub before: bool,
    pub after: bool,
}

/// what a changed setting needs to be in use, each more than the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Effect {
    /// only saving: it is read every frame
    Saved,
    /// the running game told of the HUD's size and the camera's place
    View,
    /// all the settings put to use, as the UprisingHack Window does
    Everything,
}

/// a setting that is a number of a range, in steps from its low end.
struct Slider {
    get: fn(&Settings) -> f32,
    set: fn(&mut Settings) -> &mut f32,
    scale: Scale,
    percent: bool,
    effect: Effect,
}

/// near enough to a step to be on it
const ON_STEP: f32 = 0.01;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Group { Camera, Movement, Both, Mouse, Stick, AimMode, Idols }

macro_rules! preferences {
    ($($page:ident { $($key:ident, $part:ident.$field:ident, $range:expr, $step:expr, $percent:expr, $effect:ident, $group:ident, $short:literal, $label:literal, $help:literal;)* })* ; Toggles {
        $($where:ident, $section:ident.$toggle:ident, $title:literal, $hint:literal $(, ($body:literal, $native:literal))?;)*
    }) => {
        pub(crate) fn send(p: &crate::preferences::PcPreferences, rows: &mut zakuro_core::aim_mouse::RowSettings) {
            $($(rows.set_value($body, p.$section.$toggle);)?)*
            rows.stick_invert_x = p.aim.stick_invert_x;
            rows.gyro_invert_x = p.aim.gyro_invert_x;
            rows.modern_aiming = p.aim.modern_aiming;
            rows.aim_assist = p.aim.aim_assist;
        }

        pub(crate) fn receive(p: &mut crate::preferences::PcPreferences, rows: &zakuro_core::aim_mouse::RowSettings) -> bool {
            let mut changed = false;
            $($(if let Some(value) = rows.value($body) {
                changed |= std::mem::replace(&mut p.$section.$toggle, value) != value;
            })?)*
            changed |= std::mem::replace(&mut p.aim.stick_invert_x, rows.stick_invert_x) != rows.stick_invert_x;
            changed |= std::mem::replace(&mut p.aim.gyro_invert_x, rows.gyro_invert_x) != rows.gyro_invert_x;
            changed |= std::mem::replace(&mut p.aim.modern_aiming, rows.modern_aiming) != rows.modern_aiming;
            changed |= std::mem::replace(&mut p.aim.aim_assist, rows.aim_assist) != rows.aim_assist;
            changed
        }

        impl Slider {
            fn of(row: &str) -> Option<Self> {
                Some(match row {
                    $($(stringify!($key) => Self {
                        get: |s| s.pc.$part.$field,
                        set: |s| &mut s.pc.$part.$field,
                        scale: Scale { range: $range, step: $step },
                        percent: $percent,
                        effect: Effect::$effect,
                    },)*)*
                    _ => return None,
                })
            }
        }

        pub(crate) fn controls(ui: &mut egui::Ui, settings: &mut Settings, group: Group) {
            use crate::preferences::GyroMode;
            $($(if group == Group::$group {
                let enabled = stringify!($key) != "gyro_sensitivity" || settings.pc.aim.gyro != GyroMode::Off;
                let (low, high) = $range;
                let mut slider = Slide::new(&mut settings.pc.$part.$field, low..=high, $label);
                if $percent {
                    slider = slider.reads(|v| format!("{:.0}%", v * 100.0));
                }
                let response = ui.add_enabled_ui(enabled, |ui| slider.show(ui)).inner;
                if !$help.is_empty() { response.hint($help); }
            })*)*
            $(if group == Group::$where {
                let enabled = stringify!($toggle) != "aim_assist" || settings.pc.aim.modern_aiming;
                let response = ui.add_enabled_ui(enabled, |ui| look::toggle(ui, &mut settings.pc.$section.$toggle, $title)).inner;
                if !$hint.is_empty() { response.hint($hint); }
            })*
            if group == Group::Stick && crate::menus::native::look(ui).is_some() {
                look::choice(ui, &mut settings.pc.aim.gyro, "Gyro aim", GYRO.map(|(mode, _)| mode), |mode| GYRO.iter().find(|(each, _)| each == mode).map_or("", |(_, name)| name));
            } else if group == Group::Stick {
                ui.horizontal(|ui| {
                    ui.label("Gyro aim");
                    for (mode, name) in GYRO {
                        ui.radio_value(&mut settings.pc.aim.gyro, mode, name);
                    }
                });
            }
        }

        #[cfg(test)]
        pub(crate) fn launcher_controls() -> Vec<serde_json::Value> {
            use serde_json::json;
            let s = Settings::default();
            let mut items = Vec::new();
            $($( {
                let (min,max): (f32,f32) = $range;
                let key = concat!("pc.",stringify!($part),"/",stringify!($field));
                items.push(json!({"id":stringify!($key),"label":$label,"help":$help,
                    "group":if Group::$group == Group::Camera {"Presentation"} else {"Controls"},
                    "defaults":{(key):format!("{:?}",s.pc.$part.$field)},
                    "slider":{"key":key,"min":min.to_string().parse::<f64>().unwrap(),"max":max.to_string().parse::<f64>().unwrap(),"step":$step,"format":"%.2f"}}));
            } )*)*
            $( {
                let key = concat!("pc.",stringify!($section),"/",stringify!($toggle));
                items.push(json!({"id":stringify!($toggle),"label":$title,"help":$hint,"group":"Controls",
                    "defaults":{(key):s.pc.$section.$toggle.to_string()},
                    "choices":[{"label":"Off","set":{(key):"false"}},{"label":"On","set":{(key):"true"}}]}));
            } )*
            let choices = GYRO.map(|(v,label)|json!({"label":label,"set":{"pc.aim/gyro":toml::Value::try_from(v).unwrap().to_string()}}));
            items.push(json!({"id":"gyro","label":"Gyro aim","help":"Aim by turning a controller that has a gyro.","group":"Controls","choices":choices,
                "defaults":{"pc.aim/gyro":toml::Value::try_from(s.pc.aim.gyro).unwrap().to_string()}}));
            for item in &mut items {
                if matches!(item["id"].as_str(), Some("air_stick_sensitivity" | "land_stick_sensitivity" | "gyro_sensitivity" | "dead_zone")) { item["advanced"] = json!(true); }
                if item["help"] == "" { item.as_object_mut().unwrap().remove("help"); }
            }
            items
        }
    };
}
use crate::preferences::GyroMode;
const GYRO: [(GyroMode,&str);3] = [(GyroMode::Off,"Off"),(GyroMode::Always,"Always on"),(GyroMode::Hold,"Hold to aim")];
zakuro_core::preference_catalogue!(preferences);

struct Scale {
    range: (f32, f32),
    step: f32,
}

impl Scale {
    fn last(&self) -> f32 {
        ((self.range.1 - self.range.0) / self.step).round()
    }

    /// how many steps up its range a value is, a fraction between two
    fn at(&self, value: f32) -> f32 {
        ((value - self.range.0) / self.step).clamp(0.0, self.last())
    }

    fn shown(&self, value: f32, percent: bool) -> Shown {
        let value = value.clamp(self.range.0, self.range.1);
        let at = self.at(value);
        Shown {
            text: if percent { format!("{:.0}%", value * 100.0) } else { format!("{value:.2}") },
            before: at > ON_STEP,
            after: at < self.last() - ON_STEP,
        }
    }

    /// the value a step gives: the next on the steps, from one between two too
    fn stepped(&self, value: f32, step: RowStep) -> f32 {
        let at = self.at(value);
        let after = ((at + ON_STEP).floor() + 1.0).min(self.last());
        let to = match step {
            RowStep::Back => ((at - ON_STEP).ceil() - 1.0).max(0.0),
            RowStep::Forward => after,
            RowStep::Around if at >= self.last() - ON_STEP => 0.0,
            RowStep::Around => after,
        };
        // two decimals, as shown, so the file has no 0.55000001
        ((self.range.0 + to * self.step) * 100.0).round() / 100.0
    }
}

/// the arrangements Dual Screen Mode, on or off, can show: the ones it
/// switches between (`menus::dual_screen`).
fn arrangements(dual_screen: bool) -> &'static [Screens] {
    if dual_screen { &[Screens::Stacked, Screens::SideBySide, Screens::LargeTop] } else { &[Screens::TopOnly] }
}

pub(crate) fn rates(display_hz: f64) -> Vec<FrameRate> {
    FrameRate::ALL.into_iter().filter(|rate| rate.fits(display_hz)).collect()
}

fn screens_name(layout: Screens) -> &'static str {
    match layout {
        Screens::Stacked => "Stacked",
        Screens::SideBySide => "Side by Side",
        Screens::LargeTop => "Large Top",
        Screens::TopOnly => "Top Only",
        Screens::BottomOnly => "Bottom Only",
        Screens::SecondDisplay => "Second Display",
    }
}

fn rate_name(rate: FrameRate, display_hz: f64) -> String {
    match (rate.refreshes_at(display_hz), rate.cap()) {
        (Some(refreshes), _) => format!("{:.0} FPS", display_hz / f64::from(refreshes)),
        (None, Some(cap)) => format!("Max {cap}"),
        (None, None) => "Uncapped".to_owned(),
    }
}

const GYRO_MODES: [GyroMode; 3] = [GyroMode::Off, GyroMode::Always, GyroMode::Hold];
const RESOLUTIONS: [u32; 9] = [1, 2, 3, 4, 5, 6, 7, 8, 9];
const DEPTH_STEPS: [u32; 21] = [
    0, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100,
];
const MASTER_VOLUME: Scale = Scale { range: (0.0, 1.0), step: 0.05 };

fn gyro_mode_name(mode: GyroMode) -> &'static str {
    match mode {
        GyroMode::Off => "Off",
        GyroMode::Always => "Always",
        GyroMode::Hold => "Hold",
    }
}

fn vsync_name(mode: VSyncMode) -> &'static str {
    match mode {
        VSyncMode::Auto => "Auto",
        VSyncMode::VSync => "V-Sync",
        VSyncMode::AdaptiveVSync => "Adaptive",
        VSyncMode::FastVSync => "Fast",
        VSyncMode::Off => "Off",
    }
}

fn stereo_name(mode: Stereo3d) -> &'static str {
    match mode {
        Stereo3d::Off => "Off",
        Stereo3d::Anaglyph => "Anaglyph",
        Stereo3d::SideBySide => "Side by Side",
        Stereo3d::HalfSideBySide => "Half SBS",
        Stereo3d::TopAndBottom => "Top/Bottom",
        Stereo3d::HalfTopAndBottom => "Half T/B",
        Stereo3d::Interlaced => "Interlaced",
    }
}

fn nearest_depth(depth: u32) -> u32 {
    ((depth.min(100) + 2) / 5 * 5).min(100)
}

fn choice<T: Copy + PartialEq>(choices: &[T], now: T, text: String) -> Shown {
    let at = choices.iter().position(|&choice| choice == now);
    Shown { text, before: at.is_some_and(|at| at > 0), after: at.is_none_or(|at| at + 1 < choices.len()) }
}

/// the choice a step gives; from one that is none of them, the first.
fn chosen<T: Clone + PartialEq>(choices: &[T], now: T, step: RowStep) -> T {
    let Some(at) = choices.iter().position(|choice| *choice == now) else { return choices[0].clone() };
    choices[match step {
        RowStep::Back => at.saturating_sub(1),
        RowStep::Forward => (at + 1).min(choices.len() - 1),
        RowStep::Around => (at + 1) % choices.len(),
    }].clone()
}

/// what a Row says. `active` are the settings the running game plays with,
/// its own among them.
pub fn shown(row: &str, settings: &Settings, active: &Settings, display_hz: f64) -> Option<Shown> {
    if let Some(slider) = Slider::of(row) {
        return Some(slider.scale.shown((slider.get)(settings), slider.percent));
    }
    if let Some(binding) = lookup(row) {
        return match (&binding.field.control, (binding.read)(&settings.pc.presentation)) {
            (Control::Choice { choices }, Value::Choice(name)) => {
                let at = choices.iter().position(|v| v == &name)?;
                Some(Shown { text: name, before: at > 0, after: at + 1 < choices.len() })
            }
            (&Control::Slider { min, max, step }, Value::Number(n)) => {
                Some(Scale { range: (min as f32, max as f32), step: step as f32 }.shown(n as f32, false))
            }
            _ => None,
        };
    }
    Some(match row {
        "gyro_mode" => choice(&GYRO_MODES, settings.pc.aim.gyro, gyro_mode_name(settings.pc.aim.gyro).to_owned()),
        "master_volume" => MASTER_VOLUME.shown(settings.volume, true),
        "screen_layout" => choice(arrangements(settings.dual_screen), active.layout, screens_name(active.layout).to_owned()),
        "filter" => choice(&Filter::ALL, active.filter, active.filter.name().to_owned()),
        "frame_rate" => choice(&rates(display_hz), settings.frame_rate, rate_name(settings.frame_rate, display_hz)),
        "resolution" => choice(&RESOLUTIONS, active.resolution.clamp(1, zakuro_gpu::MAX_SCALE), format!("{}x", active.resolution.clamp(1, zakuro_gpu::MAX_SCALE))),
        "vsync" => choice(&VSyncMode::ALL, settings.presentation, vsync_name(settings.presentation).to_owned()),
        "stereo_3d" => choice(&Stereo3d::ALL, active.stereo, stereo_name(active.stereo).to_owned()),
        "depth_3d" => {
            let depth = active.depth_3d.min(100);
            choice(&DEPTH_STEPS, nearest_depth(depth), format!("{depth}%"))
        }
        _ => return None,
    })
}

/// gives a Row's setting the value a step away, the running game's own one
/// when it has one, and says what putting it to use takes; nothing when it
/// stays as it was.
pub fn step(row: &str, step: RowStep, settings: &mut Settings, program_id: Option<u64>, display_hz: f64) -> Option<Effect> {
    if let Some(slider) = Slider::of(row) {
        let value = (slider.set)(settings);
        let next = slider.scale.stepped(*value, step);
        return (std::mem::replace(value, next) != next).then_some(slider.effect);
    }
    fn give<T: PartialEq>(setting: &mut T, next: T) -> Option<Effect> {
        (std::mem::replace(setting, next) != *setting).then_some(Effect::Everything)
    }
    if let Some(binding) = lookup(row) {
        let p = &mut settings.pc.presentation;
        let current = (binding.read)(p);
        let (next, effect) = match (&binding.field.control, &current) {
            (Control::Choice { choices }, Value::Choice(name)) => {
                (Value::Choice(chosen(choices, name.clone(), step)), Effect::Everything)
            }
            (&Control::Slider { min, max, step: stride }, Value::Number(n)) => {
                let scale = Scale { range: (min as f32, max as f32), step: stride as f32 };
                (Value::Number(scale.stepped(*n as f32, step).into()), Effect::View)
            }
            _ => return None,
        };
        if next == current { return None; }
        (binding.write)(p, next);
        return Some(effect);
    }
    let key = program_id.map(settings::game_key).unwrap_or_default();
    match row {
        "gyro_mode" => {
            let next = chosen(&GYRO_MODES, settings.pc.aim.gyro, step);
            (std::mem::replace(&mut settings.pc.aim.gyro, next) != next).then_some(Effect::Saved)
        }
        "master_volume" => {
            let next = MASTER_VOLUME.stepped(settings.volume, step);
            give(&mut settings.volume, next)
        }
        "screen_layout" => {
            let choices = arrangements(settings.dual_screen);
            let layout = own(&mut settings.per_game, &key, |own| &mut own.layout).unwrap_or(&mut settings.layout);
            let next = chosen(choices, *layout, step);
            give(layout, next)
        }
        "filter" => {
            let filter = own(&mut settings.per_game, &key, |own| &mut own.filter).unwrap_or(&mut settings.filter);
            let next = chosen(&Filter::ALL, *filter, step);
            give(filter, next)
        }
        "frame_rate" => {
            let next = chosen(&rates(display_hz), settings.frame_rate, step);
            give(&mut settings.frame_rate, next)
        }
        "resolution" => {
            let res = own(&mut settings.per_game, &key, |own| &mut own.resolution).unwrap_or(&mut settings.resolution);
            let next = chosen(&RESOLUTIONS, (*res).clamp(1, zakuro_gpu::MAX_SCALE), step);
            give(res, next)
        }
        "vsync" => {
            let next = chosen(&VSyncMode::ALL, settings.presentation, step);
            give(&mut settings.presentation, next)
        }
        "stereo_3d" => {
            let stereo = own(&mut settings.per_game, &key, |own| &mut own.stereo).unwrap_or(&mut settings.stereo);
            let next = chosen(&Stereo3d::ALL, *stereo, step);
            give(stereo, next)
        }
        "depth_3d" => {
            let depth = own(&mut settings.per_game, &key, |own| &mut own.depth_3d).unwrap_or(&mut settings.depth_3d);
            let next = chosen(&DEPTH_STEPS, nearest_depth(*depth), step);
            give(depth, next)
        }
        _ => None,
    }
}

/// a setting the game has of its own, if it does.
fn own<'a, T>(
    per_game: &'a mut std::collections::BTreeMap<String, GameSettings>,
    key: &str,
    of: fn(&mut GameSettings) -> &mut Option<T>,
) -> Option<&'a mut T> {
    of(per_game.get_mut(key)?).as_mut()
}

#[cfg(test)]
mod tests {
    use super::*;
    use zakuro_core::aim_mouse::SETTING_ROWS;

    fn text(row: &str, settings: &Settings) -> String {
        shown(row, settings, settings, 144.0).unwrap().text
    }

    /// Right goes from the first value to the last and stays there, Left
    /// goes back over the same values, and A goes round to the first.
    #[test]
    fn controls_round_trip_without_overwriting_desktop_only_values() {
        let mut p = Settings::default().pc;
        p.aim.stick_invert_x = true;
        p.aim.mouse_invert_y = true;
        let mut rows = zakuro_core::aim_mouse::RowSettings::default();
        send(&p, &mut rows);
        assert!(rows.mouse_invert_y);
        assert!(!receive(&mut p, &rows));
        assert_eq!(rows.value("mouseaccel"), Some(false));
        rows.set_value("mouseaccel", true);
        assert!(receive(&mut p, &rows));
        assert!(p.aim.mouse_acceleration);
        rows.walk_by_default = !p.movement.walk_by_default;
        rows.gyro_invert_y = !p.aim.gyro_invert_y;
        assert!(receive(&mut p, &rows));
        assert_eq!(p.movement.walk_by_default, rows.walk_by_default);
        assert_eq!(p.aim.gyro_invert_y, rows.gyro_invert_y);
        assert!(p.aim.stick_invert_x);
        assert!(!receive(&mut p, &rows));
    }

    #[test]
    fn every_row_steps_through_its_values_and_back() {
        for row in SETTING_ROWS {
            let mut settings = Settings { dual_screen: true, layout: Screens::Stacked, ..Settings::default() };
            while shown(row, &settings, &settings, 144.0).unwrap().before {
                assert!(step(row, RowStep::Back, &mut settings, None, 144.0).is_some(), "{row}");
            }
            assert_eq!(step(row, RowStep::Back, &mut settings, None, 144.0), None, "{row} has none before");
            let mut texts = vec![text(row, &settings)];
            while shown(row, &settings, &settings, 144.0).unwrap().after {
                assert!(step(row, RowStep::Forward, &mut settings, None, 144.0).is_some(), "{row}");
                texts.push(text(row, &settings));
                assert!(texts.len() < 100, "{row} never ends");
            }
            assert_eq!(step(row, RowStep::Forward, &mut settings, None, 144.0), None, "{row} has none after");
            let mut distinct = texts.clone();
            distinct.sort();
            distinct.dedup();
            assert!(texts.len() > 2 && distinct.len() == texts.len(), "{row}: {texts:?}");
            // a value's box holds 16 characters
            assert!(texts.iter().all(|text| text.len() <= 12), "{row}: {texts:?}");

            let last = settings.clone();
            assert!(step(row, RowStep::Around, &mut settings, None, 144.0).is_some());
            assert_eq!(text(row, &settings), texts[0], "{row} goes round");
            settings = last;
            for expected in texts.iter().rev().skip(1) {
                step(row, RowStep::Back, &mut settings, None, 144.0);
                assert_eq!(&text(row, &settings), expected, "{row} going back");
            }
        }
    }

    /// the ends are the UprisingHack Window's
    #[test]
    fn a_slider_ends_where_the_windows_does() {
        for (row, low, high) in [
            ("walk_speed", "30%", "80%"), ("air_mouse_sensitivity", "0.10", "3.00"), ("land_stick_sensitivity", "0.25", "3.00"),
            ("gyro_sensitivity", "0.25", "4.00"), ("dead_zone", "0.00", "0.50"), ("field_of_view", "80%", "150%"),
            ("land_camera_distance", "100%", "160%"), ("hud_scale", "0.50", "1.00"), ("portrait_scale", "0.00", "1.00"),
        ] {
            let mut settings = Settings::default();
            while step(row, RowStep::Back, &mut settings, None, 144.0).is_some() {}
            assert_eq!(text(row, &settings), low, "{row}");
            while step(row, RowStep::Forward, &mut settings, None, 144.0).is_some() {}
            assert_eq!(text(row, &settings), high, "{row}");
        }
    }

    /// a value the window's slider left between two steps goes to the next
    /// one either way, and one outside the range comes back into it
    #[test]
    fn a_value_between_steps_goes_to_the_nearest_in_the_direction() {
        for (from, way, to) in [
            (0.73, RowStep::Forward, 0.75), (0.73, RowStep::Back, 0.7), (0.73, RowStep::Around, 0.75), (0.7, RowStep::Forward, 0.75),
            (0.7, RowStep::Back, 0.65), (9.0, RowStep::Back, 2.95), (-1.0, RowStep::Forward, 0.15), (3.0, RowStep::Around, 0.1),
        ] {
            let mut settings = Settings::default();
            settings.pc.aim.air_mouse_sensitivity = from;
            assert_eq!(step("air_mouse_sensitivity", way, &mut settings, None, 144.0), Some(Effect::Saved));
            assert_eq!(settings.pc.aim.air_mouse_sensitivity, to, "{from} {way:?}");
        }
    }

    /// without Dual Screen the top screen alone is the only arrangement, and
    /// one chosen elsewhere steps back to it
    #[test]
    fn the_screen_layouts_follow_dual_screen() {
        let mut settings = Settings::default();
        assert_eq!(shown("screen_layout", &settings, &settings, 60.0), Some(Shown { text: "Top Only".into(), before: false, after: false }));
        assert_eq!(step("screen_layout", RowStep::Around, &mut settings, None, 60.0), None);
        settings.layout = Screens::BottomOnly;
        assert_eq!(step("screen_layout", RowStep::Around, &mut settings, None, 60.0), Some(Effect::Everything));
        assert_eq!(settings.layout, Screens::TopOnly);
    }

    /// only the locks that keep the game at 30 fps are offered, as in the window
    #[test]
    fn the_frame_rates_follow_the_display() {
        let names = |hz| rates(hz).into_iter().map(|rate| rate_name(rate, hz)).collect::<Vec<_>>();
        assert_eq!(names(144.0), ["144 FPS", "72 FPS", "48 FPS", "Max 90", "Max 120", "Max 165", "Max 240", "Uncapped"]);
        assert_eq!(names(60.0)[..3], ["60 FPS", "30 FPS", "Max 90"]);
        assert_eq!(names(360.0)[..3], ["180 FPS", "120 FPS", "Max 90"]);
    }

    /// a game with a filter of its own changes that one, not everyone's
    #[test]
    fn a_games_own_setting_is_the_one_changed() {
        let id = 0x0004_0000_0003_0100;
        let mut settings = Settings::default();
        settings.per_game.insert(settings::game_key(id), GameSettings { filter: Some(Filter::Sharp), ..GameSettings::default() });
        assert_eq!(step("filter", RowStep::Forward, &mut settings, Some(id), 60.0), Some(Effect::Everything));
        assert_eq!((settings.filter, settings.for_game(Some(id)).filter), (Filter::Smooth, Filter::Pixels));
        // it has no arrangement of its own
        settings.dual_screen = true;
        settings.layout = Screens::Stacked;
        step("screen_layout", RowStep::Forward, &mut settings, Some(id), 60.0);
        assert_eq!(settings.layout, Screens::SideBySide);
    }
}
