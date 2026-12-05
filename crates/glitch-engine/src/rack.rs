//! The rack: processors for what comes out of the tape, in a fixed chain (Pitch, Crush, Ring,
//! Comb, Filter, Drive, Gate, Pan, Delay).
//!
//! Each processor has a slot: the values of the pad of its kind that is acting, and an engage
//! envelope (fast in, slower out) that blends the processor in and out. The comb and the delay
//! are only fed while acting and ring on after release, until their tails fall silent. A slot
//! with nothing left to do resets its processor, so it starts clean next time, and is skipped
//! (its input passes through untouched).

mod comb;
mod crush;
mod delay;
mod drive;
mod filter;
mod gate;
mod pan;
mod pitch;
mod ring;

pub use delay::MAX_DELAY_SECONDS;

use crate::pads::{Kind, PAD_PARAMS};

/// Engage envelope: fade-in and fade-out times.
const ATTACK_TIME: f64 = 0.003;
const RELEASE_TIME: f64 = 0.015;
/// A ringing tail counts as silent once it stays below this (-100 dB) ...
const SILENT: f32 = 1e-5;
/// ... for its longest delay plus this long.
const SILENT_HOLD_TIME: f64 = 0.010;
/// Edges of gate steps and pan flips.
const EDGE_TIME: f64 = 0.002;
/// Safety limit: untouched up to the knee, then bending smoothly towards the ceiling.
const KNEE: f32 = 1.5;
const CEILING: f32 = 4.0;

/// What the processors need to know about the chunk being processed.
pub(crate) struct Ctx {
    pub sample_rate: f64,
    pub bpm: f64,
    /// Beat at the chunk's first frame: the song position, or a free-running count.
    pub clock: f64,
    /// Beats per frame.
    pub dbeat: f64,
    /// `clock` is the song position reported by the host.
    pub song: bool,
    /// The global Amount, 0..=1.
    pub amount: f32,
}

impl Ctx {
    #[inline]
    fn beat(&self, i: usize) -> f64 {
        self.clock + i as f64 * self.dbeat
    }

    /// How many cycles of `period` beats frame `i` is into: counted from the song's start when
    /// the host reports a position, otherwise from `start`, when the pad started.
    #[inline]
    fn cycles(&self, i: usize, period: f64, start: f64) -> f64 {
        let origin = if self.song { 0.0 } else { start };
        (self.beat(i) - origin) / period
    }
}

pub(crate) struct Slot {
    /// A pad of this kind is acting.
    acting: bool,
    /// The acting pad's values; kept after release, for the fade and the tail.
    values: [f32; PAD_PARAMS],
    /// Beat the acting pad started on.
    start: f64,
    env: f32,
    up: f32,
    down: f32,
    /// Has work to do: acting, fading out or ringing.
    live: bool,
    /// Frames the tail has been silent.
    quiet: usize,
}

impl Slot {
    fn new(sample_rate: f64) -> Self {
        Self {
            acting: false,
            values: [0.0; PAD_PARAMS],
            start: 0.0,
            env: 0.0,
            up: (1.0 / (ATTACK_TIME * sample_rate)) as f32,
            down: (1.0 / (RELEASE_TIME * sample_rate)) as f32,
            live: false,
            quiet: 0,
        }
    }

    /// The engage envelope for the next frame.
    #[inline]
    fn engage(&mut self) -> f32 {
        self.env = if self.acting { (self.env + self.up).min(1.0) } else { (self.env - self.down).max(0.0) };
        self.env
    }
}

pub(crate) struct Rack {
    slots: [Slot; Kind::ALL.len()],
    pitch: pitch::Pitch,
    crush: crush::Crush,
    ring: ring::Ring,
    comb: comb::Comb,
    filter: filter::Filter,
    drive: drive::Drive,
    gate: gate::Gate,
    pan: pan::Pan,
    delay: delay::Delay,
    silent_hold: usize,
}

