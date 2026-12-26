//! What is measured of a preset, and how it is played for that.

use crate::common::*;
use std::time::Instant;
use string_engine::kind::{Kind, STYLES};
use string_engine::player::{Action, Player};
use string_engine::render::{engine, render};
use string_engine::{Patch, RenderNote};
use string_model::analysis::band_db;

/// The keys that are held, if not the usual ones.
#[derive(Clone, Default)]
pub struct Held(pub Option<Vec<u8>>);

impl Held {
    pub fn keys(&self, kind: Kind) -> Vec<u8> {
        self.0.clone().unwrap_or_else(|| keys(kind).to_vec())
    }
    /// The same a few semitones higher.
    pub fn up(&self, kind: Kind, by: u8) -> Self {
        Self(Some(self.keys(kind).iter().map(|k| k + by).collect()))
    }
}

/// Keys held down for a pattern.
pub fn line(p: &Patch, held: &Held, beat: f64, beats: f64) -> Vec<RenderNote> {
    notes(&held.keys(p.kind), beat, beats - 0.02, 0.8)
}

/// A tempo that suits it, as a patch says nothing about that.
pub fn bpm(p: &Patch) -> f64 {
    let about = format!("{} {}", p.name, p.category).to_lowercase();
    let table: &[(&str, f64)] = &[
        ("drum & bass", 172.0),
        ("break", 170.0),
        ("half-", 170.0),
        ("jungle", 165.0),
        ("slap shuffle", 168.0),
        ("walking", 140.0),
        ("ballad", 62.0),
        ("smoke after", 62.0),
        ("dusty", 84.0),
        ("ska", 130.0),
        ("rocksteady", 88.0),
        ("steppers", 74.0),
        ("jazz", 126.0),
        ("downtempo", 84.0),
        ("bowed", 80.0),
        ("disco", 116.0),
    ];
    let usual = match p.kind {
        Kind::Upright => 104.0,
        Kind::Offbeat => 76.0,
        Kind::Wacka => 104.0,
        Kind::Roots | Kind::Dubwise => 74.0,
    };
    table.iter().find(|(word, _)| about.contains(word)).map_or(usual, |t| t.1)
}

/// Windows the spectrum is compared in: the stroke, the note, what is left of it.
const LOOKS: [(f64, usize); 3] = [(0.0, 4096), (0.12, 8192), (0.6, 16384)];
/// Third octaves from 40 Hz.
const THIRDS: usize = 24;
const TIMES: usize = 20;

pub struct Measured {
    pub note: f64,
    pub soft: f64,
    pub hard: f64,
    pub pattern: f64,
    pub peak: f64,
    pub bands: [f64; 5],
    pub ring: f64,
    pub tail: f64,
    pub idle: f64,
    spectra: Vec<f64>,
    envelope: Vec<f64>,
}

impl Measured {
    /// How far apart two sounds are, in dB, mean of colour and course.
    pub fn unlike(&self, other: &Self) -> f64 {
        let apart = |a: &[f64], b: &[f64]| (a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f64>() / a.len() as f64).sqrt();
        0.5 * (apart(&self.spectra, &other.spectra) + apart(&self.envelope, &other.envelope))
    }
}

fn top(x: &[Vec<f32>; 2]) -> f64 {
    peak(&x[0]).max(peak(&x[1]))
}

/// Seconds of the last 10 ms that is within 40 dB of `top`.
fn last(x: &[f32], top: f64) -> f64 {
    let window = 480;
    x.chunks(window).rposition(|w| peak(w) > 0.01 * top).map_or(0.0, |i| (i + 1) as f64 * window as f64 / SR)
}

