//! Band-limited oscillators.
//!
//! Every waveform is drawn as if there were no sample rate, and wherever it jumps or bends the
//! difference between that corner and the same corner without its inaudible part is added: a short
//! table per corner (the band-limited step, and its integral for bends). One method so covers
//! saws, pulses that change width, triangles and the jumps of hard sync alike.
//!
//! The corrections begin before the corner, so everything comes out [`DELAY`] samples late, the
//! smooth waves too: oscillators stay in step with each other.

use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

/// Samples a correction covers.
pub const TAPS: usize = 16;
/// Samples the oscillators are late.
pub const DELAY: usize = TAPS / 2;
/// Most samples rendered at once.
pub const SPAN: usize = 32;
/// Rows of the tables per sample.
const PHASES: usize = 256;

type Rows = Vec<[f32; TAPS]>;

struct Tables {
    /// What to add around a jump of 1, by the time since the jump.
    step: Rows,
    /// What to add around a bend of 1 per sample.
    bend: Rows,
}

/// Zeroth-order modified Bessel function, for the window.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..32 {
        term *= (0.5 * x / f64::from(k)).powi(2);
        sum += term;
    }
    sum
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        // Pieces of the integration per row.
        const FINE: usize = 8;
        /// Where the corners lose their highs, in cycles per sample. Together with the window
        /// this passes what is audible at twice the usual rates and stops what would fold there.
        const CUT: f64 = 0.45;
        const WINDOW: f64 = 8.0;
        let half = DELAY as f64;
        let kernel = |t: f64| {
            let x = 2.0 * CUT * t;
            let sinc = if x.abs() < 1e-9 { 1.0 } else { (PI * x).sin() / (PI * x) };
            2.0 * CUT * sinc * bessel(WINDOW * (1.0 - (t / half).powi(2)).max(0.0).sqrt()) / bessel(WINDOW)
        };
        let points = TAPS * PHASES;
        let dt = 1.0 / (PHASES * FINE) as f64;
        // The smooth step at each row, from -DELAY to DELAY.
        let mut steps = vec![0.0; points + 1];
        for i in 0..points {
            let area: f64 = (0..FINE).map(|k| kernel(((i * FINE + k) as f64 + 0.5) * dt - half) * dt).sum();
            steps[i + 1] = steps[i] + area;
        }
        let total = steps[points];
        let rest: Vec<f64> = steps.iter().enumerate().map(|(i, s)| s / total - if i >= points / 2 { 1.0 } else { 0.0 }).collect();
        // Its integral. The step sits between two rows, so each half is integrated by itself.
        let mut bends = vec![0.0; points + 1];
        for i in 0..points {
            let to = if i + 1 == points / 2 { rest[i + 1] + 1.0 } else { rest[i + 1] };
            bends[i + 1] = bends[i] + 0.5 * (rest[i] + to) / PHASES as f64;
        }
        let end = bends[points];
        let row = |r: usize, of: &dyn Fn(usize, bool) -> f64| std::array::from_fn(|k| of(k * PHASES + r, k >= DELAY) as f32);
        Tables {
            step: (0..=PHASES).map(|r| row(r, &|i, after| steps[i] / total - if after { 1.0 } else { 0.0 })).collect(),
            bend: (0..=PHASES).map(|r| row(r, &|i, _| bends[i] - end * i as f64 / points as f64)).collect(),
        }
    })
}

/// Builds the tables, so that the audio thread never has to.
pub fn prepare() {
    tables();
}

/// The two sides of one oscillator, with the corrections that reach into the next span.
#[derive(Clone)]
pub struct Bus {
    pub left: [f32; SPAN + TAPS],
    pub right: [f32; SPAN + TAPS],
}

impl Default for Bus {
    fn default() -> Self {
        Self { left: [0.0; SPAN + TAPS], right: [0.0; SPAN + TAPS] }
    }
}

impl Bus {
    /// Forgets the first `n` samples, which have been used.
    pub fn shift(&mut self, n: usize) {
        for side in [&mut self.left, &mut self.right] {
            side.copy_within(n.., 0);
            side[SPAN + TAPS - n..].fill(0.0);
        }
    }

    /// Adds the correction for a corner `since` samples (0..=1) before sample `n`.
    #[inline]
    fn corner(&mut self, n: usize, since: f64, jump: f32, bend: f32, gain: (f32, f32)) {
        let tables = tables();
        let at = since.clamp(0.0, 1.0) as f32 * PHASES as f32;
        let row = (at as usize).min(PHASES - 1);
        let part = at - row as f32;
        let mut add = |rows: &Rows, amount: f32| {
            let (a, b) = (&rows[row], &rows[row + 1]);
            let (left, right) = (&mut self.left[n..n + TAPS], &mut self.right[n..n + TAPS]);
            for k in 0..TAPS {
                let v = amount * (a[k] + (b[k] - a[k]) * part);
                left[k] += v * gain.0;
                right[k] += v * gain.1;
            }
        };
        if jump.abs() > 1e-7 {
            add(&tables.step, jump);
        }
        if bend.abs() > 1e-7 {
            add(&tables.bend, bend);
        }
    }