impl Rack {
    /// Allocates everything.
    pub fn new(sample_rate: f64) -> Self {
        Self {
            slots: std::array::from_fn(|_| Slot::new(sample_rate)),
            pitch: pitch::Pitch::new(sample_rate),
            crush: crush::Crush::new(),
            ring: ring::Ring::new(),
            comb: comb::Comb::new(sample_rate),
            filter: filter::Filter::new(),
            drive: drive::Drive::new(sample_rate),
            gate: gate::Gate::new(),
            pan: pan::Pan::new(),
            delay: delay::Delay::new(sample_rate),
            silent_hold: (SILENT_HOLD_TIME * sample_rate).ceil() as usize,
        }
    }

    /// Something is acting, fading out or ringing.
    pub fn busy(&self) -> bool {
        self.slots.iter().any(|slot| slot.live)
    }

    /// A pad of `kind` acts with these (sanitised) values; it started on beat `start`.
    pub fn assign(&mut self, kind: Kind, values: &[f32; PAD_PARAMS], start: f64) {
        let slot = &mut self.slots[kind.index()];
        slot.acting = true;
        slot.values = *values;
        slot.start = start;
        slot.live = true;
        slot.quiet = 0;
    }

    /// No pad of `kind` acts any more: it fades out (and rings out).
    pub fn release(&mut self, kind: Kind) {
        self.slots[kind.index()].acting = false;
    }

    /// Stops everything at once.
    pub fn reset(&mut self) {
        for kind in Kind::ALL {
            let slot = &mut self.slots[kind.index()];
            slot.acting = false;
            slot.env = 0.0;
            slot.live = false;
            slot.quiet = 0;
            self.reset_processor(kind);
        }
    }

    fn reset_processor(&mut self, kind: Kind) {
        match kind {
            Kind::Tape => {}
            Kind::Pitch => self.pitch.reset(),
            Kind::Crush => self.crush.reset(),
            Kind::Ring => self.ring.reset(),
            Kind::Comb => self.comb.reset(),
            Kind::Filter => self.filter.reset(),
            Kind::Drive => self.drive.reset(),
            Kind::Gate => self.gate.reset(),
            Kind::Pan => self.pan.reset(),
            Kind::Delay => self.delay.reset(),
        }
    }

    /// Runs the chain over one chunk, in place. The input must be finite.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32], ctx: &Ctx) {
        let n = l.len().min(r.len());
        let (l, r) = (&mut l[..n], &mut r[..n]);
        for kind in Kind::ALL {
            let slot = &mut self.slots[kind.index()];
            if !slot.live {
                continue;
            }
            // Processors that ring on report their loudest frame and the longest delay the
            // sound can still come back from.
            let tail = match kind {
                Kind::Tape => continue,
                Kind::Pitch => self.pitch.run(l, r, slot, ctx),
                Kind::Crush => self.crush.run(l, r, slot, ctx),
                Kind::Ring => self.ring.run(l, r, slot, ctx),
                Kind::Comb => self.comb.run(l, r, slot, ctx),
                Kind::Filter => self.filter.run(l, r, slot, ctx),
                Kind::Drive => self.drive.run(l, r, slot, ctx),
                Kind::Gate => self.gate.run(l, r, slot, ctx),
                Kind::Pan => self.pan.run(l, r, slot, ctx),
                Kind::Delay => self.delay.run(l, r, slot, ctx),
            };
            if slot.acting || slot.env > 0.0 {
                slot.quiet = 0;
                continue;
            }
            let done = match tail {
                None => true,
                Some((peak, reach)) => {
                    slot.quiet = if peak < SILENT { slot.quiet + n } else { 0 };
                    slot.quiet >= reach + self.silent_hold
                }
            };
            if done {
                slot.live = false;
                slot.quiet = 0;
                self.reset_processor(kind);
            }
        }
    }
}

/// `value` moved towards `target` by at most `step`.
#[inline]
fn slew(value: f32, target: f32, step: f32) -> f32 {
    value + (target - value).clamp(-step, step)
}

#[inline]
fn fract(x: f64) -> f64 {
    x - x.floor()
}

