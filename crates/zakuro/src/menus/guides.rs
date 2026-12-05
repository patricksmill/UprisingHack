//! The layout editor's smart guides, alignment and distribution (ADR 0019,
//! step 3): plain arithmetic on top-screen boxes, `[x, y, width, height]`.

/// where on an axis a guide caught a box: its start, middle or end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge { Start, Middle, End }

/// what a box's edge or middle snapped to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    /// across (0) or down (1).
    pub axis: usize,
    /// where the line is, on that axis.
    pub at: f32,
    /// the window's edge or middle line it was (the Safe Margin in from an
    /// edge counts as that edge), which sets that axis's Anchor; none for
    /// another layer's.
    pub window: Option<Edge>,
}

/// a snapped move: how far to shift the box, and the guides that caught it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap {
    pub by: [f32; 2],
    pub guides: Vec<Guide>,
}

/// the lines a box can snap to on one axis: the window's edges (`margin`
/// in) and middle, and the other layers' edges and middles.
fn lines(axis: usize, extent: f32, margin: f32, others: &[[f32; 4]]) -> Vec<(f32, Option<Edge>)> {
    let mut lines = vec![(margin, Some(Edge::Start)), (extent * 0.5, Some(Edge::Middle)), (extent - margin, Some(Edge::End))];
    for other in others {
        let (at, length) = (other[axis], other[axis + 2]);
        lines.extend([(at, None), (at + length * 0.5, None), (at + length, None)]);
    }
    lines
}

/// snaps `moving` (a box on a top screen `width` wide) to the nearest line
/// within `tolerance` on each axis: its left, middle or right to a window
/// edge `margin` in, the window's middle, or another layer's edge or middle,
/// and the same down. The window wins a tie.
pub fn snap(moving: [f32; 4], width: f32, margin: f32, others: &[[f32; 4]], tolerance: [f32; 2]) -> Snap {
    let mut snap = Snap::default();
    for axis in 0..2 {
        let extent = if axis == 0 { width } else { 240.0 };
        let (at, length) = (moving[axis], moving[axis + 2]);
        let points = [(at, Edge::Start), (at + length * 0.5, Edge::Middle), (at + length, Edge::End)];
        let mut best: Option<(f32, f32, Option<Edge>)> = None;
        for (line, window) in lines(axis, extent, margin, others) {
            for &(point, edge) in &points {
                // the window's edge lines catch only the box's own edge on that side
                if let Some(side) = window { if side != Edge::Middle && side != edge { continue; } if side == Edge::Middle && edge != Edge::Middle { continue; } }
                let by = line - point;
                if by.abs() > tolerance[axis] { continue; }
                let better = match best {
                    None => true,
                    Some((kept, _, kept_window)) => by.abs() < kept.abs() - 1e-4 || ((by.abs() - kept.abs()).abs() <= 1e-4 && window.is_some() && kept_window.is_none()),
                };
                if better { best = Some((by, line, window)); }
            }
        }
        if let Some((by, line, window)) = best {
            snap.by[axis] = by;
            snap.guides.push(Guide { axis, at: line, window });
        }
    }
    snap
}

/// the box around every box.
pub fn bounds(boxes: &[[f32; 4]]) -> Option<[f32; 4]> {
    let first = *boxes.first()?;
    Some(boxes.iter().fold(first, |b, to| {
        let (x, y) = (b[0].min(to[0]), b[1].min(to[1]));
        [x, y, (b[0] + b[2]).max(to[0] + to[2]) - x, (b[1] + b[3]).max(to[1] + to[3]) - y]
    }))
}

/// Align: every box's start, middle or end on `axis` lined up with the
/// selection's bounds'.
pub fn align(boxes: &[(usize, [f32; 4])], axis: usize, edge: Edge) -> Vec<(usize, [f32; 4])> {
    let all: Vec<[f32; 4]> = boxes.iter().map(|&(_, to)| to).collect();
    let Some(around) = bounds(&all) else { return Vec::new() };
    boxes.iter().map(|&(index, mut to)| {
        to[axis] = match edge {
            Edge::Start => around[axis],
            Edge::Middle => around[axis] + (around[axis + 2] - to[axis + 2]) * 0.5,
            Edge::End => around[axis] + around[axis + 2] - to[axis + 2],
        };
        (index, to)
    }).collect()
}

