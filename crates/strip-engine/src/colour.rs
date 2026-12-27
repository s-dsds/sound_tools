//! Soft saturation: three curves, oversampled, and each averaged over the step between two samples (after
//! Parker, Zavalishin and Le Bivic), so that overtones above the band stay there.

use crate::filter::{Curve, Kind, Svf, FLAT};
use crate::glide::{Fade, Glide, Slope};
use crate::oversample::{Oversampler, LATENCY as LATE};
use crate::params::{Settings, COLOUR_MIX, COLOUR_ON, DRIVE, SHAPE};
use crate::{flush, gain, Frame};
use std::f64::consts::TAU;

/// Frames this section is late, on or off.
pub const LATENCY: usize = LATE;

/// A wave of this height comes out about as high as it went in, whatever the drive: a normal level.
const NORMAL: f64 = 0.25;
/// How far the tube leans to one side.
const LEAN: f64 = 0.2;
/// Tape has less room for the highs: they are lifted by so many dB on their way in and lowered after.
const LIFT: f64 = 6.0;
const LIFT_FREQ: f64 = 4000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Tape,
    Tube,
    Clip,
}

impl Shape {
    fn from_index(i: usize) -> Self {
        [Self::Tape, Self::Tube, Self::Clip][i.min(2)]
    }

    #[inline]
    fn curve(self, x: f64) -> f64 {
        let round = |x: f64| x / (1.0 + x * x).sqrt();
        match self {
            Self::Tape => round(x),
            Self::Tube => (round(x + LEAN) - round(LEAN)) * (1.0 + LEAN * LEAN).powf(1.5),
            Self::Clip => x.clamp(-1.0, 1.0),
        }
    }

    /// The area under the curve.
    #[inline]
    fn area(self, x: f64) -> f64 {
        match self {
            Self::Tape => (1.0 + x * x).sqrt(),
            Self::Tube => {
                let bent = 1.0 + LEAN * LEAN;
                ((1.0 + (x + LEAN).powi(2)).sqrt() - x * LEAN / bent.sqrt()) * bent * bent.sqrt()
            }
            Self::Clip if x.abs() <= 1.0 => 0.5 * x * x,
            Self::Clip => x.abs() - 0.5,
        }
    }

    /// What brings a normal level back to where it was.
    fn trim(self, drive: f64) -> f64 {
        let x = NORMAL * drive;
        NORMAL / (0.5 * (self.curve(x) - self.curve(-x)))
    }
}

/// Where a sample of height `x` comes out, with drive and mix as in `s`, for drawing.
pub fn sketch(s: &Settings, x: f64) -> f64 {
    let (shape, drive) = (Shape::from_index(s.choice(SHAPE)), gain(s.get(DRIVE)));
    x + s.get(COLOUR_MIX) * (shape.trim(drive) * shape.curve(drive * x) - x)
}

/// The mean of the curve between the last sample and this one.
#[derive(Clone, Copy, Debug, Default)]
struct Mean {
    x: f64,
    area: f64,
}

impl Mean {
    fn new(shape: Shape) -> Self {
        Self { x: 0.0, area: shape.area(0.0) }
    }

    #[inline]
    fn next(&mut self, shape: Shape, x: f64) -> f64 {
        let area = shape.area(x);
        let step = x - self.x;
        // Where the step is too small to divide by, the middle is as good.
        let y = if step.abs() < 1e-5 * (1.0 + x.abs()) { shape.curve(0.5 * (x + self.x)) } else { (area - self.area) / step };
        *self = Self { x, area };
        y
    }
}

pub struct Colour {
    fade: Fade,
    shape: Shape,
    drive: Glide,
    mix: Glide,
    push: Slope,
    trim: Slope,
    lift: Svf,
    lower: Svf,
    over: Oversampler,
    mean: [Mean; 2],
    /// What the curve adds that does not move, and how fast that is noticed.
    lean: Frame,
    slow: f64,
    late: [Frame; LATENCY],
    at: usize,
}

