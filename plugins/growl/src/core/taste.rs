//! Small random changes that keep a sound musical: the movement and colour change, its loudness,
//! pitch and clean low end do not.

use super::Core;
use bass_engine::params::{self, *};
use bass_engine::patch::{TableRef, WobbleShape};
use bass_engine::Patch;

/// Wobble speeds that sit well on a beat, slow to fast.
const SPEEDS: [&str; 7] = ["1/4", "1/8.", "1/4T", "1/8", "1/8T", "1/16", "1/32"];
/// Wobble shapes that move (Open and Closed are rests: they stay where the user put them).
const SHAPES: [WobbleShape; 6] =
    [WobbleShape::Sine, WobbleShape::Triangle, WobbleShape::Down, WobbleShape::Up, WobbleShape::Square, WobbleShape::Mouth];

/// "Clean" in `params::ROUTES`: past the filters and effects.
const ROUTE_CLEAN: usize = ROUTES.len() - 1;

struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        // Any seed will do, 0 included.
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x5851_f42d_4c95_7f2d)
    }

    /// 0..1.
    fn unit(&mut self) -> f32 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }

    /// -1..1, mostly near 0.
    fn sway(&mut self) -> f32 {
        self.unit() - self.unit()
    }

    fn chance(&mut self, probability: f32) -> bool {
        self.unit() < probability
    }

    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[((self.unit() * of.len() as f32) as usize).min(of.len() - 1)]
    }
}

/// Whether the matrix may be turned up or down on this parameter: not on anything that is
/// loudness, pitch or the sub.
fn free(p: &Param) -> bool {
    let pitch_or_loudness = match p.block.key {
        "sub" | "master" | "voice" | "macros" => true,
        "osc" => matches!(p.offset, osc::OCTAVE | osc::PITCH | osc::LEVEL | osc::PAN),
        "noise" => matches!(p.offset, noise::LEVEL | noise::PAN),
        "filter" => p.offset == filter::LEVEL,
        "env" => p.copy == 0,
        "shifter" => p.offset == shifter::SHIFT,
        "squash" | "eq" => true,
        _ => false,
    };
    p.modulatable() && !pitch_or_loudness
}

