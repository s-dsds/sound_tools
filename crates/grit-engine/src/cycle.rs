//! Pitch and stretch in the memory, the way the samplers did it: by cycles.
//!
//! The memory is read at the pace that gives the pitch wanted. As that is not the pace it is written
//! at, the reading place jumps back into line after every cycle, a fixed time whatever the sound is,
//! with a crossfade over the jump. Owner's manuals of the rack samplers of 1988 to 1995 describe this
//! as cyclic time-stretch, with the cycle length in samples: long cycles stutter, short ones ring at
//! the rate of the jumps, which is the metallic sound known from sped-up breaks and slowed-down voices.
//!
//! The same with a piece of the memory that is caught: [`Plan::hold`] repeats the last beat or part of
//! one, and stretches it at will.

use crate::quant::Quantiser;

type Frame = [f32; 2];

/// Samples remembered, a power of two: a caught piece is copied out of here while recording goes on.
const MEMORY: usize = 1 << 18;
/// Longest piece that can be caught: 4 s at the highest rate. Longer ones are halved, so they stay in
/// time.
pub const MAX_CAUGHT: usize = 192_000;
/// What is kept after the end of a piece, for the crossfade back to its beginning.
const AFTER: usize = 16_800;
/// Copied out of the memory with every sample recorded.
const COPIED_AT_ONCE: usize = 8;

/// How the memory is to be played, worked out from the settings.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// Samples the reading place moves with each step.
    pub step: f64,
    /// Samples recorded in the time of a step.
    pub written: f64,
    /// Whether the pitch is another than the sound's own.
    pub shifted: bool,
    /// Steps from one jump to the next.
    pub cycle: f64,
    /// Steps of the crossfade over a jump.
    pub fade: f64,
    /// Steps of the crossfade between live and caught, and of what mends an interrupted one.
    pub change: f64,
    pub hold: bool,
    /// Samples in a caught piece. While one is held, fewer than were caught repeat its beginning.
    pub length: f64,
    /// Times its own length a caught piece takes.
    pub stretch: f64,
    /// What a crossfade is rounded to.
    pub quantiser: Quantiser,
}

struct Memory {
    frames: Box<[Frame]>,
    written: u64,
}

impl Memory {
    #[inline]
    fn push(&mut self, frame: Frame) {
        self.frames[self.written as usize & (MEMORY - 1)] = frame;
        self.written += 1;
    }

    /// Sample number `at`; the newest for later ones, silence for those before the first or lost.
    #[inline]
    fn read(&self, at: i64) -> Frame {
        let at = at.min(self.written as i64 - 1);
        if at < 0 || at + (MEMORY as i64) < self.written as i64 {
            return [0.0; 2];
        }
        self.frames[at as usize & (MEMORY - 1)]
    }
}

/// A piece of the memory, copied little by little.
struct Piece {
    frames: Box<[Frame]>,
    /// Number of its first sample in the memory; below zero where the piece began before the sound.
    from: i64,
    length: f64,
    copied: usize,
    wanted: usize,
}

impl Piece {
    fn new() -> Self {
        Self { frames: vec![[0.0; 2]; MAX_CAUGHT + AFTER].into(), from: 0, length: 1.0, copied: 0, wanted: 0 }
    }

    #[inline]
    fn copy(&mut self, memory: &Memory) {
        let have = (memory.written as i64 - self.from).max(0) as usize;
        for _ in 0..COPIED_AT_ONCE {
            if self.copied >= self.wanted.min(have) {
                return;
            }
            self.frames[self.copied] = memory.read(self.from + self.copied as i64);
            self.copied += 1;
        }
    }

    #[inline]
    fn read(&self, memory: &Memory, at: f64) -> Frame {
        let at = (at.max(0.0) as usize).min(self.wanted.saturating_sub(1));
        if at < self.copied {
            self.frames[at]
        } else {
            memory.read(self.from + at as i64)
        }
    }
}

/// A place the memory is read at.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Head {
    /// Always the latest sample.
    Newest,
    /// A place in the memory, as the number of a sample.
    Live(f64),
    /// A place in a caught piece.
    Caught(usize, f64),
}

