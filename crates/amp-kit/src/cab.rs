//! Speakers in boxes, heard by two microphones.
//!
//! A guitar speaker is a filter with a character: nothing under the resonance of its box, a few
//! uneven peaks where the cone stops moving as one piece and rings (1.5 to 4.5 kHz), and next to
//! nothing above. That is what makes an amp sound like a guitar and not like a bee. The curves
//! follow data sheets and measurements of the usual drivers in the usual boxes (Jensen, Celestion,
//! CTS, Eminence): resonance, break-up peaks, roll-off. Neighbouring cones arrive a little later at
//! the microphone and comb the highs.
//!
//! The left and the right microphone stand a little nearer to and further from the middle of the
//! cone. Lows are the same in both.

use crate::mono::peak;
use crate::section::{Coefs, Section};
use crate::{CabKind, CabSettings, MAX_BLOCK};
use bass_fx::parts::{guard, out, peak_of, unit, warp, Lin, Line, Pair, Tail};

const BELLS: usize = 6;
const SECTIONS: usize = BELLS + 5;
/// How long one cabinet takes to fade into another, in seconds.
const FADE: f64 = 0.012;
/// How long the microphones take to follow, in seconds.
const LAG: f64 = 0.012;
/// How far the two microphones are apart, on the scale of Mic Place.
const APART: f64 = 0.11;

/// One cabinet.
struct Speakers {
    /// Resonance of driver and box: Hz, and how much it rings.
    bottom: (f64, f64),
    /// An open back cancels lows, a closed one or a horn adds them: Hz, dB.
    back: (f64, f64),
    /// Peaks and dips: Hz, Q, dB.
    bells: [(f64, f64, f64); BELLS],
    /// Where the highs end, and how hard.
    top: f64,
    /// Neighbouring cones: milliseconds later, loudness.
    neighbour: (f64, f64),
    /// How much of the highs the edge of the cone lacks, dB.
    edge: f64,
    /// Hz of the allpass that turns the lows of the cable the way box and amp turn theirs, so that
    /// Direct adds to them.
    cable: f64,
    /// Octaves where it should be as loud as what went in, Hz.
    level: (f64, f64),
}

