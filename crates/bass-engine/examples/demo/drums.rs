//! The drummer of the demo tracks: the drum synth played from patterns written as text.

use crate::loudness::Sound;
use crate::RATE;
use drum_synth::{factory_sounds, kits, render, Hit, Sound as Drum};

/// A drum of the track: its sound, how loud, and where from left (-1) to right.
pub struct Pad {
    pub sound: Drum,
    pub gain: f32,
    pub pan: f32,
    /// Choked after this many beats, as a foot closes a hat.
    pub ring: f64,
}

impl Pad {
    pub fn choked(self, ring: f64) -> Pad {
        Pad { ring, ..self }
    }
}

/// A sound of the drum machine these tracks were made with, or of the factory list, by name.
pub fn pad(name: &str, gain: f32, pan: f32, tweaks: &[(&str, f32)]) -> Pad {
    let kit = kits().iter().filter(|k| k.name == "Synthetic").flat_map(|k| k.sounds);
    let sound = kit.chain(factory_sounds()).find(|s| s.0 == name).unwrap_or_else(|| panic!("no drum {name}")).1;
    Pad { sound: tweaks.iter().fold(sound, |s, &(key, v)| s.with(key, v)), gain, pan, ring: 16.0 }
}

/// Hits from a bar of sixteenths repeated over `bars`: X hard, x normal, o soft, . a ghost note,
/// - nothing. Returns (beat, velocity).
pub fn bars(pattern: &str, bars: std::ops::Range<usize>) -> Vec<(f64, f32)> {
    let steps: Vec<char> = pattern.chars().filter(|c| *c != ' ').collect();
    assert_eq!(steps.len() % 16, 0, "{pattern}");
    let start = bars.start * 16;
    (start..bars.end * 16)
        .filter_map(|i| {
            let velocity = match steps[(i - start) % steps.len()] {
                'X' => 1.0,
                'x' => 0.8,
                'o' => 0.55,
                '.' => 0.3,
                _ => return None,
            };
            Some((i as f64 / 4.0, velocity))
        })
        .collect()
}

/// Adds the hits of one drum to `out`. Every hit differs a little; a new one cuts the one before.
pub fn play(out: &mut Sound, pad: &Pad, hits: &[(f64, f32)], bpm: f64) {
    let frame = |beat: f64| (beat * 60.0 / bpm * RATE) as usize;
    let (gl, gr) = ((1.0 - pad.pan).min(1.0) * pad.gain, (1.0 + pad.pan).min(1.0) * pad.gain);
    for (i, &(beat, velocity)) in hits.iter().enumerate() {
        let at = frame(beat);
        let cut = hits.get(i + 1).map_or(usize::MAX, |n| frame(n.0) - at).min(frame(pad.ring));
        let hit = Hit { velocity, vary: 0.25, seed: i as u32 * 7919 + 13, tune: 0.0 };
        let (l, r) = render(&pad.sound, hit, RATE, 4.0);
        let room = out[0].len().saturating_sub(at);
        for k in 0..l.len().min(room) {
            let fade = if k < cut { 1.0 } else { 1.0 - (k - cut) as f32 / 1200.0 };
            if fade <= 0.0 {
                break;
            }
            out[0][at + k] += l[k] * gl * fade;
            out[1][at + k] += r[k] * gr * fade;
        }
    }
}
