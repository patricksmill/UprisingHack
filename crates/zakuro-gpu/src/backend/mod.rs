//! presentation backends

#[cfg(feature = "opengl")]
pub mod gl;
#[cfg(feature = "vulkan")]
pub mod vulkan;
#[cfg(feature = "vulkan")]
mod vulkan_overlay;
#[cfg(all(feature = "vulkan", drm_lease))]
mod drm_lease;
#[cfg(all(feature = "vulkan", drm_lease))]
mod vulkan_panel;

use std::time::Duration;

/// one screen's pixels, already converted to straight RGBA8, or where they are on the GPU, for a presenter sharing the renderer's device
pub struct ScreenImage<'a> {
    pub width: u32,
    pub height: u32,
    pub pixels: &'a [u8],
    pub gpu: Option<GpuScreen>,
}

impl ScreenImage<'_> {
    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0 || (self.pixels.is_empty() && self.gpu.is_none())
    }
}

/// Color transfer space of a [`GpuScreen`] handed to the presenter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenTransfer {
    /// Standard sRGB-encoded SDR image (e.g. `R8G8B8A8_UNORM`).
    #[default]
    SdrSrgb,
    /// sRGB-encoded past 1.0 too (`R16G16B16A16_SFLOAT`), where `1.0` = SDR paper white.
    ExtendedSrgb,
}

/// Active swapchain HDR output encoding mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HdrOutputMode {
    #[default]
    Sdr,
    /// `A2B10G10R10_UNORM_PACK32` + `HDR10_ST2084_EXT` (Rec.2020 PQ).
    Hdr10Pq,
    /// `R16G16B16A16_SFLOAT` + `EXTENDED_SRGB_LINEAR_EXT` (linear scRGB, `1.0 = 80 nits`).
    ScRgbLinear,
}

impl HdrOutputMode {
    pub fn label(self) -> &'static str {
        match self {
            HdrOutputMode::Sdr => "SDR",
            HdrOutputMode::Hdr10Pq => "HDR10 (PQ)",
            HdrOutputMode::ScRgbLinear => "HDR (scRGB)",
        }
    }
}

/// Presenter HDR output configuration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HdrConfig {
    pub enabled: bool,
    /// Display peak luminance in nits (for static HDR metadata and tone mapping reference).
    pub peak_nits: f32,
    /// SDR reference white brightness in nits (`1.0` in either transfer maps here).
    pub paper_white_nits: f32,
    /// Host overlay (egui) paper-white brightness in nits.
    pub ui_nits: f32,
}

impl Default for HdrConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            peak_nits: 1000.0,
            paper_white_nits: 203.0,
            ui_nits: 203.0,
        }
    }
}

/// a screen's picture upright in one of the renderer's images, in the general layout,
/// the Vulkan presenter draws straight from it when both share a device
#[derive(Debug, Clone, Copy)]
pub struct GpuScreen {
    #[cfg(feature = "vulkan")]
    pub(crate) view: ash::vk::ImageView,
    /// where the screen's pixels lie in the image as texture coords, the corner and the size,
    /// then the corners inset by half a texel, filtering stays inside those
    pub(crate) area: [f32; 4],
    pub(crate) bounds: [f32; 4],
    pub(crate) transfer: ScreenTransfer,
}

#[cfg(feature = "vulkan")]
impl GpuScreen {
    /// a picture another renderer drew on the shared device, upright and all of its image, in the general layout
    pub fn whole(view: ash::vk::ImageView, [width, height]: [u32; 2]) -> GpuScreen {
        let [x, y] = [0.5 / width as f32, 0.5 / height as f32];
        GpuScreen {
            view,
            area: [0.0, 0.0, 1.0, 1.0],
            bounds: [x, y, 1.0 - x, 1.0 - y],
            transfer: ScreenTransfer::SdrSrgb,
        }
    }

    /// Marks whether the image has colors brighter than paper white.
    pub fn with_transfer(mut self, transfer: ScreenTransfer) -> GpuScreen {
        self.transfer = transfer;
        self
    }
}

/// what's drawn over the screens, a UI, as textured triangles in window pixels
#[derive(Default)]
pub struct Overlay {
    /// textures to make or change before drawing
    pub textures: Vec<OverlayTexture>,
    pub meshes: Vec<OverlayMesh>,
    /// textures that go away once this frame is drawn
    pub free: Vec<u64>,
}

/// pixels for a texture of the overlay
pub struct OverlayTexture {
    pub id: u64,
    /// where the pixels go in a texture that exists, none to make it fresh at this size
    pub offset: Option<[u32; 2]>,
    pub size: [u32; 2],
    /// RGBA, premultiplied by alpha, in sRGB
    pub pixels: Vec<u8>,
    /// filtered when scaled, instead of nearest
    pub linear: bool,
}

