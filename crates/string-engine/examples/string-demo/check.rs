//! What can be said about a track without ears: how loud everybody is in every section, whether the
//! bass is with the drums, and which notes are over which chord.

use crate::band::Part;
use crate::score::name;
use crate::sound::{gain, loudness, Sound, RATE};
use crate::tab;
use crate::tracks::{Mixed, Track};
use string_engine::player::Action;

pub fn print(track: &Track, m: &Mixed) {
    balance(track, m);
    echoes(track, m);
    together(track, m);
    harmony(track);
}

pub fn print_tab(track: &Track) {
    for part in &track.parts {
        println!("\n=== {}: {}", track.name, part.label);
        // From the first bar line on.
        let first = (track.from / 4.0).floor() * 4.0;
        let ahead = (track.from - first) * 60.0 / track.bpm;
        let hands: Vec<(f64, Action)> = part.hands(track.from, track.frames()).into_iter().map(|(t, a)| (t + ahead, a)).collect();
        println!("{}", tab::write(part.patch.kind, &hands, track.bpm, track.to - first + 4.0));
    }
}

fn piece(sound: &Sound, from: f64, to: f64) -> Sound {
    let n = sound[0].len();
    let (a, b) = (((from * RATE) as usize).min(n), ((to * RATE) as usize).min(n));
    [sound[0][a..b].to_vec(), sound[1][a..b].to_vec()]
}

/// The spans of the sections, in seconds.
fn sections(track: &Track) -> Vec<(&'static str, f64, f64)> {
    let ends = track.sections.iter().skip(1).map(|s| s.0).chain([f64::INFINITY]);
    let at = |beat: f64| if beat.is_finite() { track.seconds_at(beat) } else { track.seconds() };
    track.sections.iter().zip(ends).map(|(s, end)| (s.1, at(s.0), at(end))).collect()
}

fn balance(track: &Track, m: &Mixed) {
    println!("  LUFS by section, before the limiter; in brackets what the preset was turned by, dB");
    print!("  {:32}", "");
    let sections = sections(track);
    sections.iter().for_each(|s| print!("{:>9.9}", s.0));
    println!();
    let row = |sound: &Sound| {
        for (_, from, to) in &sections {
            let l = loudness(&piece(sound, *from, *to));
            if l < -60.0 { print!("{:>9}", "-") } else { print!("{l:9.1}") }
        }
        println!();
    };
    for s in &m.strips {
        print!("  {:<25} ({:+.1})", s.label, s.turned);
        row(&s.sound);
    }
    if let Some(back) = &m.back {
        print!("  {:<32}", "back from the send");
        row(back);
    }
    print!("  {:<32}", "mix, as written");
    sections.iter().for_each(|(_, from, to)| print!("{:9.1}", loudness(&piece(&m.mix, *from, *to))));
    println!();
}

/// What the effects add by themselves: how loud it is in each section, and how much of it is low. Echoes of
/// lows are mud: in a kick or a bass a third and more of the power is under 150 Hz.
fn echoes(track: &Track, m: &Mixed) {
    let channels = track.parts.iter().map(|p| &p.channel).chain([&track.kit.channel]);
    let behind = channels.zip(&m.strips).filter_map(|(c, s)| c.through.as_deref().map(|e| (s.label, e, s.strokes().clone(), s.turned)));
    let shared = track.shared().map(|e| ("all", e, if m.back.is_some() { track.sent(&m.strips) } else { m.mix.clone() }, 0.0));
    let mut all: Vec<_> = behind.chain(shared).collect();
    if all.is_empty() {
        return;
    }
    println!("  what the effects add, LUFS by section, and the share of it under 150 Hz");
    for (label, effect, sound, turned) in all.drain(..) {
        let mut added = effect.added(sound, track.from);
        added.iter_mut().flatten().for_each(|x| *x *= gain(turned));
        // A desk or a tape adds nothing of its own.
        if loudness(&added) < -60.0 {
            continue;
        }
        print!("  {:<32}", format!("{}, {}", label.split(':').next().unwrap_or(label), effect.name()));
        for (_, from, to) in sections(track) {
            let l = loudness(&piece(&added, from, to));
            if l < -60.0 { print!("{:>9}", "-") } else { print!("{l:9.1}") }
        }
        println!("   {:.1} %", 100.0 * low(&added));
    }
}

