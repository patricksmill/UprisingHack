//! A Layer's declared rules (ADR 0019): its Role, its Anchor with an offset,
//! its size at the 400×240 design and its Scale Mode, resolved to a target
//! box for any top-screen width. Nothing is guessed from where a Layer
//! sits, except once, when an index-keyed layout is converted
//! (`LayerRule::from_box`).

use serde::{Deserialize, Serialize};

/// the top screen's design size, which offsets and sizes are kept at.
pub const DESIGN_WIDTH: f32 = 400.0;
pub const DESIGN_HEIGHT: f32 = 240.0;

/// What a Layer is for (GLOSSARY.md). Stored and shown; inputs are still
/// decided by the Screen's `ScreenSpec`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Background,
    Board,
    Control,
    Information,
    Hint,
    Decoration,
}

impl Role {
    pub const ALL: [Role; 6] = [Role::Background, Role::Board, Role::Control, Role::Information, Role::Hint, Role::Decoration];

    pub fn name(self) -> &'static str {
        match self {
            Role::Background => "Background",
            Role::Board => "Board",
            Role::Control => "Control",
            Role::Information => "Information",
            Role::Hint => "Hint",
            Role::Decoration => "Decoration",
        }
    }
}

/// where a Layer sits across: from the left edge, the middle or the right
/// edge, at a share of the room between the edges (0 the left edge, 1 the
/// right), or spanning, its edges following the window's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Horizontal { Left, Centre, Right, Share(f32), Span }

/// where a Layer sits down: from the top, the middle or the bottom, at a
/// share of the room between them (0 the top, 1 the bottom), or spanning,
/// its edges following the window's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Vertical { Top, Middle, Bottom, Share(f32), Span }

/// a share as the words an anchor is written in: "share:0.37".
fn share_name(share: f32) -> String { format!("share:{share}") }

fn share_named(text: &str) -> Option<f32> {
    text.strip_prefix("share:")?.parse().ok().filter(|share: &f32| share.is_finite())
}

/// a share as the editor shows it: "Share 37%".
fn share_label(share: f32) -> String { format!("Share {:.0}%", share * 100.0) }

/// one of the window's nine points a Layer is placed from, or a span
/// across or down it; the offset is kept beside it in the `LayerRule`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Anchor {
    pub h: Horizontal,
    pub v: Vertical,
}

impl Anchor {
    pub const TOP_LEFT: Anchor = Anchor { h: Horizontal::Left, v: Vertical::Top };

    /// "top-left", "middle-centre", "top-span", "span-span",
    /// "share:0.25-left" and so on: the row, then the column.
    pub fn name(self) -> String {
        let v = match self.v { Vertical::Top => "top".into(), Vertical::Middle => "middle".into(), Vertical::Bottom => "bottom".into(), Vertical::Share(share) => share_name(share), Vertical::Span => "span".into() };
        let h = match self.h { Horizontal::Left => "left".into(), Horizontal::Centre => "centre".into(), Horizontal::Right => "right".into(), Horizontal::Share(share) => share_name(share), Horizontal::Span => "span".into() };
        format!("{v}-{h}")
    }

    /// as the editor shows it, across then down: "Left / Top",
    /// "Share 37% / Middle".
    pub fn label(self) -> String {
        let h = match self.h { Horizontal::Left => "Left".into(), Horizontal::Centre => "Centre".into(), Horizontal::Right => "Right".into(), Horizontal::Share(share) => share_label(share), Horizontal::Span => "Span".into() };
        let v = match self.v { Vertical::Top => "Top".into(), Vertical::Middle => "Middle".into(), Vertical::Bottom => "Bottom".into(), Vertical::Share(share) => share_label(share), Vertical::Span => "Span".into() };
        format!("{h} / {v}")
    }
}

impl From<Anchor> for String {
    fn from(anchor: Anchor) -> String { anchor.name() }
}

impl TryFrom<String> for Anchor {
    type Error = String;
    fn try_from(text: String) -> Result<Anchor, String> {
        let (v, h) = text.split_once('-').ok_or_else(|| format!("{text:?} is not an anchor such as \"top-left\""))?;
        let v = match v { "top" => Vertical::Top, "middle" => Vertical::Middle, "bottom" => Vertical::Bottom, "span" => Vertical::Span,
            _ => Vertical::Share(share_named(v).ok_or_else(|| format!("{text:?}: no row {v:?}"))?) };
        let h = match h { "left" => Horizontal::Left, "centre" | "center" => Horizontal::Centre, "right" => Horizontal::Right, "span" => Horizontal::Span,
            _ => Horizontal::Share(share_named(h).ok_or_else(|| format!("{text:?}: no column {h:?}"))?) };
        Ok(Anchor { h, v })
    }
}

/// How a Layer's size follows the window (or its Room). Stretch, Cover and
/// Tile are for Backgrounds only (`LayerRule::new` makes them Fit elsewhere).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum ScaleMode {
    /// its own size at every width.
    Fixed,
    /// shrinks evenly when there is no room (narrower than the design),
    /// keeping its shape; offsets shrink with it.
    Fit,
    /// as Fit, but shrinks for the height too: by the less of how far the
    /// room shrank across and down, never past its own size.
    FitBoth,
    /// grows and shrinks evenly with the room across, without limit,
    /// keeping its shape; offsets with it. Any Role may grow.
    Grow,
    /// across the window out of shape: the design box scaled by width/400.
    Stretch,
    /// grows evenly to fill the window, cropping the overflow.
    Cover,
    /// repeats at its own size from its Anchor. Drawn as Stretch's box
    /// until tiling is drawn (ADR 0019, a later step).
    Tile { mirror: bool },
}

