//! Playing one hit: what every model shares (per-hit variation, the choke, the end of the hit, the
//! output ceiling) and the hand-over to the model that makes the sound.
//!
//! The work goes in control blocks of [`BLOCK`] frames counted from the start of the hit. At the
//! start of each block the model updates what moves slowly (pitch bends, filter sweeps) and
//! reports how loud it can still get; below −90 dBFS the hit is over. Because blocks are counted
//! from the hit and not from the host, the output is the same whatever block sizes the host uses.

use crate::dsp::{ceiling, db, hash, Fade, Modes, Rng, BLOCK, SILENCE};
use crate::club::{Club, Desk};
use crate::played::{Played, Rig};
use crate::{clap, cymbal, hat, kick, perc, snare, tom};
use crate::{Family, Hit, Model, Sound};
use dsp_kit::filter::{Svf, SvfCoefs};

/// Longest a hit may last, whatever its settings.
const MAX_SECONDS: f64 = 30.0;
/// Largest random detune of a hit at full variation, in cents.
const VARY_CENTS: f32 = 6.0;
/// Largest random level change of a hit at full variation, in dB.
const VARY_DB: f32 = 1.0;

/// What the synthetic models share: the sample rate, the mode bank and the noise source.
pub(crate) struct Core {
    pub sample_rate: f64,
    pub modes: Modes,
    pub noise: Rng,
}

/// Small random differences between hits, each in -1..1 already scaled by the hit's variation.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Var {
    /// Where the stick lands.
    Position,
    /// How bright the hit is beyond its velocity.
    Brightness,
    /// How long the stick stays on the skin.
    Contact,
    /// How far a skin bends.
    Bend,
}

/// How hard a hit is, at what pitch, and how it differs from the last one.
pub(crate) struct Strike {
    /// 0..=1.
    pub velocity: f32,
    /// Frequency ratio from the sound's and the hit's tuning.
    pub pitch: f64,
    /// 0..=1, the hit's variation.
    pub vary: f32,
    vars: [f32; 4],
    /// For models that need more random draws per hit; the same sequence every hit without
    /// variation.
    pub rng: Rng,
}

impl Strike {
    /// A hit without variation, for tests.
    #[cfg(test)]
    pub fn plain(velocity: f32) -> Self {
        Self { velocity, pitch: 1.0, vary: 0.0, vars: [0.0; 4], rng: Rng::new(1) }
    }

    /// A hit on a drum that stays: it is always at the same pitch, and only the blow differs.
    pub fn standing(sound: &Sound, hit: &Hit) -> Self {
        let finite = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { 0.0 };
        let vary = finite(hit.vary, 0.0, 1.0);
        let seed = hash(hit.seed ^ (sound.model.index() as u32 + 1).wrapping_mul(0x9e37_79b9));
        let mut draws = Rng::new(seed);
        let vars = [0; 4].map(|_| draws.noise() * vary);
        let pitch = (f64::from(sound.values[0] + finite(hit.tune, -48.0, 48.0)) / 12.0).exp2();
        Self { velocity: finite(hit.velocity, 0.0, 1.0), pitch, vary, vars, rng: Rng::new(seed.wrapping_add(1)) }
    }

    pub fn var(&self, v: Var) -> f32 {
        self.vars[v as usize]
    }
}

enum Engine {
    Silent,
    Kick(kick::Kick),
    Snare(snare::Snare),
    Tom(tom::Tom),
    Hat(hat::Hat),
    Cymbal(cymbal::Cymbal),
    Clap(clap::Clap),
    Perc(perc::Perc),
    Played(Played),
    Club(Club),
}

impl Engine {
    fn control(&mut self, core: &mut Core, rig: &mut Rig, desk: &mut Desk) -> f32 {
        match self {
            Engine::Silent => 0.0,
            Engine::Kick(e) => e.control(core),
            Engine::Snare(e) => e.control(core),
            Engine::Tom(e) => e.control(core),
            Engine::Hat(e) => e.control(core),
            Engine::Cymbal(e) => e.control(core),
            Engine::Clap(e) => e.control(core),
            Engine::Perc(e) => e.control(core),
            Engine::Played(e) => e.control(rig),
            Engine::Club(e) => e.control(desk),
        }
    }

