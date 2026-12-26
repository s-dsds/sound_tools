//! The short words of the presets: `("amp_drive", 0.4)`, `.unit("echo", ...)`.
//!
//! A sound that is made of words and nothing else has the rig of its instrument, built from what they
//! say: only the boxes it uses, always plugged together in the same way.
//!
//! ```text
//! cable ─ squeeze ─ wah ⇄ fuzz ─ phaser ─┬─ amp ─ speakers ─┬─ tremolo ─┬────────────┬─ big knob ─ room ─ desk ─ tape ─ out
//!                                        └─ direct box ─────┘           ├─ echo ─┐   │
//!                                                                       └─ springs ──┘
//! ```
//!
//! No instrument starts with an echo, springs or a room, and no factory sound has one: those stand behind the
//! instrument, in an effect of their own. The words are there for whoever wants them in here.
//!
//! On the Upright the way past the amp is the microphone in front of it, and what goes through the amp is its
//! cable. The squeeze may come where the two have met (`comp_last`).
//!
//! In a sound with any other rig a word finds the first box of its family.

use super::board::Board;
use super::graph::{End, Grip, Handle, HANDS};
use super::shelf::Model;
use super::tidy::tidy;
use crate::kind::Kind;
use amp_kit::Category;
use dsp_kit::rates::{RATE_1_4, RATE_1_8, RATE_LABELS};
use dsp_kit::spec::{Shape, Spec};

/// One word, what it belongs to, and the knob it turns; an empty one is explained in [`build`].
struct Word {
    family: &'static str,
    knob: &'static str,
    spec: Spec,
}

