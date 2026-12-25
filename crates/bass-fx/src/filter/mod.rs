//! The filters. One [`Filter`] can be any of sixteen kinds; only the chosen one does any work.

mod comb;
mod ladder;
mod phase;
mod svf;
mod vowel;

pub(crate) use phase::AllpassChain;

use crate::tools::{clamp, db, guard, out, peak_of, pieces, unit, Lin, Pair, Tail};
use crate::{FilterKind, FilterSettings, MAX_BLOCK};
use comb::Comb;
use ladder::{Acid, Ladder, Scream};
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
    clean: Clean,
    comb: Comb,
    phaser: AllpassChain<8>,
    vowel: Vowel,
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
            Low12 | Low24 | Band12 | Band24 | High12 | High24 | Notch | Peak => self.clean.run(s, l, r),
        }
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
            Low12 | Low24 | Band12 | Band24 | High12 | High24 | Notch | Peak => self.clean.reset(),
        }
    }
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
        _ => 6,
    }
}

/// One of sixteen stereo filters.
pub struct Filter {
    cores: Cores,
    target: FilterSettings,
    /// What the last block ended on; None after a reset.
    now: Option<(FilterKind, f64, f64)>,
    /// Tells when the input went quiet, to let go of a filter that would sing on for ever.
    input: Tail,
    tail: Tail,
    let_go: usize,
    hold: usize,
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
                clean: Clean::new(sr),
                comb: Comb::new(sr),
                phaser: AllpassChain::new(sr),
                vowel: Vowel::new(sr),
            },
            target: FilterSettings::default(),
            now: None,
            input: Tail::busy(),
            tail: Tail::new(),
            let_go: (0.25 * sr) as usize,
            // The longest comb holds 50 ms.
            hold: (0.06 * sr) as usize,
        }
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
        let mut tuned = Tuned {
            kind: s.kind,
            cutoff: clamp(s.cutoff, 20.0, 20_000.0),
            reso: unit(s.reso),
            drive: unit(s.drive),
            morph: unit(s.morph),
        };
        let (old_kind, old_mix, old_level) = self.now.replace((s.kind, mix, level)).unwrap_or((s.kind, mix, level));

        let (mut dry_l, mut dry_r) = ([0.0f32; MAX_BLOCK], [0.0f32; MAX_BLOCK]);
        for (x, d) in l.iter_mut().zip(&mut dry_l).chain(r.iter_mut().zip(&mut dry_r)) {
            *x = guard(*x);
            *d = *x;
        }
        let input = peak_of(l, r);
        self.input.feed(input, n);
        if self.input.over(self.let_go) {
            tuned.reso = match s.kind {
                FilterKind::Scream => tuned.reso.min(0.5),
                _ => tuned.reso.min(0.85),
            };
        }

        if old_kind != s.kind && family(old_kind) != family(s.kind) {
            // Both kinds for one block, one fading into the other.
            let (mut was_l, mut was_r) = (dry_l, dry_r);
            self.cores.run(&Tuned { kind: old_kind, ..tuned }, &mut was_l[..n], &mut was_r[..n]);
            self.cores.reset(s.kind);
            self.cores.run(&tuned, l, r);
            let mut fade = Lin::new(0.0, 1.0, n);
            for i in 0..n {
                let f = fade.next() as f32;
                l[i] = was_l[i] + (l[i] - was_l[i]) * f;
                r[i] = was_r[i] + (r[i] - was_r[i]) * f;
            }
        } else {
            self.cores.run(&tuned, l, r);
        }
        self.tail.feed(input.max(peak_of(l, r)), n);

        if (old_mix, old_level, mix, level) == (1.0, 1.0, 1.0, 1.0) {
            return;
        }
        let (mut m, mut g) = (Lin::new(old_mix, mix, n), Lin::new(old_level, level, n));
        for i in 0..n {
            let dry = Pair::new(dry_l[i], dry_r[i]);
            let y = (dry + (Pair::new(l[i], r[i]) - dry) * m.next()) * g.next();
            l[i] = out(y.0[0]);
            r[i] = out(y.0[1]);
        }
    }

    pub fn reset(&mut self) {
        for kind in [FilterKind::Ladder24, FilterKind::Acid, FilterKind::Scream, FilterKind::Low12, FilterKind::CombPlus, FilterKind::Phaser, FilterKind::Vowel] {
            self.cores.reset(kind);
        }
        self.now = None;
        self.input = Tail::busy();
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over(self.hold)
    }
}