/// Safety soft limit: the identity up to ±1.5, then bending smoothly towards ±4. NaN gives 0.
#[inline]
pub(crate) fn safety(x: f32) -> f32 {
    let a = x.abs();
    if a <= KNEE {
        return x;
    }
    if a.is_nan() {
        return 0.0;
    }
    (KNEE + (CEILING - KNEE) * ((a - KNEE) / (CEILING - KNEE)).tanh()).copysign(x)
}

/// A sample going round a feedback loop: bounded, and zero once too small to matter.
#[inline]
fn feed(x: f32) -> f32 {
    let y = safety(x);
    if y.abs() < 1e-20 {
        0.0
    } else {
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_safety_limit_leaves_normal_levels_alone_and_bounds_the_rest() {
        for x in [0.0, 0.5, -1.0, 1.5, -1.5, 1e-30] {
            assert_eq!(safety(x), x);
        }
        let mut last = 1.5;
        for i in 1..1000 {
            let y = safety(1.5 + i as f32 * 0.05);
            assert!(y >= last && y <= CEILING, "{y}");
            last = y;
        }
        assert!(safety(2.0) > 1.9 && safety(4.0) < 3.5 && safety(-4.0) == -safety(4.0));
        assert_eq!(safety(f32::INFINITY), CEILING);
        assert_eq!(safety(f32::NEG_INFINITY), -CEILING);
        assert_eq!(safety(f32::NAN), 0.0);
        // Continuous at the knee, with the same slope.
        let below = safety(KNEE - 1e-3);
        let above = safety(KNEE + 1e-3);
        assert!(((above - below) / 2e-3 - 1.0).abs() < 1e-2);
        assert_eq!(feed(1e-25), 0.0);
        assert_eq!(feed(f32::NAN), 0.0);
    }

    #[test]
    fn the_processors_read_the_values_they_mean() {
        let check = |kind: Kind, named: &[(usize, &str)]| {
            let keys: Vec<&str> = kind.specs().iter().map(|s| s.key).collect();
            assert_eq!(keys.len(), named.len(), "{kind:?}");
            for &(i, key) in named {
                assert_eq!(keys[i], key, "{kind:?}");
            }
        };
        use self::{comb as co, crush as cr, delay as de, drive as dr, filter as fi, gate as ga, pan as pa, pitch as pi, ring as ri};
        check(Kind::Pitch, &[(pi::SHIFT, "shift"), (pi::GRAIN, "grain"), (pi::FEEDBACK, "feedback"), (pi::MIX, "mix")]);
        check(Kind::Crush, &[(cr::BITS, "bits"), (cr::RATE, "rate"), (cr::JITTER, "jitter"), (cr::MIX, "mix")]);
        check(Kind::Ring, &[(ri::FREQ, "freq"), (ri::SHAPE, "shape"), (ri::DEPTH, "depth"), (ri::SPREAD, "spread")]);
        check(
            Kind::Comb,
            &[
                (co::NOTE, "note"),
                (co::FEEDBACK, "feedback"),
                (co::DAMP, "damp"),
                (co::WOBBLE, "wobble"),
                (co::WOBBLE_RATE, "wobble_rate"),
                (co::MIX, "mix"),
            ],
        );
        check(
            Kind::Filter,
            &[
                (fi::MODE, "mode"),
                (fi::CUTOFF, "cutoff"),
                (fi::RESONANCE, "resonance"),
                (fi::SWEEP, "sweep"),
                (fi::TIME, "time"),
                (fi::LOOP, "loop"),
                (fi::MIX, "mix"),
            ],
        );
        check(Kind::Drive, &[(dr::DRIVE, "drive"), (dr::FOLD, "fold"), (dr::BIAS, "bias"), (dr::MIX, "mix")]);
        check(Kind::Gate, &[(ga::RATE, "rate"), (ga::DUTY, "duty"), (ga::SHAPE, "shape"), (ga::DEPTH, "depth")]);
        check(Kind::Pan, &[(pa::RATE, "rate"), (pa::SHAPE, "shape"), (pa::DEPTH, "depth")]);
        check(
            Kind::Delay,
            &[(de::TIME, "time"), (de::FEEDBACK, "feedback"), (de::TONE, "tone"), (de::SPREAD, "spread"), (de::LEVEL, "level")],
        );
    }
}
