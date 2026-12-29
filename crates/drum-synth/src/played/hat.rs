//! The hi-hat: two plates, a foot that says how far they are apart, and what happens when they touch.

use super::bank::{Heard, Lanes, LANES};
use super::bronze::{self, Plate};
use super::contact::{Contact, Hitter};
use super::drum::Drive;
use super::mics::Thin;
use super::specs::hat::*;
use super::{blend, gains, mix, speed, Rig};
use crate::dsp::{hash, Rng, BLOCK, SILENCE};
use crate::voice::{Strike, Var};
use crate::SOUND_PARAMS;
use std::ops::Range;

/// What a foot does: from `from` to `to` metres apart at `speed`, and back after `stay` seconds.
#[derive(Clone, Copy)]
struct Foot {
    gap: f32,
    to: f32,
    back: f32,
    speed: f32,
    stay: f32,
    /// How fast it opens when `to` is further off than it is; 0: it does not.
    up: f32,
}

pub struct Hat {
    all: Range<usize>,
    blow: Option<Contact>,
    now: [f32; 3],
    now_rim: [Lanes; 3],
    foot: Foot,
    /// The two are never quite even: metres on top of the gap at each of eight places.
    uneven: Lanes,
    /// How much of that is left where the foot is, for a stick on hats that stay: pressed hard they give in.
    even: Option<f32>,
    /// The pair stays, and what the edges take follows the foot.
    stands: bool,
    /// Newtons per metre where they touch, newtons per metre per second, and how both plates give.
    spring: f32,
    drag: f32,
    give: Lanes,
    /// How deep they were in each other a frame ago; below nothing, how far apart.
    deep: Lanes,
    /// The foot's steady push, which nobody hears.
    rest: Lanes,
    touching: bool,
    /// All groups they had when they were struck.
    whole: Range<usize>,
    dt: f32,
    thin: Thin,
    drive: Drive,
}

