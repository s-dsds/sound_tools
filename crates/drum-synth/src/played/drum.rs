//! A drum being played: the blow, the heads, the wires, and the tension that rises with the swing.

use super::bank::{Heard, Lanes, LANES};
use super::brush::Brush;
use super::contact::{Contact, Hitter};
use super::heads::{self, Build, Parts, SHARED};
use super::mics::Thin;
use super::{Rig, Stay, HUSHED};
use crate::dsp::{soft, OnePoleLow, Rng, BLOCK};

/// What is played, beside the drum itself.
pub struct Playing {
    pub hitter: Hitter,
    /// What meets the hoop at the same time, if anything, and how much later (seconds).
    pub rim: Option<(Hitter, f32)>,
    /// Strands (0 to 1), strainer (0 to 1), and the drum's pitch against its usual one.
    pub wires: Option<(f32, f32, f32)>,
    /// The ends of a brush, if that is what plays.
    pub brush: Option<Brush>,
    /// How much sharper the tension gets per joule of swing.
    pub stretch: f32,
    /// The spot under the stick itself: pascals at the close microphone per newton of what is sudden
    /// in the force.
    pub tick: f32,
    /// Hz between which it does.
    pub sudden: (f64, f64),
    /// Gains of the close and the far microphones, from pascals.
    pub gain: (f32, f32),
    pub mic: f32,
    pub drive: f32,
}

/// Pascals at the close microphone per newton per second with which a thin wire is let go.
const WIRE: f32 = 2.0e-3;

pub struct Drum {
    parts: Parts,
    under: [Lanes; SHARED * 2],
    blow: Option<Contact>,
    rim: Option<Contact>,
    rim_wait: u32,
    brush: Option<Brush>,
    /// How loud the struck spot is by itself, and the slow part of the force on it.
    tick: (f32, f32),
    slow: [OnePoleLow; 2],
    /// What the ends of the brush did a frame ago, and how loud they are heard themselves.
    ends: Lanes,
    wire: (f32, f32),
    wires: bool,
    /// For a drum that stays: where its lower head's modes end when all are worked out, how loud a push of the wires
    /// makes the loudest of them, the largest push since the last look and the one that wakes them up.
    lower: usize,
    reach: f32,
    tapped: f32,
    waking: f32,
    stretch: f32,
    swing: f32,
    ratio: f32,
    dt: f32,
    /// What the microphones get of a force the moment it acts: of the blow, of the hoop, of the wires
    /// at their eight places.
    now_blow: [f32; 3],
    now_rim: [Lanes; 3],
    now_wires: [Lanes; 3],
    /// What an old blow still pressed with when this one came, newtons: it goes little by little.
    going: f32,
    thin: Thin,
    drive: Drive,
}

/// What else moves a drum, frame by frame: newtons at the struck point, and metres by which the air shifts the
/// lower head under its wires.
pub struct Beside {
    pub top: [f32; BLOCK],
    pub wires: [f32; BLOCK],
}

/// How many pushes of the same size add up to what is heard.
const WAKING: f32 = 30.0;

/// Seconds in which a beater that was left on the head is taken off by the next blow.
const GOING: f32 = 0.0015;

/// Soft saturation that leaves quiet things as loud as they were.
#[derive(Clone, Copy)]
pub struct Drive {
    pre: f32,
    post: f32,
}

impl Drive {
    pub fn new(amount: f32) -> Self {
        let pre = 1.0 + 3.0 * amount * amount + amount;
        // The louder it is driven the more of the peak goes; give half of it back as level.
        Self { pre, post: 1.0 / pre.powf(0.62) }
    }

    #[inline]
    pub fn tick(&self, x: f32) -> f32 {
        soft(x * self.pre) * self.post
    }
}

impl Drum {
    pub fn start(rig: &mut Rig, build: &Build, play: &Playing, rng: &mut Rng) -> Self {
        let mut under = [[0.0; LANES]; SHARED * 2];
        // The same shapes at every blow for a drum that stays.
        let mut own = rig.stay.map(|Stay { which, .. }| Rng::new(which));
        let rng = own.as_mut().unwrap_or(rng);
        let parts = heads::build(&mut rig.bank, build, &mut under, rng);
        rig.bank.scale_heard(play.gain.0, play.gain.1);
        rig.mics.start(play.mic);
        let dt = (1.0 / rig.sample_rate) as f32;
        let give = rig.bank.give(parts.shared.start..parts.top.end);
        let blow = (play.hitter.speed > 0.0).then(|| Contact::new(play.hitter, give, dt));
        let rim = play.rim.map(|(h, _)| Contact::alone(h, dt));
        let rim_wait = play.rim.map_or(0, |(_, late)| (late / dt).max(0.0) as u32);
        let wires = match play.wires {
            Some((amount, strainer, pitch)) => {
                rig.wires.start(amount, strainer, pitch, rng);
                rig.wires.on()
            }
            None => false,
        };
        let struck = parts.shared.start..parts.top.end;
        let now_blow = rig.bank.at_once(struck.clone());
        let now_rim = rig.bank.taps_at_once(struck);
        let mut now_wires = rig.bank.places_at_once(parts.shared.clone(), &under);
        for (all, more) in now_wires.iter_mut().zip(rig.bank.taps_at_once(parts.bottom.clone())) {
            for (a, m) in all.iter_mut().zip(more) {
                *a += m;
            }
        }
        let (lower, reach) = (parts.bottom.end, rig.bank.taps_reach(parts.bottom.clone()));
        Self { lower, reach, tapped: 0.0, waking: 0.0, now_blow, now_rim, now_wires, going: 0.0, parts, under, blow, rim, rim_wait, brush: play.brush, tick: (play.tick * play.gain.0, 0.1 * play.tick * play.gain.1), slow: [OnePoleLow::new(play.sudden.0, rig.sample_rate), OnePoleLow::new(play.sudden.1, rig.sample_rate)], ends: [0.0; LANES], wire: (WIRE * play.gain.0, WIRE * play.gain.1), wires, stretch: play.stretch, swing: 0.0, ratio: 1.0, dt, thin: Thin::new(22.0, rig.sample_rate), drive: Drive::new(play.drive) }
    }

