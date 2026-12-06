//! Sharpened Textures: small game textures, such as the digits of a hearts
//! counter, drawn again at a multiple of their size with their edges
//! smoothed and kept crisp, so they stay sharp at a PC window's size instead
//! of being stretched from a few texels.
//!
//! The picture is made from the game's own texture as the GPU decodes it,
//! so nothing of the game's art is kept anywhere: inside the regions a
//! config gives (the whole texture when it gives none) each channel is
//! interpolated with a cubic B-spline, which rounds a staircase of texels
//! into the contour it stands for, then pulled toward the darkest and
//! lightest of the texels it reaches, so an edge goes from one side to the
//! other over about a pixel of the bigger picture. Outside the regions the
//! picture is the texture filtered bilinearly, as the GPU would sample it.
//! Like a texture pack's pictures, only the host's GPU draws them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::dynamic::Image;
use crate::pack::{self, Hashing, Material};
use crate::texture::TextureFormat;

/// what a texture is sharpened as: the size of the game's texture, how many
/// times bigger its picture is, and the parts sharpened, in its texels.
#[derive(Clone, Debug, PartialEq)]
pub struct Sharpened {
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    /// left, top, right, bottom; none for all of it
    pub regions: Vec<[u32; 4]>,
}

/// the textures sharpened, by the hash a texture pack names each by.
pub struct SharpenedTextures {
    textures: HashMap<u64, Sharpened>,
    made: Mutex<HashMap<u64, Arc<Material>>>,
}

impl SharpenedTextures {
    pub fn new(textures: HashMap<u64, Sharpened>) -> SharpenedTextures {
        SharpenedTextures { textures, made: Mutex::new(HashMap::new()) }
    }

    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }

    /// how the texture of this hash is sharpened, as a pack name has the hash
    pub fn get(&self, hash: u64) -> Option<&Sharpened> {
        self.textures.get(&hash)
    }

    /// the sharpened picture of a texture of these bytes at its largest size, made from texels the first time
    pub fn find(&self, data: &[u8], format: TextureFormat, width: u32, height: u32, texels: &[[u8; 4]], rows: &mut Vec<u8>) -> Option<Arc<Material>> {
        let (hash, sharpened) = self.lookup(data, format, width, height, rows)?;
        let mut made = self.made.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let material = made.entry(hash).or_insert_with(|| {
            let (texels, scale, regions) = (texels.to_vec(), sharpened.scale, sharpened.regions.clone());
            // made on the spot when the GPU first draws it: the game draws some of these just once, into
            // a buffer it keeps showing (the battle's bottom screen), and a picture still on its way never shows.
            // apart from a pack's picture of the same texture, which the GPU keeps by the same hash
            Material::generated(hash ^ 0x5A4A_B0E5_0000_0000, width * scale, height * scale, move || {
                sharpen(&texels, width, height, scale, &regions).rgba
            })
        });
        Some(material.clone())
    }

    /// the hash a texture is named by in the set, Citra's first as dumps and exports name them, and its entry
    pub fn lookup(&self, data: &[u8], format: TextureFormat, width: u32, height: u32, rows: &mut Vec<u8>) -> Option<(u64, &Sharpened)> {
        if self.textures.is_empty() {
            return None;
        }
        [Hashing::Rows, Hashing::Bytes]
            .into_iter()
            .filter_map(|hashing| pack::hash(hashing, data, format, width, height, rows))
            .find_map(|hash| self.textures.get(&hash).map(|sharpened| (hash, sharpened)))
            .filter(|(_, sharpened)| (sharpened.width, sharpened.height) == (width, height))
    }
}