/// one corner of an overlay triangle
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct OverlayVertex {
    /// window pixels from the top left
    pub position: [f32; 2],
    pub uv: [f32; 2],
    /// premultiplied sRGB
    pub color: [u8; 4],
}

/// triangles of the overlay sharing a texture and a clip
pub struct OverlayMesh {
    pub texture: u64,
    /// the part of the window they may draw in, left, top, right, bottom
    pub clip: [u32; 4],
    pub vertices: Vec<OverlayVertex>,
    pub indices: Vec<u32>,
}

/// where a screen goes in the window, in pixels from the top left
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// how the screens are arranged in the window
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenLayout {
    /// the top screen over the bottom one, like on the console
    #[default]
    Stacked,
    /// next to each other, the top screen on the left
    SideBySide,
    /// the top screen alone
    TopOnly,
    /// the bottom screen alone
    BottomOnly,
    /// the top screen big, the bottom one small at its lower right
    LargeTop,
}

/// the orientation of both screens, north is up
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenOrientation {
    #[default]
    North,
    East,
    South,
    West,
}

impl ScreenOrientation {
    pub fn is_portrait(&self) -> bool {
        *self == Self::East || *self == Self::West
    }

    /// clockwise rotation in degrees
    pub(crate) fn clockwise_angle(&self) -> i32 {
        match self {
            ScreenOrientation::North => 0,
            ScreenOrientation::East => 90,
            ScreenOrientation::South => 180,
            ScreenOrientation::West => 270,
        }
    }

    /// the way that shows a screen upright on a panel turned this many degrees counter-clockwise, as a DRM connector's
    /// panel orientation counts them (Right Side Up is 270)
    pub fn for_panel_rotation(degrees: i32) -> ScreenOrientation {
        match degrees {
            90 => ScreenOrientation::West,
            180 => ScreenOrientation::South,
            270 => ScreenOrientation::East,
            _ => ScreenOrientation::North,
        }
    }

    /// where the point (u, v) of a screen's place, as fractions of its width and height, lies on the screen itself
    pub fn upright(&self, u: f32, v: f32) -> (f32, f32) {
        match self {
            ScreenOrientation::North => (u, v),
            ScreenOrientation::East => (v, 1.0 - u),
            ScreenOrientation::South => (1.0 - u, 1.0 - v),
            ScreenOrientation::West => (1.0 - v, u),
        }
    }
}

/// how the screens' pixels are drawn when scaled to the window
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenFilter {
    /// blended between pixels
    #[default]
    Smooth,
    /// whole pixels kept sharp and blended only where two meet, so a screen scaled by an odd amount stays crisp w/o stairs
    Sharp,
    /// every pixel a square of the nearest one
    Pixels,
}

impl ScreenFilter {
    /// the number the present shaders know it by
    pub(crate) fn mode(self) -> i32 {
        match self {
            ScreenFilter::Smooth => 0,
            ScreenFilter::Pixels => 1,
            ScreenFilter::Sharp => 2,
        }
    }
}

impl ScreenLayout {
    /// The unrotated size of the selected arrangement in logical pixels.
    pub fn size(self, top: impl Into<TopSize>) -> (u32, u32) {
        let (width, height) = self.size_f(top.into());
        (width.round() as u32, height.round() as u32)
    }

    fn size_f(self, top: TopSize) -> (f32, f32) {
        match self {
            ScreenLayout::Stacked => (top.width.max(320.0), top.height + 240.0),
            ScreenLayout::SideBySide => (top.width + 320.0, top.height.max(240.0)),
            ScreenLayout::TopOnly => (top.width, top.height),
            ScreenLayout::BottomOnly => (320.0, 240.0),
            ScreenLayout::LargeTop => (top.width + LARGE_TOP_BOTTOM.0 as f32, top.height),
        }
    }
}

/// Logical top-screen dimensions. The guest framebuffer remains 400 by 240.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TopSize {
    pub width: f32,
    pub height: f32,
}

impl TopSize {
    pub const NATIVE: Self = Self { width: 400.0, height: 240.0 };
    pub const FOUR_THREE: Self = Self { width: 400.0, height: 300.0 };

    pub fn stretch(self) -> f32 {
        self.height / Self::NATIVE.height
    }

    /// Top-screen layout coordinates keep the original design centered.
    pub fn bounds(self) -> [f32; 4] {
        [0.0, (Self::NATIVE.height - self.height) * 0.5, self.width, self.height]
    }

