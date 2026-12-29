//! One note: its modulators, oscillators and filters.

use crate::env::Env;
use crate::gen::{Noise, Sub};
use crate::lfo::{Lfo, Time};
use crate::fade::{deposit, pan, Fade, Ghost, Leaving, Wiring};
pub use crate::fade::{Pair, OVER, SILENCE, STEP};
use crate::matrix::{Knobs, Signals, Stage};
use crate::params::{self, env, filter, lfo, noise, osc, sub, voice, Values, ENV, FILTER, LFO, NOISE, OSC, SUB, VOICE};
use crate::patch::{Source, LFOS, OSCS};
use crate::program::Program;
use crate::wobble::{soft, Rng};
use bass_fx::{FilterKind, FilterSettings};
use wavetable::{FmMode, Osc, OscTarget, Warp};

/// Loudness of a source at Level 100 %: room for a few of them together.
const LEVEL: f32 = 0.7;
/// Fade of a voice that is stolen, retriggered or choked.
const FADE: f64 = 0.003;
/// Fade of a filter being switched.
const SWITCH: f64 = 0.004;
/// Drift at 100 %, in semitones either way, and how long it takes to get somewhere else.
const DRIFT: f32 = 0.25;
const DRIFT_TIME: f64 = 0.4;

/// What voices are mixed into.
pub struct Buses {
    pub fx: Pair,
    pub clean: Pair,
}

/// What a step looks like from inside a voice.
pub struct Context<'a> {
    pub time: Time,
    pub program: &'a Program,
    /// The program before, for the wavetables that are fading out.
    pub before: &'a Program,
    /// Oscillators whose wavetable is another one from this step on.
    pub changed: [bool; OSCS],
    /// A new program waits for the fades to end: no new ones now.
    pub waiting: bool,
    pub knobs: &'a Knobs,
    /// The sources all voices share, at their places; the rest is not read.
    pub shared: &'a Signals,
    pub sample_rate: f64,
    /// The rate the voices work at, two or four times that.
    pub rate: f64,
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
    pub signals: Signals,
    /// Every parameter as this voice hears it.
    pub values: Values,
    oscs: [Osc; OSCS],
    playing: [bool; OSCS],
    /// How each oscillator is connected, and what it was before while that fades out.
    wiring: [Wiring; OSCS],
    ghosts: [Option<Ghost>; OSCS],
    sub: Sub,
    sub_gain: f32,
    /// Shape and route of the sub, and the ones before while they fade out.
    sub_way: (usize, usize),
    sub_leaving: Option<Leaving<(usize, usize)>>,
    /// The one playing, and the one for the other quality.
    noise: [Noise; 2],
    noise_gain: [f32; 2],
    noise_route: usize,
    noise_leaving: Option<Leaving<usize>>,
    pub(crate) filters: [bass_fx::Filter; filter::COPIES],
    /// Those of the other quality.
    resting: [bass_fx::Filter; filter::COPIES],
    /// How far each filter is switched on, and how far its input is let in: a comb handed a sound
    /// in full from one moment to the next would give the edge back a delay later.
    pub(crate) filtering: [f32; filter::COPIES],
    pub(crate) fed: [f32; filter::COPIES],
    pub(crate) routing: f32,
    drift: [(f32, f32); OSCS],
    drift_phase: f64,
    rng: Rng,
    amp: f32,
}