const fn word(family: &'static str, knob: &'static str, key: &'static str, range: [f32; 3], shape: Shape) -> Word {
    let [min, max, default] = range;
    Word { family, knob, spec: Spec { key, name: key, min, max, default, shape, hint: "" } }
}
const fn pct(family: &'static str, knob: &'static str, key: &'static str, default: f32) -> Word {
    word(family, knob, key, [0.0, 1.0, default], Shape::Percent)
}
const fn on(family: &'static str, key: &'static str, default: f32) -> Word {
    word(family, "", key, [0.0, 1.0, default], Shape::Toggle)
}
const fn num(family: &'static str, knob: &'static str, key: &'static str, range: [f32; 3]) -> Word {
    word(family, knob, key, range, Shape::Linear { decimals: 1, unit: "" })
}
const fn pick(family: &'static str, knob: &'static str, key: &'static str, labels: &'static [&'static str], default: usize) -> Word {
    word(family, knob, key, [0.0, (labels.len() - 1) as f32, default as f32], Shape::Choice(labels))
}

const AMPS: [&str; 5] = ["amp_black", "amp_tweed", "amp_british", "amp_fliptop", "amp_solid"];
/// Speakers with what a direct box beside them has to know: where they turn the lows, and how many
/// milliseconds they are late.
const CABS: [(&str, f32, f32); 8] = [
    ("", 20.0, 0.0),
    ("cab_open12", 112.0, 0.074),
    ("cab_open212", 95.0, 0.065),
    ("cab_open410", 110.0, 0.06),
    ("cab_closed412", 102.0, 0.076),
    ("cab_bass15", 46.0, 0.109),
    ("cab_bass810", 72.0, 0.08),
    ("cab_scoop18", 28.0, 0.161),
];
const OCTAVES: &[&str] = &["Off", "70 Hz", "100 Hz", "150 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "3 kHz", "5 kHz", "7.5 kHz"];

static WORDS: [Word; 78] = [
    on("comp", "comp_on", 0.0),
    pct("comp", "amount", "comp_amount", 0.4),
    pct("comp", "speed", "comp_speed", 0.5),
    num("comp", "level", "comp_level", [-12.0, 12.0, 0.0]),
    on("comp", "comp_last", 0.0),
    on("wah", "wah_on", 0.0),
    pick("wah", "model", "wah_model", &["Weeper", "Prowler", "Velvet", "Envelope"], 0),
    pct("wah", "pedal", "wah_pedal", 0.4),
    num("wah", "heel", "wah_heel", [150.0, 1200.0, 420.0]),
    num("wah", "toe", "wah_toe", [800.0, 5000.0, 2200.0]),
    pct("wah", "reso", "wah_reso", 0.55),
    pct("wah", "depth", "wah_depth", 0.7),
    num("wah", "foot", "wah_foot", [5.0, 400.0, 60.0]),
    on("wah", "wah_after_fuzz", 0.0),
    pct("wah", "mix", "wah_mix", 1.0),
    on("fuzz", "fuzz_on", 0.0),
    pct("fuzz", "gain", "fuzz_gain", 0.6),
    pct("fuzz", "tone", "fuzz_tone", 0.5),
    pct("fuzz", "starve", "fuzz_starve", 0.0),
    num("fuzz", "level", "fuzz_level", [-24.0, 12.0, 0.0]),
    on("phaser", "phaser_on", 0.0),
    num("phaser", "rate", "phaser_rate", [0.03, 8.0, 0.4]),
    pct("phaser", "depth", "phaser_depth", 0.7),
    pct("phaser", "feedback", "phaser_feedback", 0.2),
    pct("phaser", "mix", "phaser_mix", 0.5),
    on("amp", "amp_on", 1.0),
    pick("amp", "", "amp_model", &["Black panel", "Tweed", "British", "Flip-top", "Solid state"], 0),
    pct("amp", "drive", "amp_drive", 0.3),
    pct("amp", "bass", "amp_bass", 0.5),
    pct("amp", "mid", "amp_mid", 0.5),
    pct("amp", "treble", "amp_treble", 0.5),
    pct("amp", "sag", "amp_sag", 0.3),
    num("amp", "level", "amp_level", [-24.0, 24.0, 0.0]),
    pick("cab", "", "amp_cab", &["Off", "1x12 open", "2x12 open", "4x10 open", "4x12 closed", "1x15 bass", "8x10 bass", "2x18 scoop"], 2),
    pct("cab", "mic", "amp_mic", 0.35),
    pct("cab", "age", "amp_age", 0.0),
    pct("cab", "", "amp_direct", 0.0),
    on("trem", "trem_on", 0.0),
    on("trem", "trem_sync", 0.0),
    pick("trem", "", "trem_rate", &RATE_LABELS, RATE_1_8),
    num("trem", "hz", "trem_hz", [0.5, 16.0, 5.5]),
    pct("trem", "depth", "trem_depth", 0.5),
    pct("trem", "shape", "trem_shape", 0.0),
    on("echo", "echo_on", 0.0),
    on("echo", "echo_sync", 1.0),
    pick("echo", "", "echo_time", &RATE_LABELS, RATE_1_4 + 1),
    num("echo", "free", "echo_ms", [20.0, 2000.0, 380.0]),
    pct("echo", "feedback", "echo_feedback", 0.45),
    pct("echo", "tone", "echo_tone", 0.4),
    pct("echo", "wear", "echo_wear", 0.35),
    pct("echo", "", "echo_send", 0.3),
    pct("echo", "duck", "echo_duck", 0.2),
    pct("echo", "width", "echo_width", 0.4),
    on("spring", "spring_on", 0.0),
    num("spring", "decay", "spring_decay", [0.3, 8.0, 2.2]),
    pct("spring", "drip", "spring_drip", 0.5),
    pct("spring", "tone", "spring_tone", 0.5),
    pct("spring", "", "spring_mix", 0.25),
    pick("dub", "highpass", "dub_highpass", OCTAVES, 0),
    num("dub", "lowpass", "dub_lowpass", [60.0, 20_000.0, 20_000.0]),
    on("dub", "dub_sends_only", 0.0),
    pct("room", "", "room_mix", 0.0),
    pct("room", "", "room_size", 0.35),
    on("desk", "desk_on", 0.0),
    pick("desk", "voice", "desk_voice", &["British", "Jamaican"], 0),
    pct("desk", "drive", "desk_drive", 0.3),
    num("desk", "lowcut", "desk_lowcut", [20.0, 600.0, 20.0]),
    num("desk", "low", "desk_low", [-15.0, 15.0, 0.0]),
    num("desk", "mid_hz", "desk_mid_hz", [200.0, 6000.0, 1200.0]),
    num("desk", "mid", "desk_mid", [-15.0, 15.0, 0.0]),
    num("desk", "high", "desk_high", [-15.0, 15.0, 0.0]),
    on("tape", "tape_on", 0.0),
    pick("tape", "speed", "tape_speed", &["7.5 ips", "15 ips", "30 ips"], 1),
    pct("tape", "drive", "tape_drive", 0.35),
    pct("tape", "bump", "tape_bump", 0.5),
    pct("tape", "age", "tape_age", 0.3),
    pct("tape", "wow", "tape_wow", 0.12),
    num("tape", "level", "tape_level", [-24.0, 24.0, 0.0]),
];

/// Where an instrument starts, when it is not where the table says: first what all its takes have in common,
/// then what is different in this one.
fn starts(kind: Kind, take: usize) -> Vec<(&'static str, f32)> {
    type List = &'static [(&'static str, f32)];
    let (all, takes): (List, &[List]) = match kind {
        Kind::Upright => (
            &[("amp_model", 3.0), ("amp_cab", 5.0), ("amp_mid", 0.6), ("amp_treble", 0.4), ("comp_last", 1.0)],
            &[
                // The microphone and a little of the pickup, onto a tape that rounds what a finger leaves on the lows.
                &[
                    ("amp_on", 0.0), ("amp_cab", 0.0), ("amp_direct", 0.0), ("tape_on", 1.0), ("tape_drive", 0.4), ("tape_age", 0.1),
                    ("tape_bump", 0.25),
                ],
                // The two of them the other way round, and nothing behind them.
                &[("amp_on", 0.0), ("amp_cab", 0.0), ("amp_direct", 0.0)],
                &[("amp_drive", 0.25), ("amp_direct", 0.65)],
            ],
        ),
        Kind::Offbeat => (
            &[("amp_treble", 0.7), ("amp_drive", 0.22), ("amp_mic", 0.25), ("tape_on", 1.0)],
            &[
                &[("amp_bass", 0.2), ("tape_speed", 2.0), ("tape_drive", 0.25), ("tape_age", 0.0), ("tape_bump", 0.2)],
                &[("amp_bass", 0.25), ("amp_age", 0.25), ("tape_drive", 0.4)],
            ],
        ),
        Kind::Wacka => (
            &[
                ("wah_on", 1.0), ("wah_pedal", 0.5), ("wah_depth", 0.6), ("wah_heel", 450.0), ("wah_toe", 2600.0), ("comp_on", 1.0),
                ("amp_drive", 0.3), ("amp_treble", 0.6), ("amp_mic", 0.25), ("tape_on", 1.0),
            ],
            &[
                &[("tape_speed", 2.0), ("tape_drive", 0.25), ("tape_age", 0.0), ("tape_bump", 0.2)],
                &[("amp_age", 0.25), ("tape_drive", 0.5), ("tape_age", 0.35)],
            ],
        ),
        Kind::Roots => (
            &[("comp_on", 1.0), ("tape_on", 1.0), ("tape_drive", 0.4), ("tape_age", 0.4), ("tape_wow", 0.08)],
            &[
                // No amp: a slow squeeze, a desk built at home that is turned up where the second and third partial
                // are, half speed. Those two carry the tune where a loudspeaker has no lows.
                &[
                    ("amp_on", 0.0), ("amp_cab", 0.0), ("comp_amount", 0.5), ("comp_speed", 0.2), ("desk_on", 1.0),
                    ("desk_voice", 1.0), ("desk_drive", 0.4), ("desk_low", -1.5), ("desk_mid_hz", 240.0), ("desk_mid", 7.0),
                    ("tape_speed", 0.0), ("tape_bump", 0.3), ("tape_drive", 0.5),
                ],
                // Driven until the valves say something between 200 Hz and 1 kHz: that is what one follows on a small radio.
                &[
                    ("amp_model", 3.0), ("amp_cab", 5.0), ("amp_drive", 0.6), ("amp_mid", 0.65), ("amp_direct", 0.2),
                    ("amp_age", 0.3), ("comp_amount", 0.1), ("comp_speed", 0.25), ("tape_bump", 0.45), ("tape_level", -2.0),
                ],
            ],
        ),
        Kind::Dubwise => (&[], &[]),
    };
    [all, takes.get(take).copied().unwrap_or_default()].concat()
}

