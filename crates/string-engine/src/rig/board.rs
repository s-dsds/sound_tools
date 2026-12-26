//! A rig together with how everything on it is set: what is loaded, saved and copied as one.

use super::graph::{End, Rig, BOXES, KNOBS};
use super::shelf::{self, Model};
use super::Knobs;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Board {
    pub rig: Rig,
    /// Switch and knobs of every place, 0..=1. What is of no use is as [`Board::EMPTY`] has it.
    pub knobs: Knobs,
}

/// Switched on, all knobs down: how the parameters of a place without a box stand.
pub(super) const REST: [f32; KNOBS + 1] = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];

/// A device as it comes out of its carton.
pub fn unpacked(model: &Model) -> [f32; KNOBS + 1] {
    let mut row = REST;
    row[1..].iter_mut().zip(model.knobs).for_each(|(v, k)| *v = k.to_normalized(k.default));
    row
}

impl Board {
    pub const EMPTY: Board = Board { rig: Rig::EMPTY, knobs: [REST; BOXES] };

    /// The first free place gets a device, with some of its knobs set in their own units. None: there is no
    /// such device, or no place.
    pub fn put(&mut self, device: &str, at: (f32, f32), values: &[(&str, f32)]) -> Option<u8> {
        let place = self.rig.add(device, at.0, at.1)?;
        self.knobs[usize::from(place)] = self.rig.device(place.into()).map_or(REST, |m| unpacked(&m));
        for (key, v) in values {
            self.set(place.into(), key, *v);
        }
        Some(place)
    }

    /// Turns a knob by its key, to a value in its own unit. It says whether there is one.
    pub fn set(&mut self, place: usize, key: &str, value: f32) -> bool {
        let Some((k, spec)) = self.rig.device(place).and_then(|m| m.knob(key).map(|k| (k, m.knobs[k]))) else { return false };
        self.knobs[place][k + 1] = spec.to_normalized(value);
        true
    }

    /// How a knob stands, in its own unit.
    pub fn get(&self, place: usize, key: &str) -> Option<f32> {
        let model = self.rig.device(place)?;
        let k = model.knob(key)?;
        Some(model.knobs[k].from_normalized(self.knobs[place][k + 1]))
    }

    /// Exchanges the device at a place. Knobs with the same key stay as they are.
    pub fn exchange(&mut self, place: usize, device: &str) -> bool {
        let (Some(row), Some(b)) = (shelf::row(device), self.rig.boxes[place]) else { return false };
        let Some(old) = shelf::model(b.device) else { return false };
        let was = self.knobs[place];
        self.rig.boxes[place] = Some(super::DeviceBox { device: row, ..b });
        if let Some(new) = shelf::model(row) {
            self.knobs[place] = unpacked(&new);
            self.knobs[place][0] = was[0];
            for (k, knob) in old.knobs.iter().enumerate() {
                self.set(place, knob.key, knob.from_normalized(was[k + 1]));
            }
        }
        true
    }

    /// Cables that lead to an end without closing a loop, by their place in the list.
    pub fn ways_in(&self, to: End) -> Vec<usize> {
        let late = self.rig.plan().late;
        (0..late.len()).filter(|i| !late[*i] && self.rig.cables[*i].is_some_and(|c| c.to == to)).collect()
    }

    /// Cables that start at an end, loops too.
    pub fn ways_out(&self, from: End) -> Vec<usize> {
        (0..self.rig.cables.len()).filter(|i| self.rig.cables[*i].is_some_and(|c| c.from == from)).collect()
    }

    /// Everything in range, and nothing where nothing is.
    pub fn sanitized(mut self) -> Self {
        self.rig = self.rig.sanitized();
        for (i, row) in self.knobs.iter_mut().enumerate() {
            let known = self.rig.device(i).map_or(0, |m| m.knobs.len() + 1);
            for (k, v) in row.iter_mut().enumerate() {
                *v = if k < known && v.is_finite() { v.clamp(0.0, 1.0) } else { REST[k] };
            }
        }
        self
    }
}