pub fn measure(p: &Patch, held: &Held, bpm: f64) -> Measured {
    let still = &p.clone().with("groove_on", 0.0);
    let keys = &held.keys(p.kind);
    // At 60 a beat is a second. A little silence first, as nothing starts at the very first frame.
    let play = |v: f32, held: f64, seconds: f64| render(still, SR, &notes(keys, 0.1, held, v), 60.0, 0.1 + seconds);
    let (x, long) = (play(0.8, 1.2, 6.0), play(0.8, 4.0, 4.0));
    let (soft, hard) = (play(0.35, 0.8, 1.0), play(1.0, 0.8, 1.0));
    let m = mono(&long);
    let all = band_db(&m, SR, frame(0.098), 16384, 20.0, 20_000.0);
    let bands = [(20.0, 80.0), (80.0, 250.0), (250.0, 1000.0), (1000.0, 4000.0), (4000.0, 20_000.0)];
    let bands = bands.map(|(a, b)| band_db(&m, SR, frame(0.098), 16384, a, b) - all);
    let mut spectra = Vec::new();
    for (at, len) in LOOKS {
        let third = |i: usize| 40.0 * 2f64.powf(i as f64 / 3.0);
        let of: Vec<f64> = (0..THIRDS).map(|i| band_db(&m, SR, frame(0.098 + at), len, third(i), third(i + 1))).collect();
        let most = of.iter().cloned().fold(-200.0, f64::max);
        // What is 50 dB under the rest does not count.
        spectra.extend(of.iter().map(|v| (v - most).max(-50.0)));
    }
    // One second held and one second after it is let go.
    let short = mono(&x);
    let top_short = peak(&short);
    let step = |i: usize| 0.1 + 0.1 * i as f64;
    let envelope = (0..TIMES).map(|i| db(peak(part(&short, step(i), step(i + 1))) / top_short).max(-50.0)).collect();

    let (mut pattern, mut loudest, mut idle) = (-99.0, top(&x).max(top(&soft)).max(top(&hard)), 0.0);
    if !p.grooves[0].is_empty() {
        let playing = p.clone().with("groove_on", 1.0).with("groove_slot", 0.0);
        let y = render(&playing, SR, &line(p, held, 0.0, 8.0), bpm, 8.0 * 60.0 / bpm);
        (pattern, loudest) = (loudness(&y), loudest.max(top(&y)));
        idle = until_idle(&playing, keys, bpm);
    }
    Measured {
        note: loudness(&x),
        soft: loudness(&soft),
        hard: loudness(&hard),
        pattern,
        peak: db(loudest),
        bands,
        ring: last(part(&m, 0.1, 4.1), peak(&m)),
        tail: last(part(&short, 1.3, 9.0), top_short),
        idle,
        spectra,
        envelope,
    }
}

/// Seconds from the last key up until nothing is left to do, 30 at most.
fn until_idle(p: &Patch, keys: &[u8], bpm: f64) -> f64 {
    let mut e = engine(p, SR);
    let (mut l, mut r) = ([0.0; 480], [0.0; 480]);
    e.transport(bpm, Some(0.0));
    keys.iter().for_each(|k| e.note_on(*k, 0.8));
    (0..200).for_each(|_| e.process(&mut l, &mut r));
    keys.iter().for_each(|k| e.note_off(*k));
    let blocks = (0..3000).position(|_| {
        e.process(&mut l, &mut r);
        e.is_idle()
    });
    blocks.unwrap_or(3000) as f64 * 0.01
}

/// Rounds of `reference`, and what one round takes at 4 GHz: seven cycles on an Intel P core (measured).
const ROUNDS: u32 = 50_000;
const ROUND: f64 = 7.0 / 4.0e9;

/// A piece of arithmetic nothing can shorten, in seconds. The clock of a laptop wanders between 0.5
/// and 5 GHz, and this tells where it is. The best of some short tries, or it would contain a wait.
fn reference() -> f64 {
    let once = |_| {
        let start = Instant::now();
        let mut x = 1.0f64;
        for i in 0..ROUNDS {
            x = x * 0.999_999 + f64::from(i & 7) * 1e-6;
        }
        assert!(std::hint::black_box(x) > 0.0);
        start.elapsed().as_secs_f64()
    };
    (0..3).map(once).fold(1.0, f64::min)
}

/// Per cent of a core at 4 GHz that the first two seconds of pattern A take (or of a held key, without
/// one). Every take does the same work, so each short piece of it counts as in its best take: that one
/// did not have to wait for others who are busy on this machine.
pub fn cpu(p: &Patch, held: &Held, bpm: f64) -> f64 {
    const PIECE: usize = 20;
    let playing = if p.grooves[0].is_empty() { p.clone() } else { p.clone().with("groove_on", 1.0).with("groove_slot", 0.0) };
    let mut best = vec![f64::MAX; 1500 / PIECE];
    for _ in 0..5 {
        let mut e = engine(&playing, SR);
        e.transport(bpm, Some(0.0));
        held.keys(p.kind).iter().for_each(|k| e.note_on(*k, 0.8));
        let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
        for best in &mut best {
            let start = Instant::now();
            (0..PIECE).for_each(|_| e.process(&mut l, &mut r));
            let took = start.elapsed().as_secs_f64();
            *best = best.min(took / reference());
        }
    }
    let seconds = best.iter().sum::<f64>() * f64::from(ROUNDS) * ROUND;
    100.0 * seconds / (1500.0 * 64.0 / SR)
}