/// Words that are something of the player's now, or of the rig as a whole: by the key of the parameter.
pub fn parameter(word: &str) -> &str {
    match word {
        "wah_motion" => "foot_motion",
        "wah_rate" => "foot_rate",
        "echo_throw" => "throw",
        other => other,
    }
}

/// All words, with range and list.
pub fn all() -> impl Iterator<Item = &'static Spec> {
    WORDS.iter().map(|w| &w.spec)
}

/// What a word means, if it is one.
pub fn spec(word: &str) -> Option<&'static Spec> {
    WORDS.iter().find(|w| w.spec.key == word).map(|w| &w.spec)
}

/// What the wheel and the pressure were told to move in the rig.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Hold {
    #[default]
    Nothing,
    /// The way into the echo, all the way open.
    Echo,
    /// The depth of the tremolo.
    Tremolo,
}

impl Hold {
    /// Also shown in lists of what a wheel may do.
    pub fn named(label: &str) -> Option<Self> {
        let all = [("echo", Self::Echo), ("tremolo", Self::Tremolo)];
        all.into_iter().find(|(name, _)| label.eq_ignore_ascii_case(name)).map(|(_, h)| h)
    }
}

/// Everything that has been said so far.
#[derive(Clone, Debug)]
pub struct Words {
    kind: Kind,
    values: [f32; WORDS.len()],
    pub hands: [Hold; HANDS],
}