/// Share of the power under 150 Hz, by two filters of 12 dB an octave.
fn low(sound: &Sound) -> f64 {
    let c = 1.0 - (-std::f64::consts::TAU * 150.0 / RATE).exp();
    let (mut under, mut all) = (0.0, 1e-20);
    for side in sound {
        let mut s = [0.0f64; 2];
        for x in side {
            s[0] += (f64::from(*x) - s[0]) * c;
            s[1] += (s[0] - s[1]) * c;
            under += s[1] * s[1];
            all += f64::from(*x) * f64::from(*x);
        }
    }
    under / all
}

/// Where a stroke starts near `at`, in seconds: the first rise out of what was there before that is a
/// good part of the largest one around. Only the first: a low string rises again with every swing.
fn onset(x: &[f32], at: f64) -> Option<f64> {
    let index = |t: f64| ((t * RATE).max(0.0) as usize).min(x.len());
    let start = (at - 0.045).max(0.0);
    // The envelope in pieces of half a millisecond, and by how much it is over the 20 ms before.
    let most = |x: &[f32]| x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let env: Vec<f32> = x[index(start)..index(at + 0.075)].chunks(24).map(most).collect();
    let rises: Vec<f32> = (0..env.len()).map(|i| env[i] - most(&env[i.saturating_sub(40)..i])).collect();
    let best = rises.iter().skip(20).fold(0.0f32, |m, r| m.max(*r));
    let first = rises.iter().skip(20).position(|r| *r > 0.3 * best)? + 20;
    (best > 0.01).then_some(start + first as f64 * 0.0005)
}

/// Sharpens strokes: the difference of neighbours, so that what rings low does not hide them.
fn edges(s: &Sound) -> Vec<f32> {
    let mono: Vec<f32> = s[0].iter().zip(&s[1]).map(|(l, r)| l + r).collect();
    mono.windows(2).map(|w| 6.0 * (w[1] - w[0])).collect()
}

fn together(track: &Track, m: &Mixed) {
    println!("  milliseconds: the middle, in brackets 10 and 90 percent and how many");
    let Some(drums) = m.strips.last() else { return };
    let drums = edges(drums.strokes());
    for (part, strip) in track.parts.iter().zip(&m.strips) {
        let (label, stem) = (strip.label, edges(strip.strokes()));
        let strokes = strokes(track, part);
        // Against the grid, for all; against the drum, where one hits on the same step.
        let mut grid = Vec::new();
        let mut hand = Vec::new();
        let mut kit = Vec::new();
        for &t in &strokes {
            let Some(own) = onset(&stem, t) else { continue };
            hand.push(1000.0 * (own - t));
            let step = 60.0 / track.bpm / 4.0;
            grid.push(1000.0 * (own - (own / step).round() * step));
            if let Some(hit) = onset(&drums, t) {
                kit.push(1000.0 * (own - hit));
            }
        }
        println!("  {label:<32} strokes {:3}   heard after the stroke {}   to the sixteenths {}   to a drum nearby {}",
            strokes.len(), spread(&hand), spread(&grid), spread(&kit));
        for (beat, key) in twice(track, part) {
            println!("    {} is struck twice at beat {:.2} of bar {}", name(key), beat % 4.0 + 1.0, (beat / 4.0) as usize);
        }
    }
}

/// Middle, and between which most are.
fn spread(x: &[f64]) -> String {
    if x.is_empty() {
        return "-".into();
    }
    let mut x = x.to_vec();
    x.sort_by(f64::total_cmp);
    let at = |q: f64| x[((x.len() - 1) as f64 * q).round() as usize];
    format!("{:+5.1} ms ({:+.1} to {:+.1}, {})", at(0.5), at(0.1), at(0.9), x.len())
}

/// When its right hand strikes, in seconds; strings of one stroke count once.
fn strokes(track: &Track, part: &Part) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for (t, action) in part.hands(track.from, track.frames()) {
        if matches!(action, Action::Strike { .. }) && out.last().is_none_or(|last| t - last > 0.05) {
            out.push(t);
        }
    }
    out
}

/// A string struck again within 45 ms at the same pitch: nobody means that.
fn twice(track: &Track, part: &Part) -> Vec<(f64, u8)> {
    let mut last = [(f64::NEG_INFINITY, 0u8); 128];
    let mut out = Vec::new();
    for (beat, key) in pitches(track, part) {
        let (before, _) = std::mem::replace(&mut last[key as usize % 128], (beat, key));
        if (0.001..0.045).contains(&((beat - before) * 60.0 / track.bpm)) {
            out.push((beat, key));
        }
    }
    out
}

