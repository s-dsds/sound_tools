//! The first moments of a space: a crowd of single reflections, uneven like those of real walls.
//!
//! First the sound is smeared over some milliseconds by a few allpasses, which leave its colour alone.
//! Then a list of reflections repeats that, in either direction, each a little further away. There is no
//! long feedback in it, so nothing can ring, and as every reflection is a whole row of samples times a
//! number, dozens cost next to nothing. The longer the way, the more walls a reflection has met, and
//! each wall keeps some of the highs: later ones are read from a darker copy.

use crate::grid::{Past, Ramp, GRID};

/// Allpasses that smear, and how strongly.
const SMEARS: usize = 4;
const SMEAR: f32 = 0.6;
/// Reflections per side.
const TAPS: usize = 36;
/// Copies of the sound that have met more and more walls.
const SHADES: usize = 4;

#[derive(Clone, Copy, Default)]
struct Tap {
    /// Frames.
    at: usize,
    gain: f32,
    /// Which side it listens to.
    side: usize,
}
type Taps = [[Tap; TAPS]; 2];

/// How the reflections of a space lie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Layout {
    /// Milliseconds from the first to the last, and before the first.
    pub span: f64,
    pub gap: f64,
    /// Seconds in which they lose 60 dB.
    pub decay: f64,
}

/// A small random source: which reflections there are is part of the instrument, so they are always
/// the same ones.
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / f64::from(u32::MAX)
    }
}

/// A reflection somewhere in every slot of time, weaker as time goes by.
fn taps(seed: u32, l: &Layout, sr: f64) -> Taps {
    std::array::from_fn(|side| {
        let dice = &mut Dice(seed.wrapping_mul(2 * side as u32 + 1) | 1);
        let mut taps = [Tap::default(); TAPS];
        // As many up as down, or the lows would add up to a hump or a hole.
        let mut signs: [f64; TAPS] = std::array::from_fn(|i| if i % 2 == 0 { 1.0 } else { -1.0 });
        for i in (1..TAPS).rev() {
            signs.swap(i, (dice.roll() * i as f64) as usize);
        }
        let mut power = 0.0;
        for (i, tap) in taps.iter_mut().enumerate() {
            // Small ones close together at first, larger and rarer ones later: that is dense at once and
            // still dies away evenly.
            let slot = (i as f64 + 0.9 * dice.roll()) / TAPS as f64;
            let t = l.span * slot.powf(1.4);
            let gain = signs[i] * slot.max(0.02).powf(0.2) * 10f64.powf(-3.0 * t * 1e-3 / l.decay) * (0.75 + 0.5 * dice.roll());
            let other = dice.roll() < 0.35;
            let side = if other { 1 - side } else { side };
            *tap = Tap { at: ((l.gap + t) * 1e-3 * sr).round() as usize, gain: gain as f32, side };
            power += gain * gain;
        }
        let scale = (1.0 / power).sqrt() as f32;
        taps.iter_mut().for_each(|t| t.gain *= scale);
        taps
    })
}

/// Reflections of a stereo sound. Another layout fades in, as sliding every wall at once would whistle.
pub(crate) struct Early {
    sr: f64,
    seed: u32,
    smears: Vec<[(usize, Past); 2]>,
    /// The smeared sound, brighter to darker.
    shades: [[Past; 2]; SHADES],
    dull: [[f32; 2]; SHADES],
    taps: [Taps; 2],
    layout: Layout,
    /// How far the second set of taps has taken over from the first, before and after this step.
    fade: [f64; 2],
}

/// Seconds one layout takes to fade into the next.
const FADE: f64 = 0.03;

impl Early {
    /// `smears`: milliseconds of the allpasses, left; right they are a little longer. `longest`:
    /// milliseconds to the last reflection.
    pub fn new(seed: u32, smears: [f64; SMEARS], longest: f64, sr: f64) -> Self {
        let frames = |ms: f64| (ms * 1e-3 * sr) as usize + GRID;
        let layout = Layout { span: 1.0, gap: 0.0, decay: 1.0 };
        let smear = |ms: f64| {
            let d = ((ms * 1e-3 * sr).round() as usize).max(GRID);
            (d, Past::new(d + GRID))
        };
        Self {
            sr,
            seed,
            smears: smears.iter().enumerate().map(|(i, ms)| [smear(*ms), smear(ms * [1.13, 0.91][i % 2])]).collect(),
            shades: std::array::from_fn(|_| std::array::from_fn(|_| Past::new(frames(longest)))),
            dull: [[0.0; 2]; SHADES],
            taps: [taps(seed, &layout, sr); 2],
            layout,
            fade: [1.0; 2],
        }
    }

