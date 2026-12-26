//! What the engine is given to play, or the sound an effect is given, and what it tells while it does.

use crate::{moves, song, wav};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use string_engine::params::index_of;
use string_engine::patch::{Degree, Groove, Part, Step, Stroke};
use string_engine::render::Move;
use string_engine::rig::{Board, End};
use string_engine::{Kind, RenderNote, Telemetry};
use string_shell::core::Core;
use string_shell::processor::Player;

const SAMPLE_RATE: f64 = 48_000.0;
/// Frames between two looks at the score.
const PART: usize = 64;
/// Reports in a second: as often as the window is drawn while something moves.
pub const REPORTS: f64 = 30.0;

/// Reads a rig: `in > phaser > tape_echo*0.4 > out | in > out`.
pub fn wired(text: &str) -> Board {
    let mut board = Board::EMPTY;
    let mut places: Vec<(String, End)> = vec![("in".into(), End::Input(0)), ("strings".into(), End::Input(0)), ("out".into(), End::Output)];
    for line in text.split('|') {
        let mut before = None;
        for word in line.split('>').map(str::trim).filter(|word| !word.is_empty()) {
            let (name, gain) = word.split_once('*').map_or((word, 1.0), |(name, gain)| (name, gain.parse().expect("a gain")));
            let end = places.iter().find(|p| p.0 == name).map(|p| p.1).unwrap_or_else(|| {
                let device = name.split('#').next().unwrap_or(name);
                let place = board.put(device, (places.len() as f32 - 2.0, 1.0), &[]).unwrap_or_else(|| panic!("no device {device}"));
                places.push((name.to_owned(), End::Box(place)));
                End::Box(place)
            });
            if let Some(from) = before {
                board.rig.connect(from, end, gain);
            }
            before = Some(end);
        }
    }
    board
}

/// Reads notes: `45@0=2*80 57+60+64@2.5=0.5`: keys, the beat they start at, how long they are held
/// in beats (1) and how hard they are struck in percent (80).
pub fn score(text: &str) -> Vec<RenderNote> {
    let number = |text: &str| text.parse::<f64>().unwrap_or_else(|_| panic!("{text:?} is not a number"));
    let mut all = Vec::new();
    for word in text.split_whitespace() {
        let (keys, rest) = word.split_once('@').unwrap_or((word, "0"));
        let (rest, percent) = rest.split_once('*').unwrap_or((rest, "80"));
        let (beat, beats) = rest.split_once('=').unwrap_or((rest, "1"));
        for key in keys.split('+') {
            all.push(RenderNote::new(number(beat), number(beats), number(key) as u8, number(percent) as f32 / 100.0));
        }
    }
    all
}

/// What an effect gets: a sound, over and over, and what somebody does at the desk in the first round of it.
pub struct Tape {
    sound: wav::Sound,
    /// The last first.
    moves: Vec<Move>,
}

impl Tape {
    /// A track of the built-in song by its name, or a WAV of the right sample rate.
    pub fn new(name: &str, what: &str) -> Result<Self, String> {
        let sound = match song::track(name, SAMPLE_RATE, 32.0 * 60.0 / song::BPM) {
            Some(sound) => sound,
            None => match wav::read(Path::new(name))? {
                (sound, SAMPLE_RATE) if !sound[0].is_empty() => sound,
                (_, rate) => return Err(format!("{name} is empty or has {rate} Hz: here it must be {SAMPLE_RATE}")),
            },
        };
        let mut moves = moves::read(what)?;
        moves.sort_by(|a, b| b.at.total_cmp(&a.at));
        Ok(Self { sound, moves })
    }
}

/// An engine that plays a score in a running song, or has a tape running through it.
struct Performance {
    player: Player,
    /// Frame, on, key, velocity; the last first.
    events: Vec<(usize, bool, u8, f32)>,
    bpm: f64,
    done: usize,
    tape: Option<Tape>,
}

impl Performance {
    fn new(core: &Core, notes: &[RenderNote], tape: Option<Tape>, bpm: f64) -> Self {
        let player = Player::new(core, SAMPLE_RATE, PART);
        core.transport.set_bpm(bpm, false);
        let mut it = Self { player, events: Vec::new(), bpm, done: 0, tape };
        it.add(notes, 0.0);
        it
    }

    /// Plays `notes` as well, from beat `from` of the song.
    fn add(&mut self, notes: &[RenderNote], from: f64) {
        let frame = |beat: f64| ((from + beat) * 60.0 / self.bpm * SAMPLE_RATE) as usize;
        for n in notes {
            self.events.push((frame(n.beat), true, n.key, n.velocity));
            self.events.push((frame(n.beat + n.beats), false, n.key, 0.0));
        }
        self.events.sort_by_key(|e| std::cmp::Reverse((e.0, e.1)));
    }

