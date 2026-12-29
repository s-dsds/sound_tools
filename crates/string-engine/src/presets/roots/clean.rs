//! A bass straight into the desk: new strings, no amp, no tape, no hum. Fingers, a pick, and the hand that slaps.

use super::roots;
use crate::patch::{Grid, Patch};

/// The instrument on a cable, a squeeze and a channel that adds nothing.
fn clean(take: usize, name: &str, volumes: [f32; 2]) -> Patch {
    roots(take, name, "Clean", volumes)
        .all(&[("amp_on", 0.0), ("amp_cab", 0.0), ("amp_direct", 0.0), ("tape_on", 0.0), ("pickup_hum", 0.0), ("play_noise", 0.25)])
        .all(&[("strings_sympathy", 0.0), ("strings_drift", 0.03), ("hand_mute", 0.0), ("master_weight", 0.0), ("master_clip", 0.0)])
        .all(&[("play_human", 0.3), ("groove_ghosts", 0.45), ("groove_vary", 0.08), ("groove_feel", 0.0)])
        .unit("desk", &[("voice", 0.0), ("drive", 0.0), ("low", 0.0), ("mid", 0.0), ("high", 0.0)])
        // The other bass has worn its strings and its tone knob in a little.
        .all(&[("pickup_cable", 1.0), ("hand_hard", 0.55)])
        .only("wood", |p| p.with("pickup_cable", 0.8))
}

/// Under the thumb, close over the frets.
fn slapped(take: usize, name: &str, volumes: [f32; 2]) -> Patch {
    clean(take, name, volumes)
        .pick("play_hand", "Slap")
        .pick("strings_kind", "Steel")
        .pick("pickup_select", "Neck + Bridge")
        .all(&[("strings_bright", 0.95), ("strings_sustain", 0.6), ("strings_action", 0.4), ("hand_place", 0.35), ("hand_dig", 0.45)])
        .all(&[("hand_length", 130.0), ("hand_release", 55.0), ("play_velocity", 0.35)])
}

