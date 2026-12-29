//! Notes in, sound out.
//!
//! Everything is allocated when the engine is made; after that nothing allocates, frees, waits or panics. What comes
//! out does not depend on how the caller cuts the time into blocks: strokes land at their frame, and all that is
//! worked out now and then is worked out every [`FRAMES`] frames by the engine's own clock.

use crate::bank::{Sound, FRAMES, LANES};
use crate::hands::{Hand, Stroke, Waiting};
use crate::keys::{act_of, group_of, Act, BELL, CLAPS, CLAVE, GROUPS, PIECES, SHAKER, SHELL, SKINS, SNAP, TAMBOURINE, TRIANGLE, WOODBLOCK};
use crate::params::{self as p, Values, COUNT, GROUP, TABLE};
use crate::people::{self, Claps, Snap};
use crate::rng::scramble;
use crate::shaker::{self, Shaker};
use crate::skin::{self, Blow, Drum};
use crate::tambourine::{self, How, Tambourine};
use crate::telemetry::Telemetry;
use crate::things::{self, Solid};
use amp_kit::{Room, RoomSettings};

/// Where things stand within their group, against its pan.
const APART: [f32; PIECES] = [0.22, 0.0, -0.22, 0.10, -0.10, -0.15, 0.15, 0.0, 0.12, -0.35, 0.0, 0.0, 0.0, 0.1, -0.08, 0.08];
/// dB that bring each piece to its place when all levels are 0.
const TRIMS: [f32; PIECES] = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -2.0, 0.0, 0.0, -4.0, 9.0, 11.0, 6.0, -1.0, 0.0];
/// The room: seconds it rings, and dB of it at Room 100 %.
const ROOM_SECONDS: f32 = 0.3;
const ROOM_DB: f32 = 0.0;

/// A note as the host names it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub key: u8,
    pub channel: u8,
    pub id: Option<u32>,
}

/// Which notes an event is about. What is not given matches all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Who {
    pub key: Option<u8>,
    pub channel: Option<u8>,
    pub id: Option<u32>,
}

impl Who {
    pub fn key(key: u8) -> Self {
        Self { key: Some(key), ..Self::default() }
    }
}

/// A gain that follows what is set within some milliseconds.
#[derive(Clone, Copy, Debug, Default)]
struct Fader {
    now: f32,
    step: f32,
}

impl Fader {
    fn put(&mut self, gain: f32) {
        (self.now, self.step) = (gain, 0.0);
    }

    /// Once every [`FRAMES`] frames.
    fn aim(&mut self, gain: f32, ease: f32) {
        self.now += self.step * FRAMES as f32;
        let ease = if (gain - self.now).abs() < 1e-6 { 1.0 } else { ease };
        self.step = ease * (gain - self.now) / FRAMES as f32;
    }

    /// `i` frames after the last [`Fader::aim`].
    #[inline]
    fn at(&self, i: usize) -> f32 {
        self.now + self.step * (i + 1) as f32
    }
}

/// Left and right gain with the power kept, 1 and 1 in the middle.
fn pan(at: f32) -> [f32; 2] {
    let turn = (0.5 + 0.5 * at.clamp(-1.0, 1.0)) * std::f32::consts::FRAC_PI_2;
    [turn.cos(), turn.sin()].map(|g| g * std::f32::consts::SQRT_2)
}

pub struct Engine {
    rate: f64,
    values: Values,
    drums: [Drum; SKINS],
    bell: Solid,
    shell: Solid,
    triangle: Solid,
    woodblock: Solid,
    clave: Solid,
    tambourine: Tambourine,
    shaker: Shaker,
    claps: Claps,
    snap: Snap,
    /// Left and right gain of each piece, then the room and the volume.
    sides: [[Fader; 2]; PIECES],
    wet: Fader,
    volume: Fader,
    ease: f32,
    room: Room,
    /// Whether the room is worked out, whether anything went into it since the last look, and frames since it did.
    room_on: bool,
    loud: bool,
    quiet: usize,
    waiting: Waiting,
    /// The two hands on the skins.
    hands: Hand,
    count: u32,
    /// Frames since the start.
    now: u64,
    strokes: [(u32, f32); PIECES],
    peak: [f32; 2],
}

