//! Counts what a kick has to do, for clocks say little on a machine that is busy.

use crate::config::Cut;
use crate::params::TAIL_LEVEL;
use crate::presets::factory;
use crate::voice::{Common, State, Voice, Work, TICK};
use crate::{Note, Patch};

/// One hit at G-2 from its key to its end, its key up after 360 ms.
fn hit(patch: &Patch) -> (Work, Vec<f64>) {
    let common = Common { rate: 48_000.0, ratio: 8, bpm: 150.0, wheel: 0.0, cut: Cut::Out };
    let mut voice = Voice::new();
    voice.start(Note { key: 31, channel: 0, id: None }, 1.0, 1, &patch.values, &common);
    let mut out = Vec::new();
    for frame in 0..48_000 {
        if frame % TICK == 0 {
            voice.look(&common);
        }
        if frame == 17_280 && !voice.is_one_shot() {
            voice.release();
        }
        let (mut main, mut tail) = ([0.0; 8], [0.0; 8]);
        voice.render(&common, &mut main, &mut tail);
        out.extend(main);
        if voice.state == State::Idle {
            return (voice.work, out);
        }
    }
    panic!("{} does not end", patch.name);
}

#[test]
fn nothing_runs_that_cannot_be_heard() {
    println!("{:<20} {:>7} of them: punch, click, stages 1 2 3, scream, tail cut, rounded sub", "", "steps");
    for p in factory() {
        let (w, out) = hit(&p.patch);
        let part = |n: usize| 100 * n / w.steps;
        let stages = w.stages.map(part);
        println!(
            "{:<20} {:>7} {:>4} {:>4}   {stages:?} {:>4} {:>4} {:>4} %",
            p.patch.name, w.steps, part(w.punch), part(w.click), part(w.scream), part(w.tail_cut), part(w.rounded_sub)
        );
        assert_eq!(w.steps, out.len());
        if p.patch.values[TAIL_LEVEL] == 0.0 {
            assert_eq!((w.stages, w.scream, w.tail_cut), ([0; 3], 0, 0), "{}", p.patch.name);
        }
    }
}

#[test]
fn a_tail_that_is_not_made_leaves_the_same_sound_as_one_that_is_not_heard() {
    for p in factory().iter().filter(|p| p.patch.values[TAIL_LEVEL] == 0.0) {
        // The least there is: made, and far under the last bit of what comes out.
        let made = p.patch.clone().with("tail_level", 1e-30);
        let ((less, a), (more, b)) = (hit(&p.patch), hit(&made));
        assert!(more.tail_cut > less.tail_cut);
        assert_eq!(a, b, "{}", p.patch.name);
    }
}
