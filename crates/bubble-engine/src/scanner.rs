//! The scanner: vibrato and chorus of the tonewheel organ.
//!
//! A line of coils and capacitors delays the sound a little more at every section, and a rotor on
//! the shaft of the motor sweeps over nine of its taps, there and back, once a turn. In V the swept
//! sound is heard alone, in C the straight one beside it. The three depths sweep over more and more
//! of the line.
//!
//! The line is simulated as it is wired, node by node (Werner, Dunkel and Germain, "A Computational
//! Model of the Hammond Organ Vibrato/Chorus using Wave Digital Filters", DAFx-16, do it with wave
//! digital filters; here currents and voltages take turns, half a step apart). Eighteen sections of
//! about 50 microseconds, and a scanner at 412 turns a minute, as the service literature has them;
//! which taps the smaller depths use differs from one line box to the next, and is rounded here.

/// Coils in the line.
const SECTIONS: usize = 18;
/// Seconds each one delays.
const SECTION: f64 = 50e-6;
/// Turns of the scanner in a second.
pub(crate) const TURNS: f64 = 412.0 / 60.0;
/// The taps swept at each depth.
const TAPS: [[usize; 9]; 3] = [[0, 1, 2, 2, 3, 4, 5, 5, 6], [0, 1, 3, 4, 6, 7, 8, 10, 11], [0, 2, 5, 7, 9, 11, 14, 16, 18]];
/// How much of the straight and of the swept sound a chorus has.
const BOTH: f32 = 0.68;
/// Seconds from one setting to another.
const FADE: f64 = 0.008;

/// Where the switch is: dry level, wet level, taps.
#[derive(Clone, Copy, PartialEq)]
struct Mode {
    dry: f32,
    wet: f32,
    taps: usize,
}

impl Mode {
    /// In the order of `params::VIBRATOS`.
    fn of(setting: f32) -> Self {
        let n = setting.max(0.0) as usize;
        match n {
            0 => Self { dry: 1.0, wet: 0.0, taps: 0 },
            1..=3 => Self { dry: 0.0, wet: 1.0, taps: n - 1 },
            _ => Self { dry: BOTH, wet: BOTH, taps: (n - 4).min(2) },
        }
    }
}

pub(crate) struct Scanner {
    volts: [f32; SECTIONS + 1],
    amps: [f32; SECTIONS],
    /// How far a wave gets in one step, in sections, and the steps in a frame.
    pace: f32,
    steps: usize,
    phase: u32,
    turn: u32,
    was: Mode,
    now: Mode,
    /// From `was` (0) to `now` (1).
    fade: f32,
    fade_step: f32,
    fresh: bool,
}

impl Scanner {
    pub fn new(sr: f64) -> Self {
        // Stable only while a wave needs more than a step for a section.
        let steps = (1.0 / (sr * SECTION * 0.6)).ceil().max(1.0);
        Self {
            volts: [0.0; SECTIONS + 1],
            amps: [0.0; SECTIONS],
            pace: (1.0 / (sr * steps * SECTION)) as f32,
            steps: steps as usize,
            phase: 0,
            turn: (TURNS / sr * 4_294_967_296.0) as u32,
            was: Mode::of(0.0),
            now: Mode::of(0.0),
            fade: 1.0,
            fade_step: (1.0 / (FADE * sr)) as f32,
            fresh: true,
        }
    }

    pub fn reset(&mut self) {
        self.volts.fill(0.0);
        self.amps.fill(0.0);
        self.phase = 0;
        self.fade = 1.0;
        self.fresh = true;
    }

    /// At a point of the grid.
    pub fn steer(&mut self, setting: f32) {
        let wanted = Mode::of(setting);
        if std::mem::take(&mut self.fresh) {
            self.now = wanted;
        }
        if self.fade >= 1.0 && wanted != self.now {
            self.was = self.now;
            self.now = wanted;
            self.fade = 0.0;
        }
    }