impl Head {
    #[inline]
    fn moved(self, by: f64) -> Self {
        match self {
            Head::Newest => self,
            Head::Live(at) => Head::Live(at + by),
            Head::Caught(piece, at) => Head::Caught(piece, at + by),
        }
    }
}

pub struct Cycler {
    memory: Memory,
    /// Two, so the one being left can still fade out while the next is caught.
    pieces: [Piece; 2],
    latest: usize,
    now: Head,
    before: Head,
    /// Through the crossfade from `before` to `now`; 1 when it is over.
    faded: f64,
    fade_step: f64,
    /// Steps to the next jump.
    left: f64,
    holding: bool,
    /// Place in the caught piece by the clock, wherever the reading place is.
    play: f64,
    /// Samples after which the piece begins again.
    round: f64,
    last: Frame,
    /// What makes up for a crossfade that was cut short, fading out.
    mend: Frame,
    mend_left: f64,
}

impl Default for Cycler {
    fn default() -> Self {
        Self::new()
    }
}

impl Cycler {
    pub fn new() -> Self {
        Self {
            memory: Memory { frames: vec![[0.0; 2]; MEMORY].into(), written: 0 },
            pieces: [Piece::new(), Piece::new()],
            latest: 0,
            now: Head::Newest,
            before: Head::Newest,
            faded: 1.0,
            fade_step: 1.0,
            left: 0.0,
            holding: false,
            play: 0.0,
            round: 1.0,
            last: [0.0; 2],
            mend: [0.0; 2],
            mend_left: 0.0,
        }
    }

    /// Forgets everything. What is in the memory no longer counts as written, so nothing is cleared.
    pub fn reset(&mut self) {
        self.memory.written = 0;
        for piece in &mut self.pieces {
            (piece.from, piece.copied, piece.wanted) = (0, 0, 0);
        }
        (self.now, self.before, self.faded) = (Head::Newest, Head::Newest, 1.0);
        (self.left, self.holding, self.play) = (0.0, false, 0.0);
        (self.last, self.mend, self.mend_left) = ([0.0; 2], [0.0; 2], 0.0);
    }

    /// Whether each sample is played as it comes in, with nothing else under way.
    pub fn direct(&self, plan: &Plan) -> bool {
        self.now == Head::Newest && self.faded >= 1.0 && self.mend_left <= 0.0 && !plan.shifted && !plan.hold
    }

    /// Where in the caught piece the clock is, 0..1, while one is held.
    pub fn held(&self) -> Option<f32> {
        self.holding.then(|| (self.play / self.round).clamp(0.0, 1.0) as f32)
    }

    #[inline]
    pub fn record(&mut self, frame: Frame) {
        self.memory.push(frame);
        for piece in &mut self.pieces {
            piece.copy(&self.memory);
        }
    }

    fn go(&mut self, to: Head, steps: f64) -> bool {
        let cut = self.faded < 1.0;
        self.before = self.now;
        self.now = to;
        self.fade_step = if steps >= 1.0 { 1.0 / steps } else { 1.0 };
        self.faded = if steps >= 1.0 { 0.0 } else { 1.0 };
        cut
    }

    fn catch(&mut self, plan: &Plan) {
        self.latest ^= 1;
        self.holding = true;
        self.play = 0.0;
        let mut length = plan.length.max(16.0);
        while length > MAX_CAUGHT as f64 {
            length *= 0.5;
        }
        let samples = (length - 1e-6).ceil() as usize;
        let piece = &mut self.pieces[self.latest];
        // One piece earlier than the sample whose turn it would be.
        piece.from = self.memory.written as i64 - 1 - samples as i64;
        piece.length = length;
        piece.copied = 0;
        piece.wanted = samples + AFTER;
    }

    /// Where a live cycle begins: far enough back that reading does not overtake recording in it.
    fn live(&self, plan: &Plan) -> Head {
        let gained = (plan.step - plan.written).max(0.0) * (plan.cycle + plan.fade.max(plan.change));
        Head::Live(self.memory.written as f64 - 1.0 - gained.ceil())
    }