/// The rig an instrument leaves the workshop with, in one of its takes.
pub fn start(kind: Kind, take: usize) -> Board {
    if kind.is_effect() { crate::rigs::desks::start() } else { Words::new(kind, take).build() }
}

impl Words {
    pub fn new(kind: Kind, take: usize) -> Self {
        let (mut values, starts) = ([0.0; WORDS.len()], starts(kind, take));
        for (v, w) in values.iter_mut().zip(&WORDS) {
            *v = starts.iter().rfind(|(k, _)| *k == w.spec.key).map_or(w.spec.default, |s| s.1);
        }
        Self { kind, values, hands: [Hold::Nothing; HANDS] }
    }

    /// It says whether there is such a word.
    pub fn say(&mut self, word: &str, value: f32) -> bool {
        let Some(i) = WORDS.iter().position(|w| w.spec.key == word) else { return false };
        self.values[i] = WORDS[i].spec.sanitize(value);
        true
    }

    /// # Panics
    /// If there is no such word.
    pub fn get(&self, word: &str) -> f32 {
        let i = WORDS.iter().position(|w| w.spec.key == word);
        self.values[i.unwrap_or_else(|| panic!("no word {word:?}"))]
    }

    fn on(&self, word: &str) -> bool {
        self.get(word) >= 0.5
    }

    /// The rig of the instrument with what these words need.
    pub fn build(&self) -> Board {
        let mut line = Line { words: self, board: Board::EMPTY, ends: vec![(End::Input(0), 1.0)] };
        let last = self.on("comp_last");
        if self.on("comp_on") && !last {
            line.through("squeeze", "comp", &[]);
        }
        let mut pedals = [("wah_on", "wah"), ("fuzz_on", "fuzz")];
        if self.on("wah_after_fuzz") {
            pedals.reverse();
        }
        for (word, device) in pedals {
            if self.on(word) {
                line.through(device, device, &[]);
            }
        }
        if self.on("phaser_on") {
            // Where the old orange boxes sweep; lower, a bass has something to phase too.
            let center = if self.kind.is_guitar() { 850.0 } else { 480.0 };
            line.through("phaser12", "phaser", &[("center", center), ("feedback", 0.85 * self.get("phaser_feedback"))]);
        }
        self.amp(&mut line);
        if self.on("comp_on") && last {
            line.through("squeeze", "comp", &[]);
        }
        let trem = self.on("trem_on");
        if trem || self.hands.contains(&Hold::Tremolo) {
            let depth = if trem { self.get("trem_depth") } else { 0.0 };
            line.through("tremolo", "trem", &[("time", self.time("trem_sync", "trem_rate")), ("depth", depth)]);
        }
        self.sends(&mut line);
        let mix = self.get("room_mix");
        if mix > 0.0 {
            let size = self.get("room_size");
            line.through("room", "room", &[("mix", 0.5 * mix), ("size", size), ("decay", ring(size))]);
        }
        if self.on("desk_on") {
            line.through("console", "desk", &[]);
        }
        // Printed on tape, as everything of its time was: the edge of a pick goes, the lows get their hump.
        if self.on("tape_on") {
            line.through("tape", "tape", &[]);
        }
        line.plug(End::Output, 1.0);
        let mut board = line.board;
        tidy(&mut board.rig);
        for (hand, hold) in self.hands.iter().enumerate() {
            board.rig.hands[hand] = grip(&board, *hold);
        }
        board
    }