impl Voice {
    /// `clean_rate` is the rate it works at in the clean quality.
    pub fn new(sample_rate: f64, clean_rate: f64) -> Self {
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
            signals: Signals::default(),
            values: params::defaults(),
            oscs: std::array::from_fn(|_| Osc::new(rate)),
            playing: [false; OSCS],
            wiring: Default::default(),
            ghosts: Default::default(),
            sub_way: (0, 0),
            sub_leaving: None,
            noise_route: 0,
            noise_leaving: None,
            fed: [1.0; filter::COPIES],
            sub: Sub::default(),
            sub_gain: 0.0,
            noise: [Noise::new(rate), Noise::new(clean_rate)],
            noise_gain: [0.0; 2],
            filters: std::array::from_fn(|_| bass_fx::Filter::new(rate)),
            resting: std::array::from_fn(|_| {
                let mut filter = bass_fx::Filter::new(clean_rate);
                filter.set_clean(true);
                filter
            }),
            filtering: [0.0; filter::COPIES],
            routing: 0.0,
            drift: Default::default(),
            drift_phase: 0.0,
            rng: Rng::new(0),
            amp: 0.0,
        }
    }

    /// Goes over to the other quality, which works at `rate`. The note goes on, but its filters
    /// start from nothing: to be done while nothing is heard.
    pub fn turn(&mut self, clean: bool, rate: f64) {
        self.oscs.iter_mut().for_each(|o| o.set_clean(clean, rate));
        std::mem::swap(&mut self.filters, &mut self.resting);
        self.filters.iter_mut().for_each(bass_fx::Filter::reset);
        self.noise.swap(0, 1);
        self.noise[0].start();
        self.ghosts = Default::default();
    }

    /// Back to nothing, keeping its memory.
    pub fn clear(&mut self) {
        self.active = false;
        self.gate = false;
        self.fresh = false;
        self.fade = None;
        self.envs = Default::default();
        self.lfos = Default::default();
        self.signals = Signals::default();
        self.ghosts = Default::default();
        (self.sub_leaving, self.noise_leaving) = (None, None);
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
        self.signals.set(Source::Velocity, velocity);
        let random = self.rng.bipolar();
        self.signals.set(Source::Random, random);
        self.signals.set(Source::Alternate, (count % 2) as f32);
        self.set_key(key);
        for e in &mut self.envs {
            e.start();
        }
    }

    fn set_key(&mut self, key: u8) {
        self.key = key;
        self.signals.set(Source::Key, ((f32::from(key) - 36.0) / 60.0).clamp(-1.0, 1.0));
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
        let Self { signals, values, .. } = self;
        for s in SHARED {
            signals.values[s.index()] = cx.shared.values[s.index()];
            signals.depths[s.index()] = cx.shared.depths[s.index()];
        }
        *values = cx.knobs.values;
        let (matrix, ranges, positions) = (&cx.program.matrix, cx.knobs.ranges(), &cx.knobs.positions);
        for (i, e) in self.envs.iter_mut().enumerate() {
            matrix.apply(Stage::ENVS[i], ranges, positions, signals, values);
            let first = ENV.at(i, 0);
            signals.values[Source::Env1.index() + i] = e.advance((time.seconds * 1000.0) as f32, &values[first..first + env::COUNT]);
        }
        for i in (0..LFOS).rev() {
            matrix.apply(Stage::LFOS[i], ranges, positions, signals, values);
            let first = LFO.at(i, 0);
            signals.values[Source::Lfo1.index() + i] = self.lfos[i].advance(time, &values[first..first + lfo::COUNT], &cx.program.lfos[i]);
            signals.depths[Source::Lfo1.index() + i] = self.lfos[i].depth;
        }
        matrix.apply(Stage::Voice, ranges, positions, signals, values);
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
        let bend = self.signals.values[Source::PitchBend.index()] * self.values[VOICE.at(0, voice::BEND)];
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

    pub(crate) fn filter_settings(&self, i: usize) -> FilterSettings {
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
            self.noise[0].start();
            self.playing = [false; OSCS];
            for (i, f) in self.filters.iter_mut().enumerate() {
                f.reset();
                self.filtering[i] = f32::from(self.values[FILTER.at(i, filter::ON)] >= 0.5);
                self.fed[i] = 1.0;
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
        self.play_filters((cx.time.seconds / SWITCH) as f32, &mut bus, &mut used);

        // Loudness: envelope 1, velocity, and the fade of a voice that was cut.
        let amount = self.values[VOICE.at(0, voice::VELOCITY)];
        let velocity = 1.0 - amount + amount * self.velocity * self.velocity;
        let envelope = self.signals.values[Source::Env1.index()];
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
        self.sub_way = self.wanted_sub_way();
        self.noise_route = self.values[NOISE.at(0, noise::ROUTE)] as usize;
    }

    fn wanted_sub_way(&self) -> (usize, usize) {
        (self.values[SUB.at(0, sub::SHAPE)] as usize, self.values[SUB.at(0, sub::ROUTE)] as usize)
    }

    /// An oscillator is changing over to another wavetable or connection.
    pub fn fading(&self) -> bool {
        self.ghosts.iter().any(Option::is_some)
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

    pub(crate) fn is_on(&self, param: usize) -> bool {
        self.values[param] >= 0.5
    }

    /// The connections the parameters ask for. A source that is off is none.
    fn wanted_wiring(&self, i: usize) -> Wiring {
        let source = self.values[OSC.at(i, osc::FM_SOURCE)] as usize;
        let there = match source {
            s if s < OSCS => s > i && self.is_on(OSC.at(s, osc::ON)),
            3 => self.is_on(SUB.at(0, sub::ON)),
            _ => self.is_on(NOISE.at(0, noise::ON)),
        };
        Wiring { route: self.values[OSC.at(i, osc::ROUTE)] as usize, fm: there.then_some(source) }
    }

    /// Takes over new connections and wavetables, keeping the old ones to fade out.
    fn rewire(&mut self, cx: &Context) {
        for i in 0..OSCS {
            let wiring = self.wanted_wiring(i);
            if !self.playing[i] {
                self.wiring[i] = wiring;
            } else if self.ghosts[i].is_none() && (cx.changed[i] || (wiring != self.wiring[i] && !cx.waiting)) {
                self.ghosts[i] = Some(Ghost { osc: self.oscs[i].clone(), wiring: self.wiring[i], old_table: cx.changed[i], fade: Fade::default() });
                self.wiring[i] = wiring;
            }
        }
    }

    /// Whether an oscillator still listens to an FM source, on or not.
    fn heard_by_fm(&self, source: usize) -> bool {
        let ghosts = self.ghosts.iter().flatten().map(|g| &g.wiring);
        self.wiring.iter().chain(ghosts).any(|w| w.fm == Some(source))
    }

    /// Noise, sub, oscillators 3, 2, 1: each can modulate the ones after it.
    fn play_sources(&mut self, cx: &Context, fresh: bool, highest: f32, bus: &mut [Pair; 4], used: &mut [bool; 4]) {
        self.rewire(cx);
        let seconds = cx.time.seconds;
        // Oscillators 1 to 3, sub, noise, as `FM_SOURCES` has them.
        let mut waves = [[0.0; OVER]; OSCS + 2];

        let gain = self.noise_level();
        if self.is_on(NOISE.at(0, noise::ON)) || self.noise_gain != [0.0; 2] || self.heard_by_fm(4) {
            let v = |o| self.values[NOISE.at(0, o)];
            let (kind, color, route) = (v(noise::KIND) as usize, v(noise::COLOR), v(noise::ROUTE) as usize);
            self.noise[0].render(kind, color, hz(self.note()), &mut waves[4]);
            let left = Leaving::follow(&mut self.noise_route, route, &mut self.noise_leaving, seconds);
            deposit(&waves[4], &waves[4], [self.noise_gain, gain], self.noise_route, left.map(|(_, w)| w.arriving()), bus, used);
            if let Some((route, w)) = left {
                deposit(&waves[4], &waves[4], [self.noise_gain, gain], route, Some(w.leaving()), bus, used);
            }
        } else {
            self.noise_leaving = None;
            self.noise_route = self.values[NOISE.at(0, noise::ROUTE)] as usize;
        }
        self.noise_gain = gain;

        let gain = self.sub_level();
        let way = self.wanted_sub_way();
        if self.is_on(SUB.at(0, sub::ON)) || self.sub_gain != 0.0 || self.heard_by_fm(3) {
            let (hz, harmonics) = (self.sub_hz(highest), self.values[SUB.at(0, sub::HARMONICS)]);
            let rate = cx.rate as f32;
            let left = Leaving::follow(&mut self.sub_way, way, &mut self.sub_leaving, seconds);
            let gains = [[self.sub_gain; 2], [gain; 2]];
            let mut old = self.sub;
            let wave = &mut waves[3];
            self.sub.render(self.sub_way.0, hz, harmonics, rate, wave);
            deposit(wave, wave, gains, self.sub_way.1, left.map(|(_, w)| w.arriving()), bus, used);
            if let Some(((shape, route), w)) = left {
                let mut was = [0.0; OVER];
                old.render(shape, hz, harmonics, rate, &mut was);
                deposit(&was, &was, gains, route, Some(w.leaving()), bus, used);
                w.blend(wave, &was);
            }
        } else {
            (self.sub_way, self.sub_leaving) = (way, None);
        }
        self.sub_gain = gain;

        for i in (0..OSCS).rev() {
            let on = self.is_on(OSC.at(i, osc::ON));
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
            // Silent but heard as a modulator, it goes on until nobody listens.
            self.playing[i] = on || self.heard_by_fm(i);
            let (before, after) = waves.split_at_mut(i + 1);
            let mono = &mut before[i];
            let fm = |w: &Wiring| w.fm.filter(|&s| s > i).map(|s| &after[s - i - 1][..]);
            let wiring = self.wiring[i];
            let table = &cx.program.tables[i];
            const UNITY: [[f32; 2]; 2] = [[1.0; 2]; 2];

            let Some(ghost) = &mut self.ghosts[i] else {
                if let Some(b) = wiring.only_bus() {
                    used[b] = true;
                    let [l, r] = &mut bus[b];
                    self.oscs[i].render(table, &target, fm(&wiring), [l, r], mono);
                } else {
                    let mut both = SILENCE;
                    let [l, r] = &mut both;
                    self.oscs[i].render(table, &target, fm(&wiring), [l, r], mono);
                    deposit(&both[0], &both[1], UNITY, wiring.route, None, bus, used);
                }
                continue;
            };
            let w = ghost.fade.step(seconds);
            let mut new = SILENCE;
            let [l, r] = &mut new;
            self.oscs[i].render(table, &target, fm(&wiring), [l, r], mono);
            deposit(&new[0], &new[1], UNITY, wiring.route, Some(w.arriving()), bus, used);
            let mut old = SILENCE;
            let mut was = [0.0; OVER];
            let [l, r] = &mut old;
            let table = if ghost.old_table { &cx.before.tables[i] } else { table };
            ghost.osc.render(table, &target, fm(&ghost.wiring), [l, r], &mut was);
            deposit(&old[0], &old[1], UNITY, ghost.wiring.route, Some(w.leaving()), bus, used);
            w.blend(mono, &was);
            if w.done() {
                self.ghosts[i] = None;
            }
        }
    }
}

fn level(knob: f32) -> f32 {
    LEVEL * knob * knob
}

/// Frequency of a key; keys may lie anywhere.
pub fn hz(key: f32) -> f32 {
    (440.0 * ((key - 69.0) / 12.0).exp2()).max(1.0)
}
