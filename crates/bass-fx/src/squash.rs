//! Multiband squash: three bands, each pushed down from above and pulled up from below toward the
//! same level, until everything is in your face.

use crate::split::{Corner, Crossover};
use crate::tools::{clamp, db, guard, out, peak_of, pieces, unit, warp, Lin, Pair, Tail};
use crate::SquashSettings;
use std::array::from_fn;

const CROSS_HZ: [f64; 2] = [88.3, 2500.0];

struct Band {
    /// Above this level (dB, RMS) it is pushed down, by `over`.
    top: f64,
    over: f64,
    /// Below this one it is pulled up.
    bottom: f64,
    /// Seconds.
    attack: f64,
    release: f64,
    /// dB that bring the squashed band back up.
    makeup: f64,
}

const BANDS: [Band; 3] = [
    Band { top: -33.8, over: 1.0 - 1.0 / 66.7, bottom: -40.8, attack: 0.048, release: 0.28, makeup: 18.0 },
    Band { top: -30.2, over: 1.0 - 1.0 / 66.7, bottom: -41.8, attack: 0.022, release: 0.28, makeup: 14.0 },
    Band { top: -35.5, over: 1.0, bottom: -40.8, attack: 0.0135, release: 0.13, makeup: 15.0 },
];
/// How far quiet sound is pulled toward `bottom`.
const UNDER: f64 = 1.0 - 1.0 / 4.17;
/// Between these levels the squash lets go, so that hiss and silence are left alone.
const GATE: [f64; 2] = [-86.0, -66.0];
/// Frames between new gains, counted by the unit itself so that blocks do not matter.
const GRID: usize = 16;

/// How far ahead Catch hears, in seconds.
const AHEAD: f64 = 0.003;
/// After a start, the attacks are quicker for this long.
const START: f64 = 0.03;
/// And this long what comes out of silence takes to be pulled up.
const OPEN: f64 = 0.015;
/// A band starts when it is this many times (12 dB) more powerful than what was heard of it.
const JUMP: f64 = 16.0;
/// And 6 dB over the peaks it had lately (forgotten in 50 ms): a pulse train is no row of starts.
const FRESH: f64 = 4.0;
const LATELY: f64 = 0.05;
/// Below this a band was silent (-70 dB).
const SILENT: f64 = 1e-7;

/// Hears a band a little ahead, so that the first moment of a note is not let through before the
/// squash knows it is there.
struct Ear {
    line: Vec<Pair>,
    at: usize,
    /// The highest power of the band still to come: its last two halves of the look-ahead.
    peaks: [f64; 2],
    /// The highest lately.
    recent: f64,
    /// Seconds since a start, and since one out of silence.
    since: f64,
    since_silence: f64,
    /// Frames for which the level is held up to the peak.
    held: usize,
}

impl Ear {
    fn new(frames: usize) -> Self {
        Self { line: vec![Pair::ZERO; frames], at: 0, peaks: [0.0; 2], recent: 0.0, since: 1.0, since_silence: 1.0, held: 0 }
    }

    fn reset(&mut self) {
        self.line.fill(Pair::ZERO);
        (self.at, self.peaks, self.recent) = (0, [0.0; 2], 0.0);
        (self.since, self.since_silence, self.held) = (1.0, 1.0, 0);
    }

    /// Takes the band as it comes in with its power `p`, hands it out late.
    #[inline(always)]
    fn tick(&mut self, x: Pair, p: f64) -> Pair {
        self.peaks[1] = self.peaks[1].max(p);
        let late = std::mem::replace(&mut self.line[self.at], x);
        self.at += 1;
        if 2 * self.at == self.line.len() || self.at == self.line.len() {
            self.at %= self.line.len();
            // The older half has gone out by now, or is about to.
            self.peaks = [self.peaks[1], p];
        }
        late
    }

    fn peak(&self) -> f64 {
        self.peaks[0].max(self.peaks[1])
    }
}

/// Three-band up-and-down compressor.
pub struct Squash {
    sr: f64,
    target: SquashSettings,
    /// Band levels (gains) and depth at the end of the last block.
    now: Option<[f64; 3]>,
    first: Crossover,
    second: Crossover,
    turn: Crossover,
    corners: [Corner; 2],
    /// Smoothed power per band.
    power: [f64; 3],
    db: [f64; 3],
    gain: [Lin; 3],
    last_gain: [f64; 3],
    left: usize,
    /// How much of Catch and Release Tilt there is, 0..=1. Without Catch nothing is late.
    catch: f64,
    tilt: f64,
    ears: [Ear; 3],
    tail: Tail,
}

impl Squash {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        Self {
            sr,
            target: SquashSettings::default(),
            now: None,
            first: Crossover::default(),
            second: Crossover::default(),
            turn: Crossover::default(),
            corners: CROSS_HZ.map(|hz| Corner::of(warp(hz, sr))),
            power: [0.0; 3],
            db: [0.0; 3],
            gain: [Lin::new(1.0, 1.0, 1); 3],
            last_gain: [1.0; 3],
            left: 0,
            catch: 0.0,
            tilt: 0.0,
            // Two equal halves.
            ears: from_fn(|_| Ear::new(2 * (0.5 * AHEAD * sr).round() as usize)),
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &SquashSettings) {
        self.target = *settings;
    }

    /// How well it catches the start of a note, 0..=1. Above 0 the sound comes out
    /// [`Squash::latency`] frames late; going there or back jumps.
    pub fn set_catch(&mut self, catch: f32) {
        let catch = unit(catch);
        if (catch > 0.0) != (self.catch > 0.0) {
            self.ears.iter_mut().for_each(Ear::reset);
        }
        self.catch = catch;
    }

