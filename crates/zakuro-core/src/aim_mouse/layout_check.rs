//! Check all widths (ADR 0019, step 2): a Screen's Layers resolved at every
//! top width from 4:3 to 32:9, and the problems found there, each with the
//! Layers it names and the widths it happens at.

use super::layer_rule::{LayerRule, Role, ScaleMode, Horizontal, Vertical, DESIGN_HEIGHT};

/// the named Preview Widths: 4:3, 5:3, 16:9, 21:9 and 32:9 at a height of 240.
pub const NAMED_WIDTHS: [(&str, f32); 5] = [
    ("4:3", 320.0),
    ("5:3", 400.0),
    ("16:9", 240.0 * 16.0 / 9.0),
    ("21:9", 560.0),
    ("32:9", 240.0 * 32.0 / 9.0),
];

/// a box may reach this far past the screen's edge before it is off it.
const SLACK: f32 = 0.5;

/// One Layer as a check sees it at one width.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckedLayer {
    /// its part index, as the editor lists it.
    pub index: usize,
    pub key: String,
    pub role: Role,
    /// its target box on the top screen.
    pub to: [f32; 4],
    pub visible: bool,
    /// whether it spans across and down, which the off-screen check skips.
    pub span: [bool; 2],
    /// the Board it sits in, by index.
    pub board: Option<usize>,
}

