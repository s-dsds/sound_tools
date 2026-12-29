//! Where a hit begins in the key.
//!
//! For every frame there are two numbers: the loudest moment *before* it, over half a wave of the lowest
//! frequency that is listened to, and the loudest from it on, over the few milliseconds of [`LOOK`]. A hit begins
//! at the first frame that reaches a quarter of what follows and lies over all that was before, if what follows
//! is at least twice as loud as what was. All of that is about ratios: a hit begins at the same frame however
//! loud it is, and the threshold only says whether it counts.
//!
//! A steady tone never begins, however low, and neither does the tail of a kick.

use crate::Frame;
use strip_engine::filter::{Coefs, Curve, Kind, Svf, FLAT};

/// Seconds after the beginning of a hit that are heard before it is decided.
pub const LOOK: f64 = 0.002;
/// The part of the peak at which a hit begins, and how loud the time before it may have been.
const BEGINS: f64 = 0.25;
const BEFORE: f64 = 0.5;

/// The largest of the last so many values.
struct Largest {
    /// Frame and value, falling values from the oldest to the newest.
    ring: Box<[(u64, f64)]>,
    mask: usize,
    first: usize,
    count: usize,
}

impl Largest {
    fn new(room: usize) -> Self {
        let size = (room + 2).next_power_of_two();
        Self { ring: vec![(0, 0.0); size].into_boxed_slice(), mask: size - 1, first: 0, count: 0 }
    }

    /// Takes in the value of frame `now`; the largest of the last `span` frames.
    #[inline]
    fn push(&mut self, now: u64, v: f64, span: usize) -> f64 {
        while self.count > 0 && self.ring[(self.first + self.count - 1) & self.mask].1 <= v {
            self.count -= 1;
        }
        while self.count > 0 && self.ring[self.first].0 + span as u64 <= now {
            self.first = (self.first + 1) & self.mask;
            self.count -= 1;
        }
        self.ring[(self.first + self.count) & self.mask] = (now, v);
        self.count += 1;
        self.ring[self.first].1
    }

    fn clear(&mut self) {
        self.count = 0;
    }
}

pub(crate) struct Onset {
    sample_rate: f64,
    /// Takes away what is under the band.
    low: Svf,
    /// A single pole for what is over it: it lets the beginning of a hit through at once.
    high: Frame,
    k: f64,
    /// What `low`, `k` and `before` were made for.
    band: [f64; 2],
    past: Box<[f64]>,
    mask: usize,
    now: u64,
    look: usize,
    /// Frames before a hit that are compared with it.
    before: usize,
    after: Largest,
    earlier: Largest,
}

/// Seconds before a hit that are compared with it: half a wave, so that a low tone has a peak in there.
fn span(low: f64) -> f64 {
    (0.5 / low).clamp(0.005, 0.025)
}

impl Onset {
    pub fn new(sample_rate: f64) -> Self {
        let look = ((LOOK * sample_rate).round() as usize).max(2);
        let size = (look + 1).next_power_of_two();
        let longest = (span(1.0) * sample_rate) as usize + 1;
        let mut onset = Self {
            sample_rate,
            low: Svf::new(&Curve { kind: Kind::HighPass, freq: 40.0, q: FLAT, gain: 0.0 }, sample_rate),
            high: [0.0; 2],
            k: 1.0,
            band: [0.0; 2],
            past: vec![0.0; size].into_boxed_slice(),
            mask: size - 1,
            now: 0,
            look,
            before: 1,
            after: Largest::new(look + 1),
            earlier: Largest::new(longest),
        };
        onset.listen(40.0, 200.0);
        onset
    }

    /// Frames from the beginning of a hit to the frame at which it is told.
    pub fn look(&self) -> usize {
        self.look
    }

    /// The band to listen to, in Hz. Nothing here is heard, so it may jump.
    pub fn listen(&mut self, low: f64, high: f64) {
        self.low.flush();
        self.high.iter_mut().for_each(|v| *v = if v.abs() < 1e-30 { 0.0 } else { *v });
        if self.band == [low, high] {
            return;
        }
        self.band = [low, high];
        self.low.snap(Coefs::new(&Curve { kind: Kind::HighPass, freq: low, q: FLAT, gain: 0.0 }, self.sample_rate));
        let g = (std::f64::consts::PI * high.max(low).min(0.45 * self.sample_rate) / self.sample_rate).tan();
        self.k = g / (1.0 + g);
        self.before = ((span(low) * self.sample_rate) as usize).max(1);
    }

    pub fn clear(&mut self) {
        self.low.clear();
        self.high = [0.0; 2];
        self.past.fill(0.0);
        self.now = 0;
        self.after.clear();
        self.earlier.clear();
    }

    /// Hears the next frame of the key. When a hit began [`Self::look`] frames ago: the level it has reached
    /// since. `over` is the least level that counts.
    #[inline]
    pub fn hear(&mut self, key: Frame, over: f64) -> Option<f64> {
        let c = self.low.at(0);
        let x = self.low.step(&c, key);
        let mut level = 0.0f64;
        for ch in 0..2 {
            let v = (x[ch] - self.high[ch]) * self.k;
            let y = v + self.high[ch];
            self.high[ch] = y + v;
            level = level.max(y.abs());
        }
        self.now += 1;
        // The frame that may be a beginning, all from it on, and all before it.
        let begin = self.past[(self.now as usize).wrapping_sub(self.look) & self.mask];
        self.past[self.now as usize & self.mask] = level;
        let peak = self.after.push(self.now, level, self.look + 1);
        let before = self.earlier.peek(self.now, self.before);
        self.earlier.push(self.now, begin, self.before);
        (peak >= over && before <= BEFORE * peak && begin >= BEGINS * peak && begin > before).then_some(peak)
    }
}

impl Largest {
    /// The largest of the `span` values before frame `now`, which is not in yet.
    #[inline]
    fn peek(&mut self, now: u64, span: usize) -> f64 {
        while self.count > 0 && self.ring[self.first].0 + (span as u64) < now {
            self.first = (self.first + 1) & self.mask;
            self.count -= 1;
        }
        if self.count > 0 {
            self.ring[self.first].1
        } else {
            0.0
        }
    }
}
