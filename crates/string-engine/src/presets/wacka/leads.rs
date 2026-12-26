//! Single notes, fuzz, and guitars that would rather be something else.

use crate::kind::Kind;
use crate::patch::{Grid, Patch};

fn preset(name: &str, category: &str) -> Patch {
    Patch::named(Kind::Wacka, name, category)
}

pub fn all() -> Vec<Patch> {
    vec![
        // Wah into fuzz: it sings, and the wheel is the foot.
        preset("Fuzz Sermon", "Leads")
            .pick("chord_keys", "Single notes")
            .pick("play_style", "Strum")
            .pick("play_legato", "By interval")
            .pick("wah_motion", "Touch")
            .pick("pickup_select", "Humbucker")
            .pick("amp_model", "British")
            .pick("amp_cab", "4x12 closed")
            .pick("echo_time", "1/8.")
            .pick("play_press", "Vibrato")
            .all(&[("wah_pedal", 0.25), ("wah_depth", 0.95), ("wah_reso", 0.72), ("wah_foot", 90.0), ("play_slide", 70.0)])
            .all(&[("play_vibrato", 0.3)])
            .unit("fuzz", &[("gain", 0.78), ("tone", 0.52)])
            .unit("echo", &[("send", 0.2), ("feedback", 0.35), ("width", 0.6)])
            .all(&[("amp_drive", 0.55), ("strings_sustain", 0.9), ("hand_release", 130.0), ("room_mix", 0.2), ("room_size", 0.5)])
            .all(&[("groove_swing", 0.2), ("wah_heel", 350.0), ("wah_toe", 2600.0), ("master_volume", -9.4)])
            .plays(
                0,
                "Preach",
                Grid::Sixteenth,
                "bend:fifth*90=3.6 . . . | strum:fourth*78=0.9 strum:third*82=0.9 strum:root*84=1.8 . |
                 . . strum:low_seventh*78=0.9 strum:root*82=0.9 | bend:third*88=3.6 . . .",
            )
            .plays(
                1,
                "Amen",
                Grid::Sixteenth,
                "bend:octave*94=5.6 . . . | . . strum:seventh*82=1.8 . | bend:octave*92=2.6 . . strum:seventh*78=0.9 |
                 strum:fifth*84=1.8 . strum:fourth*78=1.8 .",
            )
            .plays(
                2,
                "Low",
                Grid::Sixteenth,
                "rake:root*90=2.6 . . strum:third*80=0.9 | strum:fourth*84=1.8 . strum:third*78=0.9 strum:root*82=0.9 |
                 . . strum:low_seventh*82=1.8 . | strum:root*88=3.6 . . .",
            ),
        // Every note says "wow". Play slowly.
        preset("Talking Wire", "Leads")
            .pick("chord_keys", "Single notes")
            .pick("play_style", "Quack")
            .pick("wah_motion", "Pedal")
            .pick("pickup_select", "Middle + Bridge")
            .pick("echo_time", "1/16.")
            .pick("play_press", "Vibrato")
            .all(&[("wah_pedal", 0.26), ("wah_reso", 0.75), ("wah_heel", 320.0), ("wah_toe", 2500.0), ("play_neck", 5.0)])
            .all(&[("strings_sustain", 0.75)])
            .unit("comp", &[("amount", 0.8), ("speed", 0.5)])
            .unit("echo", &[("send", 0.14), ("feedback", 0.25), ("width", 0.6)])
            .all(&[("amp_drive", 0.78), ("hand_release", 120.0), ("room_mix", 0.14), ("groove_feel", 6.0)])
            .all(&[("master_volume", -4.2)])
            .plays(
                0,
                "Conversation",
                Grid::Sixteenth,
                "quack:root*88=3 . . . | quack:third*82=2 . quack:fourth*80=1.8 . | quack:fifth*90=4 . . . |
                 . . quack:low_seventh*80=1.8 .",
            )
            .plays(
                1,
                "Question",
                Grid::Sixteenth,
                "quack:root*84=1.8 . quack:root*72=1.8 . | quack:third*84=1.8 . . . | bend:fifth*90=5 . . . | . . . .",
            )
            .plays(
                2,
                "Gossip",
                Grid::Sixteenth,
                "quack:octave*84=1.8 . quack:seventh*78=1.8 . | quack:octave*84=1.8 . quack:fifth*78=1.8 . |
                 quack:sixth*84=1.8 . quack:fifth*78=1.8 . | quack:third*84=1.8 . quack:root*86=1.8 .",
            ),
        // Muted sixteenths through an envelope filter, one note at a time.
        preset("Duck Line", "Leads")
            .pick("chord_keys", "Single notes")
            .pick("play_style", "Line")
            .pick("wah_model", "Envelope")
            .pick("wah_motion", "Pedal")
            .pick("pickup_select", "Neck + Middle")
            .pick("play_wheel", "Mute")
            .all(&[("wah_pedal", 0.12), ("wah_depth", 0.75), ("wah_reso", 0.65), ("wah_heel", 260.0), ("wah_toe", 2400.0)])
            .all(&[("wah_foot", 55.0)])
            .unit("comp", &[("amount", 0.55), ("speed", 0.7)])
            .all(&[("hand_mute", 0.12), ("hand_release", 40.0), ("play_velocity", 0.85), ("amp_drive", 0.6), ("room_mix", 0.08)])
            .all(&[("groove_ghosts", 0.4), ("groove_vary", 0.08), ("master_volume", -3.6)])
            .plays(
                0,
                "Pond",
                Grid::Sixteenth,
                "line:root*92=0.8 line:root*62=0.6 . line:octave*84=0.6 | . line:seventh*78=0.6 line:octave*88=0.8 . |
                 line:root*88=0.8 . line:third*78=0.8 line:fourth*84=0.8 |
                 . line:third*76=0.6 line:root*86=0.8 line:low_seventh*70=0.6",
            )
            .plays(
                1,
                "Waddle",
                Grid::Sixteenth,
                "line:root*92=0.8 . . line:root*70=0.6 | line:fifth*86=0.8 . line:sixth*78=0.8 . |
                 line:seventh*88=0.8 . . line:sixth*72=0.6 | line:fifth*84=0.8 . line:third*78=0.8 .",
            )
            .plays(
                2,
                "Splash about",
                Grid::Sixteenth,
                "line:octave*92=0.6 line:octave*70=0.6 line:octave*84=0.6 line:seventh*74=0.6 |
                 line:octave*88=0.6 . line:fifth*78=0.6 line:seventh*82=0.6 | . line:fourth*78=0.6 line:fifth*84=0.6 . |
                 line:third*82=0.6 line:fourth*76=0.6 line:root*88=0.8 .",
            ),
        // A keyboard with strings in it, played by a guitar: struck hard by the bridge, let go at once.
        preset("Wired Keys", "Keys")
            .pick("chord_keys", "As played")
            .pick("play_style", "Strum")
            .pick("chord_strings", "Middle 4")
            .pick("strings_kind", "Steel")
            .pick("pickup_select", "Bridge")
            .pick("wah_model", "Envelope")
            .pick("wah_motion", "Pedal")
            .pick("amp_model", "Solid state")
            .pick("amp_cab", "Off")
            .pick("play_legato", "Off")
            .pick("chord_direction", "Down")
            .all(&[("wah_pedal", 0.3), ("wah_depth", 0.6), ("wah_reso", 0.5), ("wah_heel", 500.0), ("wah_toe", 4500.0)])
            .all(&[("wah_mix", 0.7), ("wah_foot", 40.0)])
            .unit("comp", &[("amount", 0.6), ("speed", 0.6)])
            .all(&[("hand_place", 0.9), ("hand_hard", 1.0), ("hand_release", 22.0), ("hand_mute", 0.03), ("chord_strum", 0.5)])
            .all(&[("pickup_tone", 0.95), ("pickup_height", 0.7), ("amp_drive", 0.3), ("room_mix", 0.06), ("play_human", 0.12)])
            .all(&[("groove_ghosts", 0.3), ("master_clip", 0.25), ("master_volume", -10.2)])
            .plays(
                0,
                "Left and right",
                Grid::Sixteenth,
                "strum:root*92=0.8 . strum:high*78=0.5 strum:root*70=0.5 |
                 strum:high*86=0.6 strum:octave*74=0.5 strum:root*82=0.6 strum:high*76=0.5 |
                 strum:low_seventh*88=0.8 . strum:high*80=0.5 strum:low_seventh*70=0.5 |
                 strum:high*86=0.6 . strum:below*80=0.6 strum:high*74=0.5",
            )
            .plays(
                1,
                "Church hall",
                Grid::Sixteenth,
                "strum>*88=1.6 . strum:root*74=0.6 strum:high*80=0.6 | . strum:root*74=0.6 strum>*84=0.8 . |
                 strum+5>*88=1.6 . strum:fourth*74=0.6 strum+5:high*80=0.6 | . strum:third*76=0.6 strum:root*84=0.8 .",
            )
            .plays(
                2,
                "Bass hand",
                Grid::Sixteenth,
                "strum:root*92=0.8 strum:root*66=0.5 . strum:octave*82=0.5 |
                 . strum:root*74=0.5 strum:fifth*82=0.7 strum:seventh*76=0.5 |
                 strum:octave*88=0.7 . strum:seventh*78=0.5 strum:fifth*76=0.5 |
                 strum:third*82=0.7 . strum:low_seventh*80=0.7 strum:below*74=0.5",
            ),
        // 1970: two chords, a long corridor, the walls breathe.
        preset("Third Eye Soul", "Psychedelic")
            .pick("chord_keys", "One finger")
            .pick("chord_quality", "7#9")
            .pick("play_style", "Strum")
            .pick("wah_motion", "Beat")
            .pick("wah_rate", "1/1")
            .pick("amp_model", "Tweed")
            .pick("echo_time", "1/4.")
            .pick("play_press", "Echo")
            .all(&[("wah_pedal", 0.45), ("wah_depth", 1.0), ("wah_reso", 0.7), ("hand_length", 240.0), ("hand_release", 260.0)])
            .all(&[("chord_strum", 14.0)])
            .unit("fuzz", &[("gain", 0.35), ("tone", 0.5), ("starve", 0.15), ("level", -2.0)])
            .unit("phaser", &[("rate", 0.09), ("depth", 0.9), ("feedback", 0.45), ("mix", 0.38)])
            .unit("echo", &[("send", 0.36), ("feedback", 0.38), ("tone", 0.35), ("wear", 0.7), ("width", 1.0), ("duck", 0.3)])
            .all(&[("room_mix", 0.3), ("room_size", 0.75), ("amp_drive", 0.45), ("groove_feel", 8.0), ("groove_ghosts", 0.4)])
            .all(&[("wah_heel", 350.0), ("wah_toe", 2600.0), ("master_volume", -5.5)])
            .plays(
                0,
                "Corridor",
                Grid::Sixteenth,
                "strum>*88=5 . . . | . . stab>*76 scratch<*48 | . . strum+3>*84=5 . | . . . scratch<*48",
            )
            .plays(1, "Breathing", Grid::Sixteenth, "strum>*86=12 . . . | . . . . | . . . . | stab+3>*80 . stab+2>*82 .")
            .plays(
                2,
                "Crowd",
                Grid::Sixteenth,
                "stab>*90 scratch<*52 scratch>*54 stab<*82 | scratch>*56 stab<*78 scratch>*54 scratch<*50 |
                 stab+3>*90 scratch<*52 scratch>*54 stab+3<*82 | stab+2>*86 scratch<*52 stab+1>*88 scratch<*52",
            ),
        // Fuzz first, then the wah: a siren that goes round once a bar, over a fifth.
        preset("Red Alert", "Psychedelic")
            .pick("chord_keys", "One finger")
            .pick("chord_quality", "5")
            .pick("play_style", "Strum")
            .pick("chord_strings", "Low 4")
            .pick("wah_motion", "Beat")
            .pick("wah_rate", "1/2.")
            .pick("pickup_select", "Humbucker")
            .pick("amp_model", "British")
            .pick("amp_cab", "4x12 closed")
            .pick("play_press", "Vibrato")
            .all(&[("wah_after_fuzz", 1.0), ("wah_pedal", 0.45), ("wah_depth", 1.0), ("wah_reso", 0.8), ("wah_heel", 300.0)])
            .all(&[("wah_toe", 3200.0)])
            .unit("fuzz", &[("gain", 0.95), ("tone", 0.7)])
            .all(&[("strings_sustain", 1.0), ("hand_release", 180.0), ("amp_drive", 0.5), ("room_mix", 0.22)])
            .all(&[("room_size", 0.55), ("master_volume", -11.2)])
            .plays(0, "Round and round", Grid::Eighth, "strum>*92=8 . . . | . . . . | strum-2>*90=8 . . . | . . . .")
            .plays(
                1,
                "Riff",
                Grid::Sixteenth,
                "strum>*92=2.6 . . strum<*78=0.8 | . . strum+3>*88=1.8 . | . . strum+5>*90=2.6 . |
                 . strum+3<*80=0.8 strum>*88=1.8 .",
            )
            .plays(2, "Shaken", Grid::Eighth, "shake>*88=8 . . . | . . . . | shake+1>*92=4 . . . | shake-1>*92=4 . . ."),
        // The foot is a clockwork, the battery is nearly dead.
        preset("Robot Lunch", "Odd")
            .pick("chord_keys", "One finger")
            .pick("chord_quality", "9")
            .pick("play_style", "Strum")
            .pick("chord_strings", "Top 3")
            .pick("wah_motion", "Beat")
            .pick("wah_rate", "1/16.")
            .pick("amp_model", "Solid state")
            .pick("trem_rate", "1/16")
            .pick("play_press", "Tremolo")
            .all(&[("wah_pedal", 0.4), ("wah_depth", 1.0), ("wah_reso", 1.0), ("wah_heel", 280.0), ("wah_toe", 4200.0)])
            .all(&[("hand_length", 150.0)])
            .unit("fuzz", &[("gain", 0.6), ("tone", 0.7), ("starve", 0.5)])
            .unit("trem", &[("sync", 1.0), ("depth", 0.7), ("shape", 1.0)])
            .all(&[("play_human", 0.0), ("room_mix", 0.06), ("amp_drive", 0.35), ("groove_vary", 0.0), ("master_volume", -7.6)])
            .plays(
                0,
                "Lunch",
                Grid::Sixteenth,
                "strum>*90=3.6 . . . | strum+1>*90=1.8 . strum>*90=1.8 . | strum>*90=3.6 . . . |
                 strum-2>*90=1.8 . strum-1>*90=1.8 .",
            )
            .plays(
                1,
                "Short circuit",
                Grid::SixteenthTriplet,
                "stab>*90 stab>*70 stab>*80 stab>*90 . . | stab+5>*90 stab+5>*70 stab+5>*80 stab+5>*90 . . |
                 stab>*90 . stab+3>*84 . stab>*90 . | stab-1>*90 stab-1>*70 stab-1>*80 stab-1>*90 . .",
            )
            .plays(2, "Standby", Grid::Sixteenth, "strum>*88=15 . . . | . . . . | . . . . | . . . ."),
        // Bells under a slow pedal, each one answered from the other side.
        preset("Glass Garden", "Odd")
            .pick("play_style", "Harmonic")
            .pick("strings_kind", "Steel")
            .pick("wah_model", "Velvet")
            .pick("wah_motion", "Beat")
            .pick("wah_rate", "1/4T")
            .pick("pickup_select", "Bridge")
            .pick("echo_time", "1/8.")
            .pick("play_press", "Echo")
            .all(&[("wah_pedal", 0.6), ("wah_depth", 0.6), ("wah_reso", 0.6), ("wah_toe", 4200.0), ("chord_strum", 70.0)])
            .all(&[("hand_release", 1200.0), ("play_neck", 5.0)])
            .unit("comp", &[("amount", 0.8), ("speed", 0.6)])
            .unit("echo", &[("send", 0.45), ("feedback", 0.5), ("tone", 0.7), ("wear", 0.4), ("width", 1.0), ("duck", 0.0)])
            .all(&[("strings_sustain", 0.9), ("strings_bright", 0.7), ("amp_drive", 0.15), ("room_mix", 0.35)])
            .all(&[("room_size", 0.85), ("master_volume", -12.4)])
            .plays(
                0,
                "Garden",
                Grid::Sixteenth,
                "harmonic>*82=8 . . . | . . harmonic:high<*66=6 . | harmonic:low>*74=8 . . . | . . . harmonic:high<*62=4",
            )
            .plays(
                1,
                "Rain",
                Grid::SixteenthTriplet,
                "harmonic:high*74=3 . harmonic:low*62=3 . harmonic:high*66=3 . |
                 harmonic:low*70=3 . harmonic:high*62=3 . harmonic:low*66=3 .",
            )
            .plays(2, "Greenhouse", Grid::Sixteenth, "harmonic>*84=15 . . . | . . . . | . . . . | . . . ."),
    ]
}
