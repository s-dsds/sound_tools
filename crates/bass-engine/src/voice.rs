//! One note: its modulators, oscillators and filters.

use crate::env::Env;
use crate::gen::{Noise, Sub};
use crate::lfo::{Lfo, Time};
use crate::matrix::{Knobs, Sources, Stage};
use crate::params::{self, env, filter, lfo, noise, osc, sub, voice, Values, ENV, FILTER, LFO, NOISE, OSC, SUB, VOICE};
use crate::patch::{Source, LFOS, OSCS};
use crate::program::Program;
use crate::wobble::{soft, Rng};
use bass_fx::{FilterKind, FilterSettings};
use wavetable::{FmMode, Osc, OscTarget, Warp};

/// Host frames of a control step, and the same at the voices' doubled rate.
pub const STEP: usize = 32;
pub const OVER: usize = 2 * STEP;

/// Loudness of a source at Level 100 %: room for a few of them together.
const LEVEL: f32 = 0.7;
/// What reaches each filter from a source sent to both.
const BOTH: f32 = 0.707;
/// Fade of a voice that is stolen, retriggered or choked.
const FADE: f64 = 0.003;
/// Drift at 100 %, in semitones either way, and how long it takes to get somewhere else.
const DRIFT: f32 = 0.25;
const DRIFT_TIME: f64 = 0.4;

pub type Block = [f32; OVER];
pub type Pair = [Block; 2];
pub const SILENCE: Pair = [[0.0; OVER]; 2];

/// What voices are mixed into.
pub struct Buses {
    pub fx: Pair,
    pub clean: Pair,
}

/// What a step looks like from inside a voice.
pub struct Context<'a> {
    pub time: Time,
    pub program: &'a Program,
    pub knobs: &'a Knobs,
    /// The sources all voices share, at their places; the rest is not read.
    pub shared: &'a Sources,
    pub sample_rate: f64,
}

/// The shared sources, worked out by the engine.
pub const SHARED: [Source; 14] = {
    use Source::*;
    [Wobble, Steps, Chaos, Macro1, Macro2, Macro3, Macro4, Macro5, Macro6, Macro7, Macro8, ModWheel, PitchBend, Pressure]
};

pub struct Voice {
    /// Sounding, or about to.
    pub active: bool,
    pub key: u8,
    /// The key is down.
    pub gate: bool,
    /// Nothing rendered yet.
    pub fresh: bool,
    /// Counts notes, to find the oldest.
    pub stamp: u64,
    /// Fading out after a cut: 1 to 0.
    fade: Option<f32>,
    /// The key was let go before the note got to sound: it still gets its first step.
    release: bool,
    velocity: f32,
    glide_from: f32,
    /// 0..=1 through the glide.
    glide: f32,
    /// Where the pitch is, in keys.
    pub pitch: f32,
    envs: [Env; env::COPIES],
    pub lfos: [Lfo; LFOS],
    pub sources: Sources,
    /// Every parameter as this voice hears it.
    pub values: Values,
    oscs: [Osc; OSCS],
    playing: [bool; OSCS],
    sub: Sub,
    sub_gain: f32,
    noise: Noise,
    noise_gain: [f32; 2],
    filters: [bass_fx::Filter; filter::COPIES],
    filtering: [bool; filter::COPIES],
    routing: f32,
    drift: [(f32, f32); OSCS],
    drift_phase: f64,
    rng: Rng,
    amp: f32,
}

impl Voice {
    pub fn new(sample_rate: f64) -> Self {
        let rate = 2.0 * sample_rate;
        Self {
            active: false,
            key: 36,
            gate: false,
            fresh: false,
            stamp: 0,
            fade: None,
            release: false,
            velocity: 1.0,
            glide_from: 36.0,
            glide: 1.0,
            pitch: 36.0,
            envs: Default::default(),
            lfos: Default::default(),
            sources: [0.0; Source::COUNT],
            values: params::defaults(),
            oscs: std::array::from_fn(|_| Osc::new(rate)),
            playing: [false; OSCS],
            sub: Sub::default(),
            sub_gain: 0.0,
            noise: Noise::new(rate),
            noise_gain: [0.0; 2],
            filters: std::array::from_fn(|_| bass_fx::Filter::new(rate)),
            filtering: [false; filter::COPIES],
            routing: 0.0,
            drift: Default::default(),
            drift_phase: 0.0,
            rng: Rng::new(0),
            amp: 0.0,
        }
    }

