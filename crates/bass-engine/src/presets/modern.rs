//! What the clean sounds have in common: the clean quality, a squash that hears notes coming, a
//! sub that has the bottom to itself, distortion of one band at a time, and the same five macros
//! everywhere: Move, Talk, Dirt, Open, Width.

use super::base;
use crate::patch::Patch;

/// The levels that make the balance, measured (see `tests/modern.rs`): of the sub, and what the
/// equalizer adds to the middle and takes off the top, in dB; and the volume and the width.
pub struct Fit {
    pub sub: f32,
    pub mid: f32,
    pub high: f32,
    pub volume: f32,
    pub width: f32,
}

pub fn new(name: &str, category: &str) -> Patch {
    base(name, category)
        .pick("master_quality", "Clean")
        .layered(0.2, 130.0)
        .with("master_clip", 0.25)
        .with("wobble_smooth", 0.2)
        .unit("squash", &[("depth", 0.45), ("catch", 1.0), ("tilt", 0.5)])
        .all(&[("eq_mid_freq", 900.0), ("eq_mid_q", 0.4), ("eq_high_freq", 4200.0)])
}

impl Patch {
    /// A distortion of one band.
    pub fn band(self, n: usize, kind: &str, drive: f32, band: &str) -> Self {
        self.unit(&format!("dist{n}"), &[]).pick(&format!("dist{n}_kind"), kind).pick(&format!("dist{n}_band"), band).with(&format!("dist{n}_drive"), drive)
    }
    /// The last three macros, with `open` as what the fourth does; both distortions are on.
    pub fn modern(self, open: &[(&str, f32)]) -> Self {
        self.last_macros(&[("dist1_drive", 0.4), ("dist2_drive", 0.35)], open)
    }
    /// The same with the first distortion alone.
    pub fn modern_one(self, open: &[(&str, f32)]) -> Self {
        self.last_macros(&[("dist1_drive", 0.45)], open)
    }
    fn last_macros(self, dirt: &[(&str, f32)], open: &[(&str, f32)]) -> Self {
        self.knob(3, "Dirt", 0.0, dirt).knob(4, "Open", 0.0, open).knob(5, "Width", 0.0, &[("master_width", 0.4)])
    }
    pub fn fit(self, f: Fit) -> Self {
        self.all(&[("sub_level", f.sub), ("eq_mid", f.mid), ("eq_high", f.high), ("master_width", f.width)]).level(f.volume)
    }
}
