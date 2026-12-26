//! Small real rooms: a dead booth, a tiled stairwell, a club, a small hall.
//!
//! ```text
//! in ─ low cut ─ smear ─┬─ 4 walls ─ 36 reflections a side ─┬─ tone ─ mix with dry
//!                       └─ 16 long lines, mixed ────────────┘
//! ```
//!
//! A chop or a scratch shows up every echo that stands alone: eight of them some milliseconds apart are
//! a metal pipe. In a real room there are hundreds within the first hundredth of a second, each a
//! little darker than the one before, and then a wash in which none stands out. See [`crate::early`]
//! and [`crate::late`] for how.

use crate::early::{Early, Layout};
use crate::grid::{Glide, Steps, GRID};
use crate::late::{Decay, Late};
use crate::mono::rate;
use crate::section::{Coefs, Section};
use crate::RoomSettings;
use bass_fx::parts::{clamp, guard, out, peak_of, unit, Pair, Tail};
use std::f64::consts::TAU;

/// Hz under which nothing goes into the room: a room full of bass is mud.
const LOW_CUT: f64 = 200.0;

/// Gains of the dry and of the wet sound. In the middle both are whole: up to there the effect comes in,
/// from there on the dry sound goes away, so that the same knob serves in a row and as a send.
pub(crate) fn blend(mix: f64) -> [f64; 2] {
    [(2.0 - 2.0 * mix).min(1.0), (2.0 * mix).min(1.0)]
}

/// Small spaces, stereo in and out.
pub struct Room {
    sr: f64,
    target: RoomSettings,
    clock: usize,
    fresh: bool,
    /// The last step still faded from one size to another.
    fading: bool,
    /// Gains of dry, wet, reflections and tail, and the pole of the loss of highs.
    knobs: Glide<5>,
    /// Size, seconds, tone and distance on their way.
    place: Glide<4>,
    early: Early,
    late: Late<0>,
    cut: Section,
    cut_c: Coefs,
    top: Pair,
    wall: f32,
    tail: Tail,
    /// Nothing dry comes out.
    alone: bool,
}

/// Milliseconds between the walls on the smallest scale, as [`Early`] wants them.
const SMEARS: [f64; 4] = [0.71, 1.27, 2.11, 3.43];

/// Scale of the long lines: they only grow a little with the room.
fn scale(size: f64) -> f64 {
    0.62 + 0.7 * size
}

/// What a room of this size and kind looks like from inside.
fn layout(size: f64, decay: f64, distance: f64) -> Layout {
    let across = 9.0f64.powf(size);
    Layout {
        // At least until the long lines have taken over.
        span: (9.0 * across.powf(0.9)).max(34.0 * scale(size)),
        // Close to the instrument its own sound comes well before that of the walls.
        gap: (0.6 + 1.1 * across) * (1.0 - distance) * 0.8,
        decay: decay.max(0.06),
    }
}

impl Room {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let longest = layout(1.0, 1.0, 0.0);
        Self {
            sr,
            target: RoomSettings::default(),
            clock: 0,
            fresh: true,
            fading: false,
            knobs: Glide::new(0.008, sr),
            place: Glide::new(0.03, sr),
            early: Early::new(0x51D7_348D, SMEARS, longest.span + longest.gap, sr),
            late: Late::new(1.35, 0.12, [], sr),
            cut: Section::default(),
            cut_c: Coefs::high(LOW_CUT, 0.7, sr),
            top: Pair::ZERO,
            wall: 1.0,
            tail: Tail::new(),
            alone: false,
        }
    }

    pub fn set(&mut self, settings: &RoomSettings) {
        self.target = *settings;
    }

    /// In place: the sound goes in dry and comes out in its room.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.steps(l, r);
    }

    /// Gives only what it adds, whatever Mix says.
    pub fn alone(&mut self, on: bool) {
        self.alone = on;
    }

    pub fn reset(&mut self) {
        self.early.clear();
        self.late.clear();
        self.late.rewind();
        self.knobs.reset();
        self.place.reset();
        (self.cut, self.top) = (Section::default(), Pair::ZERO);
        (self.clock, self.fresh, self.fading) = (0, true, false);
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.12 * self.sr) as usize)
    }
}