impl ScaleMode {
    /// every Scale Mode, as the editor offers them.
    pub const ALL: [ScaleMode; 8] = [ScaleMode::Fixed, ScaleMode::Fit, ScaleMode::FitBoth, ScaleMode::Grow, ScaleMode::Stretch, ScaleMode::Cover,
        ScaleMode::Tile { mirror: false }, ScaleMode::Tile { mirror: true }];

    pub fn name(self) -> &'static str {
        match self {
            ScaleMode::Fixed => "Fixed",
            ScaleMode::Fit => "Fit",
            ScaleMode::FitBoth => "Fit both",
            ScaleMode::Grow => "Grow",
            ScaleMode::Stretch => "Stretch",
            ScaleMode::Cover => "Cover",
            ScaleMode::Tile { mirror: false } => "Tile",
            ScaleMode::Tile { mirror: true } => "Tile mirrored",
        }
    }

    /// whether only a Background may take it.
    pub fn background_only(self) -> bool {
        matches!(self, ScaleMode::Stretch | ScaleMode::Cover | ScaleMode::Tile { .. })
    }
}

impl From<ScaleMode> for String {
    fn from(mode: ScaleMode) -> String { mode.name().to_owned() }
}

impl TryFrom<String> for ScaleMode {
    type Error = String;
    fn try_from(text: String) -> Result<ScaleMode, String> {
        Ok(match text.as_str() {
            "Fixed" => ScaleMode::Fixed,
            "Fit" => ScaleMode::Fit,
            "Fit both" => ScaleMode::FitBoth,
            "Grow" => ScaleMode::Grow,
            "Stretch" => ScaleMode::Stretch,
            "Cover" => ScaleMode::Cover,
            "Tile" => ScaleMode::Tile { mirror: false },
            "Tile mirrored" => ScaleMode::Tile { mirror: true },
            _ => return Err(format!("{text:?} is not a Scale Mode")),
        })
    }
}

/// one edge of a Layer's Room: at a share of the window's (or Board's)
/// length plus pixels, so 0 and 6 is 6 pixels in from the left (top) edge,
/// 0.5 and -6 is 6 pixels short of the middle, 1 and -6 is 6 pixels in
/// from the right (bottom) edge. Written `[share, pixels]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "[f32; 2]", into = "[f32; 2]")]
pub struct Edge {
    pub share: f32,
    pub px: f32,
}

impl Edge {
    pub const START: Edge = Edge { share: 0.0, px: 0.0 };
    pub const END: Edge = Edge { share: 1.0, px: 0.0 };

    /// where it is on an axis starting at `start`, `extent` long.
    pub fn at(self, start: f32, extent: f32) -> f32 {
        start + self.share * extent + self.px
    }

    /// as the editor shows it: "6 px", "50% − 6 px", "100% − 6 px".
    pub fn label(self) -> String {
        match (self.share, self.px) {
            (share, px) if share == 0.0 => format!("{px} px"),
            (share, px) if px == 0.0 => format!("{:.0}%", share * 100.0),
            (share, px) => format!("{:.0}% {} {} px", share * 100.0, if px < 0.0 { "−" } else { "+" }, px.abs()),
        }
    }
}

impl From<[f32; 2]> for Edge {
    fn from([share, px]: [f32; 2]) -> Edge { Edge { share, px } }
}

impl From<Edge> for [f32; 2] {
    fn from(edge: Edge) -> [f32; 2] { [edge.share, edge.px] }
}

/// The part of the window (or of its Board) a Layer is placed in, instead
/// of the whole of it: each edge a share of the window plus pixels
/// (`Edge`). The Layer's Anchor, offset and Span are the Room's, and Fit,
/// Fit both and Grow scale it by how the Room compares to `size`, the
/// Room's size where the Layer is drawn at its own size. A Span inside a
/// Room with pixel edges keeps fixed-pixel margins to the window's edges.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub left: Edge,
    pub top: Edge,
    pub right: Edge,
    pub bottom: Edge,
    pub size: [f32; 2],
}

impl Room {
    /// the whole of a window (or Board) `design` large.
    pub fn whole(design: [f32; 2]) -> Room {
        Room { left: Edge::START, top: Edge::START, right: Edge::END, bottom: Edge::END, size: design }
    }

    /// the Room's box inside `within`.
    pub fn place(self, within: [f32; 4]) -> [f32; 4] {
        let [x, y, w, h] = within;
        let (left, top) = (self.left.at(x, w), self.top.at(y, h));
        [left, top, self.right.at(x, w) - left, self.bottom.at(y, h) - top]
    }

    /// pixel margins of `margin` from each edge of a window `design` large.
    pub fn inset(margin: f32, design: [f32; 2]) -> Room {
        Room {
            left: Edge { share: 0.0, px: margin }, top: Edge { share: 0.0, px: margin },
            right: Edge { share: 1.0, px: -margin }, bottom: Edge { share: 1.0, px: -margin },
            size: [design[0] - margin * 2.0, design[1] - margin * 2.0],
        }
    }
}

/// One Layer's rules: where it goes and how it follows the width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerRule {
    /// Extra replay space in native pixels, left, top, right, bottom.
    /// Does not participate in seating or input.
    pub clip_padding: [f32; 4],
    pub role: Role,
    pub anchor: Anchor,
    /// from the anchored position at the design width, in pixels; on a
    /// spanning axis, where the box starts at the design.
    pub offset: [f32; 2],
    /// at the design size, 400×240.
    pub size: [f32; 2],
    pub scale: ScaleMode,
    pub visible: bool,
    /// the part of the window it is placed in; none, the whole window.
    pub room: Option<Room>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Align { Start, Middle, End, Share(f32), Span }

