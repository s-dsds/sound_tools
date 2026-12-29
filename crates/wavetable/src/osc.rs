//! The oscillator: up to nine copies of a table, bent, modulated and spread in stereo.

use crate::table::{FramePos, Wavetable};
use crate::warp::{Tap, Warp};

/// Longest block rendered in one go; longer ones are cut.
pub const MAX_BLOCK: usize = 64;
pub const MAX_UNISON: usize = 9;

/// Copies at 100 % detune are at most this far from the note, in octaves (120 cents).
const MAX_DETUNE: f32 = 0.1;
/// How much louder than the others the copy in the middle is, to hold the pitch.
const CENTRE: f32 = 1.2;
/// Cycles that a full-scale modulator moves the phase at 100 % (an index of 4 pi).
const FM_CYCLES: f32 = 2.0;
/// Bent waves are not balanced around 0 any more; below this many Hz the difference is removed.
const DC_HZ: f64 = 4.0;

/// The clean quality remembers how fast FM moved the phase for this many seconds, or twice that.
const TURN_TIME: f64 = 0.05;

/// Where in the wave the copies start, for 1 to 9 of them. Not evenly spread, which would cancel
/// the low harmonics, and not together, which would start with a spike: found by a search for
/// phases that make the first 16 harmonics of the sum as loud as they will be on average.
const START: [[f64; MAX_UNISON]; MAX_UNISON] = [
    [0.0, 0.9964, 0.4461, 0.0739, 0.8002, 0.5878, 0.1335, 0.0996, 0.8302],
    [0.95, 0.05, 0.4461, 0.0739, 0.8002, 0.5878, 0.1335, 0.0996, 0.8302],
    [0.0, 0.0134, 0.6733, 0.0739, 0.8002, 0.5878, 0.1335, 0.0996, 0.8302],
    [0.0418, 0.2033, 0.0322, 0.7042, 0.8002, 0.5878, 0.1335, 0.0996, 0.8302],
    [0.0, 0.9978, 0.2208, 0.888, 0.5546, 0.5878, 0.1335, 0.0996, 0.8302],
    [0.034, 0.7453, 0.5511, 0.1299, 0.8737, 0.1003, 0.1335, 0.0996, 0.8302],
    [0.0, 0.3492, 0.5438, 0.0116, 0.9189, 0.7538, 0.048, 0.0996, 0.8302],
    [0.2037, 0.7792, 0.4392, 0.2272, 0.9105, 0.0295, 0.9279, 0.8428, 0.8302],
    [0.0, 0.9964, 0.4461, 0.0739, 0.8002, 0.5878, 0.1335, 0.0996, 0.8302],
];

/// How a modulator (another oscillator's mono output) acts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FmMode {
    #[default]
    Phase,
    /// Multiplies: the wave itself disappears as the amount grows.
    Ring,
    /// Multiplies, keeping the wave.
    Am,
}

impl FmMode {
    pub fn from_index(index: usize) -> Self {
        match index {
            1 => FmMode::Ring,
            2 => FmMode::Am,
            _ => FmMode::Phase,
        }
    }
}

/// What the oscillator should reach by the end of the block.
#[derive(Clone, Copy, Debug)]
pub struct OscTarget {
    pub hz: f32,
    /// 0..=1 through the table.
    pub pos: f32,
    pub warp: Warp,
    pub warp_amount: f32,
    pub fm_mode: FmMode,
    pub fm: f32,
    /// 1..=9.
    pub unison: u8,
    pub detune: f32,
    pub spread: f32,
    /// Left and right.
    pub gain: [f32; 2],
}

/// Where one unison copy sits among the others.
#[derive(Clone, Copy, Default)]
struct Place {
    ratio: f64,
    /// Left, right, mono.
    gain: [f32; 3],
}

/// Everything that is ramped, as it was at the end of the last block.
#[derive(Clone, Copy)]
struct Now {
    speed: f64,
    pos: f32,
    warp: Warp,
    params: [f32; 2],
    fm_mode: FmMode,
    fm: f32,
    /// Unison, detune, spread: what `places` was made from.
    layout: (u8, f32, f32),
    places: [Place; MAX_UNISON],
    gain: [f32; 2],
}