    /// Adds the next frames of a synthetic model to `left`, or writes those of the others; says
    /// whether the right channel is different.
    fn run(&mut self, core: &mut Core, rig: &mut Rig, desk: &mut Desk, left: &mut [f32], right: &mut [f32]) -> bool {
        let out = left;
        match self {
            Engine::Silent => {}
            Engine::Kick(e) => e.run(core, out),
            Engine::Snare(e) => e.run(core, out),
            Engine::Tom(e) => e.run(core, out),
            Engine::Hat(e) => e.run(core, out),
            Engine::Cymbal(e) => e.run(core, out),
            Engine::Clap(e) => e.run(core, out),
            Engine::Perc(e) => e.run(core, out),
            Engine::Played(e) => {
                e.run(rig, out, right);
                return true;
            }
            Engine::Club(e) => {
                e.run(desk, out, right);
                return true;
            }
        }
        false
    }
}

/// The filter that keeps everything over 20 kHz out, for one channel.
#[derive(Clone, Copy, Default)]
struct Limiter([Svf; 2]);

impl Limiter {
    fn run(&mut self, [a, b]: &[SvfCoefs; 2], x: &mut [f32]) {
        let [fa, fb] = &mut self.0;
        for v in x {
            *v = fb.tick(b, fa.tick(a, *v).low).low;
        }
    }
}

/// Output level of each synthetic and club model, dB: a full-velocity hit of the default sound peaks around −6 dBFS
/// (hats and cymbals a little lower, where they sit in a kit).
fn trim(model: Model) -> f32 {
    match model {
        Model::Kick => -2.0,
        Model::Snare => -1.0,
        Model::Tom => -3.0,
        Model::Hat => -7.0,
        Model::Cymbal | Model::Clap | Model::Perc => 0.0,
        Model::ClubKick => -5.0,
        Model::ClubSnare => -7.5,
        Model::ClubHat => -9.0,
        Model::ClubRide => -9.0,
        Model::ClubClap => -6.0,
        _ => 0.0,
    }
}

/// Plays one hit of a sound. Create once (allocation happens here only), reuse for hit after hit.
pub struct Voice {
    core: Core,
    /// What the played models work with; on the heap, made once.
    rig: Rig,
    /// And the club ones.
    desk: Desk,
    engine: Engine,
    fade: Fade,
    /// Above 48 kHz, everything over 20 kHz is filtered out, so that noise, which spreads its
    /// power up to Nyquist, has as much in the audible band as at 44.1 or 48 kHz and the same
    /// hit is as loud at any rate.
    limit: Option<[SvfCoefs; 2]>,
    limit_filter: [Limiter; 2],
    gain: f32,
    active: bool,
    /// Frames into the current control block.
    pos: usize,
    /// Control blocks left before the hit is cut off whatever it does.
    blocks_left: u32,
}

impl Voice {
    pub fn new(sample_rate: f64) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1000.0 { sample_rate } else { 48_000.0 };
        Self {
            core: Core { sample_rate, modes: Modes::new(), noise: Rng::new(0) },
            rig: Rig::new(sample_rate),
            desk: Desk::new(sample_rate),
            engine: Engine::Silent,
            fade: Fade::default(),
            // A 4th-order Butterworth: flat to 16 kHz, steep above.
            limit: (sample_rate > 50_000.0)
                .then(|| [SvfCoefs::new(21_000.0, 0.541, sample_rate), SvfCoefs::new(21_000.0, 1.307, sample_rate)]),
            limit_filter: [Limiter::default(); 2],
            gain: 0.0,
            active: false,
            pos: 0,
            blocks_left: 0,
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.core.sample_rate
    }

