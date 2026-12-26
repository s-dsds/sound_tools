//! Each factory preset with its first pattern over two chords.

use crate::score::{chords, line, Manner};
use crate::sound::{fade, frames, loudness, master, Sound, RATE};
use string_engine::{factory_patches, factory_take, render, Kind, Patch};

/// The tempo a preset was made for, from the words in its name and category.
fn bpm(p: &Patch) -> f64 {
    let about = format!("{} {}", p.name, p.category).to_lowercase();
    const TABLE: [(&str, f64); 16] = [
        ("drum & bass", 172.0), ("break", 170.0), ("half-", 170.0), ("jungle", 170.0), ("slap shuffle", 168.0), ("walking", 140.0),
        ("ballad", 62.0), ("smoke after", 62.0), ("dusty", 84.0), ("ska", 140.0), ("rocksteady", 88.0), ("steppers", 74.0),
        ("jazz", 126.0), ("downtempo", 84.0), ("bowed", 80.0), ("disco", 116.0),
    ];
    let usual = match p.kind {
        Kind::Upright | Kind::Wacka => 104.0,
        Kind::Offbeat => 76.0,
        // Nobody plays the effect: it is not in the list below.
        Kind::Roots | Kind::Dubwise => 74.0,
    };
    TABLE.iter().find(|(word, _)| about.contains(word)).map_or(usual, |t| t.1)
}

/// Two chords that suit the kind and its way of taking keys, half of the time each.
fn two_chords(p: &Patch, half: f64) -> String {
    let (first, second) = match p.kind {
        Kind::Upright => ("A1", "D2"),
        Kind::Roots => ("G1", "C2"),
        kind => {
            // As played wants whole chords; all others are played with one finger.
            let whole = p.get("chord_keys") == Some(0.0);
            match (kind, whole) {
                (Kind::Offbeat, true) => ("G3+Bb3+D4", "G3+C4+Eb4"),
                (Kind::Offbeat, false) => ("G3", "C4"),
                (_, true) => ("G3+B3+D4+F#4", "G3+C#4+E4+B4"),
                (_, false) => ("E3", "A3"),
            }
        }
    };
    format!("{first}:{half} {second}:{}", half - 0.1)
}

/// Two bars in eighths for a preset without patterns.
fn by_hand(kind: Kind) -> &'static str {
    match kind {
        Kind::Upright => "A1=1.8 . C2=1.8 . E2=1.8 . G2 E2 | D2=1.8 . F2=1.8 . A2=1.8 . C3 A2 | D2=6",
        Kind::Roots | Kind::Dubwise => "G1=1.8 . G1 Bb1=1.8 . D2=1.8 . . | C2=1.8 . C2 Eb2=1.8 . G2=1.8 . . | G1=6",
        Kind::Offbeat => ". G3+Bb3+D4 . G3+Bb3+D4 . G3+Bb3+D4 . G3+Bb3+D4 | . G3+C4+Eb4 . G3+C4+Eb4 . G3+C4+Eb4 . G3+C4+Eb4",
        Kind::Wacka => "G#3+D4+F#4 . . G#3+D4+F#4 . G#3+D4+F#4 . . | G3+C#4+B4 . . G3+C#4+B4 . G3+C#4+B4 . . | G#3+D4+F#4",
    }
}

/// Eight to ten seconds of it as loud as it is, and its tempo.
pub fn play_one(p: &Patch) -> Result<(Sound, f64), String> {
    let bpm = bpm(p);
    // Whole bars, as near to four seconds a chord as they come.
    let half = 4.0 * (4.2 * bpm / 60.0 / 4.0).round().max(1.0);
    let has_pattern = !p.grooves[0].is_empty();
    let notes = if has_pattern {
        chords(0.0, 0.012 * bpm / 60.0, &two_chords(p, half))?
    } else {
        line(p.kind, 0.0, Manner { step: 0.5, swing: 0.0, slide: 0.0, rake: 0.0 }, by_hand(p.kind))?
    };
    let patch = p.clone().with("groove_on", f32::from(u8::from(has_pattern))).with("groove_slot", 0.0);
    let seconds = (2.0 * half * 60.0 / bpm + 1.2).clamp(8.0, 10.0);
    let [l, r] = render(&patch, RATE, &notes, bpm, seconds);
    let mut sound = [l, r];
    sound.iter_mut().for_each(|s| s.truncate(frames(seconds)));
    Ok((sound, bpm))
}

/// The same as a file: the sound, its tempo, and how loud the preset was by itself.
pub fn render_one(p: &Patch) -> Result<(Sound, f64, f32), String> {
    let (mut sound, bpm) = play_one(p)?;
    let own = loudness(&sound);
    master(&mut sound, -17.0);
    fade(&mut sound, 0.0, 0.8);
    Ok((sound, bpm, own))
}

/// All of them in all takes, or in one, with their place in the list of their kind.
pub fn list(only: Option<&str>) -> Vec<(usize, &'static Patch)> {
    let mut all = Vec::new();
    for kind in Kind::INSTRUMENTS {
        for (t, _) in kind.takes().iter().enumerate().filter(|(_, t)| only.is_none_or(|o| o == t.key)) {
            all.extend((0..factory_patches(kind).len()).map(|i| (i + 1, factory_take(kind, i, t))));
        }
    }
    all
}

/// A name for a file.
pub fn slug(name: &str) -> String {
    let words = name.to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), " ");
    words.split_whitespace().collect::<Vec<_>>().join("-")
}