pub fn all(take: usize) -> Vec<Patch> {
    let clean = |name: &str, volumes: [f32; 2]| clean(take, name, volumes);
    let slapped = |name: &str, volumes: [f32; 2]| slapped(take, name, volumes);
    vec![
        // The thumb on one and three, pops on the way up between them.
        slapped("Slap and Pop", [-4.7, -4.6])
            .with("pickup_tone", 1.0)
            .with("strings_action", 0.42)
            .unit("comp", &[("amount", 0.15), ("speed", 0.75)])
            .unit("desk", &[("low", -4.0), ("mid_hz", 2200.0), ("mid", 8.0), ("high", 4.0)])
            .plays(
                0,
                "Thumb and hook",
                Grid::Sixteenth,
                "finger*88=1.6 . ghost*50 stop:octave*84 | . finger*78=0.9 ghost*50 stop:octave*82 |
                 finger:low_seventh*84=1.6 . ghost*50 stop:seventh*82 | . finger:root*80=0.9 stop:octave*86 .",
            )
            .plays(
                1,
                "Bucket line",
                Grid::Sixteenth,
                "finger*90=1.8 . . ghost*52 | stop:octave*86 . finger*78=0.8 ghost*48 |
                 . finger*80=0.8 stop:octave*82 . | hammer:fifth*82=1.6 . stop:seventh*84 .",
            )
            .plays(2, "Eighths", Grid::Eighth, "finger*88=0.8 stop:octave*82 finger*82=0.8 stop:octave*84 | finger*86=0.8 stop:octave*82 finger:low_seventh*82=0.8 stop:seventh*84")
            .plays(3, "Two hands", Grid::Sixteenth, "octave*88=1.6 . ghost*50 ghost*46 | finger*84=0.8 ghost*48 stop:fifth*82 . | octave*84=1.6 . . ghost*48 | stop:seventh*84 . stop:octave*86 ."),
        // The same hand, late: softer thumbs, longer notes, less of an edge.
        slapped("Evening Slap", [-3.7, -3.7])
            .all(&[("pickup_tone", 0.8), ("strings_bright", 0.8), ("hand_dig", 0.35), ("strings_action", 0.42), ("hand_length", 170.0)])
            .all(&[("strings_sustain", 0.75), ("hand_release", 80.0)])
            .unit("comp", &[("amount", 0.15), ("speed", 0.6)])
            .unit("desk", &[("low", -1.5), ("mid_hz", 2500.0), ("mid", 5.0), ("high", 1.0)])
            .plays(
                0,
                "Coast road",
                Grid::Sixteenth,
                "finger*86=2.6 . . stop:octave*76 | . . finger:fifth*78=1.6 . | finger*84=1.6 . ghost*46 stop:octave*78 | . finger:low_seventh*78=0.9 finger*80=1.6 .",
            )
            .plays(1, "Lift", Grid::Eighth, "finger*86=1.6 . stop:octave*78 finger:fifth*76=0.9 | finger*84=0.9 stop:octave*78 finger:sixth*78=0.9 stop:octave*76")
            .plays(2, "Slow pops", Grid::Eighth, "finger*86=2.6 . . stop:octave*78 | . finger:fifth*80=1.6 . stop:seventh*78"),
        // Two fingers over the split coil, a little nearer to the bridge. Every sixteenth is said.
        clean("Funk Fingers", [-3.5, -3.5])
            .pick("strings_kind", "Nickel")
            .pick("pickup_select", "Split")
            .all(&[("strings_bright", 0.75), ("hand_place", 0.55), ("hand_hard", 0.6), ("pickup_tone", 0.85), ("hand_dig", 0.5)])
            .all(&[("strings_action", 0.2), ("strings_sustain", 0.5), ("hand_release", 50.0), ("hand_length", 110.0)])
            .unit("comp", &[("amount", 0.15), ("speed", 0.7)])
            .plays(
                0,
                "On the one",
                Grid::Sixteenth,
                "finger*94=1.7 . ghost*50 finger*76=0.8 | . finger:octave*82=0.8 ghost*48 finger:seventh*78=0.8 |
                 . ghost*50 finger:fifth*80=0.8 finger:seventh*82=0.8 | . finger:low_seventh*82=0.8 ghost*46 finger*78=0.8",
            )
            .plays(
                1,
                "Sixteenths",
                Grid::Sixteenth,
                "finger*90=0.8 finger*72=0.8 ghost*48 finger*78=0.8 | finger:octave*84=0.8 ghost*46 finger*76=0.8 finger*72=0.8 |
                 finger*86=0.8 ghost*48 finger:third*78=0.8 finger:fourth*80=0.8 | finger:fifth*84=0.8 ghost*46 finger:low_seventh*80=0.8 .",
            )
            .plays(2, "Holes", Grid::Sixteenth, "finger*92=1.6 . . . | . . . finger:low_seventh*80=0.8 | finger*88=0.8 . finger*78=0.8 . | . . finger:octave*82=0.8 ."),
        // The palm down and every sixteenth there: more drum than note.
        clean("Sixteenth Mutes", [-1.2, -0.6])
            .pick("strings_kind", "Nickel")
            .pick("pickup_select", "Split")
            .all(&[("strings_bright", 0.7), ("hand_mute", 0.35), ("hand_place", 0.6), ("hand_hard", 0.6), ("pickup_tone", 0.9)])
            .all(&[("hand_dig", 0.55), ("strings_action", 0.2), ("hand_release", 40.0), ("hand_length", 80.0)])
            .unit("comp", &[("amount", 0.15), ("speed", 0.75)])
            .plays(
                0,
                "Engine",
                Grid::Sixteenth,
                "finger*90=0.8 finger*72=0.8 finger*76=0.8 finger*72=0.8 | finger*86=0.8 finger*70=0.8 finger:octave*80=0.8 finger*72=0.8 |
                 finger*88=0.8 finger*72=0.8 finger*76=0.8 finger*72=0.8 | finger:low_seventh*84=0.8 finger:low_seventh*72=0.8 finger:seventh*80=0.8 finger*74=0.8",
            )
            .plays(1, "Gallop", Grid::Sixteenth, "finger*90=0.8 . finger*74=0.8 finger*78=0.8 | finger*86=0.8 . finger*74=0.8 finger*78=0.8")
            .plays(2, "Eighths", Grid::Eighth, "finger*88=0.7 finger*78=0.7 finger*84=0.7 finger*78=0.7 | finger*88=0.7 finger*78=0.7 finger:fifth*82=0.7 finger:low_seventh*80=0.7"),
        // Round wire on the bridge pickup, every note as long as it is written, slides between the far ones.
        clean("City Fingers", [-2.7, -2.7])
            .pick("strings_kind", "Steel")
            .pick("pickup_select", "Bridge")
            .pick("play_legato", "By interval")
            .all(&[("strings_bright", 0.8), ("strings_sustain", 0.8), ("hand_place", 0.5), ("hand_hard", 0.5), ("pickup_tone", 0.8)])
            .all(&[("hand_dig", 0.4), ("strings_action", 0.12), ("hand_release", 90.0), ("play_slide", 70.0)])
            .unit("comp", &[("amount", 0.15), ("speed", 0.7)])
            .unit("desk", &[("low", 2.5)])
            .plays(
                0,
                "Boulevard",
                Grid::Sixteenth,
                "finger*88=2.8 . . finger*76=0.9 | . finger:fifth*80=1.8 . finger:octave*82=1.8 | . finger:seventh*80=0.9 finger:fifth*80=1.8 . | finger:third*80=1.8 . finger:fifth*78=0.9 slide:octave*80=0.9",
            )
            .plays(1, "Window seat", Grid::Eighth, "finger*86=2.8 . . finger:fifth*80=0.9 | finger:octave*82=1.8 . finger:seventh*80=0.9 finger:fifth*80=0.9")
            .plays(2, "Climbing", Grid::Eighth, "finger*86=0.9 finger*78=0.9 finger:third*82=0.9 finger:fourth*82=0.9 | finger:fifth*84=1.8 . slide:octave*84=1.8 ."),
        // A hard pick close to the bridge with the edge of the hand behind it.
        clean("Pick and Palm", [-1.4, -1.0])
            .pick("play_pick", "Plastic")
            .pick("play_style", "Pick")
            .pick("strings_kind", "Nickel")
            .pick("pickup_select", "Split")
            .all(&[("strings_bright", 0.9), ("hand_mute", 0.26), ("hand_place", 0.4), ("hand_hard", 0.8), ("pickup_tone", 0.85)])
            .all(&[("hand_dig", 0.5), ("strings_action", 0.15), ("hand_release", 50.0), ("play_noise", 0.1)])
            .unit("comp", &[("amount", 0.15), ("speed", 0.7)])
            .plays(0, "Eighths", Grid::Eighth, "pick*90=0.9 pick*78=0.9 pick*84=0.9 pick*78=0.9 | pick*88=0.9 pick*78=0.9 pick:fifth*82=0.9 pick:low_seventh*80=0.9")
            .plays(
                1,
                "Shuttle",
                Grid::Sixteenth,
                "pick*90=0.8 . pick*76=0.8 pick*72=0.8 | pick:octave*82=0.8 . pick*76=0.8 . | pick*86=0.8 . pick*76=0.8 pick*72=0.8 | pick:seventh*82=0.8 . pick:fifth*80=0.8 .",
            )
            .plays(2, "Quarters", Grid::Eighth, "pick*90=1.6 . pick:third*82=1.6 . | pick:fifth*84=1.6 . pick:sixth*82=1.6 ."),
        // Walking at a run: each note is let go before the next, so they do not run into each other.
        clean("Ska Runner", [-3.3, -3.3])
            .pick("strings_kind", "Nickel")
            .pick("pickup_select", "Split")
            .all(&[("strings_bright", 0.55), ("strings_sustain", 0.4), ("hand_place", 0.45), ("hand_hard", 0.45), ("pickup_tone", 0.75)])
            .all(&[("hand_dig", 0.5), ("strings_action", 0.15), ("hand_release", 60.0), ("hand_length", 110.0)])
            .unit("comp", &[("amount", 0.15), ("speed", 0.55)])
            .plays(
                0,
                "Up the stairs",
                Grid::Eighth,
                "finger*88=0.9 finger*78=0.9 finger:third*82=0.9 finger:third*76=0.9 | finger:fifth*84=0.9 finger:fifth*76=0.9 finger:sixth*82=0.9 finger:fifth*78=0.9",
            )
            .plays(1, "Quarters", Grid::Eighth, "finger*88=1.6 . finger:third*82=1.6 . | finger:fifth*84=1.6 . finger:sixth*82=1.6 .")
            .plays(2, "Round trip", Grid::Eighth, "finger*88=0.9 finger:third*80=0.9 finger:fifth*82=0.9 finger:sixth*80=0.9 | finger:octave*86=0.9 finger:sixth*80=0.9 finger:fifth*82=0.9 finger:third*78=0.9"),
    ]
}
