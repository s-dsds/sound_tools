//! Editing the wobble lane, apart from drawing it: note lengths on a grid, adding, splitting and
//! moving steps, ready-made patterns, and following the playhead.

use bass_engine::params::{RATE_1_16, RATE_1_4, RATE_1_8, RATE_BEATS, RATE_LABELS};
use bass_engine::patch::{Wobble, WobbleShape, WobbleStep, WOBBLE_STEPS};

/// Columns of the grid of note lengths; its rows are straight, dotted and triplets.
pub const COLUMNS: usize = 8;
/// Bars, whole notes, halves and so on down to 1/64.
const GRID: [[Option<&str>; COLUMNS]; 3] = [
    [Some("2 bars"), Some("1/1"), Some("1/2"), Some("1/4"), Some("1/8"), Some("1/16"), Some("1/32"), Some("1/64")],
    [Some("4 bars"), None, Some("1/2."), Some("1/4."), Some("1/8."), Some("1/16."), Some("1/32."), None],
    [Some("8 bars"), Some("1/1T"), Some("1/2T"), Some("1/4T"), Some("1/8T"), Some("1/16T"), Some("1/32T"), None],
];

/// The rate (an index into `RATE_LABELS`) in a cell of the grid.
pub fn rate_at(column: usize, row: usize) -> Option<u8> {
    let label = (*GRID.get(row)?.get(column)?)?;
    RATE_LABELS.iter().position(|l| *l == label).map(|i| i as u8)
}

pub fn beats(rate: u8) -> f64 {
    RATE_BEATS[usize::from(rate).min(RATE_BEATS.len() - 1)]
}

/// Length of the whole lane, never zero.
pub fn total_beats(steps: &[WobbleStep]) -> f64 {
    steps.iter().map(|s| beats(s.length)).sum::<f64>().max(RATE_BEATS[RATE_BEATS.len() - 1])
}

/// Start and end of every step as shares of the lane.
pub fn spans(steps: &[WobbleStep]) -> Vec<(f32, f32)> {
    let total = total_beats(steps);
    let mut at = 0.0;
    steps
        .iter()
        .map(|s| {
            let from = at;
            at += beats(s.length);
            ((from / total) as f32, (at / total) as f32)
        })
        .collect()
}

/// The step at `x` (0..=1 of the lane).
pub fn step_at(steps: &[WobbleStep], x: f32) -> Option<usize> {
    spans(steps).iter().position(|(from, to)| (*from..*to).contains(&x))
}

/// Which end of a wobble a drag moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Low,
    High,
}

/// The end nearer to height `y` (0..=1).
pub fn edge_at(step: &WobbleStep, y: f32) -> Edge {
    let (low, high) = ((y - step.low).abs(), (y - step.high).abs());
    if low < high || (low == high && y < step.low) { Edge::Low } else { Edge::High }
}

/// What the buttons do to the lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// A plain step after this one.
    Add,
    /// The same step again.
    Duplicate,
    /// The whole pattern twice.
    Twice,
    /// Two steps of half the length.
    Split,
    Delete,
    Earlier,
    Later,
}

/// The rate of exactly half the length, if there is one.
fn half(rate: u8) -> Option<u8> {
    let goal = beats(rate) * 0.5;
    RATE_BEATS.iter().position(|b| (b - goal).abs() < 1e-9).map(|i| i as u8)
}

/// Whether `tool` can do anything to step `at`.
pub fn can(lane: &Wobble, at: usize, tool: Tool) -> bool {
    let steps = &lane.0;
    let Some(step) = steps.get(at) else { return false };
    match tool {
        Tool::Add | Tool::Duplicate => steps.len() < WOBBLE_STEPS,
        Tool::Twice => steps.len() * 2 <= WOBBLE_STEPS,
        Tool::Split => steps.len() < WOBBLE_STEPS && half(step.length).is_some(),
        Tool::Delete => steps.len() > 1,
        Tool::Earlier => at > 0,
        Tool::Later => at + 1 < steps.len(),
    }
}

/// Applies `tool` to step `at`; returns the step to select then.
pub fn apply(lane: &mut Wobble, at: usize, tool: Tool) -> usize {
    if !can(lane, at, tool) {
        return at.min(lane.0.len().saturating_sub(1));
    }
    let steps = &mut lane.0;
    let step = steps[at];
    match tool {
        Tool::Add => {
            steps.insert(at + 1, WobbleStep { rate: RATE_1_8 as u8, shape: WobbleShape::Sine, low: 0.0, high: 1.0, ..step });
            at + 1
        }
        Tool::Duplicate => {
            steps.insert(at + 1, step);
            at + 1
        }
        Tool::Twice => {
            steps.extend_from_within(..);
            at
        }
        Tool::Split => {
            steps[at].length = half(step.length).unwrap_or(step.length);
            steps.insert(at + 1, steps[at]);
            at
        }
        Tool::Delete => {
            steps.remove(at);
            at.min(steps.len() - 1)
        }
        Tool::Earlier => {
            steps.swap(at, at - 1);
            at - 1
        }
        Tool::Later => {
            steps.swap(at, at + 1);
            at + 1
        }
    }
}