impl From<Horizontal> for Align {
    fn from(h: Horizontal) -> Align { match h { Horizontal::Left => Align::Start, Horizontal::Centre => Align::Middle, Horizontal::Right => Align::End, Horizontal::Share(share) => Align::Share(share), Horizontal::Span => Align::Span } }
}

impl From<Vertical> for Align {
    fn from(v: Vertical) -> Align { match v { Vertical::Top => Align::Start, Vertical::Middle => Align::Middle, Vertical::Bottom => Align::End, Vertical::Share(share) => Align::Share(share), Vertical::Span => Align::Span } }
}

fn horizontal(align: Align) -> Horizontal {
    match align { Align::Start => Horizontal::Left, Align::Middle => Horizontal::Centre, Align::End => Horizontal::Right, Align::Share(share) => Horizontal::Share(share), Align::Span => Horizontal::Span }
}

fn vertical(align: Align) -> Vertical {
    match align { Align::Start => Vertical::Top, Align::Middle => Vertical::Middle, Align::End => Vertical::Bottom, Align::Share(share) => Vertical::Share(share), Align::Span => Vertical::Span }
}

/// where a box `size` long sits on an axis `extent` long at `align`.
fn base(align: Align, extent: f32, size: f32) -> f32 {
    match align {
        Align::Start | Align::Span => 0.0,
        Align::Middle => (extent - size) * 0.5,
        Align::End => extent - size,
        Align::Share(share) => (extent - size) * share,
    }
}

/// how an index-keyed layout's box sat on one axis under `seat_override`:
/// as long as the axis, spanning; on or past an edge, that edge; between
/// them, at its share of the room, the middle kept as Centre. A box the
/// old editor kept 0.01 short of the screen is not spanning: it was drawn
/// at its own size.
fn converted(at: f32, size: f32, extent: f32) -> Align {
    let room = extent - size;
    if room <= 0.0 { return Align::Span; }
    if at <= 0.0 { return Align::Start; }
    if at >= room { return Align::End; }
    let share = at / room;
    if (share - 0.5).abs() < 1e-4 { Align::Middle } else { Align::Share(share) }
}

/// one axis of a box: its start and length on an axis `extent` long (the
/// design's `design`), scaled by `k` unless it spans. A span's edges keep
/// their share of the axis, as `seat_override` kept a box as wide as the
/// screen.
fn place(align: Align, offset: f32, size: f32, extent: f32, design: f32, k: f32) -> [f32; 2] {
    // as shares of the design, so a box as long as it is as long as the axis exactly
    if align == Align::Span { return [offset / design * extent, size / design * extent]; }
    let length = size * k;
    [base(align, extent, length) + offset * k, length]
}

/// `place` the other way: the offset and size that put a box at `at`,
/// `length` long, and the alignment, its share taken from where the box
/// was put.
fn unplace(align: Align, at: f32, length: f32, extent: f32, design: f32, k: f32) -> (Align, [f32; 2]) {
    if align == Align::Span { return (align, [at * design / extent, length * design / extent]); }
    let k = k.max(f32::EPSILON);
    let room = extent - length;
    let align = match align { Align::Share(_) if room > f32::EPSILON => Align::Share(at / room), align => align };
    (align, [(at - base(align, extent, length)) / k, length / k])
}

/// the edge or middle a box sits nearest, by where it sits in the room
/// between the axis' edges: the first third, the middle one or the last.
/// A box on or past an edge keeps that edge, and one as long as the axis
/// spans it.
fn nearest(at: f32, size: f32, extent: f32) -> Align {
    let room = extent - size;
    if room <= 0.0 { return Align::Span; }
    if at <= 0.0 { return Align::Start; }
    if at >= room { return Align::End; }
    let share = at / room;
    if share < 1.0 / 3.0 { Align::Start } else if share <= 2.0 / 3.0 { Align::Middle } else { Align::End }
}

impl LayerRule {
    /// Map the top text clip separately from the Layer's Placement.
    pub fn text_clip(&self, to: [f32; 4], source: [f32; 2], bounds: [f32; 4]) -> [f32; 4] {
        let mut rect = to;
        for axis in 0..2 {
            let size = axis + 2;
            if source[axis] <= 0.0 { continue; }
            let scale = to[size] / source[axis];
            let extra = |i: usize| self.clip_padding[i].max(0.0).min(400.0) * scale;
            let limit = bounds[axis] + bounds[size];
            rect[axis] = (to[axis] - extra(axis)).clamp(bounds[axis], limit);
            let end = (to[axis] + to[size] + extra(size)).min(limit);
            rect[size] = (end - rect[axis]).max(0.0);
        }
        rect
    }

    /// a rule, with a Scale Mode only Backgrounds take made Fit elsewhere.
    pub fn new(role: Role, anchor: Anchor, offset: [f32; 2], size: [f32; 2], scale: ScaleMode, visible: bool) -> LayerRule {
        let scale = if scale.background_only() && role != Role::Background { ScaleMode::Fit } else { scale };
        LayerRule { role, anchor, offset, size, scale, visible, room: None, clip_padding: [0.0; 4] }
    }

    /// the same rule placed in `room`.
    pub fn in_room(self, room: Room) -> LayerRule {
        LayerRule { room: Some(room), ..self }
    }

