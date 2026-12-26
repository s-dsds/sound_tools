//! Under a break, and in the bar where people go after it.

use super::upright;
use crate::patch::{Grid, Patch};

pub fn all(take: usize) -> Vec<Patch> {
    let upright = |name: &str, category: &str, volumes: [f32; 3]| upright(take, name, category, volumes);
    vec![
        // Close, squeezed, and heavier than wood should be; gone when the finger is. 160 to 172 bpm.
        upright("Basement Jungle", "Drum & Bass", [-6.9, -6.9, -6.9])
            .pick("play_wheel", "Tone")
            .all(&[("hand_place", 0.28), ("hand_hard", 0.4), ("hand_dig", 0.7), ("hand_release", 35.0)])
            .all(&[("strings_action", 0.42)])
            .all(&[("strings_sustain", 0.55), ("strings_sympathy", 0.0)])
            .all(&[("play_slide", 70.0), ("play_human", 0.2)])
            .all(&[("body_distance", 0.0), ("body_size", 0.9)])
            .all(&[("body_wood", 0.2)])
            .unit("comp", &[("speed", 0.75)])
            .all(&[("master_weight", 1.0), ("master_clip", 0.3), ("master_width", 0.1), ("dub_lowpass", 2600.0)])
            .all(&[("groove_vary", 0.05), ("groove_ghosts", 0.55)])
            .only("pickup", |p| {
                p.all(&[("strings_bright", 0.55), ("body_blend", 0.3), ("comp_amount", 0.85)])
            })
            .only("open", |p| {
                p.all(&[("amp_direct", 0.5)])
                    .all(&[("strings_bright", 0.4)])
                    .all(&[("body_blend", 0.8)])
                    .all(&[("comp_amount", 0.45)])
            })
            .plays(
                0,
                "Cellar door",
                Grid::Sixteenth,
                "finger:root*92=2.6 . . finger:root*80=1.6 . . finger:fifth*84=2.6 . . .
                 finger:low_seventh*82=1.6 . . . finger:root*82=0.9 . |
                 finger:root*92=5 . . . . . . . . . slide:octave*88=2.6 . . finger:seventh*82=1.6 . .",
            )
            .plays(
                1,
                "Pull up",
                Grid::Sixteenth,
                "finger:root*92=1.5 . . . finger:root*84=1.5 . . . . .
                 finger:root*82=0.8 finger:low_seventh*82=1.6 . . finger:root*88=1.6 . |
                 . . . . fall:fifth*90=5.6 . . . . . . . finger:fourth*82=1.5 . finger:third*80=1.5 .",
            )
            .plays(
                2,
                "Rinse",
                Grid::Sixteenth,
                "finger:root*92=0.9 finger:root*78=0.9 . finger:octave*86=0.9 . finger:root*84=0.9
                 finger:seventh*84=0.9 . finger:root*84=0.9 finger:fifth*84=0.9 .
                 finger:root*82=0.9 finger:fourth*84=0.9 . finger:third*82=0.9 finger:below*80=0.9",
            )
            .plays(
                3,
                "Anchor",
                Grid::Sixteenth,
                "finger:root*92=7 . . . . . . . . . . . . . . . |
                 . . . . . . finger:root*86=3.6 . . . . . finger:low_seventh*84=3.4 . . .",
            ),
        // Long notes that sing over a rolling break; pressure rocks the hand. 170 to 176 bpm.
        upright("Silk Roller", "Drum & Bass", [-6.9, -6.9, -6.9])
            .with("master_clip", 0.3)
            .pick("bass_chord", "m9")
            .all(&[("hand_place", 0.36), ("hand_hard", 0.55), ("hand_dig", 0.6)])
            .all(&[("hand_release", 160.0), ("strings_sustain", 0.95)])
            .all(&[("play_slide", 120.0), ("play_neck", 2.0), ("strings_action", 0.35)])
            .all(&[("body_air", 0.7), ("body_distance", 0.1)])
            .all(&[("master_width", 0.75)])
            .unit("comp", &[("speed", 0.55)])
            .all(&[("master_weight", 0.45)])
            .all(&[("groove_vary", 0.1), ("groove_ghosts", 0.4)])
            .only("pickup", |p| {
                p.all(&[("strings_bright", 0.8), ("body_blend", 0.5), ("comp_amount", 0.55)])
            })
            .only("open", |p| {
                p.all(&[("amp_direct", 0.6)])
                    .all(&[("strings_bright", 0.5)])
                    .all(&[("body_blend", 0.7)])
                    .all(&[("comp_amount", 0.35)])
            })
            .plays(
                0,
                "Silk",
                Grid::Sixteenth,
                "finger:root*86=5.7 . . . . . finger:octave*76=1.7 . finger:seventh*80=3.6 . . . finger:fifth*78=3.6 . . . |
                 finger:fourth*84=5.7 . . . . . finger:fifth*76=1.7 .
                 slide:third*82=3.7 . . . finger:second*76=2.6 . . finger:below*66=0.9",
            )
            .plays(
                1,
                "Morning after",
                Grid::Sixteenth,
                "slide:fifth*86=7.6 . . . . . . . finger:seventh*78=1.7 . finger:octave*80=5.6 . . . . . |
                 . . slide:tenth*84=5.6 . . . . . finger:octave*78=1.7 . finger:seventh*76=1.7 . finger:fifth*78=3.6 . . .",
            )
            .plays(
                2,
                "Lift",
                Grid::Sixteenth,
                "finger:fourth*84=1.8 . finger:fifth*78=0.9 finger:seventh*80=1.8 . finger:octave*82=2.8 . .
                 slide:tenth*86=3.6 . . . finger:octave*78=1.7 . finger:below*76=1.7 .",
            )
            .plays(
                3,
                "Pads need room",
                Grid::Sixteenth,
                "finger:root*86=14 . . . . . . . . . . . . . . . |
                 finger:low_seventh*82=11 . . . . . . . . . . . finger:low_fifth*78=3.6 . . .",
            ),
        // Slides in the dark, an amplifier at its limit. For half-time, 165 to 176 bpm.
        upright("Night Bus Roller", "Drum & Bass", [-7.4, -7.4, -7.4])
            .pick("play_style", "Slide")
            .pick("play_wheel", "Tone")
            .pick("play_press", "Dig")
            .all(&[("play_slide", 210.0), ("hand_place", 0.1), ("hand_dig", 0.85), ("hand_hard", 0.2)])
            .all(&[("strings_sustain", 0.9)])
            .all(&[("body_blend", 0.85), ("body_size", 1.0), ("strings_bright", 0.3)])
            .unit("comp", &[("amount", 0.9), ("speed", 0.9)])
            .unit("amp", &[("model", 4.0), ("cab", 7.0), ("drive", 0.92), ("bass", 0.75), ("treble", 0.35)])
            .unit("amp", &[("direct", 0.0)])
            .all(&[("master_weight", 0.9), ("dub_lowpass", 420.0), ("master_width", 0.0), ("master_clip", 0.45)])
            .all(&[("groove_vary", 0.0), ("groove_feel", 4.0)])
            .only("open", |p| {
                p.all(&[("amp_mid", 0.5)])
                    .all(&[("comp_last", 0.0)])
            })
            .plays(
                0,
                "Last stop",
                Grid::Sixteenth,
                "slide:root*92=10 . . . . . . . . . finger:above*84=1.8 . slide:root*88=3.6 . . . |
                 . . . . . . finger:root*82=1.6 . slide:low_seventh*88=7 . . . . . . .",
            )
            .plays(
                1,
                "Sodium light",
                Grid::Sixteenth,
                "slide:root*92=5.6 . . . . . slide:third*86=5.6 . . . . . slide:second*84=3.6 . . . |
                 slide:root*90=5.6 . . . . . finger:root*80=1.6 . fall:fifth*88=7 . . . . . . .",
            )
            .plays(
                2,
                "Wrong turn",
                Grid::Sixteenth,
                "slide:octave*88=3.6 . . . slide:octave-1*86=3.6 . . . slide:seventh*86=3.6 . . . slide:above*90=3.6 . . .",
            )
            .plays(
                3,
                "Empty deck",
                Grid::Sixteenth,
                "fall:root*92=12 . . . . . . . . . . . . . . . | . . . . . . . . . . . . . . . .",
            ),
        // Four burning loudspeakers and the wood still in there. Play it short, play it hard.
        upright("Splinter", "Drum & Bass", [-4.2, -4.2, -4.2])
            .pick("play_wheel", "Dig")
            .pick("play_press", "Mute")
            .all(&[("hand_place", 0.6), ("hand_hard", 0.7), ("hand_dig", 0.75)])
            .all(&[("hand_release", 30.0), ("strings_action", 0.5)])
            .all(&[("body_blend", 0.8), ("body_size", 0.4), ("strings_sympathy", 0.0), ("play_human", 0.2)])
            .unit("comp", &[("amount", 0.5), ("speed", 1.0)])
            .unit("amp", &[("model", 2.0), ("cab", 4.0), ("drive", 1.0), ("mid", 0.8)])
            .unit("amp", &[("treble", 0.75), ("bass", 0.7), ("mic", 0.15), ("direct", 0.35)])
            .all(&[("master_weight", 0.8), ("master_clip", 0.4), ("master_width", 0.4)])
            .all(&[("groove_vary", 0.08), ("groove_ghosts", 0.7)])
            .only("pickup", |p| {
                p.all(&[("strings_bright", 0.8)])
            })
            .only("open", |p| {
                p.all(&[("comp_last", 0.0)])
                    .all(&[("strings_bright", 0.6)])
            })
            .plays(
                0,
                "Splinter",
                Grid::Sixteenth,
                "dig:root*90=1.6 . . dig:root*82=0.7 . . finger:above*84=0.8 . . .
                 dig:root*88=1.4 . . finger:low_seventh*80=0.8 . ghost*60 |
                 dig:root*90=1.6 . . dig:octave*86=0.7 . . dig:seventh*84=0.8 .
                 dig:fifth*86=2.6 . . . finger:third*82=0.8 . finger:above*82=0.8 .",
            )
            .plays(
                1,
                "Chainlink",
                Grid::Sixteenth,
                "dig:root*90=0.7 ghost*60 dig:root*80=0.7 . dig:root*88=0.7 . dig:third*84=0.7 ghost*60 .
                 dig:root*82=0.7 . dig:fifth*86=0.7 ghost*60 dig:fourth*84=0.7 dig:third*82=0.7 .",
            )
            .plays(
                2,
                "Sirens",
                Grid::Sixteenth,
                "slide:octave*90=2.6 . . slide:octave+1*88=2.6 . . slide:octave*88=1.6 . fall:seventh*90=6.5 . . . . . . .",
            )
            .plays(3, "Punch", Grid::Sixteenth, "dig:root*92=1.6 . . . . . . . . . dig:root*86=0.7 . . . . ."),
        // Bought for the sleeve. No highs, no width, a motor that is tired.
        upright("Dusty Crate", "Downtempo", [-11.9, -11.9, -11.9])
            .pick("strings_kind", "Gut")
            .pick("play_wheel", "Tone")
            .all(&[("hand_place", 0.55), ("hand_hard", 0.5), ("hand_dig", 0.7)])
            .all(&[("hand_release", 60.0), ("strings_drift", 1.0), ("strings_sustain", 0.4), ("strings_sympathy", 0.0)])
            .all(&[("body_distance", 0.6), ("body_size", 0.25)])
            .all(&[("body_wood", 0.9)])
            .unit("comp", &[("amount", 1.0), ("speed", 1.0)])
            .all(&[("dub_lowpass", 850.0), ("master_clip", 0.65), ("master_width", 0.0)])
            .all(&[("groove_swing", 0.42), ("groove_feel", 13.0), ("groove_vary", 0.0), ("groove_ghosts", 0.6)])
            .only("pickup", |p| {
                p.all(&[("body_blend", 0.2)])
            })
            .only("open", |p| {
                p.all(&[("amp_direct", 0.6)])
                    .unit("tape", &[("drive", 0.6), ("bump", 0.4), ("age", 0.75), ("wow", 0.35)])
                    .all(&[("body_blend", 0.6)])
            })
            .plays(
                0,
                "Side B",
                Grid::Sixteenth,
                "finger:root*88=1.8 . . finger:root*76=0.9 . . finger:fifth*82=1.8 . . .
                 ghost*52 . finger:seventh*82=1.6 . finger:fifth*78=1.6 . |
                 finger:fourth*86=2.6 . . . ghost*50 . finger:third*80=1.6 .
                 finger:root*84=3.6 . . . . . finger:below*74=1.4 .",
            )
            .plays(
                1,
                "Rainy window",
                Grid::Sixteenth,
                "finger:root*86=5.4 . . . . . . . finger:third*82=1.7 . finger:second*78=1.7 . finger:root*82=3.2 . . . |
                 . . . . finger:low_fifth*82=3.4 . . . finger:low_seventh*82=3.4 . . . . . ghost*50 .",
            )
            .plays(
                2,
                "Skip",
                Grid::Sixteenth,
                "finger:root*88=0.9 . finger:root*76=0.8 . finger:root*86=0.9 . finger:root*76=0.8 .
                 finger:seventh*84=1.6 . finger:fifth*82=1.6 . finger:third*84=1.6 . . .",
            )
            .plays(3, "Run-out groove", Grid::Sixteenth, "finger:root*86=3.4 . . . . . . . . . . . ghost*52 . . ."),
        // The box in a sound system: springy wood dry in the middle, the tape going round it.
        upright("Dub Cellar", "Downtempo", [-6.4, -6.4, -6.4])
            .pick("play_wheel", "Tone")
            .pick("bass_chord", "Minor")
            .all(&[("hand_place", 0.22), ("hand_hard", 0.3), ("hand_dig", 0.72)])
            .all(&[("hand_release", 90.0), ("strings_sustain", 0.45), ("strings_bright", 0.45)])
            .all(&[("body_air", 0.85), ("body_distance", 0.05)])
            .all(&[("master_clip", 0.3)])
            .unit("comp", &[("speed", 0.75)])
            .all(&[("master_weight", 0.65)])
            .all(&[("groove_feel", 9.0), ("groove_vary", 0.05), ("groove_ghosts", 0.6)])
            .only("pickup", |p| {
                p.all(&[("body_blend", 0.4), ("comp_amount", 0.5)])
            })
            .only("open", |p| {
                p.all(&[("amp_direct", 0.55)])
                    .all(&[("body_blend", 0.7)])
                    .all(&[("comp_amount", 0.35)])
            })
            .plays(
                0,
                "Cellar steps",
                Grid::Sixteenth,
                "finger:root*88=2.6 . . . finger:fifth*82=1.6 . finger:root*84=3.4 . . . . . . . . . |
                 . . . . finger:fifth*82=1.6 . finger:fourth*80=1.6 .
                 finger:third*82=1.6 . finger:root*88=2.6 . . . ghost*60 .",
            )
            .plays(
                1,
                "Trapdoor",
                Grid::Sixteenth,
                ". . . . . . finger:low_fifth*82=1.5 . finger:root*90=5 . . . . . . . |
                 . . finger:low_seventh*80=1.5 . finger:root*84=1.5 . . . slide:third*86=2.6 . . . knock*70 . . .",
            )
            .plays(
                2,
                "Let it go round",
                Grid::Sixteenth,
                "knock*95 . . . finger:octave*86=0.8 . . . finger:fifth*84=0.8 . . . fall:root*90=3 . . .",
            )
            .plays(
                3,
                "Nobody home",
                Grid::Sixteenth,
                "finger:root*88=3 . . . . . . . . . . . . . . . | . . . . . . . . . . finger:low_fifth*82=1.5 . . . . .",
            ),
        // A tall man with a small amplifier, too loud for the room. Soft is warm, hard spits.
        upright("Valve Upright", "Downtempo", [2.7, 2.7, 2.7])
            .with("master_clip", 0.35)
            .pick("strings_kind", "Nylon")
            .pick("play_wheel", "Dig")
            .all(&[("hand_place", 0.48), ("hand_hard", 0.5), ("hand_dig", 0.6)])
            .all(&[("strings_sustain", 0.7), ("strings_sympathy", 0.0), ("play_velocity", 1.0), ("body_blend", 0.9)])
            .all(&[("body_size", 0.55)])
            .unit("amp", &[("model", 1.0), ("cab", 1.0), ("drive", 0.74), ("bass", 0.8), ("mid", 0.6)])
            .unit("amp", &[("treble", 0.55), ("sag", 0.8), ("direct", 0.15), ("mic", 0.2)])
            .all(&[("master_weight", 0.3), ("groove_swing", 0.45), ("groove_feel", 8.0)])
            .all(&[("groove_vary", 0.15), ("groove_ghosts", 0.6)])
            .only("open", |p| {
                p.unit("tape", &[("drive", 0.4), ("age", 0.2), ("bump", 0.4), ("wow", 0.05)])
            })
            .plays(
                0,
                "Barrelhouse",
                Grid::Eighth,
                "finger:root*88=1.7 . finger:root*74=0.9 finger:third*78=0.9 finger:fifth*86=1.7 . finger:sixth*80=1.7 . |
                 finger:seventh*88=1.7 . finger:sixth*78=0.9 finger:fifth*76=0.9 finger:third*84=1.7 . finger:below*80=1.6 .",
            )
            .plays(
                1,
                "Slow burner",
                Grid::EighthTriplet,
                "finger:root*88=3.6 . . . . finger:root*72=0.8
                 finger:fifth*84=2.6 . . finger:seventh*82=1.8 . finger:fifth*74=0.8 |
                 slide:octave*88=3.6 . . . . finger:seventh*76=0.8
                 finger:fifth*84=1.8 . finger:third*76=0.8 finger:above*82=1.8 . .",
            )
            .plays(
                2,
                "Door slam",
                Grid::Eighth,
                "dig:root*92=0.8 . dig:root*88=0.8 . dig:third*88=0.8 dig:third+1*84=0.8 fall:fifth*92=1.8 .",
            )
            .plays(3, "Hold on", Grid::Eighth, "finger:root*88=7 . . . . . . . | . . . . . . finger:low_seventh*80=1.6 ."),
    ]
}
