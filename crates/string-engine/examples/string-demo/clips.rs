//! Comparisons for the ear: the same music in other sounds, one after the other with a short silence
//! between them and all equally loud. The order is in the name of the file. No limiter
//! touches them here; the files of the first round are taken as they are.

#[path = "../common/wav.rs"]
mod wav;

use crate::band::Part;
use crate::desk::Effect;
use crate::drums::{Drummer, Feel, Time, CLOSED, CRASH, FLOOR, HIGH, KICK, OPEN, PEDAL, RIDE, SNARE, SNARE_2, STICK};
use crate::presets::{play_one, slug};
use crate::sound::{fade, frames, gain, loudness, peak, Sound, RATE};
use std::path::Path;
use string_engine::{factory_patches, factory_take, Kind};

/// Seconds of nothing between two of them.
const PAUSE: f64 = 0.6;
/// LUFS of each, or less if the peaks of one of them want it.
const LOUD: f32 = -18.0;

/// One way of hearing it, and what is heard.
type Piece = (String, Sound);

pub struct Clip {
    pub name: String,
    pub sound: Sound,
    /// Second, name and loudness of each piece.
    pub list: Vec<(f64, String, f32)>,
}

/// Files that are made of the same kind of thing.
pub struct Job<'a> {
    /// Without the order.
    pub name: String,
    make: Box<dyn Fn() -> Result<Vec<Piece>, String> + Sync + 'a>,
}

impl Job<'_> {
    pub fn run(&self) -> Result<Clip, String> {
        let pieces = (self.make)().map_err(|e| format!("{}: {e}", self.name))?;
        let own: Vec<f32> = pieces.iter().map(|p| loudness(&p.1)).collect();
        // The one with the highest peaks for its loudness says how loud all of them can be.
        let most = pieces.iter().zip(&own).map(|(p, l)| 20.0 * (0.82 / peak(&p.1).max(1e-6)).log10() + l).fold(LOUD, f32::min);
        let (mut sound, mut list): (Sound, Vec<_>) = Default::default();
        for ((name, piece), own) in pieces.iter().zip(own) {
            if !sound[0].is_empty() {
                sound.iter_mut().for_each(|s| s.resize(s.len() + frames(PAUSE), 0.0));
            }
            list.push((sound[0].len() as f64 / RATE, name.clone(), most));
            sound.iter_mut().zip(piece).for_each(|(to, from)| to.extend(from.iter().map(|x| x * gain(most - own))));
        }
        let order: Vec<String> = pieces.iter().map(|p| slug(&p.0)).collect();
        Ok(Clip { name: format!("{}--{}", self.name, order.join("_")), sound, list })
    }
}

fn job<'a>(name: &str, make: impl Fn() -> Result<Vec<Piece>, String> + Sync + 'a) -> Job<'a> {
    Job { name: name.into(), make: Box::new(make) }
}

/// All of them. `before`: the folder with the presets as the first round had them, one folder for each instrument.
pub fn all(before: &Path) -> Vec<Job<'_>> {
    let mut all = Vec::new();
    for (kind, name) in [
        (Kind::Wacka, "Wacka Chicka"), (Kind::Wacka, "Stakeout"), (Kind::Offbeat, "Roots Skank"), (Kind::Offbeat, "Two-Tone Runner"),
    ] {
        all.push(job(&format!("guitar--{}", slug(name)), move || {
            let old = ("round one".to_string(), first_round(before, kind, name)?);
            Ok([vec![old], takes(kind, name, &["bright", "worn"])?].concat())
        }));
    }
    for name in ["Walking Home", "Silk Roller", "Break Runner"] {
        all.push(job(&format!("upright--{}", slug(name)), move || takes(Kind::Upright, name, &["pickup", "open", "deep"])));
    }
    for name in ["Roots Rock", "Steppers March", "Clothesline"] {
        all.push(job(&format!("roots--{}", slug(name)), move || takes(Kind::Roots, name, &["wood", "round"])));
    }
    all.push(job("roots--version-tour", version_tour));
    for (style, kit, play) in STYLES {
        all.push(job(&format!("drums--{style}"), move || {
            let on = |label: &str, kit: &str| {
                let (bpm, bars, drummer) = play(kit);
                drummer.check()?;
                let mut sound = drummer.render(bpm, 0.0, frames(4.0 * bars * 60.0 / bpm + 1.2));
                fade(&mut sound, 0.0, 0.8);
                Ok::<_, String>((label.to_string(), sound))
            };
            Ok(vec![on("synthetic", "Synthetic")?, on("played", kit)?])
        }));
    }
    all.push(job("dubwise--dub-station", dub_station));
    all
}

