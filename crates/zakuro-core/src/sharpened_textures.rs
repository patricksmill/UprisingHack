//! Sharpened Textures: the small textures of a title that are drawn again
//! at a multiple of their size with crisp, smoothed edges (zakuro-gpu's
//! sharpen), such as Kid Icarus: Uprising's hearts counter digits, which
//! otherwise look blurred stretched to a PC window.
//!
//! A config is JSON: `scale` (4 if not given) and `textures`, each named by
//! the texture pack name a dump gives it (`tex1_<w>x<h>_<hash>_<format>_mip0.png`),
//! with `regions`, the parts sharpened as `[left, top, right, bottom]` in the
//! texture's texels (all of it when none are given), and an optional
//! `scale` of its own. Only hashes and rectangles: the pictures are made
//! from the game's own textures, so no art of the game is kept.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;
use zakuro_gpu::sharpen::{Sharpened, SharpenedTextures};

/// the configs Zakuro carries, by title; every region's Kid Icarus takes the USA one's,
/// a texture another region draws differently has another hash and is left alone
const BUILT_IN: [(u64, &str); 4] = [
    (crate::aim_mouse::PROGRAM_ID, include_str!("../../../kiu/sharpened_textures/kiu.json")),
    (crate::aim_mouse::UNDUB_PROGRAM_ID, include_str!("../../../kiu/sharpened_textures/kiu.json")),
    (crate::aim_mouse::EUR_PROGRAM_ID, include_str!("../../../kiu/sharpened_textures/kiu.json")),
    (crate::aim_mouse::JPN_PROGRAM_ID, include_str!("../../../kiu/sharpened_textures/kiu.json")),
];

/// the scale of a texture whose config gives none
const DEFAULT_SCALE: u32 = 4;

/// the textures Zakuro sharpens for a title, none when it has no config
pub fn for_title(program_id: u64) -> Option<Arc<SharpenedTextures>> {
    let (_, text) = BUILT_IN.iter().find(|(title, _)| *title == program_id)?;
    match parse(text) {
        Ok(textures) if !textures.is_empty() => Some(Arc::new(SharpenedTextures::new(textures))),
        Ok(_) => None,
        Err(error) => {
            log::warn!("could not read the Sharpened Textures config, {error}");
            None
        }
    }
}

fn parse(text: &str) -> Result<HashMap<u64, Sharpened>, String> {
    let json: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| error.to_string())?;
    let scale = json["scale"].as_u64().map_or(DEFAULT_SCALE, |scale| scale.clamp(1, 8) as u32);
    let mut textures = HashMap::new();
    for (name, texture) in json["textures"].as_object().ok_or("it has no textures")? {
        let hash = zakuro_gpu::pack::hash_in_name(name).ok_or_else(|| format!("{name} is not a texture name, tex1_<w>x<h>_<hash>_<format>_mip0.png"))?;
        let (width, height) = texture_size(name).ok_or_else(|| format!("{name} gives no size"))?;
        let mut regions = Vec::new();
        for region in texture["regions"].as_array().into_iter().flatten() {
            let edges: Vec<u32> = region.as_array().into_iter().flatten().filter_map(|edge| edge.as_u64().map(|edge| edge as u32)).collect();
            match edges[..] {
                [left, top, right, bottom] if left < right && top < bottom && right <= width && bottom <= height => regions.push([left, top, right, bottom]),
                _ => return Err(format!("{name}'s region {region} is not [left, top, right, bottom] inside its {width}x{height}")),
            }
        }
        let scale = texture["scale"].as_u64().map_or(scale, |scale| scale.clamp(1, 8) as u32);
        textures.insert(hash, Sharpened { width, height, scale, regions });
    }
    Ok(textures)
}

/// the width and height in a name tex1_<w>x<h>_...
fn texture_size(name: &str) -> Option<(u32, u32)> {
    let rest = name.strip_prefix("tex1_")?;
    let (size, _) = rest.split_once('_')?;
    let (width, height) = size.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the config Zakuro carries for Kid Icarus: Uprising reads whole: the
    /// Fiend's Cauldron's ten hearts digits and the battle HUD's digit rows
    #[test]
    fn the_built_in_config_reads() {
        let textures = parse(BUILT_IN[0].1).expect("reads");
        assert_eq!(textures.len(), 12);
        let digit = &textures[&0x35FA_D331_56DE_7216];
        assert_eq!((digit.width, digit.height, digit.scale, digit.regions.len()), (32, 32, 4, 0));
        let hud = &textures[&0xB761_4956_5D0D_DB15];
        assert_eq!((hud.width, hud.height), (256, 256));
        assert_eq!(hud.regions.len(), 4);
        for program_id in [crate::aim_mouse::PROGRAM_ID, crate::aim_mouse::EUR_PROGRAM_ID, crate::aim_mouse::JPN_PROGRAM_ID] {
            assert!(for_title(program_id).is_some());
        }
        assert!(for_title(0x0004_0000_0000_0000).is_none());
    }

    /// a region outside its texture is refused rather than read past
    #[test]
    fn a_region_stays_inside_its_texture() {
        let text = r#"{"textures": {"tex1_8x8_00000000000000AB_9_mip0.png": {"regions": [[0, 0, 9, 4]]}}}"#;
        assert!(parse(text).is_err());
        let text = r#"{"textures": {"tex1_8x8_00000000000000AB_9_mip0.png": {"regions": [[0, 0, 8, 4]], "scale": 2}}}"#;
        let textures = parse(text).expect("reads");
        assert_eq!(textures[&0xAB], Sharpened { width: 8, height: 8, scale: 2, regions: vec![[0, 0, 8, 4]] });
    }
}