    /// How much sooner the higher bands let go than the lower ones, 0..=1.
    pub fn set_tilt(&mut self, tilt: f32) {
        self.tilt = unit(tilt);
    }

    /// Frames the sound comes later, if there is any Catch.
    pub fn latency(&self) -> usize {
        self.ears[0].line.len()
    }

    /// What each band is being turned up or down by, in dB (low, mid, high), for meters.
    pub fn gains(&self) -> [f32; 3] {
        self.db.map(|v| v as f32)
    }

    /// New gains for the next `GRID` frames.
    fn follow(&mut self) {
        let s = &self.target;
        let (depth, up, down) = (unit(s.depth), unit(s.up), unit(s.down));
        for (b, band) in BANDS.iter().enumerate() {
            let mut open = 1.0;
            if self.catch > 0.0 {
                let ear = &mut self.ears[b];
                // Known since the start of the look-ahead, and in force until the peak has passed.
                let peak = ear.peak();
                let seconds = GRID as f64 / self.sr;
                if peak > JUMP * self.power[b] && peak > FRESH * ear.recent && peak > SILENT {
                    if self.power[b] < SILENT {
                        ear.since_silence = 0.0;
                    }
                    if ear.held == 0 {
                        ear.since = 0.0;
                    }
                    ear.held = ear.line.len() + GRID;
                }
                if ear.held > 0 {
                    // A sine has half of its peak power.
                    self.power[b] = self.power[b].max(0.5 * peak * self.catch);
                    ear.held = ear.held.saturating_sub(GRID);
                }
                ear.recent = (ear.recent * (-seconds / LATELY).exp()).max(peak);
                let x = (ear.since_silence / (AHEAD + OPEN)).min(1.0);
                open = 1.0 - self.catch * (1.0 - x * x * (3.0 - 2.0 * x));
                ear.since += seconds;
                ear.since_silence += seconds;
            }
            let level = 10.0 * self.power[b].max(1e-12).log10();
            let gate = ((level - GATE[0]) / (GATE[1] - GATE[0])).clamp(0.0, 1.0);
            let gate = gate * gate * (3.0 - 2.0 * gate);
            let push = (level - band.top).max(0.0) * band.over * down;
            let pull = (band.bottom - level).max(0.0) * UNDER * up * open;
            self.db[b] = depth * gate * (pull - push + band.makeup * down);
            let to = db(self.db[b]);
            self.gain[b] = Lin::new(self.last_gain[b], to, GRID);
            self.last_gain[b] = to;
        }
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let input = peak_of(l, r);
        let s = self.target;
        let to = [s.low, s.mid, s.high].map(|v| db(clamp(v, -24.0, 24.0)));
        let from = self.now.replace(to).unwrap_or(to);
        let mut level: [Lin; 3] = from_fn(|b| Lin::new(from[b], to[b], n));
        let time = clamp(s.time, 0.1, 10.0) * self.sr;
        // Tilt: the low band lets go as ever, the high one in 40 ms.
        let release = |b: usize| if self.tilt > 0.0 { BANDS[b].release * [1.0f64, 0.38, 0.04 / 0.13][b].powf(self.tilt) } else { BANDS[b].release };
        let rates: [[f64; 2]; 3] = from_fn(|b| [BANDS[b].attack, release(b)].map(|t| 1.0 - (-1.0 / (t * time)).exp()));
        let quicker = 1.0 + 3.0 * self.catch;
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            if self.left == 0 {
                self.left = GRID;
                self.follow();
            }
            self.left -= 1;
            let x = Pair::new(guard(*l), guard(*r));
            let (low, rest) = self.first.tick(x, self.corners[0]);
            let (mid, high) = self.second.tick(rest, self.corners[1]);
            // The low band must turn its phases as the other two did, or the sum would dip.
            let bands = [self.turn.turn(low, self.corners[1]), mid, high];
            let mut y = Pair::ZERO;
            for b in 0..3 {
                let mut band = bands[b];
                let v = band.0;
                // Both sides together, so the picture stays put.
                let mut p = 0.5 * (v[0] * v[0] + v[1] * v[1]);
                let mut rate = rates[b][0];
                if self.catch > 0.0 {
                    band = self.ears[b].tick(band, p);
                    let v = band.0;
                    p = 0.5 * (v[0] * v[0] + v[1] * v[1]);
                    if self.ears[b].since < AHEAD + START {
                        rate = (rate * quicker).min(1.0);
                    }
                }
                let rate = if p > self.power[b] { rate } else { rates[b][1] };
                self.power[b] += (p - self.power[b]) * rate;
                y += band * (self.gain[b].next() * level[b].next());
            }
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        for c in [&mut self.first, &mut self.second, &mut self.turn] {
            c.flush();
        }
        self.tail.feed(input.max(peak_of(l, r)), n);
        if self.tail.over((0.1 * self.sr) as usize) {
            self.power.iter_mut().for_each(|p| *p = if *p < 1e-30 { 0.0 } else { *p });
        }
    }

    pub fn reset(&mut self) {
        self.now = None;
        for c in [&mut self.first, &mut self.second, &mut self.turn] {
            *c = Crossover::default();
        }
        (self.power, self.db, self.last_gain) = ([0.0; 3], [0.0; 3], [1.0; 3]);
        self.gain = [Lin::new(1.0, 1.0, 1); 3];
        self.left = 0;
        self.ears.iter_mut().for_each(Ear::reset);
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.1 * self.sr) as usize)
    }
}