impl Steps for Room {
    fn clock(&mut self) -> &mut usize {
        &mut self.clock
    }

    fn steer(&mut self) {
        let s = &self.target;
        let fresh = std::mem::take(&mut self.fresh);
        let seconds = clamp(s.decay, 0.1, 4.0);
        let moved = self.place.step(&[unit(s.size), seconds.ln(), unit(s.tone), unit(s.distance)]);
        let [size, decay, tone, distance] = self.place.now;
        // The walls nearby are done before the tail is: without this, short rooms come out shorter than they say.
        let seconds = decay.exp() + 0.05;
        if self.early.steer(&layout(size, seconds, distance), fresh) {
            self.late.resize(scale(size), fresh);
        }
        let arrived = self.early.arrived();
        // Tiles against curtains: how long the highs last, and what each wall keeps of them.
        let news = (moved || arrived < 1.0 || self.fading).then(|| {
            self.wall = rate(1.0 / (TAU * 3800.0 * 4.2f64.powf(tone)), self.sr) as f32;
            Decay { low: seconds, high: seconds * (0.16 + 0.5 * tone), corner: 1500.0 * 3.0f64.powf(tone) }
        });
        self.fading = arrived < 1.0;
        self.late.steer(news.as_ref(), arrived, fresh);
        // What is left of a decay when the long lines come in is theirs, the rest belongs to the walls
        // nearby. Further away there is more of the first and less of the second.
        let begins = 0.021 * scale(size);
        let share = (-13.8 * begins / seconds).exp() * (0.25 + 0.75 * distance);
        let [dry, wet] = blend(unit(s.mix));
        let dry = if self.alone { 0.0 } else { dry };
        // About as loud as what goes in, between 300 Hz and 3 kHz.
        let wet = wet * (1.05 + 0.35 * distance);
        let top = 3500.0 * 5.0f64.powf(tone);
        self.knobs.step(&[dry, wet, (1.0 - share).sqrt(), share.sqrt(), rate(1.0 / (TAU * top), self.sr)]);
        self.cut.flush();
        self.top.flush();
        self.early.flush();
        self.late.flush();
    }

    fn piece(&mut self, at: usize, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let mut x = [[0.0f32; GRID]; 2];
        let mut dry = [[0.0f32; GRID]; 2];
        for i in 0..n {
            (dry[0][i], dry[1][i]) = (guard(l[i]), guard(r[i]));
            let v = self.cut.tick(&self.cut_c, Pair::new(dry[0][i], dry[1][i]));
            (x[0][i], x[1][i]) = (v.0[0] as f32, v.0[1] as f32);
        }
        let (mut near, mut far) = ([[0.0f32; GRID]; 2], [[0.0f32; GRID]; 2]);
        self.early.run(at, n, &mut x, self.wall, &mut near);
        self.late.run(at, n, &x, self.early.share(at).as_ref(), &mut far);
        let [through, wet, early, late, top] = std::array::from_fn(|i| self.knobs.line(i, at));
        for i in 0..n {
            let v = Pair::new(near[0][i], near[1][i]) * early.at(i) + Pair::new(far[0][i], far[1][i]) * late.at(i);
            self.top += (v - self.top) * top.at(i);
            let y = Pair::new(dry[0][i], dry[1][i]) * through.at(i) + self.top * wet.at(i);
            (l[i], r[i]) = (out(y.0[0]), out(y.0[1]));
        }
        let [a, b] = &dry;
        let peak = peak_of(&a[..n], &b[..n]).max(self.late.loudest()).max(peak_of(l, r));
        self.tail.feed(peak, n);
    }
}