    pub fn clear(&mut self) {
        self.smears.iter_mut().flatten().for_each(|(_, past)| past.clear());
        self.shades.iter_mut().flatten().for_each(Past::clear);
        self.dull = [[0.0; 2]; SHADES];
    }

    /// A new step. `fresh`: be there at once. Whether a new layout has begun to fade in; it is only
    /// taken up when the last one is through.
    pub fn steer(&mut self, layout: &Layout, fresh: bool) -> bool {
        self.fade[0] = self.fade[1];
        let through = self.fade[1] >= 1.0;
        let begin = through && self.layout != *layout;
        if begin || fresh {
            self.layout = *layout;
            let to = taps(self.seed, layout, self.sr);
            self.taps = [if fresh { to } else { self.taps[1] }, to];
            self.fade = if fresh { [1.0; 2] } else { [0.0; 2] };
        }
        if !through || begin && !fresh {
            self.fade[1] = (self.fade[0] + GRID as f64 / (FADE * self.sr)).min(1.0);
        }
        begin || fresh
    }

    /// How far the newest layout has faded in, after this step.
    pub fn arrived(&self) -> f64 {
        self.fade[1]
    }

    /// How much of the newest layout is heard at each frame of a step, `at` frames of which are done.
    /// None: all of it.
    #[inline(always)]
    pub fn share(&self, at: usize) -> Option<[f32; GRID]> {
        let line = Ramp::new(self.fade[0], self.fade[1], at);
        let smooth = |x: f64| (x * x * (3.0 - 2.0 * x)) as f32;
        (self.fade[0] < 1.0).then(|| std::array::from_fn(|i| smooth(line.at(i).min(1.0))))
    }

    /// `x` goes in, and comes back smeared, for whatever comes after. `out` gets the reflections added.
    /// `wall` is the pole of the loss of highs at each wall.
    #[inline(always)]
    pub fn run(&mut self, at: usize, n: usize, x: &mut [[f32; GRID]; 2], wall: f32, out: &mut [[f32; GRID]; 2]) {
        for smear in &mut self.smears {
            for ((d, past), x) in smear.iter_mut().zip(x.iter_mut()) {
                let mut held = [0.0f32; GRID];
                held[..n].copy_from_slice(past.row(*d, n));
                for (x, held) in x[..n].iter_mut().zip(&mut held) {
                    let into = *x + *held * SMEAR;
                    *x = *held - into * SMEAR;
                    *held = into;
                }
                past.push(&held[..n]);
            }
        }
        let mut row = *x;
        for (shade, dull) in self.shades.iter_mut().zip(&mut self.dull) {
            for ((shade, dull), row) in shade.iter_mut().zip(dull).zip(&mut row) {
                for v in &mut row[..n] {
                    *dull += (*v - *dull) * wall;
                    *v = *dull;
                }
                shade.push(&row[..n]);
            }
        }
        let share = self.share(at);
        for (side, out) in out.iter_mut().enumerate() {
            let gather = |taps: &[Tap; TAPS]| {
                let mut sum = [0.0f32; GRID];
                for (i, tap) in taps.iter().enumerate() {
                    let row = self.shades[i * SHADES / TAPS][tap.side].row(tap.at + n, n);
                    sum[..n].iter_mut().zip(row).for_each(|(to, x)| *to += x * tap.gain);
                }
                sum
            };
            let mut sum = gather(&self.taps[1][side]);
            if let Some(share) = &share {
                let was = gather(&self.taps[0][side]);
                sum.iter_mut().zip(&was).zip(share).for_each(|((to, was), s)| *to = was + (*to - was) * s);
            }
            out[..n].iter_mut().zip(&sum).for_each(|(o, s)| *o += s);
        }
    }

    pub fn flush(&mut self) {
        for v in self.dull.iter_mut().flatten() {
            if !(v.abs() > 1e-15) {
                *v = 0.0;
            }
        }
    }
}
