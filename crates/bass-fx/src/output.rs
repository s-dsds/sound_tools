//! The last stop: volume, width, a soft ceiling, and a limiter nothing gets past.

use crate::half::{Half, STEEP, STEEP_WIDTH};
use crate::tools::{clamp, db, guard, out, peak_of, pieces, soft2, unit, Lin, Pair, Tail};
use crate::OutputSettings;

/// Seconds the limiter takes to let go.
const RELEASE: f64 = 0.06;

#[derive(Clone, Copy)]
struct Sound {
    volume: f64,
    side: f64,
    drive: f64,
    /// 0..=1, how much of the soft ceiling is in.
    clip: f64,
    makeup: f64,
}

/// Keeps `x` under `ceiling`. Up to nearly there nothing changes; what is just at the ceiling, as
/// clipped sound is, loses a tenth of a dB, so no loudness goes.
#[inline(always)]
fn hold(x: Pair, ceiling: f64) -> Pair {
    const KNEE: f64 = 0.95;
    let (knee, room) = (KNEE * ceiling, (1.0 - KNEE) * ceiling);
    x.map(|v| {
        let over = (v.abs() - knee) / room;
        if over <= 0.0 {
            v
        } else {
            (knee + room * over / (1.0 + over * over).sqrt()).copysign(v)
        }
    })
}

/// Width, volume, clip and safety limiter.
pub struct Output {
    sr: f64,
    target: OutputSettings,
    now: Option<Sound>,
    up: Half<STEEP>,
    down: Half<STEEP>,
    /// Gain of the limiter.
    gain: f64,
    release: f64,
    tail: Tail,
}

impl Output {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        Self {
            sr,
            target: OutputSettings::default(),
            now: None,
            up: Half::new(STEEP_WIDTH),
            down: Half::new(STEEP_WIDTH),
            gain: 1.0,
            release: 1.0 - (-1.0 / (RELEASE * sr)).exp(),
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &OutputSettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let s = &self.target;
        let volume = clamp(s.volume, -60.0, 12.0);
        let width = unit(s.width);
        let clip = unit(s.clip);
        let to = Sound {
            volume: if volume <= -60.0 { 0.0 } else { db(volume) },
            // At the top the side is 6 dB up; the middle stays.
            side: 2.0 * width,
            drive: db(15.0 * clip),
            clip: (8.0 * clip).min(1.0),
            makeup: db(-3.0 * clip),
        };
        let from = self.now.replace(to).unwrap_or(to);
        let lin = |f: fn(&Sound) -> f64| Lin::new(f(&from), f(&to), n);
        let (mut volume, mut side) = (lin(|s| s.volume), lin(|s| s.side));
        let (mut drive, mut clip, mut makeup) = (lin(|s| s.drive), lin(|s| s.clip), lin(|s| s.makeup));
        let input = peak_of(l, r);
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let x = Pair::new(guard(*l), guard(*r));
            let half = (x - x.swapped()) * 0.5;
            // At a width of 50 % this adds nothing at all, not even a rounding error.
            let x = (x + half * (side.next() - 1.0)) * volume.next();
            let (drive, clip, makeup) = (drive.next(), clip.next(), makeup.next());
            let two = self.up.up(x).map(|x| {
                let driven = x * drive;
                (driven + (soft2(driven, 1.0, 1.0) - driven) * clip) * makeup
            });
            let y = self.down.down(two);
            // The way down rounds what was cut flat, and it swings over the ceiling again.
            let y = y + (hold(y, makeup) - y) * clip;
            let peak = y.0[0].abs().max(y.0[1].abs());
            // Down at once, up slowly: no look-ahead, so no delay, and never a peak too many.
            self.gain += (1.0 - self.gain) * self.release;
            if peak * self.gain > 1.0 {
                self.gain = 1.0 / peak;
            }
            let y = (y * self.gain).limit(1.0);
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        self.up.flush();
        self.down.flush();
        self.tail.feed(input.max(peak_of(l, r)), n);
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.up.reset();
        self.down.reset();
        self.gain = 1.0;
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.01 * self.sr) as usize)
    }
}
