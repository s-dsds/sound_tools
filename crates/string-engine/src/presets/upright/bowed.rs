//! The bow, the bells and the box.

use super::upright;
use crate::patch::{Grid, Patch};

pub fn all(take: usize) -> Vec<Patch> {
    let upright = |name: &str, category: &str, volumes: [f32; 3]| upright(take, name, category, volumes);
    vec![
        // One long bow, the other strings ringing along with it. Hold two keys. The wheel leans on it.
        upright("Tar Pit", "Bowed", [-8.2, -5.1, -5.3])
            .pick("play_style", "Bow")
            .pick("bass_voices", "Several")
            .pick("bass_chord", "5")
            .pick("play_wheel", "Dig")
            .all(&[("hand_place", 0.3), ("hand_hard", 0.3), ("hand_dig", 0.5), ("hand_release", 900.0)])
            .all(&[("strings_sustain", 1.0), ("strings_sympathy", 1.0), ("strings_drift", 0.35), ("strings_bright", 0.3)])
            .all(&[("play_touch", 0.0), ("play_slide", 420.0), ("body_size", 0.65), ("body_air", 0.75), ("body_wood", 0.9)])
            .all(&[("master_weight", 0.6), ("dub_lowpass", 2200.0), ("master_width", 0.7)])
            .unit("comp", &[("amount", 0.7), ("speed", 0.5)])
            .only("pickup", |p| {
                p.all(&[("body_blend", 0.25)])
            })
            .only("open", |p| {
                p.all(&[("amp_direct", 0.75), ("body_blend", 0.6)])
            })
            .plays(
                0,
                "One bow",
                Grid::Eighth,
                "bow:root*80=15.8 . . . . . . . . . . . . . . . | bow:low_seventh*78=15.8 . . . . . . . . . . . . . . .",
            )
            .plays(1, "Tide", Grid::Eighth, "bow:root*76=7.8 . . . . . . . | bow:above*82=3.9 . . . bow:root*78=3.9 . . .")
            .plays(
                2,
                "Closer",
                Grid::Eighth,
                "bow:root*70=1.8 . . . bow:root*74=1.8 . . . | bow:root*80=1.8 . bow:root*84=1.8 . bow:above*88=3.8 . . .",
            )
            .plays(3, "Breathing", Grid::Eighth, "bow:root*66=5.5 . . . . . . . bow:root*74=5.5 . . . . . . ."),
        // Several players that do not quite agree, which is what makes it large. Chords welcome.
        upright("Four Desks Back", "Bowed", [-8.1, -3.0, -2.9])
            .pick("play_style", "Bow")
            .pick("bass_voices", "Several")
            .pick("play_press", "Dig")
            .all(&[("hand_place", 0.45), ("hand_hard", 0.4), ("hand_dig", 0.45), ("hand_release", 520.0)])
            .all(&[("play_vibrato", 0.22), ("play_vib_rate", 5.2), ("play_touch", 0.0), ("play_slide", 160.0)])
            .all(&[("play_human", 0.8), ("strings_bright", 0.6), ("strings_drift", 0.5), ("body_blend", 0.0)])
            .all(&[("body_distance", 0.9), ("body_size", 0.35), ("master_width", 1.0)])
            .unit("comp", &[("amount", 0.5), ("speed", 0.4)])
            .only("deep", |p| p.all(&[("body_distance", 0.5)]))
            .only("open", |p| {
                p.all(&[("amp_on", 0.0), ("amp_cab", 0.0)])
            })
            .plays(
                0,
                "Largo",
                Grid::Eighth,
                "bow:root*78=7.8 . . . . . . . | bow:fifth*74=3.9 . . . bow:fourth*76=3.9 . . . |
                 bow:third*80=7.8 . . . . . . . | bow:second*74=3.9 . . . bow:below*78=3.9 . . .",
            )
            .plays(
                1,
                "Rowing",
                Grid::Eighth,
                "bow:root*80=1.9 . bow:root*70=0.9 bow:root*74=0.9 bow:fifth*80=1.9 . bow:fifth*70=0.9 bow:fourth*74=0.9",
            )
            .plays(
                2,
                "Swell",
                Grid::Eighth,
                "bow:root*66=1.9 . bow:second*72=1.9 . bow:third*78=1.9 . bow:fourth*84=1.9 . | bow:fifth*90=7.8 . . . . . . .",
            )
            .plays(3, "Whole bows", Grid::Eighth, "bow:root*76=15.6 . . . . . . . . . . . . . . ."),
        // High on the string, close, with all the rosin: it nearly has words.
        upright("Rosin Song", "Bowed", [-8.5, -3.5, -0.5])
            .pick("play_style", "Bow")
            .pick("strings_kind", "Gut")
            .all(&[("play_neck", 9.0), ("hand_place", 0.7), ("hand_hard", 0.7), ("hand_dig", 0.4), ("hand_release", 240.0)])
            .all(&[("play_vibrato", 0.34), ("play_vib_rate", 5.6), ("play_legato", 2.0), ("play_slide", 140.0)])
            .all(&[("play_touch", 0.0), ("play_noise", 0.8), ("strings_bright", 1.0), ("body_size", 0.25)])
            .all(&[("body_distance", 0.15)])
            .only("pickup", |p| {
                p.all(&[("body_blend", 0.1), ("comp_on", 1.0), ("comp_amount", 0.9), ("comp_speed", 0.6)])
            })
            .only("open", |p| {
                p.all(&[("amp_direct", 0.8), ("body_blend", 0.4)])
            })
            .plays(
                0,
                "Lament",
                Grid::Eighth,
                "bow:octave*80=2.9 . . bow:seventh*72=0.9 bow:octave*82=3.9 . . . |
                 bow:tenth*86=1.9 . bow:octave*76=1.9 . bow:seventh*80=3.8 . . . |
                 bow:fifth*80=2.9 . . bow:sixth*72=0.9 bow:seventh*82=1.9 . bow:fifth*74=1.9 . |
                 bow:octave*80=7.6 . . . . . . .",
            )
            .plays(
                1,
                "Reel",
                Grid::Eighth,
                "bow:root*82=0.9 bow:root*68=0.9 bow:fifth*78=0.9 bow:root*68=0.9
                 bow:octave*82=0.9 bow:seventh*74=0.9 bow:fifth*78=0.9 bow:fourth*70=0.9",
            )
            .plays(
                2,
                "Question",
                Grid::Eighth,
                "bow:fifth*78=1.9 . bow:seventh*80=1.9 . bow:octave*84=1.9 . bow:second+12*88=9 . | . . . . . . . .",
            )
            .plays(3, "Long tone", Grid::Eighth, "bow:octave*78=15.5 . . . . . . . . . . . . . . ."),
        // Bells an octave up, over a pond. Every note hangs about to meet the next.
        upright("Bell Buoy", "Odd", [-9.1, -12.4, -5.3])
            .pick("play_style", "Harmonic")
            .pick("play_wheel", "Vibrato")
            .pick("bass_chord", "m9")
            .all(&[("hand_place", 0.6), ("hand_hard", 0.75), ("hand_dig", 0.9), ("hand_release", 1200.0)])
            .all(&[("strings_sustain", 1.0), ("strings_bright", 1.0), ("strings_sympathy", 0.9), ("play_touch", 0.0)])
            .all(&[("body_blend", 0.6), ("body_size", 0.2), ("master_width", 0.9), ("master_clip", 0.3)])
            .only("pickup", |p| p.with("master_clip", 0.9))
            .only("open", |p| {
                p.all(&[("amp_direct", 0.7)])
            })
            .plays(
                0,
                "Slack water",
                Grid::Eighth,
                "harmonic:root*84=5 . . harmonic:fifth*74=5 . . harmonic:octave*80=5 . |
                 . harmonic:seventh*74=5 . . harmonic:fifth*78=5 . . .",
            )
            .plays(
                1,
                "Ripples",
                Grid::Sixteenth,
                "harmonic:root*82=6 . . harmonic:fifth*74=6 . . harmonic:seventh*76=6 . .
                 harmonic:octave*78=6 . . harmonic:fifth*70=6 . . .",
            )
            .plays(
                2,
                "Gulls",
                Grid::Eighth,
                "harmonic:octave*84=4 harmonic:seventh*74=4 harmonic:fifth*78=4 . . harmonic:second+12*82=6 . .",
            )
            .plays(
                3,
                "Fog",
                Grid::Eighth,
                "harmonic:root*82=8 . . . . . . . | . . . . . . . . | harmonic:fifth*76=8 . . . . . . . | . . . . . . . .",
            ),
        // No strings: palms and knuckles on the box. The key says where; low is the belly, high the rib.
        upright("Hands on the Box", "Odd", [-2.0, -11.8, -1.8])
            .pick("play_style", "Knock")
            .pick("play_wheel", "Tone")
            .all(&[("play_noise", 1.0), ("play_touch", 0.0), ("play_velocity", 1.0), ("hand_hard", 0.55), ("hand_dig", 0.0)])
            .all(&[("strings_sympathy", 0.0), ("body_wood", 1.0), ("body_air", 0.9), ("body_size", 0.55)])
            .all(&[("body_distance", 0.2), ("groove_swing", 0.2), ("groove_vary", 0.1), ("groove_ghosts", 0.9)])
            .all(&[("master_clip", 0.3)])
            .only("pickup", |p| {
                p.all(&[("body_blend", 0.05), ("comp_on", 1.0), ("comp_amount", 0.6), ("comp_speed", 0.15), ("master_clip", 1.0)])
            })
            .only("deep", |p| p.with("tape_drive", 0.8))
            .only("open", |p| {
                p.unit("tape", &[("drive", 0.8), ("age", 0.2), ("bump", 0.4), ("wow", 0.05)])
                    .all(&[("amp_direct", 0.8), ("body_blend", 0.3)])
            })
            .plays(
                0,
                "Kitchen table",
                Grid::Sixteenth,
                "knock:root*92 . . knock:octave*66 knock:tenth*86 . knock:octave*62 knock:root*80 .
                 knock:root*86 knock:octave*64 . knock:tenth*88 . knock:octave*66 knock:fifth*60",
            )
            .plays(
                1,
                "Six eight",
                Grid::EighthTriplet,
                "knock:root*92 . knock:octave*66 knock:fifth*76 . knock:octave*66
                 knock:tenth*88 . knock:octave*70 knock:root*76 knock:octave*62 knock:fifth*70",
            )
            .plays(
                2,
                "Roll over",
                Grid::Sixteenth,
                "knock:tenth*84 knock:octave*66 knock:octave*72 knock:fifth*76 knock:tenth*86 knock:octave*68
                 knock:fifth*74 knock:root*78 knock:tenth*88 . knock:root*92 . knock:root*94 . . .",
            )
            .plays(
                3,
                "With notes",
                Grid::Sixteenth,
                "knock:root*90 . . finger:root*50=2 knock:tenth*84 . . .
                 finger:fifth*48=1.6 . knock:root*84 . knock:tenth*86 . . .",
            ),
        // The bow on the bridge, everything low taken away, and a tape that takes the edge off.
        upright("Glass Moth", "Odd", [4.2, 4.2, 4.2])
            .pick("play_style", "Bow")
            .pick("bass_voices", "Several")
            .pick("bass_chord", "m9")
            .pick("play_wheel", "Tone")
            .pick("play_press", "Vibrato")
            .all(&[("hand_place", 1.0), ("hand_hard", 1.0), ("hand_dig", 0.2), ("hand_release", 1600.0), ("play_touch", 0.0)])
            .all(&[("play_vibrato", 0.1), ("play_vib_rate", 7.5), ("strings_bright", 1.0), ("strings_sympathy", 1.0)])
            .all(&[("play_slide", 700.0), ("play_noise", 1.0), ("play_neck", 5.0), ("body_blend", 0.8), ("body_size", 0.0)])
            .all(&[("master_width", 1.0), ("dub_highpass", 4.0)])
            .with("master_clip", 0.3)
            .unit("tape", &[("drive", 0.6)])
            .only("open", |p| {
                p.all(&[("amp_on", 0.0), ("amp_cab", 0.0)])
            })
            .plays(
                0,
                "Lamp",
                Grid::Eighth,
                "bow:octave*70=6 . . . . . bow:second+12*62=5 . | . . . . bow:fifth*66=6 . . . |
                 . . . bow:seventh*68=6 . . . . | . . . . . . . .",
            )
            .plays(
                1,
                "Wings",
                Grid::Sixteenth,
                "bow:octave*84=1.2 . . bow:octave*74=1.2 . bow:second+12*82=1.2 . .
                 bow:seventh*80=1.2 . . . bow:fifth*78=2.5 . . .",
            )
            .plays(
                2,
                "Window",
                Grid::Eighth,
                "slide:octave*76=2 . . . bow:second+12*70=3.8 . . . | harmonic:fifth*80=7 . . . . . . .",
            )
            .plays(3, "Dark", Grid::Eighth, "bow:root*66=15 . . . . . . . . . . . . . . ."),
    ]
}
