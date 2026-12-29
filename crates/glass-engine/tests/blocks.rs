//! What comes out must not depend on how the host cuts the time into blocks.

mod common;
use common::*;
use glass_engine::render::engine;
use glass_engine::{factory_patches, Expression, Patch, Who};

/// A little performance with everything in it, in blocks of the sizes given, over and over.
fn perform(patch: &Patch, sizes: &[usize]) -> [Vec<f32>; 2] {
    let mut e = engine(patch, SR);
    let mut out = [Vec::new(), Vec::new()];
    let mut sizes = sizes.iter().cycle();
    let body = glass_engine::params::BODY;
    for step in 0..9 {
        match step {
            0 => e.note_on(note(45), 0.9),
            1 => e.note_on(note(52), 0.6),
            2 => e.set_value(body, 5.0),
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

#[test]
fn every_sound_is_the_same_in_blocks_of_any_size() {
    for patch in factory_patches() {
        let whole = perform(&patch, &[1 << 20]);
        assert!(peak(&whole[0]) > 0.01, "{} sounds", patch.name);
        for sizes in [&[64][..], &[1, 2, 3, 500], &[17, 256, 31]] {
            assert!(perform(&patch, sizes) == whole, "{} in blocks of {sizes:?}", patch.name);
        }
    }
}

#[test]
fn a_note_is_the_same_note_wherever_it_falls() {
    for name in ["Glass Piano", "Glass Pad", "Ballad Glass"] {
        let patch = sound(name);
        let at = |frame: usize| {
            let mut e = engine(&patch, SR);
            run(&mut e, frame);
            e.note_on(note(57), 1.0);
            run(&mut e, 9600)
        };
        let first = at(0);
        for frame in [3, 16, 1001] {
            assert!(at(frame) == first, "{name} at frame {frame}");
        }
    }
}

#[test]
fn whatever_the_parameters_are_the_output_is_finite_and_the_same_in_any_blocks() {
    // Every parameter anywhere in its range, moved again while notes sound.
    let mut seed = 7u32;
    let mut die = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    for round in 0..40 {
        let mut one = Patch::init();
        let mut two = Patch::init();
        for (i, p) in glass_engine::params::TABLE.iter().enumerate() {
            (one.values[i], two.values[i]) = (p.spec.from_normalized(die()), p.spec.from_normalized(die()));
        }
        let rate = [8000.0, 44_100.0, 48_000.0, 96_000.0, 192_000.0][round % 5];
        let play = |size: usize| {
            let mut e = engine(&one, rate);
            let mut out = Vec::new();
            for step in 0..6u8 {
                e.note_on(note(20 + 19 * step), 1.0);
                if step == 2 {
                    e.set_values(&two.values);
                }
                let mut left = 1500;
                while left > 0 {
                    let n = left.min(size);
                    let [l, r] = run(&mut e, n);
                    out.extend(l.into_iter().zip(r));
                    left -= n;
                }
            }
            out
        };
        let whole = play(9999);
        assert!(whole.iter().all(|(l, r)| l.is_finite() && r.is_finite()), "round {round}");
        // Six notes of six operators at 0.2, both copies, turned up by 24 dB and up to 48 for keys far away.
        let top = whole.iter().fold(0.0f32, |m, (l, r)| m.max(l.abs()).max(r.abs()));
        assert!(top < 36.0 * 0.2 * 2.0 * 16.0 * 16.0, "round {round}: {top}");
        assert!(play(37) == whole, "round {round}");
    }
}
