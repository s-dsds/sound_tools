//! The preamp: the swell pedal, the valves behind it, and the tone.
//!
//! The pedal comes first, so it also plays the valves. Two stages, run at twice the sample rate:
//! the first one leans to one side (even harmonics) and leans more the harder it is driven, for its
//! grid draws current and the capacitor in front of it charges up; a small capacitor between the
//! two thins the lows, so that chords do not turn to mud.

use crate::glide::{from_db, Glide};
use crate::halfband::Halfband;
use dsp_kit::filter::{one_pole_coef, DcBlocker, OnePole, Svf, SvfCoefs};

/// What the knobs say, at a point of the grid.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Settings {
    pub on: bool,
    pub drive: f32,
    pub tone: f32,
    pub swell: f32,
    pub low_cut: f32,
    pub high_cut: f32,
}

/// The quietest the pedal goes: an organ never falls silent with the pedal up.
const HEEL_DB: f32 = -40.0;
/// Drive at the end of its knob.
const MOST_DB: f32 = 34.0;
/// The amplitude that is as loud behind the valves as before them.
const USUAL: f32 = 0.28;

pub(crate) struct Preamp {
    sr: f64,
    settings: Option<Settings>,
    /// The pedal for everything, and what the lows get on top.
    swell: Glide,
    lows: Glide,
    present: Glide,
    gain: [Glide; 2],
    level: Glide,
    tilt: [Glide; 2],
    contour: OnePole,
    band: Halfband,
    charge: f32,
    between: OnePole,
    dark: OnePole,
    dc: DcBlocker,
    tone: OnePole,
    cuts: [(Svf, SvfCoefs); 2],
    /// Coefficients: contour, charge up and down, between, dark, tone.
    k: [f32; 6],
}

/// A valve stage: straight in the middle, soft at both ends.
#[inline(always)]
fn valve(x: f32) -> f32 {
    x / (1.0 + x * x).sqrt()
}

impl Preamp {
    pub fn new(sr: f64) -> Self {
        let quick = Glide::new(0.012, sr);
        Self {
            sr,
            settings: None,
            swell: quick,
            lows: quick,
            present: quick,
            gain: [quick; 2],
            level: quick,
            tilt: [quick; 2],
            contour: OnePole::default(),
            band: Halfband::new(),
            charge: 0.0,
            between: OnePole::default(),
            dark: OnePole::default(),
            dc: DcBlocker::new(12.0, sr),
            tone: OnePole::default(),
            cuts: [(Svf::default(), SvfCoefs::new(20.0, 0.7, sr)); 2],
            k: [
                one_pole_coef(220.0, sr),
                one_pole_coef(30.0, 2.0 * sr),
                one_pole_coef(4.0, 2.0 * sr),
                one_pole_coef(75.0, 2.0 * sr),
                one_pole_coef(11_000.0, 2.0 * sr),
                one_pole_coef(700.0, sr),
            ],
        }
    }

    pub fn reset(&mut self) {
        self.settings = None;
        self.contour.reset();
        self.band.reset();
        self.charge = 0.0;
        self.between.reset();
        self.dark.reset();
        self.dc.reset();
        self.tone.reset();
        self.cuts.iter_mut().for_each(|c| c.0.reset());
    }

    /// At a point of the grid.
    pub fn steer(&mut self, s: Settings) {
        let first = self.settings.is_none();
        let pedal = s.swell * s.swell;
        let heel = from_db(HEEL_DB);
        let swell = heel + (1.0 - heel) * pedal;
        // Half way down the lows are about 5 dB ahead, as the network at the pedal has it.
        let lows = 1.6 * pedal * (1.0 - s.swell);
        let gain = from_db(MOST_DB * s.drive) * 0.8;
        let second = 0.9 + 1.4 * s.drive;
        let behind = valve(second * valve(gain * USUAL));
        let targets = [swell, lows, f32::from(u8::from(s.on)), gain, second, USUAL / behind, from_db(-7.0 * s.tone), from_db(7.0 * s.tone)];
        let [g0, g1] = &mut self.gain;
        let [t0, t1] = &mut self.tilt;
        let glides = [&mut self.swell, &mut self.lows, &mut self.present, g0, g1, &mut self.level, t0, t1];
        for (glide, to) in glides.into_iter().zip(targets) {
            if first {
                glide.jump(to);
            }
            glide.steer(to);
        }
        if self.settings.is_none_or(|was| (was.low_cut, was.high_cut) != (s.low_cut, s.high_cut)) {
            self.cuts[0].1 = SvfCoefs::new(f64::from(s.low_cut), 0.7, self.sr);
            self.cuts[1].1 = SvfCoefs::new(f64::from(s.high_cut), 0.7, self.sr);
        }
        self.settings = Some(s);
        self.contour.flush();
        self.band.flush();
        self.between.flush();
        self.dark.flush();
        self.dc.flush();
        self.tone.flush();
        self.cuts.iter_mut().for_each(|c| c.0.flush());
    }

