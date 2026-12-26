//! The box on every dub record: three heads along one tape, and a small spring tank that hears both the
//! dry sound and the echoes.

use crate::grid::{Glide, Steps, GRID};
use crate::room::blend;
use crate::{Echo, EchoModel, EchoSettings, Spring, SpringSettings, TapeBoxSettings};
use bass_fx::parts::{guard, out, peak_of, unit, Pair, Tail};

/// How much of the dry sound the springs hear against the echoes.
const DRY_IN: f32 = 0.55;

/// Three-head tape echo with springs behind it, stereo, in place.
pub struct TapeBox {
    target: TapeBoxSettings,
    clock: usize,
    /// Dry, echoes, springs.
    gains: Glide<3>,
    echo: Echo,
    spring: Spring,
    /// The springs are turned off and emptied: they are half of the work.
    unheard: bool,
    dry: Tail,
    /// Nothing dry comes out.
    alone: bool,
}

impl TapeBox {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let gains = Glide::new(0.008, sr);
        Self {
            target: TapeBoxSettings::default(),
            clock: 0,
            gains,
            echo: Echo::new(sr),
            spring: Spring::new(sr),
            unheard: false,
            dry: Tail::new(),
            alone: false,
        }
    }

    pub fn set(&mut self, settings: &TapeBoxSettings) {
        self.target = *settings;
        let s = settings;
        self.echo.set_model(EchoModel::ThreeHeads, s.heads);
        self.echo.set(&EchoSettings {
            time: s.time,
            feedback: s.feedback,
            tone: s.tone,
            wear: s.wear,
            send: 1.0,
            throw: false,
            duck: 0.0,
            width: 0.0,
        });
        // The small tank these have: short, tight, not bright.
        self.spring.set(&SpringSettings { decay: 1.7, drip: 0.35, tone: 0.4, mix: 1.0 });
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.steps(l, r);
    }

    /// See [`Echo::hold`]. The springs still hear the dry sound.
    pub fn hold(&mut self, on: bool) {
        self.echo.hold(on);
    }

    /// Gives only what it adds, whatever Mix says.
    pub fn alone(&mut self, on: bool) {
        self.alone = on;
    }

    /// Somebody hits the box.
    pub fn kick(&mut self, strength: f32) {
        // With the springs turned down nobody hears it, and it must not wait for later.
        if !self.unheard {
            self.spring.kick(strength);
        }
    }

    pub fn reset(&mut self) {
        self.gains.reset();
        self.echo.reset();
        self.spring.reset();
        (self.clock, self.unheard, self.dry) = (0, false, Tail::new());
    }

    pub fn idle(&self) -> bool {
        self.dry.over(GRID) && self.echo.idle() && (self.unheard || self.spring.idle())
    }
}

impl Steps for TapeBox {
    fn clock(&mut self) -> &mut usize {
        &mut self.clock
    }

    fn steer(&mut self) {
        let [dry, wet] = blend(unit(self.target.mix));
        let springs = wet * unit(self.target.spring);
        self.gains.step(&[if self.alone { 0.0 } else { dry }, wet, springs]);
        let unheard = springs == 0.0 && self.gains.now[2] == 0.0 && self.gains.was[2] == 0.0;
        if unheard && !self.unheard {
            self.spring.reset();
        }
        self.unheard = unheard;
    }

    fn piece(&mut self, at: usize, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let [mut a, mut b] = [[0.0f32; GRID]; 2];
        self.echo.process([l, r], [&mut a[..n], &mut b[..n]]);
        let [mut x, mut y, mut p, mut q] = [[0.0f32; GRID]; 4];
        for i in 0..n {
            (x[i], y[i]) = (guard(l[i]) * DRY_IN + a[i], guard(r[i]) * DRY_IN + b[i]);
        }
        if !self.unheard {
            self.spring.process([&x[..n], &y[..n]], [&mut p[..n], &mut q[..n]]);
        }
        self.dry.feed(peak_of(l, r), n);
        let [dry, wet, springs] = std::array::from_fn(|i| self.gains.line(i, at));
        for i in 0..n {
            let [x, echo, spring] = [(guard(l[i]), guard(r[i])), (a[i], b[i]), (p[i], q[i])].map(|(l, r)| Pair::new(l, r));
            let v = x * dry.at(i) + echo * wet.at(i) + spring * springs.at(i);
            (l[i], r[i]) = (out(v.0[0]), out(v.0[1]));
        }
    }
}
