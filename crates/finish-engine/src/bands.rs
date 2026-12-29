//! Three bands, each held down where it is loud and lifted up where it is quiet, so that what lies in them
//! is heard without turning up what is loud already. The gains look a little ahead; they move slowly, so
//! they bend no wave.

use crate::glide::{Fade, Glide, Slope};
use crate::params::*;
use crate::split::Split;
use crate::{flush, gain, Frame, Late, GRID};
use dsp_kit::smooth::coef;

/// Seconds the gains look ahead.
const AHEAD: f64 = 0.002;
/// Seconds over which the level of a band is taken, low to high: a low wave is long.
const LISTEN: [f64; 3] = [0.010, 0.005, 0.005];
/// How much longer or shorter each band's release is.
const PACE: [f64; 3] = [2.0, 1.0, 0.5];
/// Around both levels the work begins over this many dB.
const KNEE: f64 = 6.0;
/// Lifting takes away this much of the distance to its level.
const SHARE: f64 = 2.0 / 3.0;
/// Between these levels (dB) the lifting fades out: under them lie tails and noise.
const FLOOR: (f64, f64) = (-60.0, -50.0);

/// `x` over nothing, begun gradually.
fn knee(x: f64) -> f64 {
    let half = 0.5 * KNEE;
    if x <= -half {
        0.0
    } else if x >= half {
        x
    } else {
        (x + half).powi(2) / (2.0 * KNEE)
    }
}

/// How many dB a band at this level (RMS, dB) is held down, and how many it is lifted, before Amount.
pub fn work(s: &Settings, band: usize, level: f64) -> (f64, f64) {
    let held = knee(level - s.get(HOLD_AT[band])) * (1.0 - 1.0 / s.get(HOLD_RATIO));
    let lift = (knee(s.get(LIFT_AT[band]) - level) * SHARE).min(s.get(LIFT[band]));
    (held, lift * ((level - FLOOR.0) / (FLOOR.1 - FLOOR.0)).clamp(0.0, 1.0))
}

struct Band {
    index: usize,
    /// Mean power of both sides, and how fast it follows.
    power: f64,
    listen: f64,
    /// What it is lifted (over 0) or held down, dB.
    moved: f64,
    level: Glide,
    width: Glide,
    /// All of its gain, as an amplitude.
    gain: Slope,
}

impl Band {
    fn new(index: usize, sample_rate: f64) -> Self {
        let still = Glide::new(0.0, sample_rate);
        Self { index, power: 0.0, listen: coef(LISTEN[index], sample_rate), moved: 0.0, level: still, width: still, gain: Slope::new(1.0) }
    }

    fn start(&mut self, s: &Settings) {
        (self.power, self.moved) = (0.0, 0.0);
        self.level.snap(s.get(BAND_GAIN[self.index]));
        self.width.snap(s.get(WIDTH[self.index]));
        self.gain = Slope::new(gain(self.level.now()));
    }

    fn heard(&self) -> f64 {
        10.0 * self.power.max(1e-20).log10()
    }

    /// `down` and `back`: how much of the way the gain goes in one grid.
    fn tick(&mut self, s: &Settings, down: f64, back: f64) {
        self.level.tick(s.get(BAND_GAIN[self.index]));
        self.width.tick(s.get(WIDTH[self.index]));
        let (held, lift) = work(s, self.index, self.heard());
        let to = s.get(AMOUNT) * (lift - held);
        self.moved += (to - self.moved) * if to < self.moved { down } else { back };
        flush(&mut self.power);
        flush(&mut self.moved);
        self.gain.go(gain(self.moved + self.level.now()));
    }

    #[inline]
    fn listen(&mut self, x: Frame) {
        self.power += (0.5 * (x[0] * x[0] + x[1] * x[1]) - self.power) * self.listen;
    }

