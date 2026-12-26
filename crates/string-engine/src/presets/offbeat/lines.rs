//! Single notes, slow chords, and things that are hardly a guitar any more.

use crate::kind::Kind;
use crate::patch::{Grid, Patch};

fn preset(name: &str, category: &str) -> Patch {
    Patch::named(Kind::Offbeat, name, category)
}

pub fn all() -> Vec<Patch> {
    vec![
        // The second guitar of every roots record: the bass line, an octave up, muted.
        preset("Under the Bass", "Lines")
            .pick("chord_keys", "Single notes")
            .pick("play_style", "Line")
            .pick("strings_kind", "Flatwound")
            .pick("pickup_select", "Neck + Middle")
            .pick("play_wheel", "Tone")
            .all(&[("play_neck", 3.0), ("hand_mute", 0.12), ("hand_place", 0.55), ("pickup_tone", 0.88), ("amp_treble", 0.72)])
            .all(&[("amp_drive", 0.45)])
            .unit("comp", &[("amount", 0.55), ("speed", 0.85)])
            .all(&[("spring_mix", 0.1), ("room_mix", 0.1), ("groove_feel", 4.0), ("hand_hard", 0.88), ("master_clip", 0.35)])
            .all(&[("master_volume", -1.9)])
            .plays(
                0,
                "Lion walk",
                Grid::Sixteenth,
                "line:root*88=1.8 . . line:root*70=0.8 line:third*80=1.8 . line:fifth*82=1.8 . |
                 . . line:low_seventh*78=1.8 . line:root*84=2.6 . . .",
            )
            .plays(
                1,
                "Step down",
                Grid::Sixteenth,
                "line:octave*86=1.8 . line:seventh*78=1.8 . line:fifth*82=1.8 . line:fourth*76=1.8 . |
                 line:third*82=1.8 . line:second*74=0.9 line:third*78=0.9 line:root*86=2.6 . . .",
            )
            .plays(
                2,
                "Bubbling",
                Grid::Sixteenth,
                "line:root*86=0.9 line:root*66=0.8 line:root*74=0.9 . line:third*80=0.9 line:third*64=0.8 line:fourth*76=0.9 . |
                 line:fifth*84=0.9 line:fifth*66=0.8 line:fourth*74=0.9 . line:third*78=0.9 .
                 line:low_seventh*76=0.9 line:below*68=0.8",
            )
            .plays(
                3,
                "One and three",
                Grid::Sixteenth,
                "line:root*88=3 . . . . . . . | line:fifth*82=1.8 . line:low_seventh*76=1.8 . . . . .",
            ),
        // High on the neck, sweet and quick, notes that overlap are hammered or slid.
        preset("Treasure Picker", "Lines")
            .pick("chord_keys", "Single notes")
            .pick("play_style", "Strum")
            .pick("play_legato", "By interval")
            .pick("pickup_select", "Middle + Bridge")
            .pick("amp_model", "Tweed")
            .pick("echo_time", "1/16.")
            .pick("play_wheel", "Vibrato")
            .all(&[("play_neck", 9.0), ("pickup_tone", 1.0), ("hand_place", 0.58), ("hand_length", 200.0), ("play_slide", 60.0)])
            .all(&[("amp_drive", 0.38)])
            .unit("comp", &[("amount", 0.55), ("speed", 0.45)])
            .unit("echo", &[("send", 0.14), ("feedback", 0.25)])
            .all(&[("amp_treble", 0.72), ("spring_mix", 0.24), ("room_mix", 0.16), ("strings_sustain", 0.6)])
            .all(&[("groove_swing", 0.2), ("strings_bright", 0.65), ("master_volume", -1.0)])
            .plays(
                0,
                "Skylark",
                Grid::Sixteenth,
                "strum:octave*84=0.9 strum:tenth*72=0.9 strum:octave*78=0.9 strum:seventh*70=0.9
                 strum:fifth*80=1.8 . strum:third*74=0.9 strum:fourth*68=0.9 |
                 strum:fifth*82=2.6 . . strum:seventh*70=0.9 slide:octave*84=3.6 . . .",
            )
            .plays(
                1,
                "Trills",
                Grid::Sixteenth,
                "tremolo:tenth*76=3.7 . . . strum:octave*80=1.8 . strum:seventh*74=1.8 . |
                 tremolo:fifth*76=3.7 . . . strum:third*78=1.8 . strum:root*80=1.8 .",
            )
            .plays(
                2,
                "Answer",
                Grid::Sixteenth,
                ". . . . . . . . | strum:fifth*78=0.9 strum:sixth*72=0.9 strum:octave*84=1.8 . slide:tenth*82=3.6 . . .",
            ),
        // Wide water: nothing but springs, and a wrist that never rests.
        preset("Reef Break", "Lines")
            .pick("chord_keys", "Single notes")
            .pick("play_style", "Tremolo")
            .pick("strings_kind", "Flatwound")
            .pick("pickup_select", "Middle + Bridge")
            .pick("amp_cab", "2x12 open")
            .pick("play_wheel", "Tremolo")
            .all(&[("pickup_tone", 0.72), ("hand_place", 0.6), ("hand_hard", 0.9), ("hand_mute", 0.05), ("amp_drive", 0.55)])
            .all(&[("amp_treble", 0.52)])
            .unit("comp", &[("amount", 0.7), ("speed", 0.8)])
            .unit("spring", &[("mix", 0.42), ("decay", 3.4), ("drip", 0.75), ("tone", 0.65)])
            .all(&[("room_mix", 0.1), ("play_vibrato", 0.15), ("groove_feel", -2.0), ("master_clip", 0.35)])
            .all(&[("master_volume", -3.2)])
            .plays(
                0,
                "Set wave",
                Grid::Sixteenth,
                "tremolo:root*86=3.8 . . . tremolo:third*80=3.8 . . . |
                 tremolo:fifth*86=3.8 . . . tremolo:fourth*80=1.9 . tremolo:third*80=1.9 .",
            )
            .plays(
                1,
                "Undertow",
                Grid::Sixteenth,
                "line:root*88=1.8 . line:root*70=0.9 line:root*66=0.9 line:third*80=1.8 . line:fourth*78=1.8 . |
                 line:fifth*86=1.8 . line:fourth*76=1.8 . line:third*80=1.8 . line:low_seventh*78=1.8 .",
            )
            .plays(
                2,
                "Over the falls",
                Grid::Sixteenth,
                "tremolo:octave*88=7.7 . . . . . . . | slide:fifth*84=3.6 . . . slide:root*84=3.6 . . .",
            ),
        // Last dance: let it ring, the amp does the rest.
        preset("Moon over Harbour", "Slow")
            .pick("play_style", "Strum")
            .pick("chord_strings", "All 6")
            .pick("strings_kind", "Flatwound")
            .pick("pickup_select", "Neck")
            .pick("play_wheel", "Tremolo")
            .all(&[("play_neck", 2.0), ("pickup_tone", 0.75), ("hand_place", 0.4), ("hand_hard", 0.62), ("chord_strum", 34.0)])
            .all(&[("hand_release", 400.0)])
            .unit("trem", &[("hz", 4.6), ("depth", 0.62)])
            .all(&[("amp_drive", 0.45), ("amp_sag", 0.5), ("amp_treble", 0.62), ("spring_mix", 0.28), ("spring_decay", 3.2)])
            .all(&[("room_mix", 0.18), ("groove_feel", 8.0), ("play_velocity", 0.55), ("master_clip", 0.2)])
            .all(&[("master_volume", 0.4)])
            .plays(
                0,
                "Sway",
                Grid::EighthTriplet,
                "strum:low>*82=3 . . strum:high>*72=3 . strum:high<*60=1 strum:low>*78=3 . . strum:high>*72=3 . .",
            )
            .plays(
                1,
                "Harbour lights",
                Grid::EighthTriplet,
                "line:root*80=3 pluck:high*66=2 pluck:high*62=1 line:fifth*76=3 pluck:high*66=2 pluck:high*62=1 |
                 rake>*80=6 . . . . .",
            )
            .plays(2, "One a bar", Grid::EighthTriplet, "rake>*84=12 . . . . . . . . . . ."),
        // The pick falls from string to string; the echo catches what it drops. The chords of a key.
        preset("Falling Water", "Slow")
            .pick("chord_keys", "In key")
            .pick("play_style", "Rake")
            .pick("chord_strings", "All 6")
            .pick("strings_kind", "Steel")
            .pick("echo_time", "1/8.")
            .pick("pickup_select", "Neck + Middle")
            .all(&[("chord_strum", 42.0), ("chord_accent", 0.1), ("hand_release", 900.0), ("pickup_tone", 0.9)])
            .all(&[("strings_sustain", 0.7), ("amp_drive", 0.1)])
            .unit("comp", &[("amount", 0.55), ("speed", 0.4)])
            .unit("echo", &[("send", 0.34), ("feedback", 0.5), ("tone", 0.6), ("wear", 0.45), ("width", 0.9), ("duck", 0.1)])
            .unit("phaser", &[("rate", 0.1), ("depth", 0.5), ("feedback", 0.1), ("mix", 0.35)])
            .all(&[("spring_mix", 0.16), ("room_mix", 0.24), ("room_size", 0.6), ("master_volume", -1.1)])
            .plays(0, "Falls", Grid::Sixteenth, "rake>*82=8 . . . . . . . | rake>*76=8 . . . . . . harmonic:high*60=1")
            .plays(
                1,
                "Up the river",
                Grid::Sixteenth,
                "strum:root*80=4 strum:third*66=4 strum:fifth*70=4 strum:octave*74=4
                 strum:tenth*80=4 strum:octave*68=4 strum:fifth*66=4 strum:third*64=4",
            )
            .plays(
                2,
                "Drops",
                Grid::Sixteenth,
                "harmonic:high*80=6 . . strum:octave*66=2 . . strum:fifth*64=2 . | . . harmonic:low*74=6 . . . . .",
            ),
        // Bells from behind the speakers.
        preset("Ghost Bells", "Odd")
            .pick("chord_keys", "One finger")
            .pick("chord_quality", "sus4")
            .pick("play_style", "Harmonic")
            .pick("strings_kind", "Steel")
            .pick("pickup_select", "Bridge")
            .pick("echo_time", "1/4T")
            .pick("dub_highpass", "250 Hz")
            .all(&[("play_neck", 7.0), ("chord_strum", 60.0), ("hand_release", 1000.0), ("pickup_tone", 1.0)])
            .all(&[("strings_sustain", 0.9), ("strings_bright", 0.9)])
            .unit("comp", &[("amount", 0.8), ("speed", 0.6)])
            .unit("echo", &[("send", 0.5), ("feedback", 0.5), ("tone", 0.8), ("wear", 0.75), ("width", 1.0), ("duck", 0.0)])
            .all(&[("spring_mix", 0.35), ("spring_decay", 3.8), ("room_mix", 0.4), ("room_size", 0.9), ("play_vibrato", 0.2)])
            .all(&[("master_volume", -8.0)])
            .plays(0, "Toll", Grid::EighthTriplet, "harmonic*84=6 . . . . . | harmonic:high*72=3 . . harmonic:low*66=3 . .")
            .plays(
                1,
                "Swarm",
                Grid::EighthTriplet,
                "harmonic:high*76=2 harmonic:low*66=2 . harmonic:high*72=2 . harmonic:low*66=2",
            )
            .plays(2, "Far off", Grid::Eighth, "harmonic>*80=8 . . . . . . . | . . . . . . . ."),
        // A dub siren made of a guitar: chopped to pieces, fed back, and bent an octave with the wheel.
        preset("Siren Song", "Odd")
            .pick("chord_keys", "Single notes")
            .pick("play_style", "Strum")
            .pick("pickup_select", "Humbucker")
            .pick("amp_model", "British")
            .pick("play_legato", "Slide")
            .pick("echo_time", "1/8.")
            .pick("trem_rate", "1/16")
            .pick("play_press", "Vibrato")
            .all(&[("pickup_tone", 1.0), ("play_bend", 12.0), ("play_slide", 420.0), ("amp_drive", 0.95), ("hand_release", 60.0)])
            .all(&[("strings_sustain", 1.0)])
            .unit("comp", &[("amount", 0.9), ("speed", 0.8)])
            .unit("trem", &[("sync", 1.0), ("depth", 1.0), ("shape", 0.9)])
            .unit("echo", &[("send", 0.45), ("feedback", 0.52), ("tone", 0.45), ("wear", 0.6), ("width", 0.8)])
            .all(&[("spring_mix", 0.24), ("master_volume", -4.4)])
            .plays(0, "Alarm", Grid::Eighth, "slide:octave*88=2 . slide:fifth*84=2 . | slide:octave*88=2 . slide:fifth*84=2 .")
            .plays(
                1,
                "Fall",
                Grid::Eighth,
                "strum:octave*90=1 strum:seventh*84=1 strum:sixth*84=1 strum:fifth*84=1 |
                 strum:fourth*82=1 strum:third*82=1 strum:second*80=1 strum:root*84=1",
            )
            .plays(2, "Pull up", Grid::Eighth, "slide:octave*92=4 . . . | . . . ."),
    ]
}