    /// Jumps where a jump is due. Returns whether that cut a crossfade short.
    fn steer(&mut self, plan: &Plan) -> bool {
        if plan.hold {
            let fade = if self.holding { plan.fade } else { plan.change };
            let mut due = !self.holding;
            if due {
                self.catch(plan);
            }
            let length = plan.length.clamp(16.0, self.pieces[self.latest].length.max(16.0));
            self.round = length;
            if self.play >= length - 1e-6 {
                self.play = (self.play - length).max(0.0) % length;
                due = true;
            }
            due |= (plan.shifted || plan.stretch != 1.0) && self.left <= 0.0;
            if due {
                self.left += plan.cycle;
                if self.left <= 0.0 || self.left > plan.cycle {
                    self.left = plan.cycle;
                }
                return self.go(Head::Caught(self.latest, self.play), fade);
            }
        } else if plan.shifted {
            if self.holding || !matches!(self.now, Head::Live(_)) {
                self.holding = false;
                self.left = plan.cycle;
                return self.go(self.live(plan), plan.change);
            }
            if self.left <= 0.0 {
                self.left = (self.left + plan.cycle).clamp(1.0, plan.cycle);
                return self.go(self.live(plan), plan.fade);
            }
        } else if self.now != Head::Newest {
            self.holding = false;
            return self.go(Head::Newest, plan.change);
        }
        false
    }

    #[inline]
    fn read(&self, head: Head) -> Frame {
        match head {
            Head::Newest => self.memory.read(i64::MAX),
            Head::Live(at) => self.memory.read(at as i64),
            Head::Caught(piece, at) => self.pieces[piece].read(&self.memory, at),
        }
    }

    /// The value of the next step.
    #[inline]
    pub fn step(&mut self, plan: &Plan) -> Frame {
        let cut = self.steer(plan);
        let mut out = self.read(self.now);
        if self.faded < 1.0 {
            let (from, t) = (self.read(self.before), self.faded as f32);
            for (y, x) in out.iter_mut().zip(from) {
                *y = plan.quantiser.quantise(x + (*y - x) * t);
            }
            self.before = self.before.moved(plan.step);
            self.faded += self.fade_step;
        }
        if cut {
            self.mend = [self.last[0] - out[0], self.last[1] - out[1]];
            self.mend_left = plan.change;
        }
        if self.mend_left > 0.0 {
            let t = (self.mend_left / plan.change).min(1.0) as f32;
            out = [out[0] + self.mend[0] * t, out[1] + self.mend[1] * t];
            self.mend_left -= 1.0;
        }
        self.now = self.now.moved(plan.step);
        self.left -= 1.0;
        if self.holding {
            self.play += plan.written / plan.stretch;
        }
        self.last = out;
        out
    }
}

/// A whole recording at another length, its pitch unchanged: every cycle plays on from where the clock
/// is in the original. The first begins with the sound and the last ends with it. The new one has
/// `frames.len() * factor` samples, rounded.
pub fn stretch(frames: &[Frame], factor: f64, cycle: f64, fade: f64, quantiser: &Quantiser) -> Vec<Frame> {
    let had = frames.len() as f64;
    let total = (had * factor).round();
    let cycle = cycle.min(total * 0.5).min(had).max(2.0);
    let fade = fade.clamp(0.0, cycle * 0.5);
    let pace = if total > cycle { (had - cycle) / (total - cycle) } else { 1.0 };
    let begin = |n: f64| (n * cycle).floor();
    // Where the cycle `n` reads at the time `t`.
    let read = |n: f64, t: f64| {
        let from = (n * cycle * pace).min(had - (total - begin(n)).min(cycle)).max(0.0).floor();
        frames.get((from + t - begin(n)) as usize).copied().unwrap_or([0.0; 2])
    };
    (0..total as usize)
        .map(|t| {
            let t = t as f64;
            let n = ((t + 1.0) / cycle).ceil() - 1.0;
            let now = read(n, t);
            let into = t - begin(n);
            if n < 1.0 || into >= fade {
                return now;
            }
            let (before, x) = (read(n - 1.0, t), (into / fade) as f32);
            std::array::from_fn(|c| quantiser.quantise(before[c] + (now[c] - before[c]) * x))
        })
        .collect()
}