#[derive(Clone, Copy, Default)]
struct Voice {
    phase: f64,
    /// Its last two samples.
    fed: [f32; 2],
    /// The last value that was folded, for the clean quality.
    folded: f32,
}

/// Removes what sits below the lowest bass.
#[derive(Clone, Copy, Default)]
struct DcBlock {
    x: f32,
    y: f32,
}

type Mix = [[f32; MAX_BLOCK]; 3];

#[derive(Clone)]
pub struct Osc {
    rate: f64,
    keep: f32,
    voices: [Voice; MAX_UNISON],
    now: Option<Now>,
    last_fm: f32,
    dc: [DcBlock; 3],
    /// The clean quality: see [`Osc::set_clean`].
    clean: bool,
    /// The fastest the modulator turned the phase lately, in cycles per sample: where the last
    /// block ended, in this stretch of time, and in the one before.
    turning: Option<f32>,
    turns: [f32; 2],
    /// Samples left of this stretch.
    left: usize,
}

impl Osc {
    /// `sample_rate` is the rate it runs at (already oversampled).
    pub fn new(sample_rate: f64) -> Self {
        let rate = if sample_rate.is_finite() { sample_rate.clamp(8_000.0, 1_600_000.0) } else { 96_000.0 };
        Self {
            rate,
            keep: (-std::f64::consts::TAU * DC_HZ / rate).exp() as f32,
            voices: [Voice::default(); MAX_UNISON],
            now: None,
            last_fm: 0.0,
            dc: [DcBlock::default(); 3],
            clean: false,
            turning: None,
            turns: [0.0; 2],
            left: 0,
        }
    }

    /// Goes on at another rate, from wherever it is. `clean` reads the table with half the room
    /// for harmonics (meant for four times the host's rate, where all that can be heard still has
    /// its place) and folds without folding back.
    pub fn set_clean(&mut self, clean: bool, sample_rate: f64) {
        let was = self.rate;
        let fresh = Self::new(sample_rate);
        (self.rate, self.keep, self.clean) = (fresh.rate, fresh.keep, clean);
        if let Some(now) = &mut self.now {
            now.speed *= was / self.rate;
        }
    }

    /// Starts a note. `phase` 0..1, `random` 0..=1, `seed` picks the randomness. Unison copies are
    /// spread in phase so 1-voice and 9-voice hits both start without a click or a flam.
    pub fn start(&mut self, target: &OscTarget, phase: f32, random: f32, seed: u32) {
        let (phase, random) = (f64::from(within(phase, 0.0, 1.0)), f64::from(within(random, 0.0, 1.0)));
        let count = usize::from(target.unison.clamp(1, MAX_UNISON as u8));
        let mut state = u64::from(seed).wrapping_add(0x9e37_79b9_7f4a_7c15);
        for (voice, start) in self.voices.iter_mut().zip(START[count - 1]) {
            *voice = Voice { phase: (phase + start + random * dice(&mut state)).fract(), fed: [0.0; 2], folded: 0.0 };
        }
        self.last_fm = 0.0;
        (self.turning, self.turns, self.left) = (None, [0.0; 2], 0);
        self.dc = Default::default();
        self.now = Some(self.aim(target, None));
    }

    /// Renders a short control block (<= 64 frames), ramping every continuous value from the last
    /// target to this one. ADDS stereo to `out`; writes the mono sum before gain to `mono` (the FM
    /// source for others). `fm` is the modulator's mono, or None.
    pub fn render(&mut self, table: &Wavetable, target: &OscTarget, fm: Option<&[f32]>, out: [&mut [f32]; 2], mono: &mut [f32]) {
        let [left, right] = out;
        let len = left.len().min(right.len()).min(mono.len());
        let mut from = 0;
        while from < len {
            let to = (from + MAX_BLOCK).min(len);
            let fm = fm.map(|m| m.get(from..to.min(m.len())).unwrap_or(&[]));
            self.block(table, target, fm, [&mut left[from..to], &mut right[from..to]], &mut mono[from..to]);
            from = to;
        }
    }

