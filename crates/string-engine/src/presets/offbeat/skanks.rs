//! Chords by hand: reggae, ska and dub. The patterns are there for whoever turns the groove on.

use crate::kind::Kind;
use crate::patch::{Grid, Patch};

fn preset(name: &str, category: &str) -> Patch {
    Patch::named(Kind::Offbeat, name, category)
}

pub fn all() -> Vec<Patch> {
    vec![
        // Nothing but wood and wire: thin, no springs, gone at once. It leaves the lows to the bass.
        preset("Dry Cut", "Reggae")
            .pick("chord_strings", "Top 3")
            .pick("pickup_select", "Bridge")
            .pick("dub_highpass", "500 Hz")
            .pick("play_wheel", "Tone")
            .all(&[("pickup_tone", 0.78), ("hand_length", 48.0), ("chord_strum", 6.0), ("hand_place", 0.72), ("play_noise", 0.6)])
            .unit("comp", &[("amount", 0.35), ("speed", 0.9)])
            .all(&[("amp_drive", 0.48), ("amp_treble", 0.62), ("spring_on", 0.0), ("room_mix", 0.05), ("room_size", 0.1)])
            .all(&[("groove_feel", 6.0), ("groove_vary", 0.08), ("master_clip", 0.22), ("master_volume", -0.1)])
            .plays(0, "Dry skank", Grid::Sixteenth, ". . chop>*88 . . . chop>*84 . | . . chop>*88 . . . chop>*84 .")
            .plays(
                1,
                "Scrape",
                Grid::Sixteenth,
                ". scratch<*52 chop>*88 . . scratch<*48 chop>*84 . | . scratch<*52 chop>*88 . . . double*86 .",
            )
            .plays(2, "Two and four", Grid::Sixteenth, ". . . . chop>*92 . . . | . . . . chop>*92 . . scratch<*50")
            .plays(3, "Drag", Grid::Sixteenth, ". . chop>*88 . . . chop>*84 . | . . chop-1>*84 . . . chop>*90 chop<*66"),
        // The orange box on the floor, turned slowly.
        preset("Slow Orbit", "Reggae")
            .pick("pickup_select", "Neck + Middle")
            .pick("echo_time", "1/8.")
            .all(&[("hand_length", 150.0), ("chord_strum", 13.0), ("hand_place", 0.55), ("amp_drive", 0.4)])
            .unit("comp", &[("amount", 0.55), ("speed", 0.5)])
            .unit("phaser", &[("rate", 0.32), ("depth", 0.9), ("feedback", 0.55), ("mix", 0.6)])
            .unit("echo", &[("send", 0.12), ("feedback", 0.35)])
            .all(&[("spring_mix", 0.2), ("groove_feel", 9.0), ("groove_vary", 0.08), ("master_clip", 0.2)])
            .all(&[("master_volume", 0.1)])
            .plays(0, "Orbit", Grid::Sixteenth, ". . chop>*88 . . . chop>*82 . | . . chop>*88 . . . strum>*76=2 .")
            .plays(
                1,
                "Down and up",
                Grid::Sixteenth,
                ". . chop>*88 chop<*66 . . chop>*82 chop<*62 | . . chop>*88 chop<*66 . . chop>*84 chop<*64",
            )
            .plays(
                2,
                "Long way down",
                Grid::Sixteenth,
                ". . chop>*88 . . . chop>*82 . | strum+2>*80=3.6 . . . strum>*82=3.6 . . .",
            )
            .plays(3, "Two and four", Grid::Sixteenth, ". . . . strum>*84=2 . . . | . . . . strum>*84=2 . . ."),
        // Early eighties dancehall: a transistor amp, a small room, a slap of tape. One finger.
        preset("Rub-a-Dub", "Reggae")
            .pick("chord_keys", "One finger")
            .pick("chord_quality", "m7")
            .pick("amp_model", "Solid state")
            .pick("pickup_select", "Neck + Middle")
            .pick("echo_time", "1/32.")
            .pick("strings_kind", "Steel")
            .all(&[("pickup_tone", 0.95), ("hand_length", 110.0), ("chord_strum", 4.0), ("amp_drive", 0.55), ("amp_mid", 0.35)])
            .all(&[("amp_treble", 0.76)])
            .unit("comp", &[("amount", 0.65), ("speed", 0.85)])
            .unit("echo", &[("send", 0.3), ("feedback", 0.12), ("tone", 0.25), ("wear", 0.2), ("width", 0.9)])
            .all(&[("spring_on", 0.0), ("room_mix", 0.22), ("room_size", 0.3), ("groove_vary", 0.06), ("master_clip", 0.42)])
            .all(&[("master_volume", -0.7)])
            .plays(0, "Rub", Grid::Sixteenth, "chop>*84 . . chop<*76 . . chop>*82 . | . . . . chop>*86 . . chop<*66")
            .plays(1, "Dub", Grid::Sixteenth, ". . chop>*86 . . . chop>*82 . | . . chop>*86 . . chop<*70 chop>*82 .")
            .plays(
                2,
                "Bubbling hips",
                Grid::Sixteenth,
                "chop>*88 . . chop-2<*78 . . chop>*84 . | . . chop-2>*82 . chop>*88 . . .",
            )
            .plays(3, "Three hits", Grid::Sixteenth, "chop>*88 . . chop<*80 . . chop>*86 . | . . . . . . . ."),
        // Thumb and fingers instead of a pick, and the chords of a major key. For lovers rock.
        preset("Velvet Fingers", "Reggae")
            .pick("chord_keys", "In key")
            .pick("chord_scale", "Major")
            .pick("chord_key", "C")
            .pick("play_style", "Pluck")
            .pick("strings_kind", "Flatwound")
            .pick("pickup_select", "Neck")
            .pick("amp_cab", "1x12 open")
            .pick("play_wheel", "Tremolo")
            .all(&[("pickup_tone", 0.92), ("hand_hard", 0.75), ("hand_place", 0.35), ("hand_release", 260.0)])
            .all(&[("amp_drive", 0.35)])
            .unit("comp", &[("amount", 0.5), ("speed", 0.4)])
            .all(&[("spring_mix", 0.24), ("spring_decay", 2.8), ("room_mix", 0.2), ("groove_feel", 12.0), ("amp_mic", 0.15)])
            .all(&[("master_clip", 0.35), ("master_volume", -4.7)])
            .plays(
                0,
                "Velvet",
                Grid::Sixteenth,
                ". . pluck*84=1.2 . . . pluck*78=1.2 . | . . pluck*84=1.2 . . . pluck:high*76=1.8 .",
            )
            .plays(1, "Two and four", Grid::Sixteenth, ". . . . pluck*86=2 . . . | . . . . pluck*86=2 . . pluck:high*68=0.9")
            .plays(
                2,
                "Broken",
                Grid::Sixteenth,
                "pluck:low*80=2 . pluck:high*74=2 . pluck:low*74=2 . pluck:high*76=2 . |
                 pluck:low*80=2 . pluck:high*74=2 . slide*80=4 . . .",
            ),
        // A heavy palm on a tweed amp: more wood than chord.
        preset("Woodblock", "Reggae")
            .pick("play_style", "Choke")
            .pick("chord_strings", "Low 4")
            .pick("strings_kind", "Flatwound")
            .pick("pickup_select", "Humbucker")
            .pick("amp_model", "Tweed")
            .pick("play_press", "Dig")
            .all(&[("pickup_tone", 1.0), ("chord_strum", 8.0), ("hand_place", 0.6), ("amp_drive", 0.5), ("amp_mid", 0.7)])
            .all(&[("amp_treble", 0.85)])
            .unit("comp", &[("amount", 0.5), ("speed", 0.3)])
            .all(&[("spring_mix", 0.1), ("room_mix", 0.24), ("room_size", 0.18), ("groove_feel", 5.0), ("hand_hard", 0.95)])
            .all(&[("amp_mic", 0.08), ("master_volume", 1.5)])
            .plays(0, "Knock knock", Grid::Sixteenth, ". . choke>*88 . . . choke>*82 . | . . choke>*88 . . choke<*66 choke>*84 .")
            .plays(
                1,
                "Machine",
                Grid::Sixteenth,
                "choke>*82 . choke>*66 . choke>*76 . choke>*66 . |
                 choke>*82 . choke>*66 choke<*58 choke>*76 . choke>*70 choke<*60",
            )
            .plays(2, "Clave", Grid::Sixteenth, "choke>*88 . . choke<*80 . . choke>*84 . | . . choke>*82 . choke>*86 . . .")
            .plays(3, "Two and four", Grid::Sixteenth, ". . . . choke>*90 . . . | . . . . choke>*90 . . ."),

        // 1964: an arched guitar with heavy flat strings, one microphone, a tiled room.
        preset("Sixty-Four", "Ska")
            .pick("strings_kind", "Flatwound")
            .pick("pickup_select", "Neck")
            .pick("amp_model", "Tweed")
            .pick("amp_cab", "1x12 open")
            .pick("chord_direction", "Up")
            .pick("play_wheel", "Tremolo")
            .all(&[("pickup_tone", 0.8), ("hand_length", 90.0), ("chord_strum", 9.0), ("hand_place", 0.5)])
            .all(&[("strings_sustain", 0.25), ("amp_drive", 0.42), ("amp_mid", 0.65), ("amp_treble", 0.7), ("amp_mic", 0.4)])
            .all(&[("pickup_hum", 0.12), ("spring_on", 0.0), ("room_mix", 0.42), ("room_size", 0.45), ("master_width", 0.15)])
            .all(&[("groove_feel", -2.0), ("groove_swing", 0.35), ("master_clip", 0.2), ("master_volume", 3.0)])
            .plays(0, "Swing up", Grid::Eighth, ". chop<*88 . chop<*82 | . chop<*88 . chop<*84")
            .plays(1, "Shuffle", Grid::EighthTriplet, ". . chop<*88 . . chop<*82 . . chop<*88 scratch>*50 . chop<*84")
            .plays(2, "Answer the horns", Grid::Eighth, ". chop<*88 . chop<*82 | strum>*64=1.4 strum<*56=0.6 . chop<*88")
            .plays(3, "Half", Grid::Eighth, ". . . chop<*90 | . . . chop<*90"),
        // As played, bright and quick: the second wave.
        preset("Pork Pie", "Ska")
            .pick("strings_kind", "Steel")
            .pick("pickup_select", "Bridge")
            .pick("chord_direction", "Up")
            .pick("play_wheel", "Dig")
            .all(&[("pickup_tone", 0.7), ("hand_length", 52.0), ("chord_strum", 4.0), ("hand_hard", 0.95), ("amp_drive", 0.46)])
            .all(&[("amp_treble", 0.6)])
            .unit("comp", &[("amount", 0.45), ("speed", 0.9)])
            .all(&[("spring_mix", 0.07), ("room_mix", 0.14), ("room_size", 0.25), ("groove_feel", -6.0), ("master_clip", 0.2)])
            .all(&[("master_volume", 0.5)])
            .plays(0, "Check", Grid::Eighth, ". chop<*90 . chop<*84 | . chop<*90 . chop<*86")
            .plays(1, "Double time", Grid::Sixteenth, ". . chop<*90 . . . chop<*84 . | . . chop<*90 . chop>*74 . chop<*88 .")
            .plays(2, "Down the stairs", Grid::Eighth, ". chop<*90 . chop+3<*86 | . chop+2<*88 . chop+1<*92")
            .plays(3, "Two and four", Grid::Eighth, ". . . chop<*92 | . . . chop<*92"),
        // Third wave, through a stack that is not quite all right.
        preset("Checkered Riot", "Ska")
            .pick("chord_strings", "All 6")
            .pick("chord_quality", "5")
            .pick("pickup_select", "Humbucker")
            .pick("amp_model", "British")
            .pick("amp_cab", "4x12 closed")
            .pick("play_wheel", "Mute")
            .pick("play_press", "Dig")
            .all(&[("pickup_tone", 1.0), ("hand_length", 75.0), ("chord_strum", 7.0), ("amp_drive", 0.86), ("amp_bass", 0.4)])
            .all(&[("amp_mid", 0.6), ("amp_treble", 0.65), ("spring_on", 0.0), ("room_mix", 0.16), ("groove_feel", -4.0)])
            .all(&[("master_volume", 2.2)])
            .plays(0, "Riot", Grid::Eighth, ". chop<*88 . chop<*84 | . chop<*88 . chop<*86")
            .plays(
                1,
                "Loud part",
                Grid::Eighth,
                "strum>*92 strum>*76 strum>*80 strum<*76 | strum>*88 strum<*76 strum>*82 strum<*78",
            )
            .plays(
                2,
                "Chug",
                Grid::Eighth,
                "choke:low>*86 choke:low>*74 choke:low>*78 choke:low>*74 | choke:low>*86 choke:low>*74 strum>*90 .",
            )
            .plays(3, "Hits", Grid::Eighth, "strum>*95=1.5 . . strum<*86=0.7 | . . strum>*90=1.5 ."),

        // Every chord goes round the tape. Push the wheel and the echo takes all of it.
        preset("Echo Chamber", "Dub")
            .pick("echo_time", "1/8.")
            .pick("pickup_select", "Middle")
            .pick("dub_highpass", "150 Hz")
            .pick("play_press", "Echo")
            .all(&[("hand_length", 90.0), ("amp_drive", 0.52), ("pickup_tone", 0.75), ("dub_lowpass", 5200.0)])
            .unit("comp", &[("amount", 0.45), ("speed", 0.65)])
            .unit("echo", &[("send", 0.55), ("feedback", 0.64), ("tone", 0.3), ("wear", 0.6), ("duck", 0.15), ("width", 0.7)])
            .all(&[("spring_mix", 0.22), ("spring_decay", 3.0), ("groove_feel", 8.0), ("groove_vary", 0.04)])
            .all(&[("master_clip", 0.45), ("master_volume", -3.1)])
            .plays(0, "Ask", Grid::Sixteenth, ". . chop>*88 . . . . . | . . . . . . chop>*80 .")
            .plays(1, "Skank through", Grid::Sixteenth, ". . chop>*88 . . . chop>*82 . | . . chop>*88 . . . chop>*82 .")
            .plays(2, "Throw", Grid::Sixteenth, "splash>*92 . . . . . . . | . . . . chop-2>*78 . chop-1>*82 .")
            .plays(3, "Once", Grid::Sixteenth, ". . . . chop>*92 . . . | . . . . . . . ."),
        // The tank is on the floor, and somebody keeps walking into it.
        preset("Kicked Tank", "Dub")
            .pick("play_style", "Splash")
            .pick("chord_strings", "Top 3")
            .pick("pickup_select", "Middle + Bridge")
            .pick("dub_highpass", "250 Hz")
            .pick("play_wheel", "Tone")
            .all(&[("pickup_tone", 0.8), ("hand_length", 60.0), ("amp_drive", 0.45)])
            .unit("spring", &[("mix", 0.4), ("decay", 4.2), ("drip", 0.85), ("tone", 0.6)])
            .all(&[("room_mix", 0.08), ("groove_feel", 6.0), ("groove_vary", 0.04), ("master_volume", -8.8)])
            .plays(0, "Kick on four", Grid::Sixteenth, ". . chop>*84 . . . chop>*78 . | . . chop>*84 . splash>*92 . . .")
            .plays(1, "Thunder", Grid::Sixteenth, "splash>*96 . . . . . . . | . . . . . . . .")
            .plays(2, "Wet skank", Grid::Sixteenth, ". . splash>*84 . . . chop>*78 . | . . splash>*84 . . . double*80 .")
            .plays(
                3,
                "Scratch the tank",
                Grid::Sixteenth,
                "scratch>*70 . . scratch<*60 . . splash>*88 . | . . scratch>*66 . . . . .",
            ),
        // The big knob is most of the way round: a skank behind a door, from the next yard.
        preset("Next Yard", "Dub")
            .pick("chord_keys", "One finger")
            .pick("chord_quality", "Minor")
            .pick("dub_highpass", "1 kHz")
            .pick("echo_time", "1/4T")
            .pick("chord_strings", "Top 3")
            .pick("pickup_select", "Middle + Bridge")
            .all(&[("pickup_tone", 1.0), ("hand_length", 65.0), ("dub_lowpass", 4200.0), ("amp_drive", 0.5)])
            .unit("comp", &[("amount", 0.6), ("speed", 0.8)])
            .unit("echo", &[("send", 0.4), ("feedback", 0.55), ("tone", 0.7), ("wear", 0.7), ("width", 0.9)])
            .unit("trem", &[("hz", 3.2), ("depth", 0.35)])
            .all(&[("spring_mix", 0.3), ("spring_tone", 0.8), ("room_mix", 0.3), ("room_size", 0.7), ("groove_vary", 0.06)])
            .all(&[("master_volume", -0.4)])
            .plays(0, "Over the wall", Grid::Sixteenth, ". . chop>*88 . . . chop>*82 . | . . chop>*88 . . . double*84 .")
            .plays(
                1,
                "Gone again",
                Grid::Sixteenth,
                ". . chop>*88 . . . . . | . . . . . . . . | . . . . . . double*84 . | . . chop>*80 . . . . .",
            )
            .plays(
                2,
                "Sixteenths",
                Grid::Sixteenth,
                "scratch>*70 scratch<*52 chop>*86 scratch<*50 scratch>*62 scratch<*50 chop>*82 scratch<*50",
            ),
    ]
}
