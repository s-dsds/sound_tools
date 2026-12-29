//! Where a hit begins in the key.
//!
//! For every frame there are two numbers: the loudest moment *before* it, over half a wave of the lowest
//! frequency that is listened to, and the loudest from it on, over the few milliseconds of [`LOOK`]. A hit begins
//! at the first frame that reaches a quarter of what follows and lies over all that was before, if what follows
//! is at least twice as loud as what was. All of that is about ratios: a hit begins at the same frame however
//! loud it is, and the threshold only says whether it counts.
//!
//! A steady tone never begins, however low, and neither does the tail of a kick.
//!
//! The next kick of a roll begins under that tail, which is as loud down there as the kick itself. So a second ear
//! listens for its click, where a clean tail has nothing: over a tail, a click four times as loud as all of the last
//! 25 ms is a beginning too, if the body under it rises with it and it is no hat, which is loudest above. That ear works
//! while the first one listens to kicks: from [`KICKS`] Hz or lower.

use crate::Frame;
use strip_engine::filter::{Coefs, Curve, Kind, Svf, FLAT};

/// Seconds after the beginning of a hit that are heard before it is decided.
pub const LOOK: f64 = 0.002;
/// The part of the peak at which a hit begins, and how loud the time before it may have been.
const BEGINS: f64 = 0.25;
const BEFORE: f64 = 0.5;
/// The highest "Listen Low" that listens to kicks.
const KICKS: f64 = 100.0;
/// The bands of the click, of the body and of hats, the seconds before that are compared with, how much louder a click has to
/// be, and how loud a tail is at least, as a part of the peak.
const CLICK: [f64; 2] = [500.0, 2000.0];
const BODY: [f64; 2] = [150.0, 600.0];
const TOP: [f64; 2] = [8000.0, 20_000.0];
const PAST: f64 = 0.025;
const SHARP: f64 = 4.0;
const TAIL: f64 = 0.1;
/// How loud the top of a click may be, as a part of it.
const DULL: f64 = 0.7;

/// The beginning of a hit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    /// The level it has reached so far.
    pub peak: f64,
    /// It has a click, or silence before it. What only swells in the low band may be a chord that beats.
    pub sure: bool,
}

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

/// One band of the key and what is known of it around the frame that may be a beginning.
struct Ear {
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

/// The level at the frame that may be a beginning, the loudest from it on, and the loudest before it.
#[derive(Clone, Copy)]
struct Heard {
    begin: f64,
    peak: f64,
    before: f64,
}

impl Heard {
    /// It begins here, `rise` times as loud as what was.
    fn begins(&self, over: f64, rise: f64) -> bool {
        self.peak >= over && self.before * rise <= self.peak && self.begin >= BEGINS * self.peak && self.begin > self.before
    }
}

impl Ear {
    fn new(sample_rate: f64, look: usize, [low, high]: [f64; 2], span: f64) -> Self {
        let size = (look + 1).next_power_of_two();
        let mut ear = Self {
            sample_rate,
            low: Svf::new(&Curve { kind: Kind::HighPass, freq: low, q: FLAT, gain: 0.0 }, sample_rate),
            high: [0.0; 2],
            k: 1.0,
            band: [0.0; 2],
            past: vec![0.0; size].into_boxed_slice(),
            mask: size - 1,
            now: 0,
            look,
            before: 1,
            after: Largest::new(look + 1),
            earlier: Largest::new((PAST * sample_rate) as usize + 1),
        };
        ear.listen([low, high], span);
        ear
    }

    fn listen(&mut self, [low, high]: [f64; 2], span: f64) {
        self.low.flush();
        self.high.iter_mut().for_each(|v| *v = if v.abs() < 1e-30 { 0.0 } else { *v });
        if self.band == [low, high] {
            return;
        }
        self.band = [low, high];
        self.low.snap(Coefs::new(&Curve { kind: Kind::HighPass, freq: low, q: FLAT, gain: 0.0 }, self.sample_rate));
        let g = (std::f64::consts::PI * high.max(low).min(0.45 * self.sample_rate) / self.sample_rate).tan();
        self.k = g / (1.0 + g);
        self.before = ((span * self.sample_rate) as usize).max(1);
    }

    fn clear(&mut self) {
        self.low.clear();
        self.high = [0.0; 2];
        self.past.fill(0.0);
        self.now = 0;
        self.after.clear();
        self.earlier.clear();
    }

    #[inline]
    fn hear(&mut self, key: Frame) -> Heard {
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
        Heard { begin, peak, before }
    }
}

pub(crate) struct Onset {
    ear: Ear,
    /// Goes before `click`, which so falls by 24 dB per octave under its band: a loud tail must not reach into it.
    steep: Svf,
    click: Ear,
    body: Ear,
    top: Ear,
    look: usize,
}

/// Seconds before a hit that are compared with it: half a wave, so that a low tone has a peak in there.
fn span(low: f64) -> f64 {
    (0.5 / low).clamp(0.005, 0.025)
}

impl Onset {
    pub fn new(sample_rate: f64) -> Self {
        let look = ((LOOK * sample_rate).round() as usize).max(2);
        Self {
            ear: Ear::new(sample_rate, look, [40.0, 200.0], span(40.0)),
            steep: Svf::new(&Curve { kind: Kind::HighPass, freq: CLICK[0], q: FLAT, gain: 0.0 }, sample_rate),
            click: Ear::new(sample_rate, look, CLICK, PAST),
            body: Ear::new(sample_rate, look, BODY, PAST),
            top: Ear::new(sample_rate, look, TOP, PAST),
            look,
        }
    }

    /// Frames from the beginning of a hit to the frame at which it is told.
    pub fn look(&self) -> usize {
        self.look
    }

    /// The band to listen to, in Hz. Nothing here is heard, so it may jump.
    pub fn listen(&mut self, low: f64, high: f64) {
        self.ear.listen([low, high], span(low));
        self.steep.flush();
        self.click.listen(CLICK, PAST);
        self.body.listen(BODY, PAST);
        self.top.listen(TOP, PAST);
    }

    pub fn clear(&mut self) {
        self.steep.clear();
        [&mut self.ear, &mut self.click, &mut self.body, &mut self.top].into_iter().for_each(Ear::clear);
    }

    /// Hears the next frame of the key, and tells the hit that began [`Self::look`] frames ago, if one did. `over` is
    /// the least level that counts.
    #[inline]
    pub fn hear(&mut self, key: Frame, over: f64) -> Option<Hit> {
        let main = self.ear.hear(key);
        let c = self.steep.at(0);
        let (click, body, top) = (self.click.hear(self.steep.step(&c, key)), self.body.hear(key), self.top.hear(key));
        let kick = self.ear.band[0] <= KICKS && main.peak >= over && body.peak > body.before;
        let clicks = kick && click.begins(over, SHARP) && top.peak <= DULL * click.peak;
        let quiet = main.before <= TAIL * main.peak;
        let hit = main.begins(over, 1.0 / BEFORE) || (clicks && !quiet);
        hit.then_some(Hit { peak: main.peak, sure: clicks || quiet })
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