    /// Back to nothing, keeping its memory.
    pub fn clear(&mut self) {
        self.active = false;
        self.gate = false;
        self.fresh = false;
        self.fade = None;
        self.envs = Default::default();
        self.lfos = Default::default();
        self.sources = [0.0; Source::COUNT];
        self.amp = 0.0;
    }

    /// Whether it is on its way out after a cut.
    pub fn cut(&self) -> bool {
        self.fade.is_some()
    }

    /// Loudness now, for choosing which voice to give up.
    pub fn loudness(&self) -> f32 {
        self.amp * self.fade.unwrap_or(1.0)
    }

    /// Starts note number `count`. `from` is the pitch to glide from.
    pub fn start(&mut self, key: u8, velocity: f32, from: Option<f32>, count: u64) {
        self.clear();
        self.active = true;
        self.fresh = true;
        self.gate = true;
        self.release = false;
        self.key = key;
        self.velocity = velocity;
        self.stamp = count;
        self.pitch = from.unwrap_or(f32::from(key));
        self.glide_from = self.pitch;
        self.glide = 0.0;
        self.rng = Rng::new(count.wrapping_mul(0x2545_F491_4F6C_DD1D));
        self.sources[Source::Velocity.index()] = velocity;
        self.sources[Source::Random.index()] = self.rng.bipolar();
        self.sources[Source::Alternate.index()] = (count % 2) as f32;
        self.set_key(key);
        for e in &mut self.envs {
            e.start();
        }
    }

    fn set_key(&mut self, key: u8) {
        self.key = key;
        self.sources[Source::Key.index()] = ((f32::from(key) - 36.0) / 60.0).clamp(-1.0, 1.0);
    }

    /// Another key without a new note.
    pub fn slide(&mut self, key: u8, glide: bool) {
        self.set_key(key);
        self.glide_from = if glide { self.pitch } else { f32::from(key) };
        self.glide = 0.0;
        self.gate = true;
        self.release = false;
    }

    pub fn let_go(&mut self) {
        self.gate = false;
        if self.fresh {
            self.release = true;
            return;
        }
        for e in &mut self.envs {
            e.release();
        }
    }

    pub fn cut_off(&mut self) {
        self.gate = false;
        if self.fresh {
            // Not heard yet: nothing to fade.
            self.clear();
        } else if self.active && self.fade.is_none() {
            self.fade = Some(1.0);
        }
    }

    /// Moves the modulators on to the end of `time` and works out every parameter.
    pub fn control(&mut self, cx: &Context, time: &Time) {
        let Self { sources, values, .. } = self;
        for s in SHARED {
            sources[s.index()] = cx.shared[s.index()];
        }
        *values = cx.knobs.values;
        let (matrix, ranges, positions) = (&cx.program.matrix, cx.knobs.ranges(), &cx.knobs.positions);
        for (i, e) in self.envs.iter_mut().enumerate() {
            matrix.apply(Stage::ENVS[i], ranges, positions, sources, values);
            let first = ENV.at(i, 0);
            sources[Source::Env1.index() + i] = e.advance((time.seconds * 1000.0) as f32, &values[first..first + env::COUNT]);
        }
        for i in (0..LFOS).rev() {
            matrix.apply(Stage::LFOS[i], ranges, positions, sources, values);
            let first = LFO.at(i, 0);
            sources[Source::Lfo1.index() + i] = self.lfos[i].advance(time, &values[first..first + lfo::COUNT], &cx.program.lfos[i]);
        }
        matrix.apply(Stage::Voice, ranges, positions, sources, values);
    }

    /// The pitch, `seconds` later: a glide takes its time whatever the distance.
    fn move_pitch(&mut self, seconds: f64) {
        let ms = self.values[VOICE.at(0, voice::GLIDE)];
        // At its shortest a glide is no glide.
        self.glide = if ms <= 1.001 { 1.0 } else { (self.glide + (seconds * 1000.0) as f32 / ms).min(1.0) };
        let to = f32::from(self.key);
        self.pitch = if self.glide >= 1.0 { to } else { self.glide_from + (to - self.glide_from) * self.glide };
    }

