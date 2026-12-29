//! The filters. One [`Filter`] can be any of eighteen kinds; only the chosen one does any work.

mod comb;
mod ladder;
mod phase;
mod rows;
mod svf;
mod vowel;

pub(crate) use phase::AllpassChain;

use crate::climb::Climb;
use crate::tools::{clamp, db, guard, out, peak_of, pieces, unit, Lin, Pair, Tail};
use crate::{FilterKind, FilterSettings, MAX_BLOCK};
use comb::Comb;
use ladder::{Acid, Ladder, Scream};
use rows::{NotchRow, Zap};
use svf::Clean;
use vowel::Vowel;

/// Settings made safe, as the cores take them. Each core works its coefficients out of these and
/// glides there from its last ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tuned {
    pub kind: FilterKind,
    pub cutoff: f64,
    pub reso: f64,
    pub drive: f64,
    pub morph: f64,
}

/// Input gain and the gain that takes the loudness back, for a drive of 0..=1 into a ceiling of 1.
/// At 0 the ceiling is already within reach: a little warmth, never sterile.
pub(crate) fn drive_gains(drive: f64) -> (f64, f64) {
    const REST: f64 = 0.7;
    // The level that keeps its loudness, about that of one oscillator.
    const LEVEL: f64 = 0.5;
    let pre = REST * db(30.0 * drive);
    (pre, LEVEL / crate::tools::soft(pre * LEVEL))
}

struct Cores {
    ladder: Ladder,
    acid: Acid,
    scream: Scream,
    /// With one filter, and with two in a row.
    clean: [Clean; 2],
    comb: Comb,
    phaser: AllpassChain<8>,
    vowel: Vowel,
    zap: Zap,
    row: NotchRow,
}

impl Cores {
    fn run(&mut self, s: &Tuned, l: &mut [f32], r: &mut [f32]) {
        use FilterKind::*;
        match s.kind {
            Ladder24 | Ladder12 => self.ladder.run(s, l, r),
            Acid => self.acid.run(s, l, r),
            Scream => self.scream.run(s, l, r),
            CombPlus | CombMinus => self.comb.run(s, l, r),
            Phaser => self.phaser.run_filter(s, l, r),
            Vowel => self.vowel.run(s, l, r),
            Zap => self.zap.run(s, l, r),
            NotchRow => self.row.run(s, l, r),
            Low12 | Low24 | Band12 | Band24 | High12 | High24 | Notch | Peak => self.clean[steep(s.kind)].run(s, l, r),
        }
    }

    /// Whether the curves they are driven into are averaged between samples.
    fn average(&mut self, on: bool) {
        self.ladder.average(on);
        self.acid.average(on);
        self.scream.average(on);
        self.clean.iter_mut().for_each(|c| c.average(on));
        self.comb.average(on);
        self.phaser.average(on);
        self.vowel.average(on);
        self.zap.average(on);
        self.row.average(on);
    }

    fn reset(&mut self, kind: FilterKind) {
        use FilterKind::*;
        match kind {
            Ladder24 | Ladder12 => self.ladder.reset(),
            Acid => self.acid.reset(),
            Scream => self.scream.reset(),
            CombPlus | CombMinus => self.comb.reset(),
            Phaser => self.phaser.reset(),
            Vowel => self.vowel.reset(),
            Zap => self.zap.reset(),
            NotchRow => self.row.reset(),
            Low12 | Low24 | Band12 | Band24 | High12 | High24 | Notch | Peak => self.clean[steep(kind)].reset(),
        }
    }
}

/// Which of the clean cores plays a kind.
fn steep(kind: FilterKind) -> usize {
    use FilterKind::*;
    usize::from(matches!(kind, Low24 | Band24 | High24))
}

/// Which kinds share a core, and so cannot run side by side while one fades into the other.
fn family(kind: FilterKind) -> u8 {
    use FilterKind::*;
    match kind {
        Ladder24 | Ladder12 => 0,
        CombPlus | CombMinus => 1,
        Acid => 2,
        Scream => 3,
        Phaser => 4,
        Vowel => 5,
        Zap => 8,
        NotchRow => 9,
        _ => 6 + steep(kind) as u8,
    }
}

