//! Nine amps.
//!
//! ```text
//! in ─ gain ─ first tube ─ tone stack ─ gain, bright cap ─ second tube ─ power tubes ─ transformer ─ out
//!             (its bias drifts)                            (its grid blocks)  (the supply sags)
//! ```
//!
//! What keeps a clean amp alive is not the curve of its tubes but everything that remembers: the
//! bias that shifts under a loud note, the coupling capacitor that fills up and pinches what comes
//! next, the supply that gives way and swells back, the transformer whose iron is full when a low
//! note is loud. All of it runs at four times the sample rate.

use crate::circuit::{Linear, CAPS};
use crate::mono::{between, each, flush, peak, rate, Over4};
use crate::stack::{loss, stack, Knobs};
use crate::{AmpModel, AmpSettings, MAX_BLOCK};
use bass_fx::parts::{clamp, db, limit, unit, warp, Lin, Tail};

const OVER: usize = 4;
type Makeup = [f64; 11];
/// Frames between new tone controls while a knob moves.
const PIECE: usize = 16;
/// How long a moving tone knob lags behind, in seconds.
const LAG: f64 = 0.004;
/// How long one model takes to fade out, and the next one to fade in, in seconds.
const MODEL_FADE: f64 = 0.004;

/// What makes an amp this amp. Gains in dB at Drive 0 and 1.
struct Voice {
    /// Lows that never reach the first tube, Hz: at Drive 0 and 1.
    thin: [f64; 2],
    first: [f64; 2],
    second: [f64; 2],
    power: [f64; 2],
    /// How much the curves of the tubes lean to one side: the first a little, the second more, since
    /// it turns the wave over and would undo what the first one did.
    lean: f64,
    /// Highs (over `bright.0` Hz) that slip past the volume control, in dB, while it is low.
    bright: (f64, f64),
    /// How much the second grid charges its capacitor, and how the power tubes hand over.
    block: f64,
    cross: f64,
    sag: f64,
    /// Transformer: the frequency under which it loses, how early its iron is full, its top end.
    iron: (f64, f64),
    top: f64,
    /// Hz of a broad bell behind the amp, for stacks without a mid control; 0 if it has one.
    middle: f64,
    /// Loudness that is taken back, in dB per tenth of the Drive knob: measured with `amp-probe amp`.
    makeup: Makeup,
}