/// Changes `patch` by `amount` (0..=1: from nothing to a cousin of the sound).
pub(super) fn vary(patch: &mut Patch, seed: u64, amount: f32) {
    let amount = if amount.is_finite() { amount.clamp(0.0, 1.0) } else { 0.0 };
    if amount == 0.0 {
        return;
    }
    let mut dice = Dice::new(seed);

    // The knobs that colour a sound, and how far each may go. Only what is switched on moves.
    let mut knobs: Vec<(usize, f32)> = Vec::new();
    for i in 0..osc::COPIES {
        let on = patch.values[OSC.at(i, osc::ON)] >= 0.5;
        // An oscillator sent past the filters is a second sub.
        if !on || patch.values[OSC.at(i, osc::ROUTE)] as usize == ROUTE_CLEAN {
            continue;
        }
        let warped = patch.values[OSC.at(i, osc::WARP_MODE)] > 0.0;
        knobs.extend([(OSC.at(i, osc::POS), 0.4), (OSC.at(i, osc::DETUNE), 0.12), (OSC.at(i, osc::SPREAD), 0.2)]);
        if warped {
            knobs.push((OSC.at(i, osc::WARP), 0.35));
            if dice.chance(0.3 * amount) {
                // Never "Off", which would leave the amount without a job.
                patch.values[OSC.at(i, osc::WARP_MODE)] = (1.0 + dice.unit() * (osc::WARPS.len() - 1) as f32).floor();
            }
        } else if dice.chance(0.3 * amount) {
            patch.values[OSC.at(i, osc::WARP_MODE)] = (1.0 + dice.unit() * (osc::WARPS.len() - 1) as f32).floor();
            patch.values[OSC.at(i, osc::WARP)] = 0.4 * amount * dice.unit();
        }
        if patch.values[OSC.at(i, osc::FM)] > 0.0 {
            knobs.push((OSC.at(i, osc::FM), 0.2));
        }
        if let TableRef::Factory(key) = &patch.tables[i] {
            if dice.chance(0.35 * amount) {
                let tables = wavetable::factory_tables();
                let category = tables.iter().find(|t| t.key == key).map(|t| t.category);
                let family: Vec<&str> = tables.iter().filter(|t| Some(t.category) == category).map(|t| t.key).collect();
                if !family.is_empty() {
                    patch.tables[i] = TableRef::Factory(dice.pick(&family).to_owned());
                }
            }
        }
    }
    let mut block = |values: &Values, block: &Block, copy: usize, list: &[(usize, f32)]| {
        // Every block that can be switched has the switch first.
        if values[block.at(copy, 0)] >= 0.5 {
            knobs.extend(list.iter().map(|&(offset, reach)| (block.at(copy, offset), reach)));
        }
    };
    let v = &patch.values;
    block(v, &NOISE, 0, &[(noise::COLOR, 0.2)]);
    for i in 0..filter::COPIES {
        block(v, &FILTER, i, &[(filter::CUTOFF, 0.12), (filter::RESO, 0.2), (filter::DRIVE, 0.2), (filter::MORPH, 0.3)]);
    }
    for i in 0..dist::COPIES {
        block(v, &DIST, i, &[(dist::DRIVE, 0.15), (dist::BIAS, 0.12), (dist::TONE, 0.12)]);
    }
    block(v, &SQUASH, 0, &[(squash::DEPTH, 0.15), (squash::TIME, 0.15)]);
    block(v, &HYPER, 0, &[(hyper::RATE, 0.2), (hyper::DETUNE, 0.2), (hyper::SIZE, 0.2)]);
    block(v, &PHASER, 0, &[(phaser::RATE, 0.2), (phaser::DEPTH, 0.25), (phaser::CENTER, 0.2), (phaser::FEEDBACK, 0.2)]);
    block(v, &FXFILTER, 0, &[(fxfilter::CUTOFF, 0.15), (fxfilter::RESO, 0.2), (fxfilter::DRIVE, 0.2), (fxfilter::MORPH, 0.35)]);
    block(v, &DELAY, 0, &[(delay::FEEDBACK, 0.12), (delay::TONE, 0.2)]);
    block(v, &REVERB, 0, &[(reverb::SIZE, 0.2), (reverb::DAMP, 0.2)]);
    // Envelope 1 is the loudness of the note: it stays.
    for i in 1..env::COPIES {
        knobs.extend([(ENV.at(i, env::ATTACK), 0.08), (ENV.at(i, env::DECAY), 0.15), (ENV.at(i, env::CURVE), 0.2)]);
    }
    for i in 0..lfo::COPIES {
        knobs.extend([(LFO.at(i, lfo::PHASE), 0.15), (LFO.at(i, lfo::SMOOTH), 0.2), (LFO.at(i, lfo::HZ), 0.1)]);
    }
    knobs.extend([(WOBBLE.at(0, wobble::SMOOTH), 0.1), (SEQ.at(0, seq::SMOOTH), 0.2), (CHAOS.at(0, chaos::RATE), 0.15), (CHAOS.at(0, chaos::SMOOTH), 0.2)]);
    for (index, reach) in knobs {
        let spec = &params::table()[index].spec;
        let at = spec.to_normalized(patch.values[index]);
        patch.values[index] = spec.from_normalized(at + dice.sway() * reach * amount);
    }

    let rate = |label: &str| RATE_LABELS.iter().position(|l| *l == label).unwrap_or(RATE_1_8) as u8;
    for step in &mut patch.wobble.0 {
        if matches!(step.shape, WobbleShape::Open | WobbleShape::Closed) {
            continue;
        }
        if dice.chance(0.45 * amount) {
            step.rate = rate(dice.pick(&SPEEDS));
        }
        if dice.chance(0.35 * amount) {
            step.shape = dice.pick(&SHAPES);
        }
        step.low = (step.low + 0.25 * amount * dice.sway()).clamp(0.0, 1.0);
        step.high = (step.high + 0.25 * amount * dice.sway()).clamp(0.0, 1.0);
    }
    for level in &mut patch.steps.0 {
        if dice.chance(0.4 * amount) {
            *level = (*level + 0.7 * dice.sway()).clamp(0.0, 1.0);
        }
    }
    for slot in &mut patch.slots {
        let Some(target) = index_of(&slot.target).map(|i| &params::table()[i]) else { continue };
        if free(target) {
            slot.amount = (slot.amount * (1.0 + 0.6 * amount * dice.sway())).clamp(-1.0, 1.0);
            slot.bend = (slot.bend + 0.3 * amount * dice.sway()).clamp(-1.0, 1.0);
        }
    }
}