    /// how much the size (and the offset) is scaled in a box `extent`
    /// large that was `design` large: Fit shrinks without room across, Fit
    /// both across or down, Grow follows it across both ways, Cover grows
    /// to fill, Fixed, Stretch (across only, by its span) and Tile keep it.
    fn factor(self, extent: [f32; 2], design: [f32; 2]) -> f32 {
        let across = extent[0] / design[0].max(f32::EPSILON);
        let down = extent[1] / design[1].max(f32::EPSILON);
        match self.scale {
            ScaleMode::Fixed | ScaleMode::Stretch | ScaleMode::Tile { .. } => 1.0,
            ScaleMode::Fit => across.min(1.0),
            ScaleMode::FitBoth => across.min(down).min(1.0),
            ScaleMode::Grow => across,
            ScaleMode::Cover => across.max(1.0),
        }
    }

    /// the box it is placed in and that box's size at the design: its
    /// Room's, or `within` itself.
    fn space(self, within: [f32; 4], design: [f32; 2]) -> ([f32; 4], [f32; 2]) {
        match self.room {
            Some(room) => (room.place(within), room.size),
            None => (within, design),
        }
    }

    /// the alignment across: Stretch spans the width whatever the Anchor says.
    fn across(self) -> Align {
        if self.scale == ScaleMode::Stretch { Align::Span } else { self.anchor.h.into() }
    }

    /// the target box at the design width.
    pub fn design_box(self) -> [f32; 4] {
        self.resolve(DESIGN_WIDTH)
    }

    /// the target box on a top screen `width` wide (and 240 tall); for
    /// Tile, the one tile at its Anchor (`tiles` gives them all).
    pub fn resolve(self, width: f32) -> [f32; 4] {
        self.resolve_in([0.0, 0.0, width, DESIGN_HEIGHT], [DESIGN_WIDTH, DESIGN_HEIGHT])
    }

    /// the target box inside `within` (a Board's box, or the window), which
    /// was `design` large at the design: the Anchor, offset and share are
    /// its, and Fit and Cover follow how far it grew or shrank across.
    pub fn resolve_in(self, within: [f32; 4], design: [f32; 2]) -> [f32; 4] {
        let (within, design) = self.space(within, design);
        let k = self.factor([within[2], within[3]], design);
        let [x, w] = place(self.across(), self.offset[0], self.size[0], within[2], design[0], k);
        let [y, h] = place(self.anchor.v.into(), self.offset[1], self.size[1], within[3], design[1], k);
        [within[0] + x, within[1] + y, w, h]
    }

    /// a Tile's copies, each at its own size, covering the screen from the
    /// tile at its Anchor; with mirroring every other column (row) is
    /// flipped across (down), so the seams meet. A flipped copy's width
    /// (height) is negative, its start on the far side. Empty for a rule
    /// that does not tile.
    pub fn tiles(self, width: f32) -> Vec<[f32; 4]> {
        let ScaleMode::Tile { mirror } = self.scale else { return Vec::new() };
        let [x, y, w, h] = self.resolve(width);
        if w < 1.0 || h < 1.0 { return Vec::new(); }
        // the columns and rows before and after the anchored tile that reach the screen
        let (left, right) = ((x / w).ceil() as i32, ((width - x - w) / w).ceil() as i32);
        let (above, below) = ((y / h).ceil() as i32, ((DESIGN_HEIGHT - y - h) / h).ceil() as i32);
        let mut tiles = Vec::new();
        for row in -above.max(0)..=below.max(0) {
            for column in -left.max(0)..=right.max(0) {
                let (at_x, at_y) = (x + column as f32 * w, y + row as f32 * h);
                let flip = [mirror && column.rem_euclid(2) == 1, mirror && row.rem_euclid(2) == 1];
                tiles.push([
                    if flip[0] { at_x + w } else { at_x }, if flip[1] { at_y + h } else { at_y },
                    if flip[0] { -w } else { w }, if flip[1] { -h } else { h },
                ]);
            }
        }
        tiles
    }

    /// the same rule with its offset and size moved so it resolves to
    /// `shown` at `width`, its Anchor and Scale Mode kept: what an editor
    /// drag, nudge or resize writes. A Share anchor takes its share from
    /// where the box was put, its offset none.
    pub fn moved_to(self, shown: [f32; 4], width: f32) -> LayerRule {
        self.moved_to_in(shown, [0.0, 0.0, width, DESIGN_HEIGHT], [DESIGN_WIDTH, DESIGN_HEIGHT])
    }

    /// `moved_to` inside a Board's box `within`, `design` large at the design.
    pub fn moved_to_in(self, shown: [f32; 4], within: [f32; 4], design: [f32; 2]) -> LayerRule {
        let (within, design) = self.space(within, design);
        let k = self.factor([within[2], within[3]], design);
        let (across, [ox, w]) = unplace(self.across(), shown[0] - within[0], shown[2], within[2], design[0], k);
        let (down, [oy, h]) = unplace(self.anchor.v.into(), shown[1] - within[1], shown[3], within[3], design[1], k);
        let anchor = Anchor {
            h: match (self.anchor.h, across) { (Horizontal::Share(_), Align::Share(share)) => Horizontal::Share(share), (h, _) => h },
            v: vertical(down),
        };
        LayerRule { anchor, offset: [ox, oy], size: [w, h], ..self }
    }

    /// a rule for a box placed on a top screen `width` wide, with the
    /// Anchor where it sits: a third of the room from either edge or the
    /// middle third, an edge it is on or past kept, and a span on an axis
    /// it is as long as. Fit. It resolves to `to` at `width` exactly.
    pub fn seated(role: Role, to: [f32; 4], width: f32) -> LayerRule {
        let [x, y, w, h] = to;
        let anchor = Anchor { h: horizontal(nearest(x, w, width)), v: vertical(nearest(y, h, DESIGN_HEIGHT)) };
        LayerRule::new(role, anchor, [0.0, 0.0], [w, h], ScaleMode::Fit, true).moved_to(to, width)
    }

