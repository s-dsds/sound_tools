//! Screeches, sirens, alarms and shots: anything that is one long effect.

use super::phrases::{LEAD, SCREECH, SHOTS, SIREN};
use super::{new, Preset};
use crate::patch::Patch;

fn siren(name: &str, wave: &str) -> Patch {
    new(name).osc(1, wave, 0.8, 0).filter("Low 12", 3800.0, 0.2, 0.2, 0.0).mono("Legato", 40.0).env(1, 6.0, 300.0, 1.0, 220.0)
}

pub fn all() -> Vec<Preset> {
    vec![
        new("Screech")
            .osc(1, "Saw", 0.8, 0)
            .osc(2, "Pulse", 0.6, 1)
            .tuned(2, 0.0, 14.0)
            .mono("Legato", 55.0)
            .filter("Ladder 24", 900.0, 0.9, 0.7, 2.6)
            .env(2, 40.0, 420.0, 0.45, 160.0)
            .lfo(1, "Triangle", 6.4)
            .route("LFO 1", "Cutoff", 0.06)
            .bends("LFO 1", "Pitch", 0.25)
            .dist("Hard clip", 24.0, 0.1)
            .env(1, 2.0, 300.0, 1.0, 90.0)
            .plays(SCREECH),
        new("Torn Screech")
            .osc(1, "Saw", 0.3, 0)
            .osc(2, "Saw", 0.9, 1)
            .with("sync", 1.0)
            .bends("Free env", "Osc 2 pitch", 26.0)
            .env(3, 30.0, 380.0, 0.4, 200.0)
            .mono("Legato", 70.0)
            .path(-3.0, 60.0, 0.0, 60.0, 0.4)
            .filter("High 12", 700.0, 0.3, 0.3, 0.0)
            .dist("Fold", 12.0, -0.1)
            .env(1, 2.0, 300.0, 1.0, 90.0)
            .plays(SCREECH),
        new("Ringing Shriek")
            .osc(1, "Pulse", 0.0, 0)
            .osc(2, "Saw", 0.0, 1)
            .tuned(2, 6.0, 0.0)
            .with("ring", 0.9)
            .path(9.0, 90.0, 0.0, 60.0, 0.3)
            .mono("Legato", 40.0)
            .lfo(1, "Sine", 7.5)
            .bends("LFO 1", "Osc 2 pitch", 0.7)
            .filter("Band 12", 2400.0, 0.4, 0.5, 0.6)
            .dist("Hard clip", 16.0, 0.0)
            .env(1, 2.0, 300.0, 0.9, 120.0)
            .plays(SCREECH),
        siren("Rave Siren", "Saw")
            .osc(2, "Pulse", 0.4, 0)
            .tuned(2, 0.0, 8.0)
            .lfo(1, "Triangle", 0.55)
            .bends("LFO 1", "Pitch", 9.0)
            .filter("Ladder 24", 3600.0, 0.45, 0.4, 0.0)
            .ensemble("Slow", 0.5, 0.45)
            .fall(-24.0, 500.0)
            .env(1, 20.0, 300.0, 1.0, 520.0)
            .plays(SIREN),
        siren("Dub Siren", "Pulse").lfo(1, "Square", 3.4).bends("LFO 1", "Pitch", 4.0).lfo(2, "Triangle", 0.16).route("LFO 2", "LFO 1 speed", 0.3).plays(SIREN),
        siren("Rising Dub Siren", "Triangle").lfo(1, "Rise", 2.2).bends("LFO 1", "Pitch", 9.0).dist("Tube", 10.0, 0.0).plays(SIREN),
        siren("Air Raid", "Saw")
            .osc(2, "Saw", 0.7, 0)
            .tuned(2, 3.0, 0.0)
            .path(-30.0, 1500.0, 0.0, 60.0, 0.35)
            .fall(-34.0, 1900.0)
            .env(1, 260.0, 300.0, 1.0, 1700.0)
            .filter("Band 12", 1300.0, 0.2, 0.5, 0.0)
            .dist("Tube", 12.0, 0.0)
            .plays(SIREN),
        siren("Two-Tone Alarm", "Pulse")
            .width(1, 0.25)
            .synced(1, "Square", "1/2", "Note")
            .bends("LFO 1", "Pitch", 2.5)
            .filter("Ladder 24", 5000.0, 0.2, 0.3, 0.0)
            .plays(SIREN),
        new("Laser Shot")
            .osc(1, "Saw", 0.8, 0)
            .path(48.0, 150.0, 0.0, 60.0, 0.6)
            .filter("Ladder 24", 1400.0, 0.7, 0.4, 3.0)
            .env(2, 0.5, 200.0, 0.0, 100.0)
            .env(1, 0.5, 280.0, 0.0, 120.0)
            .plays(SHOTS),
        new("Computer Talk")
            .osc(1, "Pulse", 0.8, 0)
            .osc(2, "Saw", 0.5, 1)
            .with("sync", 1.0)
            .synced(1, "Steps", "1/16", "Note")
            .bends("LFO 1", "Pitch", 14.0)
            .bends("LFO 1", "Osc 2 pitch", 12.0)
            .filter("Ladder 24", 2600.0, 0.6, 0.4, 0.0)
            .env(1, 1.0, 300.0, 1.0, 90.0)
            .plays(SIREN),
        new("Whistle Lead")
            .osc(1, "Sine", 0.8, 1)
            .osc(2, "Triangle", 0.2, 2)
            .osc(3, "Noise", 0.05, 0)
            .width(3, 0.5)
            .mono("Legato", 70.0)
            .path(-1.5, 60.0, 0.0, 60.0, 0.4)
            .lfo(1, "Sine", 5.8)
            .set(&[("lfo1_fade", 260.0)])
            .bends("LFO 1", "Pitch", 0.3)
            .pick("filter", "Off")
            .env(1, 14.0, 300.0, 1.0, 120.0)
            .plays(LEAD),
    ]
}
