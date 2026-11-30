//! What a move turns into under the current knobs, for drawing next to what was drawn.

use crate::engine::{Controls, WEIGHT_MIN_TIME, WEIGHT_RANGE};
use crate::moves::CompiledMove;

/// Integration steps per output point; plenty for a picture.
const SUBSTEPS: usize = 16;

/// Needle path (stroke units) and fader opening over one pass of a move, at evenly spaced phases.
pub struct Preview {
    pub motion: Vec<f32>,
    pub fader: Vec<f32>,
}

/// Real duration in seconds of one pass of `mv`; infinite if Speed stops it.
pub fn pass_seconds(mv: &CompiledMove, controls: &Controls, bpm: f64) -> f64 {
    let bpm = if bpm.is_finite() { bpm.clamp(20.0, 999.0) } else { 120.0 };
    let speed = f64::from(controls.speed);
    if speed > 0.0 {
        f64::from(mv.length_beats) * 60.0 / (bpm * speed)
    } else {
        f64::INFINITY
    }
}

/// Needle path and fader opening over one pass of `mv` under `controls` at `bpm`, sampled at `n`
/// evenly spaced phases (0..=1 inclusive, `n >= 2`).
pub fn preview(mv: &CompiledMove, controls: &Controls, bpm: f64, n: usize) -> Preview {
    let n = n.max(2);
    let last = (n - 1) as f64;
    let phase = |i: usize| i as f64 / last;
    let depth = f64::from(controls.depth);
    let target = |p: f64| depth * f64::from(mv.motion_at(p));
    let cut = f64::from(controls.cut.clamp(0.0, 1.0));
    let fader = (0..n).map(|i| (1.0 - cut * (1.0 - f64::from(mv.fader_at(phase(i))))) as f32).collect();

    let t = pass_seconds(mv, controls, bpm);
    if !t.is_finite() {
        return Preview { motion: (0..n).map(|i| target(phase(i)) as f32).collect(), fader };
    }
    let dt = t / (last * SUBSTEPS as f64);
    let spring_time = WEIGHT_MIN_TIME * WEIGHT_RANGE.powf(f64::from(controls.weight.clamp(0.0, 1.0)));
    let w = (dt / spring_time).min(0.5);
    let (mut pos, mut vel, mut prev) = (target(0.0), 0.0, target(0.0));
    let mut motion = Vec::with_capacity(n);
    motion.push(pos as f32);
    for i in 1..n {
        for j in 1..=SUBSTEPS {
            let goal = target((i - 1) as f64 / last + j as f64 / (SUBSTEPS as f64 * last));
            vel += w * w * (goal - pos) + 2.0 * w * ((goal - prev) - vel);
            pos += vel;
            prev = goal;
        }
        motion.push(pos as f32);
    }
    Preview { motion, fader }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Engine, Program};
    use crate::moves::{factory_moves, KeyMode};
    use crate::sample::SampleData;
    use std::sync::Arc;

    const N: usize = 200;

    fn compiled(name: &str) -> CompiledMove {
        factory_moves().into_iter().find(|m| m.name == name).unwrap().compile()
    }

    fn controls(depth: f32, cut: f32, weight: f32, speed: f32) -> Controls {
        Controls { depth, cut, weight, speed, ..Controls::default() }
    }

    fn peak(v: &[f32]) -> f32 {
        v.iter().fold(0.0, |m, x| m.max(x.abs()))
    }

    #[test]
    fn neutral_knobs_reproduce_the_drawn_curve() {
        let mv = compiled("Baby");
        let p = preview(&mv, &controls(1.0, 1.0, 0.0, 1.0), 120.0, N);
        assert_eq!((p.motion.len(), p.fader.len()), (N, N));
        for (i, v) in p.motion.iter().enumerate() {
            let want = mv.motion_at(i as f64 / (N - 1) as f64);
            assert!((v - want).abs() < 0.03, "{i}: {v} vs {want}");
        }
    }

    #[test]
    fn depth_scales_and_mirrors() {
        let mv = compiled("Baby");
        let one = preview(&mv, &controls(1.0, 1.0, 0.0, 1.0), 120.0, N);
        let flipped = preview(&mv, &controls(-1.0, 1.0, 0.0, 1.0), 120.0, N);
        let half = preview(&mv, &controls(0.5, 1.0, 0.0, 1.0), 120.0, N);
        for i in 0..N {
            assert!((flipped.motion[i] + one.motion[i]).abs() < 1e-3);
            assert!((half.motion[i] - 0.5 * one.motion[i]).abs() < 1e-3);
        }
    }

    #[test]
    fn cut_blends_the_fader() {
        let mv = compiled("Transform");
        let none = preview(&mv, &controls(1.0, 0.0, 0.0, 1.0), 120.0, N);
        assert!(none.fader.iter().all(|v| *v == 1.0));
        let full = preview(&mv, &controls(1.0, 1.0, 0.0, 1.0), 120.0, N);
        for (i, v) in full.fader.iter().enumerate() {
            assert_eq!(*v, mv.fader_at(i as f64 / (N - 1) as f64));
        }
        assert!(full.fader.iter().any(|v| *v < 0.01));
        let half = preview(&mv, &controls(1.0, 0.5, 0.0, 1.0), 120.0, N);
        assert!(half.fader.iter().all(|v| *v >= 0.5 - 1e-6));
    }

    #[test]
    fn weight_blunts_a_fast_move() {
        let mv = compiled("Scribble");
        let light = preview(&mv, &controls(1.0, 1.0, 0.0, 4.0), 120.0, N);
        let heavy = preview(&mv, &controls(1.0, 1.0, 1.0, 4.0), 120.0, N);
        assert!(peak(&light.motion) > 0.9, "{}", peak(&light.motion));
        assert!(peak(&heavy.motion) < 0.5 * peak(&light.motion), "{} vs {}", peak(&heavy.motion), peak(&light.motion));
    }

    #[test]
    fn a_stopped_pass_has_no_lag() {
        let mv = compiled("Baby");
        let c = controls(1.0, 1.0, 1.0, 0.0);
        assert!(pass_seconds(&mv, &c, 120.0).is_infinite());
        let p = preview(&mv, &c, f64::NAN, N);
        assert!((p.motion[N / 2] - mv.motion_at(0.5)).abs() < 1e-3);
        assert!((pass_seconds(&mv, &controls(1.0, 1.0, 0.0, 2.0), 120.0) - 0.25).abs() < 1e-9);
    }

    #[test]
    fn matches_the_real_engine() {
        let rate = 48_000.0;
        let data: Vec<f32> = (0..(rate as usize * 6)).map(|i| (std::f64::consts::TAU * 220.0 * i as f64 / rate).sin() as f32).collect();
        let mut def = factory_moves().into_iter().find(|m| m.name == "Tear").unwrap();
        def.mode = KeyMode::OneShot;
        def.from_cue = false;
        let mv = def.compile();
        let stroke = f64::from(mv.stroke_s);
        let c = Controls { weight: 0.9, ..Controls::default() };

        let mut e = Engine::new(rate);
        e.set_program(Arc::new(Program { cues: vec![3.0], moves: vec![def.compile()], ..Program::default() }));
        e.set_sample(Some(Arc::new(SampleData::new(vec![data], rate))));
        e.controls = c;
        e.reset();
        e.note_on(60);
        let start = e.telemetry().position;
        let want = preview(&mv, &c, 120.0, 401);
        let (mut left, mut right) = ([0.0f32; 32], [0.0f32; 32]);
        let mut worst = 0.0f64;
        let mut checked = 0;
        while e.telemetry().active_move.is_some() {
            e.process(&mut left, &mut right, 120.0);
            let t = e.telemetry();
            if t.active_move.is_none() {
                break;
            }
            let at = want_at(&want.motion, f64::from(t.phase));
            worst = worst.max(((t.position - start) / stroke - at).abs());
            checked += 1;
        }
        assert!(checked > 100);
        assert!(worst < 0.02, "worst deviation {worst} strokes");
        // The tolerance is tight enough that ignoring Weight would fail it.
        let rigid = preview(&mv, &Controls { weight: 0.0, ..c }, 120.0, 401);
        let gap = want.motion.iter().zip(&rigid.motion).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(gap > 0.05, "{gap}");
    }

    fn want_at(table: &[f32], phase: f64) -> f64 {
        let x = phase.clamp(0.0, 1.0) * (table.len() - 1) as f64;
        let i = (x as usize).min(table.len() - 2);
        let f = x - i as f64;
        f64::from(table[i]) + (f64::from(table[i + 1]) - f64::from(table[i])) * f
    }
}
