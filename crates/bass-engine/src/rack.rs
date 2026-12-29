//! Everything after the voices: the low split, the effects in their order, pump and output.

use crate::params::{self, delay, dist, eq, fxfilter, hyper, master, phaser, reverb, shifter, squash, Values, RATE_BEATS};
use crate::patch::Fx;
use crate::voice::STEP;
use crate::wobble::soft;
use bass_fx::*;

/// Fade of an effect being switched, and of the rack around a change of order.
const SWITCH: f64 = 0.004;
/// The pump closes this long before the beat, so that it is shut when the kick lands and does not
/// click.
const PUMP_CLOSE: f64 = 0.003;
/// And is shut for this long: a control step, or the beat could fall between two.
const PUMP_SHUT: f64 = 0.0008;
/// Below this a block is silence (-120 dB).
pub const QUIET: f32 = 1e-6;

pub type Side = [f32; STEP];

pub struct Rack {
    dist: [Dist; 2],
    filter: Filter,
    /// The filter in the clean quality.
    over_filter: OverFilter,
    clean: bool,
    squash: Squash,
    hyper: Hyper,
    phaser: Phaser,
    shifter: Shifter,
    eq: Eq,
    delay: Delay,
    reverb: Reverb,
    split: Split,
    /// The clean bus goes through a split of its own: the same delay, so that what is under the
    /// split adds up as it did before.
    clean_split: Split,
    output: Output,
    /// What does not go through the squash waits for it, while that hears ahead.
    waiting: [Wait; 2],
    /// How far they have gone over to being late.
    late: f32,
    seconds: f64,
    /// How far each effect is faded in.
    on: [f32; Fx::COUNT],
    /// How far the input of each is faded in. One with a delay line that got a sound in full from
    /// one moment to the next would give the edge back a delay later.
    fed: [f32; Fx::COUNT],
    /// Resting: idle, and what its lines still held let go.
    resting: [bool; Fx::COUNT],
    splitting: f32,
    /// How much of the lows of the effects bus is left: 1, or 0 when the sub owns them.
    sharing: f32,
    order: [Fx; Fx::COUNT],
    /// Fades out before a new order is taken over, and back in.
    order_gain: f32,
    pump: f32,
    fresh: bool,
    fade_step: f32,
}