/// A preset as somebody heard it then.
fn first_round(folder: &Path, kind: Kind, name: &str) -> Result<Sound, String> {
    let folder = folder.join(kind.key());
    let files = std::fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let end = format!("-{}.wav", slug(name));
    let file = files.flatten().map(|f| f.path()).find(|p| p.to_string_lossy().ends_with(&end));
    let (sound, rate) = wav::read(&file.ok_or_else(|| format!("no *{end} in {}", folder.display()))?)?;
    if rate == RATE { Ok(sound) } else { Err(format!("{name} is at {rate} Hz")) }
}

/// The first pattern of a preset over two chords, in these takes.
fn takes(kind: Kind, name: &str, keys: &[&str]) -> Result<Vec<Piece>, String> {
    let index = factory_patches(kind).iter().position(|p| p.name == name).ok_or_else(|| format!("no preset {name:?}"))?;
    let one = |key: &&str| {
        let take = kind.take_named(key).ok_or_else(|| format!("no take {key:?}"))?;
        let mut sound = play_one(factory_take(kind, index, take))?.0;
        fade(&mut sound, 0.0, 0.8);
        Ok((kind.takes()[take].name.to_string(), sound))
    };
    keys.iter().map(one).collect()
}

/// The sounds of the category Version, each with its first line, twice as long as it is, and home.
fn version_tour() -> Result<Vec<Piece>, String> {
    const ALL: [(&str, f64); 8] = [
        ("Thumb and Tape", 72.0), ("Hold the One", 70.0), ("Steady Boots", 74.0), ("Low Tide", 68.0), ("Night Transmitter", 76.0),
        ("Back Room Rub", 84.0), ("Slow Reel", 68.0), ("Hollow Morning", 82.0),
    ];
    let one = |&(name, bpm): &(&str, f64)| {
        let part = Part::new("roots", Kind::Roots, name, bpm);
        let line = part.patch.grooves[0].name().to_string();
        let part = part.pattern(0.0, &line).holds(0.0, "G1:7.95").pattern(7.96, "").plays(8.0, "G1*88=4");
        part.check()?;
        let mut sound = part.render(0.0, frames(10.0 * 60.0 / bpm));
        fade(&mut sound, 0.0, 0.5);
        Ok((name.to_string(), sound))
    };
    ALL.iter().map(one).collect()
}

/// Tempo, bars, and somebody at the kit that is asked for.
type Style = fn(&str) -> (f64, f64, Drummer);
const STYLES: [(&str, &str, Style); 4] =
    [("funk", "Dry Seventies", funk), ("one-drop", "One Drop", one_drop), ("ska", "Two-Tone", ska), ("swing", "Walking Brushes", swing)];

fn funk(kit: &str) -> (f64, f64, Drummer) {
    let t = Time { steps: 4, swing: 0.2, accents: &[0.7, 0.19, 0.42, 0.19] };
    let d = Drummer::new(kit, Feel::POCKET, 0.0)
        .on(KICK, &[t.bars(0, 8, "X--x --x- -x-- ---- | X--- --x- -xx- ----")])
        .on(SNARE, &[t.bars(0, 7, "---- X--. -.-- X--. | ---- X--. -.-. X-.-"), t.bars(7, 8, "---- X--. x-.x XxXX")])
        .fills(&[(31.0, 32.0)])
        .on(CLOSED, &[t.bars(0, 8, "hhhh hhhh hhhh hhhh | hhhh hhhh hhhh hh-h")])
        .on(OPEN, &[t.bars(0, 7, "---- ---- ---- ---- | ---- ---- ---- --x-")])
        .hits(CRASH, &[(0.0, 0.6)]);
    (104.0, 8.0, d)
}