    #[inline]
    fn sample(&mut self, n: usize, v: f32, gain: (f32, f32)) {
        self.left[n + DELAY] += v * gain.0;
        self.right[n + DELAY] += v * gain.1;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wave {
    #[default]
    Saw,
    Pulse,
    Triangle,
    Sine,
    Noise,
    /// A saw that is silent for the rest of the cycle after the width: the hollow, nasal wave of
    /// the hoover once the width moves.
    CutSaw,
}

impl Wave {
    /// By index in [`WAVES`](crate::params::WAVES).
    pub const ALL: [Wave; 6] = [Wave::Saw, Wave::Pulse, Wave::Triangle, Wave::Sine, Wave::Noise, Wave::CutSaw];

    /// The corner inside the cycle, if there is one (2 is never reached).
    #[inline]
    fn corner(self, width: f64) -> f64 {
        match self {
            Wave::Pulse | Wave::CutSaw => width,
            Wave::Triangle => 0.5,
            _ => 2.0,
        }
    }

    /// The wave before or after its corner, at phase 0..=1, without its average.
    #[inline]
    fn piece(self, p: f64, width: f64, after: bool) -> f32 {
        (match self {
            Wave::Saw => 2.0 * p - 1.0,
            Wave::Pulse => (if after { -1.0 } else { 1.0 }) - (2.0 * width - 1.0),
            Wave::Triangle => {
                if after {
                    4.0 * p - 3.0
                } else {
                    1.0 - 4.0 * p
                }
            }
            Wave::Sine => return sine(p as f32),
            Wave::Noise => 0.0,
            Wave::CutSaw => (if after { 0.0 } else { 2.0 * p - 1.0 }) - (width * width - width),
        }) as f32
    }

    /// How steep the piece is, per cycle.
    #[inline]
    fn slope(self, p: f64, after: bool) -> f64 {
        match self {
            Wave::Saw => 2.0,
            Wave::Triangle if after => 4.0,
            Wave::Triangle => -4.0,
            Wave::CutSaw if !after => 2.0,
            Wave::Sine => TAU * (TAU * p).cos(),
            _ => 0.0,
        }
    }

    /// The wave as drawn, at phase 0..1.
    pub fn value(self, p: f64, width: f64) -> f32 {
        self.piece(p, width, p >= self.corner(width))
    }
}

/// sin(2 pi p) for p in 0..=1, to about a millionth.
#[inline]
pub fn sine(p: f32) -> f32 {
    let x = p - 0.5;
    let x = if x.abs() > 0.25 { 0.5f32.copysign(x) - x } else { x };
    let y = x * std::f32::consts::TAU;
    let z = y * y;
    -y * (1.0 + z * (-1.0 / 6.0 + z * (1.0 / 120.0 + z * (-1.0 / 5040.0 + z * (1.0 / 362_880.0 - z / 39_916_800.0)))))
}

/// A value that moves in a straight line to its next one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Line {
    pub at: f64,
    pub step: f64,
}

impl Line {
    pub fn jump(to: f64) -> Self {
        Self { at: to, step: 0.0 }
    }

    /// Reaches `to` in `n` samples.
    pub fn aim(&mut self, to: f64, n: usize) {
        if (to - self.at).abs() < 1e-12 {
            *self = Self::jump(to);
        } else {
            self.step = (to - self.at) / n as f64;
        }
    }

    /// The same, or is put there for `n` = 0.
    pub fn aim_or_jump(&mut self, to: f64, n: usize) {
        if n == 0 {
            *self = Self::jump(to);
        } else {
            self.aim(to, n);
        }
    }

    #[inline]
    pub fn next(&mut self) -> f64 {
        self.at += self.step;
        self.at
    }

    /// The same as taking the next `n`.
    pub fn skip(&mut self, n: usize) {
        for _ in 0..n {
            self.next();
        }
    }
}

/// One copy of an oscillator.
#[derive(Clone, Copy, Debug, Default)]
pub struct Member {
    /// 0..1.
    phase: f64,
    /// The pulse width of the cycle being drawn: a new one waits for the next cycle.
    width: f64,
    /// Cycles per sample.
    pub speed: Line,
    /// Phase it has been asked to move and has not yet moved (only while it is bent).
    owed: f64,
    /// How far it is bent, in cycles.
    bent: f64,
}

/// Most cycles a sample can hold.
const FASTEST: f64 = 0.45;

impl Member {
    pub fn start(phase: f64, width: f64, speed: f64) -> Self {
        Self { phase: phase.rem_euclid(1.0), width, speed: Line::jump(speed.min(FASTEST)), owed: 0.0, bent: 0.0 }
    }