impl Rack {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate;
        Self {
            dist: [Dist::new(sr), Dist::new(sr)],
            filter: Filter::new(sr),
            over_filter: OverFilter::new(sr),
            clean: false,
            squash: Squash::new(sr),
            hyper: Hyper::new(sr),
            phaser: Phaser::new(sr),
            shifter: Shifter::new(sr),
            eq: Eq::new(sr),
            delay: Delay::new(sr),
            reverb: Reverb::new(sr),
            split: Split::new(sr),
            clean_split: Split::new(sr),
            output: Output::new(sr),
            waiting: std::array::from_fn(|_| Wait::new(Squash::new(sr).latency())),
            late: 0.0,
            seconds: 1.0 / sr,
            on: [0.0; Fx::COUNT],
            fed: [1.0; Fx::COUNT],
            resting: [false; Fx::COUNT],
            splitting: 0.0,
            sharing: 1.0,
            order: Fx::ALL,
            order_gain: 1.0,
            pump: 1.0,
            fresh: true,
            fade_step: (STEP as f64 / (SWITCH * sr)) as f32,
        }
    }

    /// Forgets all sound; the next step starts with everything where it should be.
    pub fn reset(&mut self) {
        for fx in Fx::ALL {
            self.reset_unit(fx);
        }
        self.split.reset();
        self.clean_split.reset();
        self.output.reset();
        self.waiting.iter_mut().for_each(Wait::reset);
        self.fresh = true;
    }

    /// The other quality of what bends the sound; it starts from nothing.
    pub fn turn(&mut self, clean: bool) {
        self.clean = clean;
        self.dist.iter_mut().for_each(|d| d.set_clean(clean));
        self.output.set_clean(clean);
        self.reset_unit(Fx::Filter);
    }

    /// Frames everything comes later when the squash hears ahead.
    pub fn latency(&self) -> usize {
        self.squash.latency()
    }

    fn reset_unit(&mut self, fx: Fx) {
        match fx {
            Fx::Dist1 => self.dist[0].reset(),
            Fx::Dist2 => self.dist[1].reset(),
            Fx::Filter => {
                self.filter.reset();
                self.over_filter.reset();
            }
            Fx::Squash => self.squash.reset(),
            Fx::Hyper => self.hyper.reset(),
            Fx::Phaser => self.phaser.reset(),
            Fx::Shifter => self.shifter.reset(),
            Fx::Eq => self.eq.reset(),
            Fx::Delay => self.delay.reset(),
            Fx::Reverb => self.reverb.reset(),
        }
    }

    /// Nothing left to ring in the effects that are on.
    pub fn idle(&self) -> bool {
        Fx::ALL.iter().all(|&fx| self.on[fx as usize] == 0.0 || self.unit_idle(fx))
    }

    fn unit_idle(&self, fx: Fx) -> bool {
        match fx {
            Fx::Dist1 => self.dist[0].idle(),
            Fx::Dist2 => self.dist[1].idle(),
            Fx::Filter => if self.clean { self.over_filter.idle() } else { self.filter.idle() },
            Fx::Squash => self.squash.idle(),
            Fx::Hyper => self.hyper.idle(),
            Fx::Phaser => self.phaser.idle(),
            Fx::Shifter => self.shifter.idle(),
            Fx::Eq => self.eq.idle(),
            Fx::Delay => self.delay.idle(),
            Fx::Reverb => self.reverb.idle(),
        }
    }

    pub fn squash_gains(&self) -> [f32; 3] {
        if self.on[Fx::Squash as usize] > 0.0 { self.squash.gains() } else { [0.0; 3] }
    }

    /// One step: `fx` is the sound for the effects, `clean` what goes past them. The result is
    /// left in `fx`. `beat` is the song position at the end of the step; `late` whether the squash
    /// is to hear ahead.
    #[allow(clippy::too_many_arguments)]
    pub fn process(&mut self, v: &Values, order: &[Fx; Fx::COUNT], late: bool, bpm: f64, beat: f64, fx: &mut [Side; 2], clean: &mut [Side; 2]) {
        let m = |o| v[params::MASTER.at(0, o)];
        let fresh = std::mem::take(&mut self.fresh);
        let mut low = [0.0; STEP];
        let share = f32::from(m(master::SUB_ONLY) < 0.5);
        self.keep_low(fresh, m(master::SPLIT) >= 0.5, share, m(master::SPLIT_FREQ), fx, clean, &mut low);

        let goal = f32::from(late);
        let before = if fresh { goal } else { self.late };
        self.late = before + (goal - before).clamp(-self.fade_step, self.fade_step);
        if before > 0.0 || self.late > 0.0 {
            let mut lows = [low, low];
            for (wait, bus) in self.waiting.iter_mut().zip([&mut *clean, &mut lows]) {
                wait.process(bus, before, self.late);
            }
            low = lows[0];
        }

        // A new order fades over: out, swapped, in.
        let gain_before = if fresh { 1.0 } else { self.order_gain };
        if fresh {
            self.order = *order;
            self.order_gain = 1.0;
        } else if self.order != *order {
            if self.order_gain <= 0.0 {
                self.order = *order;
            }
            self.order_gain = (self.order_gain - self.fade_step).max(0.0);
        } else {
            self.order_gain = (self.order_gain + self.fade_step).min(1.0);
        }
        for unit in self.order {
            self.run(unit, fresh, v, late, bpm, fx);
        }
        if gain_before < 1.0 || self.order_gain < 1.0 {
            ramp(fx, gain_before, self.order_gain);
        }

        for (side, dry) in fx.iter_mut().zip(clean.iter()) {
            for ((y, x), low) in side.iter_mut().zip(dry).zip(&low) {
                *y += x + low;
            }
        }

        // The pump belongs to the beat as it will be heard.
        let beat = if late { beat - self.latency() as f64 * self.seconds * bpm / 60.0 } else { beat };
        let pump = pump_gain(m(master::PUMP), RATE_BEATS[m(master::PUMP_RATE) as usize], f64::from(m(master::PUMP_TIME)), bpm, beat);
        let before = if fresh { pump } else { self.pump };
        self.pump = pump;
        if before < 1.0 || pump < 1.0 {
            ramp(fx, before, pump);
        }
        self.output.set(&OutputSettings { volume: m(master::VOLUME), width: m(master::WIDTH), clip: m(master::CLIP) });
        self.output.set_middle(m(master::SPLIT_FREQ), self.splitting);
        let [l, r] = fx;
        self.output.process(l, r);
    }

    /// Takes the low end out of both buses, in mono, into `low`; `share` is how much of that of
    /// the effects bus is to stay.
    fn keep_low(&mut self, fresh: bool, on: bool, share: f32, freq: f32, fx: &mut [Side; 2], clean: &mut [Side; 2], low: &mut Side) {
        let before = if fresh { f32::from(on) } else { self.splitting };
        let goal = f32::from(on);
        let now = if fresh { goal } else { before + (goal - before).clamp(-self.fade_step, self.fade_step) };
        self.splitting = now;
        let had = if fresh || before == 0.0 { share } else { self.sharing };
        self.sharing = had + (share - had).clamp(-self.fade_step, self.fade_step);
        let shares = [(soft(had), soft(self.sharing)), (1.0, 1.0)];
        if before == 0.0 && now == 0.0 {
            return;
        }
        if before == 0.0 {
            self.split.reset();
            self.clean_split.reset();
        }
        for ((split, bus), (from, to)) in [(&mut self.split, fx), (&mut self.clean_split, clean)].into_iter().zip(shares) {
            let dry = *bus;
            let mut part = [0.0; STEP];
            split.set(&SplitSettings { freq });
            let [l, r] = bus;
            split.process(l, r, &mut part);
            if before < 1.0 || now < 1.0 {
                crossfade(bus, &dry, before, now);
                fade(&mut part, before, now);
            }
            if from < 1.0 || to < 1.0 {
                fade(&mut part, from, to);
            }
            low.iter_mut().zip(&part).for_each(|(y, x)| *y += x);
        }
    }

    fn run(&mut self, unit: Fx, fresh: bool, v: &Values, late: bool, bpm: f64, bus: &mut [Side; 2]) {
        let (block, copy) = unit.block();
        let first = block.at(copy, 0);
        let p = &v[first..first + block.len()];
        // Every effect has its switch first.
        let goal = f32::from(p[0] >= 0.5);
        let n = unit as usize;
        let before = if fresh { goal } else { self.on[n] };
        let now = if fresh { goal } else { before + (goal - before).clamp(-self.fade_step, self.fade_step) };
        self.on[n] = now;
        if before == 0.0 && now == 0.0 {
            return;
        }
        if fresh || before == 0.0 {
            self.reset_unit(unit);
            self.fed[n] = f32::from(fresh);
            self.resting[n] = false;
        }
        if self.unit_idle(unit) && quiet(bus) {
            // Echoes from further back than the unit reads now must not come up again when it
            // is made longer.
            if !self.resting[n] && matches!(unit, Fx::Delay | Fx::Reverb | Fx::Filter) {
                self.reset_unit(unit);
            }
            self.resting[n] = true;
            return;
        }
        self.resting[n] = false;
        let fed = self.fed[n];
        self.fed[n] = (fed + self.fade_step).min(1.0);
        let dry = *bus;
        if fed < 1.0 {
            ramp(bus, soft(fed), soft(self.fed[n]));
        }
        let input = *bus;
        let [l, r] = bus;
        if unit == Fx::Squash {
            // Whether it hears ahead is the knob's to say, not a modulator's.
            self.squash.set_catch(if late { p[squash::CATCH].max(1e-3) } else { 0.0 });
            self.squash.set_tilt(p[squash::TILT]);
        } else if matches!(unit, Fx::Dist1 | Fx::Dist2) {
            self.dist[copy].set_band(DistBand::from_index(p[dist::BAND] as usize));
        }
        macro_rules! play {
            ($unit:expr, $settings:expr) => {{
                $unit.set(&$settings);
                $unit.process(l, r);
            }};
        }
        match unit {
            Fx::Dist1 | Fx::Dist2 => play!(
                self.dist[copy],
                DistSettings {
                    kind: DistKind::from_index(p[dist::KIND] as usize),
                    drive: p[dist::DRIVE],
                    bias: p[dist::BIAS],
                    tone: p[dist::TONE],
                    mix: p[dist::MIX],
                    lowcut: p[dist::LOWCUT],
                }
            ),
            Fx::Filter => {
                let settings = FilterSettings {
                    kind: FilterKind::from_index(p[fxfilter::KIND] as usize),
                    cutoff: p[fxfilter::CUTOFF],
                    reso: p[fxfilter::RESO],
                    drive: p[fxfilter::DRIVE],
                    morph: p[fxfilter::MORPH],
                    mix: p[fxfilter::MIX],
                    level: 0.0,
                };
                if self.clean { play!(self.over_filter, settings) } else { play!(self.filter, settings) }
            }
            Fx::Squash => play!(
                self.squash,
                SquashSettings {
                    depth: p[squash::DEPTH],
                    up: p[squash::UP],
                    down: p[squash::DOWN],
                    time: p[squash::TIME],
                    low: p[squash::LOW],
                    mid: p[squash::MID],
                    high: p[squash::HIGH],
                }
            ),
            Fx::Hyper => play!(
                self.hyper,
                HyperSettings { rate: p[hyper::RATE], detune: p[hyper::DETUNE], size: p[hyper::SIZE], mix: p[hyper::MIX] }
            ),
            Fx::Phaser => play!(
                self.phaser,
                PhaserSettings {
                    kind: PhaserKind::from_index(p[phaser::KIND] as usize),
                    rate: p[phaser::RATE],
                    depth: p[phaser::DEPTH],
                    center: p[phaser::CENTER],
                    feedback: p[phaser::FEEDBACK],
                    mix: p[phaser::MIX],
                }
            ),
            Fx::Shifter => play!(
                self.shifter,
                ShifterSettings { shift: p[shifter::SHIFT], feedback: p[shifter::FEEDBACK], mix: p[shifter::MIX] }
            ),
            Fx::Eq => play!(
                self.eq,
                EqSettings {
                    low_freq: p[eq::LOW_FREQ],
                    low: p[eq::LOW],
                    mid_freq: p[eq::MID_FREQ],
                    mid: p[eq::MID],
                    mid_q: p[eq::MID_Q],
                    high_freq: p[eq::HIGH_FREQ],
                    high: p[eq::HIGH],
                }
            ),
            Fx::Delay => play!(
                self.delay,
                DelaySettings {
                    time: (RATE_BEATS[p[delay::TIME] as usize] * 60.0 / bpm) as f32,
                    feedback: p[delay::FEEDBACK],
                    pingpong: p[delay::PINGPONG],
                    tone: p[delay::TONE],
                    duck: p[delay::DUCK],
                    mix: p[delay::MIX],
                }
            ),
            Fx::Reverb => play!(
                self.reverb,
                ReverbSettings {
                    size: p[reverb::SIZE],
                    decay: p[reverb::DECAY],
                    damp: p[reverb::DAMP],
                    lowcut: p[reverb::LOWCUT],
                    duck: p[reverb::DUCK],
                    mix: p[reverb::MIX],
                }
            ),
        }
        if before < 1.0 || now < 1.0 || fed < 1.0 {
            add_difference(bus, &input, &dry, soft(before), soft(now));
        }
    }
}