/// Loudness of the usual keys moved by semitones.
pub fn note(p: &Patch, held: &Held, by: i8) -> f64 {
    let keys: Vec<u8> = held.keys(p.kind).iter().map(|k| k.saturating_add_signed(by)).collect();
    loudness(&render(&p.clone().with("groove_on", 0.0), SR, &notes(&keys, 0.1, 1.2, 0.8), 60.0, 1.4))
}

/// Loudness of all styles.
pub fn styles(p: &Patch, held: &Held) -> [f64; STYLES] {
    let still = p.clone().with("groove_on", 0.0);
    std::array::from_fn(|i| {
        let mut all = vec![RenderNote::new(0.02, 1.0, p.kind.style_key() + i as u8, 1.0)];
        all.extend(notes(&held.keys(p.kind), 0.1, 1.0, 0.8));
        loudness(&render(&still, SR, &all, 60.0, 1.3))
    })
}

/// What the player does with its hands, in seconds.
pub fn hands(patch: &Patch, notes: &[RenderNote], bpm: f64, beats: f64) -> Vec<(f64, Action)> {
    let mut player = Player::new(patch.kind, SR);
    player.set_grooves(&patch.grooves);
    player.set_values(&patch.values);
    player.transport(bpm, Some(0.0));
    let at = |beat: f64| (beat * 60.0 / bpm * SR).round() as usize;
    let mut events: Vec<(usize, bool, &RenderNote)> =
        notes.iter().flat_map(|n| [(at(n.beat), true, n), (at(n.beat + n.beats), false, n)]).collect();
    events.sort_by_key(|e| (e.0, e.1));
    let (mut now, mut out) = (0, Vec::new());
    for (when, on, note) in events.iter().map(|e| (e.0, e.1, Some(e.2))).chain([(at(beats) + 24_000, false, None)]) {
        player.advance(when - now, |offset, action| out.push(((now + offset) as f64 / SR, action)));
        now = when;
        match note {
            Some(n) if on => player.note_on(n.key, n.velocity),
            Some(n) => player.note_off(n.key),
            None => {}
        }
    }
    out
}

/// What one note is made of.
pub struct OneNote {
    pub partials: [f64; 8],
    /// Milliseconds from the first that is heard to nine tenths of the highest peak of the first 60.
    pub rise: f64,
    pub held: [f64; 2],
    /// Seconds from the key up to 40 dB less.
    pub ends: f64,
}

/// A key at velocity 0.8, held for 2.4 s.
pub fn note_of(p: &Patch, key: u8) -> OneNote {
    let still = p.clone().with("groove_on", 0.0).with("play_human", 0.0);
    let x = mono(&render(&still, SR, &notes(&[key], 0.2, 2.4, 0.8), 60.0, 4.0));
    let hz = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
    let some = part(&x, 0.3, 0.9);
    let level = |f: f64| {
        let turn = std::f64::consts::TAU * f / SR;
        let window = |i: usize| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / some.len() as f64).cos();
        let sum = some.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, v)| {
            let (v, (sin, cos)) = (f64::from(*v) * window(i), (turn * i as f64).sin_cos());
            (re + v * cos, im + v * sin)
        });
        db(sum.0.hypot(sum.1) * 4.0 / some.len() as f64)
    };
    // Strings are a little sharp up there, and tapes waver.
    let near = |f: f64| (-8..=8).map(|c| level(f * (1.0 + 0.0008 * f64::from(c)))).fold(-200.0, f64::max);
    let mut partials: [f64; 8] = std::array::from_fn(|n| near(hz * (n + 1) as f64));
    let most = partials.iter().copied().fold(-200.0, f64::max);
    partials.iter_mut().for_each(|v| *v -= most);
    let start = part(&x, 0.2, 0.26);
    let past = |share: f64| start.iter().position(|v| f64::from(v.abs()) >= share * peak(start)).unwrap_or(0) as f64;
    let loud = |t: f64| db(rms(part(&x, t, t + 0.1)));
    OneNote {
        partials,
        rise: 1000.0 / SR * (past(0.9) - past(0.05)),
        held: [1.0, 2.0].map(|t| loud(0.2 + t) - loud(0.45)),
        ends: last(part(&x, 2.6, 4.0), peak(part(&x, 2.4, 2.6))),
    }
}
