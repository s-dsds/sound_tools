//! What can stand in a rig: the devices of [`amp_kit`], and three that are only here: the direct box and the
//! mixer, which are a matter of rigs, and the long phaser of the first factory sounds.
//!
//! A device is known by its row here while the program runs, and by its key in files.

use super::direct::Direct;
use super::mixer::Mixer;
use super::sweep::Sweep;
use amp_kit::{Category, Device, DeviceSpec, Gesture, DEVICES};
use dsp_kit::spec::Spec;

/// What a window shows of a device.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    /// Stable, for files.
    pub key: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub hint: &'static str,
    /// At most [`super::KNOBS`], in units of their own.
    pub knobs: &'static [Spec],
    pub gestures: &'static [Gesture],
}

impl Model {
    const fn of(d: &DeviceSpec) -> Self {
        Self { key: d.key, name: d.name, category: d.category, hint: d.hint, knobs: d.knobs, gestures: d.gestures }
    }

    /// Place of a knob in the list.
    pub fn knob(&self, key: &str) -> Option<usize> {
        self.knobs.iter().position(|k| k.key == key)
    }

    pub fn wants(&self, gesture: Gesture) -> bool {
        self.gestures.contains(&gesture)
    }
}

/// The devices that are only here.
const OWN: [Model; 3] = [super::direct::MODEL, super::mixer::MODEL, super::sweep::MODEL];

/// How many devices there are.
pub const fn count() -> usize {
    DEVICES.len() + OWN.len()
}

pub fn model(row: u8) -> Option<Model> {
    let row = usize::from(row);
    DEVICES.get(row).map(Model::of).or_else(|| OWN.get(row.checked_sub(DEVICES.len())?).copied())
}

/// All of them, by row.
pub fn models() -> impl Iterator<Item = Model> {
    (0..count()).filter_map(|row| model(row as u8))
}

/// The row of the device with this key.
pub fn row(key: &str) -> Option<u8> {
    models().position(|m| m.key == key).map(|i| i as u8)
}

enum Works {
    Kit(Device),
    Direct(Direct),
    Mixer(Mixer),
    Sweep(Sweep),
}

/// One device, ready to run. Making one allocates and dropping one frees: not for the audio thread.
pub struct Unit {
    row: u8,
    /// It has one socket: both sides are added up before it.
    mono: bool,
    /// It hears the middle, and what the sides have of their own goes past it. A compressor with an opinion
    /// for each side would make a wide sound lean over with every note.
    middle: bool,
    /// It keeps what it hears. A sound that starts in the middle of a wave would crack again in each of its
    /// echoes, so this kind is faded in where the sound goes in, and all others where it comes out.
    keeps: bool,
    /// It has not been worked out for a while, because there was only silence.
    rested: bool,
    /// Its mix is all the way up as long as this knob is: it gives only what it adds.
    mix: Option<usize>,
    /// The knob a foot moves, and the one that decides how long it goes on by itself.
    foot: Option<usize>,
    feedback: Option<usize>,
    model: Model,
    works: Works,
}

/// All a unit wants to know at the start of a step, besides its knobs.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub bpm: f64,
    /// Song position in beats.
    pub beat: f64,
    /// Lowest string that sounds, in Hz; 0: none yet.
    pub pitch: f32,
}

impl Unit {
    pub fn new(row: u8, sample_rate: f64) -> Option<Self> {
        let model = model(row)?;
        let works = match DEVICES.get(usize::from(row)) {
            Some(spec) => Works::Kit(Device::of(spec, sample_rate)),
            None if model.key == super::direct::MODEL.key => Works::Direct(Direct::new(sample_rate)),
            None if model.key == super::mixer::MODEL.key => Works::Mixer(Mixer::new(sample_rate)),
            None => Works::Sweep(Sweep::new(sample_rate)),
        };
        let space = matches!(model.category, Category::Echoes | Category::Spaces);
        Some(Self {
            row,
            mono: model.category == Category::Amps || model.key == super::sweep::MODEL.key,
            middle: model.key == "squeeze",
            keeps: space || matches!(model.key, "swirl" | "tape" | "direct"),
            rested: true,
            mix: model.knob("mix").filter(|_| space),
            foot: model.knob("pedal").filter(|_| model.wants(Gesture::Foot)),
            feedback: model.knob("feedback").filter(|_| space),
            model,
            works,
        })
    }

    pub fn row(&self) -> u8 {
        self.row
    }
    pub fn model(&self) -> &Model {
        &self.model
    }
    pub(super) fn mono(&self) -> bool {
        self.mono
    }
    pub(super) fn keeps(&self) -> bool {
        self.keeps
    }
    pub(super) fn foot(&self) -> Option<usize> {
        self.foot
    }
    pub(super) fn feedback(&self) -> Option<usize> {
        self.feedback
    }