    /// an index-keyed layout's 400-wide box as a rule (ADR 0019): the same
    /// box at 400, and where `seat_override` put it at every width: its
    /// Anchor an edge where `seat_override` kept that edge, a span where it
    /// stretched the box, and otherwise the share of the room it sat at.
    pub fn from_box(role: Role, to: [f32; 4]) -> LayerRule {
        let [x, y, w, h] = to;
        let anchor = Anchor { h: horizontal(converted(x, w, DESIGN_WIDTH)), v: vertical(converted(y, h, DESIGN_HEIGHT)) };
        LayerRule::new(role, anchor, [0.0, 0.0], [w, h], ScaleMode::Fit, true).moved_to(to, DESIGN_WIDTH)
    }
}

impl LayerRule {
    /// the target box as the Screen Transform draws a Rust-placed Screen:
    /// laid out on a top screen `400 × widen` wide as shown, then squeezed
    /// back across into the top screen's 400.
    pub fn squeezed(self, widen: f32) -> [f32; 4] {
        self.squeezed_in(widen, [DESIGN_WIDTH, DESIGN_HEIGHT])
    }

    /// `squeezed` for a Screen laid out for a window `design` large (the
    /// Fiend's Cauldron's 427 across) rather than 400×240.
    pub fn squeezed_in(self, widen: f32, design: [f32; 2]) -> [f32; 4] {
        let widen = if widen.is_finite() && widen > 0.0 { widen } else { 1.0 };
        self.squeezed_on((DESIGN_WIDTH * widen).into(), design)
    }

    pub(super) fn squeezed_on(self, size: zakuro_gpu::TopSize, design: [f32; 2]) -> [f32; 4] {
        size.guest_rect(self.resolve_in(size.bounds(), design))
    }
}

/// the Anchor across for a share of the room: an edge or the middle when
/// it is one exactly, otherwise that share.
pub fn horizontal_at(share: f32) -> Horizontal {
    if share == 0.0 { Horizontal::Left } else if share == 0.5 { Horizontal::Centre } else if share == 1.0 { Horizontal::Right } else { Horizontal::Share(share) }
}

/// the Anchor down for a share of the room, as `horizontal_at`.
pub fn vertical_at(share: f32) -> Vertical {
    if share == 0.0 { Vertical::Top } else if share == 0.5 { Vertical::Middle } else if share == 1.0 { Vertical::Bottom } else { Vertical::Share(share) }
}

/// A Screen the port places in Rust rather than through a Scripted Menu's
/// layout (ADR 0019, step 5): its Layers by key, each with a rule, kept
/// under its name in `menu-layout.toml` like a Scripted Menu's.
pub trait RuledLayers: Default {
    /// its name in GLOSSARY.md's Screens table.
    const SCREEN: &'static str;
    /// each Layer's key in the layout file and label in the editor, by index.
    const LAYERS: &'static [(&'static str, &'static str)];
    /// the window its rules are laid out for: 400×240, unless the Screen
    /// was made for another (the Fiend's Cauldron for 16:9's 427).
    const DESIGN: [f32; 2] = [DESIGN_WIDTH, DESIGN_HEIGHT];
    fn rule(&self, index: usize) -> LayerRule;
    fn set_rule(&mut self, index: usize, rule: LayerRule);

    fn rules(&self) -> Vec<LayerRule> {
        (0..Self::LAYERS.len()).map(|index| self.rule(index)).collect()
    }

