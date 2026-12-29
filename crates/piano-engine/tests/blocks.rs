//! What comes out must not depend on how the host cuts the time into blocks, nor on the run.

mod common;
use common::*;
use piano_engine::params::{COUNT, PEDAL, TABLE};
use piano_engine::render::engine;
use piano_engine::{factory_patches, Expression, Patch, Who};

/// A little performance with everything in it, in blocks of the sizes given, over and over.
fn perform(patch: &Patch, sizes: &[usize]) -> [Vec<f32>; 2] {
    let mut e = engine(patch, SR);
    let mut out = [Vec::new(), Vec::new()];
    let mut sizes = sizes.iter().cycle();
    for step in 0..9 {
        match step {
            0 => e.note_on(note(45), 0.9),
            1 => e.note_on(note(52), 0.6),
            2 => e.set_value(PEDAL, 0.8),
            3 => off(&mut e, 45),
            4 => e.express(Who::key(52), Expression::Tuning(0.7)),
            5 => e.note_on(note(52), 1.0),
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

#[test]
fn every_sound_is_the_same_in_blocks_of_any_size_and_from_run_to_run() {
    for patch in factory_patches() {
        let whole = perform(&patch, &[1 << 20]);
        assert!(peak(&whole[0]) > 0.01, "{} sounds", patch.name);
        for sizes in [&[1 << 20][..], &[64], &[1, 2, 3, 500], &[17, 256, 31]] {
            assert!(perform(&patch, sizes) == whole, "{} in blocks of {sizes:?}", patch.name);
        }
    }
}

#[test]
fn whatever_the_parameters_are_the_output_is_finite_and_bounded_at_any_rate() {
    let mut seed = 7u32;
    let mut die = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    for round in 0..25 {
        let (mut one, mut two) = (Patch::init(), Patch::init());
        for i in 0..COUNT {
            (one.values[i], two.values[i]) = (TABLE[i].spec.from_normalized(die()), TABLE[i].spec.from_normalized(die()));
        }
        one = one.with("volume", 0.0);
        two = two.with("volume", 0.0);
        let mut e = engine(&one, [8000.0, 44_100.0, 48_000.0, 96_000.0, 192_000.0][round % 5]);
        for step in 0..8u8 {
            // Beyond both ends of a real keyboard too, and the same key again and again.
            e.note_on(note([0, 21, 60, 60, 60, 100, 119, 127][usize::from(step)]), 1.0);
            if step == 4 {
                e.set_values(&two.values);
                e.pitch_bend(1.0);
            }
            let [l, r] = run(&mut e, 3000);
            let top = peak(&l).max(peak(&r));
            assert!(l.iter().chain(&r).all(|x| x.is_finite()) && top < 12.0, "round {round}, step {step}: {top}");
        }
    }
}