    fn part(&mut self, core: &Core) {
        let (mut l, mut r) = ([0.0f32; PART], [0.0f32; PART]);
        if let Some(tape) = &mut self.tape {
            let now = self.done as f64 / SAMPLE_RATE;
            let mut moved = false;
            while let Some(m) = tape.moves.pop_if(|m| m.at <= now) {
                if let Some(i) = index_of(&m.key) {
                    core.param_set(i, f64::from(m.value));
                    moved = true;
                }
            }
            if moved {
                self.player.receive(core);
            }
            let long = tape.sound[0].len();
            for (to, from) in [&mut l, &mut r].into_iter().zip(&tape.sound) {
                to.iter_mut().enumerate().for_each(|(i, x)| *x = from[(self.done + i) % long]);
            }
        }
        while let Some((_, on, key, velocity)) = self.events.pop_if(|e| e.0 <= self.done) {
            if on {
                self.player.key_on(key, velocity);
            } else {
                self.player.key_off(key);
            }
        }
        // As the player does, but at a tempo of our own: there is no host here.
        self.player.engine.transport(self.bpm, Some(self.done as f64 / SAMPLE_RATE * self.bpm / 60.0));
        self.player.engine.process(&mut l, &mut r);
        self.done += PART;
    }
}

/// What the engine tells while it plays `notes` or the tape, from the start until `seconds` are over, with the pitch
/// wheel at `wheel`.
pub fn play(core: &Core, notes: &[RenderNote], tape: Option<Tape>, bpm: f64, seconds: f64, wheel: f32) -> Vec<Telemetry> {
    let mut it = Performance::new(core, notes, tape, bpm);
    it.player.engine.pitch_bend(wheel);
    let mut told = Vec::new();
    while told.len() < (seconds * REPORTS).ceil().max(1.0) as usize {
        let next = ((told.len() + 1) as f64 / REPORTS).min(seconds.max(0.01));
        while (it.done as f64) < next * SAMPLE_RATE {
            it.part(core);
        }
        told.push(it.player.engine.telemetry());
    }
    told
}

/// Prints reports, a line each: level, fret and hits of the strings (the lowest first, `*` held),
/// then what else moves. Of an effect: what goes in, what the pads do, and what comes out of each box.
pub fn tell(told: &[Telemetry], kind: Kind) {
    for (i, t) in told.iter().enumerate() {
        print!("{:6.3} s  {:5.1} dB ", (i + 1) as f64 / REPORTS, 20.0 * t.peak[0].max(t.peak[1]).max(1e-6).log10());
        if kind.is_effect() {
            let level = |x: f32| 20.0 * x.max(1e-6).log10();
            print!("in {:5.1} {:?}", level(t.input[0].max(t.input[1])), t.pads);
            t.rig.boxes.iter().for_each(|b| print!(" {:6.1}", level(b.output)));
            println!();
            continue;
        }
        for s in &t.strings[..kind.tuning().len()] {
            let held = if s.held { '*' } else { ' ' };
            let damped = if s.damped > 0.5 { 'd' } else { ' ' };
            print!(" |{held}{:4.2} at {:5.2}{:+5.2} x{} {damped}", s.level, s.fret, s.bend, s.hits);
        }
        let style = kind.styles()[usize::from(t.style)].key;
        let way = if t.up { "up" } else { "down" };
        println!(" | {:?} stroke {} {way} at {:.2} {style} wah {:.2} groove {:?}", t.chord(), t.strokes, t.place, t.wah, t.groove);
    }
}

/// Plays `notes` in real time, without sound, over and over in whole bars, together with what the
/// window sends, until `stop`. An effect has its tape instead.
pub fn live(core: &Core, notes: &[RenderNote], tape: Option<Tape>, bpm: f64, stop: &AtomicBool) {
    let bars = (notes.iter().map(|n| n.beat + n.beats).fold(0.0, f64::max) / 4.0).ceil() * 4.0;
    let mut it = Performance::new(core, notes, tape, bpm);
    let (start, mut round) = (Instant::now(), 1.0);
    while !stop.load(Ordering::Relaxed) {
        if !notes.is_empty() && it.done as f64 / SAMPLE_RATE * bpm / 60.0 >= round * bars - 1.0 {
            it.add(notes, round * bars);
            round += 1.0;
        }
        it.player.receive(core);
        for _ in 0..8 {
            it.part(core);
        }
        core.store_telemetry(&it.player.engine.telemetry());
        let due = start + Duration::from_secs_f64(it.done as f64 / SAMPLE_RATE);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
    }
}