const MODELS: usize = AmpModel::ALL.len();
const VOICES: [Voice; MODELS] = [
    // Black panel: the first tube hardly works, the power tubes do. Lows tighten as it is driven.
    Voice {
        thin: [30.0, 90.0],
        first: [-2.0, 8.0],
        second: [-6.0, 24.0],
        power: [-3.0, 9.0],
        lean: 0.26,
        bright: (1500.0, 5.0),
        block: 0.5,
        cross: 0.10,
        sag: 0.8,
        iron: (38.0, 1.2),
        top: 11_000.0,
        middle: 0.0,
        makeup: [11.9, 6.9, 2.0, -2.6, -6.8, -10.6, -13.7, -15.9, -17.3, -17.9, -18.2],
    },
    // Tweed: everything breaks up, soon and softly, and the supply is weak.
    Voice {
        thin: [35.0, 110.0],
        first: [0.0, 22.0],
        second: [-1.0, 17.0],
        power: [0.0, 8.0],
        lean: 0.34,
        bright: (2000.0, 2.0),
        block: 0.9,
        cross: 0.14,
        sag: 1.0,
        iron: (55.0, 2.0),
        top: 7500.0,
        middle: 0.0,
        makeup: [2.4, -2.0, -5.9, -9.6, -12.5, -14.6, -16.1, -16.9, -17.4, -17.7, -17.8],
    },
    // British: more in front, harder at the back, the lows kept out of it.
    Voice {
        thin: [50.0, 190.0],
        first: [-2.0, 28.0],
        second: [-2.0, 18.0],
        power: [-2.0, 8.0],
        lean: 0.26,
        bright: (1200.0, 5.0),
        block: 0.7,
        cross: 0.18,
        sag: 0.55,
        iron: (55.0, 1.2),
        top: 9000.0,
        middle: 0.0,
        makeup: [6.9, 1.3, -3.9, -8.4, -12.2, -14.8, -16.5, -17.5, -18.0, -18.3, -18.5],
    },
    // Flip-top: a bass amp. All of the lows, much iron, round shoulders.
    Voice {
        thin: [8.0, 14.0],
        first: [-3.0, 14.0],
        second: [-4.0, 16.0],
        power: [-3.0, 8.0],
        lean: 0.38,
        bright: (1500.0, 0.0),
        block: 0.35,
        cross: 0.04,
        sag: 0.7,
        iron: (13.0, 2.6),
        top: 6500.0,
        middle: 520.0,
        makeup: [11.1, 6.5, 2.0, -2.2, -5.9, -9.1, -11.6, -13.2, -14.2, -14.8, -15.1],
    },
    // Solid state: clean until it is not.
    Voice {
        thin: [15.0, 40.0],
        first: [-8.0, 20.0],
        second: [-8.0, 12.0],
        power: [-6.0, 4.0],
        lean: 0.0,
        bright: (2500.0, 3.0),
        block: 0.0,
        cross: 0.0,
        sag: 0.12,
        iron: (6.0, 0.0),
        top: 16_000.0,
        middle: 0.0,
        makeup: [22.6, 16.8, 11.0, 5.3, -0.5, -6.2, -11.4, -15.1, -17.2, -18.3, -18.9],
    },
    // Bass tower: three hundred watts of American valves. Stiff, tight, and it growls when it is pushed.
    Voice {
        thin: [20.0, 42.0],
        first: [-3.0, 21.0],
        second: [-4.0, 18.0],
        power: [-4.0, 8.0],
        lean: 0.32,
        bright: (1800.0, 2.0),
        block: 0.45,
        cross: 0.07,
        sag: 0.35,
        iron: (16.0, 1.5),
        top: 8500.0,
        middle: 800.0,
        makeup: [12.7, 7.3, 2.0, -2.8, -7.0, -10.3, -12.4, -13.5, -14.3, -14.7, -15.0],
    },
    // Bass house: a British valve head as it drove the houses of joy: soft, wide, never quite clean.
    Voice {
        thin: [9.0, 20.0],
        first: [-1.0, 21.0],
        second: [-3.0, 15.0],
        power: [-1.0, 8.0],
        lean: 0.36,
        bright: (1200.0, 0.0),
        block: 0.55,
        cross: 0.09,
        sag: 0.9,
        iron: (18.0, 3.0),
        top: 5200.0,
        middle: 0.0,
        makeup: [3.0, -1.3, -5.2, -8.4, -10.8, -12.5, -13.5, -14.1, -14.4, -14.6, -14.7],
    },
    // Jazz combo: one power tube, which never hands over to another. Round, close, dark.
    Voice {
        thin: [22.0, 50.0],
        first: [-6.0, 12.0],
        second: [-6.0, 16.0],
        power: [-4.0, 7.0],
        lean: 0.46,
        bright: (1500.0, 0.0),
        block: 0.3,
        cross: 0.0,
        sag: 0.9,
        iron: (42.0, 2.0),
        top: 5600.0,
        middle: 0.0,
        makeup: [16.8, 11.7, 6.7, 1.8, -2.8, -7.1, -10.7, -13.6, -15.8, -17.1, -17.7],
    },
    // Chime: small British one without feedback around its power tubes: rings at the top, soon gives in.
    Voice {
        thin: [60.0, 150.0],
        first: [0.0, 21.0],
        second: [-1.0, 19.0],
        power: [0.0, 8.0],
        lean: 0.3,
        bright: (2200.0, 5.0),
        block: 0.8,
        cross: 0.2,
        sag: 0.9,
        iron: (58.0, 1.4),
        top: 13_000.0,
        middle: 0.0,
        makeup: [3.5, -1.0, -5.2, -8.9, -11.9, -14.3, -16.0, -17.0, -17.6, -17.9, -18.0],
    },
];

/// What glides over a block.
#[derive(Clone, Copy)]
struct Sound {
    first: f64,
    second: f64,
    power: f64,
    bright: f64,
    thin: f64,
    sag: f64,
    level: f64,
}

