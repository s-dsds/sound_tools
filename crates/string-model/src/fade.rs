//! How an old note ends when the next one begins on the same string, so that all that is heard of it is
//! the new one.

use crate::pair::Pair;
use crate::string::StringVoice;
use crate::trip;

/// Seconds that each of the four stages takes in which a cut note falls.
const FALL: f64 = 0.0012;
/// Seconds to look back for where it was going, and for how loud it was.
const BACK: f64 = 0.0001;
const LOUD: f64 = 0.004;
/// Samples that are kept to look back at.
const PAST: usize = 32;

/// What is still heard of a note that was cut. It goes on the way it was going at first and then
/// bends down to nothing: a fall that starts with a kink ticks, and on a dark string nothing hides that.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fade<const N: usize> {
    stages: [[f64; N]; 4],
    follow: f64,
    /// What was heard last. All else about it is only worked out when a note is cut.
    past: [[f64; N]; PAST],
    at: usize,
    late_follow: f64,
    /// How far a stage is behind a line for each that a follower of what is kept is.
    behind: f64,
    /// Mean square of what was heard.
    level: [f64; N],
    level_follow: f64,
    pub on: bool,
}

impl<const N: usize> Fade<N> {
    pub fn new(rate: f64) -> Self {
        let follow = |seconds: f64| 1.0 - (-1.0 / (seconds * rate)).exp();
        let (follow, late_follow) = (follow(FALL), follow(BACK));
        let late = (1..PAST).fold(0.0, |late, k| late + (k as f64 - late) * late_follow);
        let behind = (1.0 / follow - 1.0) / ((PAST - 1) as f64 - late);
        let level_follow = 1.0 - (-(PAST as f64) / (LOUD * rate)).exp();
        let zero = [0.0; N];
        let (stages, past) = ([zero; 4], [zero; PAST]);
        Self { stages, follow, past, at: 0, late_follow, behind, level: zero, level_follow, on: false }
    }

    /// Every sample of the note.
    #[inline(always)]
    pub fn hear(&mut self, x: [f64; N]) {
        self.past[self.at] = x;
        self.at = (self.at + 1) % PAST;
        if self.at == 0 {
            self.weigh();
        }
    }

    #[inline(never)]
    fn weigh(&mut self) {
        for n in 0..N {
            let mean = self.past.iter().map(|x| x[n] * x[n]).sum::<f64>() / PAST as f64;
            self.level[n] += (mean - self.level[n]) * self.level_follow;
        }
    }

    /// Which way it was going: how far the last is from a follower of them all.
    fn way(&self, n: usize) -> f64 {
        let x = |k: usize| self.past[(self.at + k) % PAST][n];
        x(PAST - 1) - (1..PAST).fold(x(0), |late, k| late + (x(k) - late) * self.late_follow)
    }

    /// `x`, the part `by` of the note, is to be heard no more.
    pub fn take(&mut self, x: [f64; N], by: f64) {
        for n in 0..N {
            // Each stage as far behind the one before as a straight line would leave it. But not from the
            // middle of a stroke: that would go on to where no string ever was.
            let most = 2.0 * self.level[n].sqrt();
            let behind = (self.way(n) * self.behind).clamp(-most, most) * by;
            for (i, s) in self.stages.iter_mut().enumerate() {
                s[n] += x[n] + behind * (3 - i) as f64;
            }
        }
        self.on = true;
    }

    pub fn now(&self) -> [f64; N] {
        self.stages[3]
    }

    /// What is left of it a sample later.
    pub fn next(&mut self) -> [f64; N] {
        let mut to = [0.0; N];
        for s in &mut self.stages {
            for n in 0..N {
                s[n] += (to[n] - s[n]) * self.follow;
            }
            to = *s;
        }
        if self.stages[0].iter().chain(&to).all(|v| v.abs() < 1e-15) {
            self.stages = [[0.0; N]; 4];
            self.on = false;
        }
        to
    }

    pub fn clear(&mut self) {
        self.stages = [[0.0; N]; 4];
        self.past = [[0.0; N]; PAST];
        (self.at, self.level, self.on) = (0, [0.0; N], false);
    }
}

impl StringVoice {
    /// Takes the wave's mean out of both and leaves `ring_on` of the rest.
    pub(crate) fn calm(&mut self, ring_on: f64) {
        // The outside hears the note stop within a few milliseconds, not in one sample.
        let pull = (self.waves.inc(0) - self.was_in) * 2.0 - self.hidden;
        self.gone.take((pull * (ring_on - 1.0)).0, ring_on - 1.0);
        // Or what the string leans on there would be a step to what is left of it.
        self.bridge = self.bridge * ring_on;
        let near = self.reach.0[0].max(self.reach.0[1]) as usize;
        let mut mean = Pair::ZERO;
        for k in 0..self.far {
            mean -= self.waves.inc(k);
        }
        for k in 1..=near {
            mean += self.waves.out(k);
        }
        let mean = mean * (1.0 / (self.far + near) as f64);
        for k in 1..=near + trip::PAST {
            let i = self.waves.out_at(k);
            self.waves.cells[i] = (self.waves.cells[i] - mean) * ring_on;
        }
        for k in 0..self.far {
            let i = self.waves.in_at(k);
            self.waves.cells[i] = (self.waves.cells[i] + mean) * ring_on;
        }
        self.end.shift(-mean);
        self.end.scale(ring_on);
        self.was_in = (self.was_in + mean) * ring_on;
        self.still = (self.still + mean) * ring_on;
        self.hidden = self.hidden * ring_on;
        self.sense.scale(ring_on);
        for t in &mut self.touches {
            t.scale(ring_on);
        }
        self.hair.scale(ring_on);
        for l in [&mut self.landing, &mut self.lifting].into_iter().flatten() {
            (l.off, l.swing, l.speed) = (l.off * ring_on, l.swing * ring_on, l.speed * ring_on);
        }
        self.board.scale(ring_on);
        self.energy = self.energy * (ring_on * ring_on);
    }

    /// Nothing moves any more, and the rig is to fade out what was still heard of it.
    pub(crate) fn fade(&mut self) {
        let left = (self.waves.inc(0) - self.was_in) * 2.0 - self.hidden - Pair(self.gone.now());
        let heard = self.sense.heard();
        self.rest();
        self.left = left * (self.resistance * self.tie);
        self.left_heard = heard;
    }
}