    pub fn aim(&mut self, speed: f64, n: usize) {
        self.speed.aim_or_jump(speed.clamp(0.0, FASTEST), n);
    }

    /// Moves by `dist` cycles, which takes `time` of the sample and ends `after` before its end.
    /// Returns when it last came to the start of a cycle going forward, counted from the sample's
    /// end.
    fn travel(&mut self, wave: Wave, width: f64, dist: f64, (time, after): (f64, f64), corner: &mut impl FnMut(f64, f32, f32)) -> Option<f64> {
        const JUST_BEFORE: f64 = 1e-12;
        let mut wrapped = None;
        let mut left = dist;
        let rate = dist.abs() / time.max(1e-9);
        // Never more corners than this in a sample: the speeds are limited.
        for _ in 0..6 {
            let edge = wave.corner(self.width);
            let inside = self.phase < edge;
            let since = |left: f64| after + time * (left / dist).clamp(0.0, 1.0);
            if left > 0.0 {
                let next = if inside && edge < 1.0 { edge } else { 1.0 };
                if self.phase + left < next {
                    self.phase += left;
                    return wrapped;
                }
                left -= next - self.phase;
                let before = (wave.piece(next, self.width, !inside), wave.slope(next, !inside));
                if next == 1.0 {
                    self.width = width;
                    self.phase = 0.0;
                    wrapped = Some(since(left));
                } else {
                    self.phase = edge;
                }
                let is_after = next != 1.0;
                let jump = wave.piece(self.phase, self.width, is_after) - before.0;
                corner(since(left), jump, ((wave.slope(self.phase, is_after) - before.1) * rate) as f32);
            } else {
                let next = if inside || edge > 1.0 { 0.0 } else { edge };
                if self.phase + left >= next {
                    self.phase += left;
                    return wrapped;
                }
                left += self.phase - next;
                let before = (wave.piece(next, self.width, !inside), wave.slope(next, !inside));
                let is_after = next == 0.0 && edge < 1.0;
                if next == 0.0 {
                    self.width = width;
                    self.phase = 1.0 - JUST_BEFORE;
                } else {
                    self.phase = edge - JUST_BEFORE;
                }
                let jump = wave.piece(self.phase, self.width, is_after) - before.0;
                corner(since(left), jump, ((before.1 - wave.slope(self.phase, is_after)) * rate) as f32);
            }
        }
        wrapped
    }

    /// Back to the start of the cycle, `after` before the end of the sample.
    fn restart(&mut self, wave: Wave, width: f64, after: f64, corner: &mut impl FnMut(f64, f32, f32)) {
        let was_after = self.phase >= wave.corner(self.width);
        let before = (wave.piece(self.phase, self.width, was_after), wave.slope(self.phase, was_after));
        self.phase = 0.0;
        self.width = width;
        let jump = wave.piece(0.0, width, false) - before.0;
        corner(after, jump, ((wave.slope(0.0, false) - before.1) * self.speed.at) as f32);
    }

    fn value(&self, wave: Wave) -> f32 {
        wave.value(self.phase, self.width)
    }

    /// Adds `n` samples of the wave.
    pub fn render(&mut self, wave: Wave, width: f64, n: usize, gain: (f32, f32), out: &mut Bus) {
        match wave {
            // The usual waves with the wave known beforehand.
            Wave::Saw => self.plain(|| Wave::Saw, width, n, gain, out),
            Wave::Pulse => self.plain(|| Wave::Pulse, width, n, gain, out),
            Wave::CutSaw => self.plain(|| Wave::CutSaw, width, n, gain, out),
            Wave::Triangle => self.plain(|| Wave::Triangle, width, n, gain, out),
            Wave::Sine => self.plain(|| Wave::Sine, width, n, gain, out),
            Wave::Noise => {}
        }
    }

    /// A stretch without a corner is a straight line (or a smooth curve), which takes no thought;
    /// only the samples with a corner in them go the long way.
    #[inline]
    fn plain(&mut self, wave: impl Fn() -> Wave, width: f64, n: usize, gain: (f32, f32), out: &mut Bus) {
        let wave = wave();
        let mut i = 0;
        while i < n {
            let edge = wave.corner(self.width);
            let after = self.phase >= edge;
            let limit = if after || edge > 1.0 { 1.0 } else { edge };
            let Line { at, step } = self.speed;
            let fastest = at + step.max(step * (n - i) as f64);
            // A little short of the corner, so that rounding never carries a stretch past it.
            let room = (limit - self.phase) * (1.0 - 1e-9) - 1e-12;
            let run = if fastest * (n - i) as f64 <= room { n - i } else { (room / fastest).max(0.0) as usize };
            if run > 0 {
                self.stretch(wave, after, run, gain, (&mut out.left[i + DELAY..][..run], &mut out.right[i + DELAY..][..run]));
                i += run;
                continue;
            }
            let speed = self.speed.next();
            self.travel(wave, width, speed, (1.0, 0.0), &mut |since, jump, bend| out.corner(i, since, jump, bend, gain));
            out.sample(i, self.value(wave), gain);
            i += 1;
        }
    }

