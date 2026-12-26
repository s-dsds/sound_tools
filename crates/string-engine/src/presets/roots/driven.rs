//! What happens when somebody plugs the bass into the guitar player's things.

use super::roots;
use crate::patch::{Grid, Patch};

pub fn all(take: usize) -> Vec<Patch> {
    let roots = |name: &str, category: &str, volumes: [f32; 2]| roots(take, name, category, volumes);
    vec![
        // An amplifier two sizes too small, all the way up. Soft is thick, hard tears.
        roots("Valve Burner", "Driven", [-2.9, -2.9])
            .pick("play_wheel", "Dig")
            .all(&[("play_velocity", 1.0)])
            .all(&[("groove_feel", 5.0), ("groove_vary", 0.06)])
            .only("round", |p| {
                p.all(&[("hand_hard", 0.4), ("hand_dig", 0.9), ("pickup_tone", 0.8), ("comp_on", 0.0), ("desk_drive", 1.0)])
                    .all(&[("tape_drive", 0.7)])
            })
            .only("wood", |p| {
                p.pick("strings_kind", "Nickel")
                    .pick("pickup_select", "Split")
                    .all(&[("hand_place", 0.4), ("hand_hard", 0.5), ("hand_dig", 0.9), ("strings_bright", 0.4)])
                    .all(&[("pickup_tone", 0.9), ("pickup_height", 0.8)])
                    .unit("amp", &[("model", 3.0), ("cab", 6.0), ("drive", 0.95), ("bass", 0.6), ("mid", 0.75)])
                    .unit("amp", &[("treble", 0.65), ("sag", 0.8), ("direct", 0.15), ("mic", 0.2)])
                    .all(&[("comp_on", 0.0), ("master_weight", 0.4)])
            })
            .plays(
                0,
                "Smoke from the grille",
                Grid::Sixteenth,
                "finger:root*90=3.5 . . . finger:third*84=1.7 . finger:fourth*86=1.7 .
                 finger:fifth*90=2.6 . . finger:fourth*80=0.9 finger:third*84=1.7 . finger:root*84=1.7 . |
                 . . finger:low_seventh*84=1.7 . finger:root*90=5 . . . . . . .
                 finger:low_fifth*84=1.7 . finger:low_seventh*84=1.7 .",
            )
            .plays(
                1,
                "Growl",
                Grid::Sixteenth,
                "slide:root*92=5.5 . . . . . finger:root*80=0.9
                 finger:root*76=0.9 slide:third*90=3.5 . . . finger:root*86=3 . . .",
            )
            .plays(
                2,
                "Kick the door",
                Grid::Sixteenth,
                "octave:root*92=1.6 . . octave:root*86=0.9 . .
                 octave:third*90=1.6 . . octave:third*84=0.9 . . fall:fifth*92=3 . . .",
            )
            .plays(3, "Feed", Grid::Sixteenth, "finger:root*92=14 . . . . . . . . . . . . . . ."),
        // Transistors, square waves and a sound system that takes it.
        roots("Fuzz Lion", "Driven", [0.3, 0.3])
            .pick("play_wheel", "Tone")
            .all(&[("hand_release", 60.0)])
            .unit("fuzz", &[("gain", 0.85), ("tone", 0.55), ("starve", 0.25)])
            .all(&[("groove_feel", 6.0), ("groove_vary", 0.0)])
            .only("round", |p| {
                p.all(&[("hand_hard", 0.3), ("strings_sustain", 0.9), ("comp_on", 0.0), ("amp_cab", 5.0)])
                    .all(&[("desk_mid", 3.0), ("master_weight", 0.4)])
            })
            .only("wood", |p| {
                p.pick("strings_kind", "Nickel")
                    .all(&[("hand_place", 0.4), ("hand_hard", 0.4), ("hand_dig", 0.8)])
                    .all(&[("pickup_tone", 0.8), ("strings_bright", 0.4), ("strings_sustain", 0.8)])
                    .unit("amp", &[("model", 2.0), ("cab", 7.0), ("drive", 0.4), ("bass", 0.8)])
                    .unit("amp", &[("mid", 0.7), ("treble", 0.5), ("direct", 0.0)])
                    .all(&[("comp_on", 0.0), ("master_weight", 0.9)])
            })
            .plays(
                0,
                "Lion",
                Grid::Sixteenth,
                "finger:root*90=3.5 . . . . . finger:low_seventh*84=1.6 .
                 finger:root*88=1.6 . . . finger:third*86=1.6 . finger:root*84=1.6 . |
                 finger:fifth*90=3.5 . . . . . finger:fourth*86=1.6 . finger:third*88=2.6 . . . slide:root*90=3.5 . . .",
            )
            .plays(
                1,
                "Mane",
                Grid::Sixteenth,
                "finger:root*90=0.8 . finger:root*84=0.8 . finger:third*88=1.6 . finger:root*84=0.8 .
                 finger:fourth*88=1.6 . finger:third*86=0.8 . finger:root*88=3 . . .",
            )
            .plays(
                2,
                "Roar",
                Grid::Sixteenth,
                "slide:octave*92=3.6 . . . slide:seventh*90=3.6 . . .
                 slide:fifth*90=1.8 . slide:fourth*88=1.8 . slide:third*92=3.5 . . .",
            )
            .plays(
                3,
                "Purr",
                Grid::Sixteenth,
                "finger:root*88=7 . . . . . . . . . . . . . . . | . . . . . . . . . . . . finger:low_seventh*86=3.4 . . .",
            ),
        // The pedal opens as hard as you pluck. Short notes croak, long ones swallow.
        roots("Rubber Frog", "Driven", [-6.6, -6.6])
            .pick("wah_model", "Envelope")
            .pick("wah_motion", "Touch")
            .pick("play_wheel", "Wah")
            .pick("play_press", "Mute")
            .unit("wah", &[("pedal", 0.05), ("depth", 0.9), ("heel", 160.0), ("toe", 1700.0)])
            .unit("wah", &[("reso", 0.7), ("foot", 45.0), ("mix", 0.85)])
            .all(&[("hand_release", 35.0)])
            .all(&[("play_velocity", 0.9)])
            .all(&[("groove_swing", 0.15)])
            .all(&[("groove_vary", 0.05), ("groove_ghosts", 0.8)])
            .only("round", |p| {
                p.all(&[("hand_place", 0.45), ("hand_hard", 0.4), ("pickup_tone", 0.9), ("comp_on", 0.0)])
                    .all(&[("desk_mid", 3.0)])
            })
            .only("wood", |p| {
                p.pick("strings_kind", "Steel")
                    .pick("pickup_select", "Neck + Bridge")
                    .all(&[("hand_place", 0.6), ("hand_hard", 0.6), ("hand_dig", 0.9)])
                    .all(&[("strings_bright", 0.6), ("pickup_tone", 1.0)])
                    .unit("amp", &[("model", 4.0), ("cab", 3.0), ("drive", 0.3), ("mid", 0.7), ("direct", 0.0)])
                    .all(&[("comp_on", 0.0), ("master_weight", 0.4)])
                    .all(&[("master_clip", 0.6)])
            })
            .plays(
                0,
                "Frog",
                Grid::Sixteenth,
                "finger:root*92=1.6 . . finger:root*70=0.7 finger:octave*92=0.7 . ghost*60 finger:root*72=0.7 .
                 finger:seventh*90=0.7 finger:octave*82=0.7 . finger:fifth*88=1.4 . finger:third*76=0.7 . |
                 finger:root*92=1.6 . . finger:root*70=0.7 finger:octave*92=0.7 . ghost*60 .
                 finger:fourth*90=1.4 . finger:third*80=0.7 . finger:root*88=1.4 . . .",
            )
            .plays(
                1,
                "Lily pads",
                Grid::Sixteenth,
                "finger:root*92=0.7 . finger:third*72=0.7 . finger:fifth*92=0.7 . finger:third*72=0.7 .
                 finger:octave*94=0.7 . finger:fifth*74=0.7 . finger:seventh*90=1.4 . . .",
            )
            .plays(
                2,
                "Tongue",
                Grid::Sixteenth,
                "slide:octave*94=2.6 . . finger:seventh*74=0.7 finger:octave*92=0.7 . finger:seventh*74=0.7
                 finger:fifth*90=0.7 . finger:third*76=0.7 finger:root*94=2.6 . . . . .",
            )
            .plays(3, "Pond", Grid::Sixteenth, "finger:root*94=3.4 . . . . . . . . . finger:octave*84=0.7 . . . . ."),
        // Fuzz first, wah after it, a foot that rocks in time: nobody asked for it and it stayed.
        roots("Siren Wire", "Driven", [1.4, 1.4])
            .pick("wah_model", "Prowler")
            .pick("wah_motion", "Beat")
            .pick("wah_rate", "1/4")
            .pick("play_wheel", "Wah")
            .unit("wah", &[("pedal", 0.35), ("depth", 1.0), ("heel", 220.0), ("toe", 2600.0)])
            .unit("wah", &[("reso", 0.8), ("foot", 70.0), ("after_fuzz", 1.0), ("mix", 0.92)])
            .unit("fuzz", &[("gain", 1.0), ("tone", 0.7), ("starve", 0.0)])
            .all(&[("play_slide", 180.0), ("play_legato", 2.0)])
            .all(&[("master_width", 0.6), ("groove_vary", 0.0)])
            .only("round", |p| {
                p.all(&[("strings_sustain", 1.0), ("hand_dig", 0.8), ("pickup_tone", 0.8), ("amp_cab", 5.0)])
                    .all(&[("desk_mid", 2.0)])
            })
            .only("wood", |p| {
                p.all(&[("hand_dig", 0.8), ("hand_place", 0.3), ("strings_sustain", 1.0)])
                    .all(&[("pickup_tone", 1.0)])
                    .unit("amp", &[("model", 0.0), ("cab", 2.0), ("drive", 0.3), ("direct", 0.0)])
                    .all(&[("master_weight", 0.7)])
            })
            .plays(
                0,
                "Siren",
                Grid::Sixteenth,
                "slide:octave*88=7.5 . . . . . . . slide:fifth*88=7.5 . . . . . . . |
                 slide:third*88=7.5 . . . . . . . slide:root*90=7.5 . . . . . . .",
            )
            .plays(
                1,
                "Short circuit",
                Grid::Sixteenth,
                "finger:root*90=0.8 finger:root*84=0.8 . finger:octave*90=0.8 . .
                 finger:root*86=0.8 . finger:seventh*90=0.8 . finger:fifth*88=0.8 . . . . .",
            )
            .plays(2, "Wail", Grid::Sixteenth, "slide:tenth*92=6 . . . . . . . fall:octave*92=6 . . . . . . .")
            .plays(3, "Mains", Grid::Sixteenth, "finger:root*90=15.5 . . . . . . . . . . . . . . ."),
        // Orange box, spring tank, tremolo: a bass seen through the bottom of a glass.
        roots("Phase Smoke", "Driven", [-1.3, -1.3])
            .pick("play_wheel", "Tremolo")
            .all(&[("hand_release", 200.0)])
            .unit("phaser", &[("rate", 0.32), ("depth", 1.0), ("feedback", 0.75), ("mix", 0.6)])
            .all(&[("master_width", 0.7), ("groove_feel", 8.0), ("groove_vary", 0.05)])
            .only("round", |p| {
                p.pick("pickup_select", "Neck + Bridge")
                    .all(&[("hand_place", 0.5), ("hand_hard", 0.35), ("strings_sustain", 0.9), ("pickup_tone", 0.8)])
                    .all(&[("desk_mid_hz", 400.0), ("desk_mid", 4.0)])
            })
            .only("wood", |p| {
                p.pick("strings_kind", "Nickel")
                    .pick("pickup_select", "Neck + Bridge")
                    .all(&[("hand_place", 0.65), ("hand_hard", 0.55), ("hand_dig", 0.8), ("pickup_tone", 1.0)])
                    .all(&[("strings_bright", 0.5), ("strings_sustain", 0.8)])
                    .unit("amp", &[("model", 1.0), ("cab", 2.0), ("drive", 0.66), ("treble", 0.7), ("direct", 0.0)])
                    .all(&[("master_weight", 0.5)])
            })
            .plays(
                0,
                "Rings",
                Grid::Sixteenth,
                "finger:root*86=2.7 . . finger:fifth*78=0.9 finger:octave*84=3.6 . . .
                 finger:seventh*82=1.8 . finger:fifth*80=1.8 . finger:fourth*82=3.4 . . . |
                 finger:third*86=2.7 . . finger:fourth*78=0.9 finger:fifth*84=3.6 . . .
                 finger:fourth*80=1.8 . finger:third*80=1.8 . finger:root*84=3.4 . . .",
            )
            .plays(
                1,
                "Exhale",
                Grid::Sixteenth,
                "slide:root*88=9.5 . . . . . . . . . finger:fifth*80=1.8 . finger:octave*82=3.6 . . .",
            )
            .plays(
                2,
                "Spiral",
                Grid::Sixteenth,
                "finger:root*84=0.9 finger:fifth*78=0.9 finger:octave*84=0.9 finger:fifth*78=0.9 finger:seventh*84=0.9
                 finger:fifth*78=0.9 finger:fourth*82=0.9 finger:third*78=0.9 slide:root*86=6 . . . . . . .",
            )
            .plays(3, "Haze", Grid::Sixteenth, "finger:root*88=15 . . . . . . . . . . . . . . ."),
        // Bells two octaves over the bass, struck in a tank full of springs.
        roots("Tin Roof Rain", "Driven", [-3.3, -3.3])
            .pick("play_style", "Harmonic")
            .pick("bass_chord", "m9")
            .pick("play_wheel", "Tremolo")
            .all(&[("hand_release", 900.0)])
            .all(&[("play_touch", 0.0)])
            .unit("trem", &[("sync", 0.0), ("hz", 4.2), ("depth", 0.4)])
            .all(&[("master_width", 1.0), ("groove_vary", 0.0)])
            .only("round", |p| {
                p.pick("pickup_select", "Bridge")
                    .all(&[("hand_place", 0.8), ("hand_hard", 0.6), ("strings_bright", 0.8), ("strings_sustain", 1.0)])
                    .all(&[("pickup_tone", 1.0), ("desk_mid", 0.0)])
            })
            .only("wood", |p| {
                p.pick("strings_kind", "Steel")
                    .pick("pickup_select", "Bridge")
                    .all(&[("hand_place", 0.8), ("hand_hard", 0.8), ("hand_dig", 1.0), ("hand_mute", 0.0)])
                    .all(&[("strings_bright", 1.0), ("strings_sustain", 1.0)])
                    .all(&[("pickup_tone", 1.0)])
                    .unit("amp", &[("model", 0.0), ("cab", 2.0), ("drive", 0.25), ("bass", 0.3), ("treble", 0.8)])
                    .unit("amp", &[("direct", 0.3)])
                    .all(&[("master_weight", 0.0)])
            })
            .plays(
                0,
                "First drops",
                Grid::Sixteenth,
                "harmonic:root*84=5 . . harmonic:fifth*76=5 . . . harmonic:octave*82=5 . . harmonic:seventh*74=5 . . . . . |
                 . . harmonic:fifth*82=5 . . harmonic:root*76=5 . . . . . harmonic:fourth*80=5 . . . .",
            )
            .plays(
                1,
                "Gutter",
                Grid::Sixteenth,
                "harmonic:octave*84=4 . harmonic:fifth*74=4 harmonic:seventh*78=4 . harmonic:fifth*72=4
                 harmonic:octave*82=4 . harmonic:fourth*76=4 . harmonic:fifth*78=4 . . . . .",
            )
            .plays(
                2,
                "Downpour",
                Grid::Sixteenth,
                "harmonic:octave*86=2 harmonic:seventh*76=2 harmonic:fifth*80=2 harmonic:fourth*76=2
                 harmonic:octave*84=2 harmonic:seventh*76=2 harmonic:fifth*80=2 harmonic:root*78=4 . . . . . . . .",
            )
            .plays(
                3,
                "With the bass",
                Grid::Sixteenth,
                "finger:root*70=5 . . . harmonic:fifth*82=4 . . harmonic:octave*80=4 . .
                 finger:low_seventh*66=3 . . harmonic:fifth*80=4 . .",
            ),
    ]
}
