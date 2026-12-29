//! The sine all operators are made of, written so that the compiler does four at a time.

/// `sin(2 pi t)` for `t` in turns, wrong by less than 2e-7. `|t|` must stay under a few thousand turns.
#[inline(always)]
pub fn sine(t: f32) -> f32 {
    // Added and taken away again, it rounds to the nearest whole number.
    const ROUND: f32 = 12_582_912.0;
    // Fitted here to the quarter wave, by least squares weighted toward the largest error: 3.4e-9.
    const C: [f32; 5] = [6.283_185_2, -41.341_656, 81.601, -76.549_78, 39.536_707];
    let t = t - ((t + ROUND) - ROUND);
    let y = 0.25 - (t.abs() - 0.25).abs();
    let z = y * y;
    (y * (C[0] + z * (C[1] + z * (C[2] + z * (C[3] + z * C[4]))))).copysign(t)
}

/// Writes the turns of a phase that moves on by `step` with every sample, and by `grow` more each time.
/// Gives the phase and the step after the last one.
#[inline]
pub fn run(out: &mut [f32], phase: u32, step: u32, grow: u32) -> (u32, u32) {
    // Eight at a time: each is so many steps behind the one eight before it.
    const LANES: usize = 8;
    let after = |n: u32| {
        let pairs = if n == 0 { 0 } else { n * (n - 1) / 2 };
        phase.wrapping_add(step.wrapping_mul(n)).wrapping_add(grow.wrapping_mul(pairs))
    };
    let mut at: [u32; LANES] = std::array::from_fn(|k| after(k as u32));
    let mut by: [u32; LANES] =
        std::array::from_fn(|k| step.wrapping_add(grow.wrapping_mul(k as u32)).wrapping_mul(8).wrapping_add(grow.wrapping_mul(28)));
    let more = grow.wrapping_mul(64);
    let n = out.len() as u32;
    let mut chunks = out.chunks_exact_mut(LANES);
    for chunk in &mut chunks {
        for k in 0..LANES {
            chunk[k] = turns(at[k]);
            at[k] = at[k].wrapping_add(by[k]);
            by[k] = by[k].wrapping_add(more);
        }
    }
    chunks.into_remainder().iter_mut().zip(at).for_each(|(t, at)| *t = turns(at));
    (after(n), step.wrapping_add(grow.wrapping_mul(n)))
}

/// A phase counter, a whole turn of which is all 32 bits, in turns from -0.5 to 0.5.
#[inline(always)]
pub fn turns(phase: u32) -> f32 {
    const TURN: f32 = 1.0 / 4_294_967_296.0;
    phase as i32 as f32 * TURN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_is_the_same_step_by_step_and_all_at_once() {
        let (mut p, mut step, grow) = (0xfff0_1234u32, 0x0123_4567u32, 0xffff_ff01u32);
        let mut whole = [0.0; 31];
        let end = run(&mut whole, p, step, grow);
        for t in whole {
            assert_eq!(t, turns(p));
            p = p.wrapping_add(step);
            step = step.wrapping_add(grow);
        }
        assert_eq!(end, (p, step));
        assert_eq!(run(&mut [], 5, 6, 7), (5, 6));
    }

    #[test]
    fn it_is_a_sine_to_over_120_db() {
        let mut worst = 0.0f64;
        for i in -40_000..40_000 {
            let t = i as f32 / 9973.0;
            // Four turns away the number itself is coarser; near nothing only the curve counts.
            let least = if t.abs() < 0.5 { 2.5e-7 } else { 2e-6 };
            let off = (f64::from(sine(t)) - (std::f64::consts::TAU * f64::from(t)).sin()).abs();
            assert!(off < least, "{t}: {off}");
            worst = worst.max(if t.abs() < 0.5 { off } else { 0.0 });
        }
        println!("furthest off within a turn: {worst:e}");
        assert_eq!(sine(0.0), 0.0);
        assert_eq!(turns(1 << 30), 0.25);
        assert_eq!(turns(3 << 30), -0.25);
    }
}