/// Everything a model remembers.
#[derive(Clone, Copy, Default)]
struct State {
    thin: f64,
    bias: f64,
    stack: [f64; CAPS],
    bright: f64,
    charge: f64,
    dc: f64,
    supply: f64,
    iron: f64,
    /// What the iron takes from the sound.
    lost: f64,
    top: f64,
    mid: [f64; 2],
}

/// Guitar and bass amplifier, without its speakers.
#[derive(Clone)]
pub struct Amp {
    sr: f64,
    target: AmpSettings,
    /// How tired the tubes are: as asked for, and on its way there.
    old: f32,
    age: f64,
    playing: AmpModel,
    /// 1, except around a change of model.
    present: f64,
    now: Option<Sound>,
    knobs: Knobs,
    net: Linear,
    /// Gain that makes up for each tone stack.
    gains: [f64; MODELS],
    over: Over4,
    s: State,
    tail: Tail,
}

/// A tube: leans to one side as it gets louder, then a wide shoulder.
#[inline(always)]
fn tube(x: f64, lean: f64) -> f64 {
    let q = x * x;
    // As long as it stays under the shoulder the lean grows with the square, then with the level.
    let t = x + lean * q / (1.0 + q).sqrt();
    t / (1.0 + t * t).sqrt()
}

/// A transistor amp: straight up to nearly the rail, then flat.
#[inline(always)]
fn chip(x: f64) -> f64 {
    let size = x.abs();
    let over = if size > 0.8 { size - 0.8 } else { 0.0 };
    // 0.8 + 0.2 over / (0.2 + over) from there on.
    (size - over * over / (0.2 + over)).copysign(x)
}

impl Amp {
    /// Frames by which a sound comes out later, at any sample rate.
    pub const LATENCY: f64 = 4.0;

    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let knobs = Knobs { bass: 0.5, mid: 0.5, treble: 0.5 };
        let fast = sr * OVER as f64;
        Self {
            sr,
            target: AmpSettings::default(),
            old: 0.0,
            age: 0.0,
            playing: AmpModel::BlackPanel,
            present: 1.0,
            now: None,
            knobs,
            net: stack(AmpModel::BlackPanel, &knobs, fast),
            gains: std::array::from_fn(|i| 1.0 / loss(AmpModel::ALL[i], fast)),
            over: Over4::new(),
            s: State::default(),
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &AmpSettings) {
        self.target = *settings;
    }

    /// 0..=1: new tubes, or tired ones, which lean over sooner, lose their top and let the supply give way.
    /// (Not in [`AmpSettings`], so that whoever has no use for it need not know.)
    pub fn set_age(&mut self, age: f32) {
        self.old = age;
    }

    /// How far the supply has given way, 0..=1: for drawing.
    pub fn sagging(&self) -> f32 {
        self.s.supply as f32
    }

    pub fn process(&mut self, x: &mut [f32]) {
        x.chunks_mut(MAX_BLOCK).for_each(|x| self.block(x));
    }

    fn sound(&self) -> Sound {
        let s = &self.target;
        let v = &VOICES[self.playing as usize];
        let drive = unit(s.drive);
        let at = |[from, to]: [f64; 2]| from + (to - from) * drive;
        let fast = self.sr * OVER as f64;
        Sound {
            first: db(at(v.first)),
            second: db(at(v.second)) * self.gains[self.playing as usize],
            power: db(at(v.power)),
            bright: db(v.bright.1 * (1.0 - drive)),
            thin: rate(1.0 / (std::f64::consts::TAU * at(v.thin)), fast),
            sag: v.sag * (unit(s.sag) + 0.35 * self.age),
            level: db(between(&v.makeup, drive) + clamp(s.level, -24.0, 24.0)),
        }
    }