    /// Adds `n` samples that have no corner between them.
    #[inline]
    fn stretch(&mut self, wave: Wave, after: bool, n: usize, gain: (f32, f32), to: (&mut [f32], &mut [f32])) {
        let Line { at, step } = self.speed;
        // The phase k samples on is phase + k at + k (k + 1) / 2 step.
        let (first, second) = (at + 0.5 * step, 0.5 * step);
        if wave == Wave::Sine {
            let (p, a, b) = (self.phase as f32, first as f32, second as f32);
            fill(to, gain, |k| sine(p + k * (a + k * b)));
        } else {
            let slope = wave.slope(0.0, after);
            let (v, a, b) = (wave.piece(self.phase, self.width, after), (slope * first) as f32, (slope * second) as f32);
            fill(to, gain, |k| v + k * (a + k * b));
        }
        let k = n as f64;
        self.phase += k * (first + k * second);
        self.speed.at += k * step;
    }
}

/// Adds `f` of 1, 2, 3... to both sides.
#[inline]
fn fill((left, right): (&mut [f32], &mut [f32]), gain: (f32, f32), f: impl Fn(f32) -> f32) {
    for (k, (l, r)) in left.iter_mut().zip(right).enumerate() {
        let v = f((k as i32 + 1) as f32);
        *l += v * gain.0;
        *r += v * gain.1;
    }
}

/// What oscillators 1 and 2 do to each other.
#[derive(Clone, Copy, Debug)]
pub struct Cross {
    /// Oscillator 2 restarts with every cycle of oscillator 1.
    pub sync: bool,
    /// How far oscillator 2 moves the phase of oscillator 1, in cycles.
    pub bend: Line,
}

/// A copy of oscillator 1 and one of oscillator 2, tied together: their waves and widths, and the
/// gains and busses they go to.
pub fn render_pair(
    (one, two): (&mut Member, &mut Member),
    waves: (Wave, Wave),
    widths: (f64, f64),
    mut cross: Cross,
    n: usize,
    gain: (f32, f32),
    out1: &mut Bus,
    out2: &mut Bus,
) {
    let bender = |m: &Member| if waves.1 == Wave::Noise { 0.0 } else { f64::from(m.value(waves.1)) };
    for i in 0..n {
        let bend = cross.bend.next() * bender(two);
        one.owed += one.speed.next() + bend - one.bent;
        one.bent = bend;
        // At high notes a deep bend asks for more than a sample can hold: the rest comes later.
        let dist = one.owed.clamp(-FASTEST, FASTEST);
        one.owed = (one.owed - dist).clamp(-4.0, 4.0);
        let wrapped = one.travel(waves.0, widths.0, dist, (1.0, 0.0), &mut |s, j, b| out1.corner(i, s, j, b, gain));
        out1.sample(i, one.value(waves.0), gain);

        let speed = two.speed.next();
        let mut corner = |s: f64, j: f32, b: f32| out2.corner(i, s, j, b, gain);
        match wrapped.filter(|_| cross.sync) {
            Some(after) => {
                two.travel(waves.1, widths.1, speed * (1.0 - after), (1.0 - after, after), &mut corner);
                two.restart(waves.1, widths.1, after, &mut corner);
                two.travel(waves.1, widths.1, speed * after, (after, 0.0), &mut corner);
            }
            None => {
                two.travel(waves.1, widths.1, speed, (1.0, 0.0), &mut corner);
            }
        }
        out2.sample(i, two.value(waves.1), gain);
    }
}

/// Where copy `i` of `n` sits: -1 (lowest) to 1 (highest), as many below as above.
pub fn place(i: usize, n: usize) -> f64 {
    if n < 2 {
        return 0.0;
    }
    let x = 2.0 * i as f64 / (n - 1) as f64 - 1.0;
    // A little closer in the middle, so that the beating never falls into step.
    x.abs().powf(1.25).copysign(x)
}

/// Which side copy `i` of `n` goes to, -1 to 1. Neighbours alternate: neither side is the sharp one.
pub fn side(i: usize, n: usize) -> f64 {
    let x = place(i, n);
    let pair = i.min(n - 1 - i);
    if pair % 2 == 1 {
        -x
    } else {
        x
    }
}

#[cfg(test)]
mod tests;
