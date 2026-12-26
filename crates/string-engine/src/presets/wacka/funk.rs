//! Chords by hand, with the pedal and without. The patterns are there for whoever turns the groove on.

use crate::kind::Kind;
use crate::patch::{Grid, Patch};

fn preset(name: &str, category: &str) -> Patch {
    Patch::named(Kind::Wacka, name, category)
}

pub fn all() -> Vec<Patch> {
    vec![
        // How hard you play is how far it opens: soft is "oo", hard is "wah".
        preset("Talk Back", "Wah")
            .pick("wah_motion", "Touch")
            .all(&[("wah_pedal", 0.3), ("wah_depth", 0.85), ("wah_reso", 0.65), ("wah_heel", 380.0), ("wah_toe", 2700.0)])
            .all(&[("hand_length", 190.0), ("play_velocity", 0.85), ("groove_ghosts", 0.4), ("groove_vary", 0.1)])
            .all(&[("master_clip", 0.5), ("master_volume", -7.3)])
            .plays(
                0,
                "Yes and no",
                Grid::Sixteenth,
                "stab>*95 . scratch>*50 stab<*66 | . scratch<*46 stab>*88 . | stab>*62 . stab>*94 . |
                 scratch>*52 stab<*70 scratch>*50 stab<*86",
            )
            .plays(
                1,
                "Louder",
                Grid::Sixteenth,
                "stab>*55 scratch<*44 stab>*62 scratch<*44 | stab>*70 scratch<*46 stab>*78 scratch<*46 |
                 stab>*84 scratch<*48 stab>*90 scratch<*48 | strum>*97=2.6 . . scratch<*50",
            )
            .plays(
                2,
                "Mumble",
                Grid::Sixteenth,
                "stab>*58 stab<*50 scratch>*46 stab<*56 | scratch>*48 stab<*52 stab>*60 scratch<*42 |
                 stab>*56 scratch<*42 stab>*60 stab<*50 | stab>*92 . scratch>*46 scratch<*42",
            )
            .plays(3, "One word", Grid::Sixteenth, "strum>*95=3 . . . | . . . . | stab>*64 . strum>*88=3 . | . . . ."),
        // The foot rocks once in two beats whatever the hand does. One finger, let it ring.
        preset("Slow Foot", "Wah")
            .pick("chord_keys", "One finger")
            .pick("chord_quality", "m9")
            .pick("play_style", "Strum")
            .pick("wah_model", "Prowler")
            .pick("wah_motion", "Beat")
            .pick("wah_rate", "1/2")
            .pick("chord_strings", "Top 4")
            .pick("echo_time", "1/4")
            .all(&[("wah_pedal", 0.45), ("wah_depth", 0.85), ("wah_reso", 0.6), ("wah_heel", 380.0), ("wah_toe", 2600.0)])
            .all(&[("hand_release", 300.0)])
            .unit("echo", &[("send", 0.16), ("feedback", 0.35), ("width", 0.8)])
            .all(&[("chord_strum", 16.0), ("strings_sustain", 0.75), ("room_mix", 0.2), ("groove_ghosts", 0.45)])
            .all(&[("groove_feel", 6.0), ("master_volume", -3.6)])
            .plays(
                0,
                "Tide",
                Grid::Sixteenth,
                "strum>*86=6 . . . | . . scratch>*56 scratch<*48 | strum>*78=5 . . . | . scratch<*48 scratch>*56 scratch<*50",
            )
            .plays(
                1,
                "Sixteenths",
                Grid::Sixteenth,
                "stab>*88 scratch<*52 scratch>*58 scratch<*52 | scratch>*62 scratch<*52 stab>*80 scratch<*52 |
                 scratch>*62 scratch<*52 scratch>*58 stab<*76 | scratch>*62 scratch<*52 scratch>*58 scratch<*52",
            )
            .plays(2, "Two chords", Grid::Sixteenth, "strum>*86=7.6 . . . | . . . . | strum+5>*82=7.6 . . . | . . . ."),
        // The pedal left half way: a nose, not a voice. Humbucker and a pushed amp.
        preset("Parked Pedal", "Wah")
            .pick("wah_motion", "Pedal")
            .pick("chord_strings", "Middle 4")
            .pick("pickup_select", "Humbucker")
            .pick("amp_model", "British")
            .pick("amp_cab", "4x12 closed")
            .pick("play_press", "Dig")
            .all(&[("wah_pedal", 0.42), ("wah_reso", 0.68), ("wah_mix", 0.9), ("amp_drive", 0.62), ("amp_bass", 0.4)])
            .all(&[("hand_length", 130.0)])
            .unit("comp", &[("amount", 0.45), ("speed", 0.5)])
            .all(&[("room_mix", 0.14), ("groove_ghosts", 0.34), ("groove_vary", 0.08), ("master_volume", -4.2)])
            .plays(
                0,
                "Nose",
                Grid::Sixteenth,
                "stab>*90 . stab>*76 scratch<*46 | . stab<*82 . scratch<*46 | stab>*86 . scratch>*50 stab<*80 | . . stab>*84 .",
            )
            .plays(
                1,
                "Low riff",
                Grid::Sixteenth,
                "line:root*90=1.6 . line:root*74=0.8 line:low_seventh*80=0.9 | line:root*84=0.9 . stab>*86 . |
                 line:root*88=0.9 line:third*78=0.9 line:fourth*82=1.6 . | . . stab>*86 scratch<*46",
            )
            .plays(
                2,
                "Climb",
                Grid::Sixteenth,
                "stab>*88 . stab-3>*82 . | . stab-2<*84 . scratch<*46 | stab-1>*88 . . stab<*84 | . . stab>*90 .",
            )
            .plays(3, "Bare", Grid::Sixteenth, "stab>*90 . . . | . . . stab<*82 | . . . . | . . stab>*84 ."),
        // The orange box after the pedal is switched off: wide, wet and round.
        preset("Phase Pocket", "Clean")
            .pick("pickup_select", "Neck + Middle")
            .pick("play_wheel", "Mute")
            .pick("play_press", "Vibrato")
            .all(&[("wah_on", 0.0), ("hand_length", 170.0), ("chord_strum", 11.0), ("hand_place", 0.5), ("amp_drive", 0.38)])
            .unit("comp", &[("amount", 0.6), ("speed", 0.65)])
            .unit("phaser", &[("rate", 0.55), ("depth", 0.95), ("feedback", 0.6), ("mix", 0.62)])
            .all(&[("room_mix", 0.18), ("groove_ghosts", 0.45), ("groove_vary", 0.1), ("groove_swing", 0.12)])
            .all(&[("groove_feel", 5.0), ("master_volume", -5.9)])
            .plays(
                0,
                "Pocket",
                Grid::Sixteenth,
                "stab>*88 . scratch>*54 scratch<*48 | scratch>*56 scratch<*48 hammer>*84=2.6 . |
                 . scratch<*48 scratch>*54 stab<*78 | scratch>*56 . stab>*82 scratch<*46",
            )
            .plays(
                1,
                "Wash",
                Grid::Sixteenth,
                "strum>*84=3.6 . . . | scratch>*56 scratch<*48 strum>*80=1.8 . | strum<:high*76=2.6 . . . |
                 scratch>*56 scratch<*48 scratch>*52 stab<*76",
            )
            .plays(
                2,
                "Sevenths",
                Grid::Sixteenth,
                "strum>*84=2.6 . . strum-2<*78=2.6 | . . strum-2>*80=1.8 . | scratch>*56 scratch<*48 strum>*84=2.6 . |
                 . scratch<*48 scratch>*54 scratch<*48",
            )
            .plays(3, "Few", Grid::Sixteenth, "stab>*88 . . . | . . hammer>*84=2.6 . | . . . . | . . . stab<*76"),
        // Bone dry, bridge side, squeezed flat: fingers snapping at the strings.
        preset("Chicken Scratch", "Clean")
            .pick("chord_strings", "Top 3")
            .pick("pickup_select", "Middle + Bridge")
            .pick("strings_kind", "Steel")
            .pick("play_wheel", "Mute")
            .pick("play_press", "Tone")
            .all(&[("wah_on", 0.0), ("hand_length", 55.0), ("chord_strum", 3.0), ("hand_place", 0.75), ("hand_hard", 1.0)])
            .all(&[("strings_bright", 0.45)])
            .unit("comp", &[("amount", 0.8), ("speed", 0.9)])
            .all(&[("amp_drive", 0.42), ("amp_bass", 0.3), ("amp_treble", 0.62), ("room_mix", 0.05), ("room_size", 0.1)])
            .all(&[("groove_ghosts", 0.55), ("groove_vary", 0.1), ("groove_feel", -1.0), ("master_clip", 0.6)])
            .all(&[("master_volume", -9.6)])
            .plays(
                0,
                "Peck",
                Grid::Sixteenth,
                "scratch>*62 stab<*84 scratch>*56 scratch<*52 | scratch>*62 scratch<*52 stab>*86 scratch<*52 |
                 scratch>*62 stab<*84 scratch>*56 stab<*76 | scratch>*62 scratch<*52 stab>*86 scratch<*52",
            )
            .plays(
                1,
                "Yard",
                Grid::Sixteenth,
                "line:octave*88=0.6 scratch<*52 line:seventh*78=0.6 line:octave*84=0.6 |
                 scratch>*58 line:fifth*78=0.6 scratch>*54 line:seventh*82=0.6 |
                 line:octave*88=0.6 scratch<*52 stab>*84 scratch<*52 | scratch>*58 stab<*82 scratch>*54 scratch<*52",
            )
            .plays(
                2,
                "Flap",
                Grid::Sixteenth,
                "stab>*88 stab<*74 stab>*80 stab<*74 | scratch>*62 scratch<*52 stab>*86 scratch<*52 |
                 stab-1>*88 stab-1<*74 stab-1>*80 scratch<*52 | stab>*88 scratch<*52 scratch>*56 scratch<*52",
            )
            .plays(
                3,
                "Two and four",
                Grid::Sixteenth,
                "scratch>*56 . . . | chuck>*90 . . stab<*70 | scratch>*56 . . . | chuck>*90 . stab>*76 .",
            ),
        // A pick on every octave, the strings between them dead. By hand two keys an octave apart, for a pattern one is enough.
        preset("Octave Strut", "Clean")
            .pick("chord_keys", "As played")
            .pick("chord_quality", "m7")
            .pick("play_style", "Line")
            .pick("pickup_select", "Neck")
            .pick("play_wheel", "Mute")
            .pick("play_press", "Vibrato")
            .pick("echo_time", "1/16")
            .all(&[("wah_on", 0.0), ("hand_mute", 0.08), ("hand_place", 0.5), ("hand_release", 45.0), ("chord_strum", 5.0)])
            .all(&[("hand_length", 90.0)])
            .unit("comp", &[("amount", 0.7), ("speed", 0.85)])
            .unit("echo", &[("send", 0.12), ("feedback", 0.1), ("width", 1.0)])
            .all(&[("amp_drive", 0.36), ("room_mix", 0.12), ("groove_ghosts", 0.36), ("groove_vary", 0.05), ("master_clip", 0.2)])
            .all(&[("master_volume", -11.3)])
            .plays(
                0,
                "Strut",
                Grid::Sixteenth,
                "line:root*88=0.7 scratch<*46 line:octave*84=0.7 line:octave*70=0.6 |
                 scratch>*48 line:root*80=0.7 line:octave*84=0.7 scratch<*46 |
                 line:low_seventh*86=0.7 scratch<*46 line:seventh*84=0.7 line:seventh*70=0.6 |
                 scratch>*48 line:low_seventh*78=0.7 line:below*80=0.7 scratch<*46",
            )
            .plays(
                1,
                "Walk the floor",
                Grid::Sixteenth,
                "line:root*88=0.8 . line:octave*82=0.7 . | line:third*84=0.8 . line:tenth*80=0.7 . |
                 line:fourth*86=0.8 . line:octave*80=0.7 . | line:fifth*86=0.8 . line:octave*82=0.7 line:octave*70=0.6",
            )
            .plays(
                2,
                "Stabs too",
                Grid::Sixteenth,
                "line:root*88=0.7 . line:octave*84=0.7 . | stab>*88 . line:octave*80=0.7 scratch<*46 |
                 line:low_seventh*86=0.7 . line:seventh*84=0.7 . | stab>*88 . stab<*76 .",
            )
            .plays(
                3,
                "Bare",
                Grid::Sixteenth,
                "line:root*88=0.8 . . . | . . line:octave*84=0.7 . | line:low_seventh*86=0.8 . . . | . . line:seventh*82=0.7 .",
            ),
        // The other job: nothing but the backbeat, high up, with the snare and the tambourine.
        preset("Tambourine Time", "Clean")
            .pick("chord_keys", "One finger")
            .pick("chord_quality", "Major")
            .pick("play_style", "Stab")
            .pick("chord_strings", "Top 3")
            .pick("strings_kind", "Flatwound")
            .pick("pickup_select", "Bridge")
            .pick("amp_model", "Tweed")
            .pick("play_wheel", "Mute")
            .pick("play_press", "Vibrato")
            .all(&[("wah_on", 0.0), ("play_neck", 8.0), ("hand_length", 85.0), ("hand_place", 0.7), ("hand_hard", 0.8)])
            .all(&[("chord_strum", 9.0)])
            .unit("comp", &[("amount", 0.5), ("speed", 0.7)])
            .unit("spring", &[("mix", 0.2), ("decay", 1.6), ("drip", 0.2), ("tone", 0.6)])
            .all(&[("amp_drive", 0.5), ("room_mix", 0.34), ("room_size", 0.45), ("groove_feel", 4.0), ("master_volume", -2.7)])
            .plays(0, "Backbeat", Grid::Sixteenth, ". . . . | stab>*92 . . . | . . . . | stab>*92 . . .")
            .plays(1, "All four", Grid::Sixteenth, "stab>*78 . . . | stab>*90 . . . | stab>*78 . . . | stab>*90 . stab<*66 .")
            .plays(
                2,
                "Turn it round",
                Grid::Sixteenth,
                ". . . . | stab>*92 . . . | . . stab-2>*84 . | stab>*92 . chuck<*74 chuck>*82",
            )
            .plays(
                3,
                "Little fill",
                Grid::Sixteenth,
                ". . . . | stab>*92 . . line:fifth<*74=0.8 | line:sixth>*80=0.8 . line:octave>*82=1.6 . | stab>*92 . . .",
            ),
        // Late, warm and clean, the chords of a key: every finger slides in.
        preset("Silk Sheets", "Clean")
            .pick("chord_keys", "In key")
            .pick("chord_scale", "Dorian")
            .pick("chord_key", "D")
            .pick("play_style", "Slide")
            .pick("pickup_select", "Neck + Middle")
            .pick("play_wheel", "Tremolo")
            .pick("play_press", "Vibrato")
            .pick("echo_time", "1/4")
            .all(&[("wah_on", 0.0), ("play_slide", 130.0), ("hand_release", 420.0), ("hand_hard", 0.6), ("hand_place", 0.42)])
            .all(&[("chord_strum", 20.0)])
            .unit("comp", &[("amount", 0.55), ("speed", 0.35)])
            .unit("phaser", &[("rate", 0.12), ("depth", 0.55), ("feedback", 0.05), ("mix", 0.35)])
            .unit("echo", &[("send", 0.2), ("feedback", 0.4), ("tone", 0.3), ("width", 0.9)])
            .all(&[("amp_drive", 0.1), ("amp_bass", 0.45), ("strings_sustain", 0.7), ("room_mix", 0.26), ("room_size", 0.6)])
            .all(&[("groove_feel", 12.0), ("play_velocity", 0.5), ("master_volume", -3.7)])
            .plays(
                0,
                "Pull the curtain",
                Grid::Sixteenth,
                "slide>*82=7 . . . | . . . strum<:high*62=1 | strum>*76=3 . . . | slide:high>*78=3 . . .",
            )
            .plays(
                1,
                "Shake it out",
                Grid::Sixteenth,
                "slide>*82=5 . . . | . . strum<:high*66=2 . | shake:high*74=6 . . . | . . . .",
            )
            .plays(
                2,
                "Arpeggio",
                Grid::Sixteenth,
                "strum:root*78=4 . strum:fifth*66=4 . | strum:octave*72=4 . strum:tenth*76=4 . |
                 strum:octave*68=4 . strum:seventh*66=4 . | strum:fifth*66=4 . . .",
            ),
    ]
}
