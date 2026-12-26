//! The desk, the tape and the wall of speakers.

use super::roots;
use crate::patch::{Grid, Patch};

pub fn all(take: usize) -> Vec<Patch> {
    let roots = |name: &str, category: &str, volumes: [f32; 2]| roots(take, name, category, volumes);
    vec![
        // All of it under your ribs, nothing in your ears.
        roots("Heavyweight", "Dub", [-7.1, -7.1])
            .pick("play_style", "Thumb")
            .pick("play_wheel", "Vibrato")
            .all(&[("hand_release", 120.0)])
            .all(&[("master_width", 0.0)])
            .all(&[("groove_feel", 12.0), ("groove_vary", 0.0)])
            .only("round", |p| {
                p.all(&[("hand_place", 0.5), ("hand_hard", 0.1), ("hand_dig", 1.0), ("pickup_tone", 0.2)])
                    .all(&[("desk_low", 1.5), ("desk_mid", 4.0), ("master_weight", 0.7), ("dub_lowpass", 600.0)])
            })
            .only("wood", |p| {
                p.all(&[("hand_mute", 0.15), ("amp_age", 0.4), ("tape_bump", 0.6)])
                    .pick("strings_kind", "Tapewound")
                    .pick("pickup_select", "Neck")
                    .all(&[("hand_place", 0.0), ("hand_hard", 0.1), ("hand_dig", 1.0)])
                    .all(&[("strings_bright", 0.1), ("strings_sustain", 0.55)])
                    .all(&[("pickup_tone", 0.0), ("pickup_height", 0.7)])
                    .unit("comp", &[("amount", 0.7), ("speed", 0.3)])
                    .unit("amp", &[("cab", 7.0), ("drive", 0.6), ("bass", 0.9), ("mid", 0.2)])
                    .unit("amp", &[("treble", 0.0), ("sag", 0.6), ("direct", 0.0), ("mic", 0.8)])
                    .all(&[("master_weight", 1.0), ("dub_lowpass", 480.0)])
            })
            .plays(
                0,
                "Eighteen inches",
                Grid::Sixteenth,
                "thumb:root*90=5.5 . . . . . thumb:root*78=1.7 . thumb:third*86=3.5 . . . . . . . |
                 . . thumb:fifth*84=1.7 . thumb:fourth*82=1.7 . thumb:third*82=1.7 . thumb:root*90=7 . . . . . . .",
            )
            .plays(
                1,
                "Move the wall",
                Grid::Sixteenth,
                ". . . . thumb:low_fifth*84=1.7 . thumb:low_seventh*84=1.7 . thumb:root*92=7 . . . . . . . |
                 . . . . . . thumb:root*82=1.7 . thumb:low_seventh*88=7 . . . . . . .",
            )
            .plays(
                2,
                "Landslide",
                Grid::Sixteenth,
                "slide:octave*88=3.5 . . . slide:fifth*88=3.5 . . . slide:third*88=3.5 . . . slide:root*92=3.5 . . .",
            )
            .plays(
                3,
                "Sleeping giant",
                Grid::Sixteenth,
                "thumb:root*92=9 . . . . . . . . . . . . . . . | . . . . . . . . . . . . . . . .",
            ),
        // The bass stays, its shadows walk around the yard. The wheel opens the tape.
        roots("Echo Chamber", "Dub", [-3.0, -3.0])
            .pick("play_wheel", "Dig")
            .all(&[("master_width", 0.6), ("groove_feel", 8.0), ("groove_vary", 0.0)])
            .only("round", |p| {
                p.all(&[("hand_hard", 0.3), ("hand_dig", 0.65), ("pickup_tone", 0.6), ("desk_mid_hz", 300.0)])
            })
            .only("wood", |p| {
                p.pick("pickup_select", "Split")
                    .all(&[("hand_place", 0.4), ("hand_hard", 0.55), ("hand_dig", 0.65)])
                    .all(&[("pickup_tone", 0.7), ("strings_bright", 0.35)])
                    .unit("amp", &[("drive", 0.63), ("bass", 0.6), ("mid", 0.6)])
                    .all(&[("master_weight", 0.45)])
            })
            .plays(
                0,
                "Yard at night",
                Grid::Sixteenth,
                "finger:root*88=1.6 . . . . . finger:fifth*82=1.6 . . . . . . . . . |
                 . . . . finger:low_seventh*82=1.6 . finger:root*88=2.6 . . . . . . . . .",
            )
            .plays(
                1,
                "Shadow boxing",
                Grid::Sixteenth,
                "stop:octave*86 . . . . . . . finger:root*88=3.4 . . . . . . . |
                 . . stop:seventh*84 . . . . . finger:fifth*86=1.6 . finger:root*88=3 . . . . .",
            )
            .plays(2, "All of it", Grid::Sixteenth, "drop:root*92=2 . . . . . . . . . drop:fifth*88=1.6 . . . . .")
            .plays(
                3,
                "Drip",
                Grid::Sixteenth,
                "stop:root*88 . . . . . . . . . . . . . . . | . . . . . . stop:octave*82 . . . . . . . . .",
            ),
        // The high-pass is in: thin and hollow, all springs and tape. Click Big Knob back to Off and the
        // floor comes back.
        roots("Big Knob", "Dub", [3.9, 3.9])
            .pick("play_wheel", "Tone")
            .pick("dub_highpass", "250 Hz")
            .all(&[("master_width", 0.8), ("groove_feel", 8.0)])
            .all(&[("groove_vary", 0.0), ("groove_ghosts", 0.8)])
            .only("round", |p| {
                p.all(&[("hand_place", 0.4), ("hand_hard", 0.4), ("pickup_tone", 0.8), ("desk_drive", 0.6)])
            })
            .only("wood", |p| {
                p.pick("pickup_select", "Split")
                    .all(&[("hand_place", 0.3), ("hand_hard", 0.55), ("hand_dig", 0.9), ("pickup_tone", 0.8)])
                    .all(&[("strings_bright", 0.5)])
                    .pick("strings_kind", "Nickel")
                    .unit("comp", &[("amount", 0.6), ("speed", 0.6)])
                    .unit("amp", &[("drive", 0.72), ("mid", 0.8), ("cab", 6.0), ("direct", 0.2)])
                    .all(&[("master_weight", 0.0)])
            })
            .plays(
                0,
                "Desk's turn",
                Grid::Sixteenth,
                "finger:root*88=1.6 . . . ghost*65 . finger:root*84=1.6 . . . . . finger:third*84=1.6 . . . |
                 . . finger:fifth*86=1.6 . . . . . drop:root*90=2 . . . . . . .",
            )
            .plays(
                1,
                "Hiss and thunder",
                Grid::Sixteenth,
                "ghost*70 . . ghost*55 . . finger:octave*88=1.6 . . . . . ghost*65 . . .",
            )
            .plays(
                2,
                "Collapse",
                Grid::Sixteenth,
                "drop:octave*90=1.6 . . drop:fifth*88=1.6 . . drop:third*88=1.6 . . . drop:root*92=2 . . . . .",
            )
            .plays(
                3,
                "Only air",
                Grid::Sixteenth,
                "ghost*75 . . . . . . . . . . . . . . . | . . . . . . . . stop:octave*88 . . . . . . .",
            ),
        // No frets, no hurry. Everything arrives from somewhere below.
        roots("Fretless Fog", "Dub", [-8.4, -8.4])
            .pick("play_style", "Slide")
            .all(&[("strings_fretless", 1.0)])
            .all(&[("play_slide", 230.0), ("play_legato", 2.0)])
            .all(&[("play_vibrato", 0.2), ("play_vib_rate", 4.4)])
            .all(&[("hand_release", 320.0)])
            .all(&[("master_width", 0.7)])
            .all(&[("groove_feel", 14.0), ("groove_vary", 0.0)])
            .only("round", |p| {
                p.pick("pickup_select", "Neck")
                    .all(&[("strings_action", 0.4), ("strings_sustain", 0.95), ("hand_hard", 0.3), ("hand_dig", 0.9)])
                    .all(&[("pickup_tone", 0.6)])
            })
            .only("wood", |p| {
                p.pick("strings_kind", "Nickel")
                    .pick("pickup_select", "Neck")
                    .all(&[("strings_action", 0.45), ("strings_bright", 0.35)])
                    .all(&[("strings_sustain", 0.9)])
                    .all(&[("hand_place", 0.08), ("hand_hard", 0.3)])
                    .all(&[("hand_dig", 0.95), ("pickup_tone", 0.7)])
                    .unit("comp", &[("amount", 0.7), ("speed", 0.9)])
                    .unit("amp", &[("model", 4.0), ("cab", 3.0), ("drive", 0.15), ("mid", 0.7), ("bass", 0.7)])
                    .unit("amp", &[("direct", 0.5)])
                    .all(&[("master_weight", 0.3)])
                    .all(&[("master_clip", 1.0)])
            })
            .plays(
                0,
                "Fog",
                Grid::Sixteenth,
                "slide:root*88=6.5 . . . . . . . . . slide:fifth*84=3.5 . . . . . |
                 . . . . slide:third*84=3.5 . . . slide:root*88=6.5 . . . . . . .",
            )
            .plays(
                1,
                "Lighthouse",
                Grid::Sixteenth,
                "slide:octave*72=5.5 . . . . . finger:seventh*66=1.7 . slide:fifth*72=6 . . . . . . . |
                 slide:fourth*74=5.5 . . . . . finger:third*68=1.7 . fall:root*80=5 . . . . . . .",
            )
            .plays(
                2,
                "Drift",
                Grid::Sixteenth,
                "slide:tenth*86=3.7 . . . slide:octave*84=3.7 . . . slide:fifth*84=3.7 . . . slide:above*84=3.5 . . .",
            )
            .plays(
                3,
                "Anchor chain",
                Grid::Sixteenth,
                "slide:root*88=12 . . . . . . . . . . . . . . . | . . . . . . . . . . . . . . . .",
            ),
        // A sine with a thumb on it. Small speakers will play nothing at all, and that is right.
        roots("Pressure Only", "Dub", [-3.6, -3.6])
            .pick("play_style", "Thumb")
            .pick("play_press", "Nothing")
            .all(&[("hand_release", 45.0)])
            .all(&[("play_noise", 0.0), ("play_touch", 0.0), ("play_velocity", 0.35)])
            .all(&[("master_width", 0.0), ("groove_vary", 0.0)])
            .only("round", |p| {
                p.all(&[("hand_hard", 0.0), ("strings_bright", 0.1), ("pickup_tone", 0.0), ("pickup_hum", 0.0)])
                    .all(&[("comp_amount", 0.9), ("desk_low", 0.0), ("desk_mid", 0.0), ("dub_lowpass", 160.0)])
                    .all(&[("master_weight", 0.8)])
            })
            .only("wood", |p| {
                p.all(&[("hand_mute", 0.15)])
                    .with("tape_on", 0.0)
                    .pick("pickup_select", "Hollow body")
                    .pick("strings_kind", "Tapewound")
                    .all(&[("hand_place", 0.0), ("hand_hard", 0.0), ("hand_dig", 0.7)])
                    .all(&[("strings_bright", 0.0), ("strings_sustain", 0.8)])
                    .all(&[("pickup_tone", 0.0), ("pickup_hum", 0.0)])
                    .unit("comp", &[("amount", 1.0), ("speed", 1.0)])
                    .all(&[("amp_on", 0.0), ("amp_cab", 0.0), ("dub_lowpass", 120.0), ("master_weight", 1.0)])
                    .all(&[("master_clip", 0.0)])
            })
            .plays(
                0,
                "Test the lows",
                Grid::Sixteenth,
                "thumb:root*88=3.5 . . . . . thumb:root*84=1.6 . . . thumb:root*86=3.5 . . . . . |
                 . . . . thumb:low_seventh*88=3.5 . . . thumb:root*88=5.5 . . . . . . .",
            )
            .plays(1, "Two tones", Grid::Sixteenth, "thumb:root*88=7.5 . . . . . . . thumb:low_seventh*88=7.5 . . . . . . .")
            .plays(
                2,
                "Pulse",
                Grid::Sixteenth,
                "thumb:root*88=1.5 . thumb:root*82=1.5 . thumb:root*88=1.5 . thumb:root*82=1.5 .
                 thumb:third*88=1.5 . thumb:third*82=1.5 . thumb:above*88=1.5 . thumb:above*82=1.5 .",
            )
            .plays(3, "Earthquake", Grid::Sixteenth, "slide:root*92=15.5 . . . . . . . . . . . . . . ."),
        // Round wound, squeezed flat, hard at the front: made to stay put under chopped drums.
        roots("Ragga Plate", "Dub", [-6.6, -6.6])
            .pick("play_wheel", "Tone")
            .pick("play_press", "Dig")
            .all(&[("hand_release", 20.0)])
            .all(&[("play_human", 0.1)])
            .all(&[("master_width", 0.1)])
            .all(&[("groove_vary", 0.0), ("groove_ghosts", 0.7)])
            .only("round", |p| {
                p.pick("strings_kind", "Nickel")
                    .all(&[("hand_place", 0.4), ("hand_hard", 0.45), ("hand_dig", 0.85), ("pickup_tone", 0.8)])
                    .all(&[("comp_amount", 0.9), ("comp_speed", 0.6), ("desk_drive", 0.6), ("master_weight", 0.5)])
            })
            .only("wood", |p| {
                p.pick("strings_kind", "Steel")
                    .pick("pickup_select", "Neck")
                    .all(&[("hand_place", 0.3), ("hand_hard", 0.65), ("hand_dig", 0.85)])
                    .all(&[("strings_bright", 0.5), ("pickup_tone", 1.0)])
                    .unit("comp", &[("amount", 1.0), ("speed", 0.75)])
                    .unit("amp", &[("model", 4.0), ("cab", 6.0), ("drive", 0.7), ("bass", 0.7)])
                    .unit("amp", &[("mid", 0.4), ("treble", 0.8), ("direct", 0.4)])
                    .all(&[("master_weight", 0.9), ("master_clip", 0.5)])
            })
            .plays(
                0,
                "Plate one",
                Grid::Sixteenth,
                "finger:root*90=2.5 . . finger:root*84=0.8 . . finger:root*88=1.5 .
                 finger:third*86=2.5 . . . finger:root*84=1.5 . . . |
                 finger:low_seventh*90=2.5 . . finger:low_seventh*84=0.8 . .
                 finger:low_seventh*88=1.5 . finger:root*88=4.5 . . . . . ghost*60 .",
            )
            .plays(
                1,
                "Haul and pull up",
                Grid::Sixteenth,
                "finger:root*90=0.8 . finger:root*84=0.8 . . finger:root*88=0.8 . .
                 finger:fifth*88=1.5 . finger:fourth*86=1.5 . fall:third*90=3.4 . . .",
            )
            .plays(
                2,
                "Face-off",
                Grid::Sixteenth,
                "finger:octave*90=0.8 finger:root*82=0.8 . finger:octave*88=0.8 finger:root*82=0.8 . finger:seventh*88=0.8
                 finger:root*82=0.8 . finger:fifth*88=0.8 finger:root*82=0.8 . finger:third*88=0.8 . finger:below*86=0.8 .",
            )
            .plays(
                3,
                "Hold the plate",
                Grid::Sixteenth,
                "finger:root*90=6 . . . . . . . . . . . . . . . |
                 . . . . . . . . finger:low_fifth*88=3 . . . finger:low_seventh*88=3 . . .",
            ),
    ]
}
