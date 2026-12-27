//! The two ends of a machine: the one that takes samples and the one that plays them as steps.

use crate::filter::{Coefs, Lowpass, Slope};
use crate::kernel::{History, Kernel, Steps};
use crate::quant::{Clip, Quantiser};
use crate::settings::{from_db, Settings, DULL_HZ};

/// Ticks at an even pace, at any place between frames.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    /// Through the present tick, 0..1, as of the latest frame.
    pub phase: f64,
}

impl Clock {
    /// One frame goes by, in which the clock moves by `pace` ticks.
    #[inline]
    pub fn frame(&mut self, pace: f64) {
        self.phase += pace;
    }

    /// The next tick that is due by now: how many frames ago it was.
    #[inline]
    pub fn due(&self, pace: f64) -> Option<f64> {
        (self.phase >= 1.0).then(|| ((self.phase - 1.0) / pace).clamp(0.0, 1.0))
    }

    #[inline]
    pub fn taken(&mut self) {
        self.phase -= 1.0;
    }
}

/// xorshift, the same sequence every time.
#[derive(Clone, Copy, Debug)]
pub struct Chance(u32);

impl Default for Chance {
    fn default() -> Self {
        Self(0x2545_f491)
    }
}

impl Chance {
    /// 0..1.
    #[inline]
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// What one sample goes through on its way into the memory.
#[derive(Clone, Copy, Debug)]
pub struct Conversion {
    pub gain: f32,
    pub clip: Clip,
    pub quantiser: Quantiser,
    /// Part of the time between two ticks by which a sample may be taken late.
    pub jitter: f32,
    /// Loudness of the hiss, RMS; 0 for none.
    pub noise: f32,
}

impl Conversion {
    pub fn new(s: &Settings) -> Self {
        let info = s.model.info();
        Self {
            gain: from_db(s.drive) as f32,
            clip: info.clip,
            quantiser: Quantiser::new(info.law, s.bits_used()),
            jitter: s.jitter as f32,
            noise: s.noise.map_or(0.0, |db| from_db(db) as f32),
        }
    }
}

/// Takes samples: input filter, reading between frames, hiss, clipping, conversion.
#[derive(Default)]
pub struct Recorder {
    history: History,
    guard: Lowpass,
    chance: Chance,
    /// The latest value was past full scale.
    pub clipped: bool,
}

impl Recorder {
    #[inline]
    pub fn push(&mut self, guard: Option<&Coefs>, frame: [f32; 2]) {
        // Something not a number would stay in the filters for good.
        let frame = frame.map(|x| if x.is_finite() { x } else { 0.0 });
        self.history.push(match guard {
            Some(coefs) => self.guard.tick(coefs, frame),
            None => frame,
        });
    }

    /// The sample of a tick `ago` frames before the latest frame; ticks are `period` frames apart.
    #[inline]
    pub fn take(&mut self, kernel: &Kernel, c: &Conversion, ago: f64, period: f64) -> [f32; 2] {
        let late = if c.jitter > 0.0 { f64::from(c.jitter * self.chance.next()) * period } else { 0.0 };
        let mut frame = self.history.read(kernel, ago + late);
        for x in &mut frame {
            *x *= c.gain;
            if c.noise > 0.0 {
                // Even noise between -1 and 1 has an RMS of one over the root of 3.
                *x += c.noise * 1.732 * (2.0 * self.chance.next() - 1.0);
            }
            self.clipped |= x.abs() > 1.0;
            *x = c.quantiser.quantise(c.clip.apply(*x));
        }
        frame
    }

    pub fn reset(&mut self) {
        self.history.reset();
        self.guard.reset();
        self.chance = Chance::default();
        self.clipped = false;
    }

    pub fn flush(&mut self) {
        self.guard.flush();
    }
}

/// The filters after the steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outlet {
    pub main: Option<Coefs>,
    pub dull: Option<Coefs>,
}

impl Outlet {
    /// The settings' filters, the main one with its corner at `corner` (if it has one at all).
    pub fn new(s: &Settings, corner: f64, sample_rate: f64) -> Self {
        Self {
            main: s.output_filter().map(|(slope, _)| Coefs::new(slope, corner, sample_rate)),
            dull: s.dull_filter().then(|| Coefs::new(Slope::Db12, DULL_HZ, sample_rate)),
        }
    }
}

/// Plays samples: steps, output filters.
#[derive(Default)]
pub struct Player {
    pub steps: Steps,
    main: Lowpass,
    dull: Lowpass,
}

impl Player {
    /// The next frame.
    #[inline]
    pub fn take(&mut self, outlet: &Outlet) -> [f32; 2] {
        let mut y = self.steps.take();
        if let Some(coefs) = &outlet.main {
            y = self.main.tick(coefs, y);
        }
        if let Some(coefs) = &outlet.dull {
            y = self.dull.tick(coefs, y);
        }
        y
    }

    pub fn reset_filters(&mut self) {
        self.main.reset();
        self.dull.reset();
    }

    pub fn reset(&mut self) {
        self.steps.reset();
        self.reset_filters();
    }

    pub fn flush(&mut self) {
        self.main.flush();
        self.dull.flush();
    }
}

/// Both channels moved towards the middle: 1 leaves them as they are.
#[inline]
pub fn spread([l, r]: [f32; 2], width: f32) -> [f32; 2] {
    if width >= 1.0 {
        return [l, r];
    }
    let (mid, side) = (0.5 * (l + r), 0.5 * (l - r) * width);
    [mid + side, mid - side]
}