    #[inline]
    fn shape(&self, x: Frame, i: usize) -> Frame {
        let (g, w) = (self.gain.at(i), self.width.at(i));
        let (mid, side) = (0.5 * (x[0] + x[1]), 0.5 * w * (x[0] - x[1]));
        [g * (mid + side), g * (mid - side)]
    }
}

pub struct Bands {
    sample_rate: f64,
    fade: Fade,
    split: Split,
    bands: [Band; 3],
    /// The sound and its bands, waiting for the gains.
    dry: Late<Frame>,
    parts: Late<[Frame; 3]>,
}

impl Bands {
    pub fn new(sample_rate: f64) -> Self {
        let late = (AHEAD * sample_rate).round() as usize;
        Self {
            sample_rate,
            // The filters settle meanwhile.
            fade: Fade::new(3 * late, sample_rate),
            split: Split::new(sample_rate),
            bands: std::array::from_fn(|i| Band::new(i, sample_rate)),
            dry: Late::new(late),
            parts: Late::new(late),
        }
    }

    pub fn latency(&self) -> usize {
        self.dry.len()
    }

    /// What each band is lifted (over 0) or held down now, and its level, dB.
    pub fn meters(&self) -> ([f64; 3], [f64; 3]) {
        if self.fade.awake() {
            (self.bands.each_ref().map(|b| b.moved), self.bands.each_ref().map(Band::heard))
        } else {
            ([0.0; 3], [-200.0; 3])
        }
    }

    fn start(&mut self, s: &Settings) {
        self.split.start(s);
        self.bands.iter_mut().for_each(|b| b.start(s));
        self.parts.clear();
    }

    pub fn snap(&mut self, s: &Settings) {
        self.start(s);
        self.dry.clear();
        self.fade.snap(s.on(BANDS_ON));
    }

    pub fn tick(&mut self, s: &Settings) {
        if self.fade.tick(s.on(BANDS_ON)) {
            self.start(s);
        }
        if self.fade.awake() {
            self.split.tick(s);
            let grid = self.sample_rate / GRID as f64;
            let down = coef(0.001 * s.get(ATTACK), grid);
            for (band, pace) in self.bands.iter_mut().zip(PACE) {
                band.tick(s, down, coef(0.001 * pace * s.get(BAND_RELEASE), grid));
            }
        }
    }

    pub fn run(&mut self, x: &mut [Frame], at: usize) {
        if !self.fade.awake() {
            x.iter_mut().for_each(|x| *x = self.dry.next(*x));
            return;
        }
        for (i, x) in x.iter_mut().enumerate() {
            let i = at + i;
            let parts = self.split.step(*x, i);
            self.bands.iter_mut().zip(parts).for_each(|(b, x)| b.listen(x));
            let (dry, parts) = (self.dry.next(*x), self.parts.next(parts));
            let mut sum = [0.0; 2];
            for (band, part) in self.bands.iter().zip(parts) {
                let y = band.shape(part, i);
                (0..2).for_each(|ch| sum[ch] += y[ch]);
            }
            let much = self.fade.at(i);
            *x = std::array::from_fn(|ch| if much == 1.0 { sum[ch] } else { dry[ch] + much * (sum[ch] - dry[ch]) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loud_is_held_quiet_is_lifted_and_silence_is_left_alone() {
        let s = Settings::default().with(LIFT[1], 12.0);
        // 10 dB over at 2.5 to 1.
        assert!((work(&s, 1, -8.0).0 - 6.0).abs() < 1e-9 && work(&s, 1, -8.0).1 == 0.0);
        assert!((work(&s, 1, -48.0).1 - 8.0).abs() < 1e-9 && work(&s, 1, -48.0).0 == 0.0);
        assert_eq!(work(&s, 1, -27.0), (0.0, 0.0));
        assert_eq!((work(&s, 1, -60.0).1, work(&s, 1, -90.0).1), (0.0, 0.0));
        assert_eq!(work(&s.with(LIFT[1], 5.0), 1, -48.0).1, 5.0, "no more than it may");
    }
}
