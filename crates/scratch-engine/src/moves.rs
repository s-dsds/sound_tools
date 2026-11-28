//! Scratch moves: the editable definition and the tables the audio thread reads.

use crate::curve::{Curve, Point, Shape};
use serde::{Deserialize, Serialize};

/// What holding and releasing the key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum KeyMode {
    /// Plays once from start to end, whatever the key does.
    OneShot,
    /// Repeats while the key is held; on release the current cycle is finished.
    #[default]
    Loop,
    /// Repeats while the key is held; stops the moment the key is released.
    Gate,
}

/// A scratch move as the user edits it.
///
/// Two lanes over the same timeline: where the record is, and how open the fader is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoveDef {
    pub name: String,
    /// Duration in beats at Speed 100%.
    pub length_beats: f32,
    /// How much audio (in milliseconds) a motion value of 1.0 travels at Depth 100%.
    pub stroke_ms: f32,
    /// Record displacement, -1..=1 (positive is forward), in units of `stroke_ms`.
    pub motion: Curve,
    /// Fader opening, 0 (closed) ..= 1 (open).
    pub fader: Curve,
    #[serde(default)]
    pub mode: KeyMode,
    /// Jump to the selected cue when the move starts, so it always scratches the same sound.
    #[serde(default = "yes")]
    pub from_cue: bool,
}

fn yes() -> bool {
    true
}

impl MoveDef {
    pub const MIN_BEATS: f32 = 1.0 / 16.0;
    pub const MAX_BEATS: f32 = 16.0;
    pub const MAX_STROKE_MS: f32 = 4000.0;

    /// Clamps every field to a usable range. Call after loading or editing.
    pub fn sanitize(&mut self) {
        let fix = |v: f32, lo: f32, hi: f32, default: f32| if v.is_finite() { v.clamp(lo, hi) } else { default };
        self.length_beats = fix(self.length_beats, Self::MIN_BEATS, Self::MAX_BEATS, 1.0);
        self.stroke_ms = fix(self.stroke_ms, 1.0, Self::MAX_STROKE_MS, 150.0);
        self.motion.normalize();
        self.fader.normalize();
        for p in &mut self.motion.points {
            p.y = p.y.clamp(-1.0, 1.0);
        }
        for p in &mut self.fader.points {
            p.y = p.y.clamp(0.0, 1.0);
        }
    }

    pub fn compile(&self) -> CompiledMove {
        let mut def = self.clone();
        def.sanitize();
        let n = ((def.length_beats * 2048.0) as usize).clamp(1024, 32_768) + 1;
        let motion = def.motion.render(n);
        let fader = if def.fader.points.is_empty() { vec![1.0; n] } else { def.fader.render(n) };
        CompiledMove {
            net: motion[n - 1] - motion[0],
            motion,
            fader,
            length_beats: def.length_beats,
            stroke_s: def.stroke_ms / 1000.0,
            mode: def.mode,
            from_cue: def.from_cue,
        }
    }
}

/// Lookup tables for one move. Built off the audio thread.
pub struct CompiledMove {
    motion: Vec<f32>,
    fader: Vec<f32>,
    /// Displacement left over after one full cycle (end minus start), in stroke units.
    pub net: f32,
    pub length_beats: f32,
    pub stroke_s: f32,
    pub mode: KeyMode,
    pub from_cue: bool,
}

impl CompiledMove {
    /// Record displacement at `phase` (0..=1), in stroke units.
    #[inline]
    pub fn motion_at(&self, phase: f64) -> f32 {
        lookup(&self.motion, phase)
    }

    /// Fader opening at `phase` (0..=1).
    #[inline]
    pub fn fader_at(&self, phase: f64) -> f32 {
        lookup(&self.fader, phase)
    }
}

#[inline]
fn lookup(table: &[f32], phase: f64) -> f32 {
    let last = table.len() - 1;
    let x = phase.clamp(0.0, 1.0) * last as f64;
    let i = (x as usize).min(last - 1);
    let f = (x - i as f64) as f32;
    table[i] + (table[i + 1] - table[i]) * f
}

fn curve(points: &[(f32, f32, Shape)]) -> Curve {
    Curve::new(points.iter().map(|&(x, y, s)| Point::new(x, y, s)).collect())
}

/// Fader lane that is open except for short closures centred on each of `clicks`.
fn clicks(clicks: &[f32], width: f32) -> Curve {
    let mut pts = vec![(0.0, 1.0, Shape::Hold)];
    for &c in clicks {
        pts.push((c - width / 2.0, 0.0, Shape::Hold));
        pts.push((c + width / 2.0, 1.0, Shape::Hold));
    }
    curve(&pts)
}