pub fn start(rig: &mut Rig, v: &[f32; SOUND_PARAMS], strike: &Strike, rng: &mut Rng) -> Hat {
    let with = v[WITH] as usize;
    let heavy = v[WEIGHT];
    let open = v[OPEN];
    let foot = with > 0;
    // Pressed together the edges rub and the air between them is squeezed: that takes it all.
    let stands = rig.stay.is_some();
    let shut = if with == 2 { 0.0 } else { (1.0 - open / 0.45).clamp(0.0, 1.0) };
    let edge = v[EDGE];
    let place = (mix(0.62, 0.985, edge) + 0.04 * strike.var(Var::Position)).min(0.99);
    let which = hash((heavy * 50.0) as u32 ^ 0x4f5);
    let top = Plate {
        radius: 0.178,
        thick: blend(0.0008, 0.0016, heavy),
        pitch: strike.pitch as f32,
        dome: 420.0,
        decay: v[DECAY],
        dull: blend(0.0001, 0.09 * 0.0001, v[TONE]),
        tired: 1.0e6,
        // Where the foot moves it is asked again and again: see `held`.
        held: if stands { 0.0 } else { 60.0 * shut.powf(1.5) },
        uneven: 0.25,
        which,
        place,
        angle: 0.8 * strike.vary * rng.noise(),
        wide: 0.0,
        bell: 0.25,
        shine: v[TONE] - 0.5 + 0.25,
        modes: 110,
        heard: 1.0,
        spot: 1.5,
        rim: 1.0,
        field: stands,
        air: rig.stay.map_or(0.0, |s| s.air),
    };
    let bottom = Plate { thick: top.thick * 1.25, which: which ^ 0x91, pitch: top.pitch * 1.02, place: 0.5, modes: 82, heard: 0.7, rim: -1.0, ..top };
    let a = bronze::build(&mut rig.bank, &top);
    bronze::stick(&mut rig.bank, if foot { 0.0 } else { 2.0 }, 0.04);
    let struck = a.groups.start..rig.bank.cut();
    let now = rig.bank.at_once(struck.clone());
    let give = rig.bank.give(struck.clone());
    let b = bronze::build(&mut rig.bank, &bottom);
    rig.bank.deaf(b.groups.clone());
    let all = struck.start..b.groups.end;
    // The two clapping together by the foot alone make far less sound than a stick, but a player
    // leans the microphone and the mix towards it.
    let (near, far) = gains([12.4, 28.0, 36.0][with.min(2)]);
    rig.bank.scale_heard(near, far);
    let now = [now[0] * near, now[1] * far, now[2] * far];
    rig.mics.start(v[MIC]);
    let dt = (1.0 / rig.sample_rate) as f32;

    let spring = 900_000.0;
    let loose = v[SIZZLE];
    // How far the edges are from even, until they are pressed so hard that they give in.
    let ragged = (0.00018 * (0.15 + loose)) * if foot { 0.5 } else if stands { 1.0 } else { (open / 0.3).min(1.0) };
    let mut uneven: Lanes = std::array::from_fn(|l| ragged * Rng::new(hash(which ^ l as u32)).unit());
    if foot && stands {
        // How loud a clap is hangs on which places meet first. Drawn, that is a matter of luck between pairs that
        // differ by a hair in weight; spread out evenly it is the foot that counts.
        uneven = std::array::from_fn(|l| ragged * (((5 * l + 2) % LANES) as f32 + 0.5) / LANES as f32);
    }
    // From pressed together with some newtons, over just touching, to a few millimetres apart.
    let gap = gap_of(open);
    let kick = speed(strike, 1.0);
    let foot_moves = match with {
        1 => Foot { gap: 0.0012, to: -0.7 * ragged - 1.0e-5, back: 0.0, speed: if stands { 1.53 } else { 0.9 } * kick, stay: 1e9, up: 0.0 },
        2 => Foot { gap: 0.0012, to: -0.6 * ragged * (0.4 + 0.6 * kick), back: 0.006, speed: 1.1 * kick, stay: 0.012, up: 0.0 },
        _ => Foot { gap, to: gap, back: gap, speed: 1.0, stay: 1e9, up: 0.0 },
    };
    let blow = (!foot).then(|| {
        let shoulder = edge * (1.0 - v[TIP]);
        let what = Hitter {
            mass: mix(0.010, 0.026, shoulder),
            spring: 3.4 * blend(2.5e5, 4.0e6, v[TIP]) * mix(1.0, 0.5, shoulder),
            hardening: 6.3 * blend(4.0e9, 1.0e11, v[TIP]) * mix(1.0, 0.3, shoulder),
            loss: 0.05,
            speed: speed(strike, mix(4.0, 6.0, edge)),
            press: 0.0,
            hold: 0.0,
        };
        Contact::new(what, give, dt)
    });
    let mut hat = Hat {
        blow,
        now,
        now_rim: rig.bank.taps_at_once(all.clone()),
        foot: foot_moves,
        uneven,
        even: (stands && !foot).then(|| evenness(foot_moves.gap)),
        stands,
        spring,
        drag: spring * mix(6e-5, 1e-5, loose),
        give: rig.bank.taps_give(all.clone()),
        deep: uneven.map(|u| -(0.0012 + u)),
        rest: [0.0; LANES],
        touching: true,
        whole: all.clone(),
        all,
        dt,
        thin: Thin::new(140.0, rig.sample_rate),
        drive: Drive::new(v[DRIVE]),
    };
    if !foot {
        for l in 0..LANES {
            hat.deep[l] = -(gap + hat.uneven[l] * hat.even.unwrap_or(1.0));
            hat.rest[l] = spring * hat.deep[l].max(0.0);
        }
    }
    hat
}

/// Metres between the two when the foot is `open` (0 to 1).
fn gap_of(open: f32) -> f32 {
    let pressed = -2.0e-5 * ((0.12 - open) / 0.12).max(0.0);
    pressed + 0.0035 * ((open - 0.12).max(0.0) / 0.88).powf(2.2)
}