/// How long one kind takes to fade into another, in seconds.
const KIND_FADE: f64 = 0.004;

/// One of eighteen stereo filters.
pub struct Filter {
    cores: Cores,
    target: FilterSettings,
    /// Mix and level the last block ended on; None after a reset.
    now: Option<(f64, f64)>,
    playing: FilterKind,
    /// The kind before, and how far the one playing has taken over from it.
    leaving: Option<(FilterKind, f64)>,
    fade_step: f64,
    /// Tells when the input went quiet, to let go of a filter that would sing on for ever.
    input: Tail,
    tail: Tail,
    let_go: usize,
    hold: usize,
    /// The clean quality, and the dry sample before.
    averaged: bool,
    last: Pair,
}

impl Filter {
    /// `sample_rate` is the rate it runs at.
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        Self {
            cores: Cores {
                ladder: Ladder::new(sr),
                acid: Acid::new(sr),
                scream: Scream::new(sr),
                clean: [Clean::new(sr), Clean::new(sr)],
                comb: Comb::new(sr),
                phaser: AllpassChain::new(sr),
                vowel: Vowel::new(sr),
                zap: Zap::new(sr),
                row: NotchRow::new(sr),
            },
            target: FilterSettings::default(),
            now: None,
            playing: FilterKind::Ladder24,
            leaving: None,
            fade_step: 1.0 / (KIND_FADE * sr),
            input: Tail::busy(),
            tail: Tail::new(),
            let_go: (0.25 * sr) as usize,
            // The longest comb holds 50 ms.
            hold: (0.06 * sr) as usize,
            averaged: false,
            last: Pair::ZERO,
        }
    }

    /// The clean quality: what it is driven into hardly folds back. Meant for four times the
    /// host's rate; to be chosen while nothing sounds.
    pub fn set_clean(&mut self, clean: bool) {
        self.averaged = clean;
        self.cores.average(clean);
    }

    pub fn set(&mut self, settings: &FilterSettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let s = &self.target;
        let (mix, level) = (unit(s.mix), db(clamp(s.level, -24.0, 24.0)));
        let (old_mix, old_level) = match self.now.replace((mix, level)) {
            Some(now) => {
                // Yet another kind waits until the last change is over.
                if s.kind != self.playing && self.leaving.is_none() {
                    if family(s.kind) != family(self.playing) {
                        self.cores.reset(s.kind);
                        self.leaving = Some((self.playing, 0.0));
                    }
                    self.playing = s.kind;
                }
                now
            }
            None => {
                self.playing = s.kind;
                (mix, level)
            }
        };
        let mut tuned = Tuned {
            kind: self.playing,
            cutoff: clamp(s.cutoff, 20.0, 20_000.0),
            reso: unit(s.reso),
            drive: unit(s.drive),
            morph: unit(s.morph),
        };

        let (mut dry_l, mut dry_r) = ([0.0f32; MAX_BLOCK], [0.0f32; MAX_BLOCK]);
        for (x, d) in l.iter_mut().zip(&mut dry_l).chain(r.iter_mut().zip(&mut dry_r)) {
            *x = guard(*x);
            *d = *x;
        }
        let input = peak_of(l, r);
        self.input.feed(input, n);
        if self.input.over(self.let_go) {
            tuned.reso = match tuned.kind {
                FilterKind::Scream => tuned.reso.min(0.5),
                // These cannot sing.
                FilterKind::Zap | FilterKind::NotchRow => tuned.reso,
                _ => tuned.reso.min(0.85),
            };
        }

        if let Some((old_kind, x)) = self.leaving {
            let mut share = Lin::new(x, x + n as f64 * self.fade_step, n);
            let share: [f32; MAX_BLOCK] = std::array::from_fn(|_| {
                let x = share.next().min(1.0);
                (x * x * (3.0 - 2.0 * x)) as f32
            });
            let (mut was_l, mut was_r) = (dry_l, dry_r);
            self.cores.run(&Tuned { kind: old_kind, ..tuned }, &mut was_l[..n], &mut was_r[..n]);
            if matches!(tuned.kind, FilterKind::CombPlus | FilterKind::CombMinus) {
                // The edge of a sound let in all at once would come back a delay later.
                l.iter_mut().zip(&share).chain(r.iter_mut().zip(&share)).for_each(|(x, s)| *x *= s);
            }
            self.cores.run(&tuned, l, r);
            for (i, share) in share[..n].iter().enumerate() {
                l[i] = was_l[i] + (l[i] - was_l[i]) * share;
                r[i] = was_r[i] + (r[i] - was_r[i]) * share;
            }
            let x = x + n as f64 * self.fade_step;
            self.leaving = (x < 1.0).then_some((old_kind, x));
        } else {
            self.cores.run(&tuned, l, r);
        }
        self.tail.feed(input.max(peak_of(l, r)), n);

        if (old_mix, old_level, mix, level) == (1.0, 1.0, 1.0, 1.0) {
            self.last = Pair::new(dry_l[n - 1], dry_r[n - 1]);
            return;
        }
        let (mut m, mut g) = (Lin::new(old_mix, mix, n), Lin::new(old_level, level, n));
        for i in 0..n {
            let mut dry = Pair::new(dry_l[i], dry_r[i]);
            if self.averaged {
                // As late as what was averaged.
                dry = (dry + std::mem::replace(&mut self.last, dry)) * 0.5;
            }
            let y = (dry + (Pair::new(l[i], r[i]) - dry) * m.next()) * g.next();
            l[i] = out(y.0[0]);
            r[i] = out(y.0[1]);
        }
    }

    pub fn reset(&mut self) {
        for kind in [FilterKind::Ladder24, FilterKind::Acid, FilterKind::Scream, FilterKind::Low12, FilterKind::Low24, FilterKind::CombPlus, FilterKind::Phaser, FilterKind::Vowel, FilterKind::Zap, FilterKind::NotchRow] {
            self.cores.reset(kind);
        }
        self.now = None;
        self.last = Pair::ZERO;
        self.leaving = None;
        self.input = Tail::busy();
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        // The low end of a Zap comes out after its highs have long gone.
        let late = if self.playing == FilterKind::Zap { 2 * self.cores.zap.late } else { 0 };
        self.tail.over(self.hold + late)
    }
}

