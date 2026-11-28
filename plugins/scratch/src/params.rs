//! The automatable parameters.

use plugin_kit::{ParamDef, Params, Scale, Unit};
use scratch_engine::Controls;

pub const MOTOR: usize = 0;
pub const SPEED: usize = 1;
pub const DEPTH: usize = 2;
pub const CUT: usize = 3;
pub const WEIGHT: usize = 4;
pub const PITCH: usize = 5;
pub const POSITION: usize = 6;
pub const HAND: usize = 7;
pub const VOLUME: usize = 8;
pub const CUE: usize = 9;
pub const SYNC: usize = 10;
pub const BPM: usize = 11;

const fn def(id: u32, key: &'static str, name: &'static str, min: f64, max: f64, default: f64, unit: Unit) -> ParamDef {
    ParamDef { id, key, name, min, max, default, unit, scale: Scale::Linear }
}

/// Order must match the index constants above. Ids and keys are permanent.
pub static DEFS: [ParamDef; 12] = [
    def(1, "motor", "Motor", 0.0, 1.0, 0.0, Unit::Toggle),
    ParamDef { scale: Scale::Log, ..def(2, "speed", "Speed", 0.25, 4.0, 1.0, Unit::Percent) },
    def(3, "depth", "Depth", -2.0, 2.0, 1.0, Unit::Percent),
    def(4, "cut", "Cut", 0.0, 1.0, 1.0, Unit::Percent),
    def(5, "weight", "Weight", 0.0, 1.0, 0.15, Unit::Percent),
    def(6, "pitch", "Pitch", 0.0, 2.0, 1.0, Unit::Percent),
    def(7, "position", "Position", -1.0, 1.0, 0.0, Unit::Percent),
    def(8, "hand", "Hand", -1.0, 1.0, 0.0, Unit::Percent),
    def(9, "volume", "Volume", -60.0, 6.0, 0.0, Unit::Decibels),
    def(10, "cue", "Cue", 0.0, (scratch_engine::MAX_CUES - 1) as f64, 0.0, Unit::Slot),
    def(11, "sync", "Tempo Sync", 0.0, 1.0, 1.0, Unit::Toggle),
    def(12, "bpm", "Manual BPM", 40.0, 240.0, 100.0, Unit::Suffix { decimals: 1, suffix: "bpm" }),
];

/// Engine controls for the current parameter values.
pub fn controls(p: &Params) -> Controls {
    let db = p.get(VOLUME);
    Controls {
        motor: p.get(MOTOR) >= 0.5,
        speed: p.get(SPEED) as f32,
        depth: p.get(DEPTH) as f32,
        cut: p.get(CUT) as f32,
        weight: p.get(WEIGHT) as f32,
        pitch: p.get(PITCH) as f32,
        nudge: p.get(POSITION) as f32,
        hand: p.get(HAND) as f32,
        volume: if db <= DEFS[VOLUME].min { 0.0 } else { 10f64.powf(db / 20.0) as f32 },
    }
}

/// Tempo that drives move timing: the host's when synced and known, otherwise the manual one.
pub fn tempo(p: &Params, host_bpm: Option<f64>) -> f64 {
    match host_bpm {
        Some(bpm) if p.get(SYNC) >= 0.5 && bpm.is_finite() && bpm > 0.0 => bpm,
        _ => p.get(BPM),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_consistent() {
        let p = Params::new(&DEFS);
        assert_eq!(DEFS[MOTOR].key, "motor");
        assert_eq!(DEFS[BPM].key, "bpm");
        assert_eq!(DEFS[CUE].key, "cue");
        for (i, d) in DEFS.iter().enumerate() {
            assert!(d.min < d.max && (d.min..=d.max).contains(&d.default), "{}", d.name);
            assert_eq!(p.index_of_id(d.id), Some(i), "duplicate id {}", d.id);
            assert_eq!(p.index_of_key(d.key), Some(i), "duplicate key {}", d.key);
        }
        assert_eq!(controls(&p), Controls::default());
        p.set(VOLUME, -60.0);
        assert_eq!(controls(&p).volume, 0.0);
        assert_eq!(tempo(&p, Some(128.0)), 128.0);
        assert_eq!(tempo(&p, None), 100.0);
        p.set(SYNC, 0.0);
        assert_eq!(tempo(&p, Some(128.0)), 100.0);
    }
}
