//! One sounding note: oscillators, filter, envelopes, distortion.
//!
//! A voice works out where everything is going every [`TICK`] frames, counted from its own start,
//! and goes there in straight lines. So a note sounds the same whatever the host's blocks are, and
//! two kicks are the same kick.

use crate::drive::{self, Clean, Drive};
use crate::filter::{self, Filter};
use crate::matrix::{self, source, target};
use crate::osc::{self, Bus, Cross, Line, Member, Wave, SPAN};
use crate::params::{self, on, osc as at_osc, Values, COPIES, OSCS};
use crate::shape::{chance, exp2, wander, Env, EnvShape, Glide, LfoShape, Path, Turns};
use crate::Note;

/// Frames between two looks at envelopes, LFOs and parameters.
pub const TICK: usize = 16;
/// Milliseconds a voice takes to go when it is cut.
const CUT_MS: f32 = 3.0;

/// What all voices share at one moment.
#[derive(Clone, Copy)]
pub struct Common<'a> {
    pub values: &'a Values,
    /// The host's sample rate, and how much faster the voices run.
    pub rate: f64,
    pub over: usize,
    pub bpm: f64,
    /// Semitones of the pitch wheel.
    pub bend: f32,
    pub wheel: f32,
    pub pressure: f32,
    /// The LFOs that do not start with the note.
    pub turns: [Turns; params::LFOS],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Down,
    Up,
    /// Cut: gone within [`CUT_MS`].
    Dying,
}

/// What a host does to one note while it sounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub gain: f32,
    /// -1..=1.
    pub pan: f32,
    /// Semitones.
    pub tuning: f32,
    pub pressure: f32,
    pub brightness: f32,
}

impl Default for Touch {
    fn default() -> Self {
        Self { gain: 1.0, pan: 0.0, tuning: 0.0, pressure: 0.0, brightness: 0.0 }
    }
}

/// How a voice begins.
#[derive(Clone, Copy)]
pub struct Start {
    pub note: Note,
    /// Which note of the chord, and how far from the key.
    pub part: usize,
    pub add: i8,
    pub velocity: f32,
    pub glide: Glide,
    pub seed: u32,
    /// Counts the notes: later ones are higher.
    pub order: u64,
}

#[derive(Clone, Copy, Default)]
struct Lines {
    amp: Line,
    left: Line,
    right: Line,
    levels: [Line; OSCS],
    sub: Line,
    ring: Line,
    bend: Line,
    filter: filter::Setting,
    filter_step: filter::Setting,
}