/// Holds a sound back by a fixed number of frames, or lets it through.
struct Wait {
    line: Vec<[f32; 2]>,
    at: usize,
}

impl Wait {
    fn new(frames: usize) -> Self {
        Self { line: vec![[0.0; 2]; frames.max(1)], at: 0 }
    }
    fn reset(&mut self) {
        self.line.fill([0.0; 2]);
    }
    /// `from` to `to` is how much of it is late, 0..=1.
    fn process(&mut self, bus: &mut [Side; 2], from: f32, to: f32) {
        let [l, r] = bus;
        let step = (to - from) / STEP as f32;
        for (i, (l, r)) in l.iter_mut().zip(r).enumerate() {
            let held = std::mem::replace(&mut self.line[self.at], [*l, *r]);
            self.at = if self.at + 1 == self.line.len() { 0 } else { self.at + 1 };
            let share = from + step * (i + 1) as f32;
            *l += (held[0] - *l) * share;
            *r += (held[1] - *r) * share;
        }
    }
}

/// How far the pump lets the sound through at `beat`.
fn pump_gain(depth: f32, beats: f64, time_ms: f64, bpm: f64, beat: f64) -> f32 {
    if depth <= 0.0 {
        return 1.0;
    }
    let seconds = 60.0 / bpm;
    let since = (beat / beats + crate::lfo::HAIR).rem_euclid(1.0) * beats * seconds;
    let until = beats * seconds - since;
    let open = soft((since * 1000.0 / time_ms).min(1.0) as f32).min(((until - PUMP_SHUT) / PUMP_CLOSE).clamp(0.0, 1.0) as f32);
    1.0 - depth * (1.0 - open)
}