/// the texture scale times its size, sharpened in its regions (all of it when none) and filtered bilinearly elsewhere
pub fn sharpen(texels: &[[u8; 4]], width: u32, height: u32, scale: u32, regions: &[[u32; 4]]) -> Image {
    let scale = scale.max(1);
    let mut image = Image::new(width * scale, height * scale);
    if width == 0 || height == 0 || texels.len() < (width * height) as usize {
        return image;
    }
    // premultiplied, so a clear texel's colour doesn't bleed into its neighbours
    let source: Vec<[f32; 4]> = texels[..(width * height) as usize]
        .iter()
        .map(|&[r, g, b, a]| {
            let alpha = a as f32 / 255.0;
            [r as f32 / 255.0 * alpha, g as f32 / 255.0 * alpha, b as f32 / 255.0 * alpha, alpha]
        })
        .collect();
    let index = |x: i32, y: i32| (y.clamp(0, height as i32 - 1) as u32 * width + x.clamp(0, width as i32 - 1) as u32) as usize;
    // each texel's darkest and lightest among it and its eight neighbours, per channel: what an edge
    // there goes between. Taken between texels like the texture is, so it changes smoothly, and a
    // flat part in between shades (a half clear shadow) keeps its shade.
    let spread = |pick: fn(f32, f32) -> f32| -> Vec<[f32; 4]> {
        (0..(width * height) as i32)
            .map(|at| {
                let (x, y) = (at % width as i32, at / width as i32);
                std::array::from_fn(|c| (0..9).map(|n| source[index(x - 1 + n % 3, y - 1 + n / 3)][c]).reduce(pick).unwrap_or(0.0))
            })
            .collect()
    };
    let (lows, highs) = (spread(f32::min), spread(f32::max));
    let inside = |x: u32, y: u32| {
        regions.is_empty() || regions.iter().any(|&[left, top, right, bottom]| (left..right).contains(&x) && (top..bottom).contains(&y))
    };
    // how steep an edge gets: it crosses about 1.3 of the picture's pixels
    let steepness = (scale as f32 * 0.75).max(1.0);
    for oy in 0..image.height {
        for ox in 0..image.width {
            // where the pixel's middle falls among the texels' middles
            let (u, v) = ((ox as f32 + 0.5) / scale as f32 - 0.5, (oy as f32 + 0.5) / scale as f32 - 0.5);
            let (x0, y0) = (u.floor() as i32, v.floor() as i32);
            let (fx, fy) = (u - x0 as f32, v - y0 as f32);
            let bilinear = |field: &[[f32; 4]], c: usize| {
                let at = |x: i32, y: i32| field[index(x, y)][c];
                let top = at(x0, y0) + (at(x0 + 1, y0) - at(x0, y0)) * fx;
                let bottom = at(x0, y0 + 1) + (at(x0 + 1, y0 + 1) - at(x0, y0 + 1)) * fx;
                top + (bottom - top) * fy
            };
            let mut pixel = [0.0f32; 4];
            if inside(ox / scale, oy / scale) {
                let (wx, wy) = (b_spline(fx), b_spline(fy));
                for (c, out) in pixel.iter_mut().enumerate() {
                    let mut value = 0.0;
                    for (j, wy) in wy.iter().enumerate() {
                        for (i, wx) in wx.iter().enumerate() {
                            value += wx * wy * source[index(x0 - 1 + i as i32, y0 - 1 + j as i32)][c];
                        }
                    }
                    let (low, high) = (bilinear(&lows, c), bilinear(&highs, c));
                    let range = high - low;
                    *out = if range < 1.0 / 64.0 {
                        value.clamp(low, high)
                    } else {
                        // an edge between unlike texels gets steep, a gentle shading stays as it was
                        let k = 1.0 + (steepness - 1.0) * smoothstep(0.08, 0.35, range);
                        let t = ((value - low) / range - 0.5) * k + 0.5;
                        low + t.clamp(0.0, 1.0) * range
                    };
                }
            } else {
                for (c, out) in pixel.iter_mut().enumerate() {
                    *out = bilinear(&source, c);
                }
            }
            let alpha = pixel[3].clamp(0.0, 1.0);
            let channel = |c: usize| if alpha <= 0.0 { 0 } else { ((pixel[c] / alpha).clamp(0.0, 1.0) * 255.0).round() as u8 };
            let to = ((oy * image.width + ox) * 4) as usize;
            image.rgba[to..to + 4].copy_from_slice(&[channel(0), channel(1), channel(2), (alpha * 255.0).round() as u8]);
        }
    }
    image
}