/// A filter that works at a multiple of the rate it is called at, in the clean quality.
pub struct OverFilter {
    climb: Climb,
    filter: Filter,
}

impl OverFilter {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let climb = Climb::for_rate(sr, 4);
        let mut filter = Filter::new(sr * climb.factor() as f64);
        filter.set_clean(true);
        Self { climb, filter }
    }

    pub fn set(&mut self, settings: &FilterSettings) {
        self.filter.set(settings);
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let over = self.climb.factor();
        for (l, r) in l.chunks_mut(MAX_BLOCK / over).zip(r.chunks_mut(MAX_BLOCK / over)) {
            let mut steps = [Pair::ZERO; MAX_BLOCK];
            let (mut high_l, mut high_r) = ([0.0f32; MAX_BLOCK], [0.0f32; MAX_BLOCK]);
            for (i, (l, r)) in l.iter().zip(r.iter()).enumerate() {
                self.climb.up(Pair::new(guard(*l), guard(*r)), &mut steps[i * over..][..over]);
            }
            let n = l.len() * over;
            for ((s, l), r) in steps[..n].iter().zip(&mut high_l).zip(&mut high_r) {
                (*l, *r) = (out(s.0[0]), out(s.0[1]));
            }
            self.filter.process(&mut high_l[..n], &mut high_r[..n]);
            for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
                for (k, s) in steps[..over].iter_mut().enumerate() {
                    *s = Pair::new(high_l[i * over + k], high_r[i * over + k]);
                }
                let y = self.climb.down(&steps[..over]);
                (*l, *r) = (out(y.0[0]), out(y.0[1]));
            }
        }
        self.climb.flush();
    }

    pub fn reset(&mut self) {
        self.climb.reset();
        self.filter.reset();
    }

    pub fn idle(&self) -> bool {
        self.filter.idle()
    }
}
