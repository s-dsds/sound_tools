//! What comes out must not depend on how the host cuts the time into blocks.

mod common;
use common::*;
use raver_engine::render::engine;
use raver_engine::{factory_patches, Expression, Patch, Who};

/// A little performance with everything in it, in blocks of the sizes given, over and over.
fn perform(patch: &Patch, sizes: &[usize]) -> [Vec<f32>; 2] {
    let mut e = engine(patch, SR);
    let mut out = [Vec::new(), Vec::new()];
    let mut sizes = sizes.iter().cycle();
    let cutoff = raver_engine::params::CUTOFF;
    e.transport(133.0, Some(0.0));
    for step in 0..9 {
        match step {
            0 => e.note_on(note(45), 0.9),
            1 => e.note_on(note(52), 0.6),
            2 => e.set_value(cutoff, 700.0),
            3 => off(&mut e, 45),
            4 => e.express(Who::key(52), Expression::Tuning(0.7)),
            5 => e.note_on(note(57), 1.0),
            6 => e.pitch_bend(0.4),
            7 => e.all_notes_off(),
            _ => {}
        }
        // Odd lengths, so that events never fall on a boundary of the engine's own.
        let mut left = 1777 + 311 * step;
        while left > 0 {
            let n = left.min(*sizes.next().unwrap());
            let [l, r] = run(&mut e, n);
            out[0].extend(l);
            out[1].extend(r);
            left -= n;
        }
    }
    out
}

/// The largest difference between two sounds.
fn furthest(a: &[Vec<f32>; 2], b: &[Vec<f32>; 2]) -> f32 {
    assert_eq!((a[0].len(), a[1].len()), (b[0].len(), b[1].len()));
    a.iter().flatten().zip(b.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

#[test]
fn every_sound_is_the_same_in_blocks_of_any_size() {
    for patch in factory_patches() {
        let whole = perform(&patch, &[1 << 20]);
        assert!(peak(&whole[0]) > 0.01, "{} sounds", patch.name);
        for sizes in [&[64][..], &[1, 2, 3, 500], &[17, 256, 31]] {
            // Straight pieces of a wave begin where a block does, so the last bit may be rounded
            // another way. More than that would be a difference.
            let far = furthest(&perform(&patch, sizes), &whole);
            assert!(far < 5e-6, "{} in blocks of {sizes:?}: {far}", patch.name);
        }
    }
}

#[test]
fn a_kick_is_the_same_kick_wherever_it_falls() {
    let patch = factory_patches().into_iter().find(|p| p.group == "Kicks").unwrap();
    let at = |frame: usize| {
        let mut e = engine(&patch, SR);
        run(&mut e, frame);
        e.note_on(note(33), 1.0);
        run(&mut e, 9600)
    };
    let first = at(0);
    for frame in [3, 16, 1001] {
        let far = furthest(&first, &at(frame));
        assert!(far < 1e-6, "at frame {frame}: {far}");
    }
}
