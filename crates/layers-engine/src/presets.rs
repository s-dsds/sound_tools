//! Instruments that need no file: made of the built-in sounds.

use crate::envelope::{Adsr, Envelope, Point};
use crate::filter::{Filter, FilterKind};
use crate::generate::Wave;
use crate::instrument::{Clip, Instrument, Layer, Pick, Stretch, Trigger};
use crate::state::State;

/// A ready-made instrument.
pub struct Preset {
    pub name: &'static str,
    /// What it is filed under.
    pub group: &'static str,
    /// One sentence about it.
    pub hint: &'static str,
    pub state: State,
}

fn preset(group: &'static str, name: &'static str, hint: &'static str, layers: Vec<Layer>, params: &[(&str, f64)]) -> Preset {
    let instrument = Instrument { name: name.to_owned(), layers, ..Instrument::default() };
    let state = params.iter().fold(State::new(instrument), |s, (key, value)| s.with(key, *value));
    Preset { name, group, hint, state }
}

fn wave(wave: Wave, change: impl FnOnce(&mut Layer)) -> Layer {
    let mut layer = Layer::wave(wave);
    change(&mut layer);
    layer
}

/// All of them. The first is what a new instance starts with.
pub fn presets() -> Vec<Preset> {
    let mut all = Vec::new();
    // Drums on one key each sound right at C-3, where the pattern of a tracker starts.
    all.push(preset(
        "Kicks",
        "Hard Kick",
        "A kick driven far into the clipper. Turn up Gain for more",
        vec![
            wave(Wave::Kick, |l| (l.gain, l.level, l.trigger) = (24.0, -5.5, Trigger::OneShot)),
            wave(Wave::Click, |l| (l.root, l.key_tracking, l.gain, l.level) = (36, 0.0, 12.0, -11.0)),
        ],
        &[("filter", 1.0), ("cutoff", 7000.0), ("resonance", 0.1), ("decay", 420.0), ("sustain", 0.0)],
    ));
    all.push(preset(
        "Kicks",
        "Soft Kick",
        "The same drum as it is, round and short",
        vec![
            wave(Wave::Kick, |l| (l.gain, l.clip, l.level, l.trigger) = (4.0, Clip::Soft, 1.0, Trigger::OneShot)),
            wave(Wave::Click, |l| (l.root, l.key_tracking, l.level) = (36, 0.0, -16.0)),
        ],
        &[],
    ));
    all.push(preset(
        "Kicks",
        "Clipped Tail Kick",
        "A long kick whose tail is a square of its own: play it as a bass",
        vec![
            wave(Wave::Sine, |l| (l.gain, l.level) = (36.0, -11.0)),
            wave(Wave::Kick, |l| (l.gain, l.level, l.tune) = (30.0, -11.0, 5.0)),
            wave(Wave::Noise, |l| {
                (l.key_tracking, l.level, l.gain) = (0.0, -20.0, 12.0);
                l.adsr = Some(Adsr { attack: 0.0, decay: 0.03, sustain: 0.0, release: 0.01 });
            }),
        ],
        &[
            ("mod_pitch", 30.0), ("mod_decay", 120.0), ("filter", 1.0), ("cutoff", 1400.0), ("resonance", 0.3), ("filter_env", 2.5),
            ("filter_drive", 6.0), ("decay", 700.0), ("sustain", 0.0), ("release", 60.0),
        ],
    ));
    all.push(preset(
        "Drums",
        "Noise Hats",
        "Closed up to key 43, open above; the closed one stops the open one",
        vec![
            wave(Wave::Noise, |l| {
                (l.name, l.keys, l.key_tracking, l.choke) = ("Closed".into(), [0, 43], 0.0, 1);
                l.adsr = Some(Adsr { attack: 0.0, decay: 0.09, sustain: 0.0, release: 0.05 });
            }),
            wave(Wave::Noise, |l| {
                (l.name, l.keys, l.key_tracking, l.choke) = ("Open".into(), [44, 127], 0.0, 1);
                l.adsr = Some(Adsr { attack: 0.0, decay: 0.7, sustain: 0.0, release: 0.15 });
            }),
        ],
        &[("filter", 4.0), ("cutoff", 7500.0), ("resonance", 0.45), ("filter_drive", 6.0), ("volume", -5.0)],
    ));
    all.push(preset(
        "Drums",
        "Noise Snare",
        "A short drum under a burst of noise",
        vec![
            wave(Wave::Kick, |l| {
                (l.tune, l.gain, l.level) = (19.0, 9.0, -7.0);
                l.adsr = Some(Adsr { attack: 0.0, decay: 0.22, sustain: 0.0, release: 0.05 });
            }),
            wave(Wave::Noise, |l| {
                (l.key_tracking, l.gain, l.clip, l.level) = (0.0, 9.0, Clip::Soft, -9.0);
                l.filter = Some(Filter { kind: FilterKind::High12, cutoff: 1500.0, resonance: 0.25, ..Filter::default() });
                l.adsr = Some(Adsr { attack: 0.0, decay: 0.3, sustain: 0.0, release: 0.08 });
            }),
        ],
        &[],
    ));
    all.push(preset(
        "Basses",
        "Sub Bass",
        "A sine with just enough warmth to be heard on small speakers",
        vec![wave(Wave::Sine, |l| (l.gain, l.clip, l.level) = (3.0, Clip::Soft, 1.0))],
        &[("attack", 3.0), ("release", 90.0), ("mono", 2.0), ("glide", 60.0)],
    ));
    all.push(preset(
        "Basses",
        "Detuned Bass",
        "Two saws that beat against each other behind a dark filter",
        vec![
            wave(Wave::Saw, |l| (l.cents, l.level, l.pan) = (-14.0, -12.5, -0.25)),
            wave(Wave::Saw, |l| (l.cents, l.level, l.pan) = (14.0, -12.5, 0.25)),
            wave(Wave::Sine, |l| l.level = -10.0),
        ],
        &[
            ("filter", 2.0), ("cutoff", 480.0), ("resonance", 0.15), ("filter_drive", 9.0), ("filter_key", 0.3), ("attack", 4.0),
            ("release", 120.0), ("mono", 2.0), ("glide", 90.0),
        ],
    ));
    all.push(preset(
        "Basses",
        "Squelch",
        "A square through a filter about to whistle, opened by every note",
        vec![wave(Wave::Square, |l| (l.gain, l.level) = (0.0, -12.0))],
        &[
            ("filter", 2.0), ("cutoff", 260.0), ("resonance", 0.8), ("filter_drive", 10.0), ("filter_env", 4.2), ("filter_velocity", 1.5),
            ("mod_decay", 420.0), ("mono", 2.0), ("glide", 70.0), ("release", 30.0),
        ],
    ));
    let chord = [0.0, 3.0, 7.0, 12.0].map(|semitones| {
        wave(Wave::Saw, |l| {
            (l.root, l.tune, l.cents, l.pan, l.level) = (48, semitones, semitones * 1.3 - 6.0, (semitones - 6.0) * 0.06, -14.0);
        })
    });
    all.push(preset(
        "Keys",
        "Minor Stab",
        "A minor chord on every key, short and bright",
        chord.to_vec(),
        &[
            ("filter", 2.0), ("cutoff", 700.0), ("resonance", 0.35), ("filter_env", 3.6), ("mod_decay", 380.0), ("decay", 900.0),
            ("sustain", 0.0), ("release", 140.0), ("filter_drive", 6.0),
        ],
    ));
    let pipes = [(-12.0, -9.5), (0.0, -7.5), (7.0, -14.5), (12.0, -13.5)].map(|(tune, level)| {
        wave(Wave::Sine, |l| (l.root, l.tune, l.level, l.gain, l.clip) = (48, tune, level, 3.0, Clip::Soft))
    });
    all.push(preset(
        "Keys",
        "Bubble Organ",
        "Four pipes, for offbeats and bubbling left hands",
        pipes.to_vec(),
        &[("attack", 2.0), ("release", 45.0), ("filter", 1.0), ("cutoff", 1900.0), ("resonance", 0.1)],
    ));
    let mut siren = preset(
        "Effects",
        "Siren",
        "Rises and falls for as long as the key is down, in time with the song",
        vec![wave(Wave::Square, |l| (l.root, l.level) = (48, -9.0))],
        &[("filter", 1.0), ("cutoff", 2400.0), ("resonance", 0.3), ("attack", 5.0), ("release", 250.0)],
    );
    siren.state.instrument.envelopes.pitch =
        Envelope::new(&[Point::curved(0.0, 0.0, -0.2), Point::curved(0.5, 12.0, -0.2), Point::new(1.0, 0.0)]).with_loop(0, 2).in_beats();
    all.push(siren);
    let mut machine = preset(
        "Effects",
        "Machine Drone",
        "A kick stretched until its cycles ring. Turn Stretch Cycle",
        vec![
            wave(Wave::Kick, |l| {
                l.stretch = Stretch { on: true, speed: 0.25, cycle: 11.0, crossfade: 0.1, keep_time: true };
                (l.gain, l.level) = (18.0, -10.0);
            }),
            wave(Wave::Kick, |l| {
                l.stretch = Stretch { on: true, speed: 0.25, cycle: 17.0, crossfade: 0.1, keep_time: true };
                (l.tune, l.gain, l.level, l.clip) = (12.0, 18.0, -14.0, Clip::Fold);
            }),
        ],
        &[("filter", 2.0), ("cutoff", 3000.0), ("filter_drive", 8.0), ("release", 200.0)],
    );
    machine.state.instrument.pick = Pick::All;
    all.push(machine);
    all
}

/// The preset called `name`.
pub fn named(name: &str) -> Option<Preset> {
    presets().into_iter().find(|p| p.name == name)
}