/// Hands and strings as an engine might report them `t` seconds into a bar of eighths.
pub fn pretend(kind: Kind, chord: &str, t: f64, running: bool) -> Telemetry {
    let mut tel = Telemetry::default();
    let shape: &[Option<f32>] = match kind {
        Kind::Upright => &[None, Some(7.0), None, None],
        Kind::Roots => &[Some(5.0), None, None, None],
        Kind::Offbeat => &[None, None, Some(7.0), Some(5.0), Some(5.0), Some(5.0)],
        Kind::Wacka => &[None, Some(7.0), Some(6.0), Some(7.0), Some(7.0), Some(7.0)],
        Kind::Dubwise => &[],
    };
    let stroke = (t / 0.3) as u8;
    let since = t % 0.3;
    for (i, fret) in shape.iter().enumerate() {
        let string = &mut tel.strings[i];
        string.held = fret.is_some();
        string.fret = fret.unwrap_or(0.0);
        string.level = if fret.is_some() { (0.8 - 0.05 * i as f32) * (-3.0 * since).exp() as f32 } else { 0.0 };
        string.damped = if fret.is_some() { 0.1 } else { 0.9 };
        string.hits = stroke.wrapping_add(1);
    }
    tel.place = 0.75;
    tel.strokes = stroke.wrapping_add(1);
    tel.up = stroke % 2 == 1;
    tel.style = if kind.is_guitar() { 0 } else { 2 };
    chord.bytes().take(15).enumerate().for_each(|(i, b)| tel.chord[i] = b);
    tel.groove = running.then_some((0, (t / 0.15) as u8 % 16));
    tel.wah = 0.5 + 0.45 * (t * 8.0).sin() as f32;
    tel.squeeze = -4.0;
    let loud = (-2.0 * since).exp() as f32;
    tel.peak = [0.42 * loud, 0.38 * loud];
    if kind.is_effect() {
        tel.input = [0.5 * loud, 0.45 * loud];
    }
    for (i, v) in tel.scope.iter_mut().enumerate() {
        let x = i as f32 / 256.0 * std::f32::consts::TAU;
        *v = loud * 0.6 * (x.sin() + 0.5 * (2.0 * x + 0.4).sin() + 0.25 * (5.0 * x + t as f32).sin());
    }
    tel
}

/// A pattern of the sort the instrument is there for.
pub fn groove(kind: Kind) -> Groove {
    let style = |key: &str| kind.style_named(key).unwrap() as u8;
    let mut g = Groove::empty();
    let mut put = |at: usize, name: &str, velocity: f32, length: f32| {
        g.steps[at] = Step { on: true, style: style(name), velocity, length, ..Step::OFF };
    };
    match kind {
        Kind::Upright => {
            [
                (0, "finger", 0.85, 1.8), (3, "ghost", 0.4, 0.5), (4, "finger", 0.7, 1.9), (7, "rake", 0.5, 0.8),
                (8, "dig", 0.95, 2.0), (11, "ghost", 0.35, 0.5), (12, "slide", 0.8, 2.5), (15, "mute", 0.6, 0.6),
            ]
                .into_iter()
                .for_each(|(a, n, v, l)| put(a, n, v, l));
            g.steps[4].degree = Degree::Fifth;
            g.steps[8].degree = Degree::Octave;
            g.steps[12].degree = Degree::Seventh;
            g.steps[15].degree = Degree::Below;
            g.set_name("Late set");
        }
        Kind::Offbeat => {
            [
                (2, "chop", 0.85, 0.6), (6, "chop", 0.8, 0.6), (9, "scratch", 0.3, 0.4), (10, "chop", 0.9, 0.6),
                (13, "scratch", 0.35, 0.4), (14, "double", 0.85, 1.5),
            ]
                .into_iter()
                .for_each(|(a, n, v, l)| put(a, n, v, l));
            g.steps[10].part = Part::High;
            g.steps[14].stroke = Stroke::Up;
            g.set_name("Skank");
        }
        Kind::Wacka => {
            for i in 0..16 {
                let (name, v) = match i {
                    0 | 6 | 10 => ("stab", 0.9),
                    4 | 12 => ("chuck", 0.8),
                    7 => ("hammer", 0.7),
                    2 | 9 | 14 => continue,
                    _ => ("scratch", 0.35),
                };
                put(i, name, v, 0.7);
            }
            for (i, s) in g.steps.iter_mut().enumerate() {
                s.wah = 0.5 + 0.4 * (i as f32 * 0.8).sin();
            }
            g.steps[10].part = Part::High;
            g.set_name("Theme from nowhere");
        }
        Kind::Roots => {
            [
                (0, "finger", 0.9, 2.6), (3, "ghost", 0.35, 0.5), (6, "finger", 0.8, 1.8), (8, "mute", 0.85, 1.4),
                (10, "mute", 0.7, 1.0), (12, "slide", 0.85, 3.0),
            ]
                .into_iter()
                .for_each(|(a, n, v, l)| put(a, n, v, l));
            g.steps[6].degree = Degree::Fifth;
            g.steps[8].degree = Degree::Octave;
            g.steps[10].degree = Degree::Seventh;
            g.steps[12].degree = Degree::LowFifth;
            g.set_name("One drop");
        }
        Kind::Dubwise => {}
    }
    g
}