const SPEAKERS: [Speakers; CabKind::ALL.len() - 1] = [
    // 1x12 open: small, woody, honest.
    Speakers {
        bottom: (98.0, 1.1),
        back: (170.0, -2.5),
        bells: [(210.0, 1.2, 2.0), (520.0, 1.3, -3.0), (1350.0, 2.2, 1.5), (2350.0, 3.2, 5.0), (3250.0, 4.5, 5.5), (4150.0, 6.0, -3.0)],
        top: 5000.0,
        neighbour: (0.0, 0.0),
        edge: -11.0,
        cable: 112.0,
        level: (150.0, 1600.0),
    },
    // 2x12 open: wide, glassy, the clean one.
    Speakers {
        bottom: (82.0, 0.9),
        back: (140.0, -1.5),
        bells: [(180.0, 1.0, 1.5), (430.0, 1.2, -2.5), (1700.0, 2.0, 1.0), (2650.0, 3.5, 4.0), (3600.0, 4.5, 5.0), (4700.0, 6.0, 2.0)],
        top: 5700.0,
        neighbour: (0.42, 0.22),
        edge: -11.0,
        cable: 95.0,
        level: (150.0, 1600.0),
    },
    // 4x10 open: quick and bright, chops like a knife.
    Speakers {
        bottom: (96.0, 0.85),
        back: (180.0, -2.0),
        bells: [(250.0, 1.2, 1.5), (650.0, 1.4, -2.0), (1450.0, 2.2, 2.5), (2900.0, 3.0, 4.5), (4200.0, 4.5, 4.5), (5400.0, 6.0, -2.0)],
        top: 6200.0,
        neighbour: (0.31, 0.3),
        edge: -10.0,
        cable: 110.0,
        level: (150.0, 1600.0),
    },
    // 4x12 closed: a chest, a dip above it, and a snarl.
    Speakers {
        bottom: (88.0, 1.25),
        back: (150.0, 1.5),
        bells: [(125.0, 1.4, 2.5), (390.0, 1.3, -4.5), (1250.0, 2.0, 2.0), (2250.0, 3.0, 5.5), (3700.0, 4.0, 4.0), (4600.0, 6.0, -4.0)],
        top: 4900.0,
        neighbour: (0.36, 0.25),
        edge: -12.0,
        cable: 102.0,
        level: (120.0, 1600.0),
    },
    // 1x15 bass: round and deep, a little nose, soft on top.
    Speakers {
        bottom: (40.0, 0.8),
        back: (90.0, 2.0),
        bells: [(72.0, 0.9, 1.0), (330.0, 0.9, -3.0), (620.0, 1.5, -1.0), (1350.0, 2.0, 3.0), (2300.0, 3.0, 2.5), (3000.0, 5.0, -3.0)],
        top: 3400.0,
        neighbour: (0.0, 0.0),
        edge: -9.0,
        cable: 46.0,
        level: (50.0, 700.0),
    },
    // 8x10 bass: a wall that punches. Sealed, so the very bottom falls away early but slowly.
    Speakers {
        bottom: (50.0, 0.62),
        back: (110.0, 0.0),
        bells: [(105.0, 0.9, 2.0), (450.0, 1.0, -2.5), (900.0, 1.6, 2.0), (1900.0, 2.4, 3.0), (2900.0, 3.5, 4.5), (4000.0, 5.0, -2.0)],
        top: 4600.0,
        neighbour: (0.28, 0.35),
        edge: -9.0,
        cable: 72.0,
        level: (55.0, 900.0),
    },
    // 2x18 scoop: the sound system. A folded horn pushes from 45 to 180 Hz and hardly speaks above.
    Speakers {
        bottom: (34.0, 0.95),
        back: (230.0, 8.0),
        bells: [(52.0, 1.4, 2.5), (96.0, 1.8, 1.5), (165.0, 3.0, -1.5), (420.0, 1.4, -3.5), (1100.0, 1.5, 2.0), (1900.0, 2.5, 2.0)],
        top: 2300.0,
        neighbour: (0.0, 0.0),
        edge: -6.0,
        cable: 28.0,
        level: (42.0, 400.0),
    },
    // 1x12 jazz: a heavy cone in a nearly closed little box, round and dark.
    Speakers {
        bottom: (78.0, 0.9),
        back: (150.0, 0.5),
        bells: [(190.0, 0.9, 1.5), (480.0, 0.9, -1.0), (900.0, 1.2, 1.0), (1700.0, 1.8, 2.0), (2500.0, 2.4, 1.5), (3600.0, 3.0, -2.0)],
        top: 3700.0,
        neighbour: (0.0, 0.0),
        edge: -9.0,
        cable: 90.0,
        level: (120.0, 1500.0),
    },
    // 2x12 chime: light cones and strong magnets: they answer at once and ring softly at the top.
    Speakers {
        bottom: (86.0, 0.85),
        back: (150.0, -2.0),
        bells: [(200.0, 1.0, 1.0), (560.0, 1.1, -2.0), (1300.0, 1.6, 2.0), (2300.0, 2.2, 4.0), (3900.0, 2.6, 4.5), (5300.0, 3.0, 1.0)],
        top: 6000.0,
        neighbour: (0.38, 0.22),
        edge: -11.0,
        cable: 98.0,
        level: (150.0, 1600.0),
    },
    // 4x15: a wardrobe of the sound systems: deep, broad, and it still says the notes.
    Speakers {
        bottom: (36.0, 0.85),
        back: (100.0, 3.0),
        bells: [(58.0, 0.9, 1.5), (210.0, 0.9, -1.0), (420.0, 1.0, -2.5), (900.0, 1.4, 1.5), (1700.0, 1.8, 2.0), (2600.0, 2.5, -2.0)],
        top: 2700.0,
        neighbour: (0.45, 0.3),
        edge: -8.0,
        cable: 38.0,
        level: (45.0, 600.0),
    },
    // 1x18 folded: the way out is longer than the box is tall. Pushes from 38 to 130 Hz, honks a little, then ends.
    Speakers {
        bottom: (37.0, 1.1),
        back: (170.0, 7.0),
        bells: [(48.0, 1.2, 2.0), (82.0, 1.5, 2.0), (130.0, 2.0, 1.0), (260.0, 1.4, -3.0), (480.0, 1.6, 2.0), (1000.0, 1.6, -1.5)],
        top: 1500.0,
        neighbour: (0.0, 0.0),
        edge: -6.0,
        cable: 31.0,
        level: (42.0, 300.0),
    },
];

