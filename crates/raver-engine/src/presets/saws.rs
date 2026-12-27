//! Saws, one beside the other: leads, pads and plucks.

use super::phrases::{LEAD, PAD, PLUCK, SLIDES};
use super::{new, Preset};
use crate::patch::Patch;

fn saws(name: &str, copies: usize, detune: f32) -> Patch {
    new(name).osc(1, "Saw", 0.8, 0).osc(2, "Saw", 0.55, 1).unison(copies, detune, 0.8).lfo(2, "Sine", 5.6).wheel_vibrato(2)
}

pub fn all() -> Vec<Preset> {
    vec![
        saws("Detuned Lead", 7, 21.0)
            .osc(3, "Saw", 0.45, -1)
            .filter("Ladder 24", 9500.0, 0.1, 0.25, 0.0)
            .env(1, 1.0, 500.0, 0.8, 220.0)
            .plays(LEAD),
        saws("Wide Pad", 7, 14.0)
            .filter("Ladder 24", 1500.0, 0.08, 0.1, 1.6)
            .env(2, 1400.0, 3000.0, 0.6, 1500.0)
            .env(1, 380.0, 300.0, 1.0, 1300.0)
            .ensemble("Slow", 0.5, 0.4)
            .plays(PAD),
        saws("Saw Pluck", 3, 9.0)
            .filter("Ladder 24", 480.0, 0.32, 0.25, 4.4)
            .env(2, 0.5, 210.0, 0.0, 180.0)
            .env(1, 0.5, 520.0, 0.0, 240.0)
            .with("filter_vel", 0.3)
            .plays(PLUCK),
        saws("Trance Saws", 9, 32.0)
            .osc(3, "Saw", 0.4, -1)
            .filter("Low 12", 11_000.0, 0.05, 0.0, 0.0)
            .env(1, 1.0, 380.0, 0.65, 300.0)
            .plays(LEAD),
        saws("Sync Lead", 2, 6.0)
            .osc(1, "Saw", 0.25, 0)
            .osc(2, "Saw", 0.85, 1)
            .with("sync", 1.0)
            .bends("Free env", "Osc 2 pitch", 20.0)
            .env(3, 1.0, 650.0, 0.15, 300.0)
            .filter("Ladder 24", 9000.0, 0.1, 0.4, 0.0)
            .mono("Legato", 60.0)
            .with("glide_tied", 1.0)
            .env(1, 1.0, 300.0, 0.9, 140.0)
            .plays(LEAD),
        saws("Lonely Saw", 1, 0.0)
            .osc(2, "Saw", 0.5, 0)
            .tuned(2, 0.0, -7.0)
            .mono("Legato", 85.0)
            .filter("Ladder 24", 1900.0, 0.3, 0.4, 1.6)
            .env(2, 10.0, 900.0, 0.4, 250.0)
            .env(1, 3.0, 300.0, 1.0, 180.0)
            .ensemble("Slow", 0.4, 0.4)
            .plays(SLIDES),
        saws("Chopped Saws", 5, 16.0)
            .synced(1, "Square", "1/8", "Song")
            .route("LFO 1", "Volume", 0.5)
            .with("volume", 0.0)
            .filter("Ladder 24", 3800.0, 0.2, 0.3, 0.0)
            .route("LFO 1", "Cutoff", 0.12)
            .env(1, 2.0, 300.0, 1.0, 250.0)
            .plays(PAD),
        saws("Opening Pad", 5, 12.0)
            .osc(3, "Pulse", 0.4, 0)
            .lfo(1, "Sine", 0.31)
            .pick("lfo1_mode", "Free")
            .route("LFO 1", "Osc 3 width", 0.35)
            .filter("Ladder 24", 260.0, 0.42, 0.15, 4.6)
            .env(2, 2600.0, 4000.0, 0.3, 1800.0)
            .env(1, 220.0, 300.0, 1.0, 1700.0)
            .plays(PAD),
        saws("Fifth Lead", 3, 11.0)
            .chord("Fifth")
            .osc(3, "Pulse", 0.4, 0)
            .width(3, 0.3)
            .filter("Ladder 24", 5200.0, 0.2, 0.5, 1.0)
            .env(2, 1.0, 400.0, 0.2, 200.0)
            .dist("Tube", 10.0, 0.0)
            .together()
            .env(1, 1.0, 300.0, 0.85, 160.0)
            .plays(LEAD),
    ]
}
