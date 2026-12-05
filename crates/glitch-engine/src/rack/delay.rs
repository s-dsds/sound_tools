//! Delay: a tempo-synced stereo echo "throw". The input is sent into the delay only while the
//! pad acts; the echoes ring on after release, on top of the sound. Each trip round the loop
//! goes through a low-pass and a gentle high-pass (Tone), and Spread crosses the loop over
//! between the sides (ping-pong: the input enters on the left, echoes alternate).

use super::{feed, Ctx, Slot};
use dsp_kit::delay::DelayLine;
use dsp_kit::filter::{one_pole_coef, OnePole};
use dsp_kit::smooth::coef;
use repeater_engine::DIVISIONS;

pub(super) const TIME: usize = 0;
pub(super) const FEEDBACK: usize = 1;
pub(super) const TONE: usize = 2;
pub(super) const SPREAD: usize = 3;
pub(super) const LEVEL: usize = 4;

/// Longest delay time; longer divisions (slow tempos) are cut to this.
pub const MAX_DELAY_SECONDS: f64 = 4.0;
/// Loop low-pass cutoff at Tone 0, and how many octaves higher it is at Tone 1.
const TONE_BOTTOM: f64 = 600.0;
const TONE_OCTAVES: f64 = 5.0;
/// Loop high-pass cutoff at Tone 0 and at Tone 1.
const LOW_CUT_DARK: f64 = 200.0;
const LOW_CUT_BRIGHT: f64 = 30.0;
/// Time constant of the delay time gliding to a new value (tempo or pad change).
const GLIDE_TIME: f64 = 0.05;

pub(super) struct Delay {
    lines: [DelayLine; 2],
    low_pass: [OnePole; 2],
    high_pass: [OnePole; 2],
    /// Delay in frames, gliding.
    delay: f64,
    fresh: bool,
}

impl Delay {
    pub fn new(sample_rate: f64) -> Self {
        let longest = (MAX_DELAY_SECONDS * sample_rate).ceil() as usize + 4;
        Self {
            lines: [DelayLine::new(longest), DelayLine::new(longest)],
            low_pass: [OnePole::default(); 2],
            high_pass: [OnePole::default(); 2],
            delay: 0.0,
            fresh: true,
        }
    }

    pub fn reset(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        self.low_pass = [OnePole::default(); 2];
        self.high_pass = [OnePole::default(); 2];
        self.fresh = true;
    }

    /// Returns the loudest echo and the delay, in frames.
    pub fn run(&mut self, l: &mut [f32], r: &mut [f32], slot: &mut Slot, ctx: &Ctx) -> Option<(f32, usize)> {
        let v = slot.values;
        let sr = ctx.sample_rate;
        let seconds = (DIVISIONS[v[TIME] as usize].1 * 60.0 / ctx.bpm).min(MAX_DELAY_SECONDS);
        let target = (seconds * sr).clamp(1.0, self.lines[0].max_delay() as f64);
        if self.fresh {
            self.delay = target;
            self.fresh = false;
        }
        let glide = coef(GLIDE_TIME, sr);
        let tone = f64::from(v[TONE]);
        let low_pass = one_pole_coef((TONE_BOTTOM * (TONE_OCTAVES * tone).exp2()).min(0.45 * sr), sr);
        let high_pass = one_pole_coef(LOW_CUT_DARK + (LOW_CUT_BRIGHT - LOW_CUT_DARK) * tone, sr);
        let feedback = v[FEEDBACK];
        let spread = v[SPREAD];
        let level = v[LEVEL] * ctx.amount;
        let mut peak = 0.0f32;
        let mut longest = 0.0f64;
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let e = slot.engage();
            self.delay += (target - self.delay) * glide;
            longest = longest.max(self.delay);
            let echo = [self.lines[0].read_cubic(self.delay), self.lines[1].read_cubic(self.delay)];
            let input = [e * *l, e * *r];
            let mono = 0.5 * (input[0] + input[1]);
            let send = [input[0] + spread * (mono - input[0]), (1.0 - spread) * input[1]];
            let back = [echo[0] + spread * (echo[1] - echo[0]), echo[1] + spread * (echo[0] - echo[1])];
            for c in 0..2 {
                let w = self.low_pass[c].low(low_pass, send[c] + feedback * back[c]);
                let w = self.high_pass[c].high(high_pass, w);
                self.lines[c].push(feed(w));
            }
            peak = peak.max(echo[0].abs()).max(echo[1].abs());
            *l += level * echo[0];
            *r += level * echo[1];
        }
        for p in self.low_pass.iter_mut().chain(&mut self.high_pass) {
            p.flush();
        }
        Some((peak, longest.ceil() as usize))
    }
}
