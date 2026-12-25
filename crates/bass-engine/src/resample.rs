//! Resampling: the sound of a patch turned into a wavetable of a new one, ready to be mangled
//! again. The way neuro basses are made, without leaving the synth.

use crate::params::{self, master, osc, sub, voice, ENV, MASTER, OSC, REVERB, SUB, VOICE};
use crate::patch::*;
use crate::render::{render_unless, RenderNote};
use crate::voice::hz;
use std::sync::Arc;
use wavetable::import::{from_audio, Cycle};

const SAMPLE_RATE: f64 = 48_000.0;
const BPM: f64 = 140.0;
/// F1: where basses live.
const KEY: u8 = 29;
/// How much of the note becomes the table: a bar and a bit of movement, one frame per cycle.
const SECONDS: f64 = 2.0;
/// The start of the note stays out, or the table would begin with a fade-in.
const SKIP: f64 = 0.03;

const CLEAN: f32 = 4.0;

/// Renders `patch` for about two seconds and gives back a patch that plays it as a wavetable in
/// Osc 1, everything else reset. A clean sub stays as it is, outside the table. Takes a moment:
/// not for the audio thread.
pub fn resample(patch: &Patch) -> Patch {
    resample_unless(patch, &|| false).unwrap_or_else(|| patch.clone())
}

/// The same, given up (None) soon after `stop` says so.
pub fn resample_unless(patch: &Patch, stop: &dyn Fn() -> bool) -> Option<Patch> {
    let mut source = patch.clone();
    source.sanitize();
    let keep_sub = source.values[SUB.at(0, sub::ON)] >= 0.5 && source.values[SUB.at(0, sub::ROUTE)] == CLEAN;
    // The table holds the sound as it is; the space around it, the split and the note's own
    // loudness curve belong to the new patch.
    let mut heard = source.clone();
    if keep_sub {
        heard.values[SUB.at(0, sub::ON)] = 0.0;
    }
    for i in [params::DELAY.at(0, 0), REVERB.at(0, 0), MASTER.at(0, master::SPLIT), MASTER.at(0, master::PUMP)] {
        heard.values[i] = 0.0;
    }
    heard.slots.retain(|s| s.target != "master_pump");
    open_envelope(&mut heard);

    let mut new = Patch::init();
    new.name = format!("{} resampled", source.name.trim_end_matches(" resampled"));
    new.category = source.category.clone();
    // How it is played and how the note opens and closes stay.
    for block in [&VOICE, &ENV] {
        for i in block.at(0, 0)..block.at(0, block.len()) {
            new.values[i] = source.values[i];
        }
    }
    new.values[VOICE.at(0, voice::DRIFT)] = 0.0;
    new.values[VOICE.at(0, voice::ROUTING)] = 0.0;
    for o in [master::VOLUME, master::SPLIT, master::SPLIT_FREQ, master::SUB_ONLY] {
        new.values[MASTER.at(0, o)] = source.values[MASTER.at(0, o)];
    }
    for i in SUB.at(0, 0)..SUB.at(0, SUB.len()) {
        new.values[i] = source.values[i];
    }
    new.values[SUB.at(0, sub::ON)] = f32::from(keep_sub);

    let (octave, pitch) = lowest(&heard);
    new.values[OSC.at(0, osc::OCTAVE)] = octave;
    new.values[OSC.at(0, osc::PITCH)] = pitch;
    let tune = source.values[VOICE.at(0, voice::TUNE)];
    let cycle = f64::from(hz(f32::from(KEY) + tune + 12.0 * octave + pitch));

    let [left, right] = play(&heard, stop)?;
    let skip = (SKIP * SAMPLE_RATE) as usize;
    let mono: Vec<f32> = left[skip..].iter().zip(&right[skip..]).map(|(l, r)| 0.5 * (l + r)).collect();
    let samples = from_audio(&mono, SAMPLE_RATE, Cycle::Hz(cycle));
    new.tables[0] = TableRef::User(Arc::new(UserTable { name: source.name.clone(), samples }));

    // Slowly through the table and back, so it moves at once.
    new.lfos[0] = Curve::triangle();
    new.set("lfo1_rate", 2.0);
    new = new.route(Source::Lfo1, "osc1_pos", 1.0);
    new.sanitize();
    // The new patch has the split again, and that changes the loudness: what it keeps from the
    // effects is not squashed by them.
    let split = MASTER.at(0, master::SPLIT);
    let goal = if source.values[split] >= 0.5 {
        heard.values[split] = source.values[split];
        play(&heard, stop)?
    } else {
        [left, right]
    };
    match_loudness(&mut new, rms(&goal), stop)?;
    Some(new)
}