type Step = (&'static str, &'static str, WobbleShape, f32, f32);

/// Patterns to start from.
pub const PATTERNS: [(&str, &[Step]); 10] = {
    use WobbleShape::*;
    [
        ("Straight 1/8", &[("1/1", "1/8", Sine, 0.0, 1.0)]),
        ("Classic: 1/4, then triplets", &[("1/2", "1/4", Sine, 0.0, 1.0), ("1/2", "1/8T", Sine, 0.0, 1.0)]),
        ("Speeding up", &[("1/4", "1/4", Sine, 0.0, 1.0), ("1/4", "1/8", Sine, 0.0, 1.0), ("1/4", "1/16", Sine, 0.0, 1.0), ("1/4", "1/32", Sine, 0.0, 1.0)]),
        ("Slowing down", &[("1/4", "1/32", Sine, 0.0, 1.0), ("1/4", "1/16", Sine, 0.0, 1.0), ("1/4", "1/8", Sine, 0.0, 1.0), ("1/4", "1/4", Sine, 0.0, 1.0)]),
        ("Yoi yoi", &[("1/4", "1/4", Mouth, 0.0, 1.0), ("1/8", "1/8", Mouth, 0.1, 0.8), ("1/8", "1/8", Mouth, 0.0, 1.0), ("1/2", "1/8T", Mouth, 0.0, 0.9)]),
        ("Talking", &[("1/8.", "1/8.", Mouth, 0.0, 0.9), ("1/8.", "1/8.", Down, 0.2, 1.0), ("1/8", "1/16", Mouth, 0.0, 0.7), ("1/4", "1/4", Up, 0.0, 1.0), ("1/4", "1/16T", Mouth, 0.1, 1.0)]),
        ("Drops", &[("1/4", "1/8", Down, 0.0, 1.0), ("1/4", "1/8T", Down, 0.0, 0.8), ("1/4", "1/8", Down, 0.0, 1.0), ("1/4", "1/16", Down, 0.0, 0.6)]),
        ("Stop and go", &[("1/8", "1/16", Square, 0.0, 1.0), ("1/8", "1/8", Closed, 0.0, 1.0), ("1/4", "1/16T", Triangle, 0.0, 1.0), ("1/8", "1/8", Closed, 0.0, 1.0), ("1/8", "1/8", Open, 0.0, 0.8), ("1/4", "1/32", Sine, 0.2, 1.0)]),
        ("Two bars that turn around", &[("1/1", "1/4", Sine, 0.0, 1.0), ("1/2", "1/8", Sine, 0.0, 1.0), ("1/4", "1/8T", Mouth, 0.0, 1.0), ("1/4", "1/16", Sine, 0.2, 1.0)]),
        ("Machine gun", &[("1/8", "1/32", Square, 0.0, 1.0), ("1/8", "1/16", Square, 0.0, 0.8), ("1/4", "1/8T", Down, 0.0, 1.0), ("1/8", "1/32", Square, 0.0, 1.0), ("1/8", "1/16", Square, 0.0, 0.8), ("1/4", "1/4", Up, 0.0, 1.0)]),
    ]
};

/// Pattern `i` of [`PATTERNS`] as a lane.
pub fn pattern(i: usize) -> Option<Wobble> {
    let rate = |label: &str| RATE_LABELS.iter().position(|l| *l == label).unwrap_or(RATE_1_4) as u8;
    let steps = PATTERNS.get(i)?.1.iter();
    Some(Wobble(steps.map(|&(length, r, shape, low, high)| WobbleStep { length: rate(length), rate: rate(r), shape, low, high }).collect()))
}

/// How finely a lane of this length is ruled: beats between the lines.
pub fn ruling(total: f64) -> f64 {
    if total <= 4.0 { RATE_BEATS[RATE_1_16] } else if total <= 16.0 { 1.0 } else { 4.0 }
}

/// Finds out where in its step the playhead is from the phase of the wobble alone, which is all
/// the engine reports.
#[derive(Clone, Copy, Debug, Default)]
pub struct Follower {
    step: usize,
    phase: f32,
    /// Beats since the step started.
    pub beats: f64,
}

impl Follower {
    /// The engine is in `step` at `phase` (0..=1) of a wobble `cycle` beats long.
    pub fn follow(&mut self, step: usize, phase: f32, cycle: f64) {
        if step != self.step {
            *self = Self { step, phase, beats: f64::from(phase) * cycle };
            return;
        }
        let mut by = phase - self.phase;
        if by < -0.02 {
            by += 1.0;
        }
        self.beats += f64::from(by) * cycle;
        self.phase = phase;
    }