    pub fn guest_y(self, y: f32) -> f32 {
        if self.height == Self::NATIVE.height {
            return y;
        }
        120.0 + (y - 120.0) / self.stretch()
    }

    pub fn layout_y(self, y: f32) -> f32 {
        if self.height == Self::NATIVE.height {
            return y;
        }
        120.0 + (y - 120.0) * self.stretch()
    }

    pub fn guest_rect(self, [x, y, width, height]: [f32; 4]) -> [f32; 4] {
        let widen = self.width / Self::NATIVE.width;
        [x / widen, self.guest_y(y), width / widen, height / self.stretch()]
    }
}

impl From<f32> for TopSize {
    fn from(width: f32) -> Self {
        Self { width, ..Self::NATIVE }
    }
}

/// the top screen's width at the console's res, its own shape
/// a wider one shows a game that a widescreen code makes draw a wider scene into the same 400x240
pub const TOP_WIDTH: f32 = 400.0;

/// the bottom screen's size next to the big top one, half the console's
const LARGE_TOP_BOTTOM: (u32, u32) = (160, 120);

/// Figures out where the screens go in a window, keeping their configured shapes,
/// rotating and centering them, scaled by a whole number when integer asks and the window has room
/// a screen that doesn't show has no place
pub fn layout(window_width: u32, window_height: u32, arrangement: ScreenLayout, orientation: ScreenOrientation, top_size: impl Into<TopSize>, integer: bool) -> (Option<Viewport>, Option<Viewport>) {
    let top_size = top_size.into();
    let (layout_width, layout_height) = arrangement.size_f(top_size);
    let (total_width, total_height) = if matches!(orientation, ScreenOrientation::East | ScreenOrientation::West) {
        (layout_height, layout_width)
    } else {
        (layout_width, layout_height)
    };

    let mut scale = (window_width as f32 / total_width).min(window_height as f32 / total_height);
    if integer && scale >= 1.0 {
        scale = scale.floor();
    }

    let top = (arrangement != ScreenLayout::BottomOnly).then_some(Viewport {
        x: 0.0,
        y: 0.0,
        width: top_size.width * scale,
        height: top_size.height * scale,
    });
    let bottom = match arrangement {
        // the bottom screen is narrower, so it's centered under the top one
        ScreenLayout::Stacked => Some(Viewport {
            x: (layout_width - 320.0) / 2.0 * scale,
            y: top_size.height * scale,
            width: 320.0 * scale,
            height: 240.0 * scale,
        }),
        ScreenLayout::SideBySide => Some(Viewport {
            x: top_size.width * scale,
            y: 0.0,
            width: 320.0 * scale,
            height: 240.0 * scale,
        }),
        ScreenLayout::LargeTop => {
            // half the top screen's scale, a whole number of it when the
            // screens are scaled by whole numbers
            let half = (LARGE_TOP_BOTTOM.0 as f32 / 320.0) * scale;
            let small = if integer && half >= 1.0 { half.floor() } else { half };
            Some(Viewport {
                x: top_size.width * scale,
                y: top_size.height * scale - 240.0 * small,
                width: 320.0 * small,
                height: 240.0 * small,
            })
        }
        ScreenLayout::TopOnly => None,
        ScreenLayout::BottomOnly => Some(Viewport {
            x: 0.0,
            y: 0.0,
            width: 320.0 * scale,
            height: 240.0 * scale,
        }),
    };

    let canvas_width = layout_width * scale;
    let canvas_height = layout_height * scale;
    let rotate = |viewport: Viewport| {
        let Viewport { x, y, width, height } = viewport;
        let (x, y, width, height) = match orientation {
            ScreenOrientation::North => (x, y, width, height),
            ScreenOrientation::East => (canvas_height - y - height, x, height, width),
            ScreenOrientation::South => (canvas_width - x - width, canvas_height - y - height, width, height),
            ScreenOrientation::West => (y, canvas_width - x - width, height, width),
        };
        Viewport { x, y, width, height }
    };
    let (top, bottom) = (top.map(rotate), bottom.map(rotate));

    let mut offset_x = (window_width as f32 - total_width * scale) / 2.0;
    let mut offset_y = (window_height as f32 - total_height * scale) / 2.0;
    if integer {
        // whole pixels, or every texel wouldn't get the same size
        offset_x = offset_x.floor();
        offset_y = offset_y.floor();
    }
    let offset = |viewport: Viewport| Viewport {
        x: offset_x + viewport.x,
        y: offset_y + viewport.y,
        ..viewport
    };
    (top.map(offset), bottom.map(offset))
}

