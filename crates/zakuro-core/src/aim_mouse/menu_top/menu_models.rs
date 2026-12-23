//! Checks the hand-written Layer lists against the models each Scripted
//! Menu's own file holds (`menu_models.txt`, written from a dump by
//! `kiu/scripts/menu_models.py`): a model no Layer owns is drawn by the
//! leftover, where the editor can't place it.

use super::*;

const LIST: &str = include_str!("menu_models.txt");

/// Screens shown under another Screen's MENUID (`SCREEN_MENUS`): the SpotPass
/// Dialog under Other's, Birthday Entry under Profile Yes/No's.
const HOSTED: [(usize, u8); 2] = [(CHOICE_BOX, 22), (33, 45)];

/// No one has looked at what it draws or whether it needs a Layer.
const UNREVIEWED: &str = "unreviewed";
/// The file's `BtBG` body: Controls are placed on the top screen's art, and
/// the bottom screen's background is not drawn there.
const BOTTOM_BACKGROUND: &str = "the bottom screen's background, left out of the top screen";
const CHOICE_BOX_LAYER: &str = "the shared choice box, drawn by its Dialog's own layer (`CHOICE_BOX_DIALOG`)";

/// Models no Layer owns, by MENUID, each with why. A model that gains a
/// Layer may stay listed; a new model without one may not be left out.
const UNOWNED: &[(u8, &str, &[&str])] = &[
    (2, CHOICE_BOX_LAYER, &["MenCmnWindowBt0000"]),
    (2, "File Select's Layers are its mesh nodes (`file_models`)", &["MenSelFileUp0001"]),
    (3, BOTTOM_BACKGROUND, &["MenSgHomeBt0000"]),
    (3, UNREVIEWED, &["MenSgHomeBt0007"]),
    (3, "draws nothing on Solo Hub (no mesh nodes)", &["MenCmnUpFace0000"]),
    (4, BOTTOM_BACKGROUND, &["MenTopBtBg0000"]),
    (10, BOTTOM_BACKGROUND, &["MenTrymissionBt0000"]),
    (11, BOTTOM_BACKGROUND, &["MenAlterBt0000"]),
    (12, UNREVIEWED, &["MenAlterbuyBt0121", "MenAlterbuyBt0122", "MenAlterbuyBt0132"]),
    (13, BOTTOM_BACKGROUND, &["MenStockroomBt0000"]),
    (13, UNREVIEWED, &["MenStockroomUp0010", "MenStockroomUp0011", "MenStockroomUp0012", "MenStockroomUp0013", "MenStockroomUp9999"]),
    (14, BOTTOM_BACKGROUND, &["MenEquipBt0000"]),
    (15, BOTTOM_BACKGROUND, &["MenCmnBg0000"]),
    (16, BOTTOM_BACKGROUND, &["MenCmnBg0000"]),
    (17, BOTTOM_BACKGROUND, &["MenOptionTopBt0000"]),
    (18, BOTTOM_BACKGROUND, &["MenEquipBt0200"]),
    (18, UNREVIEWED, &["MenEquipBt0223", "MenEquipBt0216", "MenCmnWindowBt0000", "MenEquipUp0201", "MenEquipUp0211", "MenEquipUp0203"]),
    (19, BOTTOM_BACKGROUND, &["MenOptionControlBt0000"]),
    (21, BOTTOM_BACKGROUND, &["MenOptionSoundBt0000"]),
    (22, BOTTOM_BACKGROUND, &["MenOptionOtherBt0000"]),
    (23, BOTTOM_BACKGROUND, &["MenOptionOtherCaptionBt0000"]),
    (23, "not loaded into the Subtitles scene; the live preview is drawn by the 2D top pass", &["MenOptionOtherCaptionUp0000"]),
    (25, BOTTOM_BACKGROUND, &["MenOptionTopBt0000"]),
    (26, UNREVIEWED, &["MenAltermixUp0001", "MenAltermixUp0102"]),
    (37, UNREVIEWED, &["MenAltersoldBt0133"]),
    (37, CHOICE_BOX_LAYER, &["MenCmnWindowBt0000"]),
    (39, BOTTOM_BACKGROUND, &["MenOptionNameBt0000"]),
    (42, BOTTOM_BACKGROUND, &["MenEquipBt0100"]),
    (42, UNREVIEWED, &["MenEquipBt0101"]),
    (43, BOTTOM_BACKGROUND, &["MenEquipBt0100"]),
    (43, UNREVIEWED, &["MenEquipBt0101", "MenEquipBt0132", "MenEquipUp0003"]),
    (44, CHOICE_BOX_LAYER, &["MenCmnWindowBt0000"]),
    (44, UNREVIEWED, &["MenColVisionBt0004", "MenColVisionUp0001", "MenColVisionUp0004"]),
    (45, BOTTOM_BACKGROUND, &["MenSelnameBt0000"]),
    (46, "unused enemy model in the menu file; live idols load as Dol* models", &["EnmOctos00"]),
    (46, "draws nothing on Idols; the floor shadow is CircleShadow", &["maru_kage"]),
    (48, UNREVIEWED, &["MenColGifBt0005", "MenColGifUp0001"]),
    (51, UNREVIEWED, &["MenContinueBt0002", "MenContinueBt0006", "MenContinueBt0007", "MenCmnScbar", "MenContinueBt0008", "MenContinueBt0009", "MenContinueUp0002", "MenContinueUp0003"]),
];

