//! Every parameter. A sound is nothing but these values, so whatever can be heard can be automated,
//! saved and drawn from one flat table.
//!
//! Indices are for the running program only. Saved sounds use the keys and hosts use the ids; both are
//! permanent.

use dsp_kit::spec::{Shape, Spec};

#[derive(Clone, Copy, Debug)]
pub struct Param {
    /// The host's id: permanent.
    pub id: u32,
    pub spec: Spec,
    /// Where a host files it.
    pub module: &'static str,
}

pub const COUNT: usize = 15;
/// One value per parameter, by index.
pub type Values = [f32; COUNT];

const fn percent(id: u32, module: &'static str, key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Param {
    Param { id, module, spec: Spec { key, name, min: 0.0, max: 1.0, default, shape: Shape::Percent, hint } }
}

const fn other(id: u32, module: &'static str, key: &'static str, name: &'static str, [min, max, default]: [f32; 3], shape: Shape, hint: &'static str) -> Param {
    Param { id, module, spec: Spec { key, name, min, max, default, shape, hint } }
}

pub const SIZE: usize = 0;
pub const HAMMER: usize = 1;
pub const DYNAMICS: usize = 2;
pub const DETUNE: usize = 3;
pub const DECAY: usize = 4;
pub const RELEASE: usize = 5;
pub const PEDAL: usize = 6;
pub const RINGING: usize = 7;
pub const KNOCK: usize = 8;
pub const BOARD: usize = 9;
pub const LID: usize = 10;
pub const WIDTH: usize = 11;
pub const VOLUME: usize = 12;
pub const TUNE: usize = 13;
pub const BEND: usize = 14;

const CENTS: Shape = Shape::Linear { decimals: 2, unit: "ct" };
const DB: Shape = Shape::Linear { decimals: 1, unit: "dB" };
const TIMES: Shape = Shape::Log { decimals: 2, unit: "x" };

pub static TABLE: [Param; COUNT] = [
    percent(10, "Strings", "size", "Size", 0.0, "0 %: an upright. 100 %: a small grand, with longer strings, a bigger board and more bass. Counts from the next note."),
    percent(11, "Hammers", "hammer", "Hammer", 0.5, "The felt: fresh and soft, or worn hard and bright. Counts from the next note."),
    percent(12, "Hammers", "dynamics", "Dynamics", 1.0, "How much the touch changes how fast the hammer flies. 0 %: always the same."),
    other(13, "Strings", "detune", "Detune", [0.0, 8.0, 0.6], CENTS, "How far the strings of a key are from their middle: just tuned, or a bar piano. Counts from the next note."),
    other(14, "Strings", "decay", "Decay", [0.1, 4.0, 1.0], TIMES, "How long the strings ring while the key is held."),
    other(15, "Strings", "release", "Release", [0.3, 8.0, 1.0], TIMES, "How long the damper takes once the key is up: tight felt or worn."),
    percent(16, "Pedal", "pedal", "Pedal", 0.0, "Lifts the dampers. Half way they still brush."),
    percent(17, "Pedal", "ringing", "Ringing", 0.5, "How much all the other strings ring along while no damper is on them."),
    percent(18, "Wood", "knock", "Knock", 0.35, "The wood of hammers, keys and dampers."),
    percent(19, "Wood", "board", "Board", 0.35, "How much of the sound goes the long way, through the ringing of the soundboard."),
    percent(20, "Wood", "lid", "Lid", 0.6, "Closed it is darker, open brighter."),
    percent(21, "Output", "width", "Width", 0.5, "Low strings to the left, high ones to the right, every overtone somewhere else. 0 % is mono."),
    other(22, "Output", "volume", "Volume", [-48.0, 24.0, 0.0], DB, "Level of everything."),
    other(23, "Output", "tune", "Tune", [-12.0, 12.0, 0.0], Shape::Linear { decimals: 2, unit: "st" }, "Moves everything."),
    other(24, "Output", "bend", "Bend Range", [0.0, 24.0, 2.0], Shape::Steps, "Semitones of the pitch wheel."),
];

pub fn defaults() -> Values {
    std::array::from_fn(|i| TABLE[i].spec.default)
}

/// Index of the parameter with this key.
pub fn index_of(key: &str) -> Option<usize> {
    TABLE.iter().position(|p| p.spec.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_consistent() {
        for (i, p) in TABLE.iter().enumerate() {
            let s = &p.spec;
            assert!(s.min < s.max && (s.min..=s.max).contains(&s.default), "{}", s.key);
            assert_eq!(TABLE.iter().position(|q| q.id == p.id), Some(i), "id {} is used twice", p.id);
            assert_eq!(index_of(s.key), Some(i), "key {} is used twice", s.key);
            assert_eq!(TABLE.iter().position(|q| q.spec.name == s.name), Some(i), "{} is there twice", s.name);
        }
        for (index, key) in [(SIZE, "size"), (PEDAL, "pedal"), (KNOCK, "knock"), (WIDTH, "width"), (VOLUME, "volume"), (BEND, "bend")] {
            assert_eq!(TABLE[index].spec.key, key);
        }
    }
}