/// Makes the loudness of a note steady, so that all of the sound can be heard.
fn open_envelope(patch: &mut Patch) {
    use params::env::*;
    for (o, v) in [(DELAY, 0.1), (ATTACK, 1.0), (SUSTAIN, 1.0)] {
        patch.values[ENV.at(0, o)] = v;
    }
}

fn play(patch: &Patch, stop: &dyn Fn() -> bool) -> Option<[Vec<f32>; 2]> {
    let seconds = SKIP + SECONDS;
    let beats = seconds * BPM / 60.0;
    render_unless(patch, SAMPLE_RATE, &[RenderNote { beat: 0.0, beats: beats + 1.0, key: KEY, velocity: 1.0 }], BPM, seconds, stop)
}

fn rms(sound: &[Vec<f32>; 2]) -> f32 {
    let sum: f64 = sound.iter().flatten().map(|x| f64::from(x * x)).sum();
    (sum / (sound[0].len() + sound[1].len()).max(1) as f64).sqrt() as f32
}

/// Octave and pitch of the deepest source heard: its cycle is the cycle of the sound.
fn lowest(patch: &Patch) -> (f32, f32) {
    let v = &patch.values;
    let mut all: Vec<(f32, f32)> = (0..OSCS)
        .filter(|&i| v[OSC.at(i, osc::ON)] >= 0.5 && v[OSC.at(i, osc::LEVEL)] > 0.0)
        .map(|i| (v[OSC.at(i, osc::OCTAVE)], v[OSC.at(i, osc::PITCH)]))
        .collect();
    if v[SUB.at(0, sub::ON)] >= 0.5 && v[SUB.at(0, sub::LEVEL)] > 0.0 {
        all.push((v[SUB.at(0, sub::OCTAVE)], 0.0));
    }
    all.into_iter().min_by(|a, b| (a.0 * 12.0 + a.1).total_cmp(&(b.0 * 12.0 + b.1))).unwrap_or((0.0, 0.0))
}

/// Sets Osc 1's level so the new patch, sub aside, is as loud as `goal`; what the knob cannot
/// give comes from the volume. None if `stop` said so.
fn match_loudness(patch: &mut Patch, goal: f32, stop: &dyn Fn() -> bool) -> Option<()> {
    let level = OSC.at(0, osc::LEVEL);
    let mut heard = patch.clone();
    heard.values[SUB.at(0, sub::ON)] = 0.0;
    // The goal was measured this way, too: a pluck is not to be made as loud as a held note.
    open_envelope(&mut heard);
    // The clip bends the way there, so go in a few steps.
    for _ in 0..3 {
        let now = rms(&play(&heard, stop)?);
        if goal < 1e-5 || now < 1e-5 {
            return Some(());
        }
        // The level knob is squared.
        heard.values[level] *= (goal / now).sqrt().clamp(0.1, 10.0);
        if heard.values[level] > 1.0 {
            let more = 40.0 * heard.values[level].log10();
            heard.values[level] = 1.0;
            let volume = MASTER.at(0, master::VOLUME);
            heard.values[volume] = (heard.values[volume] + more).min(12.0);
            // The sub is to stay where it was.
            let sub = SUB.at(0, sub::LEVEL);
            heard.values[sub] *= 10f32.powf(-more / 40.0);
        }
    }
    for i in [level, MASTER.at(0, master::VOLUME), SUB.at(0, sub::LEVEL)] {
        patch.values[i] = heard.values[i];
    }
    Some(())
}