    /// The lane started over, or stands still.
    pub fn restart(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lane(lengths: &[&str]) -> Wobble {
        let rate = |l: &str| RATE_LABELS.iter().position(|r| *r == l).unwrap() as u8;
        Wobble(lengths.iter().map(|l| WobbleStep { length: rate(l), rate: rate("1/8"), shape: WobbleShape::Mouth, low: 0.2, high: 0.9 }).collect())
    }

    #[test]
    fn the_grid_offers_every_note_length_once() {
        let mut all: Vec<u8> = (0..COLUMNS).flat_map(|c| (0..3).filter_map(move |r| rate_at(c, r))).collect();
        all.sort_unstable();
        assert_eq!(all, (0..RATE_LABELS.len() as u8).collect::<Vec<_>>());
        assert_eq!(rate_at(1, 1), None);
        assert_eq!(rate_at(99, 0), None);
    }

    #[test]
    fn steps_take_their_share_of_the_lane() {
        let l = lane(&["1/2", "1/4", "1/4"]);
        let s = spans(&l.0);
        assert_eq!(s, [(0.0, 0.5), (0.5, 0.75), (0.75, 1.0)]);
        assert_eq!((step_at(&l.0, 0.6), step_at(&l.0, 1.0), step_at(&l.0, -0.1)), (Some(1), None, None));
        assert!(spans(&[]).is_empty() && total_beats(&[]) > 0.0);
    }

    #[test]
    fn splitting_keeps_the_length_and_stops_where_there_is_no_half() {
        let mut l = lane(&["1/4", "1/4"]);
        assert_eq!(apply(&mut l, 1, Tool::Split), 1);
        assert_eq!(l.0.len(), 3);
        assert!((total_beats(&l.0) - 2.0).abs() < 1e-9);
        let mut l = lane(&["1/64"]);
        assert!(!can(&l, 0, Tool::Split));
        apply(&mut l, 0, Tool::Split);
        assert_eq!(l.0.len(), 1);
    }

    #[test]
    fn steps_are_added_doubled_moved_and_removed_within_the_limits() {
        let mut l = lane(&["1/4", "1/2"]);
        assert_eq!(apply(&mut l, 1, Tool::Earlier), 0);
        assert_eq!(l, lane(&["1/2", "1/4"]));
        assert_eq!(apply(&mut l, 0, Tool::Duplicate), 1);
        assert_eq!(l, lane(&["1/2", "1/2", "1/4"]));
        assert_eq!(apply(&mut l, 2, Tool::Delete), 1, "the last one before it is selected");
        assert_eq!(apply(&mut l, 0, Tool::Add), 1);
        assert_eq!((l.0[1].low, l.0[1].high), (0.0, 1.0));
        for _ in 0..40 {
            apply(&mut l, 0, Tool::Twice);
            apply(&mut l, 0, Tool::Duplicate);
        }
        assert_eq!(l.0.len(), WOBBLE_STEPS);
        for _ in 0..40 {
            apply(&mut l, 0, Tool::Delete);
        }
        assert_eq!(l.0.len(), 1, "one always stays");
        assert_eq!(apply(&mut Wobble(Vec::new()), 3, Tool::Add), 0, "an empty lane is no trouble");
    }

    #[test]
    fn a_drag_takes_the_nearer_end_of_the_wobble() {
        let step = lane(&["1/4"]).0[0];
        assert_eq!((edge_at(&step, 0.0), edge_at(&step, 1.0), edge_at(&step, 0.7)), (Edge::Low, Edge::High, Edge::High));
        let flat = WobbleStep { low: 0.5, high: 0.5, ..step };
        assert_eq!((edge_at(&flat, 0.2), edge_at(&flat, 0.8)), (Edge::Low, Edge::High), "ends that lie on each other can be parted");
    }

    #[test]
    fn every_pattern_is_whole_bars_and_already_in_order() {
        for (i, (name, steps)) in PATTERNS.iter().enumerate() {
            let lane = pattern(i).unwrap();
            assert_eq!(lane.0.len(), steps.len());
            assert!((total_beats(&lane.0) / 4.0).fract().abs() < 1e-9, "{name}");
            let mut patch = bass_engine::Patch::init();
            patch.wobble = lane.clone();
            patch.sanitize();
            assert_eq!(patch.wobble, lane, "{name}");
            for (length, rate, ..) in *steps {
                assert!(RATE_LABELS.contains(length) && RATE_LABELS.contains(rate), "{name}");
            }
        }
        assert_eq!(pattern(99), None);
    }

    #[test]
    fn the_playhead_counts_the_wobbles_it_has_seen() {
        let mut f = Follower::default();
        for i in 0..=30 {
            f.follow(0, (i as f32 * 0.1).fract(), 0.5);
        }
        assert!((f.beats - 1.5).abs() < 1e-3, "{}", f.beats);
        f.follow(1, 0.2, 0.25);
        assert!((f.beats - 0.05).abs() < 1e-6, "a new step starts at its start");
    }
}