    /// Takes over from the last blow on the same drum, whose modes are in `rig` already: the tension, the wires
    /// where they are, the stick where the head is.
    pub fn take_over(&mut self, rig: &mut Rig, old: &mut Drum, old_rig: &mut Rig) {
        self.swing = old.swing;
        self.ratio = (1.0 + self.stretch * self.swing).sqrt().min(1.8);
        let struck = self.parts.shared.start..self.parts.top.end;
        rig.bank.turn(struck.clone(), self.ratio, 1.0);
        if self.wires {
            if old.wires && rig.wires.same(&old_rig.wires) {
                std::mem::swap(&mut rig.wires, &mut old_rig.wires);
            } else {
                let head = rig.bank.places(self.parts.shared.clone(), &self.under);
                rig.wires.follow(&head);
            }
        }
        self.going = old.going + old.blow.map_or(0.0, |b| b.pressing());
        let at = rig.bank.ahead(struck);
        self.blow = self.blow.map(|b| b.meet(at));
    }

    /// Nothing strikes it after all.
    pub fn untouched(&mut self) {
        (self.blow, self.rim, self.brush) = (None, None, None);
    }

    /// Modes in use.
    pub fn modes(&self) -> usize {
        let p = &self.parts;
        LANES * (p.shared.len() + p.top.len() + if self.wires { p.bottom.len() } else { 0 })
    }

    /// The blow, to say how it is held.
    pub fn blow(&mut self) -> &mut Option<Contact> {
        &mut self.blow
    }

    /// Once per control block: the tension follows the swing. Returns how loud it can still get.
    pub fn control(&mut self, rig: &mut Rig) -> f32 {
        if self.stretch > 0.0 {
            let swing = rig.bank.strain(self.parts.shared.start..self.parts.top.end);
            // The tension is that of the last few milliseconds: following every block would be heard
            // as steps.
            let new = 1.0 - (-(BLOCK as f32) * self.dt / if swing > self.swing { 0.0025 } else { 0.008 }).exp();
            self.swing += (swing - self.swing) * new;
            let mut ratio = (1.0 + self.stretch * self.swing).sqrt().min(1.8);
            if rig.stay.is_some() {
                // In steps of a fortieth of a cent: modes that fall asleep must not move it.
                ratio = (ratio * 65_536.0).round() / 65_536.0;
            }
            if (ratio - self.ratio).abs() > 1e-5 {
                self.ratio = ratio;
                rig.bank.turn(self.parts.shared.start..self.parts.top.end, ratio, 1.0);
            }
        }
        if self.blow.is_none() && self.rim.is_none() && self.brush.is_none() {
            rig.shed(&mut self.parts.top, 1.0);
        }
        if self.wires && rig.stay.is_some() && !rig.keeps {
            // Nothing asks the lower head how it moves up there: what is not heard of it need not be known.
            self.waking = rig.loud * HUSHED / (WAKING * self.reach.max(1e-12));
            if std::mem::take(&mut self.tapped) < self.waking {
                rig.shed(&mut self.parts.bottom, 1.0);
            }
        }
        let mut level = rig.bank.level();
        if self.blow.is_some() || self.rim.is_some() || self.brush.is_some() {
            level = level.max(1e-2);
        }
        if rig.stay.is_some() {
            return if rig.heard(level) { level } else { 0.0 };
        }
        let sounding = level * self.drive.pre * self.drive.post > crate::dsp::SILENCE;
        if rig.mics.rings_on(sounding) {
            level.max(1e-4)
        } else {
            0.0
        }
    }

    pub fn run(&mut self, rig: &mut Rig, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(BLOCK);
        let mut heard = Heard::SILENT;
        self.sound(rig, n, None, &mut heard);
        rig.mics.mix(&heard, 0, n, left, right);
        self.thin.run(&mut left[..n], &mut right[..n]);
        for v in left[..n].iter_mut().chain(right[..n].iter_mut()) {
            *v = self.drive.tick(*v);
        }
    }

