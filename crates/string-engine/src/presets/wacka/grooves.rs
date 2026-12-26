//! One finger is a chord, and the player starts by itself.

use crate::kind::Kind;
use crate::patch::{Grid, Patch};

fn preset(name: &str, chord: &str) -> Patch {
    let patch = Patch::named(Kind::Wacka, name, "Grooves").on(&["groove"]);
    patch.pick("chord_keys", "One finger").pick("chord_quality", chord)
}

pub fn all() -> Vec<Patch> {
    vec![
        // The name says it: the foot is exact and opens where the chord is. About 104 bpm.
        preset("Wacka Chicka", "9")
            .pick("wah_motion", "Groove")
            .all(&[("wah_pedal", 0.8), ("wah_depth", 0.9), ("wah_foot", 45.0), ("wah_reso", 0.6), ("wah_toe", 2900.0)])
            .all(&[("groove_ghosts", 0.5), ("groove_vary", 0.08), ("groove_feel", 2.0), ("amp_treble", 0.68)])
            .all(&[("amp_drive", 0.42), ("master_clip", 0.2), ("master_volume", -3.2)])
            .plays(
                0,
                "Wacka chicka",
                Grid::Sixteenth,
                "stab>*90%30 scratch<*52%35 scratch>*58%60 scratch<*52%75 |
                 scratch>*60%25 scratch<*56%45 stab>*86%90 scratch<*48%60 |
                 scratch>*56%30 stab<*76%75 scratch>*52%50 scratch<*52%35 |
                 scratch>*60%25 scratch<*56%55 stab>*90%95 scratch<*48%50",
            )
            .plays(
                1,
                "Talk to me",
                Grid::Sixteenth,
                "stab>*90%35 scratch<*50%30 scratch>*56%50 stab<*80%90 |
                 scratch>*56%40 scratch<*50%30 stab>*86%80 scratch<*46%55 |
                 scratch>*56%25 hammer<*84=1.8%55 .%95 scratch<*50%60 | scratch>*56%30 scratch<*50%55 stab>*88%95 stab<*72%60",
            )
            .plays(
                2,
                "Slide into one",
                Grid::Sixteenth,
                "stab>*90%30 scratch<*52%35 scratch>*58%60 scratch<*52%75 |
                 scratch>*60%25 scratch<*56%45 stab>*86%90 scratch<*48%60 |
                 scratch>*62%20 scratch<*56%40 stab-2>*84%60 scratch<*50%45 |
                 stab-1>*86%75 scratch<*52%50 stab-1>*88%95 scratch<*54%30",
            )
            .plays(
                3,
                "Just chicka",
                Grid::Sixteenth,
                "scratch>*74%25 scratch<*54%45 scratch>*66%85 scratch<*54%60 |
                 scratch>*72%25 scratch<*54%45 scratch>*66%90 scratch<*54%60",
            )
            .plays(
                4,
                "Backbeat",
                Grid::Sixteenth,
                "stab>*88%25 scratch<*50%35 scratch>*56%50 scratch<*50%40 |
                 chuck>*92%95 scratch<*50%60 scratch>*54%40 stab<*78%80 |
                 scratch>*56%30 scratch<*50%40 stab>*84%75 scratch<*50%45 |
                 chuck>*92%95 scratch<*50%60 scratch>*54%35 scratch<*50%30",
            )
            .plays(
                5,
                "Hold on",
                Grid::Sixteenth,
                "strum>*88=7%10 .%30 .%55 .%80 .%95 .%75 .%50 scratch<*50%30 |
                 strum>*84=6%90 .%70 .%50 .%30 .%15 .%30 scratch>*56%60 scratch<*52%80",
            ),
        // Night, a long coat, a hi-hat that turns out to be a guitar. About 116 bpm.
        preset("Stakeout", "m9")
            .pick("chord_strings", "Top 3")
            .pick("wah_model", "Prowler")
            .pick("wah_motion", "Groove")
            .pick("pickup_select", "Neck + Middle")
            .pick("echo_time", "1/8.")
            .all(&[("wah_pedal", 0.8), ("wah_depth", 0.95), ("wah_foot", 38.0), ("wah_reso", 0.5), ("wah_heel", 500.0)])
            .all(&[("wah_toe", 3400.0), ("groove_ghosts", 0.72), ("groove_vary", 0.05), ("groove_feel", -2.0)])
            .all(&[("hand_length", 80.0), ("hand_hard", 0.9)])
            .unit("echo", &[("send", 0.1), ("feedback", 0.3), ("width", 0.8)])
            .all(&[("amp_treble", 0.72), ("amp_drive", 0.44), ("room_mix", 0.2), ("room_size", 0.45), ("master_clip", 0.28)])
            .all(&[("master_volume", -5.8)])
            .plays(
                0,
                "Following",
                Grid::Sixteenth,
                "scratch>*82%20 .%40 scratch>*66%80 scratch<*66%95 | scratch>*78%20 scratch<*54%35 scratch>*64%75 scratch<*54%50 |
                 scratch>*82%20 .%40 scratch>*66%80 scratch<*66%95 | scratch>*78%20 scratch<*54%35 scratch>*64%75 scratch<*54%50 |
                 scratch>*82%20 .%40 scratch>*66%80 scratch<*66%95 | scratch>*78%20 scratch<*54%35 scratch>*64%75 scratch<*54%50 |
                 scratch>*82%20 .%40 stab>*88%90 .%60 | .%30 scratch<*54%40 stab>*84%95 stab<*76%70",
            )
            .plays(
                1,
                "He turns round",
                Grid::Sixteenth,
                "stab>*92%90 .%50 scratch>*62%60 scratch<*62%90 | scratch>*76%20 scratch<*54%35 scratch>*64%75 stab<*80%95 |
                 .%50 scratch<*54%30 scratch>*66%80 scratch<*62%95 | scratch>*76%20 scratch<*54%35 stab>*86%90 scratch<*54%50",
            )
            .plays(
                2,
                "Run",
                Grid::Sixteenth,
                "stab>*78%80 scratch<*54%40 stab>*72%90 scratch<*54%50 |
                 stab+1>*76%80 scratch<*54%40 stab+1>*72%95 scratch<*54%50 |
                 stab+2>*78%85 scratch<*54%40 stab+2>*72%95 scratch<*54%50 | stab+3>*82%95 stab+3<*68%70 stab+3>*76%95 .%30",
            )
            .plays(
                3,
                "Hi-hat",
                Grid::Sixteenth,
                "scratch>*82%20 .%40 scratch>*66%80 scratch<*66%95 | scratch>*78%20 scratch<*54%35 scratch>*64%75 scratch<*54%50",
            ),
        // No pedal at all: a ninth chord, and the hammer from two frets below. About 108 bpm.
        preset("Hit on One", "9")
            .pick("pickup_select", "Neck + Middle")
            .pick("play_wheel", "Mute")
            .pick("play_press", "Vibrato")
            .all(&[("wah_on", 0.0), ("hand_length", 95.0), ("chord_strum", 6.0), ("hand_place", 0.6), ("hand_hard", 0.85)])
            .unit("comp", &[("amount", 0.5), ("speed", 0.75)])
            .all(&[("groove_ghosts", 0.42), ("groove_vary", 0.08), ("groove_feel", 0.0), ("amp_treble", 0.7), ("amp_bass", 0.35)])
            .all(&[("amp_drive", 0.45), ("master_volume", -4.8)])
            .plays(
                0,
                "The one",
                Grid::Sixteenth,
                "stab>*95 scratch<*50 scratch>*54 scratch<*46 | scratch>*58 scratch<*46 hammer>*88=1.7 . |
                 scratch>*54 stab<*84 scratch>*50 stab<*78 | scratch>*58 scratch<*46 stab:high>*84 scratch<*48",
            )
            .plays(
                1,
                "Weight on the left",
                Grid::Sixteenth,
                "stab>*95 . scratch>*52 stab<*80 | scratch>*56 scratch<*46 stab>*86 . | hammer>*88=1.7 . scratch>*52 stab<*80 |
                 chuck>*88 scratch<*48 scratch>*52 stab<*76",
            )
            .plays(
                2,
                "Over the bridge",
                Grid::Sixteenth,
                "stab>*92 scratch<*48 stab>*84 scratch<*48 | stab+1>*90 scratch<*48 stab+1>*84 scratch<*48 |
                 stab+2>*92 scratch<*48 stab+2>*84 stab+2<*76 | chuck>*92 . stab-1>*84 .",
            )
            .plays(3, "Room for the drums", Grid::Sixteenth, "stab>*95 . . . | . . . . | . . hammer>*86=1.7 . | . . . ."),
        // Mirror ball: clean, squeezed, every sixteenth in its place. About 118 bpm.
        preset("Mirror Ball", "m7")
            .pick("chord_strings", "Top 3")
            .pick("pickup_select", "Middle + Bridge")
            .pick("amp_model", "Solid state")
            .pick("strings_kind", "Steel")
            .pick("dub_highpass", "150 Hz")
            .pick("play_wheel", "Mute")
            .pick("play_press", "Vibrato")
            .all(&[("wah_on", 0.0), ("hand_length", 70.0), ("chord_strum", 4.5), ("hand_place", 0.62), ("hand_hard", 0.92)])
            .all(&[("amp_drive", 0.6)])
            .unit("comp", &[("amount", 0.85), ("speed", 0.95)])
            .unit("phaser", &[("rate", 0.24), ("depth", 0.6), ("feedback", 0.15), ("mix", 0.4)])
            .all(&[("amp_treble", 0.62), ("amp_mid", 0.4), ("room_mix", 0.1), ("groove_ghosts", 0.42), ("groove_vary", 0.04)])
            .all(&[("groove_feel", -3.0), ("master_clip", 1.0), ("master_volume", -8.1)])
            .plays(
                0,
                "Four on the floor",
                Grid::Sixteenth,
                "scratch>*60 scratch<*50 stab>*88 scratch<*48 | scratch>*56 stab<*80 stab>*86 scratch<*48 |
                 scratch>*60 scratch<*50 stab>*88 scratch<*48 | scratch>*56 stab<*82 scratch>*52 stab<*80",
            )
            .plays(
                1,
                "Octaves",
                Grid::Sixteenth,
                "line:root*86=0.7 scratch<*46 line:octave*84=0.7 line:octave*70=0.6 |
                 scratch>*50 line:root*78=0.7 line:octave*84=0.7 scratch<*46 |
                 line:low_seventh*84=0.7 scratch<*46 line:seventh*82=0.7 line:seventh*70=0.6 |
                 scratch>*50 line:low_seventh*78=0.7 line:octave*86=0.7 scratch<*46",
            )
            .plays(
                2,
                "Strings come in",
                Grid::Sixteenth,
                "stab>*88 scratch<*48 stab>*80 stab<*74 | stab>*88 scratch<*48 stab>*80 stab<*74 |
                 stab+2>*90 scratch<*48 stab+2>*82 stab+2<*76 | stab+3>*92 stab+3<*78 stab+3>*88 stab+3<*78",
            )
            .plays(
                3,
                "Offbeats",
                Grid::Sixteenth,
                "scratch>*56 . stab>*88 . | scratch>*56 . stab>*88 . | scratch>*56 . stab>*88 . |
                 scratch>*56 . stab>*88 stab<*72",
            ),
        // Small band, small club, hips. A little shuffle between the sixteenths. About 112 bpm.
        preset("Tight Boogaloo", "7")
            .pick("pickup_select", "Humbucker")
            .pick("amp_model", "Tweed")
            .pick("amp_cab", "1x12 open")
            .pick("strings_kind", "Flatwound")
            .pick("play_wheel", "Dig")
            .pick("play_press", "Vibrato")
            .all(&[("wah_on", 0.0), ("comp_on", 0.0), ("hand_length", 75.0), ("hand_mute", 0.05), ("chord_strum", 7.0)])
            .all(&[("pickup_tone", 1.0), ("amp_drive", 0.55), ("amp_mid", 0.6), ("amp_treble", 0.72), ("room_mix", 0.26)])
            .all(&[("room_size", 0.28), ("groove_swing", 0.3), ("groove_ghosts", 0.36), ("groove_vary", 0.1)])
            .all(&[("master_volume", -5.6)])
            .plays(
                0,
                "Hips",
                Grid::Sixteenth,
                "stab>*92 . . stab<*82 | . scratch<*46 stab>*86 . | . stab<*84 . scratch<*46 | stab>*88 . scratch>*50 stab<*74",
            )
            .plays(
                1,
                "Answer the organ",
                Grid::Sixteenth,
                "stab>*92 . . stab<*82 | . scratch<*46 stab>*86 . |
                 line:fifth*82=0.9 line:sixth*72=0.9 line:seventh*80=0.9 line:sixth*70=0.9 |
                 line:fifth*82=0.9 line:third*72=0.9 line:root*84=1.8 .",
            )
            .plays(
                2,
                "Half step",
                Grid::Sixteenth,
                "stab>*92 . . stab<*82 | . scratch<*46 stab>*86 . | slide+1>*84=1.6 . . stab+1<*76 |
                 slide>*88=1.6 . scratch>*50 stab<*74",
            )
            .plays(3, "Clave", Grid::Sixteenth, "stab>*92 . . stab<*84 | . . stab>*86 . | . . stab>*86 . | stab>*88 . . ."),
        // Candles. A slide, a shake, and a foot in no hurry. About 72 bpm.
        preset("Slow Jam", "m9")
            .with("master_clip", 0.75)
            .pick("wah_model", "Velvet")
            .pick("wah_motion", "Groove")
            .pick("pickup_select", "Neck")
            .pick("echo_time", "1/8.")
            .all(&[("wah_pedal", 0.7), ("wah_depth", 0.8), ("wah_foot", 190.0), ("wah_reso", 0.5), ("wah_toe", 2300.0)])
            .all(&[("hand_length", 190.0), ("chord_strum", 18.0), ("hand_hard", 0.62), ("hand_place", 0.45)])
            .all(&[("play_slide", 110.0)])
            .unit("phaser", &[("rate", 0.14), ("depth", 0.6), ("feedback", 0.15), ("mix", 0.4)])
            .unit("echo", &[("send", 0.2), ("feedback", 0.38), ("tone", 0.3), ("width", 0.7)])
            .all(&[("amp_drive", 0.26), ("room_mix", 0.22), ("room_size", 0.5), ("groove_swing", 0.25), ("groove_feel", 10.0)])
            .all(&[("groove_ghosts", 0.4), ("groove_vary", 0.08), ("master_volume", -6.3)])
            .plays(
                0,
                "Closer",
                Grid::Sixteenth,
                "slide>*84=3.6%25 .%40 .%60 .%80 | scratch>*54%50 scratch<*46%40 stab>*78%70 . |
                 .%45 line:octave*70=0.9%55 line:seventh*66=0.9%65 line:fifth*68=0.9%75 |
                 slide:high>*80=1.8%85 .%60 scratch>*50%40 scratch<*46%30",
            )
            .plays(
                1,
                "Shiver",
                Grid::Sixteenth,
                "slide>*84=3.6%25 .%40 .%60 .%80 | scratch>*54%50 scratch<*46%40 stab>*78%70 . |
                 shake:high*76=5.6%40 .%50 .%60 .%70 | .%80 .%85 scratch>*52%60 scratch<*46%40",
            )
            .plays(
                2,
                "Take a breath",
                Grid::Sixteenth,
                "strum>*66=8%15 .%25 .%35 .%45 | .%55 .%65 .%75 .%85 | strum-2>*64=8%85 .%75 .%65 .%55 | .%45 .%35 .%25 .%20",
            )
            .plays(
                3,
                "Two and four",
                Grid::Sixteenth,
                ".%30 . . . | slide>*82=2.4%60 .%70 .%80 .%60 | .%40 . . . | slide>*82=2.4%60 .%75 .%85 line:octave*66=0.9%60",
            ),
        // Two bars somebody found on a worn out record. About 92 bpm.
        preset("Dusty Loop", "m9")
            .pick("chord_strings", "Middle 4")
            .pick("pickup_select", "Middle")
            .pick("dub_highpass", "150 Hz")
            .pick("play_wheel", "Tone")
            .pick("play_press", "Mute")
            .all(&[("wah_on", 0.0), ("hand_length", 135.0), ("chord_strum", 9.0), ("strings_bright", 0.3), ("pickup_tone", 0.8)])
            .all(&[("pickup_hum", 0.1)])
            .unit("comp", &[("amount", 0.85), ("speed", 0.85)])
            .unit("trem", &[("hz", 0.7), ("depth", 0.12)])
            .all(&[("strings_drift", 0.6), ("amp_drive", 0.5), ("dub_lowpass", 3400.0), ("room_mix", 0.34), ("room_size", 0.3)])
            .all(&[("master_width", 0.1), ("master_clip", 0.35), ("groove_swing", 0.32), ("groove_feel", 9.0)])
            .all(&[("groove_vary", 0.0), ("master_volume", -8.3)])
            .plays(
                0,
                "Side two, track three",
                Grid::Sixteenth,
                "stab>*92 . . scratch<*50 | . . stab<*78 . | . . . stab-2<*84 | . . stab-1>*80 . |
                 stab>*92 . . scratch<*50 | . . stab<*78 . | . stab+3<*82 . . | stab+2>*86=1.8 . . scratch<*50",
            )
            .plays(
                1,
                "Chopped",
                Grid::Sixteenth,
                "stab>*92=0.6 . . . | stab>*84=0.6 stab<*70=0.4 . . | . . stab-2>*88=0.6 . | . stab-2<*72=0.4 . .",
            )
            .plays(
                2,
                "Skips back",
                Grid::Sixteenth,
                "stab>*92 . . stab>*92 | . . stab>*92 . | . . . stab-2<*84 | . . stab-1>*80 .",
            )
            .plays(3, "Only the two", Grid::Sixteenth, ". . . . | stab>*90=1.6 . . . | . . . . | stab-2>*88=1.6 . . scratch<*46"),
        // Tyres, roofs, brass. As fast as a wrist goes. About 132 bpm.
        preset("Rooftop Chase", "m7")
            .pick("chord_strings", "Top 3")
            .pick("wah_motion", "Strokes")
            .pick("amp_model", "British")
            .pick("amp_cab", "4x12 closed")
            .pick("echo_time", "1/8.")
            .all(&[("wah_pedal", 0.62), ("wah_depth", 0.62), ("wah_foot", 42.0), ("wah_reso", 0.66), ("wah_toe", 3000.0)])
            .all(&[("hand_length", 65.0)])
            .unit("fuzz", &[("gain", 0.42), ("tone", 0.6), ("level", -2.0)])
            .unit("echo", &[("send", 0.16), ("feedback", 0.35), ("width", 0.9)])
            .all(&[("chord_strum", 5.0), ("amp_drive", 0.5), ("room_mix", 0.2), ("groove_ghosts", 0.4), ("groove_vary", 0.06)])
            .all(&[("groove_feel", -4.0), ("master_volume", -1.8)])
            .plays(
                0,
                "Stairs",
                Grid::Sixteenth,
                "stab>*92 scratch<*56 scratch>*54 stab<*84 | scratch>*56 scratch<*54 stab>*88 scratch<*52 |
                 scratch>*56 stab<*84 scratch>*54 scratch<*54 | stab>*90 scratch<*52 stab>*84 stab<*78",
            )
            .plays(
                1,
                "Over the edge",
                Grid::Sixteenth,
                "stab>*92 stab<*76 scratch>*54 scratch<*54 | stab+3>*92 stab+3<*76 scratch>*54 scratch<*54 |
                 stab+5>*94 stab+5<*78 scratch>*54 scratch<*54 | stab+3>*92 scratch<*54 stab-1>*88 scratch<*54",
            )
            .plays(
                2,
                "Drop",
                Grid::Sixteenth,
                "strum>*94=6 . . . | . . scratch>*56 scratch<*54 | scratch>*60 scratch<*52 scratch>*56 scratch<*52 |
                 scratch>*64 scratch<*56 scratch>*68 scratch<*60",
            )
            .plays(
                3,
                "Lean",
                Grid::Sixteenth,
                "stab>*92 . . stab<*84 | . . . . | stab>*88 . . stab<*80 | . . scratch>*54 scratch<*54",
            ),
    ]
}