/// Eight bars as its players count them, at twice this tempo.
fn one_drop(kit: &str) -> (f64, f64, Drummer) {
    let t = Time { steps: 4, swing: 0.1, accents: &[0.72, 0.2, 0.46, 0.26] };
    let d = Drummer::new(kit, Feel::LAID_BACK, 0.0)
        .on(KICK, &[t.bars(0, 4, "---- X--- ---- X---")])
        .on(STICK, &[t.bars(0, 3, "---- X--- ---- X--- | ---- X--- ---. X--."), t.bars(3, 4, "---- X--- ---- ----")])
        .on(SNARE_2, &[t.bars(3, 4, "---- ---- F-xx X---")])
        .on(HIGH, &[t.bars(3, 4, "---- ---- ---- -x--")])
        .on(FLOOR, &[t.bars(3, 4, "---- ---- ---- --xX")])
        .fills(&[(14.0, 16.0)])
        .on(CLOSED, &[t.bars(0, 4, "h-h- h-hh h-h- h-h- | h-h- h-hh h-h- h---")])
        .on(OPEN, &[t.bars(0, 3, "---- ---- ---- ---- | ---- ---- ---- --x-")]);
    (74.0, 4.0, d)
}

fn ska(kit: &str) -> (f64, f64, Drummer) {
    let t = Time { steps: 4, swing: 0.0, accents: &[0.42, 0.15, 0.78, 0.18] };
    let d = Drummer::new(kit, Feel::DRIVING, 0.0)
        .on(KICK, &[t.bars(0, 8, "---- X--- ---- X--- | ---- X--- ---- X-x-")])
        .on(SNARE, &[t.bars(0, 7, "---- X--- ---- X--- | ---- X-.- --.- X-.."), t.bars(7, 8, "---- X--- BBBB X-X-")])
        .fills(&[(30.0, 32.0)])
        .on(CLOSED, &[t.bars(0, 4, "h-h- h-h- h-h- h-h- | h-h- h-h- h-h- h---")])
        .on(OPEN, &[t.bars(0, 4, "---- ---- ---- ---- | ---- ---- ---- --x-")])
        .on(RIDE, &[t.bars(4, 8, "h-h- h-h- h-h- h-h-")])
        .hits(CRASH, &[(16.0, 0.75)]);
    (153.0, 8.0, d)
}

/// Taps only: what is drawn over the head has no like on the drum machine.
fn swing(kit: &str) -> (f64, f64, Drummer) {
    let t = Time { steps: 2, swing: 0.62, accents: &[0.5, 0.25, 0.68, 0.36] };
    let d = Drummer::new(kit, Feel::SWINGING, 0.0)
        .on(RIDE, &[t.bars(0, 8, "h- hh h- hh")])
        .on(PEDAL, &[t.bars(0, 8, "-- x- -- x-")])
        .on(SNARE, &[t.bars(0, 7, "-- -. -- -o | -o -- -- -. | -- -- .o --"), t.bars(7, 8, "-- -o xo xx")])
        .fills(&[(30.0, 32.0)])
        .on(KICK, &[t.bars(0, 8, ".- .- .- .- | .- .- .- .o")]);
    (140.0, 8.0, d)
}

/// The guitar as it is; behind it the effect, left alone; and somebody at its pads.
fn dub_station() -> Result<Vec<Piece>, String> {
    const BPM: f64 = 76.0;
    let guitar = |bars: usize| {
        let bar = ". . chop:G3*88=0.8 . . . chop:G3*82=0.8 . . . chop:G3*88=0.8 . . . chop:G3*84=0.8 .";
        Part::new("offbeat", Kind::Offbeat, "Dub Station", BPM)
            .set("chord_keys", 2.0)
            .set("chord_key", 7.0)
            .set("chord_scale", 1.0)
            .pattern(0.0, "")
            .plays(0.0, &vec![bar; bars].join(" | "))
    };
    let effect = || Effect::new("Dub Station", BPM);
    // Throw the last chord of the first bar; drop and hold it through the second, with a kick in the hole; the
    // third is there again and goes into the echoes at its end.
    let hands = effect()
        .throw(&[(3.4, 3.75), (11.4, 11.75)])
        .drop(&[(3.8, 7.9)])
        .hold(&[(5.0, 7.0)])
        .kick(&[6.0]);
    let one = |label: &str, bars: usize, tail: f64, effect: Option<Effect>| {
        let part = guitar(bars);
        let part = match effect {
            Some(e) => part.through(e),
            None => part,
        };
        part.check()?;
        let mut sound = part.strip(0.0, frames(4.0 * bars as f64 * 60.0 / BPM + tail)).sound;
        fade(&mut sound, 0.0, 0.6 * tail);
        Ok::<_, String>((label.to_string(), sound))
    };
    Ok(vec![
        one("dry offbeat", 2, 0.6, None)?,
        one("through dubwise", 2, 2.0, Some(effect()))?,
        one("throw drop hold kick", 3, 3.5, Some(hands))?,
    ])
}