/// And back.
fn open_of(gap: f32) -> f32 {
    if gap < 0.0 { 0.12 * (1.0 + gap / 2.0e-5).max(0.0) } else { 0.12 + 0.88 * (gap / 0.0035).powf(1.0 / 2.2) }
}

/// How much of what makes the edges uneven is left with this gap: all of it from where they hang free.
fn evenness(gap: f32) -> f32 {
    if gap < 0.0 { 0.4 * (1.0 + gap / 2.0e-5).max(0.0) } else { (0.4 + 0.6 * gap / 1.06e-4).min(1.0) }
}

impl Hat {
    /// Modes in use.
    pub fn modes(&self) -> usize {
        LANES * self.all.len()
    }

    /// The foot is `open` at once; for a pair that is silent.
    pub fn put(&mut self, open: f32) {
        self.foot.gap = gap_of(open);
        self.foot.to = self.foot.gap;
        self.even = self.even.map(|_| evenness(self.foot.gap));
        for l in 0..LANES {
            self.deep[l] = -(self.foot.gap + self.uneven[l] * self.even.unwrap_or(1.0));
            self.rest[l] = self.spring * self.deep[l].max(0.0);
        }
    }

    /// How far the foot is off, 0 to 1.
    pub fn open(&self) -> f32 {
        open_of(self.foot.gap)
    }

    /// From now on the foot goes to `open`, closing and opening at these speeds (metres per second).
    pub fn foot(&mut self, rig: &mut Rig, open: f32, closing: f32, opening: f32) {
        let f = &mut self.foot;
        (f.to, f.speed, f.up, f.stay) = (gap_of(open), closing, opening, 1e9);
        if f.to == f.gap {
            return;
        }
        if self.all != self.whole {
            self.all = self.whole.clone();
            rig.bank.rouse(&self.all);
        }
        if !self.touching {
            self.touching = true;
            let at = rig.bank.taps_ahead(self.all.clone());
            for l in 0..LANES {
                self.deep[l] = at[l] - f.gap - self.uneven[l] * self.even.unwrap_or(1.0);
                self.rest[l] = 0.0;
            }
        }
    }

    /// Takes over from the last blow on the same pair, whose modes are in `rig` already.
    pub fn take_over(&mut self, rig: &Rig, old: &Hat) {
        // A stick leaves the foot where it is; a foot that claps has come up for it.
        let claps = self.blow.is_none();
        if !claps {
            (self.foot, self.even) = (old.foot, old.even);
        }
        (self.deep, self.rest) = (old.deep, old.rest);
        if claps {
            // It took its push off the edges when it came up. Left on them it would throw them apart, however softly
            // the foot comes down.
            self.rest = [0.0; LANES];
        }
        if claps || !old.touching {
            let at = rig.bank.taps_ahead(self.all.clone());
            for l in 0..LANES {
                self.deep[l] = at[l] - self.foot.gap - self.uneven[l] * self.even.unwrap_or(1.0);
            }
        }
        let at = rig.bank.ahead(self.all.clone());
        self.blow = self.blow.map(|b| b.meet(at));
    }

    /// What the edges rubbing on each other and the air squeezed between them take per second where the foot is.
    fn held(&self) -> f32 {
        let open = self.open();
        // Further off they lean on each other less and less, and the clutch holds the upper one less tight.
        95.0 * (1.0 - open / 0.45).clamp(0.0, 1.0).powf(1.5) + 8.0 * (1.0 - open).clamp(0.0, 1.0).powf(1.5)
    }

