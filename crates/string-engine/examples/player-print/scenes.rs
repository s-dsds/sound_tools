//! Phrases and patterns to look at: what the four instruments are for.

use string_engine::kind::Kind;
use string_engine::patch::{Degree, Grid, Groove, Part, Patch, Step, Stroke};

pub struct Note {
    pub beat: f64,
    pub beats: f64,
    pub key: u8,
    pub velocity: f32,
}

pub struct Scene {
    pub name: &'static str,
    pub about: &'static str,
    pub patch: Patch,
    pub bpm: f64,
    pub beats: f64,
    /// Whether the song runs.
    pub song: bool,
    pub notes: Vec<Note>,
}

/// `beat length key velocity`, separated by commas.
fn notes(text: &str) -> Vec<Note> {
    let one = |note: &str| {
        let v: Vec<f64> = note.split_whitespace().map(|n| n.parse().expect("a number")).collect();
        Note { beat: v[0], beats: v[1], key: v[2] as u8, velocity: (v.get(3).copied().unwrap_or(100.0) / 127.0) as f32 }
    };
    text.split(',').filter(|t| !t.trim().is_empty()).map(one).collect()
}

/// Chords held one after the other: `beat length key+key+key`.
fn chords(text: &str) -> Vec<Note> {
    let mut out = Vec::new();
    for chord in text.split(',') {
        let v: Vec<&str> = chord.split_whitespace().collect();
        let (beat, beats): (f64, f64) = (v[0].parse().expect("a beat"), v[1].parse().expect("a length"));
        // Fingers do not land together.
        for (i, key) in v[2].split('+').enumerate() {
            let late = i as f64 * 0.006;
            out.push(Note { beat: beat + late, beats: beats - late, key: key.parse().expect("a key"), velocity: 0.8 });
        }
    }
    out
}

/// The same keys once a second in every style, by the style keys.
fn styles(kind: Kind, keys: &str) -> Vec<Note> {
    let one = |i: u8| {
        let mut n = notes(&format!("{} 0.9 {}", f64::from(i) - 0.05 * f64::from(i.min(1)), kind.style_key() + i));
        n.extend(chords(&format!("{i} 0.6 {keys}")));
        n
    };
    (0..12).flat_map(one).collect()
}

/// A pattern in words: `.` is a rest, else `what[/style[/velocity[/length]]]`. On basses `what` is a
/// degree (1 2 3 4 5 6 7 8 10 L5 L7 - + w); on guitars A (all), H, L (high, low) or `n` and a
/// degree; with `v` or `^` at its end the stroke, and `+2` or `-1` after a colon a shift.
pub fn groove(kind: Kind, grid: Grid, text: &str) -> Groove {
    let mut g = Groove::empty();
    g.grid = grid;
    let words: Vec<&str> = text.split_whitespace().filter(|w| *w != "|").collect();
    g.len = words.len() as u8;
    for (step, word) in g.steps.iter_mut().zip(words) {
        if word != "." {
            *step = parse(kind, word);
        }
    }
    g
}

fn parse(kind: Kind, word: &str) -> Step {
    let mut parts = word.split('/');
    let mut what = parts.next().unwrap_or("1");
    let mut step = Step { on: true, velocity: 0.8, ..Step::OFF };
    if let Some((w, shift)) = what.split_once(':') {
        (what, step.shift) = (w, shift.parse().expect("a shift"));
    }
    if let Some(w) = what.strip_suffix('v') {
        (what, step.stroke) = (w, Stroke::Down);
    } else if let Some(w) = what.strip_suffix('^') {
        (what, step.stroke) = (w, Stroke::Up);
    }
    let degree = if let Some(d) = what.strip_prefix('n') {
        step.part = Part::Note;
        d
    } else {
        what
    };
    match degree {
        "A" => step.part = Part::All,
        "H" => step.part = Part::High,
        "L" => step.part = Part::Low,
        d => {
            use Degree::*;
            const NAMES: [&str; 14] = ["1", "2", "3", "4", "5", "6", "7", "8", "10", "L5", "L7", "-", "+", "w"];
            const DEGREES: [Degree; 14] =
                [Root, Second, Third, Fourth, Fifth, Sixth, Seventh, Octave, Tenth, LowFifth, LowSeventh, Below, Above, Walk];
            step.degree = DEGREES[NAMES.iter().position(|n| *n == d).unwrap_or_else(|| panic!("no degree {d:?} in {word:?}"))];
        }
    }
    if let Some(style) = parts.next().filter(|s| !s.is_empty()) {
        step.style = kind.style_named(style).unwrap_or_else(|| panic!("{kind:?} has no style {style:?}")) as u8;
    }
    if let Some(velocity) = parts.next() {
        step.velocity = velocity.parse::<f32>().expect("a velocity") / 100.0;
    }
    if let Some(length) = parts.next() {
        step.length = length.parse().expect("a length");
    }
    step
}

