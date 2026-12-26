//! One finger is a chord, and the player starts by itself.

use crate::kind::Kind;
use crate::patch::{Grid, Patch};

fn preset(name: &str, chord: &str) -> Patch {
    let patch = Patch::named(Kind::Offbeat, name, "Grooves").on(&["groove"]);
    patch.pick("chord_keys", "One finger").pick("chord_quality", chord)
}

pub fn all() -> Vec<Patch> {
    vec![
        // The one everybody means. About 76 bpm.
        preset("Roots Skank", "Minor")
            .all(&[("groove_feel", 7.0), ("groove_vary", 0.1), ("groove_ghosts", 0.35), ("hand_length", 95.0)])
            .all(&[("chord_strum", 10.0)])
            .unit("comp", &[("amount", 0.4), ("speed", 0.6)])
            .unit("echo", &[("send", 0.1), ("feedback", 0.35)])
            .pick("echo_time", "1/8.")
            .all(&[("amp_drive", 0.4), ("spring_mix", 0.16), ("master_clip", 0.2), ("master_volume", -1.1)])
            .plays(0, "Skank", Grid::Sixteenth, ". . chop>*88 . . . chop>*82 . | . . chop>*88 . . . double*84 .")
            .plays(
                1,
                "Down and up",
                Grid::Sixteenth,
                ". . chop>*88 chop<*64 . . chop>*82 chop<*60 | . . chop>*88 chop<*64 . . chop>*84 .",
            )
            .plays(
                2,
                "Turnaround",
                Grid::Sixteenth,
                ". . chop>*88 . . scratch<*45 chop>*82 . | . . chop-2>*84 chop-2<*60 . . chop-1>*86 chop-1<*62",
            )
            .plays(3, "Two and four", Grid::Sixteenth, ". . . . chop>*92 . . . | . . . . chop>*92 . . .")
            .plays(
                4,
                "With the bass",
                Grid::Sixteenth,
                "line:root*80=1.7 . chop>*86 . line:fifth*74=1.7 . chop>*82 . |
                 line:low_seventh*78=1.7 . chop>*86 . . line:low_seventh*66=0.9 chop>*84 .",
            )
            .plays(
                5,
                "Restless hand",
                Grid::Sixteenth,
                "scratch>*50 scratch<*38 chop>*88 scratch<*40 scratch>*46 scratch<*38 chop>*82 . |
                 scratch>*50 scratch<*38 chop>*88 scratch<*40 scratch>*46 . double*84 .",
            )
            .plays(
                6,
                "Drop out",
                Grid::Sixteenth,
                ". . chop>*88 . . . chop>*82 . | . . . . . . . . | . . . . . . double*80 . | . . . . . . splash>*90 .",
            )
            .plays(7, "Let it ring", Grid::Sixteenth, ". . . . strum>*84=2.6 . . . | . . . . strum>*84=2.6 . . ."),
        // Late seventies: every skank is a chk-a, clean and wiry. About 80 bpm.
        preset("Chk-a Rockers", "m7")
            .pick("amp_model", "Solid state")
            .pick("pickup_select", "Middle + Bridge")
            .pick("strings_kind", "Steel")
            .pick("dub_highpass", "150 Hz")
            .pick("play_wheel", "Tone")
            .all(&[("pickup_tone", 0.92), ("hand_length", 70.0), ("chord_strum", 7.0), ("hand_place", 0.7), ("amp_treble", 0.7)])
            .all(&[("groove_feel", 4.0), ("groove_vary", 0.12), ("groove_ghosts", 0.55), ("groove_swing", 0.12)])
            .unit("comp", &[("amount", 0.6), ("speed", 0.9)])
            .all(&[("spring_mix", 0.08), ("room_mix", 0.16), ("room_size", 0.25), ("amp_drive", 0.55), ("master_clip", 0.95)])
            .all(&[("master_volume", -6.6)])
            .plays(0, "Rockers", Grid::Sixteenth, ". . double*86 . . . double*82 . | . . double*88 . . . chop>*86 chop<*64")
            .plays(
                1,
                "Rolling",
                Grid::Sixteenth,
                "scratch>*52 . double*86 . scratch>*48 . double*82 . |
                 scratch>*52 . double*86 . scratch>*50 scratch<*40 chop>*88 .",
            )
            .plays(
                2,
                "Up to it",
                Grid::Sixteenth,
                ". . double*86 . . . double*82 . | . . chop-2>*86 chop-2<*62 . . chop-1>*88 chop-1<*66",
            )
            .plays(3, "Two and four", Grid::Sixteenth, ". . . scratch<*56 chop>*92 . . . | . . . scratch<*56 chop>*92 . . .")
            .plays(
                4,
                "Answer",
                Grid::Sixteenth,
                ". . double*86 . . . double*82 . | . . double*86 . line:fifth*62=0.9 line:seventh*58=0.9 line:octave*66=1.8 .",
            ),
        // Suits and pork pie hats: up on every "and", a little ahead. About 134 bpm.
        preset("Two-Tone Runner", "Major")
            .pick("chord_strings", "Top 3")
            .pick("chord_direction", "Up")
            .pick("strings_kind", "Steel")
            .pick("pickup_select", "Middle + Bridge")
            .pick("amp_model", "British")
            .pick("play_wheel", "Dig")
            .all(&[("pickup_tone", 1.0), ("hand_length", 62.0), ("chord_strum", 5.0), ("hand_hard", 0.92), ("amp_drive", 0.45)])
            .all(&[("groove_feel", -5.0), ("groove_vary", 0.05), ("groove_ghosts", 0.4), ("amp_treble", 0.72)])
            .all(&[("amp_bass", 0.15), ("spring_on", 0.0), ("room_mix", 0.2), ("master_clip", 0.2), ("master_volume", 3.9)])
            .plays(0, "Runner", Grid::Eighth, ". chop<*90 . chop<*84 | . chop<*90 . chop<*86")
            .plays(
                1,
                "Muted downs",
                Grid::Eighth,
                "scratch>*56 chop<*90 scratch>*50 chop<*84 | scratch>*56 chop<*90 scratch>*50 chop<*88",
            )
            .plays(2, "Up the stairs", Grid::Eighth, ". chop<*88 . chop<*84 | . chop-2<*88 . chop-1<*92")
            .plays(3, "Half", Grid::Eighth, ". . . chop<*92 | . . . chop<*92")
            .plays(
                4,
                "Stop time",
                Grid::Eighth,
                "chop>*96 . . . | . . . chop<*86 | chop>*96 . . . | . chop<*84 . chop<*92",
            )
            .plays(
                5,
                "Skip",
                Grid::Sixteenth,
                ". . chop<*90 . . . chop<*82 . | . . chop<*90 . scratch>*52 scratch<*44 chop<*88 .",
            ),
        // 1967: slower than ska, the guitar chops and doubles the bass. About 88 bpm.
        preset("Rocksteady Sunday", "Major")
            .pick("strings_kind", "Flatwound")
            .pick("pickup_select", "Neck + Middle")
            .pick("amp_model", "Tweed")
            .pick("amp_cab", "1x12 open")
            .pick("play_wheel", "Tremolo")
            .all(&[("pickup_tone", 0.88), ("hand_length", 130.0), ("chord_strum", 14.0), ("hand_place", 0.45)])
            .all(&[("hand_mute", 0.06), ("amp_drive", 0.4), ("amp_treble", 0.62), ("spring_mix", 0.12), ("room_mix", 0.26)])
            .all(&[("room_size", 0.22), ("groove_feel", 5.0), ("groove_swing", 0.2), ("groove_vary", 0.1), ("play_neck", 3.0)])
            .all(&[("amp_mic", 0.12), ("master_volume", 2.3)])
            .plays(
                0,
                "Stroll",
                Grid::Sixteenth,
                "line:root*82=1.7 . chop>*86 . . . chop>*80 . | line:third*78=1.7 . chop>*86 . line:fifth*78=1.7 . chop>*82 .",
            )
            .plays(1, "Only chops", Grid::Sixteenth, ". . chop>*86 . . . chop>*80 . | . . chop>*86 . . scratch<*44 chop>*82 .")
            .plays(
                2,
                "Walk up",
                Grid::Sixteenth,
                "line:root*84=1.7 . line:second*78=1.7 . line:third*80=1.7 . line:fifth*84=1.7 . |
                 line:sixth*80=1.7 . chop>*84 . . . strum:high<*74=2 .",
            )
            .plays(
                3,
                "Bass line",
                Grid::Sixteenth,
                "line:root*84=2.6 . . line:root*72=0.8 line:third*80=1.7 . line:fifth*82=1.7 . |
                 . . line:sixth*78=1.7 . line:fifth*80=2.6 . . .",
            ),
        // Slow and close, after midnight. About 72 bpm.
        preset("Lovers Lane", "maj7")
            .pick("pickup_select", "Neck + Middle")
            .pick("echo_time", "1/4")
            .pick("play_press", "Tremolo")
            .all(&[("pickup_tone", 0.72), ("hand_length", 170.0), ("hand_hard", 0.62), ("hand_place", 0.42)])
            .all(&[("chord_strum", 16.0)])
            .unit("comp", &[("amount", 0.55), ("speed", 0.75)])
            .unit("phaser", &[("rate", 0.16), ("depth", 0.45), ("feedback", 0.1), ("mix", 0.4)])
            .unit("echo", &[("send", 0.16), ("feedback", 0.3), ("tone", 0.3)])
            .all(&[("amp_drive", 0.42), ("amp_treble", 0.6), ("spring_mix", 0.2), ("spring_decay", 2.6), ("room_mix", 0.18)])
            .all(&[("groove_feel", 11.0), ("groove_vary", 0.08), ("play_slide", 120.0), ("master_clip", 0.28)])
            .all(&[("master_volume", 2.1)])
            .plays(0, "Slow dance", Grid::Sixteenth, ". . chop>*80 . . . chop>*76 . | . . chop>*80 . . . slide:high>*78=1.8 .")
            .plays(
                1,
                "Sweet talk",
                Grid::Sixteenth,
                ". . chop>*80 . line:tenth*66=0.9 line:octave*62=0.9 chop>*76 . |
                 . . chop>*80 . line:octave*70=0.9 line:seventh*64=0.9 line:fifth*66=1.8 .",
            )
            .plays(2, "Goodnight", Grid::Sixteenth, ". . chop>*80 . . . chop>*76 . | rake>*78=7.5 . . . . . . .")
            .plays(3, "Fingertips", Grid::Sixteenth, ". . . . pluck*84=1.6 . . . | . . . . pluck*84=1.6 . . pluck:high*66=0.8"),
        // The engineer plays too: chords come and go, the echo stays. About 70 bpm.
        preset("Dub Station", "Minor")
            .pick("echo_time", "1/8.")
            .pick("dub_highpass", "250 Hz")
            .pick("play_press", "Tone")
            .unit("comp", &[("amount", 0.45), ("speed", 0.7)])
            .unit("echo", &[("send", 0.36), ("feedback", 0.62), ("tone", 0.35), ("wear", 0.55), ("duck", 0.3), ("width", 0.6)])
            .all(&[("spring_mix", 0.3), ("spring_decay", 3.0), ("spring_drip", 0.65), ("amp_drive", 0.48), ("hand_length", 80.0)])
            .all(&[("groove_feel", 8.0), ("groove_vary", 0.06), ("master_clip", 0.95), ("master_volume", -10.6)])
            .plays(
                0,
                "Come and go",
                Grid::Sixteenth,
                ". . chop>*88 . . . chop>*82 . | . . . . . . . . | . . chop>*86 . . . . . | . . . . . . splash>*92 .",
            )
            .plays(1, "All of it", Grid::Sixteenth, ". . chop>*88 . . . chop>*82 . | . . chop>*88 . . . double*84 .")
            .plays(
                2,
                "Kick the tank",
                Grid::Sixteenth,
                "splash>*94 . . . . . . . | . . . . . . chop>*74 chop<*58 | . . . . . . . . | . . double*84 . splash>*90 . . .",
            )
            .plays(3, "One hit", Grid::Sixteenth, ". . . . . . chop>*92 . | . . . . . . . . | . . . . . . . . | . . . . . . . ."),
        // Four on the floor under it, palm on the beat. About 74 bpm.
        preset("Steppers March", "Minor")
            .pick("chord_strings", "Middle 4")
            .pick("pickup_select", "Humbucker")
            .pick("amp_model", "British")
            .pick("amp_cab", "4x12 closed")
            .pick("play_wheel", "Mute")
            .pick("echo_time", "1/16")
            .all(&[("pickup_tone", 0.9), ("hand_length", 85.0), ("amp_drive", 0.5), ("amp_bass", 0.35), ("amp_mid", 0.6)])
            .unit("phaser", &[("rate", 0.22), ("depth", 0.75), ("feedback", 0.3), ("mix", 0.45)])
            .unit("echo", &[("send", 0.14), ("feedback", 0.3), ("tone", 0.3)])
            .all(&[("groove_feel", 3.0), ("groove_vary", 0.06), ("spring_mix", 0.14), ("master_volume", 4.1)])
            .plays(
                0,
                "March",
                Grid::Sixteenth,
                "choke:low>*78=0.8 . chop>*88 . choke:low>*74=0.8 . chop>*84 . |
                 choke:low>*78=0.8 . chop>*88 . choke:low>*74=0.8 . double*84 .",
            )
            .plays(
                1,
                "Double up",
                Grid::Sixteenth,
                "choke:low>*78=0.8 . double*86 . choke:low>*74=0.8 . double*84 . |
                 choke:low>*78=0.8 . double*86 . chop>*88 chop<*62 chop>*84 .",
            )
            .plays(
                2,
                "Alarm",
                Grid::Sixteenth,
                "choke:low>*78=0.8 . chop>*88 . choke:low>*74=0.8 . chop>*84 . | tremolo:high*82=7.6 . . . . . . .",
            )
            .plays(3, "Bare", Grid::Sixteenth, ". . chop>*90 . . . chop>*86 . | . . chop>*90 . . . chop>*86 ."),
        // One guitar for two: the picking hand runs through, muted, and skanks on its way. About 84 bpm.
        preset("Pick and Skank", "m7")
            .pick("amp_model", "Solid state")
            .pick("pickup_select", "Neck + Middle")
            .pick("echo_time", "1/16.")
            .pick("play_wheel", "Mute")
            .all(&[("pickup_tone", 0.9), ("hand_length", 75.0), ("hand_mute", 0.1), ("hand_place", 0.66), ("chord_strum", 8.0)])
            .unit("comp", &[("amount", 0.6), ("speed", 0.85)])
            .unit("echo", &[("send", 0.16), ("feedback", 0.25), ("width", 0.8)])
            .all(&[("groove_feel", 3.0), ("groove_vary", 0.08), ("spring_on", 0.0), ("room_mix", 0.14), ("amp_drive", 0.52)])
            .all(&[("master_clip", 0.42), ("master_volume", -0.4)])
            .plays(
                0,
                "Weave",
                Grid::Sixteenth,
                "line:root*82=0.9 line:root*64=0.8 chop>*84 . line:fifth*78=0.9 line:seventh*70=0.8 chop>*80 . |
                 line:root*82=0.9 line:root*64=0.8 chop>*84 . line:third*78=0.9 line:fourth*72=0.8
                 chop>*82 line:low_seventh*66=0.8",
            )
            .plays(
                1,
                "High road",
                Grid::Sixteenth,
                "line:octave*80=0.9 line:seventh*68=0.8 chop>*82 . line:fifth*76=0.9 line:seventh*68=0.8 chop>*80 . |
                 line:octave*80=0.9 line:tenth*74=0.8 chop>*82 . line:octave*78=0.9 line:seventh*70=0.8 line:fifth*74=1.6 .",
            )
            .plays(
                2,
                "Run back",
                Grid::Sixteenth,
                "line:root*82=0.9 line:root*64=0.8 chop>*84 . . . chop>*80 . |
                 line:octave*82=0.9 line:seventh*72=0.9 line:fifth*76=0.9 line:fourth*70=0.9
                 line:third*78=0.9 line:second*70=0.9 line:low_seventh*78=0.9 line:below*74=0.9",
            )
            .plays(
                3,
                "Only the line",
                Grid::Sixteenth,
                "line:root*84=0.9 line:root*66=0.8 . . line:fifth*78=0.9 line:seventh*70=0.8 . . |
                 line:root*82=0.9 line:root*66=0.8 . . line:third*78=0.9 line:fourth*72=0.8 . line:low_seventh*68=0.8",
            ),
    ]
}