/// the weights of the four texels around a point t of the way from the second to the third, a cubic B-spline's:
/// smoother than one through the texels, it rounds a staircase of texels into the curve it stands for
fn b_spline(t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [(1.0 - t).powi(3) / 6.0, (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0, (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0, t3 / 6.0]
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a disc of 8 texels across, white on clear
    fn disc() -> Vec<[u8; 4]> {
        (0..16 * 16)
            .map(|index| {
                let (x, y) = ((index % 16) as f32 - 7.5, (index / 16) as f32 - 7.5);
                if x * x + y * y <= 16.0 { [255, 255, 255, 255] } else { [0, 0, 0, 0] }
            })
            .collect()
    }

    /// an edge goes from one side to the other within a texel of the bigger
    /// picture's width, where bilinear filtering spreads it over four
    #[test]
    fn edges_stay_crisp() {
        let image = sharpen(&disc(), 16, 16, 4, &[]);
        assert_eq!((image.width, image.height), (64, 64));
        // across the middle row, from the clear left to the disc
        let row = 32;
        let alpha: Vec<u8> = (0..64).map(|x| image.rgba[((row * 64 + x) * 4 + 3) as usize]).collect();
        let between = alpha.iter().take(32).filter(|&&a| a > 20 && a < 235).count();
        assert!(between <= 2, "{alpha:?}");
        assert_eq!(alpha[0], 0);
        assert_eq!(alpha[31], 255);
        // a clear pixel stays black under its alpha, nothing bleeds in
        assert_eq!(&image.rgba[0..4], &[0, 0, 0, 0]);
    }

    /// a staircase of texels becomes a smooth contour: a diagonal row of
    /// the bigger picture crosses the disc's edge at a slant, not in steps
    #[test]
    fn contours_follow_the_shape() {
        let image = sharpen(&disc(), 16, 16, 4, &[]);
        // where the edge is on each row of the disc's upper left quarter
        let edges: Vec<u32> = (14..32).map(|y| (0..32).find(|&x| image.rgba[((y * 64 + x) * 4 + 3) as usize] >= 128).unwrap_or(32)).collect();
        // moving one row down moves the edge by little, never a whole texel at once in the steep part
        let jumps = edges.windows(2).filter(|pair| pair[0].abs_diff(pair[1]) >= 4).count();
        assert!(jumps <= 1, "{edges:?}");
    }

    /// outside the regions the texture is filtered as the GPU would
    #[test]
    fn outside_the_regions_is_bilinear() {
        let texels = [[0, 0, 0, 255], [255, 255, 255, 255], [0, 0, 0, 255], [255, 255, 255, 255]];
        let image = sharpen(&texels, 2, 2, 4, &[[1, 1, 2, 2]]);
        let red: Vec<u8> = (0..8).map(|x| image.rgba[(x * 4) as usize]).collect();
        assert_eq!(red, [0, 0, 32, 96, 159, 223, 255, 255]);
    }

    #[test]
    fn a_texture_is_found_by_its_pack_hash() {
        let texels = vec![[255u8, 255, 255, 255]; 64];
        let data = vec![0xFFu8; 64 * 4];
        let mut rows = Vec::new();
        let hash = pack::hash(Hashing::Rows, &data, TextureFormat::Rgba8, 8, 8, &mut rows).unwrap();
        let set = SharpenedTextures::new(HashMap::from([(hash, Sharpened { width: 8, height: 8, scale: 4, regions: Vec::new() })]));
        let material = set.find(&data, TextureFormat::Rgba8, 8, 8, &texels, &mut rows).expect("sharpened");
        let picture = material.picture(4096).expect("made");
        assert_eq!((picture.width, picture.height), (32, 32));
        assert!(set.find(&data, TextureFormat::Rgba8, 4, 16, &texels, &mut rows).is_none(), "another size");
    }
}