impl Colour {
    pub fn new(sample_rate: f64) -> Self {
        let shelf = |gain| Svf::new(&Curve { kind: Kind::HighShelf, freq: LIFT_FREQ, q: FLAT, gain }, sample_rate);
        Self {
            fade: Fade::new(2 * LATENCY + (0.0005 * sample_rate) as usize, sample_rate),
            shape: Shape::Tape,
            drive: Glide::new(0.0, sample_rate),
            mix: Glide::new(1.0, sample_rate),
            push: Slope::new(1.0),
            trim: Slope::new(1.0),
            lift: shelf(LIFT),
            lower: shelf(-LIFT),
            over: Oversampler::new(sample_rate),
            mean: [Mean::default(); 2],
            lean: [0.0; 2],
            slow: TAU * 3.0 / sample_rate,
            late: [[0.0; 2]; LATENCY],
            at: 0,
        }
    }

    pub fn snap(&mut self, s: &Settings) {
        self.shape = Shape::from_index(s.choice(SHAPE));
        self.start(s);
        self.fade.snap(s.on(COLOUR_ON));
        self.late = [[0.0; 2]; LATENCY];
    }

    fn start(&mut self, s: &Settings) {
        self.drive.snap(s.get(DRIVE));
        self.mix.snap(s.get(COLOUR_MIX));
        self.push = Slope::new(gain(s.get(DRIVE)));
        self.trim = Slope::new(self.shape.trim(self.push.now()));
        self.over.clear();
        self.lift.clear();
        self.lower.clear();
        self.mean = [Mean::new(self.shape); 2];
        self.lean = [0.0; 2];
    }

    pub fn tick(&mut self, s: &Settings) {
        let wanted = Shape::from_index(s.choice(SHAPE));
        if self.fade.gone() {
            self.shape = wanted;
        }
        // Another curve comes in by way of the untouched sound.
        if self.fade.tick(s.on(COLOUR_ON) && wanted == self.shape) {
            self.start(s);
        }
        if self.fade.awake() {
            self.drive.tick(s.get(DRIVE));
            self.mix.tick(s.get(COLOUR_MIX));
            self.push.go(gain(self.drive.now()));
            self.trim.go(self.shape.trim(self.push.now()));
            self.lift.flush();
            self.lower.flush();
            self.lean.iter_mut().for_each(flush);
        }
    }

    pub fn run(&mut self, x: &mut [Frame], at: usize) {
        let awake = self.fade.awake();
        let shape = self.shape;
        let (lift, lower) = (self.lift.at(0), self.lower.at(0));
        for (i, x) in x.iter_mut().enumerate() {
            let dry = std::mem::replace(&mut self.late[self.at], *x);
            self.at = if self.at + 1 == LATENCY { 0 } else { self.at + 1 };
            if awake {
                let (push, trim) = (self.push.at(at + i), self.trim.at(at + i));
                let hot = if shape == Shape::Tape { self.lift.step(&lift, *x) } else { *x };
                let mean = &mut self.mean;
                let y = self.over.run(hot, |v| std::array::from_fn(|ch| mean[ch].next(shape, push * v[ch])));
                let y = if shape == Shape::Tape { self.lower.step(&lower, y) } else { y };
                let much = self.fade.at(at + i) * self.mix.at(at + i);
                for ch in 0..2 {
                    let added = trim * y[ch] - dry[ch];
                    self.lean[ch] += (added - self.lean[ch]) * self.slow;
                    x[ch] = if much == 0.0 { dry[ch] } else { dry[ch] + much * (added - self.lean[ch]) };
                }
            } else {
                *x = dry;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_area_belongs_to_the_curve() {
        for shape in [Shape::Tape, Shape::Tube, Shape::Clip] {
            for i in -40..40 {
                let x = f64::from(i) * 0.1 + 0.03;
                let slope = (shape.area(x + 1e-5) - shape.area(x - 1e-5)) / 2e-5;
                assert!((slope - shape.curve(x)).abs() < 1e-5, "{shape:?} at {x}: {slope}, not {}", shape.curve(x));
            }
            assert!((shape.curve(1e-6) / 1e-6 - 1.0).abs() < 1e-4, "{shape:?} leaves quiet sounds alone");
        }
        assert!(Shape::Tube.curve(3.0) < 0.95 * -Shape::Tube.curve(-3.0), "the tube leans to one side");
    }
}
