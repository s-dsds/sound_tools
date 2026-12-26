//! Hold a key or a chord and it plays.

use super::upright;
use crate::patch::{Grid, Patch};

pub fn all(take: usize) -> Vec<Patch> {
    let upright = |name: &str, category: &str, volumes: [f32; 3]| upright(take, name, category, volumes);
    vec![
        // Four to the bar over any chord, a ghost skipping in now and then. 100 to 200 bpm.
        upright("Walking Home", "Grooves", [-8.7, -10.3, -4.0])
            .all(&[("strings_action", 0.47)])
            .with("master_clip", 0.2)
            .on(&["groove"])
            .all(&[("groove_swing", 0.62), ("groove_feel", -4.0), ("groove_vary", 0.3), ("groove_ghosts", 0.45)])
            .all(&[("hand_place", 0.4), ("hand_dig", 0.55), ("strings_sustain", 0.35)])
            .pick("play_press", "Dig")
            .only("deep", |p| p.all(&[("strings_bright", 0.38), ("strings_sustain", 0.6), ("body_wood", 0.75)]))
            .only("pickup", |p| {
                p.all(&[("body_blend", 0.3), ("master_clip", 1.0)])
            })
            .only("open", |p| {
                p.all(&[("play_noise", 0.8), ("strings_bright", 0.55), ("master_clip", 0.3)])
                    .unit("tape", &[("drive", 0.3), ("age", 0.2), ("bump", 0.4), ("wow", 0.05)])
                    .all(&[("amp_direct", 0.7), ("body_blend", 0.6)])
            })
            .plays(
                0,
                "Four on the floor",
                Grid::Eighth,
                "finger:walk*84=1.9 . finger:walk*74=1.8 . finger:walk*80=1.9 . finger:walk*76=1.7 ghost*50 |
                 finger:walk*85=1.9 . finger:walk*72=1.8 ghost*45 finger:walk*82=1.9 . finger:walk*78=1.8 .",
            )
            .plays(
                1,
                "In two",
                Grid::Eighth,
                "finger:root*84=3.6 . . . finger:fifth*76=2.6 . . finger:below*62=0.9 |
                 finger:root*82=3.5 . . . finger:low_fifth*76=1.8 . finger:low_seventh*70=1.7 .",
            )
            // Down the scale and half a step over the root: the way home.
            .plays(
                2,
                "Turnaround",
                Grid::Eighth,
                "rake:octave*86=1.9 . finger:seventh*78=1.8 . finger:sixth*80=1.8 ghost*45 finger:fifth*78=1.8 . |
                 finger:fourth*82=1.8 . finger:third*76=1.8 . finger:second*80=1.8 ghost*50 finger:above*84=1.8 .",
            )
            .plays(3, "Pedal", Grid::Eighth, "finger:root*84=2.4 . . finger:root*68=0.8 . . finger:root*76=1.4 .")
            .plays(
                4,
                "Skips",
                Grid::EighthTriplet,
                "finger:walk*85=2.7 . . finger:walk*76=1.8 . ghost*50
                 finger:walk*82=2.7 . . finger:walk*78=1.7 . finger:walk*58=0.8 |
                 rake:walk*86=2.7 . . finger:walk*76=1.7 ghost*45 ghost*52
                 finger:walk*84=1.8 . finger:walk*60=0.8 finger:walk*80=2.6 . .",
            )
            .plays(
                5,
                "Boogie",
                Grid::Eighth,
                "finger:root*86=1.8 ghost*42 finger:third*76=1.8 . finger:fifth*82=1.8 ghost*42 finger:sixth*78=1.8 . |
                 finger:seventh*85=1.8 ghost*42 finger:sixth*76=1.8 . finger:fifth*82=1.8 ghost*42 finger:third*77=1.8 .",
            )
            .plays(
                6,
                "Waltz",
                Grid::Eighth,
                "finger:root*86=3.5 . . . finger:fifth*70=1.7 . |
                 finger:root*80=1.8 . finger:third*72=1.8 . finger:low_fifth*76=1.7 .",
            )
            .plays(
                7,
                "Stop time",
                Grid::Eighth,
                "dig:root*90=0.7 . . . . . . . |
                 . . . . finger:fifth*76=0.9 finger:seventh*78=0.9 slide:octave*86=0.8 finger:below*72=0.8",
            ),
        // The bass of a jazz record under a break, tight and heavy. Written for 160 to 175 bpm.
        upright("Break Runner", "Grooves", [-8.5, -13.6, -5.7])
            .on(&["groove"])
            .all(&[("groove_feel", -3.0), ("groove_vary", 0.12), ("groove_ghosts", 0.6), ("groove_swing", 0.12)])
            .all(&[("hand_place", 0.5), ("hand_hard", 0.55), ("hand_dig", 0.62), ("hand_release", 60.0)])
            .all(&[("strings_action", 0.45), ("body_distance", 0.05), ("body_size", 0.35)])
            .unit("comp", &[("speed", 0.9)])
            .all(&[("master_weight", 0.6), ("master_clip", 0.3), ("master_width", 0.3), ("dub_lowpass", 5000.0)])
            .pick("play_wheel", "Tone")
            .only("pickup", |p| {
                p.all(&[("body_blend", 0.5), ("comp_amount", 0.65), ("master_clip", 1.0)])
            })
            .only("open", |p| {
                p.all(&[("amp_direct", 0.5), ("body_blend", 0.8), ("comp_amount", 0.4), ("tape_on", 1.0), ("tape_drive", 0.4)])
            })
            .plays(
                0,
                "Runner",
                Grid::Sixteenth,
                "finger:root*92=3.4 . . . . ghost*50 finger:root*80=1.5 . . .
                 finger:low_seventh*82=1.7 . finger:root*88=2.4 . . ghost*46 |
                 finger:fifth*86=2.4 . . finger:octave*76=0.8 . . finger:seventh*84=1.7 . . .
                 finger:fifth*80=1.6 . finger:fourth*78=1.6 . finger:third*76=1.4 .",
            )
            .plays(
                1,
                "Answer",
                Grid::Sixteenth,
                "slide:root*92=6 . . . . . . . . . finger:fifth*78=1.5 . finger:low_seventh*82=1.5 . . . |
                 . . finger:root*88=1.5 . . . finger:root*80=1.4 . rake:octave*88=3.4 . . . . . ghost*50 .",
            )
            .plays(
                2,
                "Fill",
                Grid::Sixteenth,
                "dig:root*90=1.4 . finger:root*76=0.8 finger:octave*82=0.8 . finger:seventh*80=0.8 . finger:fifth*80=1.6 .
                 finger:fourth*78=0.8 . finger:third*78=1.6 . ghost*55 finger:second*78=0.8 finger:below*80=0.8",
            )
            .plays(
                3,
                "Weight",
                Grid::Sixteenth,
                "finger:root*92=9 . . . . . . . . . . . . . . . | . . . . . . . . . . finger:low_seventh*84=5 . . . . .",
            )
            .plays(
                4,
                "Half step dread",
                Grid::Sixteenth,
                "finger:root*92=5 . . . . . finger:above*82=1.6 . . . finger:root*84=1.6 . . . . . |
                 . . . . finger:low_seventh*84=1.6 . finger:below*82=1.6 .
                 finger:root*90=3.6 . . . . . finger:root*74=0.8 ghost*50",
            ),
        // Straight eighths with a wink, for organ trios. Around 112 bpm.
        upright("Boogaloo", "Grooves", [-4.8, -9.1, -0.7])
            .on(&["groove"])
            .pick("bass_chord", "7")
            .pick("strings_kind", "Nylon")
            .all(&[("groove_swing", 0.16), ("groove_feel", 3.0), ("groove_vary", 0.15), ("groove_ghosts", 0.6)])
            .all(&[("hand_place", 0.66), ("hand_dig", 0.7), ("hand_hard", 0.6), ("hand_mute", 0.1), ("strings_sustain", 0.2)])
            .all(&[("body_size", 0.2), ("body_wood", 0.75), ("master_clip", 0.2), ("body_air", 0.35)])
            .unit("comp", &[("amount", 0.35), ("speed", 0.3)])
            .only("deep", |p| p.all(&[("strings_bright", 0.32), ("strings_sustain", 0.35)]))
            .only("pickup", |p| {
                p.all(&[("strings_bright", 0.9), ("body_blend", 0.1), ("master_clip", 1.0)])
            })
            .only("open", |p| {
                p.unit("tape", &[("drive", 0.35), ("age", 0.2), ("bump", 0.4), ("wow", 0.05)])
                    .all(&[("amp_direct", 0.7), ("strings_bright", 0.5), ("body_blend", 0.6)])
            })
            .plays(
                0,
                "Boogaloo",
                Grid::Sixteenth,
                "finger:root*90=2.6 . . ghost*50 . . finger:fifth*80=1.6 .
                 finger:sixth*84=2.4 . . . finger:seventh*82=1.6 . finger:octave*86=1.3 . |
                 . . finger:octave*82=1.3 . ghost*46 . finger:seventh*80=1.6 .
                 finger:fifth*84=2.4 . . ghost*50 finger:third*78=1.6 . finger:below*78=1.5 .",
            )
            .plays(
                1,
                "Church stairs",
                Grid::Sixteenth,
                "finger:root*88=1.6 . finger:root*74=1.2 . finger:third*80=1.6 . finger:third+1*76=1.2 .
                 finger:fifth*86=2.6 . . ghost*46 finger:octave*82=1.4 . ghost*50 .",
            )
            .plays(
                2,
                "Big finish",
                Grid::Sixteenth,
                "dig:root*92=1.2 . . dig:root*86=0.8 . . finger:octave*86=1.2 . . ghost*55
                 finger:seventh*84=0.9 . finger:sixth*82=0.9 . finger:fifth*82=0.9 finger:fifth-1*78=0.9",
            )
            .plays(
                3,
                "Two feel",
                Grid::Sixteenth,
                "finger:root*86=5.4 . . . . . finger:root*70=0.9 . finger:fifth*82=4.4 . . . . . . .",
            ),
        // As many notes that are not there as those that are. 90 to 108 bpm.
        upright("Dead Thumbs", "Grooves", [-4.9, -10.9, -3.5])
            .on(&["groove"])
            .all(&[("groove_swing", 0.22), ("groove_feel", 5.0), ("groove_vary", 0.2), ("groove_ghosts", 0.85)])
            .all(&[("hand_place", 0.62), ("hand_hard", 0.6), ("hand_dig", 0.7), ("hand_mute", 0.12), ("hand_release", 45.0)])
            .all(&[("master_clip", 0.25), ("strings_action", 0.42), ("strings_sustain", 0.15), ("strings_sympathy", 0.0)])
            .all(&[("play_noise", 0.8), ("body_distance", 0.0), ("body_wood", 0.2)])
            .unit("comp", &[("speed", 0.75)])
            .pick("play_wheel", "Mute")
            .only("pickup", |p| {
                p.all(&[("body_blend", 0.45), ("comp_amount", 0.6), ("master_clip", 1.0)])
            })
            .only("open", |p| {
                p.unit("tape", &[("drive", 0.45), ("age", 0.2), ("bump", 0.4), ("wow", 0.05)])
                    .all(&[("amp_direct", 0.6), ("body_blend", 0.6), ("comp_amount", 0.35)])
            })
            .plays(
                0,
                "Dead thumbs",
                Grid::Sixteenth,
                "dig:root*86=1.4 . ghost*60 finger:root*78=0.7 ghost*55 . finger:octave*84=0.7 ghost*60 .
                 ghost*50 finger:low_seventh*80=0.8 ghost*55 finger:root*86=1.4 . ghost*60 ghost*50 |
                 . ghost*55 finger:root*84=0.8 ghost*50 finger:fifth*82=0.8 . ghost*60 finger:seventh*80=0.7 . ghost*50
                 finger:octave*85=0.8 ghost*60 rake:fifth*84=0.9 . finger:low_seventh*78=0.8 finger:below*76=0.8",
            )
            .plays(
                1,
                "On the one",
                Grid::Sixteenth,
                "dig:root*92=2.4 . . ghost*60 . ghost*50 finger:fifth*78=0.7 finger:seventh*80=0.7 .
                 ghost*55 finger:octave*84=0.7 . ghost*60 finger:seventh*78=0.7 ghost*50 .",
            )
            .plays(
                2,
                "Tumble",
                Grid::Sixteenth,
                "finger:octave*86=0.7 ghost*55 finger:seventh*80=0.7 ghost*55 finger:fifth*82=0.7
                 ghost*50 finger:fourth*80=0.7 ghost*55 finger:third*82=0.7 ghost*50
                 rake:root*88=1.4 . . ghost*60 finger:low_seventh*78=0.7 finger:below*80=0.7",
            )
            .plays(
                3,
                "Bones",
                Grid::Sixteenth,
                "dig:root*90=1.2 . . . ghost*65 . . . . . finger:root*80=0.7 . ghost*65 . . ghost*45",
            ),
        // Two bars off a worn record that never go anywhere, thank God. 74 to 92 bpm.
        upright("Dusty Loop", "Grooves", [-13.0, -6.1, -8.8])
            .on(&["groove"])
            .pick("strings_kind", "Gut")
            .all(&[("groove_swing", 0.38), ("groove_feel", 11.0), ("groove_vary", 0.05), ("groove_ghosts", 0.55)])
            .all(&[("hand_place", 0.3), ("hand_hard", 0.25), ("hand_dig", 0.6), ("strings_drift", 0.45)])
            .all(&[("strings_bright", 0.35), ("body_distance", 0.45), ("body_size", 0.7)])
            .unit("comp", &[("amount", 0.8), ("speed", 0.9)])
            .all(&[("dub_lowpass", 1100.0), ("master_clip", 0.55), ("master_width", 0.0)])
            .pick("play_wheel", "Tone")
            .only("deep", |p| p.all(&[("body_distance", 0.15), ("body_near", 1.0)]))
            .only("pickup", |p| {
                p.all(&[("body_blend", 0.1)])
            })
            .only("open", |p| {
                p.all(&[("amp_direct", 0.6)])
                    .unit("tape", &[("drive", 0.6), ("bump", 0.4), ("age", 0.75), ("wow", 0.35)])
                    .all(&[("body_blend", 0.6)])
            })
            .plays(
                0,
                "Dusty loop",
                Grid::Sixteenth,
                "finger:root*88=3.2 . . . . . ghost*50 finger:root*74=0.9 . .
                 finger:third*80=1.8 . finger:fourth*80=1.7 . . . |
                 finger:root*86=2.2 . . . . . . finger:low_seventh*78=0.9
                 finger:low_seventh*82=1.8 . finger:root*84=3 . . . ghost*48 .",
            )
            .plays(
                1,
                "Other side",
                Grid::Sixteenth,
                "slide:fifth*86=3.4 . . . . . finger:fourth*80=1.6 . finger:third*82=1.7 . finger:root*84=4 . . . . . |
                 . . . . . . . finger:fifth*72=0.9 finger:seventh*82=1.8 . finger:fifth*80=1.6 . . . ghost*48 .",
            )
            .plays(
                2,
                "Needle jump",
                Grid::Sixteenth,
                "finger:root*88=1.6 . finger:root*76=0.8 . finger:root*84=1.6 . finger:root*76=0.8 .
                 finger:third*82=1.6 . finger:fourth*80=1.4 . finger:fifth*84=1.4 . ghost*50 ghost*42",
            )
            .plays(
                3,
                "Half asleep",
                Grid::Sixteenth,
                "finger:root*86=6 . . . . . . . . . . . . . . . | . . . . . . . . finger:low_seventh*80=4 . . . . . . .",
            ),
        // The hand hits the board between the notes. 150 to 220 bpm; swings by itself.
        upright("Slap Shuffle", "Grooves", [-5.0, -10.8, -0.9])
            .on(&["groove"])
            .pick("strings_kind", "Gut")
            .pick("bass_chord", "6")
            .all(&[("play_style", 3.0), ("groove_feel", -5.0), ("groove_vary", 0.1), ("groove_ghosts", 0.4)])
            .all(&[("play_noise", 1.0), ("hand_place", 0.35), ("hand_hard", 0.6), ("hand_dig", 0.75), ("strings_action", 0.5)])
            .all(&[("body_distance", 0.35), ("body_air", 0.35), ("master_clip", 0.2)])
            .pick("play_wheel", "Dig")
            .only("deep", |p| p.all(&[("strings_bright", 0.55)]))
            .only("pickup", |p| {
                p.all(&[("strings_bright", 0.8), ("body_blend", 0.25), ("master_clip", 1.0)])
            })
            .only("open", |p| {
                p.unit("tape", &[("drive", 0.45), ("age", 0.2), ("bump", 0.4), ("wow", 0.05)])
                    .all(&[("amp_direct", 0.7), ("strings_bright", 0.55), ("body_blend", 0.6)])
            })
            .plays(
                0,
                "Slap shuffle",
                Grid::EighthTriplet,
                "slap:root*88=1.6 . ghost*70 ghost*88 . ghost*66 slap:fifth*84=1.6 . ghost*70 ghost*88 . ghost*66 |
                 slap:root*88=1.6 . ghost*70 ghost*88 ghost*60 ghost*66
                 slap:low_fifth*84=1.6 . ghost*70 ghost*88 . slap:below*74=0.8",
            )
            .plays(
                1,
                "Boogie slap",
                Grid::EighthTriplet,
                "slap:root*88=1.5 . ghost*70 slap:third*80=1.5 . ghost*70
                 slap:fifth*84=1.5 . ghost*70 slap:sixth*82=1.5 . ghost*70 |
                 slap:octave*88=1.5 . ghost*70 slap:sixth*80=1.5 . ghost*70
                 slap:fifth*84=1.5 . ghost*70 slap:third*80=1.5 . ghost*70",
            )
            .plays(
                2,
                "Drag triplets",
                Grid::EighthTriplet,
                "slap:root*90=0.9 ghost*70 ghost*74 slap:root*84=0.9 ghost*70 ghost*74 slap:fifth*86=0.9
                 ghost*70 ghost*74 slap:octave*90=0.9 slap:sixth*82=0.9 slap:fifth*82=0.9",
            )
            .plays(3, "Two beat", Grid::EighthTriplet, "slap:root*88=2.6 . . ghost*88 . . slap:fifth*84=2.6 . . ghost*88 . ."),
        // Half the tempo, twice the weight: notes that lean into each other. 160 to 176 bpm.
        upright("Half-Time Crawl", "Grooves", [-12.2, -9.6, -10.3])
            .on(&["groove"])
            .all(&[("play_slide", 170.0), ("groove_feel", 6.0), ("groove_vary", 0.05), ("groove_ghosts", 0.5)])
            .all(&[("hand_place", 0.2), ("hand_hard", 0.3), ("hand_dig", 0.8), ("strings_sustain", 0.75)])
            .all(&[("strings_action", 0.42), ("body_blend", 0.7), ("body_size", 0.8), ("body_distance", 0.0)])
            .unit("comp", &[("amount", 0.7), ("speed", 0.8)])
            .unit("amp", &[("model", 3.0), ("cab", 7.0), ("drive", 0.72), ("treble", 0.6), ("sag", 0.6), ("direct", 0.25)])
            .all(&[("master_weight", 0.85), ("dub_lowpass", 1800.0), ("master_width", 0.2), ("master_clip", 0.4)])
            .pick("play_wheel", "Tone")
            .pick("play_press", "Dig")
            .only("open", |p| {
                p.all(&[("amp_mid", 0.5), ("comp_last", 0.0)])
            })
            .plays(
                0,
                "Crawl",
                Grid::Sixteenth,
                "slide:root*92=11 . . . . . . . . . . . finger:low_seventh*82=1.8 . slide:root*86=1.6 . |
                 . . . . . . . . slide:third*86=3.6 . . . finger:above*84=3.6 . . .",
            )
            .plays(
                1,
                "Undertow",
                Grid::Sixteenth,
                "fall:root*92=7 . . . . . . . . . . . . . ghost*55 . |
                 . . finger:root*80=1.4 . . . finger:root*84=1.4 . slide:fifth*88=6.4 . . . . . . .",
            )
            .plays(
                2,
                "Stairs down",
                Grid::Sixteenth,
                "slide:fifth*88=3.6 . . . slide:fourth*86=3.6 . . . slide:third*86=3.6 . . . slide:above*88=3.6 . . .",
            )
            .plays(
                3,
                "One note",
                Grid::Sixteenth,
                "slide:root*92=14 . . . . . . . . . . . . . . . | . . . . . . . . . . . . . . . .",
            ),
    ]
}