impl Core {
    /// Varies the sound as one undo step: table positions, warps, filters, wobble steps, matrix
    /// amounts, a little of everything that is switched on. Never its loudness, pitch or sub.
    /// `amount` runs from 0 (nothing) to 1 (a cousin of the sound); the same `seed` on the same
    /// sound gives the same result.
    pub fn randomize(&self, seed: u64, amount: f32) {
        self.edit(|patch| vary(patch, seed, amount));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A patch with everything switched on and moving.
    fn busy() -> Patch {
        let mut patch = Patch::init().on(&["osc2", "osc3", "noise", "filter1", "filter2", "dist1", "phaser", "fxfilter", "delay", "eq"]);
        patch.set("osc3_route", ROUTE_CLEAN as f32);
        patch.set("osc1_warp_mode", 1.0).set("osc1_warp", 0.5).set("osc2_fm", 0.5);
        for target in ["filter1_cutoff", "voice_tune", "osc1_level", "sub_level", "osc1_pos", "master_volume", "osc1_pitch"] {
            patch = patch.route(bass_engine::Source::Wobble, target, 0.5);
        }
        patch
    }

    #[test]
    fn variations_never_touch_loudness_pitch_or_the_sub() {
        let before = busy();
        for seed in 0..200 {
            let mut after = before.clone();
            vary(&mut after, seed, 1.0);
            for (i, p) in table().iter().enumerate() {
                let fixed = matches!(p.block.key, "sub" | "master" | "voice" | "macros" | "eq")
                    || p.block.key == "osc" && (p.copy == 2 || matches!(p.offset, osc::ON | osc::OCTAVE | osc::PITCH | osc::LEVEL | osc::ROUTE))
                    || p.block.key == "env" && p.copy == 0
                    || p.name.ends_with(" Level")
                    || p.name.ends_with(" On")
                    || p.name.ends_with(" Mix");
                if fixed {
                    assert_eq!(after.values[i], before.values[i], "{} with seed {seed}", p.key);
                }
                assert_eq!(after.values[i], p.spec.sanitize(after.values[i]), "{} is in range", p.key);
            }
            for (a, b) in after.slots.iter().zip(&before.slots) {
                assert_eq!((a.source, &a.target), (b.source, &b.target));
                let fixed = !matches!(a.target.as_str(), "filter1_cutoff" | "osc1_pos");
                assert!(!fixed || a == b, "{} with seed {seed}", a.target);
                assert!(a.amount > 0.0, "a connection keeps its direction");
            }
        }
    }

    #[test]
    fn a_seed_always_gives_the_same_variation_and_another_seed_another() {
        let vary_with = |seed, amount| {
            let mut patch = busy();
            vary(&mut patch, seed, amount);
            patch
        };
        assert_eq!(vary_with(7, 0.5), vary_with(7, 0.5));
        assert_ne!(vary_with(7, 0.5), vary_with(8, 0.5));
        assert_ne!(vary_with(0, 0.5), busy());
        assert_eq!(vary_with(7, 0.0), busy());
        assert_eq!(vary_with(7, f32::NAN), busy());
        // More is further.
        let distance = |p: &Patch| {
            let i = OSC.at(0, osc::POS);
            (p.values[i] - busy().values[i]).abs()
        };
        let total = |amount| (0..50).map(|s| distance(&vary_with(s, amount))).sum::<f32>();
        assert!(total(1.0) > 1.5 * total(0.3));
    }
}