    fn block(&mut self, table: &Wavetable, target: &OscTarget, fm: Option<&[f32]>, out: [&mut [f32]; 2], mono: &mut [f32]) {
        let len = mono.len();
        let old = self.now.unwrap_or_else(|| self.aim(target, None));
        let new = self.aim(target, Some(&old));
        self.now = Some(new);

        let step = 1.0 / len as f32;
        let mut ramp = [0.0f32; MAX_BLOCK];
        ramp.iter_mut().enumerate().for_each(|(i, r)| *r = (i + 1) as f32 * step);

        let mut wave = [0.0f32; MAX_BLOCK];
        if let Some(fm) = fm {
            wave.iter_mut().zip(&fm[..fm.len().min(len)]).for_each(|(w, m)| *w = within(*m, -4.0, 4.0));
        }
        let mut at = [table.frame_pos(new.pos); MAX_BLOCK];
        if old.pos != new.pos {
            at.iter_mut().zip(&ramp).for_each(|(a, r)| *a = table.frame_pos(old.pos + (new.pos - old.pos) * r));
        }

        let before = self.voices;
        let mut mix = [[0.0f32; MAX_BLOCK]; 3];
        let mut shared = Shared { table, at: &at, ramp: &ramp[..len], fm: &wave, last_fm: self.last_fm, clean: self.clean, turning: [0.0; 2] };
        if self.clean {
            let most = shared.modulator(&old, &new).turn[..len].iter().fold(0.0f32, |m, t| m.max(t.abs()));
            if self.left < len {
                // It stands still while the modulator goes round, or the harmonics would come and
                // go with it.
                self.left = (TURN_TIME * self.rate) as usize;
                self.turns = [0.0, self.turns[0]];
            }
            self.left -= len;
            self.turns[0] = self.turns[0].max(most);
            let now = self.turns[0].max(self.turns[1]);
            shared.turning = [self.turning.unwrap_or(now), now];
            self.turning = Some(now);
        }
        shared.all(&mut self.voices, &old, &new, &mut mix);
        if old.warp != new.warp || old.fm_mode != new.fm_mode {
            // Another way of bending is another wave: cross over to it instead of jumping.
            let mut voices = before;
            let mut leaving = [[0.0f32; MAX_BLOCK]; 3];
            let still = Now { warp: old.warp, params: old.params, fm_mode: old.fm_mode, fm: old.fm, ..new };
            shared.all(&mut voices, &old, &still, &mut leaving);
            for (mix, leaving) in mix.iter_mut().zip(&leaving) {
                for ((m, l), r) in mix.iter_mut().zip(leaving).zip(&ramp[..len]) {
                    *m = l + (*m - l) * r;
                }
            }
        }
        self.last_fm = wave[len - 1];

        for (dc, mix) in self.dc.iter_mut().zip(&mut mix) {
            dc.run(self.keep, &mut mix[..len]);
        }
        mono.copy_from_slice(&mix[2][..len]);
        for (side, out) in out.into_iter().enumerate() {
            let (from, by) = (old.gain[side], new.gain[side] - old.gain[side]);
            for ((o, m), r) in out.iter_mut().zip(&mix[side]).zip(&ramp) {
                *o += m * (from + by * r);
            }
        }
    }

    /// The target as numbers to ramp to. Everything is put in range here.
    fn aim(&self, target: &OscTarget, last: Option<&Now>) -> Now {
        let hz = f64::from(within(target.hz, 0.0, 1e6)).min(self.rate * 0.49);
        let speed = hz / self.rate;
        let unit = |v: f32| within(v, 0.0, 1.0);
        let fm = unit(target.fm);
        let mut now = Now {
            speed,
            pos: unit(target.pos),
            warp: target.warp,
            params: target.warp.params(unit(target.warp_amount), hz as f32, speed as f32),
            fm_mode: target.fm_mode,
            // Squared, so the first half of the knob has the fine control growls need.
            fm: if target.fm_mode == FmMode::Phase { FM_CYCLES * fm * fm } else { fm },
            layout: (target.unison.clamp(1, MAX_UNISON as u8), unit(target.detune), unit(target.spread)),
            places: [Place::default(); MAX_UNISON],
            gain: target.gain.map(|g| within(g, -64.0, 64.0)),
        };
        // `places` never needs to be found again while the layout rests, which is nearly always.
        now.places = match last {
            Some(last) if last.layout == now.layout => last.places,
            _ => places(now.layout),
        };
        now
    }
}

