//! The curves of the distortion for the clean quality: each as its average between two samples
//! (see [`crate::average`]).

use crate::average::{average, sine_average, soft_integral};
use crate::dist::{curve, tube};
use crate::tools::{limit, soft, Lin, Pair};
use crate::DistKind;
use dsp_kit::clip::{Curve, Table};
use std::f64::consts::FRAC_PI_2;
use std::sync::LazyLock;

/// The one curve whose integral nobody has written down. Beyond its end it is as good as flat.
static TUBE: LazyLock<Table> = LazyLock::new(|| Table::new(40.0, tube));

/// Works out what the curves need: to be done before the audio thread wants them.
pub fn prepare() {
    LazyLock::force(&TUBE);
}

/// Makes a sound as late as the averaged curves do.
#[inline(always)]
pub fn wait(x: &mut [Pair], last: &mut Pair) {
    for x in x {
        let now = *x;
        *x = (now + *last) * 0.5;
        *last = now;
    }
}

/// The last sample that went into the curve.
#[derive(Clone, Copy, Default)]
pub struct Bent {
    last: Option<Pair>,
}

impl Bent {
    /// `glides` are gain, offset, makeup and drive.
    pub fn run(&mut self, kind: DistKind, glides: [Lin; 4], dry: &[Pair], wet: &mut [Pair]) {
        use DistKind::*;
        // One loop per kind, with the integral where there is one.
        match kind {
            Tube => {
                let table = &*TUBE;
                self.bend(|x, _| table.bend(x), |x| table.area(x), glides, dry, wet)
            }
            SoftClip => self.bend(|x, _| soft(x), soft_integral, glides, dry, wet),
            HardClip => self.bend(|x, _| limit(x, 1.0), |x| Curve::Hard.area(x), glides, dry, wet),
            Diode => {
                let area = |x: f64| if x > 0.0 { soft_integral(x) } else { 0.09 * soft_integral(x / 0.3) };
                self.bend(|x, d| curve(Diode, x, d), area, glides, dry, wet)
            }
            Foldback => self.bend(|x, _| Curve::Fold.bend(x), |x| Curve::Fold.area(x), glides, dry, wet),
            SineFold => {
                let sine = |x, x1, _| sine_average(x, x1, FRAC_PI_2);
                self.each(sine, |x, _| (FRAC_PI_2 * x).sin(), glides, dry, wet)
            }
            Rectify => {
                let mean = |x: f64, x1: f64, d: f64| {
                    let area = |x: f64| soft_integral(x) * ((1.0 - d) + 1.6 * d * x.signum());
                    average(x, x1, area(x), area(x1), |x| curve(Rectify, x, d))
                };
                self.each(mean, |x, d| curve(Rectify, x, d), glides, dry, wet)
            }
            // These are meant to be rough, and do not come here.
            Bitcrush | Downsample => wet.copy_from_slice(dry),
        }
    }

    /// A curve that stays the same while it is driven: each area is worked out once.
    #[inline(always)]
    fn bend(&mut self, f: impl Fn(f64, f64) -> f64, area: impl Fn(f64) -> f64, glides: [Lin; 4], dry: &[Pair], wet: &mut [Pair]) {
        let [mut gain, mut offset, mut makeup, _] = glides;
        let mut last = self.last;
        let mut known = last.map_or(Pair::ZERO, |x| x.map(&area));
        for (x, y) in dry.iter().zip(wet) {
            let o = offset.next();
            let x = *x * gain.next() + o;
            let x1 = last.unwrap_or_else(|| {
                known = Pair::of(area(o));
                Pair::of(o)
            });
            let a = x.map(&area);
            let bent = Pair(std::array::from_fn(|i| average(x.0[i], x1.0[i], a.0[i], known.0[i], |x| f(x, 0.0))));
            (last, known) = (Some(x), a);
            // Silence stays at 0 whatever the bias.
            *y = (bent - f(o, 0.0)) * makeup.next();
        }
        self.last = last;
    }

    /// Any mean of a curve between two values, with the drive as it is.
    #[inline(always)]
    fn each(&mut self, mean: impl Fn(f64, f64, f64) -> f64, f: impl Fn(f64, f64) -> f64, glides: [Lin; 4], dry: &[Pair], wet: &mut [Pair]) {
        let [mut gain, mut offset, mut makeup, mut drive] = glides;
        let mut last = self.last;
        for (x, y) in dry.iter().zip(wet) {
            let (o, d) = (offset.next(), drive.next());
            let x = *x * gain.next() + o;
            let x1 = last.unwrap_or(Pair::of(o));
            let bent = Pair(std::array::from_fn(|i| mean(x.0[i], x1.0[i], d)));
            last = Some(x);
            *y = (bent - f(o, d)) * makeup.next();
        }
        self.last = last;
    }
}
