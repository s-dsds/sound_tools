//! The automatable parameters.

use plugin_kit::{ParamDef, Params, Scale, Unit};
use repeater_engine::{Controls, DIVISIONS, MAX_SHUFFLE, REFRESH, SNAPS};

pub const HOLD: usize = 0;
pub const RATE: usize = 1;
pub const SPEED: usize = 2;
pub const REVERSE: usize = 3;
pub const REFRESH_EVERY: usize = 4;
pub const SHUFFLE: usize = 5;
pub const GATE: usize = 6;
pub const DECAY: usize = 7;
pub const CLIMB: usize = 8;
pub const RAMP: usize = 9;
pub const SCAN: usize = 10;
pub const GLIDE: usize = 11;
pub const WEIGHT: usize = 12;
pub const SMOOTH: usize = 13;
pub const MIX: usize = 14;
pub const LEVEL: usize = 15;
pub const SNAP: usize = 16;
pub const SYNC: usize = 17;
pub const BPM: usize = 18;

/// The first column of a table of `(label, value)` rows.
const fn labels<const N: usize>(table: &[(&'static str, f64); N]) -> [&'static str; N] {
    let mut out = [""; N];
    let mut i = 0;
    while i < N {
        out[i] = table[i].0;
        i += 1;
    }
    out
}

pub static DIVISION_LABELS: [&str; DIVISIONS.len()] = labels(&DIVISIONS);
pub static SNAP_LABELS: [&str; SNAPS.len()] = labels(&SNAPS);
/// One per entry of [`REFRESH`].
pub static REFRESH_LABELS: [&str; REFRESH.len()] = ["Never", "1", "2", "3", "4", "6", "8", "12", "16"];
/// Off, then 1 ..= [`MAX_SHUFFLE`] repeats back.
pub static SHUFFLE_LABELS: [&str; MAX_SHUFFLE as usize + 1] =
    ["Off", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16"];

const fn def(id: u32, key: &'static str, name: &'static str, min: f64, max: f64, default: f64, unit: Unit) -> ParamDef {
    ParamDef { id, key, name, min, max, default, unit, scale: Scale::Linear }
}

const fn choice(id: u32, key: &'static str, name: &'static str, labels: &'static [&'static str], default: f64) -> ParamDef {
    def(id, key, name, 0.0, (labels.len() - 1) as f64, default, Unit::Choice { labels })
}

/// Order must match the index constants above. Ids and keys are permanent.
pub static DEFS: [ParamDef; 19] = [
    def(1, "hold", "Hold", 0.0, 1.0, 0.0, Unit::Toggle),
    choice(2, "rate", "Rate", &DIVISION_LABELS, 9.0),
    ParamDef { scale: Scale::Log, ..def(3, "speed", "Speed", 0.25, 4.0, 1.0, Unit::Percent) },
    def(4, "reverse", "Reverse", 0.0, 1.0, 0.0, Unit::Toggle),
    choice(5, "refresh", "Refresh", &REFRESH_LABELS, 0.0),
    choice(6, "shuffle", "Shuffle", &SHUFFLE_LABELS, 0.0),
    def(7, "gate", "Gate", 0.05, 1.0, 1.0, Unit::Percent),
    def(8, "decay", "Decay", 0.0, 1.0, 0.0, Unit::Percent),
    def(9, "climb", "Climb", -12.0, 12.0, 0.0, Unit::Suffix { decimals: 1, suffix: "st" }),
    def(10, "ramp", "Ramp", -1.0, 1.0, 0.0, Unit::Percent),
    def(11, "scan", "Scan", -2.0, 2.0, 0.0, Unit::Percent),
    ParamDef { scale: Scale::Log, ..def(12, "glide", "Glide", 1.0, 2000.0, 80.0, Unit::Suffix { decimals: 0, suffix: "ms" }) },
    def(13, "weight", "Weight", 0.0, 1.0, 0.15, Unit::Percent),
    def(14, "smooth", "Smooth", 0.0, 1.0, 0.2, Unit::Percent),
    def(15, "mix", "Mix", 0.0, 1.0, 1.0, Unit::Percent),
    def(16, "level", "Level", -60.0, 6.0, 0.0, Unit::Decibels),
    choice(17, "snap", "Snap", &SNAP_LABELS, 0.0),
    def(18, "sync", "Tempo Sync", 0.0, 1.0, 1.0, Unit::Toggle),
    def(19, "bpm", "Manual BPM", 40.0, 240.0, 120.0, Unit::Suffix { decimals: 1, suffix: "bpm" }),
];

/// Engine controls for the current parameter values.
pub fn controls(p: &Params) -> Controls {
    let index = |i: usize| p.get(i).max(0.0) as usize;
    let db = p.get(LEVEL);
    Controls {
        hold: p.get(HOLD) >= 0.5,
        rate: index(RATE),
        speed: p.get(SPEED) as f32,
        reverse: p.get(REVERSE) >= 0.5,
        refresh: REFRESH[index(REFRESH_EVERY).min(REFRESH.len() - 1)],
        shuffle: index(SHUFFLE) as u32,
        gate: p.get(GATE) as f32,
        decay: p.get(DECAY) as f32,
        climb: p.get(CLIMB) as f32,
        ramp: p.get(RAMP) as f32,
        scan: p.get(SCAN) as f32,
        glide_ms: p.get(GLIDE) as f32,
        weight: p.get(WEIGHT) as f32,
        smooth: p.get(SMOOTH) as f32,
        mix: p.get(MIX) as f32,
        level: if db <= DEFS[LEVEL].min { 0.0 } else { 10f64.powf(db / 20.0) as f32 },
        snap_beats: SNAPS[index(SNAP).min(SNAPS.len() - 1)].1 as f32,
    }
}

/// The host's tempo, if the repeats follow it: Tempo Sync is on and the host reports one.
pub fn host_tempo(p: &Params, host_bpm: Option<f64>) -> Option<f64> {
    host_bpm.filter(|bpm| p.get(SYNC) >= 0.5 && bpm.is_finite() && *bpm > 0.0)
}

/// Tempo that sets the repeat lengths: the host's when synced and known, otherwise the manual one.
pub fn tempo(p: &Params, host_bpm: Option<f64>) -> f64 {
    host_tempo(p, host_bpm).unwrap_or_else(|| p.get(BPM))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_consistent() {
        let p = Params::new(&DEFS);
        assert_eq!(DEFS[HOLD].key, "hold");
        assert_eq!(DEFS[REFRESH_EVERY].key, "refresh");
        assert_eq!(DEFS[SNAP].key, "snap");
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
        assert_eq!(DEFS[RATE].text(9.0), "1/8");
        assert_eq!(DEFS[SNAP].text(6.0), "1 bar");
        assert_eq!(DEFS[GLIDE].text(80.0), "80 ms");
        assert_eq!(DEFS[CLIMB].text(-3.0), "-3.0 st");
    }

    #[test]
    fn defaults_map_to_the_engine() {
        let p = Params::new(&DEFS);
        let c = controls(&p);
        let want = Controls { glide_ms: 80.0, weight: 0.15, ..Controls::default() };
        assert_eq!(c, want);
        p.set(LEVEL, -60.0);
        assert_eq!(controls(&p).level, 0.0, "the bottom of Level is silence");
        p.set(LEVEL, 6.0);
        assert!((controls(&p).level - 1.995).abs() < 1e-3);
        p.set(REFRESH_EVERY, 8.0);
        p.set(SNAP, 6.0);
        p.set(SHUFFLE, 16.0);
        let c = controls(&p);
        assert_eq!((c.refresh, c.snap_beats, c.shuffle), (16, 4.0, 16));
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
