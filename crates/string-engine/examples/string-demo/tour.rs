//! The articulations of an instrument, one after the other and without drums: a short phrase for each
//! style, which has it at least twice.

use crate::band::Part;
use crate::sound::{fade, frames, loudness, master, Sound, RATE};
use string_engine::Kind;

pub struct Tour {
    pub kind: Kind,
    bpm: f64,
    /// Steps a quarter note has.
    steps: f64,
    /// Style or title, and the phrase.
    phrases: Vec<(&'static str, String)>,
    part: Part,
}

const TAIL: f64 = 2.5;

impl Tour {
    fn new(kind: Kind, preset: &str, bpm: f64, phrases: &[(&'static str, &str)], short: &[(&str, &str)]) -> Self {
        let phrases = phrases.iter().map(|(title, text)| {
            // Chords have names here; a note is never spelled like one.
            let words = text.split_whitespace().map(|w| {
                let (style, rest) = w.split_once(':').map_or(("", w), |(s, r)| (s, r));
                let end = rest.find(['*', '=', '~']).unwrap_or(rest.len());
                let keys = short.iter().find(|s| s.0 == &rest[..end]).map_or(&rest[..end], |s| s.1);
                format!("{style}{}{keys}{}", if style.is_empty() { "" } else { ":" }, &rest[end..])
            });
            (*title, words.collect::<Vec<_>>().join(" "))
        });
        let mut tour = Self { kind, bpm, steps: 4.0, phrases: phrases.collect(), part: Part::new(kind.name(), kind, preset, bpm) };
        let mut beat = 0.0;
        let mut part = tour.part.set("groove_on", 0.0);
        for (_, text) in &tour.phrases {
            part = part.plays_in(beat, 1.0 / tour.steps, 0.0, text);
            beat += beats(text, tour.steps);
        }
        tour.part = part;
        tour
    }

    pub fn preset(&self) -> &str {
        &self.part.patch.name
    }
    pub fn check(&self) -> Result<(), String> {
        self.part.check().map_err(|e| format!("tour of {}: {e}", self.kind.name()))?;
        // Whole beats, or all that follows would be off them.
        if let Some(p) = self.phrases.iter().find(|p| beats(&p.1, self.steps).fract() != 0.0) {
            return Err(format!("tour of {}: {:?} is {} beats long", self.kind.name(), p.0, beats(&p.1, self.steps)));
        }
        // Every style has its phrase, and is in it twice.
        for style in self.kind.styles() {
            let word = format!("{}:", style.key);
            let phrase = self.phrases.iter().find(|p| p.0 == style.name);
            let times = phrase.map_or(0, |p| p.1.split_whitespace().filter(|w| w.starts_with(&word)).count());
            if times < 2 {
                return Err(format!("tour of {}: {} is there {times} times, not twice", self.kind.name(), style.name));
            }
        }
        Ok(())
    }
    fn beats(&self) -> f64 {
        self.phrases.iter().map(|p| beats(&p.1, self.steps)).sum()
    }
    pub fn seconds(&self) -> f64 {
        self.beats() * 60.0 / self.bpm + TAIL
    }
    /// Seconds, title, and what it is, as the plugin itself says it.
    pub fn list(&self) -> Vec<(f64, &'static str, &'static str)> {
        let mut beat = 0.0;
        let mut out = Vec::new();
        for (title, text) in &self.phrases {
            let hint = self.kind.styles().iter().find(|s| s.name == *title).map_or("", |s| s.hint);
            out.push((beat * 60.0 / self.bpm, *title, hint));
            beat += beats(text, self.steps);
        }
        out
    }
    pub fn part(&self) -> &Part {
        &self.part
    }
    pub fn bpm(&self) -> f64 {
        self.bpm
    }

    /// The sound as it is written, and how loud each phrase of it is.
    pub fn render(&self) -> (Sound, Vec<f32>) {
        let mut sound = self.part.render(0.0, frames(self.seconds()));
        master(&mut sound, -17.0);
        fade(&mut sound, 0.0, 1.0);
        let starts: Vec<usize> = self.list().iter().map(|l| (l.0 * RATE) as usize).chain([sound[0].len()]).collect();
        let loud = starts.windows(2).map(|w| loudness(&[sound[0][w[0]..w[1]].to_vec(), sound[1][w[0]..w[1]].to_vec()])).collect();
        (sound, loud)
    }
}

fn beats(text: &str, steps: f64) -> f64 {
    text.split_whitespace().filter(|w| *w != "|").count() as f64 / steps
}

pub fn all() -> Result<Vec<Tour>, String> {
    let tours = vec![upright(), offbeat(), wacka(), roots()];
    tours.iter().try_for_each(Tour::check)?;
    Ok(tours)
}

fn upright() -> Tour {
    // D minor, 20 steps a phrase: three seconds.
    let phrases = [
        (
            "Finger",
            "finger:D2*80=1.8 . F2*76=1.8 . G2*80~ A2*76=1.8 . C3*82=3.6 . . . finger:A2*74=1.8 . finger:D2*84=5 . . . . . .",
        ),
        (
            "Thumb",
            "thumb:D2*80=3.6 . . . thumb:D2*70=1.8 . thumb:F2*76=1.8 . thumb:G2*82=3.6 . . . thumb:D2*80=5 . . . . . . .",
        ),
        ("Dig", "dig:A1*90=1.8 . C2*76 . D2*78=1.8 . dig:A1*92=1.8 . . G1*74 . . dig:A1*92=5 . . . . . . ."),
        (
            "Slap",
            "slap:D2*86=1.5 . . slap:D2*70 slap:D3*84=1.4 . . slap:F2*84=1.5 . slap:G2*82=1.5 . . slap:D2*88=4 . . . . . . .",
        ),
        (
            "Ghost",
            "D2*84=1.4 . ghost:D2*55 ghost:A1*50 . F2*78=1.4 ghost:F2*52 G2*82=1.5 . ghost:G2*55 ghost:D2*50 . D2*84=4 . . . .
             . . .",
        ),
        (
            "Mute",
            "mute:D2*84 . mute:D2*70 . mute:F2*80 . mute:G2*84 . mute:A2*82 . mute:G2*74 mute:F2*72 mute:D2*84=2 . . . . . . .",
        ),
        ("Harmonic", "harmonic:D3*82=5.8 . . . . . harmonic:A2*80=5.8 . . . . . harmonic:G3*84=7 . . . . . . ."),
        ("Slide", "slide:D2*84=3.6 . . . A2*76=1.8 . slide:C3*82=3.6 . . . A2*74=1.8 . slide:D2*86=5 . . . . . . ."),
        ("Fall", "G2*78=1.8 . A2*78=1.8 . fall:C3*86=3.8 . . . A2*74=1.8 . G2*74=1.8 . fall:D2*86=6 . . . . . . ."),
        ("Rake", "rake:A2*84=3.6 . . . G2*74=1.8 . F2*74=1.8 . rake:C3*86=3.6 . . . D2*80=5 . . . . . . ."),
        ("Bow", "bow:D2*76=7.8 . . . . . . . bow:F2*76=3.9 . . . bow:A2*82=7 . . . . . . ."),
        (
            "Knock",
            "knock:D2*86 . . knock:D2*60 D2*80=1.7 . knock:A2*80 . F2*78=1.7 . knock:D2*66 knock:A2*84 D2*84=4 . . . . . . .",
        ),
        ("keys that overlap", "D2*84~ E2*70~ F2*74~ E2*66~ D2*76=2 . . . A2*80~ D3*78=3 . . D3*76~ C3*70~ A2*76=5 . . . . ."),
        ("mod wheel: vibrato", "A2*80=2 . D3*84=16 . . . . . . . . . . . . . . . . ."),
    ];
    let mut tour = Tour::new(Kind::Upright, "Velvet Walker", 100.0, &phrases, &[]);
    let last = tour.beats() - 5.0;
    let part = std::mem::replace(&mut tour.part, Part::new("", Kind::Upright, "", 1.0));
    tour.part = part.turn("wheel", &[(last + 1.0, 0.0), (last + 2.0, 0.6), (last + 4.0, 0.7), (last + 4.5, 0.2)]);
    tour
}

fn roots() -> Tour {
    // G minor, 16 steps at 80 bpm: three seconds.
    let phrases = [
        (
            "Finger",
            "finger:G1*82=2.7 . . finger:G1*66 Bb1*78=1.8 . D2*80=1.8 . finger:C2*80=1.8 . Bb1*74=1.8 . finger:G1*82=3.4 . . .",
        ),
        (
            "Thumb",
            "thumb:G1*84=3.4 . . . thumb:Bb1*78=1.8 . thumb:C2*78=1.8 . thumb:D2*84=1.8 . thumb:F1*76=1.8 . thumb:G1*84=3.4 .
             . .",
        ),
        (
            "Mute",
            "mute:G1*86 . mute:G1*70 mute:G1*66 mute:Bb1*82 . mute:C2*82 . mute:D2*86 . mute:C2*76 mute:Bb1*74 mute:G1*86=2 .
             . .",
        ),
        (
            "Pick",
            "pick:G1*84=1.8 . pick:G1*70 pick:Bb1*76 pick:C2*82=1.8 . pick:D2*84=1.8 . pick:F2*82 pick:D2*74 pick:C2*76
             pick:Bb1*74 pick:G1*84=3.4 . . .",
        ),
        (
            "Ghost",
            "G1*84=1.6 . ghost:G1*55 ghost:D2*48 . Bb1*78=1.4 ghost:C2*50 C2*82=1.4 . ghost:C2*55 . Bb1*74 G1*84=3.4 . . .",
        ),
        ("Stop", "stop:G1*86 . . stop:G1*76 . . stop:D2*84 . stop:C2*82 . stop:Bb1*80 . stop:G1*86=2 . . ."),
        ("Slide", "slide:D2*84=3.4 . . . C2*76=1.8 . Bb1*76=1.8 . slide:G1*86=3.4 . . . slide:D2*82=3.4 . . ."),
        ("Fall", "G1*80=1.8 . Bb1*78=1.8 . fall:D2*86=3.8 . . . C2*76=1.8 . Bb1*74=1.8 . fall:G2*86=3.8 . . ."),
        ("Hammer", "hammer:D2*84=2.8 . . C2*74 Bb1*78=1.8 . hammer:C2*82=1.8 . G1*80=1.8 . F1*74=1.8 . hammer:G1*86=3.4 . . ."),
        ("Harmonic", "G1*80=3.8 . . . harmonic:G1*84=3.8 . . . harmonic:D2*80=3.8 . . . harmonic:C2*84=3.8 . . ."),
        (
            "Octave",
            "octave:G1*84=1.8 . . octave:G1*74 octave:Bb1*82=1.8 . octave:C2*82=1.8 . octave:D2*86=1.8 . octave:F1*78=1.8 .
             octave:G1*86=3.4 . . .",
        ),
        ("Drop", "G1*84=1.8 . Bb1*78=1.8 . drop:D2*88=7 . . . . . . . drop:G1*88=3.6 . . ."),
        ("keys that overlap", "G1*84~ A1*72~ Bb1*76~ A1*68~ G1*78=2 . D2*82~ G2*80=2 . F2*74~ D2*76=1.8 . G1*84=3.4 . . ."),
        ("mod wheel: echo", "G1*84=1.8 . Bb1*78=1.8 . D2*86=2.8 . . . . . . . . . . ."),
    ];
    let mut tour = Tour::new(Kind::Roots, "Old Flats", 80.0, &phrases, &[]);
    let last = tour.beats() - 4.0;
    let part = std::mem::replace(&mut tour.part, Part::new("", Kind::Roots, "", 1.0));
    tour.part = part.turn("wheel", &[(last, 0.0), (last + 0.9, 0.8), (last + 2.2, 0.8), (last + 3.0, 0.0)]);
    tour
}

fn offbeat() -> Tour {
    // G minor, 16 steps at 80 bpm.
    let phrases = [
        ("Chop", ". . chop:Gm*82 . . . chop:Gm*78 . . . chop:Cm*82 . . . chop:Gm*80 ."),
        ("Strum", "strum:Gm*80=5.6 . . . . . strum:Cm*72=1.8 . strum:F*80=3.6 . . . strum:Gm*80=3.4 . . ."),
        (
            "Scratch",
            "scratch:Gm*80 . scratch:Gm*64 scratch:Gm*70 chop:Gm*80 . scratch:Gm*66 . scratch:Gm*78 scratch:Gm*62
             scratch:Gm*70 . chop:Gm*82 . . .",
        ),
        ("Double", ". . double:Gm*84 . . . chop:Gm*76 . . . double:Cm*84 . . . double:Gm*84 ."),
        (
            "Line",
            "line:G3*82 . line:Bb3*76 line:C4*78 line:D4*82 . line:C4*74 line:Bb3*74 line:F3*80 . line:F3*72 line:F#3*74
             line:G3*84=1.8 . . .",
        ),
        (
            "Pluck",
            "pluck:G3*80=1.8 . pluck:Bb3*76=1.8 . pluck:D4*78=1.8 . pluck:G4*82=1.8 . pluck:Eb4*78=1.8 . pluck:C4*76=1.8 .
             pluck:Gm*80=3.6 . . .",
        ),
        ("Slide", ". . slide:Gm*84=1.8 . . . slide:Cm*82=1.8 . . . slide:F*82=1.8 . slide:Gm*84=3.6 . . ."),
        ("Rake", "rake:Gm*84=5.6 . . . . . chop:Gm*74 . rake:Cm*82=3.6 . . . rake:Gm*84=3.4 . . ."),
        ("Choke", ". . choke:Gm*86 . . . choke:Gm*80 . . . choke:Cm*84 . . choke:Cm*74 choke:Gm*86 ."),
        ("Harmonic", "harmonic:Gm*82=5.8 . . . . . harmonic:Bb3*78=1.8 . harmonic:Cm*82=3.8 . . . harmonic:Gm*82=3.8 . . ."),
        ("Tremolo", "tremolo:Gm*78=7.8 . . . . . . . tremolo:Cm*82=3.9 . . . tremolo:Gm*80=3.4 . . ."),
        ("Splash", ". . splash:Gm*88 . . . . . . . chop:Gm*78 . . . splash:Gm*90 ."),
        ("echo throw", ". . chop:Gm*82 . . . chop:Cm*82 . . . . . . . . ."),
    ];
    let short = [("Gm", "G3+Bb3+D4"), ("Cm", "G3+C4+Eb4"), ("F", "A3+C4+F4")];
    let mut tour = Tour::new(Kind::Offbeat, "Sixty-Four", 80.0, &phrases, &short);
    let last = tour.beats() - 4.0;
    let part = std::mem::replace(&mut tour.part, Part::new("", Kind::Offbeat, "", 1.0));
    // The preset is a dry one: springs to kick and a tape to throw at are switched on for the last two.
    tour.part = part
        .click("spring_on", &[(0.0, 0.0), (last - 4.0, 1.0)])
        .click("echo_on", &[(0.0, 0.0), (last - 0.1, 1.0)])
        .click("echo_send", &[(0.0, 0.0)])
        .click("echo_throw", &[(last + 1.4, 1.0), (last + 1.9, 0.0)]);
    tour
}

fn wacka() -> Tour {
    // E9 and A9 at 96 bpm, 20 steps.
    let phrases = [
        ("Stab", "stab:E9*84 . . stab:E9*72 . . stab:E9*80 . . . stab:A9*84 . . stab:A9*74 . . stab:E9*86 . . ."),
        ("Strum", "strum:E9*80=6 . . . . . . strum:A9*74=1.8 . . strum:A9*80=5 . . . . . strum:E9*80=3.6 . . ."),
        (
            "Scratch",
            "scratch:E9*82 scratch:E9*56 scratch:E9*66 scratch:E9*56 scratch:E9*78 scratch:E9*56 stab:E9*82 scratch:E9*56
             scratch:E9*78 scratch:E9*58 scratch:E9*66 scratch:E9*58 stab:E9*84 . . . . . . .",
        ),
        (
            "Chuck",
            "scratch:E9*60 scratch:E9*54 scratch:E9*62 scratch:E9*54 chuck:E9*88 scratch:E9*54 stab:E9*80 . scratch:E9*60
             scratch:E9*54 stab:E9*78 scratch:E9*54 chuck:E9*90 . . . . . . .",
        ),
        ("Hammer", "hammer:E9*84=3.6 . . . stab:E9*74 . . hammer:A9*84=3.6 . . . . stab:A9*74 hammer:E9*84=3.6 . . . . . ."),
        ("Slide", "slide:E9*84=3.6 . . . stab:E9*74 . . slide:A9*84=3.6 . . . . stab:A9*74 slide:E9*84=3.6 . . . . . ."),
        (
            "Line",
            "line:E3*84 . line:E3*70 line:G3*78 . line:A3*82 line:Bb3*76 line:B3*82 . line:D4*80 . line:B3*74 line:E3*84=1.6 .
             . . . . . .",
        ),
        ("Bend", "bend:D4*84=3.8 . . . B3*76 . A3*78 . bend:A3*82=3.8 . . . G3*76 . bend:D4*84=5 . . . . ."),
        ("Shake", "stab:E9*80 . . . shake:E9*82=5.8 . . . . . stab:E9*76 . shake:A9*82=6 . . . . . . ."),
        ("Rake", "rake:E9*86=4.8 . . . . . stab:E9*76 . rake:A9*84=3.8 . . . rake:E9*86=5 . . . . . . ."),
        ("Harmonic", "harmonic:E9*84=7.6 . . . . . . . harmonic:B3*80=3.8 . . . harmonic:E9*84=6 . . . . . . ."),
        ("Quack", "quack:E9*84=5.8 . . . . . quack:A9*84=5.8 . . . . . quack:E9*86=7 . . . . . . ."),
        (
            "mod wheel: the pedal",
            "scratch:E9*70 scratch:E9*58 stab:E9*80 scratch:E9*58 strum:E9*80=15 . . . . . . . . . . . . . . .",
        ),
    ];
    // Without its root, which is the bass player's.
    let short = [("E9", "G#3+D4+F#4"), ("A9", "G3+C#4+B4")];
    let mut tour = Tour::new(Kind::Wacka, "Parked Pedal", 96.0, &phrases, &short);
    let last = tour.beats() - 5.0;
    let part = std::mem::replace(&mut tour.part, Part::new("", Kind::Wacka, "", 1.0));
    let foot = [(0.0, 0.0), (0.9, 0.0), (1.4, 0.9), (2.2, 0.0), (3.0, 1.0), (4.0, 0.0)];
    tour.part = part.turn("wheel", &foot.map(|(beat, v)| (last + beat, v)));
    tour
}