    fn block(&mut self, x: &mut [f32]) {
        let n = x.len();
        let input = peak(x);
        let s = self.target;
        let wanted = Knobs { bass: unit(s.bass), mid: unit(s.mid), treble: unit(s.treble) };
        let fast = self.sr * OVER as f64;
        let fresh = self.now.is_none();
        let share = if fresh { 1.0 } else { 1.0 - (-(n as f64) / (4.0 * LAG * self.sr)).exp() };
        self.age = dsp_kit::smooth::follow(self.age, unit(self.old), share, 1e-3);
        if fresh {
            self.playing = s.model;
            self.present = 1.0;
            self.knobs = wanted;
            self.net = stack(self.playing, &wanted, fast);
        }
        let to = self.sound();
        let from = self.now.replace(to).unwrap_or(to);
        let step = n as f64 / (MODEL_FADE * self.sr);
        let goal = if self.playing == s.model { (self.present + step).min(1.0) } else { (self.present - step).max(0.0) };
        let (level_from, level_to) = (from.level * self.present, to.level * goal);
        self.present = goal;

        let mut four = [0.0; MAX_BLOCK * OVER];
        let four = &mut four[..n * OVER];
        self.over.up(x, four);
        let whole = four.len() as f64;
        for (i, piece) in four.chunks_mut(PIECE * OVER).enumerate() {
            if self.knobs != wanted {
                let share = 1.0 - (-(piece.len() as f64) / (LAG * fast)).exp();
                let k = &mut self.knobs;
                for (v, to) in [(&mut k.bass, wanted.bass), (&mut k.mid, wanted.mid), (&mut k.treble, wanted.treble)] {
                    *v = dsp_kit::smooth::follow(*v, to, share, 1e-4);
                }
                self.net = stack(self.playing, &self.knobs, fast);
            }
            let start = (i * PIECE * OVER) as f64 / whole;
            let end = start + piece.len() as f64 / whole;
            // One loop for tubes and one for transistors, so that no sample asks which it is.
            if self.playing == AmpModel::SolidState {
                self.run::<false>(piece, &from, &to, [start, end]);
            } else {
                self.run::<true>(piece, &from, &to, [start, end]);
            }
        }
        self.over.down(four, x, Lin::new(level_from, level_to, n));
        if VOICES[self.playing as usize].middle > 0.0 {
            self.middle(x);
        }
        self.s.flush();
        self.tail.feed(input.max(peak(x)).max(self.s.supply * 1e-2), n);
        if self.playing != s.model && goal == 0.0 {
            // The next one starts from rest, unheard.
            self.playing = s.model;
            self.knobs = wanted;
            self.net = stack(s.model, &wanted, fast);
            self.s = State::default();
            let to = self.sound();
            self.now = Some(to);
        }
    }