impl CheckedLayer {
    /// a Layer at `to`, spanning where its rule spans, or, with no rule,
    /// where it is at least as long as the screen.
    pub fn new(index: usize, key: String, role: Role, to: [f32; 4], visible: bool, rule: Option<LayerRule>, width: f32) -> CheckedLayer {
        let span = match rule {
            Some(rule) => [
                rule.anchor.h == Horizontal::Span || matches!(rule.scale, ScaleMode::Stretch | ScaleMode::Tile { .. }),
                rule.anchor.v == Vertical::Span,
            ],
            None => [to[2] >= width, to[3] >= DESIGN_HEIGHT],
        };
        CheckedLayer { index, key, role, to, visible, span, board: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProblemKind {
    /// two visible Controls whose boxes cross.
    Overlap,
    /// a visible Layer past the screen's edge, on an axis it does not span.
    OffScreen,
    /// a visible Control past the edge of the Board it sits in.
    OutsideBoard,
}

impl ProblemKind {
    pub fn name(self) -> &'static str {
        match self {
            ProblemKind::Overlap => "overlap",
            ProblemKind::OffScreen => "off-screen",
            ProblemKind::OutsideBoard => "outside-board",
        }
    }

    pub fn named(name: &str) -> Option<ProblemKind> {
        [ProblemKind::Overlap, ProblemKind::OffScreen, ProblemKind::OutsideBoard].into_iter().find(|kind| kind.name() == name)
    }
}

/// a problem over a run of widths.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub kind: ProblemKind,
    /// the Layers it names: index and key.
    pub layers: Vec<(usize, String)>,
    /// the first and last width it happens at.
    pub widths: [f32; 2],
}

impl Problem {
    /// as the editor lists it: "Overlap: Book I, Book II at 320–399".
    pub fn describe(&self) -> String {
        let names: Vec<&str> = self.layers.iter().map(|(_, key)| key.as_str()).collect();
        let [from, to] = self.widths;
        let widths = if (to - from).abs() < 0.01 { format!("{from:.0}") } else { format!("{from:.0}–{to:.0}") };
        let kind = match self.kind { ProblemKind::Overlap => "Overlap", ProblemKind::OffScreen => "Off-screen", ProblemKind::OutsideBoard => "Outside its Board" };
        format!("{kind}: {} at {widths} wide", names.join(", "))
    }
}

/// every width the check looks at: each whole pixel from 320 to 853 and the
/// named widths, in order.
pub fn widths() -> Vec<f32> {
    let mut widths: Vec<f32> = (320..=853).map(|width| width as f32).collect();
    widths.extend(NAMED_WIDTHS.iter().map(|&(_, width)| width));
    widths.sort_by(f32::total_cmp);
    widths.dedup_by(|a, b| (*a - *b).abs() < 0.001);
    widths
}

/// the problems among `layers` at `width`, each named by its kind and the
/// Layers' indices and keys.
pub fn problems_at(layers: &[CheckedLayer], width: f32) -> Vec<(ProblemKind, Vec<(usize, String)>)> {
    let mut found = Vec::new();
    let shown: Vec<&CheckedLayer> = layers.iter().filter(|layer| layer.visible && layer.to[2] > 0.0 && layer.to[3] > 0.0).collect();
    for layer in &shown {
        if layer.role == Role::Background { continue; }
        let [x, y, w, h] = layer.to;
        let across = !layer.span[0] && (x < -SLACK || x + w > width + SLACK);
        let down = !layer.span[1] && (y < -SLACK || y + h > DESIGN_HEIGHT + SLACK);
        if across || down { found.push((ProblemKind::OffScreen, vec![(layer.index, layer.key.clone())])); }
    }
    for layer in &shown {
        let Some(board) = layer.board.and_then(|board| layers.iter().find(|other| other.index == board)) else { continue };
        let ([x, y, w, h], [bx, by, bw, bh]) = (layer.to, board.to);
        if x < bx - SLACK || y < by - SLACK || x + w > bx + bw + SLACK || y + h > by + bh + SLACK {
            found.push((ProblemKind::OutsideBoard, vec![(layer.index, layer.key.clone()), (board.index, board.key.clone())]));
        }
    }
    let controls: Vec<&&CheckedLayer> = shown.iter().filter(|layer| layer.role == Role::Control).collect();
    for (at, a) in controls.iter().enumerate() {
        for b in &controls[at + 1..] {
            let across = (a.to[0] + a.to[2]).min(b.to[0] + b.to[2]) - a.to[0].max(b.to[0]);
            let down = (a.to[1] + a.to[3]).min(b.to[1] + b.to[3]) - a.to[1].max(b.to[1]);
            if across > SLACK && down > SLACK {
                found.push((ProblemKind::Overlap, vec![(a.index, a.key.clone()), (b.index, b.key.clone())]));
            }
        }
    }
    found
}

/// the problems of a Screen whose Layers `at(width)` gives, over every
/// width of `widths()`, each over a run of widths it happens at without a
/// break.
pub fn check(mut at: impl FnMut(f32) -> Vec<CheckedLayer>) -> Vec<Problem> {
    let widths = widths();
    let mut open: Vec<(ProblemKind, Vec<(usize, String)>, usize, usize)> = Vec::new();
    let mut done = Vec::new();
    for (step, &width) in widths.iter().enumerate() {
        for (kind, layers) in problems_at(&at(width), width) {
            match open.iter_mut().find(|(k, l, _, last)| *k == kind && *l == layers && *last + 1 == step) {
                Some(run) => run.3 = step,
                None => open.push((kind, layers, step, step)),
            }
        }
        // a run that did not carry on to this width is over
        let (still, over): (Vec<_>, Vec<_>) = open.into_iter().partition(|run| run.3 == step);
        open = still;
        done.extend(over);
    }
    done.extend(open);
    let mut problems: Vec<Problem> = done.into_iter()
        .map(|(kind, layers, first, last)| Problem { kind, layers, widths: [widths[first], widths[last]] })
        .collect();
    problems.sort_by(|a, b| (a.kind, &a.layers).cmp(&(b.kind, &b.layers)).then(a.widths[0].total_cmp(&b.widths[0])));
    problems
}

/// Check all widths for a Rust-placed Screen (ADR 0019, step 5): its
/// Layers, keyed by `keys`, where `rules` place them at every width.
pub fn check_rules<T: super::layer_rule::RuledLayers>(rules: &T) -> Vec<Problem> {
    check(|width| rules.rules().into_iter().zip(T::LAYERS).zip(rules.placed(width)).enumerate()
        .map(|(index, ((rule, &(key, _)), to))| CheckedLayer::new(index, key.to_owned(), rule.role, to, rule.visible, Some(rule), width))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(index: usize, to: [f32; 4]) -> CheckedLayer {
        CheckedLayer { index, key: format!("c{index}"), role: Role::Control, to, visible: true, span: [false; 2], board: None }
    }

    #[test]
    fn crossing_controls_overlap_and_touching_ones_do_not() {
        let found = problems_at(&[control(0, [0.0, 0.0, 50.0, 50.0]), control(1, [40.0, 40.0, 50.0, 50.0]), control(2, [90.0, 0.0, 10.0, 10.0])], 400.0);
        assert_eq!(found, vec![(ProblemKind::Overlap, vec![(0, "c0".to_owned()), (1, "c1".to_owned())])]);
    }

    #[test]
    fn a_layer_past_the_edge_is_off_screen_unless_it_spans_or_is_a_background() {
        let mut layer = control(0, [380.0, 0.0, 30.0, 20.0]);
        assert_eq!(problems_at(&[layer.clone()], 400.0).len(), 1);
        assert!(problems_at(&[layer.clone()], 427.0).is_empty());
        layer.span = [true, false];
        assert!(problems_at(&[layer.clone()], 400.0).is_empty());
        layer.span = [false; 2];
        layer.role = Role::Background;
        assert!(problems_at(&[layer.clone()], 400.0).is_empty());
        layer.role = Role::Decoration;
        layer.visible = false;
        assert!(problems_at(&[layer], 400.0).is_empty());
    }

    #[test]
    fn a_control_past_its_board_is_outside_it() {
        let board = CheckedLayer { role: Role::Board, ..control(0, [100.0, 50.0, 120.0, 80.0]) };
        let mut inside = control(1, [110.0, 60.0, 40.0, 20.0]);
        inside.board = Some(0);
        assert!(problems_at(&[board.clone(), inside.clone()], 400.0).is_empty());
        inside.to[0] = 200.0;
        assert_eq!(problems_at(&[board, inside], 400.0), vec![(ProblemKind::OutsideBoard, vec![(1, "c1".to_owned()), (0, "c0".to_owned())])]);
    }

    #[test]
    fn a_problem_is_reported_over_the_widths_it_happens_at() {
        // a Control 30 wide at 370 is off a screen narrower than 400
        let problems = check(|_| vec![control(0, [370.0, 0.0, 30.0, 20.0])]);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].widths, [320.0, 399.0]);
        assert_eq!(problems[0].describe(), "Off-screen: c0 at 320–399 wide");
    }
}

#[cfg(test)]
mod screens {
    /// every Scripted Menu lays out at every width the check looks at,
    /// 4:3 included, without the game.
    #[test]
    fn every_scripted_menu_lays_out_at_every_width() {
        for screen in 0..crate::aim_mouse::scripted_screens() {
            for width in super::widths() {
                for layer in crate::aim_mouse::scripted_layers_at(screen, width, &[], &[], &[]) {
                    assert!(layer.to.iter().all(|value| value.is_finite()), "Screen {screen} {} at {width}: {:?}", layer.key, layer.to);
                }
            }
        }
    }
}
