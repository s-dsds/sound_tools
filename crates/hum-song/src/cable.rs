//! A cable: sound, notes or a control value from one machine to another, with a rule of its own on the way.

use crate::serial::{is_default, one_f32};
use crate::{CableId, MachineId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cable {
    pub id: CableId,
    pub from: MachineId,
    pub to: MachineId,
    #[serde(default, skip_serializing_if = "is_default")]
    pub muted: bool,
    pub kind: CableKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CableKind {
    /// Sound from an output port to an input port. Several cables into one port are summed.
    Audio {
        #[serde(default, skip_serializing_if = "is_default")]
        from_port: u16,
        #[serde(default, skip_serializing_if = "is_default")]
        to_port: u16,
        /// Linear: 1 is unity.
        #[serde(default = "one_f32")]
        gain: f32,
        /// -1 left, 0 middle, 1 right.
        #[serde(default, skip_serializing_if = "is_default")]
        pan: f32,
    },
    /// Notes and controllers from a note output to a note input.
    Notes {
        #[serde(default, skip_serializing_if = "is_default")]
        from_port: u16,
        #[serde(default, skip_serializing_if = "is_default")]
        to_port: u16,
        #[serde(default)]
        rule: NoteRule,
    },
    /// A parameter of `from` moves a parameter of `to`: whenever `knob` changes, by whatever means, `param` gets
    /// the value that `transfer` makes of it. One knob may have many such cables: that is a macro.
    Control {
        knob: u32,
        param: u32,
        #[serde(default = "Transfer::identity")]
        transfer: Transfer,
    },
}

/// Which notes pass, and how they are changed on the way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoteRule {
    /// Lowest and highest key that passes, as MIDI keys, before `transpose`.
    pub key_low: u8,
    pub key_high: u8,
    /// Semitones.
    pub transpose: i8,
    /// Velocity in to velocity out, both 0 to 1.
    pub velocity: Transfer,
    /// Only this channel passes.
    #[serde(skip_serializing_if = "is_default")]
    pub channel: Option<u8>,
}

impl Default for NoteRule {
    fn default() -> Self {
        Self { key_low: 0, key_high: 127, transpose: 0, velocity: Transfer::identity(), channel: None }
    }
}

/// A curve from 0..1 to 0..1 through points, straight between them and flat outside. With it "the control at 75 %
/// gives 33 % here and 75 % there" is two cables with two curves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Transfer {
    /// (in, out), sorted by `in`.
    pub points: Vec<(f32, f32)>,
}

impl Transfer {
    pub fn identity() -> Self {
        Self::range(0.0, 1.0)
    }

    /// 0 gives `low`, 1 gives `high`; `low` may be above `high`.
    pub fn range(low: f32, high: f32) -> Self {
        Self { points: vec![(0.0, low), (1.0, high)] }
    }

    pub fn at(&self, x: f32) -> f32 {
        let Some(&(first_x, first_y)) = self.points.first() else { return x };
        if x <= first_x {
            return first_y;
        }
        for pair in self.points.windows(2) {
            let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
            if x <= x1 {
                return if x1 > x0 { y0 + (y1 - y0) * (x - x0) / (x1 - x0) } else { y1 };
            }
        }
        self.points[self.points.len() - 1].1
    }
}