    /// Amp and speakers, and the way past them.
    fn amp(&self, line: &mut Line) {
        let (amp, cab) = (self.on("amp_on"), self.get("amp_cab") as usize);
        let direct = self.get("amp_direct");
        let before = line.ends.clone();
        if amp {
            line.through(AMPS[self.get("amp_model") as usize], "amp", &[]);
        }
        let (key, turn, wait) = CABS[cab];
        if cab > 0 {
            line.through(key, "cab", &[]);
        }
        if direct > 0.0 && (amp || cab > 0) {
            let past = if self.kind == Kind::Upright { vec![(End::Input(1), 1.0)] } else { before };
            let loud = std::mem::replace(&mut line.ends, past);
            line.beside("direct", "", &[("turn", turn), ("wait", wait)], 1.0);
            line.ends = [(loud, 1.0 - direct), (std::mem::take(&mut line.ends), direct)]
                .into_iter()
                .flat_map(|(ends, share)| ends.into_iter().map(move |(end, gain)| (end, gain * share)))
                .filter(|(_, gain)| *gain > 0.0)
                .collect();
        }
    }

    /// Echo, springs and the filters of the desk.
    fn sends(&self, line: &mut Line) {
        let (echo, spring) = (self.on("echo_on"), self.on("spring_on"));
        // A hand that throws needs something to throw into, also where nothing goes in otherwise.
        let echoes = echo || self.hands.contains(&Hold::Echo);
        let desk = self.on("dub_highpass") || self.get("dub_lowpass") < 20_000.0;
        let around = self.on("dub_sends_only");
        if !(echoes || spring || desk) {
            return;
        }
        if line.ends.len() > 1 && (echoes || spring || desk && around) {
            line.through("mixer", "", &[]);
        }
        let dry = line.ends.clone();
        let mut wet = Vec::new();
        if echoes {
            let feedback = self.get("echo_feedback");
            let time = self.time("echo_sync", "echo_time");
            // Without a send it only gets what is thrown in, and that has to end.
            let feedback = if echo { feedback } else { feedback.min(0.6) };
            let send = if echo { self.get("echo_send") } else { 0.0 };
            line.beside("tape_echo", "echo", &[("mix", 1.0), ("time", time), ("feedback", feedback)], send);
            wet = std::mem::take(&mut line.ends);
        }
        if spring {
            line.ends = dry.clone();
            line.ends.extend(wet.iter().map(|(end, _)| (*end, ECHO_TO_SPRING)));
            line.beside("spring", "spring", &[("mix", 1.0)], 1.0);
            wet.extend(line.ends.iter().map(|(end, _)| (*end, self.get("spring_mix"))));
        }
        if !desk {
            line.ends = dry.into_iter().chain(wet).collect();
        } else if around {
            line.ends = wet;
            line.through("big_knob", "dub", &[]);
            line.ends.extend(dry);
        } else {
            line.ends = dry.into_iter().chain(wet).collect();
            line.through("big_knob", "dub", &[]);
        }
    }

    /// The choice of a device for a time in the song, or for its own.
    fn time(&self, sync: &str, rate: &str) -> f32 {
        if self.on(sync) { self.get(rate) } else { RATE_LABELS.len() as f32 }
    }
}

/// How much of the echoes goes on into the springs.
const ECHO_TO_SPRING: f32 = 0.35;

/// Seconds a room of this size rings.
fn ring(size: f32) -> f32 {
    0.2 * 9f32.powf(size)
}

/// Where the sound has got to, on its way from left to right.
struct Line<'a> {
    words: &'a Words,
    board: Board,
    /// What goes on from here, and how loud.
    ends: Vec<(End, f32)>,
}

impl Line<'_> {
    fn plug(&mut self, to: End, gain: f32) {
        for (from, own) in &self.ends {
            self.board.rig.connect(*from, to, own * gain);
        }
    }

    /// The sound goes through a device. One that does not exist (yet) is left out.
    fn through(&mut self, device: &str, family: &str, more: &[(&str, f32)]) {
        self.beside(device, family, more, 1.0);
    }

    /// The same, with a gain on its way in.
    fn beside(&mut self, device: &str, family: &str, more: &[(&str, f32)], gain: f32) {
        let words = WORDS.iter().zip(&self.words.values).filter(|(w, _)| w.family == family && !w.knob.is_empty());
        let values: Vec<(&str, f32)> = words.map(|(w, v)| (w.knob, *v)).chain(more.iter().copied()).collect();
        if let Some(place) = self.board.put(device, (0.0, 0.0), &values) {
            self.plug(End::Box(place), gain);
            self.ends = vec![(End::Box(place), 1.0)];
        }
    }
}