    fn move_drift(&mut self, seconds: f64) {
        self.drift_phase += seconds / DRIFT_TIME;
        if self.drift_phase >= 1.0 {
            self.drift_phase = self.drift_phase.fract();
            for d in &mut self.drift {
                *d = (d.1, self.rng.bipolar());
            }
        }
    }

    /// The note as the modulation has it, in keys, before octaves.
    pub fn note(&self) -> f32 {
        let bend = self.sources[Source::PitchBend.index()] * self.values[VOICE.at(0, voice::BEND)];
        self.pitch + bend + self.values[VOICE.at(0, voice::TUNE)]
    }

    fn osc_target(&self, i: usize, highest: f32) -> OscTarget {
        let p = &self.values[OSC.at(i, 0)..OSC.at(i, 0) + osc::COUNT];
        let drift = self.values[VOICE.at(0, voice::DRIFT)];
        let wander = if drift > 0.0 {
            let (a, b) = self.drift[i];
            (a + (b - a) * soft(self.drift_phase as f32)) * drift * DRIFT
        } else {
            0.0
        };
        let level = level(p[osc::LEVEL]);
        let [l, r] = pan(p[osc::PAN]);
        OscTarget {
            hz: hz(self.note() + 12.0 * p[osc::OCTAVE] + p[osc::PITCH] + wander).min(highest),
            pos: p[osc::POS],
            warp: Warp::from_index(p[osc::WARP_MODE] as usize),
            warp_amount: p[osc::WARP],
            fm_mode: FmMode::from_index(p[osc::FM_MODE] as usize),
            fm: p[osc::FM],
            unison: p[osc::UNISON] as u8,
            detune: p[osc::DETUNE],
            spread: p[osc::SPREAD],
            gain: [level * l, level * r],
        }
    }

    fn filter_settings(&self, i: usize) -> FilterSettings {
        let p = &self.values[FILTER.at(i, 0)..FILTER.at(i, 0) + filter::COUNT];
        FilterSettings {
            kind: FilterKind::from_index(p[filter::KIND] as usize),
            cutoff: p[filter::CUTOFF] * ((self.note() - 36.0) / 12.0 * p[filter::KEY]).exp2(),
            reso: p[filter::RESO],
            drive: p[filter::DRIVE],
            morph: p[filter::MORPH],
            mix: p[filter::MIX],
            level: p[filter::LEVEL],
        }
    }

    /// Plays one control step into the buses.
    pub fn render(&mut self, cx: &Context, buses: &mut Buses) {
        let highest = (0.45 * cx.sample_rate) as f32;
        let fresh = self.fresh;
        if fresh {
            // Where everything is at the very first sample; the step then moves on from there.
            self.control(cx, &cx.time.start());
            for d in &mut self.drift {
                *d = (self.rng.bipolar(), self.rng.bipolar());
            }
            self.drift_phase = 0.0;
            self.move_pitch(0.0);
            self.noise.start();
            self.playing = [false; OSCS];
            self.filtering = [false; filter::COPIES];
            for f in &mut self.filters {
                f.reset();
            }
            self.routing = self.values[VOICE.at(0, voice::ROUTING)];
            self.start_sources(highest);
        }
        self.control(cx, &cx.time);
        self.move_pitch(cx.time.seconds);
        self.move_drift(cx.time.seconds);

        let mut bus = [SILENCE; 4];
        let mut used = [false; 4];
        self.play_sources(cx, fresh, highest, &mut bus, &mut used);
        self.play_filters(fresh, &mut bus, &mut used);

        // Loudness: envelope 1, velocity, and the fade of a voice that was cut.
        let amount = self.values[VOICE.at(0, voice::VELOCITY)];
        let velocity = 1.0 - amount + amount * self.velocity * self.velocity;
        let envelope = self.sources[Source::Env1.index()];
        let fade = match &mut self.fade {
            Some(f) => {
                *f = (*f - (cx.time.seconds / FADE) as f32).max(0.0);
                soft(*f)
            }
            None => 1.0,
        };
        let to = envelope * velocity * fade;
        let step = (to - self.amp) / OVER as f32;
        let [_, _, fx, clean] = &bus;
        for (used, from, into) in [(used[2], fx, &mut buses.fx), (used[3], clean, &mut buses.clean)] {
            if used {
                for (from, into) in from.iter().zip(into) {
                    for (i, (x, y)) in from.iter().zip(into).enumerate() {
                        *y += x * (self.amp + step * (i + 1) as f32);
                    }
                }
            }
        }
        self.amp = to;
        self.fresh = false;
        if std::mem::take(&mut self.release) {
            self.let_go();
        }
        if self.fade == Some(0.0) || (self.envs[0].done() && self.amp == 0.0) {
            self.active = false;
            self.gate = false;
            self.fade = None;
        }
    }