/// MENUID, bottom models, top models.
fn menus() -> impl Iterator<Item = (u8, Vec<&'static str>, Vec<&'static str>)> {
    LIST.lines().filter(|line| !line.starts_with('#')).map(|line| {
        let (id, models) = line.split_once(' ').expect("a MENUID, then models");
        let (bottom, top) = models.split_once('|').expect("bottom | top");
        (id.parse().expect("a MENUID"), bottom.split_whitespace().collect(), top.split_whitespace().collect())
    })
}

/// whether a Layer of the Screen draws any of this model.
fn owned(screen: usize, model: &str) -> bool {
    let covers = |owner: &str| owner.strip_suffix('*').map_or(owner == model, |prefix| model.starts_with(prefix));
    let slider = |part: &str| matches!(part, "MenOptionSoundBt0002" | "MenOptionSoundBt0003" | "MenOptionSoundBt0004")
        && matches!(model, "MenOptionSoundBt0001" | "MenOptionSoundBt0006");
    top_layers(screen).iter().chain(bottom_layers(screen)).any(|&(_, owner, _)| covers(owner))
        || texture_layers(screen).iter().any(|&(_, owner, _)| owner == model)
        || screen_dialogs(screen).any(|(owner, ..)| owner == model)
        || layout(screen, 400.0).1.iter().any(|part| {
            part.idol.is_some_and(|group| group.owns(model))
                || part.model.is_some_and(|part| part == model || board_companions(part).contains(&model) || slider(part))
        })
}

/// the Screens a MENUID shows.
fn screens_of(id: u8) -> Vec<usize> {
    (0..ScreenTransform::scripted_len()).filter(|&screen| menus_of(screen).contains(&id) || HOSTED.contains(&(screen, id))).collect()
}

fn excused(id: u8, model: &str) -> bool {
    UNOWNED.iter().any(|&(menu, _, models)| menu == id && models.contains(&model))
}

#[test]
fn every_menu_model_has_a_layer() {
    let mut missing = Vec::new();
    for (id, bottom, top) in menus() {
        let screens = screens_of(id);
        if screens.is_empty() { continue; }
        // Chapter Select is drawn from its whole scene by `chapter_models`,
        // cut into Layers by box, not by model.
        if screens.iter().any(|&screen| chapter_select(screen)) { continue; }
        for (side, models) in [("bottom", bottom), ("top", top)] {
            for model in models {
                if !excused(id, model) && !screens.iter().any(|&screen| owned(screen, model)) {
                    missing.push(format!("{} (MENUID {id}) {side}: {model}", ScreenTransform::scripted(screens[0]).id.name()));
                }
            }
        }
    }
    assert!(missing.is_empty(), "models without a Layer; add one to the Screen's list in screen_transform.rs, or name it in UNOWNED:\n{}", missing.join("\n"));
}

#[test]
fn every_menu_has_its_models_listed_and_every_exception_is_one_of_them() {
    let listed: std::collections::BTreeMap<u8, Vec<&str>> = menus().map(|(id, bottom, top)| (id, [bottom, top].concat())).collect();
    for screen in 0..ScreenTransform::scripted_len() {
        for id in menus_of(screen) { assert!(listed.contains_key(id), "MENUID {id} is in menu_models.txt"); }
        assert!(!menus_of(screen).is_empty() || HOSTED.iter().any(|&(hosted, _)| hosted == screen), "Screen {screen} has a MENUID or a host");
    }
    for &(id, why, models) in UNOWNED {
        assert!(!why.is_empty());
        for model in models { assert!(listed[&id].contains(model), "{model} is a model of MENUID {id}"); }
    }
}
