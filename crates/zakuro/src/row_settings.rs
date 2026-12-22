//! the settings Solo Pause's Rows step through with Left, Right and A
//! (`aim_mouse::SETTING_ROWS`): what each shows, and the value before and
//! after it. The ranges are the UprisingHack Window's own.

use zakuro_core::aim_mouse::RowStep;

use crate::preferences::{Aim, Movement, Presentation};
use crate::settings::{self, Filter, FrameRate, GameSettings, Screens, Settings};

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
    range: (f32, f32),
    step: f32,
    percent: bool,
    effect: Effect,
}

/// near enough to a step to be on it
const ON_STEP: f32 = 0.01;

impl Slider {
    fn of(row: &str) -> Option<Slider> {
        macro_rules! slider {
            ($($field:ident).+, $range:expr, $step:expr, $percent:expr, $effect:expr) => {
                Slider {
                    get: |settings| settings.pc.$($field).+,
                    set: |settings| &mut settings.pc.$($field).+,
                    range: $range,
                    step: $step,
                    percent: $percent,
                    effect: $effect,
                }
            };
        }
        use Effect::{Saved, View};
        Some(match row {
            "walk_speed" => slider!(movement.walk_lean, Movement::WALK_LEAN, 0.05, true, Saved),
            "air_mouse_sensitivity" => slider!(aim.air_mouse_sensitivity, Aim::MOUSE_SENSITIVITY, 0.05, false, Saved),
            "land_mouse_sensitivity" => slider!(aim.land_mouse_sensitivity, Aim::MOUSE_SENSITIVITY, 0.05, false, Saved),
            "air_stick_sensitivity" => slider!(aim.air_stick_sensitivity, Aim::STICK_SENSITIVITY, 0.05, false, Saved),
            "land_stick_sensitivity" => slider!(aim.land_stick_sensitivity, Aim::STICK_SENSITIVITY, 0.05, false, Saved),
            "gyro_sensitivity" => slider!(aim.gyro_sensitivity, Aim::GYRO_SENSITIVITY, 0.05, false, Saved),
            "dead_zone" => slider!(aim.dead_zone, Aim::DEAD_ZONE, 0.01, false, Saved),
            "field_of_view" => slider!(presentation.field_of_view, Presentation::FIELD_OF_VIEW, 0.05, true, View),
            "land_camera_distance" => slider!(presentation.land_camera_distance, Presentation::LAND_CAMERA, 0.05, true, View),
            "hud_scale" => slider!(presentation.hud_scale, Presentation::HUD, 0.05, false, View),
            "portrait_scale" => slider!(presentation.portrait_scale, Presentation::PORTRAIT, 0.05, false, View),
            _ => return None,
        })
    }

    fn last(&self) -> f32 {
        ((self.range.1 - self.range.0) / self.step).round()
    }

    /// how many steps up its range a value is, a fraction between two
    fn at(&self, value: f32) -> f32 {
        ((value - self.range.0) / self.step).clamp(0.0, self.last())
    }

    fn shown(&self, settings: &Settings) -> Shown {
        let value = (self.get)(settings).clamp(self.range.0, self.range.1);
        let at = self.at(value);
        Shown {
            text: if self.percent { format!("{:.0}%", value * 100.0) } else { format!("{value:.2}") },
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

fn rates(display_hz: f64) -> Vec<FrameRate> {
    FrameRate::ALL.into_iter().filter(|rate| rate.fits(display_hz)).collect()
}

fn screens_name(layout: Screens) -> &'static str {
    match layout {
        Screens::Stacked => "Stacked",
        Screens::SideBySide => "Side by Side",
        Screens::LargeTop => "Large Top",
        Screens::TopOnly => "Top Only",
        Screens::BottomOnly => "Bottom Only",
    }
}

fn rate_name(rate: FrameRate, display_hz: f64) -> String {
    match (rate.refreshes_at(display_hz), rate.cap()) {
        (Some(refreshes), _) => format!("{:.0} FPS", display_hz / f64::from(refreshes)),
        (None, Some(cap)) => format!("Max {cap}"),
        (None, None) => "Uncapped".to_owned(),
    }
}

fn choice<T: Copy + PartialEq>(choices: &[T], now: T, text: String) -> Shown {
    let at = choices.iter().position(|&choice| choice == now);
    Shown { text, before: at.is_some_and(|at| at > 0), after: at.is_none_or(|at| at + 1 < choices.len()) }
}

/// the choice a step gives; from one that is none of them, the first.
fn chosen<T: Copy + PartialEq>(choices: &[T], now: T, step: RowStep) -> T {
    let Some(at) = choices.iter().position(|&choice| choice == now) else { return choices[0] };
    choices[match step {
        RowStep::Back => at.saturating_sub(1),
        RowStep::Forward => (at + 1).min(choices.len() - 1),
        RowStep::Around => (at + 1) % choices.len(),
    }]
}

/// what a Row says. `active` are the settings the running game plays with,
/// its own among them.
pub fn shown(row: &str, settings: &Settings, active: &Settings, display_hz: f64) -> Option<Shown> {
    if let Some(slider) = Slider::of(row) {
        return Some(slider.shown(settings));
    }
    Some(match row {
        "screen_layout" => choice(arrangements(settings.dual_screen), active.layout, screens_name(active.layout).to_owned()),
        "filter" => choice(&Filter::ALL, active.filter, active.filter.name().to_owned()),
        "frame_rate" => choice(&rates(display_hz), settings.frame_rate, rate_name(settings.frame_rate, display_hz)),
        _ => return None,
    })
}

/// gives a Row's setting the value a step away, the running game's own one
/// when it has one, and says what putting it to use takes; nothing when it
/// stays as it was.
pub fn step(row: &str, step: RowStep, settings: &mut Settings, program_id: Option<u64>, display_hz: f64) -> Option<Effect> {
    if let Some(slider) = Slider::of(row) {
        let value = (slider.set)(settings);
        let next = slider.stepped(*value, step);
        return (std::mem::replace(value, next) != next).then_some(slider.effect);
    }
    fn give<T: PartialEq>(setting: &mut T, next: T) -> Option<Effect> {
        (std::mem::replace(setting, next) != *setting).then_some(Effect::Everything)
    }
    let key = program_id.map(settings::game_key).unwrap_or_default();
    match row {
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
