//! The automatable parameters.

use glitch_engine::{Controls, DIVISION_LABELS, MAX_SEED, PADS};
use plugin_kit::{ParamDef, Params, Scale, Unit};

pub const MIX: usize = 0;
pub const AMOUNT: usize = 1;
pub const LEVEL: usize = 2;
pub const CHAOS: usize = 3;
pub const CHAOS_RATE: usize = 4;
pub const SEED: usize = 5;
pub const PLAY: usize = 6;
pub const GLIDE: usize = 7;
pub const WEIGHT: usize = 8;
pub const SMOOTH: usize = 9;
pub const SYNC: usize = 10;
pub const BPM: usize = 11;

/// Chaos step lengths: every [`glitch_engine::DIVISIONS`] label.
pub static RATE_LABELS: [&str; DIVISION_LABELS.len()] = DIVISION_LABELS;
/// "None", then the pads by number.
pub static PLAY_LABELS: [&str; PADS + 1] = [
    "None", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20", "21",
    "22", "23", "24",
];

const fn def(id: u32, key: &'static str, name: &'static str, min: f64, max: f64, default: f64, unit: Unit) -> ParamDef {
    ParamDef { id, key, name, min, max, default, unit, scale: Scale::Linear }
}

const fn choice(id: u32, key: &'static str, name: &'static str, labels: &'static [&'static str], default: f64) -> ParamDef {
    def(id, key, name, 0.0, (labels.len() - 1) as f64, default, Unit::Choice { labels })
}

/// Order must match the index constants above. Ids and keys are permanent.
pub static DEFS: [ParamDef; 12] = [
    def(1, "mix", "Mix", 0.0, 1.0, 1.0, Unit::Percent),
    def(2, "amount", "Amount", 0.0, 1.0, 1.0, Unit::Percent),
    def(3, "level", "Level", -60.0, 6.0, 0.0, Unit::Decibels),
    def(4, "chaos", "Chaos", 0.0, 1.0, 0.0, Unit::Percent),
    choice(5, "chaos_rate", "Chaos Rate", &RATE_LABELS, 12.0),
    def(6, "seed", "Seed", 0.0, MAX_SEED as f64, 0.0, Unit::Whole),
    choice(7, "play", "Play Pad", &PLAY_LABELS, 0.0),
    ParamDef { scale: Scale::Log, ..def(8, "glide", "Glide", 1.0, 2000.0, 80.0, Unit::Suffix { decimals: 0, suffix: "ms" }) },
    def(9, "weight", "Weight", 0.0, 1.0, 0.15, Unit::Percent),
    def(10, "smooth", "Smooth", 0.0, 1.0, 0.2, Unit::Percent),
    def(11, "sync", "Tempo Sync", 0.0, 1.0, 1.0, Unit::Toggle),
    def(12, "bpm", "Manual BPM", 40.0, 240.0, 120.0, Unit::Suffix { decimals: 1, suffix: "bpm" }),
];

/// Linear gain of Level: its bottom is silence.
pub fn level_gain(db: f64) -> f32 {
    if db <= DEFS[LEVEL].min {
        0.0
    } else {
        10f64.powf(db / 20.0) as f32
    }
}

/// The pad the Play Pad parameter holds, if any.
pub fn played_pad(p: &Params) -> Option<usize> {
    (p.get(PLAY).max(0.0) as usize).checked_sub(1)
}

/// Engine controls for the current parameter values.
pub fn controls(p: &Params) -> Controls {
    Controls {
        mix: p.get(MIX) as f32,
        amount: p.get(AMOUNT) as f32,
        level: level_gain(p.get(LEVEL)),
        chaos: p.get(CHAOS) as f32,
        chaos_rate: p.get(CHAOS_RATE).max(0.0) as usize,
        seed: p.get(SEED).max(0.0) as u32,
        play: played_pad(p),
        glide_ms: p.get(GLIDE) as f32,
        weight: p.get(WEIGHT) as f32,
        smooth: p.get(SMOOTH) as f32,
    }
}