impl Engine {
    pub fn new(sample_rate: f64) -> Self {
        let rate = if sample_rate.is_finite() { sample_rate.clamp(16_000.0, 384_000.0) } else { 48_000.0 };
        let mut engine = Self {
            rate,
            values: p::defaults(),
            drums: std::array::from_fn(|i| Drum::new(i, rate)),
            bell: Solid::new(&things::COWBELL, rate),
            shell: Solid::new(&things::SHELL, rate),
            triangle: Solid::new(&things::TRIANGLE, rate),
            woodblock: Solid::new(&things::WOODBLOCK, rate),
            clave: Solid::new(&things::CLAVE, rate),
            tambourine: Tambourine::new(rate),
            shaker: Shaker::new(rate),
            claps: Claps::new(rate),
            snap: Snap::new(rate),
            sides: [[Fader::default(); 2]; PIECES],
            wet: Fader::default(),
            volume: Fader::default(),
            ease: 1.0 - (-(FRAMES as f64) / (0.004 * rate)).exp() as f32,
            room: Room::new(rate),
            room_on: false,
            loud: false,
            quiet: usize::MAX,
            waiting: Waiting::default(),
            hands: Hand::default(),
            count: 0,
            now: 0,
            strokes: [(0, 0.0); PIECES],
            peak: [0.0; 2],
        };
        engine.room.alone(true);
        engine.reset();
        engine
    }

    pub fn sample_rate(&self) -> f64 {
        self.rate
    }

    /// Everything as it was at the beginning, but for the parameters: silent, nobody has played yet.
    pub fn reset(&mut self) {
        self.drums.iter_mut().for_each(Drum::rest);
        self.solids().for_each(Solid::rest);
        self.tambourine.rest();
        self.shaker.rest();
        self.claps.rest();
        self.snap.rest();
        self.room.reset();
        self.room.set(&RoomSettings { size: 0.22, decay: ROOM_SECONDS, tone: 0.6, distance: 0.5, mix: 0.5 });
        (self.room_on, self.loud, self.quiet) = (false, false, usize::MAX);
        self.waiting.clear();
        self.hands = Hand::default();
        (self.count, self.now) = (0, 0);
        self.aim(true);
        self.peak = [0.0; 2];
    }

    fn solids(&mut self) -> impl Iterator<Item = &mut Solid> {
        [&mut self.bell, &mut self.shell, &mut self.triangle, &mut self.woodblock, &mut self.clave].into_iter()
    }

    // ---- parameters ---------------------------------------------------------------------------

    pub fn values(&self) -> &Values {
        &self.values
    }

    /// Sets one parameter by its index. Anything is allowed; it is brought into range.
    pub fn set_value(&mut self, index: usize, value: f32) {
        if let (Some(v), Some(param)) = (self.values.get_mut(index), TABLE.get(index)) {
            *v = param.spec.sanitize(value);
        }
    }

    pub fn set_values(&mut self, values: &Values) {
        for (i, v) in values.iter().enumerate().take(COUNT) {
            self.set_value(i, *v);
        }
    }

    /// Sends the faders to where the values say, or puts them there.
    fn aim(&mut self, now: bool) {
        let v = &self.values;
        let groups: [(f32, f32); GROUPS] = GROUP.map(|[level, pan, _]| (p::gain(v[level]), v[pan]));
        let ease = self.ease;
        let to = |fader: &mut Fader, gain: f32| if now { fader.put(gain) } else { fader.aim(gain, ease) };
        for (piece, sides) in self.sides.iter_mut().enumerate() {
            let (level, at) = groups[group_of(piece)];
            let level = level * p::gain(TRIMS[piece]);
            for (fader, side) in sides.iter_mut().zip(pan(at + APART[piece])) {
                to(fader, level * side);
            }
        }
        to(&mut self.wet, v[p::ROOM] * p::gain(ROOM_DB));
        to(&mut self.volume, p::gain(v[p::VOLUME]));
    }

    // ---- notes --------------------------------------------------------------------------------