    /// Where the rotor is, 0..1; it turns also while nothing plays.
    pub fn place(&self) -> f32 {
        self.phase as f32 / 4_294_967_296.0
    }

    pub fn skip(&mut self, frames: usize) {
        self.phase = self.phase.wrapping_add(self.turn.wrapping_mul(frames as u32));
        self.fade = (self.fade + self.fade_step * frames as f32).min(1.0);
    }

    /// The voltage where the rotor is: it goes over from one tap to the next gradually.
    #[inline(always)]
    fn swept(&self, taps: usize) -> f32 {
        // There in the first half of the turn, back in the second.
        let there = if self.phase < 1 << 31 { self.phase } else { !self.phase };
        let at = there as f32 * (8.0 / 2_147_483_648.0);
        let tap = (at as usize).min(7);
        let part = at - tap as f32;
        let taps = &TAPS[taps];
        self.volts[taps[tap]] * (1.0 - part) + self.volts[taps[tap + 1]] * part
    }

    pub fn process(&mut self, x: &mut [f32]) {
        let (pace, ends) = (self.pace, self.pace);
        for x in x {
            for _ in 0..self.steps {
                // Voltages, then currents. The ends have half a capacitor and the matching resistor.
                self.volts[0] = (self.volts[0] * (1.0 - ends) + 2.0 * pace * (2.0 * *x - self.amps[0])) / (1.0 + ends);
                for k in 1..SECTIONS {
                    self.volts[k] += pace * (self.amps[k - 1] - self.amps[k]);
                }
                let last = self.volts[SECTIONS];
                self.volts[SECTIONS] = (last * (1.0 - ends) + 2.0 * pace * self.amps[SECTIONS - 1]) / (1.0 + ends);
                for k in 0..SECTIONS {
                    self.amps[k] += pace * (self.volts[k] - self.volts[k + 1]);
                }
            }
            self.phase = self.phase.wrapping_add(self.turn);
            let dry = *x;
            let heard = |mode: Mode| mode.dry * dry + if mode.wet > 0.0 { mode.wet * self.swept(mode.taps) } else { 0.0 };
            *x = if self.fade < 1.0 {
                let y = heard(self.was) * (1.0 - self.fade) + heard(self.now) * self.fade;
                self.fade = (self.fade + self.fade_step).min(1.0);
                y
            } else {
                heard(self.now)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line with the scanner stopped at the middle of the sweep of a depth.
    fn stopped(sr: f64, depth: f32) -> Scanner {
        let mut s = Scanner::new(sr);
        s.now = Mode::of(depth);
        s.turn = 0;
        s
    }

    #[test]
    fn the_line_passes_every_level_and_delays_by_the_sections_before_a_tap() {
        for sr in [22_050.0, 44_100.0, 48_000.0, 96_000.0] {
            for (phase, sections) in [(0u32, 0.0), (1 << 30, 9.0), ((1u32 << 31) - 1, 18.0)] {
                let mut s = stopped(sr, 3.0);
                s.phase = phase;
                let hz = 500.0;
                let mut x: Vec<f32> = (0..(sr * 0.2) as usize).map(|i| (std::f64::consts::TAU * hz * i as f64 / sr).sin() as f32).collect();
                s.process(&mut x);
                // Correlate the settled half with a sine and a cosine.
                let half = x.len() / 2;
                let count = (sr / hz * 40.0) as usize;
                let (mut re, mut im) = (0.0, 0.0);
                for (i, v) in x[half..half + count].iter().enumerate() {
                    let a = std::f64::consts::TAU * hz * (half + i) as f64 / sr;
                    re += f64::from(*v) * a.sin();
                    im += f64::from(*v) * a.cos();
                }
                let level = 2.0 * re.hypot(im) / count as f64;
                let late = -im.atan2(re) / (std::f64::consts::TAU * hz);
                assert!((level - 1.0).abs() < 0.04, "{sr} at {sections}: level {level}");
                assert!((late - sections * SECTION).abs() < 60e-6, "{sr} at {sections}: {late}");
            }
        }
    }
}
