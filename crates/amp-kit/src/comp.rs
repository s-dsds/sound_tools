//! One knob of squeeze, with a lamp and a light-sensitive resistor in it: it catches a note at the
//! speed it is told, lets go of half of it quickly, and of the rest in its own time.

use crate::mono::{flush, peak, rate};
use crate::{CompSettings, MAX_BLOCK};
use bass_fx::parts::{clamp, db, guard, out, unit, Lin, Tail};

/// Frames between new gains, counted by the unit itself.
const GRID: usize = 8;
/// Level (dB) of the notes that come out as loud as they went in, whatever the knob: the peaks of
/// a normally played note.
const REFERENCE: f64 = -12.0;
/// Width of the bend around the threshold, dB.
const KNEE: f64 = 12.0;
/// This many dB to go make the lamp twice as quick.
const LAMP: f64 = 2.5;
/// The two halves of letting go, in seconds, for the slowest and the fastest setting.
const QUICK: [f64; 2] = [0.16, 0.045];
const LAZY: [f64; 2] = [1.1, 0.35];

/// Optical compressor.
#[derive(Clone)]
pub struct Comp {
    sr: f64,
    target: CompSettings,
    /// Threshold, slope and make-up at the end of the last block.
    now: Option<[f64; 3]>,
    /// The detector hears less of the lows, so that they do not pump the rest.
    under: f64,
    level: f64,
    /// Gain reduction in dB, the quick and the lazy half.
    held: [f64; 2],
    gain: Lin,
    was: f64,
    left: usize,
    tail: Tail,
}

/// How many dB a note at `level` dB is over the bend, times the slope.
#[inline]
fn reduction(level: f64, threshold: f64, slope: f64) -> f64 {
    let over = level - threshold;
    let bent = if over <= -0.5 * KNEE {
        0.0
    } else if over >= 0.5 * KNEE {
        over
    } else {
        (over + 0.5 * KNEE).powi(2) / (2.0 * KNEE)
    };
    bent * slope
}

impl Comp {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sr: sample_rate.max(8000.0),
            target: CompSettings::default(),
            now: None,
            under: 0.0,
            level: 0.0,
            held: [0.0; 2],
            gain: Lin::STILL,
            was: 1.0,
            left: 0,
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &CompSettings) {
        self.target = *settings;
    }

    /// How much it holds back now, in dB (0 or more): for a meter.
    pub fn reduction(&self) -> f32 {
        (0.5 * (self.held[0] + self.held[1])) as f32
    }

    pub fn process(&mut self, x: &mut [f32]) {
        x.chunks_mut(MAX_BLOCK).for_each(|x| self.block(x));
    }

    fn block(&mut self, x: &mut [f32]) {
        let n = x.len();
        let amount = unit(self.target.amount);
        let threshold = -12.0 - 22.0 * amount;
        // Ratios from 1:1 over 3:1 to 8:1.
        let slope = 1.0 - 1.0 / (1.0 + 7.0 * amount * amount + 2.0 * amount);
        let speed = unit(self.target.speed);
        // The slower it is, the more of each note gets through untouched and needs no make-up.
        let makeup = reduction(REFERENCE, threshold, slope) * (0.67 + 0.29 * speed);
        let to = [threshold, slope, makeup + clamp(self.target.level, -12.0, 12.0)];
        let fresh = self.now.is_none();
        let from = self.now.replace(to).unwrap_or(to);
        let mut glide: [Lin; 3] = std::array::from_fn(|i| Lin::new(from[i], to[i], n));
        if fresh {
            self.was = db(to[2]);
        }
        let step = self.sr / GRID as f64;
        // 45 ms lets the whole pluck through, 0.7 ms next to nothing of it.
        let attack = rate(0.045 * (0.0007f64 / 0.045).powf(speed), step);
        let release = [QUICK, LAZY].map(|[slow, fast]| rate(slow * (fast / slow).powf(speed), step));
        let (cut, fall) = (rate(1.0 / (std::f64::consts::TAU * 90.0), self.sr), rate(0.012, self.sr));
        let input = peak(x);
        for x in x.iter_mut() {
            let v = f64::from(guard(*x));
            self.under += (v - self.under) * cut;
            let heard = (v - 0.65 * self.under).abs();
            self.level = if heard > self.level { heard } else { self.level + (heard - self.level) * fall };
            let [threshold, slope, makeup] = glide.each_mut().map(Lin::next);
            if self.left == 0 {
                self.left = GRID;
                let wanted = reduction(20.0 * self.level.max(1e-6).log10(), threshold, slope);
                for (held, release) in self.held.iter_mut().zip(release) {
                    // A lamp that is hit harder lights up sooner, so big peaks do not get away.
                    let share = if wanted > *held { (attack * (1.0 + (wanted - *held) / LAMP)).min(1.0) } else { release };
                    *held += (wanted - *held) * share;
                }
                let to = db(makeup - 0.5 * (self.held[0] + self.held[1]));
                self.gain = Lin::new(self.was, to, GRID);
                self.was = to;
            }
            self.left -= 1;
            *x = out(v * self.gain.next());
        }
        flush(&mut self.under);
        flush(&mut self.level);
        self.held.iter_mut().for_each(flush);
        self.tail.feed(input.max(peak(x)), n);
    }

    pub fn reset(&mut self) {
        self.now = None;
        (self.under, self.level, self.held, self.left) = (0.0, 0.0, [0.0; 2], 0);
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.05 * self.sr) as usize)
    }
}
