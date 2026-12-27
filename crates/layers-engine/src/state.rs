//! What the plugin saves and loads: JSON, so that another program can write it.
//!
//! ```json
//! {
//!   "version": 1,
//!   "params": { "new_note_scope": 1, "cutoff": 900 },
//!   "instrument": {
//!     "name": "break",
//!     "layers": [{
//!       "source": { "file": { "path": "/loops/break.wav" } },
//!       "gain": 12,
//!       "slices": { "on": true, "base_key": 36, "markers": [0, 6000, 12000, 18000] }
//!     }]
//!   }
//! }
//! ```
//!
//! `params` holds plain values by the keys of [`PARAMS`]; what is left out is at its default.
//! `instrument` is an [`Instrument`], of which any part may be left out too.

use crate::instrument::Instrument;
use crate::params::{index_of, Controls, PARAMS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Version of the format written.
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub version: u32,
    pub params: BTreeMap<String, f64>,
    pub instrument: Instrument,
    /// What the editor showed. Nothing to do with the sound.
    pub view: View,
}

/// Where the editor was.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    /// The layer chosen.
    pub layer: usize,
    /// The folder the file browser was in.
    pub folder: Option<PathBuf>,
}

impl Default for State {
    fn default() -> Self {
        Self { version: VERSION, params: BTreeMap::new(), instrument: Instrument::default(), view: View::default() }
    }
}

impl State {
    /// `instrument` with every parameter at its default.
    pub fn new(instrument: Instrument) -> Self {
        Self { instrument, ..Self::default() }
    }

    /// The same with the parameter `key` (one of [`PARAMS`]) at `value`, brought into its range. An unknown
    /// key changes nothing.
    pub fn with(mut self, key: &str, value: f64) -> Self {
        if let Some(i) = index_of(key) {
            self.params.insert(key.to_owned(), f64::from(PARAMS[i].spec.sanitize(value as f32)));
        }
        self
    }

    /// The value of parameter `index`.
    pub fn value(&self, index: usize) -> f32 {
        let spec = &PARAMS[index].spec;
        self.params.get(spec.key).map_or(spec.default, |v| spec.sanitize(*v as f32))
    }

    pub fn controls(&self) -> Controls {
        Controls::read(|i| self.value(i))
    }

    pub fn to_json(&self) -> Vec<u8> {
        // Maps with string keys and numbers: there is nothing in it that could fail.
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// Reads a state and brings it into range.
    pub fn from_json(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        let mut state: Self = serde_json::from_slice(bytes)?;
        state.instrument.sanitize();
        Ok(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::{Adsr, Envelope, Envelopes, Point, Unit};
    use crate::filter::{Filter, FilterKind};
    use crate::instrument::*;
    use crate::raw::RawFormat;
    use crate::{params, Wave};

    #[test]
    fn everything_an_instrument_can_say_survives_a_round_trip() {
        let volume = Envelope::new(&[Point::new(0.0, 0.1), Point::curved(0.3, 0.9, -0.7), Point::new(1.7, 0.0)]);
        let envelopes = Envelopes {
            volume: volume.clone().with_sustain(0, 1),
            pan: Envelope::new(&[Point::new(0.0, -1.0), Point::new(1.0, 1.0)]).with_loop(0, 1).in_beats(),
            fade_out: 2.5,
            fade_unit: Unit::Beats,
            ..Envelopes::default()
        };
        let mut first = Layer::file("/sounds/a break.wav");
        first.set_slices(&[0, 100, 333], 48);
        (first.keys, first.velocities, first.root) = ([20, 90], [3, 99], 47);
        (first.gain, first.clip, first.level, first.pan) = (33.3, Clip::Fold, -4.1, 0.3);
        (first.start, first.end, first.reverse) = (10, Some(9000), true);
        first.stretch = Stretch { on: true, speed: 0.6, cycle: 21.0, crossfade: 0.1, keep_time: true };
        (first.choke, first.output, first.quality, first.trigger) = (3, 7, Quality::Stepped, Trigger::OneShot);
        let mut second = Layer::wave(Wave::Square);
        second.source = Source::File { path: "/bin/sh".into(), raw: Some(RawFormat { sixteen_bit: true, rate: 22_050, ..RawFormat::default() }) };
        second.sustain_loop = Loop { crossfade: 12.0, ..Loop::ping_pong(5, 80) };
        second.envelopes = Some(envelopes.clone());
        second.adsr = Some(Adsr { attack: 0.2, ..Adsr::default() });
        second.filter = Some(Filter { kind: FilterKind::Band24, cutoff: 432.1, ..Filter::default() });
        let instrument = Instrument { name: "Both".into(), layers: vec![first, second], pick: Pick::Random, envelopes };
        let mut state = State::new(instrument).with("cutoff", 777.7).with("mono", 2.0);
        state.view = View { layer: 1, folder: Some("/sounds".into()) };
        let json = state.to_json();
        assert_eq!(State::from_json(&json).unwrap(), state, "{}", String::from_utf8_lossy(&json));
    }

    #[test]
    fn values_come_by_key_with_defaults_for_the_rest() {
        let state = State::from_json(br#"{"params":{"cutoff":1e9,"resonance":0.75,"gone":3}}"#).unwrap();
        assert_eq!((state.value(params::CUTOFF), state.value(params::RESONANCE)), (20_000.0, 0.75));
        assert_eq!(state.controls().filter.resonance, 0.75);
        assert_eq!(state.value(params::SUSTAIN), 1.0);
        assert_eq!(State::default().with("nothing", 1.0), State::default());
        assert!(State::from_json(b"not json").is_err() && State::from_json(br#"{"instrument":7}"#).is_err());
    }
}