/// `v` in a range; the lower end for NaN if 0 is outside of it, else 0.
fn within(v: f32, low: f32, high: f32) -> f32 {
    if v.is_nan() {
        0.0f32.max(low)
    } else {
        v.clamp(low, high)
    }
}

/// A random number in 0..1 (splitmix64).
fn dice(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

/// Tuning and stereo place of every copy. Copies come in pairs, one below and one above the note;
/// an odd one out is exactly on it, in the middle.
fn places((count, detune, spread): (u8, f32, f32)) -> [Place; MAX_UNISON] {
    let mut places = [Place { ratio: 1.0, gain: [0.0; 3] }; MAX_UNISON];
    let count = usize::from(count);
    let odd = count % 2;
    let pairs = count / 2;
    let centre = if count >= 3 { CENTRE } else { 1.0 };
    // Copies drift through all phases, so their powers add up, not their peaks.
    let power = (2 * pairs) as f32 + if odd == 1 { centre * centre } else { 0.0 };
    let level = 1.0 / power.sqrt();
    let width = MAX_DETUNE * detune * detune.sqrt();
    if odd == 1 {
        places[0].gain = [level * centre; 3];
    }
    for pair in 0..pairs {
        // 0..=1 from the middle outwards, closer together near the middle, as in a supersaw.
        let out = if odd == 1 { (pair + 1) as f32 / pairs as f32 } else { (pair as f32 + 0.5) / (pairs as f32 - 0.5) };
        let far = out * out.sqrt();
        for (side, place) in places[odd + 2 * pair..][..2].iter_mut().enumerate() {
            // Not quite mirrored, or both sides would beat against the middle in step.
            let octaves = if side == 0 { -1.023 * far } else { 0.977 * far };
            place.ratio = f64::from(width * octaves).exp2();
            // Pairs take turns, so neither ear gets all the high ones.
            let right = (side == 1) == (pair % 2 == 0);
            let pan = spread * (0.35 + 0.65 * out) * if right { 1.0 } else { -1.0 };
            place.gain = [level * (1.0 - pan).sqrt(), level * (1.0 + pan).sqrt(), level];
        }
    }
    places
}

/// What all copies have in common during a block.
struct Shared<'a> {
    table: &'a Wavetable,
    at: &'a [FramePos; MAX_BLOCK],
    /// From just above 0 to 1; as long as the block.
    ramp: &'a [f32],
    fm: &'a [f32; MAX_BLOCK],
    last_fm: f32,
    clean: bool,
    /// How fast the modulator turns the phase at most, at both ends of the block.
    turning: [f32; 2],
}

/// The modulator, prepared for one block.
struct Modulator {
    /// Added to the phase, and how much that moves it since the last sample.
    push: [f32; MAX_BLOCK],
    turn: [f32; MAX_BLOCK],
    /// Multiplies the sound.
    level: Option<[f32; MAX_BLOCK]>,
}

