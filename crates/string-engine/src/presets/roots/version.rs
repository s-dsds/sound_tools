//! The other side of the record: the band has gone home and the bass is still there. Long even notes, a hole
//! where the one should be, two or three small ones that lead into the chord, and a second bar that answers
//! the first. All of them a little behind the beat.

use super::roots;
use crate::patch::{Grid, Patch};

pub fn all(take: usize) -> Vec<Patch> {
    let version = |name: &str, volumes: [f32; 2]| {
        roots(take, name, "Version", volumes)
            .pick("play_style", "Thumb")
            .pick("play_wheel", "Vibrato")
            .all(&[("groove_feel", 11.0), ("groove_vary", 0.03), ("groove_ghosts", 0.4), ("master_width", 0.1)])
            // The thumb goes nearer to the neck than a finger does, and would lose the second partial there.
            .only("round", |p| p.all(&[("hand_place", 0.9), ("hand_hard", 0.38), ("strings_bright", 0.5), ("desk_mid", 8.0)]))
            .only("wood", |p| {
                p.all(&[("hand_place", 0.8), ("hand_hard", 0.75), ("strings_bright", 0.75), ("pickup_tone", 1.0)])
                    .all(&[("amp_drive", 0.66), ("amp_mid", 0.9)])
            })
    };
    vec![
        // The one to play first: a thumb, a desk and a slow machine. 66 to 76 bpm.
        version("Thumb and Tape", [-0.4, 1.5])
            .plays(
                0,
                "Answers itself",
                Grid::Sixteenth,
                "thumb:root*92=5.6 . . . . . thumb:third*82=1.7 . thumb:fourth*88=3.7 . . . . . thumb:third*80=1.7 . |
                 thumb:root*92=5.6 . . . . . thumb:low_seventh*82=1.7 .
                 thumb:low_fifth*88=3.7 . . . . . thumb:low_seventh*80=1.7 .",
            )
            .plays(
                1,
                "Hole on the one",
                Grid::Sixteenth,
                ". . . . . . thumb:low_fifth*82=1.7 . thumb:root*92=5.6 . . . . . . . |
                 . . . . thumb:third*82=1.7 . thumb:root*82=1.7 .
                 thumb:low_seventh*90=3.7 . . . thumb:low_fifth*80=1.7 . thumb:low_seventh*80=1.7 .",
            )
            .plays(
                2,
                "Long way down",
                Grid::Sixteenth,
                "thumb:octave*88=7.6 . . . . . . . thumb:seventh*84=3.7 . . . thumb:fifth*84=3.7 . . . |
                 thumb:fourth*86=7.6 . . . . . . . thumb:third*84=3.7 . . . thumb:low_seventh*82=3.7 . . .",
            )
            .plays(
                3,
                "Leaning",
                Grid::Sixteenth,
                "thumb:root*92=1.7 . thumb:root*80=1.7 . . . thumb:root*84=1.7 .
                 thumb:third*88=1.7 . thumb:fourth*82=1.7 . thumb:third*82=1.7 . . . |
                 thumb:root*92=1.7 . thumb:root*80=1.7 . . . thumb:low_seventh*84=1.7 .
                 thumb:low_fifth*88=3.7 . . . thumb:low_seventh*82=1.7 . . .",
            )
            .plays(
                4,
                "Turn and come home",
                Grid::Sixteenth,
                "thumb:root*92=3.7 . . . . . thumb:root*80=1.7 .
                 thumb:fifth*88=3.7 . . . thumb:fourth*82=1.7 . thumb:third*82=1.7 . |
                 thumb:fourth*88=3.7 . . . thumb:third*84=1.7 . thumb:root*82=1.7 .
                 thumb:low_fifth*86=1.7 . thumb:low_seventh*84=1.7 . thumb:low_seventh+1*82=3.4 . . .",
            )
            .plays(
                5,
                "Nearly nothing",
                Grid::Sixteenth,
                "thumb:root*92=11.5 . . . . . . . . . . . . . . . |
                 . . . . . . . . . . . . thumb:low_fifth*78=1.7 . thumb:low_seventh*82=1.7 .",
            ),
        // Foam under the strings, and never a note where you look for it. The drum has the three. 62 to 74 bpm.
        version("Hold the One", [-1.0, 1.5])
            .pick("play_press", "Mute")
            .all(&[("groove_feel", 15.0), ("hand_release", 60.0)])
            .only("round", |p| p.all(&[("hand_mute", 0.12), ("strings_sustain", 0.6), ("desk_mid_hz", 200.0), ("desk_mid", 9.0)]))
            .plays(
                0,
                "On the three",
                Grid::Sixteenth,
                ". . . . . . thumb:low_seventh*80=1.5 . thumb:root*94=5.6 . . . . . . . |
                 . . . . thumb:third*84=1.5 . thumb:fourth*82=1.5 .
                 thumb:root*94=3.6 . . . thumb:low_fifth*78=1.5 . thumb:low_seventh*80=1.5 .",
            )
            .plays(
                1,
                "Up the hill and wait",
                Grid::Sixteenth,
                ". . thumb:third*82=1.5 . thumb:fourth*82=1.5 . thumb:fifth*84=1.5 .
                 thumb:fourth*92=3.6 . . . thumb:third*82=1.5 . thumb:root*84=1.5 . |
                 . . . . . . thumb:low_fifth*80=1.5 . thumb:root*94=6.5 . . . . . . .",
            )
            .plays(
                2,
                "The drop is up there",
                Grid::Sixteenth,
                ". . . . . . . . thumb:octave*90=3.6 . . . thumb:root*86=3.6 . . . |
                 . . . . thumb:fifth*82=1.5 . thumb:seventh*82=1.5 .
                 thumb:octave*90=2.7 . . thumb:fifth*80=0.9 . thumb:third*82=1.5 . .",
            )
            .plays(
                3,
                "Two bars of patience",
                Grid::Sixteenth,
                ". . . . . . . . thumb:root*94=7.5 . . . . . . . |
                 . . . . . . . . . . . . thumb:third*78=1.5 . thumb:low_seventh*78=1.5 .",
            )
            .plays(
                4,
                "Ask twice",
                Grid::Sixteenth,
                ". . . . thumb:root*82=1.5 . thumb:third*84=1.5 . thumb:root*92=3.6 . . . . . . . |
                 . . . . thumb:root*82=1.5 . thumb:third*84=1.5 .
                 thumb:fourth*92=1.5 . thumb:third*84=1.5 . thumb:root*88=3.4 . . .",
            )
            .plays(
                5,
                "Leave it to the hat",
                Grid::Sixteenth,
                ". . . . . . . thumb:low_seventh*78=0.9
                 thumb:root*94=2.7 . . . . . . . | . . . . . . . . thumb:root*88=2.7 . . . . . . .",
            ),
        // One foot after the other, all night. Hardly late, squeezed flat. 68 to 78 bpm, or twice that.
        version("Steady Boots", [-4.2, -0.1])
            .pick("play_style", "Finger")
            .pick("play_wheel", "Tone")
            .all(&[("groove_feel", 4.0), ("groove_vary", 0.0), ("hand_release", 70.0)])
            .only("round", |p| {
                p.all(&[("hand_place", 0.3), ("hand_dig", 0.55), ("comp_amount", 0.7), ("comp_speed", 0.35), ("desk_drive", 0.5)])
            })
            .plays(
                0,
                "Down the road",
                Grid::Sixteenth,
                "finger:root*92=3.4 . . . finger:root*86=3.4 . . .
                 finger:low_seventh*90=3.4 . . . finger:low_fifth*84=1.7 . finger:low_seventh*84=1.7 .",
            )
            .plays(
                1,
                "Four and four",
                Grid::Sixteenth,
                "finger:root*92=3.4 . . . finger:root*86=3.4 . . . finger:third*90=3.4 . . . finger:fourth*86=3.4 . . . |
                 finger:fifth*90=3.4 . . . finger:fourth*86=3.4 . . .
                 finger:third*88=3.4 . . . finger:low_seventh*84=3.4 . . .",
            )
            .plays(
                2,
                "In eighths",
                Grid::Sixteenth,
                "finger:root*92=1.6 . finger:root*78=1.6 . finger:root*88=1.6 . finger:octave*84=1.5 .
                 finger:root*90=1.6 . finger:root*78=1.6 . finger:seventh*84=1.5 . finger:fifth*82=1.5 .",
            )
            .plays(
                3,
                "Climb the gate",
                Grid::Sixteenth,
                "finger:root*92=3.4 . . . finger:third*86=1.6 . finger:fourth*84=1.6 .
                 finger:fifth*90=3.4 . . . finger:fourth*84=1.6 . finger:third*84=1.6 . |
                 finger:root*92=5.5 . . . . . finger:low_seventh*80=1.6 .
                 finger:low_fifth*88=3.4 . . . finger:low_seventh*84=3.4 . . .",
            )
            .plays(
                4,
                "Only the heels",
                Grid::Sixteenth,
                "finger:root*92=1.8 . . . finger:root*88=1.8 . . .
                 finger:root*90=1.8 . . . finger:root*88=1.8 . finger:low_seventh*80=1.5 .",
            )
            .plays(
                5,
                "Double back",
                Grid::Sixteenth,
                ". . finger:root*82=1.6 . finger:root*92=3.4 . . . . . finger:third*82=1.6 . finger:fourth*90=3.4 . . . |
                 . . finger:fourth*82=1.6 . finger:third*90=3.4 . . .
                 . . finger:low_seventh*82=1.6 . finger:root*90=3.4 . . .",
            )
            .plays(
                6,
                "Third floor",
                Grid::Sixteenth,
                "finger:octave*90=1.6 . . . finger:root*88=3.4 . . .
                 finger:octave*88=1.6 . finger:seventh*82=1.6 . finger:root*88=3.4 . . .",
            ),
        // The water goes out and the whole beach moves. Below the note, not above it. 60 to 72 bpm.
        version("Low Tide", [-2.3, 1.5])
            .all(&[("groove_feel", 16.0), ("groove_vary", 0.0), ("hand_release", 160.0), ("master_width", 0.0)])
            .only("round", |p| {
                p.all(&[("hand_hard", 0.25), ("strings_bright", 0.42), ("strings_sustain", 0.9), ("pickup_tone", 0.3)])
                    .all(&[("master_weight", 0.45), ("comp_amount", 0.6), ("desk_low", -2.0), ("desk_mid_hz", 200.0)])
            })
            .plays(
                0,
                "Out",
                Grid::Sixteenth,
                "thumb:root*92=14 . . . . . . . . . . . . . . . |
                 . . . . . . . . thumb:low_fifth*84=3.7 . . . thumb:low_seventh*84=3.7 . . .",
            )
            .plays(
                1,
                "In",
                Grid::Sixteenth,
                "thumb:low_fifth*86=3.7 . . . thumb:low_seventh*86=3.7 . . . thumb:root*94=11 . . . . . . . |
                 . . . . . . . . thumb:third*84=3.7 . . . thumb:root*84=3.7 . . .",
            )
            .plays(
                2,
                "Full moon",
                Grid::Sixteenth,
                "thumb:root*92=7.7 . . . . . . . thumb:fifth*84=7.7 . . . . . . . |
                 thumb:fourth*88=7.7 . . . . . . . thumb:third*84=3.7 . . . thumb:low_seventh*84=3.7 . . .",
            )
            .plays(
                3,
                "Two stones",
                Grid::Sixteenth,
                "thumb:root*94=7 . . . . . . . . . thumb:root*82=5.7 . . . . . |
                 . . . . . . thumb:low_seventh*90=9 . . . . . . . . .",
            )
            .plays(
                4,
                "Driftwood",
                Grid::Sixteenth,
                ". . . . . . . . thumb:octave*84=3.7 . . . thumb:root*90=7.7 . . . |
                 . . . . . . . . thumb:low_seventh*88=5.7 . . . . . thumb:low_fifth*80=1.7 .",
            ),
        // A small loudspeaker on a shelf, and still you know the tune: the middle of the note is in front. 70 to 82 bpm.
        version("Night Transmitter", [-2.0, -0.1])
            .pick("play_style", "Finger")
            .pick("play_wheel", "Tone")
            .all(&[("groove_feel", 8.0), ("groove_vary", 0.05), ("hand_release", 80.0)])
            .only("round", |p| {
                p.all(&[("hand_place", 0.42), ("hand_hard", 0.25), ("strings_bright", 0.45), ("strings_sustain", 0.6)])
                    .all(&[("pickup_tone", 0.6), ("desk_mid_hz", 420.0), ("desk_mid", 6.0), ("desk_drive", 0.55)])
            })
            .plays(
                0,
                "Call sign",
                Grid::Sixteenth,
                "finger:root*90=2.7 . . finger:fifth*82=2.5 . . finger:seventh*86=3.6 .
                 . . finger:octave*84=1.6 . finger:seventh*82=1.6 . . . |
                 finger:fifth*88=2.7 . . finger:fourth*82=2.5 . . finger:third*86=3.6 .
                 . . finger:root*84=1.6 . finger:low_seventh*82=1.6 . . .",
            )
            .plays(
                1,
                "Between stations",
                Grid::Sixteenth,
                ". . finger:root*88=1.6 . . finger:third*84=0.9 . finger:fourth*88=3.6
                 . . . . finger:third*82=0.9 . finger:root*84=1.6 . |
                 . . finger:low_seventh*86=1.6 . . finger:root*84=0.9 . finger:third*88=3.6
                 . . . . . . finger:low_fifth*80=1.6 .",
            )
            .plays(
                2,
                "Long wave",
                Grid::Sixteenth,
                "finger:root*90=7.6 . . . . . . . finger:octave*84=2.6 . . finger:seventh*82=2.6 . . finger:fifth*82=1.6 . |
                 finger:fourth*88=7.6 . . . . . . .
                 finger:third*84=2.6 . . finger:root*82=2.6 . . finger:low_seventh*82=1.6 .",
            )
            .plays(
                3,
                "Static",
                Grid::Sixteenth,
                "finger:root*92=2.6 . . ghost*44 finger:root*82=1.4 . ghost*42 .
                 finger:third*88=2.6 . . ghost*44 finger:fourth*84=1.4 . finger:fifth*82=1.4 .",
            )
            .plays(
                4,
                "Sign off",
                Grid::Sixteenth,
                "finger:octave*88=1.7 . finger:seventh*84=1.7 . finger:fifth*86=3.6 . . .
                 finger:fourth*86=1.7 . finger:third*84=1.7 . finger:root*88=3.6 . . . |
                 . . . . finger:low_fifth*82=1.7 . finger:low_seventh*82=1.7 . finger:root*90=7.6 . . . . . . .",
            ),
        // Shoulder to shoulder where there is no room to dance. Short, warm, three against four. 78 to 90 bpm.
        version("Back Room Rub", [-4.9, -0.1])
            .pick("play_style", "Finger")
            .pick("play_press", "Dig")
            .all(&[("groove_feel", 6.0), ("groove_vary", 0.05), ("groove_ghosts", 0.5), ("hand_release", 45.0)])
            .only("round", |p| {
                p.all(&[("hand_place", 0.35), ("hand_mute", 0.15), ("hand_dig", 0.6), ("strings_sustain", 0.5), ("comp_speed", 0.4)])
            })
            .plays(
                0,
                "Elbows",
                Grid::Sixteenth,
                "finger:root*92=1.6 . . finger:root*84=1.6 . . finger:third*88=1.6 .
                 finger:root*90=1.6 . . finger:low_seventh*84=1.6 . . finger:low_fifth*84=1.6 .",
            )
            .plays(
                1,
                "Tight corner",
                Grid::Sixteenth,
                "finger:root*92=0.9 . finger:root*80=0.9 . . . finger:fifth*86=1.5 .
                 . . finger:fourth*84=1.5 . finger:third*86=1.5 . finger:root*84=1.5 .",
            )
            .plays(
                2,
                "Mind the step",
                Grid::Sixteenth,
                ". . . finger:root*80=0.9 finger:root*92=2.6 . . . . . . finger:third*80=0.9 finger:fourth*90=2.6 . . . |
                 . . . finger:fourth*80=0.9 finger:third*90=2.6 . . .
                 . . . finger:low_seventh*80=0.9 finger:root*90=2.6 . . .",
            )
            .plays(
                3,
                "Wallflower",
                Grid::Sixteenth,
                "finger:root*92=2.6 . . . . . . . . . . . finger:low_fifth*82=1.5 . finger:low_seventh*84=1.5 .",
            )
            .plays(
                4,
                "Keep it on the shelf",
                Grid::Sixteenth,
                "finger:root*92=1.4 . finger:root*76=1.4 . finger:third*86=1.4 . finger:root*78=1.4 .
                 finger:fourth*88=1.4 . finger:third*78=1.4 . finger:root*84=1.4 . finger:low_seventh*80=1.4 .",
            )
            .plays(
                5,
                "Last bus",
                Grid::Sixteenth,
                "finger:root*92=1.6 . . . . . finger:fifth*84=0.9 finger:fifth*76=0.9
                 finger:seventh*88=1.6 . . . . . finger:octave*82=1.5 . |
                 finger:seventh*88=1.6 . . . . . finger:fourth*84=0.9 finger:fourth*76=0.9
                 finger:third*88=1.6 . . . finger:low_seventh*82=1.5 . . .",
            ),
        // The machine runs a little uneven and nobody minds: every note leans into the next. 60 to 72 bpm.
        version("Slow Reel", [-0.4, 1.5])
            .all(&[("groove_feel", 14.0), ("hand_release", 200.0), ("play_slide", 160.0), ("play_legato", 2.0)])
            .all(&[("play_vibrato", 0.1), ("play_vib_rate", 4.6)])
            .only("round", |p| {
                p.all(&[("strings_sustain", 0.9), ("tape_age", 0.6), ("tape_wow", 0.22), ("tape_drive", 0.6), ("desk_mid", 6.0)])
            })
            .plays(
                0,
                "Thread it",
                Grid::Sixteenth,
                "slide:root*90=7.8 . . . . . . . slide:third*86=7.8 . . . . . . . |
                 slide:fourth*88=7.8 . . . . . . . slide:low_seventh*86=7.8 . . . . . . .",
            )
            .plays(
                1,
                "Wind on",
                Grid::Sixteenth,
                "thumb:root*92=5.8 . . . . . slide:fifth*84=9 . . . . . . . . . |
                 thumb:fourth*88=5.8 . . . . . slide:third*84=5.8 . . . . . thumb:low_seventh*82=3.7 . . .",
            )
            .plays(
                2,
                "Splice",
                Grid::Sixteenth,
                "slide:octave*86=3.8 . . . thumb:root*88=7.8 . . . . . . . . . . . |
                 . . . . . . . . slide:fifth*84=3.8 . . . slide:low_seventh*84=3.8 . . .",
            )
            .plays(
                3,
                "Leader tape",
                Grid::Sixteenth,
                ". . . . . . . . . . . . slide:low_seventh*84=3.8 . . . | thumb:root*92=13 . . . . . . . . . . . . . . .",
            )
            .plays(
                4,
                "Both sides",
                Grid::Sixteenth,
                "thumb:root*92=3.7 . . . . . thumb:root*80=1.7 . slide:third*86=5.8 . . . . . thumb:root*82=1.7 . |
                 slide:low_seventh*90=5.8 . . . . . thumb:low_fifth*82=1.7 . slide:root*90=7.8 . . . . . . .",
            ),
        // A light old box with the sun on it, in a major key: it walks more than it rolls. 76 to 88 bpm.
        version("Hollow Morning", [1.6, 0.7])
            .pick("bass_chord", "Major")
            .all(&[("groove_feel", 7.0), ("groove_swing", 0.1), ("hand_release", 90.0), ("master_width", 0.25)])
            .only("round", |p| {
                p.pick("pickup_select", "Neck + Bridge")
                    .all(&[("hand_place", 1.0), ("hand_hard", 0.5), ("strings_bright", 0.6), ("strings_sustain", 0.5)])
                    .all(&[("pickup_tone", 0.6), ("desk_mid_hz", 300.0), ("desk_mid", 6.0)])
            })
            .plays(
                0,
                "Kettle",
                Grid::Sixteenth,
                "thumb:root*90=3.6 . . . thumb:third*82=1.7 . thumb:fifth*84=1.7 .
                 thumb:sixth*88=3.6 . . . thumb:fifth*82=1.7 . thumb:third*80=1.7 .",
            )
            .plays(
                1,
                "Open shutters",
                Grid::Sixteenth,
                "thumb:root*90=5.6 . . . . . thumb:low_fifth*82=1.7 .
                 thumb:root*88=1.7 . thumb:second*80=1.7 . thumb:third*84=3.6 . . . |
                 thumb:fourth*88=5.6 . . . . . thumb:third*82=1.7 . thumb:second*86=3.6 . . . thumb:low_fifth*84=3.6 . . .",
            )
            .plays(
                2,
                "Up the lane",
                Grid::Sixteenth,
                ". . thumb:low_fifth*80=1.7 . thumb:low_fifth+2*82=1.7 . thumb:root*90=3.6 .
                 . . . . thumb:third*82=1.7 . thumb:second*80=1.7 . |
                 . . thumb:root*82=1.7 . thumb:second*82=1.7 . thumb:third*90=3.6 . . . . . thumb:fifth*82=1.7 . . .",
            )
            .plays(
                3,
                "Second cup",
                Grid::Sixteenth,
                "thumb:octave*86=3.6 . . . thumb:fifth*82=3.6 . . . thumb:third*84=3.6 . . . thumb:root*86=3.6 . . .",
            )
            .plays(
                4,
                "Goat on the path",
                Grid::Sixteenth,
                "thumb:root*90=1.7 . . . . . thumb:root*80=1.7 . . . thumb:third*84=1.7 . thumb:fifth*84=1.7 . . . |
                 thumb:sixth*88=1.7 . . . . . thumb:fifth*80=1.7 . . . thumb:low_fifth*84=3.6 . . . . .",
            ),
    ]
}