    fn start_sources(&mut self, highest: f32) {
        self.sub.start(self.sub_hz(highest), self.values[SUB.at(0, sub::HARMONICS)]);
        self.sub_gain = self.sub_level();
        self.noise_gain = self.noise_level();
    }

    fn sub_hz(&self, highest: f32) -> f32 {
        hz(self.note() + 12.0 * self.values[SUB.at(0, sub::OCTAVE)]).min(highest)
    }
    fn sub_level(&self) -> f32 {
        let v = |o| self.values[SUB.at(0, o)];
        if v(sub::ON) >= 0.5 { level(v(sub::LEVEL)) } else { 0.0 }
    }
    fn noise_level(&self) -> [f32; 2] {
        let v = |o| self.values[NOISE.at(0, o)];
        if v(noise::ON) < 0.5 {
            return [0.0; 2];
        }
        pan(v(noise::PAN)).map(|g| g * level(v(noise::LEVEL)))
    }

    /// Noise, sub, oscillators 3, 2, 1: each can modulate the ones after it.
    fn play_sources(&mut self, cx: &Context, fresh: bool, highest: f32, bus: &mut [Pair; 4], used: &mut [bool; 4]) {
        let rate = 2.0 * cx.sample_rate as f32;
        let mut noise_wave = [0.0; OVER];
        let mut sub_wave = [0.0; OVER];
        let mut waves = [[0.0; OVER]; OSCS];

        let noise_on = self.values[NOISE.at(0, noise::ON)] >= 0.5;
        let gain = self.noise_level();
        if noise_on || self.noise_gain != [0.0; 2] {
            let v = |o| self.values[NOISE.at(0, o)];
            self.noise.render(v(noise::KIND) as usize, v(noise::COLOR), hz(self.note()), &mut noise_wave);
            mix(&noise_wave, self.noise_gain, gain, v(noise::ROUTE) as usize, bus, used);
        }
        self.noise_gain = gain;

        let sub_on = self.values[SUB.at(0, sub::ON)] >= 0.5;
        let gain = self.sub_level();
        if sub_on || self.sub_gain != 0.0 {
            let hz = self.sub_hz(highest);
            let v = |o| self.values[SUB.at(0, o)];
            self.sub.render(v(sub::SHAPE) as usize, hz, v(sub::HARMONICS), rate, &mut sub_wave);
            mix(&sub_wave, [self.sub_gain; 2], [gain; 2], v(sub::ROUTE) as usize, bus, used);
        }
        self.sub_gain = gain;

        for i in (0..OSCS).rev() {
            let on = self.values[OSC.at(i, osc::ON)] >= 0.5;
            if !on && !self.playing[i] {
                continue;
            }
            let mut target = self.osc_target(i, highest);
            if !self.playing[i] {
                let mut first = target;
                if !fresh {
                    // Turned on in the middle of a note: fades in from nothing.
                    first.gain = [0.0; 2];
                }
                let v = |o| self.values[OSC.at(i, o)];
                let seed = self.rng.next();
                self.oscs[i].start(&first, v(osc::PHASE), v(osc::PHASE_RAND), seed);
            }
            if !on {
                target.gain = [0.0; 2];
            }
            self.playing[i] = on;
            let source = self.values[OSC.at(i, osc::FM_SOURCE)] as usize;
            let (before, after) = waves.split_at_mut(i + 1);
            let fm: Option<&[f32]> = match source {
                s if s < OSCS => (s > i && self.playing[s]).then(|| &after[s - i - 1][..]),
                3 => sub_on.then_some(&sub_wave),
                _ => noise_on.then_some(&noise_wave),
            };
            let route = self.values[OSC.at(i, osc::ROUTE)] as usize;
            let table = &cx.program.tables[i];
            if route == 2 {
                let mut both = SILENCE;
                let [l, r] = &mut both;
                self.oscs[i].render(table, &target, fm, [l, r], &mut before[i]);
                for b in 0..2 {
                    used[b] = true;
                    for (from, into) in both.iter().zip(&mut bus[b]) {
                        from.iter().zip(into).for_each(|(x, y)| *y += BOTH * x);
                    }
                }
            } else {
                let b = bus_of(route);
                used[b] = true;
                let [l, r] = &mut bus[b];
                self.oscs[i].render(table, &target, fm, [l, r], &mut before[i]);
            }
        }
    }