/// Frames between new filters while a microphone moves.
const PIECE: usize = 16;
/// Filters that are run together.
const GROUP: usize = 3;

/// A tuned cabinet.
#[derive(Clone, Copy)]
struct Tuning {
    c: [Coefs; SECTIONS],
    level: f64,
}

/// `age`: a cone that has been played for years is soft. It rings less, stops earlier and gently, and
/// its edge gives, so that it goes a little deeper.
fn tune(kind: CabKind, mic: f64, age: f64, sr: f64) -> Tuning {
    let Some(s) = (kind as usize).checked_sub(1).map(|i| &SPEAKERS[i]) else {
        return Tuning { c: [Coefs::FLAT; SECTIONS], level: 1.0 };
    };
    // Left nearer to the middle of the cone, right nearer to its edge.
    let place = [(mic - APART).max(0.0), (mic + APART).min(1.0)];
    // The right one hears peaks of its own: another spot of paper.
    const OTHER: [f64; BELLS] = [1.0, 1.0, 1.04, 0.955, 1.05, 0.96];
    let mut c = [Coefs::FLAT; SECTIONS];
    c[0] = Coefs::high(s.bottom.0 * (1.0 - 0.08 * age), s.bottom.1, sr);
    c[1] = Coefs::low_shelf(s.back.0, s.back.1 + 1.2 * age, sr);
    for (i, (hz, q, gain)) in s.bells.into_iter().enumerate() {
        // Off the middle the cone rings less at its highest peaks.
        let duller = if hz > 1500.0 { place.map(|p| 1.0 - 0.55 * p) } else { [1.0; 2] };
        let (gain, q) = if hz > 1200.0 { (gain * (1.0 - 0.6 * age), q * (1.0 - 0.4 * age)) } else { (gain, q) };
        c[2 + i] = Coefs::bell([hz, hz * OTHER[i]], q, duller.map(|d| gain * if gain > 0.0 { d } else { 1.0 }), sr);
    }
    c[BELLS + 2] = Coefs::high_shelf(2300.0f64.min(0.8 * s.top), place.map(|p| s.edge * p.powf(1.2) + 2.0 * (1.0 - p)), sr);
    // Four poles that end the sound: steep, with a small shoulder.
    let top = place.map(|p| s.top * (1.12 - 0.36 * p) * (1.0 - 0.28 * age));
    c[BELLS + 3] = Coefs::low(top, 1.15 - 0.4 * age, sr);
    c[BELLS + 4] = Coefs::low(top.map(|t| t * 1.12), 0.62, sr);
    let mut t = Tuning { c, level: 1.0 };
    // Loudness with the microphones where they usually are, whatever the cabinet.
    let (from, to) = s.level;
    const STEPS: usize = 12;
    let at = |i: usize| warp(from * (to / from).powf(i as f64 / (STEPS - 1) as f64), sr);
    let sum: f64 = (0..STEPS).map(|i| t.gain(at(i), 0).powi(2)).sum();
    t.level = (STEPS as f64 / sum).sqrt();
    t
}

impl Tuning {
    /// At the frequency whose [`warp`] is `at`.
    fn gain(&self, at: f64, side: usize) -> f64 {
        self.level * self.c.iter().map(|c| c.at(at, side)).map(|[re, im]| (re * re + im * im).sqrt()).product::<f64>()
    }
}

/// A cabinet and what it remembers.
struct Bank {
    kind: CabKind,
    tuning: Tuning,
    s: [Section; SECTIONS],
    dull: Pair,
}

impl Bank {
    fn new(kind: CabKind, mic: f64, age: f64, sr: f64) -> Self {
        Self { kind, tuning: tune(kind, mic, age, sr), s: [Section::default(); SECTIONS], dull: Pair::ZERO }
    }