    /// every Layer's box on a top screen `width` wide, hidden ones too: its
    /// rule's, unless a Driver moves it (`CauldronRules`).
    fn placed(&self, width: f32) -> Vec<[f32; 4]> {
        self.rules().into_iter().map(|rule| rule.resolve_in([0.0, 0.0, width, DESIGN_HEIGHT], Self::DESIGN)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
    }

    #[test]
    fn a_converted_box_is_the_same_box_at_400() {
        for role in Role::ALL {
            for to in [[0.0, 0.0, 50.0, 30.0], [175.0, 100.0, 50.0, 40.0], [350.0, 210.0, 50.0, 30.0], [-6.0, 120.0, 145.0, 55.0],
                [0.0038, -0.5, 399.99, 241.5], [-8.35, -19.5, 421.9, 261.9], [8.7, 3.0, 399.99, 200.0]] {
                assert!(close(LayerRule::from_box(role, to).resolve(400.0), to), "{role:?} {to:?}");
            }
        }
    }

    #[test]
    fn a_converted_box_keeps_its_share_of_the_room() {
        let anchor = |to| LayerRule::from_box(Role::Control, to).anchor;
        assert_eq!(anchor([10.0, 0.0, 50.0, 30.0]), Anchor { h: Horizontal::Share(10.0 / 350.0), v: Vertical::Top });
        assert_eq!(anchor([175.0, 105.0, 50.0, 30.0]), Anchor { h: Horizontal::Centre, v: Vertical::Middle });
        assert_eq!(anchor([350.0, 210.0, 50.0, 30.0]), Anchor { h: Horizontal::Right, v: Vertical::Bottom });
        assert_eq!(anchor([-5.0, 250.0, 50.0, 30.0]), Anchor { h: Horizontal::Left, v: Vertical::Bottom });
        assert_eq!(anchor([0.0, 0.0, 400.0, 240.0]), Anchor { h: Horizontal::Span, v: Vertical::Span });
        assert_eq!(anchor([8.7, 0.0, 399.99, 239.99]).h, Horizontal::Right, "0.01 short of the screen is drawn at its own size");
    }

    #[test]
    fn the_anchor_is_the_third_a_box_sits_in() {
        let anchor = |to| LayerRule::seated(Role::Control, to, 400.0).anchor;
        assert_eq!(anchor([10.0, 10.0, 50.0, 30.0]), Anchor::TOP_LEFT);
        assert_eq!(anchor([175.0, 105.0, 50.0, 30.0]), Anchor { h: Horizontal::Centre, v: Vertical::Middle });
        assert_eq!(anchor([340.0, 205.0, 50.0, 30.0]), Anchor { h: Horizontal::Right, v: Vertical::Bottom });
        // on an edge, that edge
        assert_eq!(anchor([350.0, 0.0, 50.0, 30.0]).h, Horizontal::Right);
        assert_eq!(anchor([-5.0, 0.0, 50.0, 30.0]).h, Horizontal::Left);
        assert_eq!(anchor([360.0, 0.0, 50.0, 30.0]).h, Horizontal::Right);
    }

    #[test]
    fn a_right_anchored_box_keeps_its_gap_to_the_right_edge() {
        let rule = LayerRule::seated(Role::Control, [340.0, 200.0, 50.0, 30.0], 400.0);
        for width in [427.0, 560.0, 853.0] {
            let [x, _, w, _] = rule.resolve(width);
            assert!((width - (x + w) - 10.0).abs() < 0.01, "{width}");
        }
        let [x, _, w, _] = LayerRule::seated(Role::Control, [175.0, 0.0, 50.0, 30.0], 400.0).resolve(853.0);
        assert!((x + w * 0.5 - 426.5).abs() < 0.01, "a centred box stays centred");
    }

    #[test]
    fn fit_shrinks_only_without_room() {
        let rule = LayerRule::from_box(Role::Control, [10.0, 10.0, 100.0, 50.0]);
        assert_eq!(rule.resolve(853.0)[2], 100.0);
        assert!((rule.resolve(320.0)[2] - 80.0).abs() < 0.001);
        assert_eq!(rule.scale, ScaleMode::Fit);
    }

    #[test]
    fn a_box_as_wide_as_the_screen_spans_it() {
        for role in Role::ALL {
            let wide = [-8.0, -20.0, 420.0, 260.0];
            let rule = LayerRule::from_box(role, wide);
            assert_eq!(rule.anchor, Anchor { h: Horizontal::Span, v: Vertical::Span });
            assert_eq!(rule.scale, ScaleMode::Fit);
            assert!(close(rule.resolve(800.0), [-16.0, -20.0, 840.0, 260.0]));
        }
        for mode in [ScaleMode::Stretch, ScaleMode::Cover, ScaleMode::Tile { mirror: true }] {
            assert_eq!(LayerRule::new(Role::Control, Anchor::TOP_LEFT, [0.0; 2], [1.0; 2], mode, true).scale, ScaleMode::Fit);
            assert_eq!(LayerRule::new(Role::Background, Anchor::TOP_LEFT, [0.0; 2], [1.0; 2], mode, true).scale, mode);
        }
    }

    /// a converted box is where `seat_override` put it at every width from
    /// 400 to 32:9, wherever it sat or however big it was.
    #[test]
    fn a_converted_box_is_where_seat_override_put_it() {
        for to in [[-8.35, -19.5, 421.9, 261.9], [0.0, 0.0, 400.0, 240.0], [0.0, 30.0, 400.0, 120.0], [-3.0, 0.0, 410.0, 240.0],
            [0.0, 0.0, 50.0, 30.0], [10.0, 10.0, 50.0, 30.0], [175.0, 105.0, 50.0, 30.0], [123.4, 77.7, 140.0, 61.0], [340.0, 200.0, 50.0, 30.0],
            [350.0, 210.0, 50.0, 30.0], [380.0, 230.0, 50.0, 30.0], [-6.0, -4.0, 145.0, 55.0], [12.0, 0.0, 399.0, 100.0]] {
            let rule = LayerRule::from_box(Role::Information, to);
            for width in [400.0, 427.0, 560.0, 853.0] {
                assert!(close(rule.resolve(width), crate::aim_mouse::seat_override(to, width)), "{to:?} at {width}: {:?}", rule.resolve(width));
            }
        }
    }

    #[test]
    fn a_moved_rule_resolves_to_where_it_was_put() {
        for scale in [ScaleMode::Fixed, ScaleMode::Fit, ScaleMode::Stretch, ScaleMode::Cover] {
            for h in [Horizontal::Left, Horizontal::Centre, Horizontal::Right, Horizontal::Share(0.3), Horizontal::Span] {
                for v in [Vertical::Top, Vertical::Middle, Vertical::Bottom, Vertical::Share(0.8), Vertical::Span] {
                    let rule = LayerRule::new(Role::Background, Anchor { h, v }, [3.0, 4.0], [100.0, 60.0], scale, true);
                    for width in [320.0, 400.0, 427.0, 560.0, 853.0] {
                        let to = [37.0, 51.0, 120.0, 70.0];
                        let moved = rule.moved_to(to, width);
                        let same_kind = |a: Anchor, b: Anchor| std::mem::discriminant(&a.h) == std::mem::discriminant(&b.h) && std::mem::discriminant(&a.v) == std::mem::discriminant(&b.v);
                        assert!(same_kind(moved.anchor, rule.anchor), "{:?} became {:?}", rule.anchor, moved.anchor);
                        if let (Horizontal::Share(_), ScaleMode::Fixed | ScaleMode::Fit | ScaleMode::Cover) = (h, scale) {
                            assert_eq!(moved.offset[0], 0.0, "a share drag moves the share, not the offset");
                        }
                        assert!(close(moved.resolve(width), to), "{scale:?} {h:?} {v:?} at {width}: {:?}", moved.resolve(width));
                    }
                }
            }
        }
    }

    fn background(anchor: Anchor, size: [f32; 2], scale: ScaleMode) -> LayerRule {
        LayerRule::new(Role::Background, anchor, [0.0; 2], size, scale, true)
    }

    #[test]
    fn stretch_fills_the_window_out_of_shape_and_cover_evenly() {
        let full = Anchor { h: Horizontal::Left, v: Vertical::Top };
        assert!(close(background(full, [400.0, 240.0], ScaleMode::Stretch).resolve(560.0), [0.0, 0.0, 560.0, 240.0]));
        // Cover grows evenly to the width and crops what runs past the bottom
        let middle = Anchor { h: Horizontal::Centre, v: Vertical::Middle };
        let cover = background(middle, [400.0, 240.0], ScaleMode::Cover).resolve(560.0);
        assert!(close(cover, [0.0, -48.0, 560.0, 336.0]), "{cover:?}");
        // and keeps the design below it
        assert!(close(background(middle, [400.0, 240.0], ScaleMode::Cover).resolve(320.0), [-40.0, 0.0, 400.0, 240.0]));
    }

    #[test]
    fn tiles_cover_the_screen_from_the_anchor() {
        let rule = background(Anchor::TOP_LEFT, [100.0, 60.0], ScaleMode::Tile { mirror: false });
        let tiles = rule.tiles(560.0);
        // 6 columns (560/100) by 4 rows (240/60)
        assert_eq!(tiles.len(), 24);
        assert!(tiles.iter().all(|tile| tile[2] == 100.0 && tile[3] == 60.0));
        let covers = |x: f32, y: f32| tiles.iter().any(|t| x >= t[0] && x <= t[0] + t[2] && y >= t[1] && y <= t[1] + t[3]);
        assert!(covers(0.0, 0.0) && covers(559.0, 239.0));
        // centred: a tile on the middle, columns either side
        let centred = background(Anchor { h: Horizontal::Centre, v: Vertical::Middle }, [100.0, 60.0], ScaleMode::Tile { mirror: false }).tiles(560.0);
        assert!(centred.iter().any(|t| (t[0] - 230.0).abs() < 0.01 && (t[1] - 90.0).abs() < 0.01));
        assert!(centred.iter().any(|t| t[0] <= 0.0) && centred.iter().any(|t| t[0] + t[2] >= 560.0));
    }

    #[test]
    fn mirrored_tiles_flip_every_other_column_and_row() {
        let tiles = background(Anchor::TOP_LEFT, [100.0, 60.0], ScaleMode::Tile { mirror: true }).tiles(400.0);
        assert_eq!(tiles.len(), 16);
        // the second column is flipped across: it starts on its far side
        let second = tiles.iter().find(|t| t[1] == 0.0 && t[2] < 0.0).expect("a flipped column");
        assert_eq!(second[0], 200.0);
        assert!(tiles.iter().any(|t| t[3] < 0.0), "a flipped row");
        assert!(tiles.iter().any(|t| t[2] > 0.0 && t[3] > 0.0 && t[0] == 0.0 && t[1] == 0.0), "the anchored tile is as it is");
        assert!(background(Anchor::TOP_LEFT, [100.0, 60.0], ScaleMode::Fit).tiles(400.0).is_empty());
    }

    /// a Control in a Board is placed inside the Board's box, so it follows
    /// the Board wherever it goes, and is where it was put at any width.
    #[test]
    fn a_rule_resolves_inside_its_board() {
        let rule = LayerRule::new(Role::Control, Anchor { h: Horizontal::Right, v: Vertical::Bottom }, [-8.0, -6.0], [40.0, 20.0], ScaleMode::Fit, true);
        let board = [100.0, 50.0, 200.0, 120.0];
        let placed = rule.resolve_in(board, [200.0, 120.0]);
        assert!(close(placed, [252.0, 144.0, 40.0, 20.0]), "{placed:?}");
        // the Board moved: the Control with it
        assert!(close(rule.resolve_in([300.0, 60.0, 200.0, 120.0], [200.0, 120.0]), [452.0, 154.0, 40.0, 20.0]));
        // the Board shrunk evenly (Fit, 4:3): so does the Control
        let small = rule.resolve_in([80.0, 40.0, 160.0, 96.0], [200.0, 120.0]);
        assert!(close(small, [80.0 + 160.0 - 32.0 - 6.4, 40.0 + 96.0 - 16.0 - 4.8, 32.0, 16.0]), "{small:?}");
        // and a drag inside it comes back to where it was dropped
        let moved = rule.moved_to_in([120.0, 70.0, 40.0, 20.0], board, [200.0, 120.0]);
        assert!(close(moved.resolve_in(board, [200.0, 120.0]), [120.0, 70.0, 40.0, 20.0]));
    }

    #[test]
    fn rules_read_and_write_as_words() {
        for anchor in ["top-left", "middle-centre", "bottom-right", "top-span", "span-span", "share:0.25-left", "top-share:0.37512"] {
            assert_eq!(String::from(Anchor::try_from(anchor.to_owned()).unwrap()), anchor);
        }
        for mode in ["Fixed", "Fit", "Fit both", "Grow", "Stretch", "Cover", "Tile", "Tile mirrored"] {
            assert_eq!(String::from(ScaleMode::try_from(mode.to_owned()).unwrap()), mode);
        }
        assert!(Anchor::try_from("left".to_owned()).is_err());
        assert!(Anchor::try_from("top-share:x".to_owned()).is_err());
        assert_eq!(Anchor { h: Horizontal::Share(0.372), v: Vertical::Top }.label(), "Share 37% / Top");
        assert!(ScaleMode::ALL.iter().all(|&mode| ScaleMode::try_from(mode.name().to_owned()) == Ok(mode)));
        assert_eq!(Edge { share: 0.5, px: -6.0 }.label(), "50% − 6 px");
        assert_eq!(Edge { share: 0.0, px: 6.0 }.label(), "6 px");
        assert_eq!(Edge::END.label(), "100%");
    }

    fn left_half() -> Room {
        Room { left: Edge { share: 0.0, px: 6.0 }, top: Edge { share: 0.0, px: 6.0 }, right: Edge { share: 0.5, px: -6.0 }, bottom: Edge { share: 1.0, px: -6.0 }, size: [254.0, 228.0] }
    }

    /// a Span in a Room with pixel edges keeps the same margins to the
    /// window's edges at every width, rather than a share of them.
    #[test]
    fn a_span_in_a_room_keeps_pixel_margins() {
        let rule = LayerRule::new(Role::Board, Anchor { h: Horizontal::Span, v: Vertical::Top }, [0.0, 4.0], [388.0, 30.0], ScaleMode::Fixed, true)
            .in_room(Room::inset(6.0, [400.0, 240.0]));
        for width in [320.0, 400.0, 427.0, 560.0, 853.0] {
            assert!(close(rule.resolve(width), [6.0, 10.0, width - 12.0, 30.0]), "{width}: {:?}", rule.resolve(width));
        }
        // a Span without a Room keeps its share
        let share = LayerRule::new(Role::Board, Anchor { h: Horizontal::Span, v: Vertical::Top }, [6.0, 0.0], [388.0, 30.0], ScaleMode::Fixed, true);
        assert!(close(share.resolve(800.0), [12.0, 0.0, 776.0, 30.0]));
        // the Room's edges as a share and pixels: the left half, 6 pixels in
        assert_eq!(left_half().place([0.0, 0.0, 560.0, 240.0]), [6.0, 6.0, 268.0, 228.0]);
    }

    /// Fit both shrinks for the height as well as the width, never past
    /// its own size; plain Fit for the width alone.
    #[test]
    fn fit_both_shrinks_for_the_height_too() {
        let rule = |scale| LayerRule::new(Role::Control, Anchor::TOP_LEFT, [10.0, 20.0], [100.0, 50.0], scale, true).in_room(Room { size: [254.0, 285.0], ..left_half() });
        // 400 wide: the Room is 188 across, short of 254
        let k = 188.0 / 254.0;
        assert!(close(rule(ScaleMode::FitBoth).resolve(400.0), [6.0 + 10.0 * k, 6.0 + 20.0 * k, 100.0 * k, 50.0 * k]));
        // 853 wide: room enough across, but 228 tall of 285
        let k = 228.0 / 285.0;
        assert!(close(rule(ScaleMode::FitBoth).resolve(853.0), [6.0 + 10.0 * k, 6.0 + 20.0 * k, 100.0 * k, 50.0 * k]));
        assert!(close(rule(ScaleMode::Fit).resolve(853.0), [16.0, 26.0, 100.0, 50.0]), "Fit looks across only");
        // never past its own size
        let tall = LayerRule { room: Some(Room { size: [100.0, 100.0], ..left_half() }), ..rule(ScaleMode::FitBoth) };
        assert_eq!(tall.resolve(853.0)[2], 100.0);
    }

    /// Grow follows its Room across without limit, keeping its shape, for
    /// any Role.
    #[test]
    fn grow_follows_the_room_without_limit() {
        let right_half = Room { left: Edge { share: 0.5, px: 6.0 }, top: Edge { share: 0.0, px: 6.0 }, right: Edge { share: 1.0, px: -6.0 }, bottom: Edge::END, size: [400.0, 234.0] };
        let card = LayerRule::new(Role::Information, Anchor::TOP_LEFT, [0.0; 2], [400.0, 210.0], ScaleMode::Grow, true).in_room(right_half);
        assert_eq!(card.scale, ScaleMode::Grow);
        for width in [320.0, 400.0, 560.0, 853.0] {
            let half = width * 0.5 - 12.0;
            assert!(close(card.resolve(width), [width * 0.5 + 6.0, 6.0, half, 210.0 * half / 400.0]), "{width}: {:?}", card.resolve(width));
        }
        // past its own size
        assert!(card.resolve(853.0)[2] > 400.0);
    }

    /// a drag in a Room comes back to where it was dropped, whatever the
    /// Scale Mode.
    #[test]
    fn a_rule_in_a_room_resolves_to_where_it_was_put() {
        for scale in [ScaleMode::Fixed, ScaleMode::Fit, ScaleMode::FitBoth, ScaleMode::Grow] {
            for h in [Horizontal::Left, Horizontal::Centre, Horizontal::Right, Horizontal::Share(0.3), Horizontal::Span] {
                let rule = LayerRule::new(Role::Control, Anchor { h, v: Vertical::Bottom }, [3.0, -4.0], [100.0, 60.0], scale, true).in_room(left_half());
                for width in [320.0, 400.0, 560.0, 853.0] {
                    let to = [37.0, 51.0, 120.0, 70.0];
                    let moved = rule.moved_to(to, width);
                    assert_eq!(moved.room, rule.room);
                    assert!(close(moved.resolve(width), to), "{scale:?} {h:?} at {width}: {:?}", moved.resolve(width));
                }
            }
        }
    }
}
