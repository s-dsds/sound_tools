//! Hold a key or a chord and it plays.

use super::roots;
use crate::patch::{Grid, Patch};

pub fn all(take: usize) -> Vec<Patch> {
    let roots = |name: &str, category: &str, volumes: [f32; 2]| roots(take, name, category, volumes);
    vec![
        // A line with holes in it, which is what the sound system is for. 66 to 80 bpm.
        roots("Roots Rock", "Grooves", [-1.9, -1.9])
            .on(&["groove"])
            .all(&[("groove_feel", 8.0), ("groove_vary", 0.05), ("groove_ghosts", 0.4)])
            .pick("play_wheel", "Vibrato")
            .only("round", |p| p.all(&[("hand_dig", 0.5), ("strings_sustain", 0.7), ("master_weight", 0.15)]))
            .only("wood", |p| {
                p.all(&[("hand_dig", 0.5)])
                    .all(&[("hand_place", 0.4), ("hand_hard", 0.6), ("pickup_tone", 0.65)])
                    .all(&[("strings_bright", 0.3), ("master_weight", 0.45)])
                    .unit("amp", &[("cab", 6.0), ("drive", 0.64), ("bass", 0.65), ("mid", 0.7), ("treble", 0.5)])
                    .unit("amp", &[("direct", 0.2)])
            })
            .plays(
                0,
                "Roots rock",
                Grid::Sixteenth,
                "finger:root*86=2.6 . . finger:root*70=0.9 finger:third*80=1.8 .
                 finger:fifth*84=3.4 . . . . . finger:low_seventh*76=1.7 . finger:root*84=1.8 . |
                 . . . . finger:fifth*80=1.7 . finger:fourth*78=1.7 .
                 finger:third*82=1.8 . finger:root*88=3.4 . . . ghost*45 .",
            )
            .plays(
                1,
                "Reasoning",
                Grid::Sixteenth,
                ". . finger:low_fifth*78=1.7 . finger:low_seventh*80=1.7 .
                 finger:root*86=1.7 . finger:root*88=4.5 . . . . . . . |
                 . . finger:fifth*80=1.7 . finger:fifth*76=0.9 finger:fourth*78=0.9
                 finger:third*82=1.7 . finger:root*88=5 . . . . . ghost*42 .",
            )
            .plays(
                2,
                "Come down",
                Grid::Sixteenth,
                "finger:octave*86=1.7 . finger:seventh*80=1.7 . finger:fifth*84=1.7 .
                 finger:fourth*78=0.9 finger:third*78=0.9 finger:root*88=2.6 . . . slide:fifth*84=2.5 . . .",
            )
            .plays(
                3,
                "Leave it",
                Grid::Sixteenth,
                "finger:root*88=5 . . . . . . . . . . . . . . . |
                 . . . . . . . . . . . . finger:low_fifth*80=1.6 . finger:low_seventh*82=1.6 .",
            )
            .plays(
                4,
                "Two notes",
                Grid::Sixteenth,
                "finger:root*88=1.7 . finger:root*72=0.8 . . . finger:root*84=2.6 . . . . . . . . . |
                 finger:fifth*86=1.7 . finger:fifth*72=0.8 . . . finger:fifth*82=2.6 . . . . . . . . .",
            ),
        // Four kicks to the bar and the bass between their feet. 70 to 76 bpm, or twice that.
        roots("Steppers March", "Grooves", [-6.6, -6.6])
            .on(&["groove"])
            .all(&[("groove_feel", 0.0), ("groove_vary", 0.03)])
            .all(&[("hand_release", 50.0)])
            .pick("play_wheel", "Tone")
            .pick("play_press", "Mute")
            .only("round", |p| {
                p.all(&[("pickup_tone", 0.4), ("comp_amount", 0.65), ("comp_speed", 0.4), ("master_weight", 0.3)])
            })
            .only("wood", |p| {
                p.all(&[("strings_bright", 0.2), ("hand_hard", 0.15), ("amp_age", 0.4), ("tape_bump", 0.6)])
                    .all(&[("pickup_tone", 0.32)])
                    .pick("strings_kind", "Tapewound")
                    .pick("pickup_select", "Neck")
                    .all(&[("hand_place", 0.05)])
                    .all(&[("hand_dig", 0.75), ("hand_mute", 0.22)])
                    .unit("amp", &[("cab", 7.0), ("drive", 0.5), ("bass", 0.7), ("mid", 0.35), ("direct", 0.2)])
                    .unit("comp", &[("amount", 0.65), ("speed", 0.6)])
                    .all(&[("master_weight", 0.8), ("dub_lowpass", 900.0)])
            })
            .plays(
                0,
                "March",
                Grid::Sixteenth,
                "finger:root*88=1.7 . finger:root*76=0.9 finger:root*72=0.9 finger:fifth*84=1.7 . finger:root*80=1.6 .
                 finger:low_seventh*86=1.7 . finger:low_seventh*74=0.9 . finger:root*88=2.6 . . . |
                 . . finger:root*80=0.9 finger:root*74=0.9 finger:fifth*84=1.7 . finger:fourth*80=1.6 .
                 finger:third*84=1.7 . finger:second*78=1.6 . finger:root*86=2.6 . . .",
            )
            .plays(
                1,
                "Gates",
                Grid::Sixteenth,
                "finger:root*88=1.6 . . finger:root*80=1.6 . . finger:root*84=1.6 .
                 finger:fifth*86=1.6 . . finger:fourth*82=1.6 . . finger:low_seventh*82=1.6 .",
            )
            .plays(
                2,
                "Trample",
                Grid::Sixteenth,
                "finger:root*86=0.8 finger:root*72=0.8 finger:fifth*82=0.8 finger:root*72=0.8
                 finger:octave*86=0.8 finger:root*72=0.8 finger:seventh*82=0.8 finger:root*72=0.8
                 finger:fifth*84=1.6 . finger:third*80=1.6 . finger:root*88=2.6 . . .",
            )
            .plays(
                3,
                "Four square",
                Grid::Sixteenth,
                "finger:root*88=2.6 . . . finger:root*82=2.6 . . . finger:root*86=2.6 . . . finger:low_seventh*82=2.6 . . .",
            ),
        // Nothing on the one: the drum has it on the three, and so has the bass. 62 to 74 bpm.
        roots("Sunday One-Drop", "Grooves", [0.5, 0.5])
            .on(&["groove"])
            .pick("play_style", "Mute")
            .all(&[("groove_feel", 14.0), ("groove_vary", 0.04), ("groove_ghosts", 0.45), ("groove_swing", 0.2)])
            .pick("play_wheel", "Mute")
            .only("round", |p| {
                p.all(&[("hand_place", 0.6), ("hand_hard", 0.4), ("hand_mute", 0.0), ("hand_dig", 0.7)])
                    .all(&[("strings_bright", 0.6), ("desk_drive", 0.7), ("desk_low", -3.0), ("desk_mid_hz", 160.0)])
            })
            .only("wood", |p| {
                p.all(&[("hand_place", 0.42)])
                    .all(&[("hand_mute", 0.0), ("hand_dig", 0.85), ("hand_hard", 0.62), ("pickup_tone", 0.45)])
                    .all(&[("strings_bright", 0.3)])
                    .unit("amp", &[("cab", 6.0), ("drive", 0.71), ("bass", 0.65), ("direct", 0.2)])
                    .all(&[("master_weight", 0.6)])
            })
            .plays(
                0,
                "One drop",
                Grid::Sixteenth,
                ". . mute:low_fifth*80=1.6 . mute:low_seventh*82=1.6 .
                 mute:root*78=0.9 . mute:root*92=3.6 . . . . . mute:root*74=0.9 . |
                 . . mute:third*82=1.6 . mute:fourth*82=1.6 . mute:fifth*80=0.9 . mute:root*92=3.6 . . . . . ghost*50 .",
            )
            .plays(
                1,
                "Hillside",
                Grid::Sixteenth,
                ". . . . mute:fifth*84=1.6 . mute:fourth*80=1.6 . mute:third*88=1.7 . mute:root*84=2.6 . . . . . |
                 . . . . . . mute:low_seventh*82=1.6 . mute:root*92=3.6 . . . . . . .",
            )
            .plays(
                2,
                "Run for the drop",
                Grid::Sixteenth,
                "mute:octave*86=0.9 . mute:seventh*82=0.9 mute:fifth*82=0.9 . mute:fourth*80=0.9
                 mute:third*82=0.9 mute:second*78=0.9 mute:root*92=3.6 . . . . . . .",
            )
            .plays(
                3,
                "Only the drop",
                Grid::Sixteenth,
                ". . . . . . . . thumb:root*78=5 . . . . . . . |
                 . . . . . . mute:low_fifth*80=1.6 . thumb:root*78=5 . . . . . . .",
            ),
        // The slower ska: short phrases that answer themselves, a felt pick, a hollow bass. 80 to 96 bpm.
        roots("Saturday Rocksteady", "Grooves", [2.7, 2.7])
            .on(&["groove"])
            .pick("play_style", "Pick")
            .pick("bass_chord", "Major")
            .all(&[("groove_feel", 3.0), ("groove_vary", 0.08), ("groove_ghosts", 0.4), ("groove_swing", 0.12)])
            .only("round", |p| {
                p.pick("pickup_select", "Hollow body")
                    .all(&[("hand_place", 0.5), ("strings_sustain", 0.45)])
            })
            .only("wood", |p| {
                p.all(&[("amp_mid", 0.65)])
                    .pick("pickup_select", "Hollow body")
                    .all(&[("hand_place", 0.45), ("hand_hard", 0.5), ("hand_dig", 0.6)])
                    .all(&[("pickup_tone", 0.6), ("strings_bright", 0.25), ("strings_sustain", 0.15)])
                    .unit("amp", &[("model", 1.0), ("cab", 5.0), ("drive", 0.5), ("bass", 0.65), ("direct", 0.2)])
                    .all(&[("master_weight", 0.15)])
            })
            .plays(
                0,
                "Saturday",
                Grid::Sixteenth,
                "pick:root*88=1.6 . . pick:root*76=0.8 pick:third*82=1.6 .
                 pick:fifth*86=2.6 . . . . . pick:sixth*80=1.5 . pick:fifth*80=1.5 . |
                 pick:root*88=1.6 . . pick:root*76=0.8 pick:fourth*82=1.6 .
                 pick:sixth*86=2.6 . . . . . pick:fifth*80=1.5 . pick:third*78=1.5 .",
            )
            .plays(
                1,
                "Shy",
                Grid::Sixteenth,
                "pick:octave*86=0.9 . pick:sixth*78=0.9 pick:octave*84=1.6 . .
                 pick:fifth*82=2.6 . . . . . . . pick:third*78=0.9 pick:fifth*80=0.9 |
                 pick:sixth*84=1.6 . pick:fifth*80=1.6 . pick:third*82=1.6 . pick:root*86=2.6 . . . . . . . . .",
            )
            .plays(
                2,
                "Last dance",
                Grid::Sixteenth,
                "pick:root*86=1.5 . pick:third*80=1.5 . pick:fourth*82=1.5 . pick:fourth+1*80=1.5 .
                 pick:fifth*88=1.5 . pick:sixth*80=0.8 pick:fifth*80=0.8 pick:octave*88=2.4 . . .",
            )
            .plays(
                3,
                "Side to side",
                Grid::Sixteenth,
                "pick:root*86=2.6 . . . pick:root*78=1.5 . . . pick:fifth*84=2.6 . . . pick:low_fifth*80=1.5 . . .",
            ),
        // Rub-a-dub: as short as it goes, three against four. 78 to 92 bpm.
        roots("Clothesline", "Grooves", [-11.7, -11.7])
            .on(&["groove"])
            .pick("play_style", "Stop")
            .all(&[("groove_feel", -2.0), ("groove_vary", 0.06), ("groove_ghosts", 0.6)])
            .all(&[("hand_length", 75.0), ("hand_release", 25.0)])
            .all(&[("play_neck", 5.0)])
            .pick("play_press", "Dig")
            .only("round", |p| {
                p.all(&[("hand_place", 0.4), ("hand_hard", 0.35), ("hand_dig", 0.8), ("pickup_tone", 0.6)])
                    .all(&[("comp_amount", 0.6), ("comp_speed", 0.5)])
            })
            .only("wood", |p| {
                p.pick("strings_kind", "Nickel")
                    .all(&[("hand_place", 0.5), ("hand_hard", 0.55), ("hand_dig", 0.85), ("pickup_tone", 0.7)])
                    .all(&[("strings_bright", 0.3)])
                    .unit("comp", &[("amount", 0.6), ("speed", 0.15)])
                    .unit("amp", &[("model", 4.0), ("cab", 6.0), ("drive", 0.3), ("mid", 0.65), ("direct", 0.5)])
                    .all(&[("master_weight", 0.3), ("master_clip", 1.0)])
            })
            .plays(
                0,
                "Clothesline",
                Grid::Sixteenth,
                "stop:root*90 . . stop:root*82 . . stop:fifth*86 . . . stop:fourth*82 . stop:third*84 . stop:root*84 . |
                 stop:root*90 . . stop:root*82 . . stop:low_seventh*86 . . . ghost*55 . stop:low_seventh*82 . stop:below*80 .",
            )
            .plays(
                1,
                "Pegs",
                Grid::Sixteenth,
                "stop:root*90 . . stop:octave*84 . . stop:root*86 . . stop:octave*82 . . stop:seventh*84 . stop:fifth*82 .",
            )
            .plays(
                2,
                "Sewing machine",
                Grid::Sixteenth,
                "stop:root*90 stop:root*76 . stop:root*84 stop:root*76 . stop:fifth*88
                 stop:fifth*76 . stop:fourth*84 stop:fourth*74 . stop:third*86 . finger:root*88=1.6 .",
            )
            .plays(
                3,
                "One line",
                Grid::Sixteenth,
                "stop:root*90 . . . . . stop:root*82 . . . . . . . . . |
                 . . . . . . . . stop:low_fifth*86 . . stop:low_seventh*84 . . . .",
            ),
        // The B-side. Half of it is echo: play the wheel. 64 to 76 bpm.
        roots("Version Side", "Grooves", [-0.7, -0.7])
            .on(&["groove"])
            .pick("play_wheel", "Tone")
            .all(&[("groove_feel", 10.0), ("groove_vary", 0.0), ("groove_ghosts", 0.7)])
            .all(&[("master_width", 0.5)])
            .only("round", |p| {
                p.all(&[("hand_place", 0.5), ("hand_dig", 0.8), ("strings_sustain", 0.85), ("desk_drive", 0.55)])
                    .all(&[("master_weight", 0.3)])
            })
            .only("wood", |p| {
                p.all(&[("hand_hard", 0.45), ("amp_direct", 0.2)])
                    .all(&[("hand_dig", 0.8)])
                    .all(&[("hand_place", 0.3), ("pickup_tone", 0.6), ("strings_sustain", 0.5)])
                    .pick("pickup_select", "Hollow body")
                    .pick("strings_kind", "Tapewound")
                    .unit("comp", &[("amount", 0.55), ("speed", 0.4)])
                    .unit("amp", &[("cab", 6.0), ("drive", 0.7), ("bass", 0.55), ("mid", 0.7), ("sag", 0.6)])
                    .all(&[("master_weight", 0.7)])
            })
            .plays(
                0,
                "Version",
                Grid::Sixteenth,
                "finger:root*88=2.6 . . . finger:third*82=1.7 . finger:root*88=4.5 . . . . . . . . . |
                 . . . . . . . . finger:fifth*84=1.6 . finger:fourth*82=1.6 . drop:root*90=2 . . .",
            )
            .plays(
                1,
                "Mute the drums",
                Grid::Sixteenth,
                "finger:root*88=2.6 . . . . . . . drop:octave*86=2 . . . . . . . |
                 . . finger:low_fifth*82=1.6 . finger:low_seventh*84=1.6 . finger:root*88=5 . . . . . . . . .",
            )
            .plays(
                2,
                "Crash",
                Grid::Sixteenth,
                "drop:octave*88=2 . . . drop:seventh*88=2 . . . drop:fifth*88=2 . . . drop:root*92=2 . . .",
            )
            .plays(3, "Bare", Grid::Sixteenth, "drop:root*92=3 . . . . . . . . . . . . . . . | . . . . . . . . . . . . . . . ."),
        // When the band went home and the box stayed on. Straight, hard, tight. 84 to 96 bpm.
        roots("Plug-In Yard", "Grooves", [-7.3, -7.3])
            .on(&["groove"])
            .all(&[("groove_feel", 0.0), ("groove_vary", 0.0), ("play_neck", 5.0), ("play_human", 0.0)])
            .all(&[("play_noise", 0.0), ("play_velocity", 0.3), ("strings_drift", 0.0)])
            .all(&[("hand_release", 15.0)])
            .all(&[("master_width", 0.0)])
            .pick("play_wheel", "Tone")
            .only("round", |p| {
                p.all(&[("hand_place", 0.4), ("pickup_tone", 0.65), ("pickup_hum", 0.0), ("comp_amount", 0.9)])
                    .all(&[("comp_speed", 1.0), ("desk_voice", 0.0), ("tape_on", 0.0), ("master_weight", 0.4)])
            })
            .only("wood", |p| {
                p.pick("strings_kind", "Steel")
                    .pick("pickup_select", "Bridge")
                    .all(&[("hand_place", 0.35), ("hand_hard", 0.5), ("hand_dig", 0.8)])
                    .all(&[("pickup_tone", 0.9), ("pickup_hum", 0.0)])
                    .unit("comp", &[("amount", 0.9), ("speed", 1.0)])
                    .all(&[("amp_on", 0.0), ("amp_cab", 0.0), ("tape_on", 0.0), ("master_weight", 0.75)])
                    .all(&[("master_clip", 0.45), ("dub_lowpass", 1600.0)])
            })
            .plays(
                0,
                "Plug it in",
                Grid::Sixteenth,
                "finger:root*88=1.5 . finger:root*88=0.7 finger:root*88=0.7 . finger:root*88=0.7 finger:third*88=1.5 .
                 finger:root*88=1.5 . finger:root*88=0.7 finger:root*88=0.7 .
                 finger:low_seventh*88=0.7 finger:low_seventh*88=1.5 .",
            )
            .plays(
                1,
                "Two finger",
                Grid::Sixteenth,
                "finger:root*88=0.7 . finger:octave*88=0.7 . finger:root*88=0.7 . finger:octave*88=0.7 finger:root*88=0.7 .
                 finger:root*88=0.7 finger:seventh*88=0.7 . finger:fifth*88=0.7 . finger:seventh*88=0.7 .",
            )
            .plays(
                2,
                "Program change",
                Grid::Sixteenth,
                "finger:fourth*88=1.5 . finger:fourth*88=0.7 finger:fourth*88=0.7 .
                 finger:fourth*88=0.7 finger:fifth*88=1.5 . finger:third*88=1.5 .
                 finger:third*88=0.7 finger:second*88=0.7 . finger:second*88=0.7 finger:below*88=1.5 .",
            )
            .plays(
                3,
                "Tresillo",
                Grid::Sixteenth,
                "finger:root*88=2.5 . . finger:root*88=2.5 . . finger:root*88=1.5 .
                 finger:root*88=2.5 . . finger:root*88=2.5 . . finger:low_seventh*88=1.5 .",
            ),
        // The same bass, at half the speed of the drums over it. 160 to 172 bpm.
        roots("Half-Speed Pressure", "Grooves", [-8.5, -8.5])
            .on(&["groove"])
            .pick("play_wheel", "Tone")
            .all(&[("groove_feel", 4.0), ("groove_vary", 0.0), ("groove_ghosts", 0.6)])
            .all(&[("hand_release", 60.0)])
            .all(&[("play_slide", 140.0)])
            .all(&[("master_width", 0.15)])
            .only("round", |p| {
                p.all(&[("hand_dig", 0.8), ("strings_sustain", 0.9), ("comp_amount", 0.75), ("comp_speed", 0.5)])
                    .all(&[("desk_drive", 0.7), ("master_weight", 0.6)])
            })
            .only("wood", |p| {
                p.all(&[("hand_mute", 0.15), ("strings_bright", 0.2), ("hand_hard", 0.15), ("pickup_select", 1.0)])
                    .all(&[("amp_age", 0.4), ("tape_bump", 0.6)])
                    .pick("strings_kind", "Nickel")
                    .all(&[("hand_dig", 0.95), ("hand_place", 0.3)])
                    .all(&[("strings_sustain", 0.6), ("pickup_tone", 0.6)])
                    .unit("amp", &[("model", 3.0), ("cab", 7.0), ("drive", 0.8), ("bass", 0.6)])
                    .unit("amp", &[("mid", 0.6), ("direct", 0.3), ("sag", 0.5)])
                    .unit("comp", &[("amount", 0.8), ("speed", 0.8)])
                    .all(&[("master_weight", 1.0), ("master_clip", 0.4), ("dub_lowpass", 2400.0)])
            })
            .plays(
                0,
                "Zone",
                Grid::Sixteenth,
                "finger:root*92=5.5 . . . . . finger:root*80=1.6 . . . finger:fifth*86=3.6 . . . finger:fourth*82=1.6 . |
                 slide:third*88=3.6 . . . finger:root*88=5.5 . . . . . . . finger:low_seventh*84=1.6 . finger:root*82=1.6 .",
            )
            .plays(
                1,
                "Rewind",
                Grid::Sixteenth,
                "finger:root*92=1.6 . . . . . finger:root*86=1.6 . . . . . finger:root*86=1.6 . . . |
                 slide:octave*90=5.5 . . . . . finger:seventh*84=1.6 . fall:fifth*88=6 . . . . . . .",
            )
            .plays(
                2,
                "Lighters",
                Grid::Sixteenth,
                "finger:root*92=0.9 . finger:root*82=0.9 . finger:third*88=0.9 . finger:root*82=0.9 .
                 finger:fourth*88=0.9 . finger:root*82=0.9 . slide:fifth*90=3 . . .",
            )
            .plays(
                3,
                "Held breath",
                Grid::Sixteenth,
                "slide:root*92=15 . . . . . . . . . . . . . . . | . . . . . . . . . . . . finger:above*84=3.4 . . .",
            ),
    ]
}