    /// `at`: frames since the last point of the grid.
    pub fn process(&mut self, x: &mut [f32], at: usize) {
        let [contour, up, down, between, dark, tone] = self.k;
        let cuts = self.settings.map_or([false; 2], |s| [s.low_cut > 20.5, s.high_cut < 19_500.0]);
        for (i, x) in x.iter_mut().enumerate() {
            let i = at + i;
            let low = self.contour.low(contour, *x);
            let mut y = *x * self.swell.at(i) + low * self.lows.at(i);
            let present = self.present.at(i);
            if present > 0.0 {
                let (g0, g1) = (self.gain[0].at(i), self.gain[1].at(i));
                let (charge, first, last) = (&mut self.charge, &mut self.between, &mut self.dark);
                let driven = self.band.tick(y, |v| {
                    let v = v * g0;
                    let over = (v - 0.6).max(0.0);
                    *charge += (over - *charge) * if over > *charge { up } else { down };
                    let lean = 0.22 - 0.5 * charge.min(0.8);
                    let one = valve(v + lean) - valve(lean);
                    let one = first.high(between, one);
                    last.low(dark, valve(g1 * one))
                });
                y += (self.dc.tick(driven * self.level.at(i)) - y) * present;
            }
            let under = self.tone.low(tone, y);
            y = under * self.tilt[0].at(i) + (y - under) * self.tilt[1].at(i);
            if cuts[0] {
                y = self.cuts[0].0.tick(&self.cuts[0].1, y).high;
            }
            if cuts[1] {
                y = self.cuts[1].0.tick(&self.cuts[1].1, y).low;
            }
            *x = y;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GRID;

    const PLAIN: Settings = Settings { on: false, drive: 0.0, tone: 0.0, swell: 1.0, low_cut: 20.0, high_cut: 20_000.0 };

    fn run(s: Settings, hz: f64, amplitude: f32) -> Vec<f32> {
        let mut p = Preamp::new(48_000.0);
        let mut x: Vec<f32> = (0..24_000).map(|i| amplitude * (std::f64::consts::TAU * hz * i as f64 / 48_000.0).sin() as f32).collect();
        for part in x.chunks_mut(GRID) {
            p.steer(s);
            p.process(part, 0);
        }
        x.split_off(12_000)
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn harmonic(x: &[f32], hz: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let a = std::f64::consts::TAU * hz * i as f64 / 48_000.0;
            re += f64::from(*v) * a.cos();
            im += f64::from(*v) * a.sin();
        }
        2.0 * re.hypot(im) / x.len() as f64
    }

    #[test]
    fn the_valves_add_even_and_odd_harmonics_and_keep_the_loudness() {
        let clean = run(PLAIN, 400.0, 0.28);
        for drive in [0.1, 0.4, 0.7, 1.0] {
            let x = run(Settings { on: true, drive, ..PLAIN }, 400.0, 0.28);
            let db = 20.0 * (rms(&x) / rms(&clean)).log10();
            assert!(db.abs() < 3.5, "drive {drive}: {db} dB");
        }
        let at = |drive, n| {
            let x = run(Settings { on: true, drive, ..PLAIN }, 400.0, 0.28);
            harmonic(&x, 400.0 * n) / harmonic(&x, 400.0)
        };
        assert!(at(0.5, 2.0) > 0.01 && at(0.5, 3.0) > 0.03, "{} {}", at(0.5, 2.0), at(0.5, 3.0));
        assert!(at(0.9, 3.0) > 3.0 * at(0.1, 3.0));
        assert!(harmonic(&clean, 800.0) < 1e-5);
    }

    #[test]
    fn the_pedal_keeps_the_lows_longer_and_never_quite_closes() {
        let down = |hz, swell| 20.0 * (rms(&run(Settings { swell, ..PLAIN }, hz, 0.2)) / rms(&run(PLAIN, hz, 0.2))).log10();
        assert!((down(2000.0, 0.5) + 12.0).abs() < 1.5, "{}", down(2000.0, 0.5));
        assert!(down(80.0, 0.5) > down(2000.0, 0.5) + 4.0);
        assert!((down(1000.0, 0.0) + 40.0).abs() < 1.0, "{}", down(1000.0, 0.0));
    }
}