    fn run(&mut self, line: &Line, x: &[f32], y: &mut [Pair], to: Option<Tuning>, sr: f64) {
        let n = x.len();
        if self.kind == CabKind::Off {
            for (y, x) in y.iter_mut().zip(x) {
                *y = Pair::of(f64::from(*x));
            }
            return;
        }
        let s = &SPEAKERS[self.kind as usize - 1];
        let (late, much) = s.neighbour;
        let delay = 1e-3 * late * sr;
        let fair = 1.0 / (1.0 + much);
        let soft = { let g = warp(2600.0, sr); g / (1.0 + g) };
        let from = self.tuning;
        // While a microphone moves, the filters follow in small steps.
        let mut now = from;
        for (piece, (y, x)) in y.chunks_mut(PIECE).zip(x.chunks(PIECE)).enumerate() {
            let done = piece * PIECE;
            if let Some(to) = &to {
                let share = (done + x.len()) as f64 / n as f64;
                for ((now, a), b) in now.c.iter_mut().zip(&from.c).zip(&to.c) {
                    *now = a.toward(b, share);
                }
                now.level = from.level + (to.level - from.level) * share;
            }
            for (i, (y, x)) in y.iter_mut().zip(x).enumerate() {
                let mut v = Pair::of(f64::from(*x));
                if much > 0.0 {
                    // The line already holds this whole block.
                    let back = (n - done - i) as f64;
                    let other = Pair([line.read_side(back + delay, 0), line.read_side(back + delay * 1.31, 0)]);
                    let step = (other - self.dull) * soft;
                    let low = self.dull + step;
                    self.dull = low + step;
                    v = (v + low * much) * fair;
                }
                *y = v * now.level;
            }
            // A few filters at a time: the processor can then work on several samples at once.
            for (s, c) in self.s.chunks_mut(GROUP).zip(now.c.chunks(GROUP)) {
                for y in y.iter_mut() {
                    *y = s.iter_mut().zip(c).fold(*y, |v, (s, c)| s.tick(c, v));
                }
            }
        }
        self.tuning = to.unwrap_or(from);
        self.s.iter_mut().for_each(Section::flush);
        self.dull.flush();
    }
}

/// Speaker cabinet with two microphones, and the cable that goes past it.
pub struct Cab {
    sr: f64,
    target: CabSettings,
    old: f32,
    /// Direct at the end of the last block.
    now: Option<f64>,
    mic: f64,
    age: f64,
    playing: Bank,
    /// The cabinet before, and how far the one playing has taken over from it.
    leaving: Option<(Bank, f64)>,
    line: Line,
    cable: Line,
    /// State and tuning of the allpass of the cable, and how long it waits (frames).
    turned: f64,
    turn: f64,
    late: f64,
    tail: Tail,
}

impl Cab {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        Self {
            sr,
            target: CabSettings::default(),
            old: 0.0,
            now: None,
            mic: 0.35,
            age: 0.0,
            playing: Bank::new(CabKind::Off, 0.35, 0.0, sr),
            leaving: None,
            line: Line::new((0.002 * sr) as usize + MAX_BLOCK),
            cable: Line::new((0.002 * sr) as usize + MAX_BLOCK),
            turned: 0.0,
            turn: 0.0,
            late: 0.0,
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &CabSettings) {
        self.target = *settings;
    }

    /// 0..=1: new speakers, or some that have been played for decades. (Not in [`CabSettings`], so that
    /// whoever has no use for it need not know.)
    pub fn set_age(&mut self, age: f32) {
        self.old = age;
    }

    /// `amp` is what the amp gives, `cable` the instrument as it went into the amp (it is mixed in
    /// by Direct, a little later so that the two arrive together). All four are equally long; `l`
    /// and `r` are overwritten.
    pub fn process(&mut self, amp: &[f32], cable: &[f32], l: &mut [f32], r: &mut [f32]) {
        for (((amp, cable), l), r) in
            amp.chunks(MAX_BLOCK).zip(cable.chunks(MAX_BLOCK)).zip(l.chunks_mut(MAX_BLOCK)).zip(r.chunks_mut(MAX_BLOCK))
        {
            self.block(amp, cable, l, r);
        }
    }