/// Distribute evenly: the boxes between the first and the last on `axis`
/// spaced so the gaps between them are equal, the first and last kept.
pub fn distribute(boxes: &[(usize, [f32; 4])], axis: usize) -> Vec<(usize, [f32; 4])> {
    if boxes.len() < 3 { return boxes.to_vec(); }
    let mut sorted = boxes.to_vec();
    sorted.sort_by(|a, b| a.1[axis].total_cmp(&b.1[axis]));
    let first = sorted[0].1;
    let last = sorted[sorted.len() - 1].1;
    let span = last[axis] + last[axis + 2] - first[axis];
    let lengths: f32 = sorted.iter().map(|(_, to)| to[axis + 2]).sum();
    let gap = (span - lengths) / (sorted.len() - 1) as f32;
    let mut at = first[axis];
    sorted.into_iter().map(|(index, mut to)| {
        to[axis] = at;
        at += to[axis + 2] + gap;
        (index, to)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_near_the_window_edge_snaps_to_the_safe_margin() {
        let snap = snap([6.0, 100.0, 50.0, 20.0], 400.0, 4.0, &[], [4.0, 4.0]);
        assert_eq!(snap.by, [-2.0, 0.0]);
        assert_eq!(snap.guides, vec![Guide { axis: 0, at: 4.0, window: Some(Edge::Start) }]);
        let right = super::snap([343.0, 0.0, 50.0, 20.0], 400.0, 4.0, &[], [4.0, 4.0]);
        assert_eq!(right.by[0], 3.0);
        assert_eq!(right.guides[0].window, Some(Edge::End));
    }

    #[test]
    fn a_box_snaps_its_middle_to_the_window_middle() {
        let snap = snap([173.0, 60.0, 50.0, 20.0], 400.0, 4.0, &[], [4.0, 4.0]);
        assert_eq!(snap.by, [2.0, 0.0]);
        assert_eq!(snap.guides[0].window, Some(Edge::Middle));
        // its left edge on the middle line is no window snap
        assert!(super::snap([201.0, 60.0, 50.0, 20.0], 400.0, 4.0, &[], [4.0, 4.0]).guides.is_empty());
    }

    #[test]
    fn a_box_snaps_to_another_layer_and_a_far_one_does_not() {
        let other = [100.0, 50.0, 60.0, 30.0];
        let snap = snap([162.5, 82.0, 40.0, 20.0], 400.0, 4.0, &[other], [4.0, 4.0]);
        assert_eq!(snap.by, [-2.5, -2.0]);
        assert!(snap.guides.iter().all(|guide| guide.window.is_none()));
        assert_eq!(super::snap([170.0, 120.0, 10.0, 10.0], 400.0, 4.0, &[other], [4.0, 4.0]), Snap::default());
    }

    #[test]
    fn align_and_distribute() {
        let boxes = [(0, [10.0, 0.0, 20.0, 10.0]), (1, [50.0, 30.0, 40.0, 10.0]), (2, [100.0, 70.0, 10.0, 30.0])];
        assert_eq!(align(&boxes, 0, Edge::Start).iter().map(|b| b.1[0]).collect::<Vec<_>>(), vec![10.0, 10.0, 10.0]);
        assert_eq!(align(&boxes, 0, Edge::End).iter().map(|b| b.1[0] + b.1[2]).collect::<Vec<_>>(), vec![110.0, 110.0, 110.0]);
        assert_eq!(align(&boxes, 1, Edge::Middle).iter().map(|b| b.1[1] + b.1[3] * 0.5).collect::<Vec<_>>(), vec![50.0, 50.0, 50.0]);
        // 10..110 holds 70 of boxes: two gaps of 15
        let spread = distribute(&boxes, 0);
        assert_eq!(spread.iter().map(|b| b.1[0]).collect::<Vec<_>>(), vec![10.0, 45.0, 100.0]);
        assert_eq!(distribute(&boxes[..2], 0), boxes[..2].to_vec());
    }
}

#[cfg(test)]
mod anchors {
    use zakuro_core::aim_mouse::layer_rule::{Anchor, Horizontal, LayerRule, Role, ScaleMode, Vertical};
    use super::{Edge, Guide};

    /// a layer dropped on a window guide takes that Anchor and stays where
    /// it was dropped, at that width and as the rule says at the others.
    #[test]
    fn a_window_snap_sets_the_anchor_and_keeps_the_box() {
        let rule = LayerRule::from_box(Role::Control, [100.0, 50.0, 60.0, 30.0]);
        assert!(matches!(rule.anchor.h, Horizontal::Share(_)));
        let dropped = [4.0, 103.0, 60.0, 30.0];
        let caught = [Guide { axis: 0, at: 4.0, window: Some(Edge::Start) }, Guide { axis: 1, at: 120.0, window: Some(Edge::Middle) }];
        let anchored = crate::menus::anchor_from_guides(rule, &caught).expect("a window guide sets the anchor").moved_to(dropped, 427.0);
        assert_eq!(anchored.anchor, Anchor { h: Horizontal::Left, v: Vertical::Middle });
        let shown = anchored.resolve(427.0);
        assert!(shown.iter().zip(dropped).all(|(a, b)| (a - b).abs() < 0.01), "{shown:?}");
        assert!((anchored.resolve(853.0)[0] - 4.0).abs() < 0.01, "a Left anchor keeps its gap at 32:9");
        // another layer's guide sets nothing, and a span stays a span
        assert!(crate::menus::anchor_from_guides(rule, &[Guide { axis: 0, at: 9.0, window: None }]).is_none());
        let spanning = LayerRule::new(Role::Background, Anchor { h: Horizontal::Span, v: Vertical::Top }, [0.0; 2], [400.0, 40.0], ScaleMode::Fit, true);
        assert!(crate::menus::anchor_from_guides(spanning, &caught[..1]).is_none());
    }

    /// what the inspector writes reads back the same through the layout file.
    #[test]
    fn an_inspector_rule_round_trips_through_the_layout_file() {
        let screen = zakuro_core::aim_mouse::scripted_screen_named("Main Menu").unwrap();
        let rule = LayerRule::new(Role::Decoration, Anchor { h: Horizontal::Share(0.375), v: Vertical::Bottom }, [0.0, -6.0], [80.0, 30.0], ScaleMode::Fixed, true);
        let scripted = crate::layout_file::Scripted { overrides: vec![(screen, 1, rule)], margins: vec![(screen, 8.0)], ..Default::default() };
        let saved = crate::layout_file::from_runtime(&scripted, &[]);
        let text = toml::to_string(&saved[0]).unwrap();
        let back: crate::layout_file::SavedScreen = toml::from_str(&text).unwrap();
        let (again, _) = crate::layout_file::to_runtime(&[back]);
        assert_eq!(again.overrides, vec![(screen, 1, rule)]);
        assert_eq!(again.margins, vec![(screen, 8.0)]);
    }
}
