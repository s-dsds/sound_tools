//! Music written as text: names of notes, chords that are held, lines that are played.

use string_engine::kind::Kind;
use string_engine::RenderNote;

/// The key of a note: "C4" is 60, "A1" the open A string of a bass, "Bb2" and "F#3" work too.
pub fn key(name: &str) -> Option<u8> {
    let mut letters = name.chars();
    let base = match letters.next()? {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = letters.as_str();
    let (shift, octave) = match rest.strip_prefix('#') {
        Some(octave) => (1, octave),
        None => rest.strip_prefix('b').map_or((0, rest), |octave| (-1, octave)),
    };
    u8::try_from(12 * (octave.parse::<i32>().ok()? + 1) + base + shift).ok()
}

pub fn name(key: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
    format!("{}{}", NAMES[key as usize % 12], i32::from(key) / 12 - 1)
}

/// One key, or some at once: "A3+C4+E4".
fn keys(text: &str) -> Result<Vec<u8>, String> {
    text.split('+').map(|n| key(n).ok_or_else(|| format!("{n:?} is not a note (in {text:?})"))).collect()
}

/// Chords that are held for a pattern: "E3:16 A3:8 G2+B2+D3+F3:4*70", a length in beats after each
/// and maybe a velocity in percent. "-:4" is a rest. The left hand is where it has to be a hair before
/// the beat, as people's hands are, and lets go of the old chord when it has the new one.
pub fn chords(start: f64, early: f64, text: &str) -> Result<Vec<RenderNote>, String> {
    let mut out: Vec<RenderNote> = Vec::new();
    let mut beat = start;
    for word in text.split_whitespace() {
        let wrong = || format!("{word:?} is not a chord with a length");
        let (what, rest) = word.split_once(':').ok_or_else(wrong)?;
        let (length, velocity) = rest.split_once('*').unwrap_or((rest, "78"));
        let length: f64 = length.parse().map_err(|_| wrong())?;
        let velocity: f32 = velocity.parse().map_err(|_| wrong())?;
        if what != "-" {
            // Nothing is before the first beat of the song.
            let on = (beat - early).max(start.min(beat));
            for k in keys(what)? {
                // A key that is wanted again has to come up first.
                if let Some(same) = out.iter_mut().rev().find(|n| n.key == k && n.beat + n.beats > on - 0.03) {
                    same.beats = on - 0.03 - same.beat;
                }
                out.push(RenderNote::new(on, beat + length - early + 0.01 - on, k, velocity / 100.0));
            }
        }
        beat += length;
    }
    Ok(out)
}

/// How a line is played.
#[derive(Clone, Copy)]
pub struct Manner {
    /// Beats of a step.
    pub step: f64,
    /// As the Swing of the instruments: every other step is late, at 1 by a third of a step.
    pub swing: f64,
    /// Beats that slides and rakes start early, so that they arrive on the beat.
    pub slide: f64,
    pub rake: f64,
}

/// A line played by hand, one word a step: `.` is nothing new, `|` is only for the eye, and a note is
/// `[style:]A1[*velocity in percent][=length in steps][~]`; keys at once are joined with `+`. `~` ties
/// it to the next one: its key stays down until that one is, which hammers, pulls off or slides.
pub fn line(kind: Kind, start: f64, how: Manner, text: &str) -> Result<Vec<RenderNote>, String> {
    struct Word {
        at: usize,
        style: Option<usize>,
        keys: Vec<u8>,
        velocity: f32,
        length: f64,
        tied: bool,
    }
    let mut words: Vec<Word> = Vec::new();
    for (at, word) in text.split_whitespace().filter(|w| *w != "|").enumerate() {
        if word == "." {
            continue;
        }
        let wrong = |what: &str| format!("{word:?}: {what}");
        let (rest, tied) = word.strip_suffix('~').map_or((word, false), |r| (r, true));
        let (rest, length) = rest.split_once('=').unwrap_or((rest, "0.9"));
        let (rest, velocity) = rest.split_once('*').unwrap_or((rest, "78"));
        let (style, notes) = match rest.split_once(':') {
            Some((style, notes)) => (Some(kind.style_named(style).ok_or_else(|| wrong("no such style"))?), notes),
            None => (None, rest),
        };
        words.push(Word {
            at,
            style,
            keys: keys(notes)?,
            velocity: velocity.parse::<f32>().map_err(|_| wrong("velocity"))? / 100.0,
            length: length.parse().map_err(|_| wrong("length"))?,
            tied,
        });
    }
    // Where a step is; lengths need not be whole.
    let beat = |at: f64| {
        let late = if at.rem_euclid(2.0) == 1.0 { how.swing / 3.0 } else { 0.0 };
        start + (at + late) * how.step
    };
    // Nobody is a machine: up to 3 ms or so either way, the same each time.
    let loose = |at: usize| ((at * 7919 + 13) % 17) as f64 / 17.0 * 0.008;
    let mut out = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let lead = |w: &Word| match w.style.map(|s| kind.styles()[s].key) {
            Some("slide") => how.slide,
            Some("rake") => how.rake,
            _ => 0.0,
        };
        let on = beat(w.at as f64) + loose(w.at) - lead(w);
        let next = words.get(i + 1).map(|n| beat(n.at as f64) + loose(n.at) - lead(n));
        let off = match next {
            Some(next) if w.tied => next + 0.06,
            // Fingers that touch would play legato; these do not.
            Some(next) => beat(w.at as f64 + w.length).min(next - 0.02),
            None => beat(w.at as f64 + w.length),
        };
        if let Some(style) = w.style {
            // The style key is down just while the note begins.
            out.push(RenderNote::new((on - 0.015).max(0.0), 0.03, kind.style_key() + style as u8, 1.0));
        }
        out.extend(w.keys.iter().map(|k| RenderNote::new(on, off - on, *k, w.velocity)));
    }
    Ok(out)
}