/// The host's tempo, if the tricks follow it: Tempo Sync is on and the host reports one.
pub fn host_tempo(p: &Params, host_bpm: Option<f64>) -> Option<f64> {
    host_bpm.filter(|bpm| p.get(SYNC) >= 0.5 && bpm.is_finite() && *bpm > 0.0)
}

/// Tempo the tricks follow: the host's when synced and known, otherwise the manual one.
pub fn tempo(p: &Params, host_bpm: Option<f64>) -> f64 {
    host_tempo(p, host_bpm).unwrap_or_else(|| p.get(BPM))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_consistent() {
        let p = Params::new(&DEFS);
        assert_eq!(DEFS[MIX].key, "mix");
        assert_eq!(DEFS[SEED].key, "seed");
        assert_eq!(DEFS[PLAY].key, "play");
        assert_eq!(DEFS[BPM].key, "bpm");
        for (i, d) in DEFS.iter().enumerate() {
            assert_eq!(d.id, i as u32 + 1, "ids follow the table");
            assert!(d.min < d.max && (d.min..=d.max).contains(&d.default), "{}", d.name);
            assert_eq!(p.index_of_id(d.id), Some(i), "duplicate id {}", d.id);
            assert_eq!(p.index_of_key(d.key), Some(i), "duplicate key {}", d.key);
            if let Unit::Choice { labels } = d.unit {
                assert_eq!(labels.len() as f64, d.max + 1.0, "{}", d.name);
                for (value, label) in labels.iter().enumerate() {
                    assert_eq!(d.text(value as f64), *label);
                    assert_eq!(d.parse(label), Some(value as f64), "{label}");
                }
            }
        }
        assert_eq!(DEFS[CHAOS_RATE].text(12.0), "1/16");
        assert_eq!(DEFS[PLAY].text(0.0), "None");
        assert_eq!(DEFS[PLAY].text(24.0), "24");
        assert_eq!(DEFS[SEED].text(42.0), "42");
        assert!(DEFS[SEED].is_stepped());
        assert_eq!(DEFS[LEVEL].text(-60.0), "-inf dB");
        assert_eq!(DEFS[GLIDE].text(80.0), "80 ms");
        assert_eq!(MAX_SEED, 99);
    }

    #[test]
    fn defaults_map_to_the_engine() {
        let p = Params::new(&DEFS);
        assert_eq!(controls(&p), Controls { glide_ms: 80.0, weight: 0.15, smooth: 0.2, ..Controls::default() });
        p.set(LEVEL, -60.0);
        assert_eq!(controls(&p).level, 0.0, "the bottom of Level is silence");
        p.set(LEVEL, 6.0);
        assert!((controls(&p).level - 1.995).abs() < 1e-3);
        p.set(PLAY, 1.0);
        assert_eq!(controls(&p).play, Some(0));
        p.set(PLAY, 24.0);
        assert_eq!(controls(&p).play, Some(23));
        p.set(CHAOS_RATE, 9.0);
        p.set(SEED, 77.0);
        p.set(CHAOS, 0.5);
        let c = controls(&p);
        assert_eq!((c.chaos_rate, c.seed, c.chaos), (9, 77, 0.5));
    }

    #[test]
    fn tempo_follows_the_host_only_when_synced() {
        let p = Params::new(&DEFS);
        assert_eq!(tempo(&p, Some(128.0)), 128.0);
        assert_eq!(host_tempo(&p, Some(128.0)), Some(128.0));
        assert_eq!(tempo(&p, None), 120.0);
        assert_eq!(tempo(&p, Some(f64::NAN)), 120.0);
        assert_eq!(host_tempo(&p, Some(0.0)), None);
        p.set(SYNC, 0.0);
        assert_eq!(tempo(&p, Some(128.0)), 120.0);
        assert_eq!(host_tempo(&p, Some(128.0)), None);
    }
}