/// Notes of a chord by its name: root and the intervals over it, and what else fits its scale.
fn tones(chord: &str) -> Option<(u8, Vec<u8>, Vec<u8>)> {
    let split = if chord.get(1..2).is_some_and(|c| c == "b" || c == "#") { 2 } else { 1 };
    let root = crate::score::key(&format!("{}1", chord.get(..split)?))? % 12;
    let (own, fits): (&[u8], &[u8]) = match &chord[split..] {
        "m" | "m7" | "m9" => (&[0, 3, 7, 10], &[2, 5, 9]),
        "" | "maj7" | "maj9" => (&[0, 4, 7, 11], &[2, 9]),
        "7" | "9" => (&[0, 4, 7, 10], &[2, 9]),
        _ => return None,
    };
    let from = |x: &[u8]| x.iter().map(|i| (root + i) % 12).collect();
    Some((root, from(own), from(fits)))
}

/// For every bar and part the notes that are struck. `'` is behind one that is a colour, `!` behind
/// one that is in neither the chord nor its scale: right only when it is short and goes somewhere.
fn harmony(track: &Track) {
    println!("  notes by bar: ' is a colour of the chord, ! is outside of it");
    let first = (track.from / 4.0) as usize;
    let bars = (track.to / 4.0).ceil() as usize + 1;
    let heard: Vec<Vec<(f64, u8)>> = track.parts.iter().map(|p| pitches(track, p)).collect();
    for bar in first..bars {
        let from = 4.0 * bar as f64;
        for (part, notes) in track.parts.iter().zip(&heard) {
            // A hand is on time within a sixteenth of a beat.
            let mine: Vec<&(f64, u8)> = notes.iter().filter(|n| (from..from + 4.0).contains(&(n.0 + 0.07))).collect();
            if mine.is_empty() {
                continue;
            }
            let mut text = String::new();
            let mut last = (f64::NEG_INFINITY, String::new());
            for (beat, key) in mine {
                let chord = track.chord(beat + 0.07);
                let mark = tones(chord).map_or("", |(_, own, fits)| match key % 12 {
                    k if own.contains(&k) => "",
                    k if fits.contains(&k) => "'",
                    _ => "!",
                });
                let word = format!("{}{mark}", name(*key));
                let join = if beat - last.0 < 0.06 { "+" } else { " " };
                if word != last.1 || join == " " {
                    text += &format!("{join}{word}");
                }
                last = (*beat, word);
            }
            println!("  {bar:3} {:<6} {:<26}{text}", track.chord(from), part.label);
        }
    }
}

/// Beat and key of every string that is struck, hammered or slid to a new note while it sounds;
/// dead strings do not count.
fn pitches(track: &Track, part: &Part) -> Vec<(f64, u8)> {
    let tuning = part.patch.kind.tuning();
    let mut frets = [None::<f32>; 6];
    // What the bow is drawing already: its hand goes on moving, and only the start is a note.
    let mut bowed = [None::<u8>; 6];
    let mut out = Vec::new();
    for (t, action) in part.hands(track.from, track.frames()) {
        let beat = track.from + t * track.bpm / 60.0;
        let key = |s: u8, fret: f32| (f32::from(tuning[s as usize]) + fret).round() as u8;
        match action {
            Action::Stop { string, fret, how, .. } => {
                let moved = frets[string as usize].replace(fret);
                let sounds = !matches!(how, string_engine::player::Landing::Set);
                if sounds && moved.is_some_and(|m| (m - fret).abs() > 0.5) {
                    out.push((beat, key(string, fret)));
                }
            }
            Action::Damp { string, .. } => frets[string as usize] = None,
            Action::Bow { string, force, .. } => {
                let now = frets[string as usize].filter(|_| force > 0.0).map(|fret| key(string, fret));
                if let Some(k) = now.filter(|_| now != bowed[string as usize]) {
                    out.push((beat, k));
                }
                bowed[string as usize] = now;
            }
            Action::Strike { string, .. } => {
                if let Some(fret) = frets[string as usize] {
                    out.push((beat, key(string, fret)));
                }
            }
            _ => {}
        }
    }
    out
}
