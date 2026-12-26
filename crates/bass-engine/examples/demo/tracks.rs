//! Three short tracks made of factory presets and the drum synth.
//!
//! One bass plays at a time and hands over to the next, as on a record; each brings its own sub.
//! Macros move while it plays. The bass makes room for the kick twice: its own pump on the beat,
//! and a duck on every kick, which also catches the ones between the beats. At 174 there is no
//! time for a pump, so there the duck does it alone, for the snare as well.

use crate::drums::{bars, pad, play};
use crate::loudness::{db, peak, Sound};
use crate::{parallel, RATE};
use bass_engine::params::index_of;
use bass_engine::render::engine;
use bass_engine::{factory_patches, Patch};

/// (beat, beats, key, velocity)
type Notes = Vec<(f64, f64, u8, f32)>;

/// A preset with its notes, how its knobs move, and its place in the mix.
struct Part {
    patch: Patch,
    notes: Notes,
    /// A parameter ("macro1") or "wheel", and (beat, value) points with straight lines between.
    moves: Vec<(&'static str, Vec<(f64, f32)>)>,
    gain: f32,
    /// How far every kick pushes it down.
    duck: f32,
}

fn preset(name: &str) -> Patch {
    factory_patches().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no preset {name}")).clone()
}

/// A bass: ducks deep.
fn bass(name: &str, notes: Notes) -> Part {
    Part { patch: preset(name), notes, moves: Vec::new(), gain: 0.72, duck: 0.85 }
}
/// Something above it.
fn over(name: &str, gain: f32, notes: Notes) -> Part {
    Part { gain, duck: 0.35, ..bass(name, notes) }
}

impl Part {
    fn turn(mut self, what: &'static str, points: &[(f64, f32)]) -> Self {
        self.moves.push((what, points.to_vec()));
        self
    }
    fn set(mut self, key: &str, value: f32) -> Self {
        self.patch.set(key, value);
        self
    }
    fn gain(mut self, gain: f32) -> Self {
        self.gain *= gain;
        self
    }