/// Fader lane made of `(start, end)` open windows; closed everywhere else.
fn gates(windows: &[(f32, f32)]) -> Curve {
    let mut pts = vec![(0.0, 0.0, Shape::Hold)];
    for &(a, b) in windows {
        pts.push((a, 1.0, Shape::Hold));
        pts.push((b, 0.0, Shape::Hold));
    }
    curve(&pts)
}

/// The starter library.
pub fn factory_moves() -> Vec<MoveDef> {
    use Shape::{Hold, Linear, Smooth};
    let there_and_back = || curve(&[(0.0, 0.0, Smooth), (0.5, 1.0, Smooth), (1.0, 0.0, Smooth)]);
    let open = || Curve::constant(1.0);
    let mv = |name: &str, length_beats: f32, stroke_ms: f32, motion: Curve, fader: Curve| MoveDef {
        name: name.to_owned(),
        length_beats,
        stroke_ms,
        motion,
        fader,
        mode: KeyMode::Loop,
        from_cue: true,
    };
    vec![
        mv("Baby", 1.0, 170.0, there_and_back(), open()),
        mv(
            "Forward",
            1.0,
            280.0,
            curve(&[(0.0, 0.0, Linear), (0.5, 1.0, Smooth), (1.0, 0.0, Smooth)]),
            curve(&[(0.0, 1.0, Hold), (0.5, 0.0, Hold)]),
        ),
        mv(
            "Chirp",
            1.0,
            170.0,
            there_and_back(),
            curve(&[(0.0, 1.0, Hold), (0.3, 0.0, Hold), (0.7, 1.0, Hold)]),
        ),
        mv(
            "Transform",
            2.0,
            320.0,
            there_and_back(),
            gates(&(0..8).map(|k| (k as f32 / 8.0, k as f32 / 8.0 + 0.07)).collect::<Vec<_>>()),
        ),
        mv("Flare 1", 1.0, 200.0, there_and_back(), clicks(&[0.25, 0.75], 0.07)),
        mv(
            "Flare 2",
            1.0,
            220.0,
            there_and_back(),
            clicks(&[1.0 / 6.0, 2.0 / 6.0, 4.0 / 6.0, 5.0 / 6.0], 0.06),
        ),
        mv(
            "Tear",
            1.0,
            200.0,
            curve(&[
                (0.0, 0.0, Smooth),
                (0.2, 0.5, Smooth),
                (0.3, 0.5, Smooth),
                (0.5, 1.0, Smooth),
                (1.0, 0.0, Smooth),
            ]),
            open(),
        ),
        mv("Scribble", 0.25, 45.0, there_and_back(), open()),
        mv(
            "Stab",
            0.5,
            130.0,
            curve(&[(0.0, 0.0, Linear), (0.3, 1.0, Smooth), (1.0, 0.0, Smooth)]),
            curve(&[(0.0, 1.0, Hold), (0.3, 0.0, Hold)]),
        ),
        mv(
            "Crab",
            1.0,
            220.0,
            there_and_back(),
            gates(&[(0.0, 0.07), (0.125, 0.195), (0.25, 0.32), (0.375, 0.445), (0.55, 1.0)]),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factory_moves_compile_and_stay_in_range() {
        let moves = factory_moves();
        assert!(moves.len() >= 8);
        for def in &moves {
            let c = def.compile();
            assert!(c.net.abs() < 1e-6, "{} should end where it starts", def.name);
            for i in 0..=1000 {
                let phase = i as f64 / 1000.0;
                let m = c.motion_at(phase);
                let f = c.fader_at(phase);
                assert!((-1.0..=1.0).contains(&m), "{}: motion {m}", def.name);
                assert!((0.0..=1.0).contains(&f), "{}: fader {f}", def.name);
            }
        }
    }

    #[test]
    fn sanitize_repairs_bad_values() {
        let mut def = factory_moves().remove(0);
        def.length_beats = f32::NAN;
        def.stroke_ms = -5.0;
        def.motion.points[1].y = 9.0;
        def.fader.points.clear();
        let c = def.compile();
        assert_eq!(c.length_beats, 1.0);
        assert_eq!(c.stroke_s, 0.001);
        assert!(c.motion_at(0.5) <= 1.0);
        assert_eq!(c.fader_at(0.5), 1.0);
    }

    #[test]
    fn definitions_are_serializable() {
        fn assert_serde<T: Serialize + for<'a> Deserialize<'a>>() {}
        assert_serde::<MoveDef>();
    }
}