    /// `velocity` in 0..=1. A key that plays nothing is ignored.
    pub fn note_on(&mut self, note: Note, velocity: f32) {
        let Some(act) = act_of(note.key) else { return };
        let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 0.0 };
        if velocity <= 0.0 {
            return;
        }
        self.count = self.count.wrapping_add(1);
        let seed = scramble(self.count ^ (self.values[p::SEED] as u32).wrapping_mul(0x9e37_79b9));
        let unit = |salt: u32| (scramble(seed ^ salt) >> 8) as f32 / 16_777_216.0;
        let mut stroke = Stroke { act, velocity, aside: 0.0, seed };
        let mut at = self.now;
        if matches!(act, Act::Skin(..)) {
            let (force, aside, seconds) = self.hands.next(at, self.rate, self.values[p::HANDS], unit(1));
            stroke.velocity *= force;
            stroke.aside = aside;
            at += (seconds * self.rate) as u64;
        }
        // Nobody strikes twice with the same force.
        stroke.velocity = (stroke.velocity * (1.0 + 0.12 * self.values[p::VARY] * (2.0 * unit(2) - 1.0))).clamp(0.01, 1.0);
        if at <= self.now || !self.waiting.put(at, stroke) {
            self.strike(stroke);
        }
    }

    /// Nothing here listens to the end of a note: what is struck rings.
    pub fn note_off(&mut self, _who: Who) {}

    /// Hands on everything: silence within a few tenths of a second.
    pub fn all_off(&mut self) {
        self.waiting.clear();
        self.drums.iter_mut().for_each(Drum::hold);
        self.solids().for_each(Solid::hold);
        self.tambourine.hold();
    }

    fn strike(&mut self, s: Stroke) {
        let v = &self.values;
        let blow = Blow { velocity: s.velocity, vary: v[p::VARY], seed: s.seed, left: s.aside };
        let seed = v[p::SEED] as u32;
        let solid = |tune: usize, ring: f32| things::Setting { tune: v[tune], ring };
        let bells = solid(p::BELLS_TUNE, v[p::BELLS_RING]);
        let wood = solid(p::WOOD_TUNE, 1.0);
        let tambourine = tambourine::Setting { tune: v[p::TAMBOURINE_TUNE], ring: v[p::TAMBOURINE_RING], skin: v[p::TAMBOURINE_SKIN], seed };
        let shaker = shaker::Setting { tune: v[p::SHAKER_TUNE], fill: v[p::SHAKER_FILL] };
        match s.act {
            Act::Skin(drum, touch) => {
                let to = skin::Setting { tune: v[p::SKINS_TUNE], ring: v[p::SKINS_RING], tone: v[p::SKINS_TONE] };
                self.drums[usize::from(drum).min(SKINS - 1)].strike(to, touch, &blow);
            }
            Act::BellMouth => self.bell.strike(bells, 0, false, &blow),
            Act::BellNeck => self.bell.strike(bells, 1, false, &blow),
            Act::Shell => self.shell.strike(bells, 0, false, &blow),
            Act::TriangleOpen => self.triangle.strike(bells, 0, false, &blow),
            Act::TriangleHeld => self.triangle.strike(bells, 0, true, &blow),
            Act::Woodblock => self.woodblock.strike(wood, 0, false, &blow),
            Act::Clave => self.clave.strike(wood, 0, false, &blow),
            Act::Tambourine => self.tambourine.play(tambourine, How::Struck, &blow),
            Act::TambourineHeld => self.tambourine.play(tambourine, How::Held, &blow),
            Act::TambourineShake => self.tambourine.play(tambourine, How::Forward, &blow),
            Act::TambourineBack => self.tambourine.play(tambourine, How::Back, &blow),
            Act::ShakerForward => self.shaker.turn(shaker, false, &blow),
            Act::ShakerBack => self.shaker.turn(shaker, true, &blow),
            Act::Claps => self.claps.clap(people::Setting { tune: v[p::CLAPS_TUNE], people: v[p::CLAPS_PEOPLE] as usize, seed }, &blow),
            Act::Snap => self.snap.snap(v[p::CLAPS_TUNE], &blow),
        }
        let count = &mut self.strokes[s.act.piece()];
        *count = (count.0.wrapping_add(1), s.velocity);
        // The room hears the stroke from its first frame on.
        (self.loud, self.quiet) = (true, 0);
        self.room_on |= self.wet.at(FRAMES) > 0.0;
    }

    // ---- sound --------------------------------------------------------------------------------

    /// Groups of modes that ring in a piece.
    fn awake(&self, piece: usize) -> usize {
        match piece {
            BELL => self.bell.awake(),
            SHELL => self.shell.awake(),
            TRIANGLE => self.triangle.awake(),
            TAMBOURINE => self.tambourine.awake(),
            SHAKER => self.shaker.awake(),
            CLAPS => self.claps.awake(),
            SNAP => self.snap.awake(),
            WOODBLOCK => self.woodblock.awake(),
            CLAVE => self.clave.awake(),
            _ => self.drums[piece.min(SKINS - 1)].awake(),
        }
    }

    /// Nothing sounds, nothing is on its way and nothing waits.
    pub fn is_idle(&self) -> bool {
        self.waiting.next().is_none() && self.modes() == 0 && !self.room_on
    }

    /// Modes that are being worked out just now: what it costs.
    pub fn modes(&self) -> usize {
        LANES * (0..PIECES).map(|piece| self.awake(piece)).sum::<usize>()
    }

    /// Collisions in the shaker since the start.
    pub fn collisions(&self) -> u32 {
        self.shaker.collisions()
    }

    pub fn telemetry(&mut self) -> Telemetry {
        Telemetry { strokes: self.strokes, peak: std::mem::take(&mut self.peak) }
    }

    /// Both sides have the same length.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        let mut done = 0;
        while done < frames {
            while let Some(stroke) = self.waiting.due(self.now) {
                self.strike(stroke);
            }
            let pos = (self.now % FRAMES as u64) as usize;
            if pos == 0 {
                self.control();
            }
            let until = self.waiting.next().map_or(usize::MAX, |at| (at - self.now).min(1 << 30) as usize);
            let n = (FRAMES - pos).min(frames - done).min(until);
            self.sound(pos, n, &mut left[done..done + n], &mut right[done..done + n]);
            self.now += n as u64;
            done += n;
        }
    }

    /// Everything that is looked at once every [`FRAMES`] frames.
    fn control(&mut self) {
        self.aim(false);
        self.drums.iter_mut().for_each(Drum::control);
        self.solids().for_each(Solid::control);
        self.tambourine.control();
        self.shaker.control();
        self.claps.control();
        self.snap.control();
        self.quiet = if std::mem::take(&mut self.loud) { 0 } else { self.quiet.saturating_add(FRAMES) };
        // Without Room nothing goes into it, and it costs nothing.
        let on = self.wet.at(FRAMES) > 0.0 && (self.quiet <= FRAMES || self.room_on && !self.room.idle());
        if self.room_on && !on {
            self.room.reset();
        }
        self.room_on = on;
    }

    /// The next `n` frames, `pos` frames after the last [`Engine::control`].
    fn sound(&mut self, pos: usize, n: usize, left: &mut [f32], right: &mut [f32]) {
        let mut all: Sound = [[0.0; FRAMES]; 2];
        for piece in 0..PIECES {
            if self.awake(piece) == 0 {
                continue;
            }
            self.loud = true;
            let mut out: Sound = [[0.0; FRAMES]; 2];
            match piece {
                BELL => self.bell.struck().run(n, &mut out),
                SHELL => self.shell.struck().run(n, &mut out),
                TRIANGLE => self.triangle.struck().run(n, &mut out),
                TAMBOURINE => self.tambourine.run(n, &mut out),
                SHAKER => self.shaker.run(n, &mut out),
                CLAPS => self.claps.run(n, &mut out),
                SNAP => self.snap.run(n, &mut out),
                WOODBLOCK => self.woodblock.struck().run(n, &mut out),
                CLAVE => self.clave.struck().run(n, &mut out),
                _ => self.drums[piece].struck().run(n, &mut out),
            }
            for ((all, out), fader) in all.iter_mut().zip(&out).zip(&self.sides[piece]) {
                for (i, (a, x)) in all[..n].iter_mut().zip(out).enumerate() {
                    *a += x * fader.at(pos + i);
                }
            }
        }
        let mut wet = all;
        if self.room_on {
            let [l, r] = &mut wet;
            self.room.process(&mut l[..n], &mut r[..n]);
        } else {
            wet = [[0.0; FRAMES]; 2];
        }
        for (side, to) in [left, right].into_iter().enumerate() {
            for (i, to) in to.iter_mut().enumerate() {
                *to = (all[side][i] + wet[side][i] * self.wet.at(pos + i)) * self.volume.at(pos + i);
                self.peak[side] = self.peak[side].max(to.abs());
            }
        }
    }
}