    fn block(&mut self, amp: &[f32], cable: &[f32], l: &mut [f32], r: &mut [f32]) {
        let n = amp.len().min(cable.len()).min(l.len()).min(r.len());
        let input = peak(amp).max(peak(cable));
        let mut x = [0.0f32; MAX_BLOCK];
        for ((x, amp), cable) in x.iter_mut().zip(amp).zip(cable) {
            *x = guard(*amp);
            self.line.push(Pair::of(f64::from(*x)));
            self.cable.push(Pair::of(f64::from(guard(*cable))));
        }
        let x = &x[..n];

        let (mic, age) = (unit(self.target.mic), unit(self.old));
        let to = unit(self.target.direct);
        let fresh = self.now.is_none();
        if fresh {
            (self.mic, self.age) = (mic, age);
            self.playing = Bank::new(self.target.kind, mic, age, self.sr);
            self.leaving = None;
        }
        let from = self.now.replace(to).unwrap_or(to);
        let share = 1.0 - (-(n as f64) / (LAG * self.sr)).exp();
        let moved = [(self.mic, mic), (self.age, age)].map(|(now, to)| dsp_kit::smooth::follow(now, to, share, 1e-3));
        let moving = moved != [self.mic, self.age];
        [self.mic, self.age] = moved;
        if self.leaving.is_none() && self.playing.kind != self.target.kind {
            let next = Bank::new(self.target.kind, self.mic, self.age, self.sr);
            self.leaving = Some((std::mem::replace(&mut self.playing, next), 0.0));
        }

        let sr = self.sr;
        let tuning = |bank: &Bank| moving.then(|| tune(bank.kind, moved[0], moved[1], sr));
        let mut y = [Pair::ZERO; MAX_BLOCK];
        let to_now = tuning(&self.playing);
        self.playing.run(&self.line, x, &mut y[..n], to_now, sr);
        if let Some((bank, done)) = &mut self.leaving {
            let mut old = [Pair::ZERO; MAX_BLOCK];
            let to_old = tuning(bank);
            bank.run(&self.line, x, &mut old[..n], to_old, sr);
            let next = (*done + n as f64 / (FADE * sr)).min(1.0);
            let mut share = Lin::new(*done, next, n);
            for (y, old) in y[..n].iter_mut().zip(old) {
                let s = share.next();
                *y = old + (*y - old) * (s * s * (3.0 - 2.0 * s));
            }
            *done = next;
            if next >= 1.0 {
                self.leaving = None;
            }
        }

        if from > 0.0 || to > 0.0 {
            self.add_cable(&mut y[..n], Lin::new(from, to, n), fresh);
        } else {
            self.turned = 0.0;
        }
        for ((l, r), y) in l.iter_mut().zip(r.iter_mut()).zip(y).take(n) {
            (*l, *r) = (out(y.0[0]), out(y.0[1]));
        }
        self.tail.feed(input.max(peak_of(&l[..n], &r[..n])), n);
    }

    /// Fades between what is in `y` and the cable, which waits for the amp and the steep end of the
    /// cabinet and has its lows turned like theirs.
    fn add_cable(&mut self, y: &mut [Pair], mut direct: Lin, fresh: bool) {
        let (hz, wait) = match (self.playing.kind as usize).checked_sub(1).map(|i| &SPEAKERS[i]) {
            Some(s) => (s.cable, 0.37 / s.top),
            None => (1.0, 0.0),
        };
        let n = y.len();
        let to = [warp(hz, self.sr), crate::Amp::LATENCY + wait * self.sr];
        let share = if fresh { 1.0 } else { 1.0 - (-(n as f64) / (0.5 * FADE * self.sr)).exp() };
        let from = if fresh { to } else { [self.turn, self.late] };
        [self.turn, self.late] = [0, 1].map(|i| from[i] + (to[i] - from[i]) * share);
        let (mut turn, mut late) = (Lin::new(from[0], self.turn, n), Lin::new(from[1], self.late, n));
        for (i, y) in y.iter_mut().enumerate() {
            let x = self.cable.read_side((n - i) as f64 + late.next(), 0);
            let g = turn.next();
            let step = (x - self.turned) * (g / (1.0 + g));
            let low = self.turned + step;
            self.turned = low + step;
            *y = *y + (Pair::of(x - 2.0 * low) - *y) * direct.next();
        }
        crate::mono::flush(&mut self.turned);
    }

    /// Gain in dB of left (0) or right (1) at `hz` as it is tuned now, without the neighbours and
    /// Direct: for drawing.
    pub fn curve(&self, hz: f32, side: usize) -> f32 {
        20.0 * self.playing.tuning.gain(warp(f64::from(hz), self.sr), side.min(1)).max(1e-6).log10() as f32
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.leaving = None;
        self.line.clear();
        self.cable.clear();
        self.turned = 0.0;
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.1 * self.sr) as usize)
    }
}

const _: () = assert!(CabKind::ALL.len() == SPEAKERS.len() + 1);