/// The two busses of the engine: what may still be bent all together, and what may not.
pub struct Out<'a> {
    pub main: [&'a mut [f32]; 2],
    pub clean: [&'a mut [f32]; 2],
}

pub struct Voice {
    pub state: State,
    pub note: Note,
    pub part: usize,
    pub add: i8,
    pub order: u64,
    /// The key is up but the pedal is down.
    pub pedalled: bool,
    pub touch: Touch,
    pub glide: Glide,
    velocity: f32,
    seed: u32,
    noise: u32,
    envs: [Env; params::ENVS],
    turns: [f64; params::LFOS],
    /// Milliseconds since the start, and since the key came up.
    ms: f32,
    up_ms: f32,
    /// Where the pitch path was when the key came up.
    path_at_up: f32,
    cut: f32,
    /// Frames until the next tick, and frames of the last one that were not played.
    left: usize,
    ahead: usize,
    ending: bool,
    /// Ticks since the envelope was over: the clean distortion comes out late.
    after: usize,
    wide: bool,
    copies: usize,
    detune: f64,
    ratios: [f64; COPIES],
    gains: [(f32, f32); COPIES],
    /// The spread those gains are for.
    spread: f32,
    widths: [f64; OSCS],
    waves: [Wave; OSCS],
    running: [bool; OSCS],
    lines: Lines,
    members: [[Member; COPIES]; OSCS],
    sub: Member,
    busses: [Bus; OSCS],
    sub_bus: Bus,
    noise_dark: [f32; 2],
    filters: [Filter; 2],
    drives: [Drive; 2],
    cleans: [Clean; 2],
    /// Whether the clean ones are at work, and whether the first of them stands for both sides.
    clean: bool,
    single: bool,
    drive: drive::Setting,
    /// What the filter and the distortion were last set to: kind, cutoff, resonance and drive, and
    /// kind, drive, tone and mix.
    filter_for: Option<((filter::Kind, f32, f32, f32), filter::Setting)>,
    drive_for: Option<(drive::Kind, f32, f32, f32)>,
    /// For drawing.
    pub cutoff: f32,
}

impl Voice {
    /// `rate` is the one it runs at.
    pub fn new(rate: f64) -> Self {
        Self {
            state: State::Idle,
            note: Note::default(),
            part: 0,
            add: 0,
            order: 0,
            pedalled: false,
            touch: Touch::default(),
            glide: Glide::default(),
            velocity: 0.0,
            seed: 0,
            noise: 1,
            envs: Default::default(),
            turns: [0.0; params::LFOS],
            ms: 0.0,
            up_ms: 0.0,
            path_at_up: 0.0,
            cut: 1.0,
            left: 0,
            ahead: 0,
            ending: false,
            after: 0,
            wide: false,
            copies: 0,
            detune: -1.0,
            ratios: [1.0; COPIES],
            gains: [(0.0, 0.0); COPIES],
            spread: -1.0,
            widths: [0.5; OSCS],
            waves: [Wave::Saw; OSCS],
            running: [false; OSCS],
            lines: Lines::default(),
            members: Default::default(),
            sub: Member::default(),
            busses: Default::default(),
            sub_bus: Bus::default(),
            noise_dark: [0.0; 2],
            filters: Default::default(),
            drives: Default::default(),
            cleans: [Clean::new(rate), Clean::new(rate)],
            clean: false,
            single: true,
            drive: drive::Setting::default(),
            filter_for: None,
            drive_for: None,
            cutoff: 0.0,
        }
    }

    pub fn is_sounding(&self) -> bool {
        matches!(self.state, State::Down | State::Up)
    }

    pub fn start(&mut self, s: Start, common: &Common) {
        self.state = State::Down;
        (self.note, self.part, self.add, self.order) = (s.note, s.part, s.add, s.order);
        (self.velocity, self.glide, self.seed) = (s.velocity, s.glide, s.seed);
        self.noise = s.seed | 1;
        self.pedalled = false;
        self.touch = Touch::default();
        self.envs = Default::default();
        self.turns = [0.0; params::LFOS];
        (self.ms, self.up_ms, self.path_at_up, self.cut) = (0.0, 0.0, 0.0, 1.0);
        (self.left, self.ahead, self.ending, self.after, self.wide) = (0, 0, false, 0, false);
        (self.copies, self.detune, self.spread) = (0, -1.0, -1.0);
        self.busses = Default::default();
        self.sub_bus = Bus::default();
        self.noise_dark = [0.0; 2];
        self.filters = Default::default();
        self.drives = Default::default();
        self.cleans.iter_mut().for_each(Clean::reset);
        self.single = true;
        let restart = on(common.values, params::RESTART);
        for (o, members) in self.members.iter_mut().enumerate() {
            let width = f64::from(common.values[params::osc(o) + at_osc::WIDTH]);
            for (i, m) in members.iter_mut().enumerate() {
                let phase = if restart { 0.0 } else { 0.5 + 0.5 * f64::from(chance(s.seed, (o * COPIES + i) as u32)) };
                *m = Member::start(phase, width, 0.0);
            }
        }
        self.sub = Member::start(0.0, 0.5, 0.0);
        self.update(common, 0);
    }

    /// The key is up.
    pub fn release(&mut self, values: &Values) {
        if self.state != State::Down {
            return;
        }
        self.state = State::Up;
        self.pedalled = false;
        self.path_at_up = Path::of(values).down(self.ms);
        self.up_ms = 0.0;
        self.envs.iter_mut().for_each(Env::release);
        self.interrupt();
    }

    /// Silence as fast as goes without a click.
    pub fn cut(&mut self) {
        if self.is_sounding() {
            self.state = State::Dying;
            self.interrupt();
        }
    }

    pub fn stop(&mut self) {
        self.state = State::Idle;
    }

    /// The note becomes another one without starting anew.
    pub fn retarget(&mut self, note: Note, time: f32) {
        self.note = note;
        self.pedalled = false;
        self.glide = Glide::between(self.glide.now(), f32::from(note.key) + f32::from(self.add), time);
        self.touch = Touch::default();
        self.interrupt();
    }

    /// Looks at everything again from the next frame on.
    pub fn interrupt(&mut self) {
        self.ahead += self.left;
        self.left = 0;
    }

    /// Where the envelopes are, for drawing.
    pub fn positions(&self) -> [(f32, bool); params::ENVS] {
        self.envs.map(|e| e.position())
    }

    pub fn ms(&self) -> f32 {
        self.ms
    }

    /// How far each LFO is into its turn.
    pub fn lfo_turns(&self) -> [f64; params::LFOS] {
        self.turns
    }

    /// Works out where everything is `frames` further on, and heads there; with 0 it is put there.
    fn update(&mut self, common: &Common, frames: usize) {
        let v = common.values;
        let ms = frames.saturating_sub(self.ahead) as f32 * 1000.0 / common.rate as f32;
        self.ahead = self.ahead.saturating_sub(frames);
        let steps = frames * common.over;
        self.ms += ms;
        self.glide.advance(ms);
        let shapes: [EnvShape; params::ENVS] = std::array::from_fn(|n| EnvShape::of(v, n));
        for (e, shape) in self.envs.iter_mut().zip(&shapes) {
            e.advance(ms, shape);
        }
        self.ending = self.envs[0].is_over(&shapes[0]);
        if self.state == State::Dying {
            self.cut -= ms / CUT_MS;
            self.ending |= self.cut <= 0.0;
        }

        // The first LFO's speed can itself be moved, by what the matrix said last time around.
        let mut sources = [0.0; matrix::SOURCES.len()];
        for n in 0..params::LFOS {
            let shape = LfoShape::of(v, n);
            let turns = if shape.mode == 0 { Turns(self.turns[n]) } else { common.turns[n] };
            // Free ones differ from note to note only in when they are heard.
            let seed = if shape.mode == 0 { self.seed ^ (n as u32 + 1) } else { n as u32 + 1 };
            sources[source::LFO1 + n] = turns.value(shape.shape, seed) * shape.fade(self.ms);
            if shape.mode != 0 {
                self.turns[n] = turns.0;
            }
        }
        sources[source::FILTER_ENV] = self.envs[1].level;
        sources[source::FREE_ENV] = self.envs[2].level;
        sources[source::AMP_ENV] = self.envs[0].level;
        sources[source::VELOCITY] = self.velocity;
        sources[source::KEY] = ((self.glide.now() - 60.0) / 60.0).clamp(-1.0, 1.0);
        sources[source::WHEEL] = common.wheel;
        sources[source::PRESSURE] = common.pressure.max(self.touch.pressure);
        sources[source::RANDOM] = chance(self.seed, 0x5eed);
        sources[source::BRIGHTNESS] = self.touch.brightness;
        let sums = matrix::sum(v, &sources);
        for n in 0..params::LFOS {
            let shape = LfoShape::of(v, n);
            if shape.mode == 0 {
                let faster = if n == 0 { exp2(f64::from(sums[target::LFO1_SPEED])) } else { 1.0 };
                self.turns[n] += shape.hz(common.bpm) * faster * f64::from(ms) / 1000.0;
            }
        }

        let path = Path::of(v);
        let bent = if self.state == State::Up {
            self.up_ms += ms;
            path.up(self.path_at_up, self.up_ms)
        } else {
            path.down(self.ms)
        };
        let pitch = self.glide.now() + self.touch.tuning + v[params::TUNE] + common.bend + bent + sums[target::PITCH];
        self.pitches(common, pitch, &sums, steps);
        self.levels(common, &sums, steps);
        self.filter(common, &sums, steps);

        self.lines.amp.aim_or_jump(f64::from(self.envs[0].level), steps);
        let soft = v[params::AMP_VEL] * (1.0 - self.velocity.powf(1.5));
        let gain = (1.0 - soft) * self.touch.gain * (1.0 + sums[target::VOLUME]).max(0.0) * self.cut.max(0.0);
        let pan = (self.touch.pan + sums[target::PAN]).clamp(-1.0, 1.0);
        let turn = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
        let side = |g: f32| f64::from(gain * g * std::f32::consts::SQRT_2);
        self.lines.left.aim_or_jump(side(turn.cos()), steps);
        self.lines.right.aim_or_jump(side(turn.sin()), steps);
        let kind = if params::index(v, params::DIST_PLACE) == 0 { drive::Kind::ALL[params::index(v, params::DIST).min(3)] } else { drive::Kind::Off };
        let asked = (kind, v[params::DIST_DRIVE] + sums[target::DIST], v[params::DIST_TONE], v[params::DIST_MIX]);
        if self.drive_for != Some(asked) {
            self.drive_for = Some(asked);
            self.drive = drive::Setting::new(asked.0, asked.1, asked.2, asked.3, common.rate * common.over as f64);
        }
        self.clean = kind != drive::Kind::Off && params::index(v, params::DIST_QUALITY) == 1;
        if !self.clean {
            self.cleans.iter_mut().for_each(Clean::reset);
        }
    }

    fn pitches(&mut self, common: &Common, pitch: f32, sums: &matrix::Sums, steps: usize) {
        let v = common.values;
        let rate = common.rate * common.over as f64;
        let count = params::index(v, params::UNISON_COUNT).clamp(1, COPIES);
        let detune = f64::from((v[params::DETUNE] + sums[target::DETUNE]).clamp(0.0, 200.0));
        if count != self.copies || detune != self.detune {
            for i in 0..count {
                self.ratios[i] = exp2(osc::place(i, count) * detune / 1200.0);
            }
        }
        let spread = v[params::SPREAD];
        if count != self.copies || spread != self.spread {
            let g = (2.0 / count as f32).sqrt();
            for (i, gain) in self.gains.iter_mut().enumerate().take(count) {
                let turn = (osc::side(i, count) as f32 * spread + 1.0) * std::f32::consts::FRAC_PI_4;
                *gain = (g * turn.cos(), g * turn.sin());
            }
        }
        let old = std::mem::replace(&mut self.copies, count);
        (self.detune, self.spread) = (detune, spread);
        self.wide |= count > 1 && spread > 0.0;

        let hz = |semitones: f32| 440.0 * exp2((f64::from(semitones) - 69.0) / 12.0) / rate;
        // Old hardware is never quite in tune, and never stays where it was.
        let wandering = 0.1 * v[params::DRIFT];
        let slow = self.ms * 0.0006;
        let drift = |o: usize| {
            let seed = self.seed.wrapping_add(77 * (o as u32 + 1));
            wandering * (0.5 * chance(seed, 1) + wander(seed, 2 + slow as u32, slow.fract()))
        };
        let drifts: [f32; OSCS + 1] = std::array::from_fn(drift);
        for o in 0..OSCS {
            let at = params::osc(o);
            let up = 12.0 * v[at + at_osc::OCTAVE] + v[at + at_osc::SEMI] + v[at + at_osc::FINE] / 100.0 + sums[target::OSC_PITCH + o];
            let speed = hz(pitch + up + drifts[o]);
            for i in 0..count {
                let m = &mut self.members[o][i];
                m.aim(speed * self.ratios[i], if i < old { steps } else { 0 });
            }
            self.widths[o] = f64::from((v[at + at_osc::WIDTH] + sums[target::OSC_WIDTH + o]).clamp(0.02, 0.98));
            self.waves[o] = Wave::ALL[params::index(v, at + at_osc::WAVE).min(5)];
            self.wide |= self.waves[o] == Wave::Noise && spread > 0.0 && v[at + at_osc::LEVEL] > 0.0;
        }
        let down = 12.0 * v[params::SUB_OCTAVE];
        self.sub.aim(hz(pitch - down + drifts[OSCS]), steps);
    }

    fn levels(&mut self, common: &Common, sums: &matrix::Sums, steps: usize) {
        let v = common.values;
        let level = |i: usize, t: usize| f64::from((v[i] + sums[t]).clamp(0.0, 1.0));
        let ring = level(params::RING, target::RING);
        let bend = level(params::FM, target::FM);
        self.lines.ring.aim_or_jump(ring, steps);
        self.lines.bend.aim_or_jump(1.5 * bend * bend, steps);
        self.lines.sub.aim_or_jump(level(params::SUB_LEVEL, target::SUB_LEVEL), steps);
        let tied = on(v, params::SYNC) || bend > 0.0 || self.lines.bend.at > 0.0;
        for o in 0..OSCS {
            let to = level(params::osc(o) + at_osc::LEVEL, target::OSC_LEVEL + o);
            let line = &mut self.lines.levels[o];
            line.aim_or_jump(to, steps);
            self.running[o] = to > 0.0 || line.at > 0.0 || (o < 2 && (tied || ring > 0.0 || self.lines.ring.at > 0.0));
        }
    }

    fn filter(&mut self, common: &Common, sums: &matrix::Sums, steps: usize) {
        let v = common.values;
        let octaves = v[params::FILTER_ENV] * self.envs[1].level
            + v[params::FILTER_KEY] * (self.glide.now() - 60.0) / 12.0
            + v[params::FILTER_VEL] * 5.0 * (self.velocity - 1.0)
            + sums[target::CUTOFF];
        self.cutoff = (v[params::CUTOFF] * exp2(f64::from(octaves)) as f32).clamp(12.0, 22_000.0);
        let asked = (self.filter_kind(v), self.cutoff, v[params::RESO] + sums[target::RESO], v[params::FILTER_DRIVE] + sums[target::FILTER_DRIVE]);
        // Where nothing moves there is nothing to work out.
        let to = match self.filter_for {
            Some((known, setting)) if known == asked => setting,
            _ => filter::Setting::new(asked.0, f64::from(asked.1), asked.2, asked.3, common.rate * common.over as f64),
        };
        self.filter_for = Some((asked, to));
        if steps == 0 {
            self.lines.filter = to;
        } else {
            self.lines.filter_step = self.lines.filter.toward(&to, steps);
        }
    }

    fn filter_kind(&self, v: &Values) -> filter::Kind {
        filter::Kind::ALL[params::index(v, params::FILTER_KIND).min(6)]
    }

    /// Adds `frames` frames (times the engine's oversampling) to `out`.
    pub fn render(&mut self, common: &Common, frames: usize, out: &mut Out) {
        let mut done = 0;
        while done < frames && self.state != State::Idle {
            if self.left == 0 {
                let late = if self.clean && self.state != State::Dying { Clean::LATENCY.div_ceil(TICK * common.over) } else { 0 };
                if self.ending && self.after < late {
                    self.after += 1;
                } else if self.ending {
                    self.state = State::Idle;
                    return;
                }
                self.update(common, TICK);
                self.left = TICK;
            }
            let part = self.left.min(frames - done);
            self.sound(common, done * common.over, part * common.over, out);
            self.left -= part;
            done += part;
        }
    }

    fn sound(&mut self, common: &Common, from: usize, n: usize, out: &mut Out) {
        let v = common.values;
        self.oscillate(common, n);
        let mut mix = [[0.0f32; SPAN]; 2];
        let mut under = [0.0f32; SPAN];
        let ringing = self.lines.ring.at > 0.0 || self.lines.ring.step > 0.0;
        let channels = 1 + usize::from(self.wide);
        for o in (0..OSCS).filter(|o| self.running[*o]) {
            let mut level = self.lines.levels[o];
            for i in 0..n {
                let g = level.next() as f32;
                mix[0][i] += g * self.busses[o].left[i];
                mix[1][i] += g * self.busses[o].right[i];
            }
        }
        if ringing {
            let mut ring = self.lines.ring;
            for i in 0..n {
                let g = ring.next() as f32;
                mix[0][i] += g * self.busses[0].left[i] * self.busses[1].left[i];
                mix[1][i] += g * self.busses[0].right[i] * self.busses[1].right[i];
            }
        }
        for (i, u) in under.iter_mut().enumerate().take(n) {
            *u = self.lines.sub.next() as f32 * self.sub_bus.left[i];
        }
        self.sub_bus.shift(n);
        for o in 0..OSCS {
            if self.running[o] {
                self.busses[o].shift(n);
            }
            self.lines.levels[o].skip(n);
        }
        self.lines.ring.skip(n);
        self.lines.bend.skip(n);
        let direct = on(v, params::SUB_DIRECT);
        if !direct {
            for side in &mut mix {
                side.iter_mut().zip(&under).for_each(|(x, u)| *x += u);
            }
        }

        if channels == 2 && self.single {
            // The sides part here: the right one goes on from where the one for both is.
            let [left, right] = &mut self.cleans;
            right.follow(left);
            self.single = false;
        }
        let kind = self.filter_kind(v);
        for c in 0..channels {
            self.filters[c].run(kind, self.lines.filter, &self.lines.filter_step, &mut mix[c][..n]);
            let mut amp = self.lines.amp;
            mix[c][..n].iter_mut().for_each(|x| *x *= amp.next() as f32);
            if self.clean {
                self.cleans[c].run(&self.drive, &mut mix[c][..n]);
            } else {
                self.drives[c].run(&self.drive, &mut mix[c][..n]);
            }
        }
        if channels == 1 {
            // Whenever the sides part, the right one goes on from here.
            mix[1] = mix[0];
            self.filters[1] = self.filters[0];
            self.drives[1] = self.drives[0];
        }
        self.lines.filter.skip(&self.lines.filter_step, n);
        for i in 0..n {
            let amp = self.lines.amp.next() as f32;
            let (l, r) = (self.lines.left.next() as f32, self.lines.right.next() as f32);
            out.main[0][from + i] += l * mix[0][i];
            out.main[1][from + i] += r * mix[1][i];
            if direct {
                out.clean[0][from + i] += l * amp * under[i];
                out.clean[1][from + i] += r * amp * under[i];
            }
        }
    }

    fn oscillate(&mut self, common: &Common, n: usize) {
        let sync = on(common.values, params::SYNC);
        let bending = self.lines.bend.at > 0.0 || self.lines.bend.step > 0.0;
        let tied = sync || bending;
        let spread = common.values[params::SPREAD];
        if tied {
            let [one, two, _] = &mut self.members;
            let [out1, out2, _] = &mut self.busses;
            let cross = Cross { sync, bend: self.lines.bend };
            for i in 0..self.copies {
                let pair = (&mut one[i], &mut two[i]);
                osc::render_pair(pair, (self.waves[0], self.waves[1]), (self.widths[0], self.widths[1]), cross, n, self.gains[i], out1, out2);
            }
        }
        for o in 0..OSCS {
            if !self.running[o] {
                continue;
            }
            if self.waves[o] == Wave::Noise {
                self.hiss(o, n, spread, common.rate * common.over as f64);
            } else if !tied || o == 2 {
                for (m, gain) in self.members[o].iter_mut().zip(&self.gains).take(self.copies) {
                    m.render(self.waves[o], self.widths[o], n, *gain, &mut self.busses[o]);
                }
            }
        }
        let wave = [Wave::Sine, Wave::Triangle, Wave::Pulse][params::index(common.values, params::SUB_WAVE).min(2)];
        if self.lines.sub.at > 0.0 || self.lines.sub.step > 0.0 {
            self.sub.render(wave, 0.5, n, (1.0, 1.0), &mut self.sub_bus);
        }
    }

    /// Noise in place of oscillator `o`; its width is how bright it is.
    fn hiss(&mut self, o: usize, n: usize, spread: f32, rate: f64) {
        let hz = 20_000.0 * self.widths[o] * self.widths[o];
        let coef = (1.0 - (-std::f64::consts::TAU * hz / rate).exp()) as f32;
        let gain = 1.3 * coef.powf(-0.4);
        let mut next = || {
            self.noise ^= self.noise << 13;
            self.noise ^= self.noise >> 17;
            self.noise ^= self.noise << 5;
            self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        for i in 0..n {
            let (a, b) = (next(), next());
            let sides = [a, a + spread * (b - a)];
            for (dark, x) in self.noise_dark.iter_mut().zip(sides) {
                *dark += coef * (x - *dark);
            }
            self.busses[o].left[i + osc::DELAY] += gain * self.noise_dark[0];
            self.busses[o].right[i + osc::DELAY] += gain * self.noise_dark[1];
        }
    }
}