    /// Starts a hit, replacing whatever was playing.
    pub fn start(&mut self, sound: &Sound, hit: Hit) {
        let sound = sound.sanitized();
        let model = sound.model;
        let finite = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { 0.0 };
        let velocity = finite(hit.velocity, 0.0, 1.0);
        let vary = finite(hit.vary, 0.0, 1.0);
        let tune = finite(hit.tune, -48.0, 48.0);
        let salt = (model.index() as u32 + 1).wrapping_mul(0x9e37_79b9);
        let seed = if vary > 0.0 { hash(hit.seed ^ salt) } else { salt };
        let mut draws = Rng::new(seed);
        let mut draw = || draws.noise() * vary;
        let cents = draw() * VARY_CENTS;
        let level = draw() * VARY_DB;
        // A played drum is never out of tune with itself, and its hits differ in force, not in gain. Its
        // Level control, always the last, acts here, behind the saturation.
        let (cents, level) = match model.family() {
            Family::Played => (0.25 * cents, sound.values[model.specs().len() - 1]),
            Family::Synth => (cents, level),
            // Each of these differs in its own way, or not at all.
            Family::Club => (0.0, 0.0),
        };
        let vars = [draw(), draw(), draw(), draw()];
        let semitones = f64::from(sound.values[0] + tune) + f64::from(cents) / 100.0;
        let strike = Strike {
            velocity,
            pitch: (semitones / 12.0).exp2(),
            vary,
            vars,
            rng: Rng::new(seed.wrapping_add(1)),
        };

        let core = &mut self.core;
        core.modes.clear();
        core.noise = Rng::new(seed.wrapping_add(2));
        let v = &sound.values;
        self.engine = match model {
            Model::Kick => Engine::Kick(kick::Kick::start(core, v, &strike)),
            Model::Snare => Engine::Snare(snare::Snare::start(core, v, &strike)),
            Model::Tom => Engine::Tom(tom::Tom::start(core, v, &strike)),
            Model::Hat => Engine::Hat(hat::Hat::start(core, v, &strike)),
            Model::Cymbal => Engine::Cymbal(cymbal::Cymbal::start(core, v, &strike)),
            Model::Clap => Engine::Clap(clap::Clap::start(core, v, &strike)),
            Model::Perc => Engine::Perc(perc::Perc::start(core, v, &strike)),
            m if m.family() == Family::Club => Engine::Club(Club::start(&mut self.desk, m, v, &strike)),
            _ => Engine::Played(Played::start(&mut self.rig, model, v, &strike)),
        };
        self.gain = db(level + trim(model));
        self.fade = Fade::default();
        self.limit_filter = [Limiter::default(); 2];
        self.active = velocity > 0.0;
        self.pos = 0;
        self.blocks_left = (MAX_SECONDS * core.sample_rate / BLOCK as f64) as u32;
    }

    /// Writes the next frames of the hit (overwriting the buffers; silence once it is over).
    /// Both buffers must have the same length; frames past the shorter one are silenced.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        left[n..].fill(0.0);
        right[n..].fill(0.0);
        let mut i = 0;
        while i < n {
            if self.pos == 0 && self.active {
                self.control();
            }
            if !self.active {
                left[i..n].fill(0.0);
                right[i..n].fill(0.0);
                return;
            }
            let len = (BLOCK - self.pos).min(n - i);
            let (l, r) = (&mut left[i..i + len], &mut right[i..i + len]);
            l.fill(0.0);
            let stereo = self.engine.run(&mut self.core, &mut self.rig, &mut self.desk, l, r);
            if let Some(limit) = &self.limit {
                self.limit_filter[0].run(limit, l);
                if stereo {
                    self.limit_filter[1].run(limit, r);
                }
            }
            for (l, r) in l.iter_mut().zip(r) {
                let gain = self.gain * self.fade.next();
                *l = ceiling(*l * gain);
                *r = if stereo { ceiling(*r * gain) } else { *l };
            }
            self.pos = (self.pos + len) % BLOCK;
            i += len;
        }
    }

    fn control(&mut self) {
        for f in &mut self.limit_filter {
            f.0.iter_mut().for_each(Svf::flush);
        }
        let bound = self.engine.control(&mut self.core, &mut self.rig, &mut self.desk) * self.gain * self.fade.gain();
        self.blocks_left = self.blocks_left.saturating_sub(1);
        // NaN fails this test too and ends the hit.
        if !(bound >= SILENCE) || self.blocks_left == 0 {
            self.active = false;
            self.engine = Engine::Silent;
        }
    }

    /// Fades the hit out over about `seconds` (a hand on the cymbal, a voice being stolen): −60 dB
    /// after `seconds`, silent soon after.
    pub fn choke(&mut self, seconds: f32) {
        let seconds = if seconds.is_finite() { f64::from(seconds.max(0.0)) } else { 0.0 };
        self.fade.start(seconds, self.core.sample_rate);
    }

    /// The key was released. Drums ignore it: a hit rings out however long the key is held.
    pub fn release(&mut self) {}

    /// Whether the hit is still sounding.
    pub fn active(&self) -> bool {
        self.active
    }
}