    /// What the microphones get in the next `n` frames, added to `heard`.
    pub fn sound(&mut self, rig: &mut Rig, n: usize, beside: Option<&Beside>, heard: &mut Heard) {
        let (shared, top) = (self.parts.shared.clone(), self.parts.top.clone());
        if let (Some(b), false, None, None, None) = (beside, self.wires, &self.blow, &self.rim, &self.brush) {
            // Nobody touches it and nothing lies on it: all at once.
            let mut push = [0.0; BLOCK];
            for i in 0..n {
                heard.add(i, self.now_blow.map(|w| w * b.top[i]));
                push[i] = b.top[i] * self.dt;
            }
            rig.bank.run_pushed(shared, &push, n, heard);
            rig.bank.run(top, None, 0, n, heard);
            return;
        }
        let mut taps = [[0.0f32; LANES]; BLOCK];
        let mut free_from = None;
        let on_rim = self.rim.is_some() || self.brush.is_some();
        let mut hoop = [[0.0f32; LANES]; BLOCK];
        for i in 0..n {
            if let Some(rim) = &mut self.rim {
                if self.rim_wait > 0 {
                    self.rim_wait -= 1;
                } else {
                    let force = rim.step_alone();
                    hoop[i] = [force * self.dt; LANES];
                    heard.add(i, self.now_rim.map(|w| w.iter().sum::<f32>() * force));
                    if rim.over() {
                        self.rim = None;
                    }
                }
            }
            if let Some(brush) = &mut self.brush {
                let forces = brush.step();
                heard.add(i, self.now_rim.map(|w| w.iter().zip(&forces).map(|(w, f)| w * f).sum()));
                hoop[i] = forces.map(|f| f * self.dt);
                let mut snap = [0.0f32; 3];
                for l in 0..LANES {
                    let change = (forces[l] - self.ends[l]) / self.dt;
                    let right = (l as f32 + 0.5) / LANES as f32;
                    for (s, w) in snap.iter_mut().zip([1.0, 0.16 * (1.0 - right), 0.16 * right]) {
                        *s += w * change;
                    }
                }
                self.ends = forces;
                heard.add(i, [snap[0] * self.wire.0, snap[1] * self.wire.1, snap[2] * self.wire.1]);
                if brush.over() {
                    self.brush = None;
                }
            }
            let (mut push, mut more) = (0.0, 0.0);
            let struck = self.blow.is_some();
            if let Some(blow) = &mut self.blow {
                let ahead = rig.bank.ahead(shared.start..top.end);
                let force = blow.step(ahead);
                heard.add(i, self.now_blow.map(|w| w * force));
                let sudden = self.slow[0].tick(force) - self.slow[1].tick(force);
                heard.add(i, [sudden * self.tick.0, sudden * self.tick.1, sudden * self.tick.1]);
                push = force * self.dt;
                if blow.over() {
                    self.blow = None;
                }
            }
            if let Some(b) = beside {
                heard.add(i, self.now_blow.map(|w| w * b.top[i]));
                more = b.top[i] * self.dt;
                if self.going > 1e-3 {
                    heard.add(i, self.now_blow.map(|w| w * self.going));
                    push += self.going * self.dt;
                    self.going -= self.going * (self.dt / GOING);
                }
            }
            if self.wires {
                let mut head = rig.bank.places(shared.clone(), &self.under);
                if let Some(b) = beside {
                    head.iter_mut().for_each(|h| *h += b.wires[i]);
                }
                let mut force = rig.wires.step(&head);
                heard.add(i, self.now_wires.map(|w| w.iter().zip(&force).map(|(w, f)| w * f).sum()));
                for f in &mut force {
                    *f *= self.dt;
                }
                rig.bank.push_places(shared.clone(), &self.under, &force);
                taps[i] = force;
            }
            let mut o = rig.bank.step(shared.clone(), push + more, &[0.0; LANES]);
            if struck {
                let more = rig.bank.step(top.clone(), push, &hoop[i]);
                for (a, b) in o.iter_mut().zip(more) {
                    *a += b;
                }
            } else if free_from.is_none() {
                free_from = Some(i);
            }
            heard.add(i, o);
        }
        if let Some(from) = free_from {
            let hoop = on_rim.then_some(&hoop);
            rig.bank.run(top, hoop, from, n, heard);
        }
        if self.wires {
            let awake = self.parts.bottom.clone();
            if awake.end < self.lower {
                let hard = |t: &Lanes| t.iter().any(|f| f.abs() >= self.waking);
                if let Some(from) = taps[..n].iter().position(hard) {
                    self.parts.bottom.end = self.lower;
                    rig.bank.rouse(&self.parts.bottom);
                    rig.bank.run(awake.end..self.lower, Some(&taps), from, n, heard);
                }
            }
            if rig.stay.is_some() {
                self.tapped = taps[..n].iter().flatten().fold(self.tapped, |m, f| m.max(f.abs()));
            }
            rig.bank.run(awake, Some(&taps), 0, n, heard);
        }
    }
}