fn with_groove(patch: Patch, grid: Grid, text: &str) -> Patch {
    let g = groove(patch.kind, grid, text);
    patch.groove(0, g).with("groove_on", 1.0)
}

pub fn all() -> Vec<Scene> {
    use Kind::*;
    let quiet = |kind| Patch::init(kind).with("groove_vary", 0.0);
    vec![
        Scene {
            name: "upright-walk",
            about: "ii V I in C, four to the bar with a skipped note here and there. One key a chord.",
            patch: with_groove(
                quiet(Upright).with("groove_swing", 0.9).with("groove_vary", 0.3),
                Grid::Eighth,
                "w/finger/85/1.9 . w/finger/75/1.9 . w/finger/85/1.9 . w/finger/75/1 w/ghost/50 w/finger/85/1.9 . w/finger/75/1.9 . w/finger/90/1 w/ghost/40 w/finger/75/1.9 .",
            ),
            bpm: 140.0,
            beats: 16.0,
            song: true,
            notes: chords("0 3.95 38+41+45+48, 4 3.95 31+35+41, 8 7.9 36+40+47"),
        },
        Scene {
            name: "upright-legato",
            about: "By hand: a slide up, hammers and pulls, a trill, a slide back, a fall (style key).",
            patch: quiet(Upright),
            bpm: 90.0,
            beats: 8.0,
            song: false,
            notes: notes(
                "0 0.9 33, 0.8 1 36, 1.75 0.6 43, 2.5 1.4 38 110, 2.75 0.12 40, 3.0 0.12 40, 3.25 0.12 40, 4 0.3 28 20, 4.5 0.9 29 124,
                 5.9 0.3 20, 6 0.8 45",
            ),
        },
        Scene {
            name: "upright-dnb",
            about: "Two bars over a break at 172: ghosts, rakes, an octave, a slide into the turn.",
            patch: with_groove(
                quiet(Upright),
                Grid::Sixteenth,
                "1/finger/90/2 . . 1/ghost/50 8/rake/85/1.5 . 1/ghost/40 . . . 5/finger/80/2 . L7/slide/85/2 . 1/ghost/45 . | \
                 1/dig/95/3 . . . . 1/ghost/50 10/finger/80/1 8/finger/75/1 . . L5/slap/90/2 . . -/finger/70/1 1/fall/90/2 .",
            ),
            bpm: 172.0,
            beats: 8.0,
            song: true,
            notes: chords("0 7.9 33"),
        },
        Scene {
            name: "upright-styles",
            about: "One note in every style, by its style key; the last two are bow and wood.",
            patch: quiet(Upright),
            bpm: 60.0,
            beats: 12.0,
            song: false,
            notes: styles(Upright, "38"),
        },
        Scene {
            name: "roots-styles",
            about: "The A at the fifth fret in every style: finger thumb mute pick | ghost stop slide fall | hammer harmonic octave drop.",
            patch: quiet(Roots).with("play_neck", 5.0),
            bpm: 60.0,
            beats: 12.0,
            song: false,
            notes: styles(Roots, "33"),
        },
        Scene {
            name: "offbeat-styles",
            about: "Am in every style: chop strum scratch double | line pluck slide rake | choke harmonic tremolo splash.",
            patch: quiet(Offbeat),
            bpm: 60.0,
            beats: 12.0,
            song: false,
            notes: styles(Offbeat, "57+60+64"),
        },
        Scene {
            name: "wacka-styles",
            about: "Am7 in every style: stab strum scratch chuck | hammer slide line bend | shake rake harmonic quack.",
            patch: quiet(Wacka),
            bpm: 60.0,
            beats: 12.0,
            song: false,
            notes: styles(Wacka, "57+60+64+67"),
        },
        Scene {
            name: "wacka-notes",
            about: "The same with one key: a line on the G string and above.",
            patch: quiet(Wacka),
            bpm: 60.0,
            beats: 12.0,
            song: false,
            notes: styles(Wacka, "64"),
        },
        Scene {
            name: "roots-one-drop",
            about: "Am to G, two bars each: weight on one and three, rests, a slide, the low fifth. Neck at 5.",
            patch: with_groove(
                quiet(Roots).with("play_neck", 5.0),
                Grid::Sixteenth,
                "1/finger/95/3 . . . 1/finger/70/1.5 . 3/finger/80/1.5 . 5/finger/90/3 . . . . . L7/slide/75/1.6 . | \
                 1/finger/95/3 . . 1/ghost/50 . . 8/finger/80/1 7/finger/75/1 5/finger/85/3 . . . L5/thumb/80/1.8 . L7/finger/75/1.8 .",
            ),
            bpm: 74.0,
            beats: 16.0,
            song: true,
            notes: chords("0 7.95 33+36+40, 8 7.95 31+35+38"),
        },
        Scene {
            name: "roots-drop",
            about: "By hand: mute, hammer, octave, and the drop into the echo. Style keys from C0.",
            patch: quiet(Roots),
            bpm: 70.0,
            beats: 8.0,
            song: false,
            notes: notes("0 1 14, 0.1 0.4 33, 0.6 0.4 33, 1.4 0.5 20, 1.5 0.9 36, 2.9 0.5 22, 3 0.9 31, 4.4 0.6 23, 4.5 2 33"),
        },
        Scene {
            name: "offbeat-skank",
            about: "Am G F G, three keys a chord: chop on the and, a double before the turn, bubble under the palm.",
            patch: with_groove(
                quiet(Offbeat),
                Grid::Sixteenth,
                ". n1/line/60 A/chop/85 . . n1/line/55 A/chop/80 A/scratch/40 . . A/chop/85 . . n5/line/60 A/double/80 .",
            ),
            bpm: 76.0,
            beats: 8.0,
            song: true,
            notes: chords("0 1.97 57+60+64, 2 1.97 55+59+62, 4 1.97 53+57+60, 6 1.97 55+59+62"),
        },
        Scene {
            name: "offbeat-ska",
            about: "Ska: up on every and. One finger, F Bb C7.",
            patch: with_groove(quiet(Offbeat).with("chord_keys", 1.0), Grid::Eighth, ". A/chop/85 . A/chop/80 . A/chop/85 . A/splash/90"),
            bpm: 126.0,
            beats: 8.0,
            song: true,
            notes: chords("0 3.95 53, 4 1.95 58, 6 1.95 60"),
        },
        Scene {
            name: "offbeat-hands",
            about: "By hand: a strum, a slow rake, harmonics, a slide, tremolo; the last chord changed with overlap.",
            patch: quiet(Offbeat),
            bpm: 80.0,
            beats: 12.0,
            song: false,
            notes: {
                let mut n = notes("0 1 25, 1.9 1 31, 3.9 1 33, 5.9 1 30, 7.4 2.1 34");
                n.extend(chords("0.1 1.5 57+60+64, 2 1.6 53+57+60, 4 1.5 57+60+64, 6 1.2 55+59+62, 7.5 1.5 57+60+64, 10 1 57+60+64, 10.9 1 55+59+62"));
                n
            },
        },
        Scene {
            name: "wacka-jb",
            about: "E9 on the one, sixteenths that never stop, the hammer from two frets below. One finger.",
            patch: with_groove(
                quiet(Wacka).with("chord_keys", 1.0).with("chord_strings", 2.0),
                Grid::Sixteenth,
                "A/stab/95 . A/scratch/50 A/scratch/45 A/scratch/60 A/scratch/40 A/hammer/85/1.5 . | \
                 A/scratch/55 A/stab/85 A/scratch/45 A/stab/75 A/chuck/90 A/scratch/40 H/stab/80 H/scratch/40",
            ),
            bpm: 108.0,
            beats: 8.0,
            song: true,
            notes: chords("0 3.95 52, 4 3.95 57"),
        },
        Scene {
            name: "wacka-shaft",
            about: "Hi-hat on a guitar: dead sixteenths, the foot opens on the way up.",
            patch: with_groove(
                quiet(Wacka).with("chord_keys", 1.0),
                Grid::Sixteenth,
                "A/scratch/80 . A/scratch/60 A/scratch/70 A/scratch/75 A/scratch/50 A/scratch/60 A/scratch/50",
            ),
            bpm: 118.0,
            beats: 4.0,
            song: true,
            notes: chords("0 3.95 53"),
        },
        Scene {
            name: "wacka-hands",
            about: "By hand: double stops, a line with hammers, a bend, a rake, a shake, a quack.",
            patch: quiet(Wacka),
            bpm: 96.0,
            beats: 16.0,
            song: false,
            notes: {
                let mut n = notes(
                    "2 0.4 57, 2.3 0.5 60, 2.75 0.4 62, 3.1 0.5 64, 3.9 0.6 31, 4 1.4 64, 5.9 0.6 33, 6 1.2 64, 7.9 1.5 32, 10.4 0.6 35, 12.4 0.6 25",
                );
                n.extend(chords("0 0.4 64+69, 0.5 0.4 62+67, 1 0.9 60+64, 8 1.4 62+66+69+72, 10.5 1.4 62+66+69+72, 12.5 1.4 57+60+64+67"));
                n
            },
        },
        Scene {
            name: "offbeat-lines",
            about: "Ranglin in the solo: single notes that overlap, a slide, double stops, back to the chop.",
            patch: quiet(Offbeat).with("play_style", 1.0).with("play_legato", 3.0),
            bpm: 120.0,
            beats: 12.0,
            song: false,
            notes: {
                let mut n = notes(
                    "0 0.55 60, 0.5 0.55 62, 1 0.55 64, 1.5 1 67, 2.5 0.5 64, 3 0.9 69, 3.95 0.3 67, 4.2 0.3 64, 4.5 1.4 62, 7.9 3 24",
                );
                n.extend(chords("6 0.45 64+67, 6.5 0.45 62+65, 7 0.9 60+64, 8.5 0.4 60+64+67, 9.5 0.4 60+64+67, 10.5 0.4 59+62+65"));
                n
            },
        },
        Scene {
            name: "wacka-right",
            about: "Left hand E9 (E G# D F#), right hand C6 D6 E6 F6: down, up, scratches, high strings, tremolo, stop.",
            patch: quiet(Wacka),
            bpm: 104.0,
            beats: 8.0,
            song: false,
            notes: {
                let mut n = chords("0.6 7 52+56+62+66");
                n.extend(notes(
                    "0 0.1 88, 0.25 0.1 89, 0.5 0.1 88, 1 0.2 84, 1.25 0.1 89, 1.5 0.1 88, 1.75 0.2 86, 2 0.1 88, 2.5 0.2 90, 3 0.5 91,
                     3.75 0.1 86, 4 0.2 85, 4.5 0.2 87, 5 0.9 94, 6 0.5 84, 6.75 0.1 95",
                ));
                n
            },
        },
        Scene {
            name: "roots-right",
            about: "Left hand on D, then G; right hand root, octave, half step below, fifth, ghost, roll.",
            patch: quiet(Roots).with("play_neck", 5.0),
            bpm: 78.0,
            beats: 8.0,
            song: false,
            notes: notes(
                "0 3.9 38, 4 3.9 31, 0 0.7 84, 0.75 0.2 89, 1 0.4 88, 1.5 0.4 91, 2 0.9 84, 3 0.4 86, 3.5 0.4 85, 4 0.9 84, 5 0.4 93, 5.5 1 94,
                 7 0.7 92",
            ),
        },
    ]
}