    /// `part` is the stretch of the block's glide that these samples cover.
    ///
    /// What the amp remembers for milliseconds (bias, charge, supply, iron) moves on once per
    /// frame, the sound itself four times.
    #[inline(always)]
    fn run<const TUBES: bool>(&mut self, x: &mut [f64], from: &Sound, to: &Sound, part: [f64; 2]) {
        let v = &VOICES[self.playing as usize];
        let fast = self.sr * OVER as f64;
        let n = x.len() / OVER;
        let lin = |f: fn(&Sound) -> f64| {
            let (a, b) = (f(from), f(to));
            Lin::new(a + (b - a) * part[0], a + (b - a) * part[1], n)
        };
        let (mut first, mut second, mut power) = (lin(|s| s.first), lin(|s| s.second), lin(|s| s.power));
        let (mut bright, mut thin, mut sag) = (lin(|s| s.bright), lin(|s| s.thin), lin(|s| s.sag));
        let pole = |hz: f64| rate(1.0 / (std::f64::consts::TAU * hz), fast);
        let (bright_c, dc_c, top_c) = (pole(v.bright.0), pole(7.0), pole(v.top * (1.0 - 0.5 * self.age)));
        let lean = v.lean * (1.0 + 0.6 * self.age);
        let slow = |seconds: f64| rate(seconds, self.sr);
        let (drift, fill, drain, droop, recover) = (slow(0.022), slow(0.003), slow(0.06), slow(0.014), slow(0.13));
        let iron_c = std::f64::consts::TAU * v.iron.0 / self.sr;
        let mut s = self.s;
        for x in x.as_chunks_mut::<OVER>().0 {
            let (thin, gain) = (thin.next(), first.next());
            let u = x.map(|x| {
                s.thin += (x - s.thin) * thin;
                (x - s.thin) * gain
            });
            let y = if TUBES {
                // More current through the cathode resistor: the grid sits lower.
                let bias = s.bias;
                let y = each(u, |u| tube(u - bias, 0.4 * lean));
                let current = 0.25 * (y[0].abs() + y[1].abs() + y[2].abs() + y[3].abs());
                s.bias += (0.5 * lean * current - s.bias) * drift;
                y
            } else {
                each(u, chip)
            };
            let (gain, bright) = (second.next(), bright.next());
            let mut u = [0.0; OVER];
            for (u, y) in u.iter_mut().zip(y) {
                let y = self.net.tick(&mut s.stack, y) * gain;
                s.bright += (y - s.bright) * bright_c;
                *u = s.bright + (y - s.bright) * bright;
            }
            let y = if TUBES {
                // Its grid draws current from loud peaks, which charges the capacitor before it.
                let charge = s.charge;
                let u = each(u, |u| u - charge);
                let mut over = 0.0;
                for u in u {
                    over += if u > 0.9 { limit(u - 0.9, 4.0) } else { 0.0 };
                }
                s.charge += if over > 0.0 { (0.25 * v.block * over - s.charge) * fill } else { -s.charge * drain };
                each(u, |u| tube(-u, 1.4 * lean))
            } else {
                each(u, |u| chip(-u))
            };
            let power = power.next();
            let y = y.map(|y| {
                s.dc += (y - s.dc) * dc_c;
                (y - s.dc) * power
            });
            // The supply is lower, and with it the ceiling and the gain.
            let give = 1.0 - 0.45 * sag.next() * s.supply;
            let y = if TUBES {
                // Around 0 both halves are nearly shut, the more the colder they run.
                let cross = v.cross * (1.0 + 2.0 * s.supply);
                let y = each(y, |y| {
                    let y = limit(y - cross * y / (1.0 + 4.0 * y.abs()), 1.5);
                    (y - y * y * y * (4.0 / 27.0)) * give
                });
                let pull = 1.3 * 0.25 * (y[0].abs() + y[1].abs() + y[2].abs() + y[3].abs());
                s.supply += (pull - s.supply) * if pull > s.supply { droop } else { recover };
                y
            } else {
                s.supply += (limit(y[3], 1.0).abs() - s.supply) * recover;
                each(y, |y| chip(y) * give)
            };
            // What the iron takes grows with the cube once it is full: low and loud goes first.
            let was = s.lost;
            s.iron += (0.25 * (y[0] + y[1] + y[2] + y[3]) - was) * iron_c;
            s.lost = s.iron * (1.0 + v.iron.1 * s.iron * s.iron);
            for (i, (x, y)) in x.iter_mut().zip(y).enumerate() {
                let lost = was + (s.lost - was) * (0.25 * i as f64);
                s.top += (y - lost - s.top) * top_c;
                // The second tube has turned the wave over; back again, to agree with the cable.
                *x = -s.top;
            }
        }
        self.s = s;
    }

    /// The passive two-knob stack has no mid control: a broad bell after the amp does it.
    fn middle(&mut self, x: &mut [f32]) {
        let gain = 10f64.powf(18.0 * (self.knobs.mid - 0.5) / 40.0);
        let g = warp(VOICES[self.playing as usize].middle, self.sr);
        let k = 1.0 / (0.8 * gain);
        let a = 1.0 / (1.0 + g * (g + k));
        for x in x {
            let v = f64::from(*x);
            let [s0, s1] = self.s.mid;
            let band = (s0 + (v - s1) * g) * a;
            let low = s1 + band * g;
            self.s.mid = [2.0 * band - s0, 2.0 * low - s1];
            *x = bass_fx::parts::out(v + band * k * (gain * gain - 1.0));
        }
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.over.reset();
        self.s = State::default();
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.08 * self.sr) as usize)
    }
}

impl State {
    fn flush(&mut self) {
        let Self { thin, bias, stack, bright, charge, dc, supply, iron, lost, top, mid } = self;
        [thin, bias, bright, charge, dc, supply, iron, lost, top].into_iter().chain(stack).chain(mid).for_each(flush);
    }
}
