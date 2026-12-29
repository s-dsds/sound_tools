//! A few bursts of noise close together, not quite at the same moments left and right.

use super::shape::{steep_cut, through, Cut, Env, Noise, Sides, Tone};
use super::{firm, ms, specs::clap::*, Desk, Life};
use crate::voice::Strike;
use crate::SOUND_PARAMS;

const MOST: usize = 6;

pub(super) struct Clap {
    noise: Noise,
    /// When each clap comes, in frames, left and right.
    times: [[u32; MOST]; 2],
    hands: usize,
    next: [usize; 2],
    env: [Env; 2],
    short: Env,
    long: Env,
    frame: u32,
    tones: [Tone; 4],
    sides: Sides,
    width: f32,
    level: f32,
}

pub(super) fn start(desk: &mut Desk, v: &[f32; SOUND_PARAMS], strike: &Strike, life: &Life) -> Clap {
    let sr = desk.sample_rate;
    for sum in &mut desk.sum {
        sum.start(v[FINISH]);
    }
    let mut rng = life.rng;
    let hands = (v[HANDS] as usize).clamp(1, MOST);
    let mut times = [[0; MOST]; 2];
    for k in 1..hands {
        // Each a little later than the one before it was.
        let place = ms(v[SPREAD]) * (k as f64 * 0.88 + 0.05 * (k * k) as f64);
        for side in &mut times {
            side[k] = ((place + 0.0015 * f64::from(rng.noise() * v[WIDTH].min(0.5) * 2.0)).max(0.0) * sr) as u32;
        }
    }
    let [cut, steeper] = steep_cut(f64::from(v[LOW_CUT]) * strike.pitch, sr);
    let bright = 12.0 * (v[TONE] - 0.5) - 5.0 * (1.0 - firm(strike, 0.0));
    Clap {
        noise: Noise::new(&mut rng, sr),
        times,
        hands,
        next: [0; 2],
        env: [Env::default(); 2],
        short: Env::new(0.0002, 0.0, 0.0035, sr),
        long: Env::new(0.0002, 0.004, ms(v[DECAY]), sr),
        frame: 0,
        tones: [cut, steeper, Tone::new(Cut::Low(0.7), 8000.0 * strike.pitch, sr), Tone::new(Cut::Shelf(bright), 3500.0, sr)],
        sides: Sides::new(sr),
        width: v[WIDTH],
        level: 0.5,
    }
}

impl Clap {
    #[inline]
    pub fn next(&mut self, desk: &mut Desk) -> [f32; 2] {
        let [m, s] = self.noise.next();
        let [m, s] = through(&mut self.tones, [m, s * self.width]).map(|x| x * self.level);
        let mut out = [m + s, m - s];
        for (c, out) in out.iter_mut().enumerate() {
            let k = self.next[c];
            if k < self.hands && self.frame >= self.times[c][k] {
                self.env[c] = if k + 1 == self.hands { self.long } else { self.short };
                self.next[c] = k + 1;
            }
            *out *= self.env[c].next();
        }
        self.frame += 1;
        let [l, r] = desk.both(out);
        self.sides.narrow(l, r)
    }

    pub fn most(&mut self) -> f32 {
        self.tones.iter_mut().for_each(Tone::flush);
        self.sides.flush();
        if self.next.iter().any(|k| *k < self.hands) {
            return 1.0;
        }
        4.0 * self.level * self.env[0].most().max(self.env[1].most())
    }
}