/// What a hand has to take hold of on this board.
pub fn grip(board: &Board, hold: Hold) -> Option<Grip> {
    let on = match hold {
        Hold::Nothing => return None,
        Hold::Echo => {
            let echo = board.rig.find(|m| m.category == Category::Echoes)?;
            Handle::Cable(*board.ways_in(End::Box(echo as u8)).first()? as u8)
        }
        Hold::Tremolo => {
            let place = board.rig.find(|m| m.key == "tremolo")?;
            Handle::Knob { place: place as u8, knob: board.rig.device(place)?.knob("depth")? as u8 }
        }
    };
    Some(Grip { on, to: 1.0 })
}

/// Whether a device is meant by the words of a family.
fn is(family: &str, m: &Model) -> bool {
    match family {
        "comp" => m.key == "squeeze",
        "amp" => m.category == Category::Amps,
        "cab" => m.category == Category::Speakers,
        "phaser" => m.key.starts_with("phaser"),
        "trem" => m.key == "tremolo",
        "echo" => m.category == Category::Echoes,
        "dub" => matches!(m.key, "big_knob" | "isolator"),
        "desk" => m.key == "console",
        "room" => m.category == Category::Spaces && m.key != "spring",
        other => m.key == other,
    }
}

/// Sets the gain of some cables. It says whether there were any.
fn open(board: &mut Board, cables: &[usize], gain: f32) -> bool {
    for i in cables {
        if let Some(c) = &mut board.rig.cables[*i] {
            c.gain = gain;
        }
    }
    !cables.is_empty()
}

/// Says a word to a board that was not built from words. It says whether that changed anything: false if
/// there is no box for it. Turning off what is not there is no error.
pub fn say(board: &mut Board, word: &str, value: f32) -> bool {
    let Some(w) = WORDS.iter().find(|w| w.spec.key == word) else { return false };
    let value = w.spec.sanitize(value);
    let off = value < 0.5 && matches!(w.spec.shape, Shape::Toggle) || word == "amp_cab" && value == 0.0;
    let Some(place) = board.rig.find(|m| is(w.family, m)) else { return off };
    let end = End::Box(place as u8);
    if !w.knob.is_empty() {
        return board.set(place, w.knob, value);
    }
    match word {
        "amp_model" => board.exchange(place, AMPS[value as usize]),
        "amp_cab" if value == 0.0 => {
            board.knobs[place][0] = 0.0;
            true
        }
        "amp_cab" => board.exchange(place, CABS[value as usize].0),
        "amp_direct" => match board.rig.find(|m| m.key == "direct") {
            Some(direct) => {
                let ways = board.ways_out(End::Box(direct as u8));
                open(board, &ways, value)
            }
            None => value == 0.0,
        },
        "trem_rate" | "echo_time" => board.set(place, "time", value),
        "trem_sync" | "echo_sync" => value >= 0.5 || board.set(place, "time", RATE_LABELS.len() as f32),
        "echo_send" => {
            let ways = board.ways_in(end);
            open(board, &ways, value)
        }
        // A spring beside the sound is as loud as its cables; one in the middle of it has a mix.
        "spring_mix" if board.get(place, "mix").is_some_and(|m| m < 0.995) => board.set(place, "mix", 0.5 * value),
        "spring_mix" => {
            let ways = board.ways_out(end);
            open(board, &ways, value)
        }
        "room_mix" => board.set(place, "mix", 0.5 * value),
        "room_size" => board.set(place, "decay", ring(value)) && (board.set(place, "size", value) || true),
        // Where the fuzz is, and what goes round the desk, is a matter of cables there.
        "wah_after_fuzz" | "dub_sends_only" => off,
        _ => {
            board.knobs[place][0] = value;
            true
        }
    }
}

/// How a word stands on a board that was not built from words, as far as a switch or a knob says so.
pub fn read(board: &Board, word: &str) -> Option<f32> {
    let w = WORDS.iter().find(|w| w.spec.key == word)?;
    let place = board.rig.find(|m| is(w.family, m));
    if matches!(w.spec.shape, Shape::Toggle) {
        return Some(place.map_or(0.0, |i| board.knobs[i][0]));
    }
    board.get(place?, w.knob)
}