pub fn quiet(bus: &[Side; 2]) -> bool {
    bus.iter().flatten().all(|x| x.abs() < QUIET)
}

fn fade(x: &mut Side, from: f32, to: f32) {
    let step = (to - from) / STEP as f32;
    for (i, x) in x.iter_mut().enumerate() {
        *x *= from + step * (i + 1) as f32;
    }
}

pub fn ramp(bus: &mut [Side; 2], from: f32, to: f32) {
    for side in bus {
        fade(side, from, to);
    }
}

/// `wet` becomes `dry` plus what the effect made of its `input`, by `from` to `to`: with all of
/// the input that is a mix of dry and wet, with none of it the dry sound.
fn add_difference(wet: &mut [Side; 2], input: &[Side; 2], dry: &[Side; 2], from: f32, to: f32) {
    let step = (to - from) / STEP as f32;
    for ((wet, input), dry) in wet.iter_mut().zip(input).zip(dry) {
        for (i, ((y, x), d)) in wet.iter_mut().zip(input).zip(dry).enumerate() {
            *y = d + (*y - x) * (from + step * (i + 1) as f32);
        }
    }
}

/// `wet` becomes a mix of `dry` and itself, going from `from` to `to` (0 dry, 1 wet).
fn crossfade(wet: &mut [Side; 2], dry: &[Side; 2], from: f32, to: f32) {
    let step = (to - from) / STEP as f32;
    for (wet, dry) in wet.iter_mut().zip(dry) {
        for (i, (y, x)) in wet.iter_mut().zip(dry).enumerate() {
            *y = x + (*y - x) * (from + step * (i + 1) as f32);
        }
    }
}
