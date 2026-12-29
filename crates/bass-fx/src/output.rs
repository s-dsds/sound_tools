//! The last stop: volume, width, a soft ceiling, and a limiter nothing gets past.

use crate::average::Push;
use crate::climb::Climb;
use crate::half::{Half, STEEP, STEEP_WIDTH};
use crate::tools::{clamp, db, guard, out, peak_of, pieces, soft2, unit, warp, Lin, Pair, Tail};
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

/// Takes the low end out of the difference of the sides: a Butterworth high-pass, 48 dB per octave.
#[derive(Clone, Copy, Default)]
struct Middle {
    hz: f64,
    g: f64,
    share: f64,
    s: [[f64; 2]; 4],
}

impl Middle {
    /// 1 / Q of the four pairs of poles.
    const DAMP: [f64; 4] = [1.961_570_560_806_461, 1.662_939_224_605_090, 1.111_140_466_039_205, 0.390_180_644_032_257];

    #[inline(always)]
    fn high(&mut self, x: f64) -> f64 {
        let g = self.g;
        Self::DAMP.iter().zip(&mut self.s).fold(x, |x, (k, s)| {
            let high = (x - (k + g) * s[0] - s[1]) / (1.0 + g * (g + k));
            let band = s[0] + g * high;
            let low = s[1] + g * band;
            *s = [band + g * high, low + g * band];
            high
        })
    }
}

/// Width, volume, clip and safety limiter.
pub struct Output {
    sr: f64,
    target: OutputSettings,
    now: Option<Sound>,
    up: Half<STEEP>,
    down: Half<STEEP>,
    /// The clean quality: more room, and a ceiling averaged between samples.
    clean: bool,
    climb: Climb,
    push: Push,
    last: Pair,
    /// Where nothing but the middle is heard, and what it is becoming.
    middle: Middle,
    middle_to: (f64, f64),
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
            clean: false,
            climb: Climb::for_rate(sr, 4),
            push: Push::new(true),
            last: Pair::ZERO,
            middle: Middle::default(),
            middle_to: (0.0, 0.0),
            gain: 1.0,
            release: 1.0 - (-1.0 / (RELEASE * sr)).exp(),
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &OutputSettings) {
        self.target = *settings;
    }

    /// The clean quality; changing it jumps.
    pub fn set_clean(&mut self, clean: bool) {
        if self.clean != clean {
            self.clean = clean;
            self.reset();
        }
    }

    /// In the clean quality, only the middle is left under `hz`; `share` fades that in and out.
    /// It comes after the ceiling, which would make low differences out of high ones.
    pub fn set_middle(&mut self, hz: f32, share: f32) {
        self.middle_to = (f64::from(hz), f64::from(share));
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
        if self.now.is_none() {
            // From the start as far in as it is to be.
            self.middle.share = self.middle_to.1;
        }
        let from = self.now.replace(to).unwrap_or(to);
        let lin = |f: fn(&Sound) -> f64| Lin::new(f(&from), f(&to), n);
        let (mut volume, mut side) = (lin(|s| s.volume), lin(|s| s.side));
        let (mut drive, mut clip, mut makeup) = (lin(|s| s.drive), lin(|s| s.clip), lin(|s| s.makeup));
        let input = peak_of(l, r);
        let (hz, share) = self.middle_to;
        let middle = self.clean && (share > 0.0 || self.middle.share > 0.0);
        let mut share = Lin::new(self.middle.share, share, n);
        if middle && self.middle.hz != hz {
            // Half an octave higher, so that what is just under `hz` goes too.
            (self.middle.hz, self.middle.g) = (hz, warp(1.5 * hz, self.sr));
        }
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let x = Pair::new(guard(*l), guard(*r));
            let half = (x - x.swapped()) * 0.5;
            // At a width of 50 % this adds nothing at all, not even a rounding error.
            let x = (x + half * (side.next() - 1.0)) * volume.next();
            let (drive, clip, makeup) = (drive.next(), clip.next(), makeup.next());
            let y = if self.clean {
                self.clip_clean(x * drive, clip) * makeup
            } else {
                let two = self.up.up(x).map(|x| {
                    let driven = x * drive;
                    (driven + (soft2(driven, 1.0, 1.0) - driven) * clip) * makeup
                });
                let y = self.down.down(two);
                // The way down rounds what was cut flat, and it swings over the ceiling again.
                y + (hold(y, makeup) - y) * clip
            };
            let y = if middle {
                let half = (y.0[0] - y.0[1]) * 0.5;
                let less = (self.middle.high(half) - half) * share.next();
                y + Pair([less, -less])
            } else {
                y
            };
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
        if self.clean {
            self.climb.flush();
        }
        if middle {
            self.middle.share = self.middle_to.1;
            if self.middle.share == 0.0 {
                self.middle = Middle::default();
            }
            self.middle.s.iter_mut().flatten().filter(|s| s.abs() < 1e-15).for_each(|s| *s = 0.0);
        }
        self.tail.feed(input.max(peak_of(l, r)), n);
    }

    /// The soft ceiling without anything folding back, by `clip`.
    #[inline(always)]
    fn clip_clean(&mut self, driven: Pair, clip: f64) -> Pair {
        let mut steps = [Pair::ZERO; 4];
        let steps = &mut steps[..self.climb.factor()];
        self.climb.up(driven, steps);
        for x in steps.iter_mut() {
            let now = *x;
            let straight = (now + self.last) * 0.5;
            self.last = now;
            *x = straight + (self.push.take(now, 1.0, 1.0) - straight) * clip;
        }
        self.climb.down(steps)
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.climb.reset();
        self.push = self.push.cleared();
        self.last = Pair::ZERO;
        self.middle = Middle::default();
        self.up.reset();
        self.down.reset();
        self.gain = 1.0;
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.01 * self.sr) as usize)
    }
}