/// how the top screen's two pictures (one per eye) get shown when the title draws in 3D
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StereoMode {
    /// the left eye's picture alone, like w/ the 3D slider down
    #[default]
    Off,
    /// the eyes mixed into red for the left one and cyan for the right, for
    /// glasses of those colors
    Anaglyph,
    /// each eye in its half of the window, for 3D TVs and headsets
    SideBySide,
    /// the same squeezed to half width, a 3D TV stretches it back
    HalfSideBySide,
    /// the eyes on alternate rows of the window, for passive 3D monitors
    Interlaced,
    /// each eye in its half of the window, the left one over the right,
    /// for 3D TVs, video players and headsets that take it
    TopAndBottom,
    /// the same squeezed to half height, a 3D TV stretches it back
    HalfTopAndBottom,
}

/// the part of the window each eye's places are laid out in, and where a
/// point of the window falls in it: (width, height, x, y). side by side
/// and top and bottom lay each eye out in its half (the half ones the
/// whole window, squeezed), so the pointer over either half is over the
/// same place of its eye's picture.
pub fn eye_point(mode: StereoMode, window_width: u32, window_height: u32, x: f32, y: f32) -> (u32, u32, f32, f32) {
    let (half_width, half_height) = ((window_width / 2).max(1) as f32, (window_height / 2).max(1) as f32);
    match mode {
        StereoMode::Off | StereoMode::Anaglyph | StereoMode::Interlaced => (window_width, window_height, x, y),
        StereoMode::SideBySide => (window_width / 2, window_height, x.rem_euclid(half_width), y),
        StereoMode::HalfSideBySide => (window_width, window_height, x.rem_euclid(half_width) * 2.0, y),
        StereoMode::TopAndBottom => (window_width, window_height / 2, x, y.rem_euclid(half_height)),
        StereoMode::HalfTopAndBottom => (window_width, window_height, x, y.rem_euclid(half_height) * 2.0),
    }
}

/// the 3D a presenter shows
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stereo {
    pub mode: StereoMode,
    /// the right eye's picture where the left one's goes, for cross eyed viewing, glasses worn backwards or rows counted the other way
    pub swap: bool,
}

/// which picture a place in the window shows
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// the top screen, as the left eye sees it
    Top,
    /// the top screen as the right eye sees it
    Right,
    Bottom,
    /// the top screen's two pictures mixed like the stereo mode does
    Both,
}

