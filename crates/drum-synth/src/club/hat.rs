//! Noise on both sides and two dozen sines that belong to no note, with nothing below.

use super::shape::{steep_cut, through, Cut, Env, Noise, Partials, Tone};
use super::{firm, ms, specs::hat::*, Desk, Life};
use crate::voice::Strike;
use crate::SOUND_PARAMS;

pub(super) struct Hat {
    noise: Noise,
    metal: Partials,
    /// How much of each.
    parts: [f32; 2],
    grains: [Env; 2],
    /// Frames until the second grain; none if it never comes.
    second: Option<u32>,
    tones: [Tone; 4],
    /// Takes out the little that the finish puts under the low cut.
    clean: [Tone; 2],
    width: f32,
    level: f32,
}

pub(super) fn start(desk: &mut Desk, v: &[f32; SOUND_PARAMS], strike: &Strike, life: &Life) -> Hat {
    let sr = desk.sample_rate;
    for sum in &mut desk.sum {
        sum.start(v[FINISH]);
    }
    let mut rng = life.rng;
    let metal = v[METAL];
    let grain = Env::new(ms(v[SOFTEN]), ms(v[HOLD]), ms(v[DECAY]), sr);
    let [cut, steeper] = steep_cut(f64::from(v[LOW_CUT]) * life.pitch, sr);
    // A soft stroke is a darker one.
    let bright = 12.0 * (v[TONE] - 0.5) - 5.0 * (1.0 - firm(strike, 0.0));
    Hat {
        noise: Noise::new(&mut rng, sr),
        metal: Partials::new(0x4a7, 24, [5500.0, 13_000.0], strike.pitch * life.pitch, |_| (60.0, 1.0), &mut rng, sr),
        parts: [(1.0 - metal * metal).max(0.0).sqrt(), metal],
        grains: [grain; 2],
        second: (v[SECOND] > 0.0).then(|| (ms(v[SECOND]) * sr) as u32),
        tones: [
            cut,
            steeper,
            Tone::new(Cut::Bell(3.0, 0.8), 9000.0 * life.pitch, sr),
            Tone::new(Cut::Shelf(-4.5 + bright), 12_000.0, sr),
        ],
        clean: steep_cut(0.4 * f64::from(v[LOW_CUT]), sr),
        width: v[WIDTH],
        level: 0.5,
    }
}

impl Hat {
    #[inline]
    pub fn next(&mut self, desk: &mut Desk) -> [f32; 2] {
        let mut env = self.grains[0].next();
        match &mut self.second {
            Some(0) => env = env.max(0.8 * self.grains[1].next()),
            Some(wait) => *wait -= 1,
            None => {}
        }
        let ([nm, ns], [mm, ms]) = (self.noise.next(), self.metal.next());
        let [a, b] = self.parts;
        let x = [a * nm + b * mm, self.width * (a * ns + b * ms)];
        // The filters come before the envelope: nothing of them is left to ring under the cut.
        let [m, s] = through(&mut self.tones, x).map(|x| x * env * self.level);
        through(&mut self.clean, desk.both([m + s, m - s]))
    }

    pub fn most(&mut self) -> f32 {
        self.tones.iter_mut().chain(&mut self.clean).for_each(Tone::flush);
        let first = self.grains[0].most();
        4.0 * self.level * if self.second.is_some() { first.max(self.grains[1].most()) } else { first }
    }
}