    /// The pushes between the two in the next frame, at the eight places.
    #[inline]
    fn meet(&mut self, ahead: &Lanes) -> Lanes {
        let f = &mut self.foot;
        let step = f.speed * self.dt;
        if f.gap > f.to {
            f.gap = (f.gap - step).max(f.to);
        } else if f.up > 0.0 && f.gap < f.to {
            f.gap = (f.gap + f.up * self.dt).min(f.to);
        } else if f.stay < 1.0 {
            f.stay -= self.dt;
            if f.stay <= 0.0 {
                (f.to, f.stay) = (f.back, 0.0);
                f.gap = (f.gap + step).min(f.back);
            }
        }
        if self.even.is_some() {
            self.even = Some(evenness(f.gap));
        }
        let even = self.even.unwrap_or(1.0);
        let mut out = [0.0f32; LANES];
        for l in 0..LANES {
            let uneven = self.uneven[l] * even;
            let deep = ahead[l] - f.gap - uneven;
            // Spring and drag at the end of the frame, where the push has already moved both.
            let stiff = self.spring + self.drag / self.dt;
            let force = (stiff * deep - self.drag / self.dt * self.deep[l] + stiff * self.give[l] * self.rest[l]) / (1.0 + stiff * self.give[l]);
            let force = if deep > 0.0 || self.rest[l] > 0.0 { force.max(0.0) } else { 0.0 };
            self.deep[l] = deep - self.give[l] * (force - self.rest[l]);
            out[l] = self.rest[l] - force;
            // The metal settles under the foot within some hundredths of a second.
            let still = self.spring * (-f.gap - uneven).max(0.0);
            self.rest[l] += (still - self.rest[l]) * (self.dt * 70.0);
        }
        out
    }

    pub fn control(&mut self, rig: &mut Rig) -> f32 {
        if self.stands {
            rig.bank.wander_own(self.all.clone(), (-self.held() * self.dt).exp());
        } else {
            rig.bank.wander(self.all.clone());
        }
        let mut level = rig.bank.moving();
        let opens = self.foot.up > 0.0 && self.foot.gap < self.foot.to;
        let moving = opens || self.foot.gap > self.foot.to || self.foot.stay > 0.0 && self.foot.stay < 1.0;
        if self.blow.is_some() || moving {
            level = level.max(1e-2);
        }
        if self.touching && !moving && self.blow.is_none() {
            // Too far apart for what is left of the swing: they will not meet again.
            let swing = rig.bank.taps_swing(self.all.clone());
            self.touching = (0..LANES).any(|l| self.foot.gap + self.uneven[l] < 1.2 * swing[l]) || self.foot.gap <= 0.0;
        }
        // As long as the two touch, each mode is part of how they give way: a pair that is pressed keeps them all.
        if !self.touching && self.blow.is_none() {
            let keep = if self.stands { (-self.held() * self.dt).exp() } else { 1.0 };
            rig.shed(&mut self.all, keep);
        }
        if self.stands {
            return if rig.heard(level) { level } else { 0.0 };
        }
        if rig.mics.rings_on(level > SILENCE) {
            level.max(1e-4)
        } else {
            0.0
        }
    }

    pub fn run(&mut self, rig: &mut Rig, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(BLOCK);
        let mut heard = Heard::SILENT;
        self.sound(rig, n, &mut heard);
        rig.mics.mix(&heard, 0, n, left, right);
        self.thin.run(&mut left[..n], &mut right[..n]);
        for v in left[..n].iter_mut().chain(right[..n].iter_mut()) {
            *v = self.drive.tick(*v);
        }
    }

    /// What the microphones get in the next `n` frames, added to `heard`.
    pub fn sound(&mut self, rig: &mut Rig, n: usize, heard: &mut Heard) {
        for i in 0..n {
            if self.blow.is_none() && !self.touching {
                rig.bank.run(self.all.clone(), None, i, n, heard);
                break;
            }
            let mut push = 0.0;
            if let Some(blow) = &mut self.blow {
                let force = blow.step(rig.bank.ahead(self.all.clone()));
                heard.add(i, self.now.map(|w| w * force));
                push = force * self.dt;
                if blow.over() {
                    self.blow = None;
                }
            }
            let mut taps = [0.0; LANES];
            if self.touching {
                taps = self.meet(&rig.bank.taps_ahead(self.all.clone()));
                heard.add(i, self.now_rim.map(|w| w.iter().zip(&taps).map(|(w, f)| w * f).sum()));
                for t in &mut taps {
                    *t *= self.dt;
                }
            }
            heard.add(i, rig.bank.step(self.all.clone(), push, &taps));
        }
    }
}