/// the screens a frame draws, where and from which picture
/// the 3D shows when the title drew a picture for the right eye,
/// side by side shows the left one's twice otherwise so a 3D TV keeps its halves
pub fn place(window_width: u32, window_height: u32, arrangement: ScreenLayout, orientation: ScreenOrientation, top_size: impl Into<TopSize>, integer: bool, stereo: Stereo, right: bool) -> Vec<(Viewport, Shown)> {
    let top_size = top_size.into();
    let screens = |(top, bottom): (Option<Viewport>, Option<Viewport>), eye: Shown| {
        top.map(|viewport| (viewport, eye)).into_iter().chain(bottom.map(|viewport| (viewport, Shown::Bottom)))
    };
    let (first, second) = match (right, stereo.swap) {
        (false, _) => (Shown::Top, Shown::Top),
        (true, false) => (Shown::Top, Shown::Right),
        (true, true) => (Shown::Right, Shown::Top),
    };
    match stereo.mode {
        StereoMode::Off => screens(layout(window_width, window_height, arrangement, orientation, top_size, integer), Shown::Top).collect(),
        StereoMode::Anaglyph | StereoMode::Interlaced => {
            let top = if right { Shown::Both } else { Shown::Top };
            screens(layout(window_width, window_height, arrangement, orientation, top_size, integer), top).collect()
        }
        StereoMode::SideBySide => {
            // each half a window of its own
            let half = window_width / 2;
            let places = layout(half, window_height, arrangement, orientation, top_size, integer);
            let moved = |(viewport, shown): (Viewport, Shown)| (Viewport { x: viewport.x + half as f32, ..viewport }, shown);
            screens(places, first).chain(screens(places, second).map(moved)).collect()
        }
        StereoMode::HalfSideBySide => {
            // the whole window's places, squeezed into each half
            let places = layout(window_width, window_height, arrangement, orientation, top_size, integer);
            let half = window_width as f32 / 2.0;
            let squeezed = |by: f32| move |(viewport, shown): (Viewport, Shown)| {
                (Viewport { x: viewport.x / 2.0 + by, width: viewport.width / 2.0, ..viewport }, shown)
            };
            screens(places, first).map(squeezed(0.0)).chain(screens(places, second).map(squeezed(half))).collect()
        }
        StereoMode::TopAndBottom => {
            // each half a window of its own, the left eye's on top
            let half = window_height / 2;
            let places = layout(window_width, half, arrangement, orientation, top_size, integer);
            let moved = |(viewport, shown): (Viewport, Shown)| (Viewport { y: viewport.y + half as f32, ..viewport }, shown);
            screens(places, first).chain(screens(places, second).map(moved)).collect()
        }
        StereoMode::HalfTopAndBottom => {
            // the whole window's places, squeezed into each half
            let places = layout(window_width, window_height, arrangement, orientation, top_size, integer);
            let half = window_height as f32 / 2.0;
            let squeezed = |by: f32| move |(viewport, shown): (Viewport, Shown)| {
                (Viewport { y: viewport.y / 2.0 + by, height: viewport.height / 2.0, ..viewport }, shown)
            };
            screens(places, first).map(squeezed(0.0)).chain(screens(places, second).map(squeezed(half))).collect()
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PresentError {
    #[error("{0}")]
    Backend(String),
    #[error("the swapchain is out of date and was recreated")]
    OutOfDate,
}

/// how a presented picture meets the display's refreshes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentMode {
    /// V-Sync: each picture waits its turn for a refresh
    Fifo,
    /// V-Sync that lets a late picture through at once, tearing
    FifoRelaxed,
    /// the newest picture at each refresh, never waiting
    Mailbox,
    /// at once, tearing
    Immediate,
}

/// what showing a frame waited for
#[derive(Clone, Copy, Debug, Default)]
pub struct Waited {
    /// the GPU, still at the frames b4 it
    pub gpu: Duration,
    /// the display, or a driver that lets only so many frames through
    pub display: Duration,
}

pub trait Presenter {
    fn name(&self) -> &'static str;

    /// draws both screens into the window, and the overlay over them
    /// right is the top screen's picture for the right eye, empty when the title draws no 3D or none is shown
    fn present(
        &mut self,
        top: ScreenImage<'_>,
        bottom: ScreenImage<'_>,
        right: ScreenImage<'_>,
        overlay: &Overlay,
    ) -> Result<(), PresentError>;

    /// the window changed size
    fn resize(&mut self, width: u32, height: u32);

    /// how the screens are arranged from the next frame on
    fn set_layout(&mut self, arrangement: ScreenLayout);

    /// sets the orientation of both screens
    fn set_orientation(&mut self, orientation: ScreenOrientation);

    /// how wide the top screen shows, TOP_WIDTH for the console's shape
    fn set_top_size(&mut self, size: TopSize);

    /// how the screens are filtered, and if they're scaled by whole numbers, from the next frame on
    fn set_scaling(&mut self, filter: ScreenFilter, integer: bool);

    /// how the 3D shows from the next frame on
    fn set_stereo(&mut self, stereo: Stereo);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(viewport: Viewport) -> (f32, f32, f32, f32) {
        (viewport.x, viewport.y, viewport.width, viewport.height)
    }

    #[test]
    fn four_three_preserves_both_screens_at_integer_scale() {
        let (top, bottom) = layout(800, 1080, ScreenLayout::Stacked, ScreenOrientation::North, TopSize::FOUR_THREE, true);
        assert_eq!(bounds(top.unwrap()), (0.0, 0.0, 800.0, 600.0));
        assert_eq!(bounds(bottom.unwrap()), (80.0, 600.0, 640.0, 480.0));

        let stereo = Stereo { mode: StereoMode::SideBySide, swap: false };
        let eyes = place(600, 400, ScreenLayout::TopOnly, ScreenOrientation::East, TopSize::FOUR_THREE, true, stereo, true);
        assert_eq!(bounds(eyes[0].0), (0.0, 0.0, 300.0, 400.0));
        assert_eq!(bounds(eyes[1].0), (300.0, 0.0, 300.0, 400.0));
    }

    #[test]
    fn a_panel_turned_right_side_up_shows_the_screen_turned_east() {
        // DRM's Right Side Up, 270 counter-clockwise, puts the screen's top at the panel's right edge
        let orientation = ScreenOrientation::for_panel_rotation(270);
        assert_eq!(orientation, ScreenOrientation::East);
        // so the panel's top right corner is the screen's top left, and its bottom left the screen's bottom right
        assert_eq!(orientation.upright(1.0, 0.0), (0.0, 0.0));
        assert_eq!(orientation.upright(0.0, 1.0), (1.0, 1.0));
        assert_eq!(ScreenOrientation::for_panel_rotation(90), ScreenOrientation::West);
        assert_eq!(ScreenOrientation::for_panel_rotation(180), ScreenOrientation::South);
        assert_eq!(ScreenOrientation::for_panel_rotation(0), ScreenOrientation::North);
    }

    #[test]
    fn layout_keeps_the_aspect_ratio_and_centers() {
        // a window exactly 400x480 needs no scaling or offset
        let (top, bottom) = layout(400, 480, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, false);
        let (top, bottom) = (top.unwrap(), bottom.unwrap());
        assert_eq!(top.x, 0.0);
        assert_eq!(top.y, 0.0);
        assert_eq!(top.width, 400.0);
        assert_eq!(bottom.y, 240.0);
        assert_eq!(bottom.x, 40.0);
        assert_eq!(bottom.width, 320.0);

        // doubling both dimensions doubles the scale
        let top = layout(800, 960, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, false).0.unwrap();
        assert_eq!(top.width, 800.0);
        assert_eq!(top.height, 480.0);

        // a window that's too wide letterboxes horizontally
        let top = layout(1000, 480, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, false).0.unwrap();
        assert_eq!(top.width, 400.0);
        assert_eq!(top.x, 300.0);
    }

    #[test]
    fn the_other_layouts_place_the_screens_their_way() {
        // side by side, the bottom screen starts where the top one ends
        let (top, bottom) = layout(1440, 480, ScreenLayout::SideBySide, ScreenOrientation::North, TOP_WIDTH, false);
        let (top, bottom) = (top.unwrap(), bottom.unwrap());
        assert_eq!((top.x, top.y, top.width), (0.0, 0.0, 800.0));
        assert_eq!((bottom.x, bottom.y, bottom.width, bottom.height), (800.0, 0.0, 640.0, 480.0));

        // the top screen alone fills a window of its shape, and a taller
        // one centers it
        let (top, bottom) = layout(800, 960, ScreenLayout::TopOnly, ScreenOrientation::North, TOP_WIDTH, false);
        assert!(bottom.is_none());
        let top = top.unwrap();
        assert_eq!((top.x, top.y, top.width, top.height), (0.0, 240.0, 800.0, 480.0));

        // and so does the bottom screen alone, a wider window centering it
        let (top, bottom) = layout(800, 480, ScreenLayout::BottomOnly, ScreenOrientation::North, TOP_WIDTH, false);
        assert!(top.is_none());
        let bottom = bottom.unwrap();
        assert_eq!((bottom.x, bottom.y, bottom.width, bottom.height), (80.0, 0.0, 640.0, 480.0));
    }

    #[test]
    fn all_layouts_center_the_visible_screens() {
        for (arrangement, expected) in [
            (ScreenLayout::Stacked, (Some((100.0, 20.0, 800.0, 480.0)), Some((180.0, 500.0, 640.0, 480.0)))),
            (ScreenLayout::SideBySide, (Some((140.0, 380.0, 400.0, 240.0)), Some((540.0, 380.0, 320.0, 240.0)))),
            (ScreenLayout::LargeTop, (Some((220.0, 380.0, 400.0, 240.0)), Some((620.0, 500.0, 160.0, 120.0)))),
            (ScreenLayout::TopOnly, (Some((100.0, 260.0, 800.0, 480.0)), None)),
            (ScreenLayout::BottomOnly, (None, Some((20.0, 140.0, 960.0, 720.0)))),
        ] {
            let (top, bottom) = layout(1000, 1000, arrangement, ScreenOrientation::North, TOP_WIDTH, true);
            assert_eq!((top.map(bounds), bottom.map(bounds)), expected, "{arrangement:?}");
        }
    }

    #[test]
    fn the_large_top_screen_takes_most_of_the_window() {
        // the bottom screen at half size sits at the top one's lower right
        let (top, bottom) = layout(1120, 480, ScreenLayout::LargeTop, ScreenOrientation::North, TOP_WIDTH, false);
        let (top, bottom) = (top.unwrap(), bottom.unwrap());
        assert_eq!((top.x, top.y, top.width, top.height), (0.0, 0.0, 800.0, 480.0));
        assert_eq!((bottom.x, bottom.y, bottom.width, bottom.height), (800.0, 240.0, 320.0, 240.0));
    }

    /// a wider top screen fills a window of its shape, and the screens
    /// around it move over to make room
    #[test]
    fn a_wider_top_screen_takes_its_shape() {
        let wide = 240.0 * 16.0 / 9.0;
        let (top, _) = layout(1920, 1080, ScreenLayout::TopOnly, ScreenOrientation::North, wide, false);
        let top = top.unwrap();
        assert_eq!((top.x, top.y, top.width.round(), top.height), (0.0, 0.0, 1920.0, 1080.0));

        // stacked, the bottom screen stays centered under it
        let (top, bottom) = layout(560, 480, ScreenLayout::Stacked, ScreenOrientation::North, 560.0, false);
        let (top, bottom) = (top.unwrap(), bottom.unwrap());
        assert_eq!((top.x, top.width), (0.0, 560.0));
        assert_eq!((bottom.x, bottom.width), (120.0, 320.0));

        // side by side, it starts where the top screen ends
        let (_, bottom) = layout(880, 240, ScreenLayout::SideBySide, ScreenOrientation::North, 560.0, false);
        assert_eq!(bottom.unwrap().x, 560.0);
        assert_eq!(ScreenLayout::TopOnly.size(wide), (427, 240));
    }

    /// the screens each stereo mode draws, from which picture and where
    #[test]
    fn the_stereo_modes_place_the_eyes() {
        let on = |mode| Stereo { mode, swap: false };
        let shown = |places: &[(Viewport, Shown)]| places.iter().map(|(_, shown)| *shown).collect::<Vec<_>>();
        let at = |places: &[(Viewport, Shown)], index: usize| {
            let viewport = places[index].0;
            (viewport.x, viewport.y, viewport.width, viewport.height)
        };

        // off, or a title drawing no 3D, the screens as ever
        let off = place(400, 480, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, false, on(StereoMode::Off), true);
        assert_eq!(shown(&off), [Shown::Top, Shown::Bottom]);
        let flat = place(400, 480, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, false, on(StereoMode::Anaglyph), false);
        assert_eq!(shown(&flat), [Shown::Top, Shown::Bottom]);

        // red and cyan or rows, both pictures where the top screen goes
        let mixed = place(400, 480, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, false, on(StereoMode::Interlaced), true);
        assert_eq!(shown(&mixed), [Shown::Both, Shown::Bottom]);
        assert_eq!(at(&mixed, 0), (0.0, 0.0, 400.0, 240.0));

        // side by side, each half a window of its own
        let halves = place(800, 480, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, false, on(StereoMode::SideBySide), true);
        assert_eq!(shown(&halves), [Shown::Top, Shown::Bottom, Shown::Right, Shown::Bottom]);
        assert_eq!(at(&halves, 0), (0.0, 0.0, 400.0, 240.0));
        assert_eq!(at(&halves, 2), (400.0, 0.0, 400.0, 240.0));
        assert_eq!(at(&halves, 3), (440.0, 240.0, 320.0, 240.0));

        // squeezed, the whole window's places at half width in each half
        let squeezed = place(800, 480, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, false, on(StereoMode::HalfSideBySide), true);
        assert_eq!(shown(&squeezed), [Shown::Top, Shown::Bottom, Shown::Right, Shown::Bottom]);
        assert_eq!(at(&squeezed, 0), (100.0, 0.0, 200.0, 240.0));
        assert_eq!(at(&squeezed, 1), (120.0, 240.0, 160.0, 240.0));
        assert_eq!(at(&squeezed, 2), (500.0, 0.0, 200.0, 240.0));

        // swapped, the right eye on the left, and w/ no 3D drawn both halves are the left eye's
        let swapped = place(800, 480, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, false, Stereo { mode: StereoMode::SideBySide, swap: true }, true);
        assert_eq!(shown(&swapped), [Shown::Right, Shown::Bottom, Shown::Top, Shown::Bottom]);
        let flat = place(800, 480, ScreenLayout::TopOnly, ScreenOrientation::North, TOP_WIDTH, false, on(StereoMode::SideBySide), false);
        assert_eq!(shown(&flat), [Shown::Top, Shown::Top]);

        // top and bottom, the left eye's half over the right's
        let stacked = place(400, 960, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, false, on(StereoMode::TopAndBottom), true);
        assert_eq!(shown(&stacked), [Shown::Top, Shown::Bottom, Shown::Right, Shown::Bottom]);
        assert_eq!(at(&stacked, 0), (0.0, 0.0, 400.0, 240.0));
        assert_eq!(at(&stacked, 2), (0.0, 480.0, 400.0, 240.0));
        assert_eq!(at(&stacked, 3), (40.0, 720.0, 320.0, 240.0));

        // squeezed to half height in each half
        let squeezed = place(400, 480, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, false, on(StereoMode::HalfTopAndBottom), true);
        assert_eq!(shown(&squeezed), [Shown::Top, Shown::Bottom, Shown::Right, Shown::Bottom]);
        assert_eq!(at(&squeezed, 0), (0.0, 0.0, 400.0, 120.0));
        assert_eq!(at(&squeezed, 2), (0.0, 240.0, 400.0, 120.0));
        let flat = place(400, 480, ScreenLayout::TopOnly, ScreenOrientation::North, TOP_WIDTH, false, on(StereoMode::TopAndBottom), false);
        assert_eq!(shown(&flat), [Shown::Top, Shown::Top]);
    }

    /// the pointer over either eye's half is over the same place of its picture
    #[test]
    fn the_pointer_falls_in_its_eyes_layout() {
        assert_eq!(eye_point(StereoMode::Off, 800, 480, 500.0, 300.0), (800, 480, 500.0, 300.0));
        assert_eq!(eye_point(StereoMode::Anaglyph, 800, 480, 500.0, 300.0), (800, 480, 500.0, 300.0));
        assert_eq!(eye_point(StereoMode::SideBySide, 800, 480, 500.0, 300.0), (400, 480, 100.0, 300.0));
        assert_eq!(eye_point(StereoMode::HalfSideBySide, 800, 480, 500.0, 300.0), (800, 480, 200.0, 300.0));
        assert_eq!(eye_point(StereoMode::TopAndBottom, 800, 480, 500.0, 300.0), (800, 240, 500.0, 60.0));
        assert_eq!(eye_point(StereoMode::HalfTopAndBottom, 800, 480, 500.0, 300.0), (800, 480, 500.0, 120.0));
    }

    #[test]
    fn the_screens_rotate_together() {
        use ScreenOrientation::{East, South, West};

        for (orientation, width, height, expected) in [
            (East, 240, 560, ((0.0, 0.0, 240.0, 400.0), (0.0, 400.0, 120.0, 160.0))),
            (South, 560, 240, ((160.0, 0.0, 400.0, 240.0), (0.0, 0.0, 160.0, 120.0))),
            (West, 240, 560, ((0.0, 160.0, 240.0, 400.0), (120.0, 0.0, 120.0, 160.0))),
        ] {
            let (top, bottom) = layout(width, height, ScreenLayout::LargeTop, orientation, TOP_WIDTH, false);
            assert_eq!((bounds(top.unwrap()), bounds(bottom.unwrap())), expected, "{orientation:?}");
        }
    }

    #[test]
    fn rotated_layouts_keep_integer_scaling() {
        let (top, bottom) = layout(1001, 1201, ScreenLayout::Stacked, ScreenOrientation::East, 560.0, true);
        assert_eq!(bounds(top.unwrap()), (500.0, 40.0, 480.0, 1120.0));
        assert_eq!(bounds(bottom.unwrap()), (20.0, 280.0, 480.0, 640.0));
    }

    #[test]
    fn stereo_places_rotate_within_each_eye() {
        for (mode, width, expected) in [
            (StereoMode::SideBySide, 960, [
                (240.0, 0.0, 240.0, 400.0), (0.0, 40.0, 240.0, 320.0),
                (720.0, 0.0, 240.0, 400.0), (480.0, 40.0, 240.0, 320.0),
            ]),
            (StereoMode::HalfSideBySide, 480, [
                (120.0, 0.0, 120.0, 400.0), (0.0, 40.0, 120.0, 320.0),
                (360.0, 0.0, 120.0, 400.0), (240.0, 40.0, 120.0, 320.0),
            ]),
        ] {
            let places = place(width, 400, ScreenLayout::Stacked, ScreenOrientation::East,
                TOP_WIDTH, false, Stereo { mode, swap: false }, true);
            let actual: Vec<_> = places.iter().map(|(viewport, _)| bounds(*viewport)).collect();
            assert_eq!(actual, expected, "{mode:?}");
        }
    }

    #[test]
    fn integer_scaling_keeps_whole_multiples() {
        // 2.5 times fits, 2 is used and the rest is border
        let top = layout(1000, 1200, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, true).0.unwrap();
        assert_eq!((top.width, top.height), (800.0, 480.0));
        assert_eq!((top.x, top.y), (100.0, 120.0));
        // a window smaller than the console's screens still shows them whole
        let top = layout(200, 240, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, true).0.unwrap();
        assert_eq!(top.width, 200.0);
        // an odd window puts the screens on whole pixels
        let (top, bottom) = layout(1001, 961, ScreenLayout::Stacked, ScreenOrientation::North, TOP_WIDTH, true);
        assert_eq!((top.unwrap().x, top.unwrap().y), (100.0, 0.0));
        assert_eq!(bottom.unwrap().x, 180.0);
        // the small bottom screen of the big top layout keeps a whole scale
        let (top, bottom) = layout(1680, 720, ScreenLayout::LargeTop, ScreenOrientation::North, TOP_WIDTH, true);
        assert_eq!(top.unwrap().width, 1200.0);
        assert_eq!((bottom.unwrap().width, bottom.unwrap().height), (320.0, 240.0));
    }
}