    fn render(&self, bpm: f64, frames: usize) -> Sound {
        let mut e = engine(&self.patch, RATE);
        let beat_of = |frame: usize| frame as f64 / RATE * bpm / 60.0;
        let frame_of = |beat: f64| (beat * 60.0 / bpm * RATE).round() as usize;
        // Where a note ends as the next begins, the end comes first, or later for a slide.
        let mut events: Vec<(usize, bool, u8, f32)> = Vec::new();
        for &(beat, beats, key, velocity) in &self.notes {
            events.push((frame_of(beat), true, key, velocity));
            events.push((frame_of(beat + beats), false, key, 0.0));
        }
        events.sort_by_key(|e| (e.0, e.1));
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        let (mut at, mut next) = (0, 0);
        while at < frames {
            while let Some(&(_, on, key, velocity)) = events.get(next).filter(|e| e.0 <= at) {
                if on { e.note_on(key, velocity) } else { e.note_off(key) }
                next += 1;
            }
            let end = events.get(next).map_or(frames, |e| e.0).min(at + 64).min(frames);
            e.transport(bpm, Some(beat_of(at)));
            for (what, points) in &self.moves {
                let v = line(points, beat_of(at));
                match index_of(what) {
                    Some(i) => e.values[i] = v,
                    None => e.mod_wheel(v),
                }
            }
            e.process(&mut l[at..end], &mut r[at..end]);
            at = end;
        }
        [l, r]
    }
}

fn line(points: &[(f64, f32)], beat: f64) -> f32 {
    match points.iter().position(|p| p.0 > beat) {
        Some(0) => points[0].1,
        Some(i) => {
            let (a, b) = (points[i - 1], points[i]);
            a.1 + (b.1 - a.1) * ((beat - a.0) / (b.0 - a.0)) as f32
        }
        None => points.last().map_or(0.0, |p| p.1),
    }
}

/// A phrase put at several beats.
fn at(starts: &[f64], phrase: &[(f64, f64, u8, f32)]) -> Notes {
    starts.iter().flat_map(|s| phrase.iter().map(move |&(b, d, k, v)| (s + b, d, k, v))).collect()
}

/// The parts and the drums together, ready to be heard. `hits` push the parts down.
fn mix(parts: Vec<Part>, drums: Sound, hits: &[(f64, f32)], bpm: f64) -> Sound {
    let frames = drums[0].len();
    let sounds = parallel(&parts, |p| p.render(bpm, frames));
    let [mut l, mut r] = drums;
    // Drums hit a soft ceiling of their own, which glues them and keeps their peaks in reach.
    for x in l.iter_mut().chain(r.iter_mut()) {
        *x = 0.8 * (*x / 0.8).tanh();
    }
    // Shut as the kick lands, open again a tenth of a second later.
    let mut open = vec![1.0f32; frames];
    let (shut, back) = ((0.004 * RATE) as usize, (0.13 * RATE) as usize);
    for &(beat, velocity) in hits {
        let hit = (beat * 60.0 / bpm * RATE) as usize;
        for (i, o) in open.iter_mut().enumerate().take(hit + back).skip(hit.saturating_sub(shut)) {
            let x = if i < hit { (hit - i) as f32 / shut as f32 } else { ((i - hit) as f32 / back as f32).powi(2) };
            *o = o.min(1.0 - velocity.sqrt() * (1.0 - x));
        }
    }
    for (p, [a, b]) in parts.iter().zip(&sounds) {
        for i in 0..frames {
            let g = p.gain * (1.0 - p.duck * (1.0 - open[i]));
            l[i] += a[i] * g;
            r[i] += b[i] * g;
        }
    }
    master([l, r])
}

/// Drives the mix into a limiter that looks 3 ms ahead, 1 dB under full scale.
fn master(mut sound: Sound) -> Sound {
    const CEILING: f32 = 0.888;
    const DRIVE: f32 = 1.42;
    let frames = sound[0].len();
    let ahead = (0.003 * RATE) as usize;
    let need: Vec<f32> = (0..frames).map(|i| (CEILING / (DRIVE * sound[0][i].abs().max(sound[1][i].abs())).max(1e-6)).min(1.0)).collect();
    // The lowest gain needed soon, let go slowly, then averaged over the look-ahead.
    let release = 1.0 - (-1.0 / (0.08 * RATE as f32)).exp();
    let mut held = 1.0f32;
    let mut gains = vec![1.0f32; frames];
    let mut window: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    for i in 0..frames + ahead {
        if i < frames {
            while window.back().is_some_and(|&j| need[j] >= need[i]) {
                window.pop_back();
            }
            window.push_back(i);
        }
        if i < ahead {
            continue;
        }
        let now = i - ahead;
        while window.front().is_some_and(|&j| j < now) {
            window.pop_front();
        }
        let lowest = window.front().map_or(1.0, |&j| need[j]);
        held = (held + (1.0 - held) * release).min(lowest);
        gains[now] = held;
    }
    let mut sum = ahead as f32;
    for i in 0..frames {
        sum += gains[i] - if i >= ahead { gains[i - ahead] } else { 1.0 };
        let g = (sum / ahead as f32) * DRIVE;
        for side in &mut sound {
            side[i] = (side[i] * g).clamp(-CEILING, CEILING);
        }
    }
    debug_assert!(db(peak(&sound)) <= -0.9);
    sound
}

fn silence(bpm: f64, beats: f64) -> Sound {
    let frames = (beats * 60.0 / bpm * RATE) as usize;
    [vec![0.0; frames], vec![0.0; frames]]
}

fn chain(lists: &[Vec<(f64, f32)>]) -> Vec<(f64, f32)> {
    let mut all = lists.concat();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all
}

/// 174 bpm, F minor, nearly dry. A two-step roller where a reese calls and a second bass answers,
/// eight bars of neuro doing the same, four bars at half the speed, and everything once more.
/// Kick and snare both push the bass away: that gap is the only room this track has.
pub fn dnb() -> Sound {
    const BPM: f64 = 174.0;
    const END: f64 = 104.0;
    let mut drums = silence(BPM, END + 5.0);
    let kicks = chain(&[
        bars("X--- ---- --X- ----  X--- ---- --X- --o-", 2..9), bars("X--- ---- --X- ----", 9..10),
        bars("X--- ---- --X- ----  X-o- ---- --X- --o-", 10..17), bars("X--- ---- ---- ----", 17..18),
        bars("X--- --x- ---- ----  X--- ---- ---- -xo-", 18..22),
        bars("X--- ---- --X- ----  X-o- ---- --X- --o-", 22..25), bars("X--- ---- --X- ----", 25..26),
        vec![(END, 1.0)],
    ]);
    let snares = chain(&[
        bars("---- ---- ---- ---- ---- ---- --o- o.ox", 0..2),
        bars("---- X--- ---- X---", 2..9), bars("---- X--- ---- X-xX", 9..10),
        bars("---- X--- ---- X---", 10..17), bars("---- X--- ---- ----", 17..18), bars("---- ---- X--- ----", 18..21),
        bars("---- ---- X--- o-xX", 21..22), bars("---- X--- ---- X---", 22..25), bars("---- X--- ---- xXxX", 25..26),
    ]);
    let fast = |pattern: &str, from: usize| chain(&[bars(pattern, from..17), bars(pattern, 22..25)]);
    let ghosts = chain(&[fast("---- ---. -.-- ----  ---- ---. -.-- --.-", 2), bars("--.- ---- ---- .-.-", 18..22)]);
    let claps = chain(&[fast("---- X--- ---- X---", 10), bars("---- ---- X--- ----", 18..22)]);
    let hats = chain(&[
        bars("x-o- x-o- x-o- x-o-", 0..2), bars("x-o- x-o- x-oo x-o-", 2..17),
        bars("--x- --o- --x- .-o-", 18..22), bars("x-o- x-o- x-oo x-o-", 22..26),
    ]);
    let short = [("tune", 2.0), ("snare_decay", 0.22), ("decay", 0.2)];
    play(&mut drums, &pad("Punchy kick", 0.95, 0.0, &[("tune", 1.0), ("decay", 0.18)]), &kicks, BPM);
    play(&mut drums, &pad("Snare 2", 0.76, 0.0, &short), &snares, BPM);
    play(&mut drums, &pad("Clap", 0.24, 0.0, &[]), &claps, BPM);
    play(&mut drums, &pad("Snare 2", 0.4, 0.1, &[("tune", 4.0), ("snare_decay", 0.12)]), &ghosts, BPM);
    play(&mut drums, &pad("Closed hat", 0.34, -0.2, &[]), &hats, BPM);
    play(&mut drums, &pad("Open hat", 0.27, 0.25, &[("decay", 0.05)]).choked(0.4), &fast("--x- --x- --x- --x-", 6), BPM);
    play(&mut drums, &pad("Ride", 0.17, 0.35, &[]).choked(0.45), &fast("x--- o--- x--- o---", 10), BPM);
    let crashes = [(8.0, 0.9), (40.0, 1.0), (72.0, 0.7), (88.0, 1.0), (END, 1.0)];
    play(&mut drums, &pad("Crash", 0.34, -0.2, &[]).choked(6.0), &crashes, BPM);

    const F: u8 = 29;
    // The notes leave the snares alone: nothing starts on beats two and four.
    let call = [(0.0, 0.9, F, 1.0), (1.25, 0.6, F, 0.85), (2.0, 0.4, 32, 0.9), (2.5, 0.45, F, 0.95), (3.25, 0.65, F, 0.85)];
    let answer = [(4.0, 0.9, F, 1.0), (5.25, 0.65, 27, 0.9), (6.0, 0.4, F, 0.85), (6.5, 0.45, 32, 1.0), (7.25, 0.65, 27, 0.9)];
    let horn = [(4.0, 0.95, F, 1.0), (5.25, 1.2, 32, 1.0), (6.5, 0.45, F, 0.9), (7.25, 0.65, 27, 0.95)];

    let intro = bass("Reese", vec![(0.0, 7.0, F, 0.85)]).set("sub_on", 0.0).turn("macro1", &[(0.0, 0.0), (7.0, 0.7)]).gain(0.6);
    // Bars 3 to 10: the reese opens a little with every round; two answers take turns.
    let reese = bass("Reese", at(&[8.0, 16.0, 24.0, 32.0], &call)).turn("macro1", &[(8.0, 0.1), (32.0, 0.45), (36.0, 0.7)]);
    let grit = bass("Harbour Grit", at(&[8.0, 24.0], &answer));
    let fog = bass("Foghorn", at(&[16.0], &horn));
    let tear = bass("Break Tear", at(&[32.0], &answer[..4])).turn("macro2", &[(36.0, 0.0), (39.0, 0.5)]);

    // Bars 11 to 18: the same talk with harder words.
    let bite = [(0.0, 0.95, F, 1.0), (1.25, 0.65, F, 0.9), (2.0, 1.0, 32, 0.95), (3.25, 0.65, F, 0.9)];
    let retort = [(4.0, 0.95, F, 1.0), (5.25, 1.2, 27, 0.95), (6.5, 0.45, 36, 0.9), (7.25, 0.65, F, 0.95)];
    let neuro = bass("Neuro", at(&[40.0, 56.0], &bite)).turn("macro3", &[(40.0, 0.0), (60.0, 0.4)]);
    let grid = bass("Grid Lock", at(&[48.0, 64.0], &bite));
    let mouth = bass("Mouth Drill", at(&[40.0], &retort));
    let throat = bass("Throat Cutter", at(&[48.0], &retort));
    let wobble = bass("Rude Wobble", at(&[56.0], &retort));
    let eater = bass("Phase Eater", vec![(68.0, 1.45, F, 1.0), (69.5, 0.45, 32, 0.95), (70.0, 0.9, 27, 1.0)]);

    // Bars 19 to 22: half the speed, and room under the snare. Long notes, a falling sub to close.
    let ice = bass("Black Ice", vec![(72.0, 3.4, F, 1.0), (76.0, 1.9, F, 0.95), (78.25, 1.5, 32, 0.9)])
        .turn("macro2", &[(72.0, 0.3), (80.0, 0.9)]);
    let step = bass("Tech Step", vec![(80.0, 1.9, F, 1.0), (82.5, 1.2, 27, 0.95)]).turn("macro2", &[(80.0, 0.0), (84.0, 0.4)]);
    let drop = bass("Jungle Drop", vec![(84.0, 2.6, F, 1.0)]).turn("wheel", &[(85.0, 0.0), (86.6, 0.8)]);

    // Bars 23 to 26: full speed, one bar each.
    let last_neuro = bass("Neuro", at(&[88.0, 96.0], &bite)).set("macro3", 0.35);
    let last_mouth = bass("Mouth Drill", at(&[88.0], &retort)).set("macro3", 0.2);
    let last_fog = bass("Foghorn", at(&[96.0], &horn[..3])).set("macro4", 0.3);
    let end = bass("Long Boom", vec![(END, 3.5, F, 1.0)]).set("macro1", 0.4);

    // Hardly anything on top, and only where the bass is short of company.
    let stab = over("Rave Stab", 0.2, at(&[24.0, 88.0], &[(0.5, 0.3, 53, 0.9), (1.75, 0.3, 53, 0.75), (6.0, 0.3, 56, 0.85)]));
    let pull = over("Black Hole", 0.34, vec![(4.0, 4.0, 41, 1.0), (36.0, 3.9, 41, 1.0), (84.0, 3.9, 41, 1.0)]);
    let zap = over("Laser Fill", 0.24, vec![(71.0, 0.3, 65, 1.0), (71.5, 0.3, 60, 0.9)]);
    // The snare moves the bass less far than the kick: it lives higher up.
    let hits = chain(&[kicks, snares.iter().map(|&(beat, v)| (beat, 0.5 * v)).collect()]);
    let mut parts = vec![
        intro, reese, grit, fog, tear, neuro, grid, mouth, throat, wobble, eater,
        ice, step, drop, last_neuro, last_mouth, last_fog, end, stab, pull, zap,
    ];
    // Pushed down this often, they are quieter than elsewhere.
    parts.iter_mut().for_each(|p| p.gain *= 1.2);
    mix(parts, drums, &hits, BPM)
}

/// 140 bpm, half-time, a dark room: wobbles whose pattern changes with every phrase. The fast runs
/// in bars 6 and 14 are played on the rate keys.
pub fn dubstep() -> Sound {
    const BPM: f64 = 140.0;
    let mut drums = silence(BPM, 72.0);
    let kicks = chain(&[
        bars("X--- ---- ---- ----  X--- --x- ---- ----", 2..9), bars("X--- ---- ---- --x-", 9..10),
        bars("X--- ---- ---- ----  X--x --x- ---- --o-", 10..16), vec![(64.0, 1.0)],
    ]);
    let snares = chain(&[bars("---- ---- X--- ----", 1..9), bars("---- ---- X--- o-ox", 9..10), bars("---- ---- X--- ----", 10..16)]);
    play(&mut drums, &pad("Kick", 0.9, 0.0, &[("decay", 0.32), ("punch", 0.6), ("click", 0.35)]), &kicks, BPM);
    play(&mut drums, &pad("Snare", 0.72, 0.0, &[("tune", 1.0), ("snare_decay", 0.45), ("crack", 0.55)]), &snares, BPM);
    play(&mut drums, &pad("Room clap", 0.34, 0.0, &[]), &snares, BPM);
    play(&mut drums, &pad("Closed hat", 0.24, -0.3, &[]), &bars("--x- --o- --x- .-o-  --x- .-o- --x- --oo", 2..16), BPM);
    play(&mut drums, &pad("Closed hat", 0.18, 0.3, &[("tune", 3.0)]), &bars("---- o--- ---- o--.", 4..16), BPM);
    play(&mut drums, &pad("Side stick", 0.3, 0.3, &[]), &bars("---- ---x ---- ---- ---- ---- ---- -x--", 0..16), BPM);
    play(&mut drums, &pad("Open hat", 0.2, 0.2, &[("decay", 0.05)]).choked(0.45), &bars("---- ---- ---- --x-", 10..16), BPM);
    play(&mut drums, &pad("Dark crash", 0.4, 0.2, &[]), &[(8.0, 0.9), (40.0, 1.0), (64.0, 0.9)], BPM);

    const F: u8 = 29;
    let pump = 0.45;
    let room = |p: Part| p.set("master_pump", pump).set("master_pump_rate", 6.0);
    let intro = room(bass("Low Ceremony", vec![(0.0, 7.6, F, 0.9)])).turn("macro1", &[(0.0, 0.2), (7.0, 0.95)]).gain(0.55);
    // Eight bars: question on the first two, answer on the next two.
    let half = room(bass("Half Step", vec![(8.0, 3.9, F, 1.0), (12.0, 1.9, F, 0.9), (14.0, 1.9, 32, 0.9), (24.0, 3.9, F, 1.0), (28.0, 1.9, 27, 0.9), (30.0, 1.9, 24, 0.95)]))
        .turn("macro2", &[(8.0, 0.0), (32.0, 0.5)]);
    let mut classic = room(bass("Classic Wobble", vec![(16.0, 3.9, F, 1.0), (20.0, 3.9, 32, 0.95)]));
    // Rate keys: 1/8T, 1/16, 1/8T, 1/4 while the last bar is held.
    classic.notes.extend([(20.0, 1.0, 91, 1.0), (21.0, 1.0, 92, 1.0), (22.0, 1.0, 91, 1.0), (23.0, 0.9, 87, 1.0)]);
    let bus = room(bass("Night Bus", vec![(32.0, 1.9, F, 1.0), (34.0, 1.9, 32, 0.9), (36.0, 2.4, 36, 0.95)])).turn("macro4", &[(32.0, 0.0), (38.0, 0.6)]);
    // Bar 11: the second half opens up.
    let lurch = room(bass("Slow Lurch", vec![(40.0, 3.9, F, 1.0), (44.0, 3.9, 27, 0.95)])).turn("macro4", &[(40.0, 0.1), (48.0, 0.5)]);
    let hollow = room(bass("Hollow Box", vec![(48.0, 1.9, F, 1.0), (50.0, 1.9, 32, 0.9)]));
    let temple = room(bass("Tin Temple", vec![(52.0, 1.9, F, 1.0), (54.0, 1.9, 24, 0.95)]));
    let mut yoy = room(bass("Yoy", vec![(56.0, 3.9, F, 1.0)]));
    yoy.notes.extend([(58.0, 0.5, 90, 1.0), (58.5, 0.5, 91, 1.0), (59.0, 0.5, 92, 1.0), (59.5, 0.4, 94, 1.0)]);
    let triplet = room(bass("Triplet Walk", vec![(60.0, 1.9, 32, 1.0), (62.0, 1.9, 27, 0.95)]));
    let end = bass("Dungeon", vec![(64.0, 3.9, F, 1.0)]).turn("macro1", &[(64.0, 0.9), (68.0, 0.2)]);

    let siren = over("Siren Call", 0.2, vec![(2.0, 1.0, 53, 0.9), (4.0, 1.0, 56, 0.8), (38.5, 1.0, 58, 0.9), (47.0, 0.75, 53, 0.7)]);
    let chord = over("Warehouse Chord", 0.17, at(&[0.0, 8.0, 16.0, 24.0, 40.0, 48.0, 56.0], &[(1.5, 0.4, 41, 0.9), (5.25, 0.4, 39, 0.75)])).turn("macro1", &[(0.0, 0.1), (40.0, 0.4)]);
    let voices = over("Abyss Drone", 0.11, vec![(0.0, 8.0, 41, 0.8), (38.0, 26.0, 41, 0.8)]).set("sub_on", 0.0);
    let pull = over("Black Hole", 0.4, vec![(4.0, 4.0, 36, 1.0), (36.5, 3.5, 41, 1.0)]);
    mix(vec![intro, half, classic, bus, lurch, hollow, temple, yoy, triplet, end, siren, chord, voices, pull], drums, &kicks, BPM)
}

/// 145 bpm: chords and a riser, then growls and screeches shouting at each other.
pub fn brostep() -> Sound {
    const BPM: f64 = 145.0;
    let mut drums = silence(BPM, 71.0);
    let kicks = chain(&[
        bars("X--- ---- ---- ---x  X--- --x- ---- ----", 2..9), bars("X--- ---- ---- ----", 9..10),
        bars("X--- ---- --x- ----  X--x --x- ---- -xx-", 10..16), vec![(64.0, 1.0)],
    ]);
    let snares = chain(&[
        bars("o--- o--- o--- o--- o-o- o-o- oooo xxxx", 0..2), bars("---- ---- X--- ----", 2..9), bars("---- ---- X--- x-xX", 9..10),
        bars("---- ---- X--- ----", 10..15), bars("---- ---- X-xx XXXX", 15..16),
    ]);
    play(&mut drums, &pad("Punchy kick", 0.95, 0.0, &[("decay", 0.26)]), &kicks, BPM);
    play(&mut drums, &pad("Snare 2", 0.75, 0.0, &[("tune", 1.0), ("snare_decay", 0.4), ("decay", 0.3)]), &snares, BPM);
    play(&mut drums, &pad("Clap", 0.36, 0.0, &[]), &bars("---- ---- X--- ----", 2..16), BPM);
    play(&mut drums, &pad("Closed hat", 0.3, -0.25, &[]), &bars("x-o- x-o- x-o- x-oo", 2..16), BPM);
    play(&mut drums, &pad("Open hat", 0.22, 0.25, &[("decay", 0.05)]).choked(0.45), &bars("---- --x- ---- --x-", 2..16), BPM);
    play(&mut drums, &pad("China", 0.17, 0.35, &[("decay", 1.0)]).choked(0.8), &bars("x--- x--- x--- x---", 10..16), BPM);
    play(&mut drums, &pad("Crash", 0.42, -0.2, &[]), &[(8.0, 1.0), (24.0, 0.8), (40.0, 1.0), (64.0, 1.0)], BPM);

    const F: u8 = 29;
    let shout = |name: &str, notes: Notes| bass(name, notes).set("master_pump", 0.45).set("master_pump_rate", 6.0);
    let parts = vec![
        // Two bars of chords, louder and brighter.
        over("Wide Static", 0.5, vec![(0.0, 3.9, 41, 0.9), (4.0, 1.9, 37, 0.9), (6.0, 1.25, 39, 0.95)]).set("sub_on", 0.0).turn("macro1", &[(0.0, 0.0), (7.0, 1.0)]),
        over("Rave Stab", 0.3, vec![(0.0, 0.4, 53, 0.9), (0.75, 0.4, 53, 0.8), (1.5, 0.4, 56, 0.9), (3.0, 0.4, 51, 0.8), (4.0, 0.4, 53, 0.9), (4.75, 0.4, 53, 0.8), (5.5, 0.4, 58, 1.0)]),
        over("Black Hole", 0.45, vec![(3.4, 4.0, 41, 1.0), (36.0, 4.0, 41, 1.0)]),
        // First drop. Calls on the kick, answers on the snare.
        shout("Yoi", vec![(8.0, 1.9, F, 1.0), (16.0, 1.9, F, 1.0), (24.0, 1.9, F, 1.0), (32.0, 0.9, F, 1.0)]).turn("macro2", &[(16.0, 0.0), (34.0, 0.4)]),
        shout("Big Yah", vec![(10.0, 1.4, F, 1.0), (12.0, 1.9, 32, 0.95), (26.0, 1.9, F, 1.0)]).turn("macro2", &[(8.0, 0.0), (24.0, 0.0), (28.0, 0.7)]),
        shout("Screech", vec![(14.0, 0.7, F, 1.0), (15.0, 0.7, 36, 0.9), (22.0, 1.7, F, 1.0), (33.0, 0.9, F, 0.95)]).gain(0.85),
        shout("Robot Argument", vec![(18.0, 1.9, F, 1.0), (28.0, 1.9, 27, 0.95)]),
        shout("Vowel Cannon", vec![(20.0, 1.9, 32, 1.0), (30.0, 1.9, 24, 1.0)]),
        shout("Metal Jaw", vec![(34.0, 1.9, F, 1.0)]),
        over("Laser Fill", 0.42, vec![(11.5, 0.3, 65, 1.0), (23.5, 0.4, 60, 0.9), (36.0, 0.25, 65, 1.0), (36.5, 0.25, 63, 0.9), (37.0, 0.25, 60, 1.0), (37.5, 0.25, 58, 0.9), (38.0, 0.9, 53, 1.0)]),
        shout("Dive Bomb", vec![(38.0, 1.6, 24, 1.0)]).gain(0.9),
        // Second drop: shorter words, heavier tools.
        shout("Tear Out", vec![(40.0, 1.9, F, 1.0), (48.0, 1.9, F, 1.0), (56.0, 1.9, F, 1.0)]).turn("macro2", &[(40.0, 0.0), (58.0, 0.5)]),
        shout("Machine Gun", vec![(42.0, 1.9, F, 1.0), (58.0, 1.9, 32, 1.0)]),
        shout("Drain Monster", vec![(44.0, 1.9, 24, 1.0), (52.0, 0.9, 27, 1.0)]),
        shout("Laser Spitter", vec![(46.0, 1.7, F, 1.0)]),
        shout("Lumberjack", vec![(50.0, 1.9, F, 1.0), (60.0, 1.9, F, 1.0)]),
        shout("Inhale", vec![(53.0, 0.9, F, 1.0), (62.0, 1.9, 24, 1.0)]).turn("macro2", &[(53.0, 0.2), (64.0, 1.0)]),
        shout("Girder", vec![(54.0, 1.7, 32, 1.0)]),
        // Chords over the second drop, and the end.
        over("Hoover", 0.2, vec![(40.0, 3.9, 53, 0.9), (44.0, 2.0, 49, 0.9), (46.0, 1.9, 51, 0.9), (48.0, 3.9, 53, 0.9), (52.0, 2.0, 56, 0.9), (54.0, 1.9, 51, 0.9), (56.0, 3.9, 53, 0.9), (60.0, 2.0, 49, 0.9), (62.0, 1.9, 51, 0.9)]),
        over("Red Alert", 0.2, vec![(56.0, 8.0, 41, 0.9)]),
        bass("Drop Hammer", vec![(64.0, 5.0, F, 1.0)]),
    ];
    mix(parts, drums, &kicks, BPM)
}