    /// Filter 1 and 2 into the effects bus; Filter Routing sends the first into the second.
    fn play_filters(&mut self, fresh: bool, bus: &mut [Pair; 4], used: &mut [bool; 4]) {
        let from = self.routing;
        let to = self.values[VOICE.at(0, voice::ROUTING)];
        self.routing = to;
        let [first, second, fx, _] = bus;
        if used[0] {
            self.filter(0, fresh, first);
            let serial = from > 0.0 || to > 0.0;
            for ((x, y2), y) in first.iter().zip(second.iter_mut()).zip(fx.iter_mut()) {
                if !serial {
                    x.iter().zip(y).for_each(|(x, y)| *y += x);
                    continue;
                }
                for (i, ((x, y2), y)) in x.iter().zip(y2).zip(y).enumerate() {
                    let s = from + (to - from) * i as f32 / OVER as f32;
                    *y2 += x * s;
                    *y += x * (1.0 - s);
                }
            }
            used[1] |= serial;
            used[2] = true;
        }
        if used[1] {
            self.filter(1, fresh, second);
            for (x, y) in second.iter().zip(fx) {
                x.iter().zip(y).for_each(|(x, y)| *y += x);
            }
            used[2] = true;
        }
    }

    fn filter(&mut self, i: usize, fresh: bool, bus: &mut Pair) {
        let on = self.values[FILTER.at(i, filter::ON)] >= 0.5;
        if !on && !self.filtering[i] {
            return;
        }
        let mut settings = self.filter_settings(i);
        if on != self.filtering[i] && !fresh {
            // Switched during a note: one step unfiltered to come from, or to leave to.
            if on {
                self.filters[i].reset();
            }
            settings.mix = 0.0;
            settings.level = 0.0;
        }
        self.filtering[i] = on;
        self.filters[i].set(&settings);
        let [l, r] = bus;
        self.filters[i].process(l, r);
    }
}

/// Which of the four buses a route leads to; "Both" is handled by the caller.
fn bus_of(route: usize) -> usize {
    match route {
        0 => 0,
        1 => 1,
        3 => 2,
        _ => 3,
    }
}

/// Adds a mono wave to the buses of `route`, its gain gliding.
fn mix(wave: &Block, from: [f32; 2], to: [f32; 2], route: usize, bus: &mut [Pair; 4], used: &mut [bool; 4]) {
    let (buses, scale) = if route == 2 { (0..2, BOTH) } else { (bus_of(route)..bus_of(route) + 1, 1.0) };
    for b in buses {
        used[b] = true;
        for (side, out) in bus[b].iter_mut().enumerate() {
            let step = (to[side] - from[side]) / OVER as f32;
            for (i, (x, y)) in wave.iter().zip(out).enumerate() {
                *y += x * scale * (from[side] + step * (i + 1) as f32);
            }
        }
    }
}

fn level(knob: f32) -> f32 {
    LEVEL * knob * knob
}

/// Gains of the sides, equally loud all the way and 1 in the middle.
fn pan(p: f32) -> [f32; 2] {
    let (s, c) = ((p + 1.0) * std::f32::consts::FRAC_PI_4).sin_cos();
    [c * std::f32::consts::SQRT_2, s * std::f32::consts::SQRT_2]
}

/// Frequency of a key; keys may lie anywhere.
pub fn hz(key: f32) -> f32 {
    (440.0 * ((key - 69.0) / 12.0).exp2()).max(1.0)
}
