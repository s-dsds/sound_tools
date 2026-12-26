//! For fingers: the club, the ballad, and what became of them in the basement next door.

use super::upright;
use crate::patch::{Grid, Patch};

pub fn all(take: usize) -> Vec<Patch> {
    let upright = |name: &str, category: &str, volumes: [f32; 3]| upright(take, name, category, volumes);
    vec![
        // The one to play first: round, close, wood all around it. Pressure digs in.
        upright("Velvet Walker", "Jazz", [-9.1, -6.5, -0.8])
            .all(&[("strings_action", 0.47), ("master_clip", 0.2), ("hand_dig", 0.58), ("strings_sustain", 0.42)])
            .all(&[("body_wood", 0.6), ("groove_swing", 0.6), ("groove_feel", -3.0), ("groove_vary", 0.25)])
            .all(&[("groove_ghosts", 0.4)])
            .pick("play_press", "Dig")
            .only("deep", |p| p.all(&[("hand_hard", 0.24), ("strings_bright", 0.3), ("strings_sustain", 0.65), ("play_noise", 0.4)]))
            .only("pickup", |p| {
                p.all(&[("hand_place", 0.32), ("hand_hard", 0.34), ("strings_bright", 0.4), ("body_blend", 0.12), ("master_clip", 0.6)])
                    .all(&[("body_air", 0.62)])
            })
            .only("open", |p| {
                p.all(&[("play_noise", 0.75), ("amp_direct", 0.7), ("hand_place", 0.4), ("hand_hard", 0.42)])
                    .all(&[("strings_bright", 0.5), ("body_blend", 0.6), ("body_air", 0.45)])
            })
            .plays(
                0,
                "Medium up",
                Grid::Eighth,
                "finger:walk*85=1.9 . finger:walk*75=1.8 . finger:walk*81=1.9 . finger:walk*77=1.8 . |
                 finger:walk*84=1.9 . finger:walk*76=1.8 . finger:walk*82=1.8 ghost*48 finger:walk*78=1.8 .",
            )
            .plays(
                1,
                "Two, and a wink",
                Grid::Eighth,
                "finger:root*84=3.2 . . ghost*42 finger:fifth*78=1.8 . finger:sixth*70=1.7 . |
                 finger:octave*82=3.4 . . . finger:fifth*76=1.8 . finger:below*68=1.6 .",
            )
            .plays(
                2,
                "Climb out",
                Grid::Eighth,
                "finger:root*84=1.8 . finger:second*76=1.8 . finger:third*82=1.8 . finger:third+1*77=1.8 . |
                 finger:fifth*85=1.8 . finger:sixth*78=1.8 . rake:seventh*86=1.8 . finger:below*78=1.8 .",
            )
            .plays(
                3,
                "Whole notes",
                Grid::Eighth,
                "finger:root*82=7.6 . . . . . . . | finger:low_fifth*78=5.7 . . . . . finger:low_seventh*70=1.7 .",
            ),
        // Thumb, long notes, and a hand that rocks. For the last set. 50 to 70 bpm.
        upright("Smoke After Two", "Jazz", [-10.7, -6.9, -3.2])
            .all(&[("master_clip", 0.2)])
            .pick("strings_kind", "Nylon")
            .pick("play_style", "Thumb")
            .pick("bass_chord", "m9")
            .all(&[("hand_hard", 0.3), ("hand_dig", 0.72), ("hand_release", 380.0), ("strings_sustain", 0.85)])
            .all(&[("play_vibrato", 0.16), ("play_vib_rate", 4.2), ("play_slide", 190.0), ("play_human", 0.5)])
            .all(&[("body_size", 0.45), ("body_distance", 0.35), ("groove_swing", 0.5), ("groove_feel", 16.0)])
            .all(&[("groove_vary", 0.1)])
            .only("deep", |p| p.all(&[("strings_bright", 0.3), ("play_noise", 0.35), ("body_distance", 0.2)]))
            .only("pickup", |p| {
                p.all(&[("hand_place", 0.3), ("strings_bright", 0.25), ("body_blend", 0.0), ("body_air", 0.45), ("master_clip", 0.6)])
            })
            .only("open", |p| {
                p.all(&[("amp_direct", 0.65), ("play_noise", 0.8), ("hand_place", 0.36), ("strings_bright", 0.48)])
                    .all(&[("body_blend", 0.5), ("body_air", 0.35)])
            })
            .plays(
                0,
                "Last set",
                Grid::Eighth,
                "thumb:root*84=5.6 . . . . . thumb:fifth*66=1.6 . |
                 slide:octave*82=3.8 . . . thumb:seventh*74=2.8 . . thumb:fifth*62=0.9 |
                 thumb:fourth*80=5.6 . . . . . thumb:third*66=1.6 . | thumb:second*78=3.8 . . . slide:low_fifth*78=3.6 . . .",
            )
            .plays(
                1,
                "Answer the singer",
                Grid::EighthTriplet,
                "thumb:root*84=5 . . . . . thumb:fifth*62=0.9
                 thumb:seventh*66=0.9 thumb:octave*72=0.9 slide:tenth*82=2.8 . . |
                 thumb:octave*76=2.8 . . thumb:seventh*70=1.8 .
                 thumb:fifth*66=0.9 thumb:fourth*76=2.8 . . thumb:above*74=2.8 . .",
            )
            .plays(
                2,
                "Stairwell",
                Grid::Eighth,
                "slide:octave*82=1.9 . thumb:seventh*74=1.9 . thumb:fifth*78=1.9 . thumb:third*72=1.9 . |
                 thumb:second*78=3.8 . . . fall:above*76=2.6 . . .",
            )
            .plays(3, "Breath", Grid::Eighth, "thumb:root*82=14 . . . . . . . . . . . . . . ."),
        // Hooked under the string so that it barks on the board. The wheel digs further in.
        upright("Growl Street", "Jazz", [-10.4, -16.5, -5.3])
            .pick("play_style", "Dig")
            .pick("play_wheel", "Dig")
            .all(&[("hand_place", 0.62), ("hand_hard", 0.78), ("hand_dig", 0.62), ("strings_action", 0.55)])
            .all(&[("strings_sustain", 0.5), ("body_distance", 0.1), ("body_size", 0.35), ("play_noise", 0.7)])
            .all(&[("master_clip", 0.3), ("play_slide", 130.0), ("groove_swing", 0.5), ("groove_feel", -6.0)])
            .all(&[("groove_vary", 0.3), ("groove_ghosts", 0.6)])
            .only("deep", |p| p.all(&[("strings_bright", 0.65), ("strings_sustain", 0.65)]))
            .only("pickup", |p| {
                p.all(&[("strings_bright", 0.95), ("body_blend", 0.55), ("master_clip", 1.0)])
            })
            .only("open", |p| {
                p.all(&[("amp_direct", 0.6), ("strings_bright", 0.6), ("body_blend", 0.7)])
            })
            .plays(
                0,
                "Up on it",
                Grid::Eighth,
                "dig:walk*82=1.8 . dig:walk*74=1.7 ghost*50 dig:walk*80=1.8 . rake:walk*80=1.7 . |
                 dig:walk*84=1.8 ghost*46 dig:walk*74=1.7 . dig:walk*80=1.8 . dig:walk*76=0.9 dig:walk*64=0.8",
            )
            .plays(
                1,
                "Open road",
                Grid::Eighth,
                "slide:root*88=2.8 . . dig:fifth*76=0.9 dig:octave*84=2.7 . . ghost*50 |
                 slide:tenth*86=1.8 . dig:octave*78=1.8 . dig:seventh*82=1.8 . dig:fifth*78=1.7 .",
            )
            .plays(
                2,
                "Falling down",
                Grid::Eighth,
                "fall:octave*88=1.9 . . ghost*55 fall:fifth*86=1.9 . . ghost*55 |
                 dig:third*82=0.9 dig:third+1*76=0.9 dig:fifth*84=0.9
                 dig:sixth*78=0.9 dig:seventh*84=1.6 . dig:below*82=1.6 .",
            )
            .plays(
                3,
                "Drone and bark",
                Grid::Eighth,
                "dig:root*86=3.6 . . . . . ghost*55 . | . . dig:root*74=0.8 dig:octave*84=1.4 . . . .",
            ),
        // Strings of sheep, a big box, and a player who breathes with it.
        upright("Gut Feeling", "Jazz", [-7.3, -7.5, -0.7])
            .pick("strings_kind", "Gut")
            .all(&[("hand_place", 0.42), ("strings_sustain", 0.25), ("strings_drift", 0.3), ("body_size", 0.55)])
            .all(&[("body_wood", 0.5), ("body_air", 0.4), ("master_clip", 0.3), ("master_width", 0.65), ("groove_swing", 0.7)])
            .all(&[("groove_vary", 0.2), ("groove_ghosts", 0.5)])
            .only("deep", |p| p.all(&[("hand_hard", 0.34), ("strings_bright", 0.34), ("strings_sustain", 0.45), ("body_distance", 0.2)]))
            .only("pickup", |p| {
                p.all(&[("hand_hard", 0.45), ("hand_dig", 0.65), ("strings_bright", 0.6), ("play_noise", 0.65), ("master_clip", 1.0)])
                    .all(&[("body_blend", 0.0), ("body_distance", 0.85)])
            })
            .only("open", |p| {
                p.unit("tape", &[("drive", 0.65), ("age", 0.2), ("bump", 0.4), ("wow", 0.05)])
                    .all(&[("amp_direct", 0.8), ("hand_hard", 0.35), ("hand_dig", 0.5), ("strings_bright", 0.35)])
                    .all(&[("play_noise", 0.8), ("body_blend", 0.4), ("body_distance", 0.5)])
            })
            .plays(
                0,
                "Before the war",
                Grid::Eighth,
                "finger:root*86=1.6 . ghost*55 . finger:fifth*82=1.6 . ghost*55 . |
                 finger:root*86=1.6 . finger:third*76=1.6 . finger:fifth*82=1.6 . finger:sixth*76=1.6 .",
            )
            .plays(
                1,
                "Stroll",
                Grid::Eighth,
                "finger:root*85=1.7 . finger:third*77=1.7 . finger:fifth*82=1.7 . finger:sixth*78=1.7 . |
                 finger:octave*85=1.7 . finger:sixth*77=1.7 . finger:fifth*82=1.7 . finger:below*78=1.7 .",
            )
            .plays(
                2,
                "Tag",
                Grid::Eighth,
                "finger:octave*86=1.6 . finger:sixth*78=1.6 . finger:fifth*82=1.6 . finger:third*78=1.6 . |
                 finger:root*86=0.9 finger:low_fifth*78=0.9 slap:root*90=1.6 . . . . .",
            )
            .plays(3, "In one", Grid::Eighth, "finger:root*86=5 . . . . . . . | finger:low_fifth*82=5 . . . . . . ."),
        // The pickup under the bridge and nothing else: rubber, wire, notes for days.
        upright("Wire Walker", "Jazz", [-4.1, -12.8, -3.9])
            .all(&[("body_blend", 1.0), ("hand_place", 0.78), ("hand_hard", 0.62), ("hand_dig", 0.75), ("hand_release", 220.0)])
            .all(&[("strings_sustain", 1.0), ("strings_action", 0.25), ("play_slide", 150.0), ("play_vibrato", 0.08)])
            .all(&[("play_neck", 3.0), ("master_width", 0.7), ("master_clip", 0.3), ("groove_vary", 0.1)])
            .all(&[("groove_ghosts", 0.4)])
            .only("deep", |p| p.all(&[("strings_bright", 0.7)]))
            .only("pickup", |p| {
                p.all(&[("strings_bright", 1.0), ("comp_on", 1.0), ("comp_amount", 0.7), ("comp_speed", 0.8), ("master_clip", 1.0)])
            })
            .only("open", |p| {
                p.unit("tape", &[("drive", 0.45), ("age", 0.2), ("bump", 0.4), ("wow", 0.05)])
                    .all(&[("amp_on", 0.0), ("amp_cab", 0.0), ("strings_bright", 0.7)])
            })
            .plays(
                0,
                "Cold air",
                Grid::Sixteenth,
                "finger:root*84=5.6 . . . . . finger:fifth*74=1.8 . finger:octave*80=3.6 . . . slide:tenth*82=3.8 . . . |
                 finger:octave*78=2.6 . . finger:seventh*74=2.8 . .
                 finger:fifth*76=1.8 . slide:fourth*82=5.6 . . . . . finger:below*66=1.6 .",
            )
            .plays(
                1,
                "Ostinato",
                Grid::Sixteenth,
                "finger:root*84=1.8 . finger:fifth*74=0.9 finger:octave*78=1.8 .
                 finger:fifth*72=0.9 finger:seventh*78=1.8 . finger:fourth*78=1.8 .
                 finger:fifth*74=0.9 finger:octave*78=1.8 . finger:seventh*72=0.9 finger:fifth*76=1.7 .",
            )
            .plays(
                2,
                "Sirocco",
                Grid::Sixteenth,
                "slide:octave*84=3.8 . . . fall:tenth*84=2.8 . . . finger:seventh*78=0.9
                 finger:octave*74=0.9 finger:seventh*74=0.9 finger:fifth*76=0.9 slide:fourth*80=3.6 . . .",
            )
            .plays(3, "Horizon", Grid::Sixteenth, "slide:root*82=15 . . . . . . . . . . . . . . ."),
        // A small box in a dead room: every note is over before the drummer hits the next one.
        upright("Dry Socket", "Slap & Funk", [-3.5, -8.9, -2.5])
            .pick("strings_kind", "Nylon")
            .pick("play_wheel", "Mute")
            .all(&[("hand_place", 0.45), ("hand_hard", 0.5), ("hand_dig", 0.95), ("hand_mute", 0.38), ("play_neck", 5.0)])
            .all(&[("hand_release", 25.0), ("strings_sustain", 0.0), ("strings_action", 0.3), ("strings_sympathy", 0.0)])
            .all(&[("body_size", 0.1), ("body_wood", 0.0), ("body_air", 0.3), ("body_distance", 0.0), ("master_width", 0.2)])
            .all(&[("master_clip", 0.3)])
            .unit("comp", &[("speed", 0.7)])
            .all(&[("groove_swing", 0.18), ("groove_vary", 0.15), ("groove_ghosts", 0.7)])
            .only("pickup", |p| {
                p.all(&[("body_blend", 0.15), ("comp_amount", 0.55), ("master_clip", 1.0)])
            })
            .only("open", |p| {
                p.unit("tape", &[("drive", 0.4), ("age", 0.2), ("bump", 0.4), ("wow", 0.05)])
                    .all(&[("amp_direct", 0.7), ("body_blend", 0.5), ("comp_amount", 0.35)])
            })
            .plays(
                0,
                "Matchbox",
                Grid::Sixteenth,
                "finger:root*88=0.9 . finger:root*76=0.6 . . finger:fifth*82=0.7 .
                 finger:seventh*80=0.7 . . finger:octave*85=0.7 . finger:seventh*78=0.7 . ghost*60 . |
                 finger:root*88=0.9 . finger:root*76=0.6 . . finger:fourth*82=0.7 .
                 finger:fifth*80=0.7 . ghost*55 . finger:low_seventh*80=0.7 . finger:below*80=0.7 . .",
            )
            .plays(
                1,
                "Hop",
                Grid::Sixteenth,
                "finger:root*88=0.8 . . finger:root*80=0.6 . . finger:octave*86=0.7 . .
                 finger:octave*76=0.6 . . finger:fifth*82=0.7 . finger:seventh*80=0.7 .",
            )
            .plays(
                2,
                "Marbles",
                Grid::Sixteenth,
                "finger:octave*86=0.6 finger:octave*72=0.6 finger:seventh*82=0.6 .
                 finger:fifth*82=0.6 finger:fifth*70=0.6 finger:fourth*80=0.6 . finger:third*82=0.6
                 finger:third*70=0.6 finger:second*78=0.6 . finger:below*84=0.6 . . .",
            )
            .plays(3, "Tick", Grid::Sixteenth, "finger:root*86=0.8 . . . . . . . ghost*65 . . finger:root*78=0.6 . . . ."),
        // Fingers near the end of the board, close enough to hear the nails: soft notes tick, hard ones bark.
        upright("Knuckle Funk", "Slap & Funk", [-5.3, -10.7, -2.7])
            .pick("play_press", "Mute")
            .pick("bass_chord", "7#9")
            .all(&[("hand_place", 0.68), ("hand_hard", 0.9), ("hand_dig", 0.66), ("hand_release", 40.0)])
            .all(&[("play_velocity", 0.95), ("strings_action", 0.5), ("strings_sustain", 0.3), ("strings_sympathy", 0.0)])
            .all(&[("play_noise", 0.9), ("body_blend", 0.65), ("body_distance", 0.0), ("body_size", 0.3), ("body_air", 0.75)])
            .all(&[("master_clip", 0.3)])
            .unit("comp", &[("speed", 0.85)])
            .unit("amp", &[("model", 0.0), ("cab", 3.0), ("drive", 0.5), ("mid", 0.75)])
            .unit("amp", &[("treble", 0.6), ("bass", 0.7), ("direct", 0.5)])
            .all(&[("groove_swing", 0.24), ("groove_feel", 4.0), ("groove_vary", 0.2), ("groove_ghosts", 0.75)])
            .only("deep", |p| p.all(&[("strings_bright", 0.6), ("strings_sustain", 0.45)]))
            .only("pickup", |p| {
                p.all(&[("strings_bright", 0.9), ("comp_amount", 0.45), ("master_clip", 1.0)])
            })
            .only("open", |p| {
                p.all(&[("strings_bright", 0.55), ("comp_amount", 0.3)])
            })
            .plays(
                0,
                "Bent spoon",
                Grid::Sixteenth,
                "dig:root*84=1.8 . ghost*60 ghost*50 finger:octave*84=0.7 . finger:seventh*78=0.7 finger:octave*82=1.2 .
                 ghost*55 finger:fifth*78=0.8 ghost*50 finger:third*82=0.9 finger:root*78=0.8 . ghost*55 |
                 . finger:root*80=0.8 . ghost*55 slide:fifth*86=1.6 . ghost*50 finger:seventh*80=0.8 . finger:fifth*78=0.8
                 ghost*55 . finger:third*82=0.8 finger:second*76=0.8 finger:root*82=0.8 finger:below*76=0.8",
            )
            .plays(
                1,
                "Greasy",
                Grid::Sixteenth,
                "dig:root*86=2.8 . . . ghost*65 . finger:low_seventh*78=0.8 finger:root*84=1.8 . .
                 ghost*55 finger:third*80=0.8 rake:third*84=0.8 finger:root*76=0.8 ghost*55 .",
            )
            .plays(
                2,
                "Break it down",
                Grid::Sixteenth,
                "slap:octave*88=0.8 ghost*60 ghost*50 slap:octave*82=0.8 ghost*60 finger:seventh*80=0.7
                 ghost*55 finger:fifth*82=0.7 slap:root*90=1.6 . ghost*60 ghost*50 fall:octave*86=2.8 . . .",
            )
            .plays(3, "Two and", Grid::Sixteenth, "dig:root*86=1.4 . . . . . finger:root*80=0.7 . . . ghost*60 . . . . ."),
        // Pulled off the board and thrown back at it, with the hand after it.
        upright("Slap Cat", "Slap & Funk", [-5.3, -12.4, -0.2])
            .pick("strings_kind", "Gut")
            .pick("play_style", "Slap")
            .pick("bass_chord", "6")
            .pick("play_wheel", "Dig")
            .all(&[("hand_place", 0.5), ("hand_hard", 0.8), ("hand_dig", 1.0), ("hand_release", 70.0), ("strings_action", 0.5)])
            .all(&[("strings_sustain", 0.2), ("play_noise", 1.0), ("body_air", 0.2), ("body_size", 0.4)])
            .all(&[("body_distance", 0.55), ("master_clip", 0.2), ("groove_feel", -5.0), ("groove_vary", 0.08)])
            .all(&[("groove_ghosts", 0.22)])
            .only("deep", |p| p.all(&[("strings_bright", 0.7), ("strings_sustain", 0.3), ("body_distance", 0.2)]))
            .only("pickup", |p| {
                p.all(&[("strings_bright", 1.0), ("body_blend", 0.35), ("master_clip", 1.0)])
            })
            .only("open", |p| {
                p.unit("tape", &[("drive", 0.45), ("age", 0.2), ("bump", 0.4), ("wow", 0.05)])
                    .all(&[("amp_direct", 0.7), ("strings_bright", 0.7), ("body_blend", 0.6)])
            })
            .plays(
                0,
                "Tail fins",
                Grid::EighthTriplet,
                "slap:root*88=1.7 . ghost*66 ghost*90 . ghost*70 slap:third*84=1.7 . ghost*66 ghost*90 . ghost*70 |
                 slap:fifth*88=1.7 . ghost*66 ghost*90 . ghost*70 slap:sixth*84=1.7 . slap:fifth*78=0.8 ghost*90 . ghost*70",
            )
            .plays(
                1,
                "Gravel road",
                Grid::EighthTriplet,
                "slap:root*88=0.9 ghost*66 ghost*72 ghost*90 ghost*62 ghost*70
                 slap:fifth*86=0.9 ghost*66 ghost*72 ghost*90 ghost*62 ghost*70",
            )
            .plays(
                2,
                "Clutch",
                Grid::EighthTriplet,
                "slap:octave*90=0.9 slap:sixth*82=0.9 slap:fifth*84=0.9 slap:sixth*86=0.9
                 slap:fifth*80=0.9 slap:third*84=0.9 slap:root*90=0.9 ghost*70 ghost*76 ghost*92 . .",
            )
            .plays(
                3,
                "Backbeat",
                Grid::EighthTriplet,
                "finger:root*70=2.6 . . ghost*92 . . finger:low_fifth*68=2.6 . . ghost*92 . ghost*66",
            ),
    ]
}