    /// Whether nothing dry comes out of it.
    pub(super) fn wet(&self) -> bool {
        self.mix.is_some_and(|k| self.value(k) >= 0.995)
    }

    /// There is only silence: this step is left out.
    pub(super) fn rest(&mut self) {
        self.rested = true;
    }

    /// It goes on. What pulses in the time of the song has to be in time at once: elsewhere it would first
    /// have to catch up, and that is heard in the first note after a rest.
    pub(super) fn wake(&mut self) {
        if std::mem::replace(&mut self.rested, false) && !self.keeps && self.model.wants(Gesture::Tempo) {
            self.reset();
        }
    }

    /// Runs it once with silence, so that it has read its knobs before it is told the time. Not for the
    /// audio thread, though it does no harm there.
    pub(super) fn warm(&mut self) {
        self.process(&mut [0.0; super::STEP], &mut [0.0; super::STEP]);
        self.reset();
    }

    /// Any value is safe.
    pub(super) fn turn(&mut self, knob: usize, value: f32) {
        match &mut self.works {
            Works::Kit(d) => d.turn(knob, value),
            Works::Direct(d) => d.turn(knob, value),
            Works::Mixer(d) => d.turn(knob, value),
            Works::Sweep(d) => d.turn(knob, value),
        }
    }

    pub(super) fn value(&self, knob: usize) -> f32 {
        match &self.works {
            Works::Kit(d) => d.value(knob),
            Works::Direct(d) => d.value(knob),
            Works::Mixer(d) => d.value(knob),
            Works::Sweep(d) => d.value(knob),
        }
    }

    pub(super) fn tell(&mut self, now: &Now) {
        if let Works::Kit(d) = &mut self.works {
            for gesture in self.model.gestures {
                match gesture {
                    Gesture::Tempo => d.tempo(now.bpm, now.beat),
                    Gesture::Pitch => d.pitch(now.pitch),
                    _ => {}
                }
            }
        }
    }

    /// The loop of an echo is closed; what echoes or rings gives only what it adds. See [`Device`].
    pub(super) fn hold(&mut self, held: bool, alone: bool) {
        if let Works::Kit(d) = &mut self.works {
            d.hold(held);
            d.alone(alone);
        }
    }

    /// It echoes or rings.
    pub(super) fn space(&self) -> bool {
        matches!(self.model.category, Category::Echoes | Category::Spaces)
    }

    /// It has springs.
    pub(super) fn kicks(&self) -> bool {
        self.model.wants(Gesture::Kick)
    }

    pub(super) fn kick(&mut self, strength: f32) {
        if let (Works::Kit(d), true) = (&mut self.works, self.model.wants(Gesture::Kick)) {
            d.kick(strength);
        }
    }

    pub(super) fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if !self.middle || l == r {
            return self.work(l, r);
        }
        let mut side = super::SILENCE;
        for ((l, r), side) in l.iter_mut().zip(r.iter_mut()).zip(&mut side) {
            *side = 0.5 * (*l - *r);
            (*l, *r) = (*l - *side, *l - *side);
        }
        self.work(l, r);
        for ((l, r), side) in l.iter_mut().zip(r).zip(&side) {
            (*l, *r) = (*l + side, *r - side);
        }
    }

    fn work(&mut self, l: &mut [f32], r: &mut [f32]) {
        match &mut self.works {
            Works::Kit(d) => d.process(l, r),
            Works::Direct(d) => d.process(l, r),
            Works::Mixer(d) => d.process(l, r),
            Works::Sweep(d) => d.process(l, r),
        }
    }

    pub(super) fn reset(&mut self) {
        match &mut self.works {
            Works::Kit(d) => d.reset(),
            Works::Direct(d) => d.reset(),
            Works::Mixer(d) => d.reset(),
            Works::Sweep(d) => d.reset(),
        }
    }

    pub(super) fn idle(&self) -> bool {
        match &self.works {
            Works::Kit(d) => d.idle(),
            Works::Direct(d) => d.idle(),
            Works::Mixer(d) => d.idle(),
            Works::Sweep(d) => d.idle(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_device_can_be_found_and_made() {
        assert!(count() < 200, "rows are bytes");
        assert_eq!(models().map(|m| m.key).collect::<HashSet<_>>().len(), count(), "keys are unique");
        for (i, m) in models().enumerate() {
            assert_eq!(row(m.key), Some(i as u8));
            assert!(m.knobs.len() <= super::super::KNOBS && !m.name.is_empty() && !m.hint.is_empty(), "{}", m.key);
            let unit = Unit::new(i as u8, 48_000.0).unwrap();
            assert_eq!((unit.row(), unit.foot().is_some()), (i as u8, m.key == "wah"));
        }
        assert!(model(count() as u8).is_none() && Unit::new(250, 48_000.0).is_none());
    }
}