impl Shared<'_> {
    fn all(&self, voices: &mut [Voice; MAX_UNISON], old: &Now, new: &Now, mix: &mut Mix) {
        let modulator = self.modulator(old, new);
        // Every warp gets a loop of its own.
        match new.warp {
            Warp::Off => self.warped::<0>(voices, old, new, &modulator, mix),
            Warp::Sync => self.warped::<1>(voices, old, new, &modulator, mix),
            Warp::SoftSync => self.warped::<2>(voices, old, new, &modulator, mix),
            Warp::BendPlus => self.warped::<3>(voices, old, new, &modulator, mix),
            Warp::BendMinus => self.warped::<4>(voices, old, new, &modulator, mix),
            Warp::BendBoth => self.warped::<5>(voices, old, new, &modulator, mix),
            Warp::Pwm => self.warped::<6>(voices, old, new, &modulator, mix),
            Warp::Asym => self.warped::<7>(voices, old, new, &modulator, mix),
            Warp::Mirror => self.warped::<8>(voices, old, new, &modulator, mix),
            Warp::Squeeze => self.warped::<9>(voices, old, new, &modulator, mix),
            Warp::Fold => self.warped::<10>(voices, old, new, &modulator, mix),
            Warp::Quantize => self.warped::<11>(voices, old, new, &modulator, mix),
            Warp::Feedback => self.warped::<12>(voices, old, new, &modulator, mix),
            Warp::Formant => self.warped::<13>(voices, old, new, &modulator, mix),
        }
    }

    fn modulator(&self, old: &Now, new: &Now) -> Modulator {
        let mut m = Modulator { push: [0.0; MAX_BLOCK], turn: [0.0; MAX_BLOCK], level: None };
        let from = if old.fm_mode == new.fm_mode { old.fm } else { new.fm };
        if from == 0.0 && new.fm == 0.0 {
            return m;
        }
        let amount = |r: f32| from + (new.fm - from) * r;
        if new.fm_mode == FmMode::Phase {
            let mut last = from * self.last_fm;
            for (i, r) in self.ramp.iter().enumerate() {
                let push = amount(*r) * self.fm[i];
                m.push[i] = push;
                m.turn[i] = push - last;
                last = push;
            }
        } else {
            let keep = if new.fm_mode == FmMode::Ring { 0.0 } else { 1.0 };
            let mut level = [0.0; MAX_BLOCK];
            for ((l, f), r) in level.iter_mut().zip(self.fm).zip(self.ramp) {
                let a = amount(*r);
                // A product of two waves is about 3 dB down; AM adds to the wave, so it is taken
                // down a little instead.
                *l = if keep == 0.0 { 1.0 - a + 1.4 * a * f } else { (1.0 + a * f) / (1.0 + 0.3 * a) };
            }
            m.level = Some(level);
        }
        m
    }

    fn warped<const W: u8>(&self, voices: &mut [Voice; MAX_UNISON], old: &Now, new: &Now, modulator: &Modulator, mix: &mut Mix) {
        let len = self.ramp.len();
        let from = if old.warp == new.warp { old.params } else { new.params };
        let by = [new.params[0] - from[0], new.params[1] - from[1]];
        let mut wave = [0.0f32; MAX_BLOCK];
        for ((voice, start), end) in voices.iter_mut().zip(&old.places).zip(&new.places) {
            if start.gain[2] == 0.0 && end.gain[2] == 0.0 {
                continue;
            }
            let speed = old.speed * start.ratio;
            let speed_by = new.speed * end.ratio - speed;
            let Voice { mut phase, mut fed, mut folded } = *voice;
            for (i, (w, r)) in wave.iter_mut().zip(self.ramp).enumerate() {
                let step = speed + speed_by * f64::from(*r);
                let tap = Tap {
                    table: self.table,
                    at: self.at[i],
                    x: crate::table::wrap(phase as f32 + modulator.push[i]),
                    v: step as f32 + modulator.turn[i],
                    // Half the room for harmonics, and as much less as FM ever takes.
                    fast: if self.clean { 2.0 * (step as f32 + self.turning[0] + (self.turning[1] - self.turning[0]) * r) } else { 0.0 },
                };
                let (a, b) = (from[0] + by[0] * r, from[1] + by[1] * r);
                *w = if self.clean && Warp::ALL[W as usize] == Warp::Fold { tap.fold(a, b, &mut folded) } else { tap.sample::<W>(a, b, fed) };
                fed = [*w, fed[0]];
                phase += step;
                if phase >= 1.0 {
                    phase -= 1.0;
                }
            }
            *voice = Voice { phase, fed, folded };
            for ((mix, g0), g1) in mix.iter_mut().zip(start.gain).zip(end.gain) {
                for ((m, w), r) in mix.iter_mut().zip(&wave[..len]).zip(self.ramp) {
                    *m += w * (g0 + (g1 - g0) * r);
                }
            }
        }
        if let Some(level) = &modulator.level {
            mix.iter_mut().for_each(|mix| mix.iter_mut().zip(level).for_each(|(m, l)| *m *= l));
        }
    }
}

impl DcBlock {
    fn run(&mut self, keep: f32, buf: &mut [f32]) {
        for v in buf {
            let y = *v - self.x + keep * self.y;
            self.x = *v;
            // Also ends the tail before it reaches numbers that are slow to compute with.
            self.y = if y.is_finite() && y.abs() > 1e-15 { y } else { 0.0 };
            *v = self.y;
        }
    }
}
