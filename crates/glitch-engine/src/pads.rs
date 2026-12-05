//! The pads: the tricks, their parameters and the factory bank.
//!
//! A pad is one trick ([`Kind`]) with its parameter values. Each kind describes its parameters
//! with [`Spec`]s: enough for a generic editor to draw a control for each and for saved state to
//! be keyed by name. Values are stored by spec index, in plain units (what the DSP uses).

use repeater_engine::{DIVISIONS, REFRESH};

pub const PADS: usize = 24;
/// Most parameters a kind has.
pub const PAD_PARAMS: usize = 12;

/// Every [`DIVISIONS`] label, for choices of a length in beats.
pub const DIVISION_LABELS: [&str; DIVISIONS.len()] = division_labels();
/// Labels of the Tape "refresh" choices, in [`REFRESH`] order.
pub const REFRESH_LABELS: [&str; REFRESH.len()] = ["Never", "1", "2", "3", "4", "6", "8", "12", "16"];
/// Labels of the Filter "mode" choices.
pub const FILTER_MODES: [&str; 4] = ["Low-pass", "Band-pass", "High-pass", "Notch"];

const fn division_labels() -> [&'static str; DIVISIONS.len()] {
    let mut labels = [""; DIVISIONS.len()];
    let mut i = 0;
    while i < labels.len() {
        labels[i] = DIVISIONS[i].0;
        i += 1;
    }
    labels
}

/// What a pad does. Declared in chain order: the tape first, then the rack.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Tape,
    Pitch,
    Crush,
    Ring,
    Comb,
    Filter,
    Drive,
    Gate,
    Pan,
    Delay,
}

impl Kind {
    pub const ALL: [Kind; 10] = [
        Kind::Tape,
        Kind::Pitch,
        Kind::Crush,
        Kind::Ring,
        Kind::Comb,
        Kind::Filter,
        Kind::Drive,
        Kind::Gate,
        Kind::Pan,
        Kind::Delay,
    ];

    /// Position in [`Kind::ALL`].
    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Tape => "Tape",
            Kind::Pitch => "Pitch",
            Kind::Crush => "Crush",
            Kind::Ring => "Ring",
            Kind::Comb => "Comb",
            Kind::Filter => "Filter",
            Kind::Drive => "Drive",
            Kind::Gate => "Gate",
            Kind::Pan => "Pan",
            Kind::Delay => "Delay",
        }
    }

    /// Stable id for saved state.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Tape => "tape",
            Kind::Pitch => "pitch",
            Kind::Crush => "crush",
            Kind::Ring => "ring",
            Kind::Comb => "comb",
            Kind::Filter => "filter",
            Kind::Drive => "drive",
            Kind::Gate => "gate",
            Kind::Pan => "pan",
            Kind::Delay => "delay",
        }
    }

    pub fn from_key(key: &str) -> Option<Kind> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }

    /// This kind's parameters, at most [`PAD_PARAMS`]; a pad's values are in this order.
    pub fn specs(self) -> &'static [Spec] {
        match self {
            Kind::Tape => &TAPE,
            Kind::Pitch => &PITCH,
            Kind::Crush => &CRUSH,
            Kind::Ring => &RING,
            Kind::Comb => &COMB,
            Kind::Filter => &FILTER,
            Kind::Drive => &DRIVE,
            Kind::Gate => &GATE,
            Kind::Pan => &PAN,
            Kind::Delay => &DELAY,
        }
    }

    /// Index of the parameter `key` in [`Kind::specs`].
    pub fn index_of(self, key: &str) -> Option<usize> {
        self.specs().iter().position(|spec| spec.key == key)
    }
}

/// How a parameter is shown and how a control moves through its range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// A knob moving linearly; the value is shown with this many decimals and unit.
    Linear { decimals: u8, unit: &'static str },
    /// A knob moving by equal ratios (`min > 0`).
    Log { decimals: u8, unit: &'static str },
    /// A linear knob; 1.0 is shown as "100 %".
    Percent,
    /// A knob moving by equal ratios (`min > 0`), shown as a percentage.
    LogPercent,
    /// 0 (Off) or 1 (On).
    Toggle,
    /// An index into these labels.
    Choice(&'static [&'static str]),
    /// Whole numbers from `min` to `max`.
    Steps,
    /// A MIDI key number, shown as a note name (C4 = 60). With `off`, the minimum means Off.
    Key { off: bool },
}

/// One parameter of a trick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    /// Stable id for saved state, unique within its kind.
    pub key: &'static str,
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub shape: Shape,
    /// One sentence for a tooltip.
    pub hint: &'static str,
}

impl Spec {
    /// Whether only whole values are allowed.
    pub fn is_stepped(&self) -> bool {
        matches!(self.shape, Shape::Toggle | Shape::Choice(_) | Shape::Steps | Shape::Key { .. })
    }

    fn is_log(&self) -> bool {
        matches!(self.shape, Shape::Log { .. } | Shape::LogPercent)
    }

    /// Clamps to the range and rounds stepped parameters. NaN and infinities give the default.
    pub fn sanitize(&self, v: f32) -> f32 {
        if !v.is_finite() {
            return self.default;
        }
        let v = v.clamp(self.min, self.max);
        // Adding zero turns -0 into 0.
        if self.is_stepped() {
            v.round() + 0.0
        } else {
            v + 0.0
        }
    }

    /// Control position (0..=1) of a value.
    pub fn to_normalized(&self, v: f32) -> f32 {
        let v = f64::from(self.sanitize(v));
        let (min, max) = (f64::from(self.min), f64::from(self.max));
        let n = if self.is_log() { (v / min).ln() / (max / min).ln() } else { (v - min) / (max - min) };
        if n.is_finite() {
            n.clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }

    /// Value at a control position (0..=1).
    pub fn from_normalized(&self, n: f32) -> f32 {
        let n = if n.is_finite() { f64::from(n.clamp(0.0, 1.0)) } else { 0.0 };
        let (min, max) = (f64::from(self.min), f64::from(self.max));
        let v = if self.is_log() { min * (n * (max / min).ln()).exp() } else { min + (max - min) * n };
        self.sanitize(v as f32)
    }

    /// The value as shown to the user.
    pub fn text(&self, v: f32) -> String {
        let v = self.sanitize(v);
        match self.shape {
            Shape::Linear { decimals, unit } | Shape::Log { decimals, unit } => {
                let number = self.signed(fixed(v, decimals));
                if unit.is_empty() {
                    number
                } else {
                    format!("{number} {unit}")
                }
            }
            Shape::Percent | Shape::LogPercent => format!("{} %", self.signed(fixed(v * 100.0, 0))),
            Shape::Toggle => (if v >= 0.5 { "On" } else { "Off" }).to_string(),
            Shape::Choice(labels) => labels.get(v as usize).copied().unwrap_or("?").to_string(),
            Shape::Steps => fixed(v, 0),
            Shape::Key { off } if off && v <= self.min => "Off".to_string(),
            Shape::Key { .. } => note_name(v as u8),
        }
    }

    /// Reads what a user typed: the shown form, with or without its unit, a choice by label or
    /// number, a key by note name ("C#3") or number. `None` if it makes no sense.
    pub fn parse(&self, text: &str) -> Option<f32> {
        let t = text.trim().to_ascii_lowercase();
        let value = match self.shape {
            Shape::Toggle => match t.as_str() {
                "on" | "yes" | "true" | "1" => 1.0,
                "off" | "no" | "false" | "0" => 0.0,
                _ => return None,
            },
            Shape::Choice(labels) => match labels.iter().position(|label| label.eq_ignore_ascii_case(&t)) {
                Some(i) => i as f32,
                None => leading_number(&t)?,
            },
            Shape::Key { off } if off && t == "off" => self.min,
            Shape::Key { .. } => parse_note(&t).or_else(|| leading_number(&t))?,
            Shape::Percent | Shape::LogPercent => leading_number(&t)? / 100.0,
            Shape::Linear { .. } | Shape::Log { .. } | Shape::Steps => leading_number(&t)?,
        };
        Some(self.sanitize(value))
    }

    /// Puts a "+" in front of positive numbers of parameters that can go negative.
    fn signed(&self, number: String) -> String {
        let zero = number.trim_start_matches('-').chars().all(|c| c == '0' || c == '.');
        if self.min < 0.0 && !number.starts_with('-') && !zero {
            format!("+{number}")
        } else {
            number
        }
    }
}

/// Note name of a MIDI key, C4 = 60.
pub fn note_name(key: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[usize::from(key % 12)], i32::from(key / 12) - 1)
}

/// `v` with `decimals` decimals, never "-0".
fn fixed(v: f32, decimals: u8) -> String {
    let scale = 10f64.powi(i32::from(decimals));
    let rounded = (f64::from(v) * scale).round() / scale;
    format!("{:.*}", usize::from(decimals), rounded + 0.0)
}

fn leading_number(t: &str) -> Option<f32> {
    let end = t
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || ((c == '-' || c == '+') && i == 0)))
        .map_or(t.len(), |(i, _)| i);
    t[..end].parse::<f32>().ok().filter(|v| v.is_finite())
}

/// "c4" = 60, "c#4" / "db4" = 61, "a-1" = 9.
fn parse_note(t: &str) -> Option<f32> {
    let mut chars = t.chars();
    let semitone = match chars.next()? {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (shift, octave) = match rest.strip_prefix('#') {
        Some(octave) => (1, octave),
        None => match rest.strip_prefix('b') {
            Some(octave) => (-1, octave),
            None => (0, rest),
        },
    };
    let octave: i32 = octave.parse().ok()?;
    Some((12 * (octave + 1) + semitone + shift) as f32)
}

// ---- spec tables --------------------------------------------------------------------------

const fn linear(key: &'static str, name: &'static str, min: f32, max: f32, default: f32, decimals: u8, unit: &'static str, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Linear { decimals, unit }, hint }
}

const fn log(key: &'static str, name: &'static str, min: f32, max: f32, default: f32, decimals: u8, unit: &'static str, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Log { decimals, unit }, hint }
}

const fn percent(key: &'static str, name: &'static str, min: f32, max: f32, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Percent, hint }
}

const fn toggle(key: &'static str, name: &'static str, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default: 0.0, shape: Shape::Toggle, hint }
}

const fn choice(key: &'static str, name: &'static str, labels: &'static [&'static str], default: usize, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: (labels.len() - 1) as f32, default: default as f32, shape: Shape::Choice(labels), hint }
}

/// A length in beats, by index into [`DIVISIONS`].
const fn division(key: &'static str, name: &'static str, default: usize, hint: &'static str) -> Spec {
    choice(key, name, &DIVISION_LABELS, default, hint)
}

static TAPE: [Spec; 12] = [
    division("rate", "Rate", 12, "Length of the repeated slice, in beats."),
    Spec {
        key: "tone",
        name: "Tone",
        min: 23.0,
        max: 108.0,
        default: 23.0,
        shape: Shape::Key { off: true },
        hint: "Repeats once per cycle of this note instead of the rate, so they buzz at its pitch.",
    },
    Spec {
        key: "speed",
        name: "Speed",
        min: 0.25,
        max: 4.0,
        default: 1.0,
        shape: Shape::LogPercent,
        hint: "Tape speed of the repeats: 50 % plays them an octave down and twice as long.",
    },
    toggle("reverse", "Reverse", "Plays the repeats backwards."),
    choice("refresh", "Refresh", &REFRESH_LABELS, 0, "Grabs fresh audio every N repeats; Never keeps repeating the same slice."),
    Spec {
        key: "shuffle",
        name: "Shuffle",
        min: 0.0,
        max: 16.0,
        default: 0.0,
        shape: Shape::Steps,
        hint: "Each refresh grabs the audio from up to this many repeats back, picked at random.",
    },
    percent("gate", "Gate", 0.05, 1.0, 1.0, "How much of each repeat sounds; lower values chop the repeats short."),
    percent("decay", "Decay", 0.0, 1.0, 0.0, "How much quieter each repeat is than the one before."),
    linear("climb", "Climb", -12.0, 12.0, 0.0, 1, "st", "Pitch change from one repeat to the next, in semitones: stairs up or down."),
    percent("ramp", "Ramp", -1.0, 1.0, 0.0, "Makes each repeat shorter than the last (a bouncing ball), or longer when negative."),
    percent("scan", "Scan", -2.0, 2.0, 0.0, "Moves the slice along the tape each repeat; 50 % stretches time by two at the same pitch."),
    toggle("brake", "Brake", "Slows the tape down to a stop, like a turntable switched off."),
];

static PITCH: [Spec; 4] = [
    linear("shift", "Shift", -24.0, 24.0, -12.0, 1, "st", "How far the pitch moves, in semitones."),
    log("grain", "Grain", 10.0, 200.0, 60.0, 0, "ms", "Length of the overlapping slices: short sounds grainy, long sounds smooth but smeared."),
    percent("feedback", "Feedback", 0.0, 0.95, 0.0, "Feeds the shifted sound back in, so it keeps diving or rising."),
    percent("mix", "Mix", 0.0, 1.0, 1.0, "Balance between the input and the shifted sound."),
];

static CRUSH: [Spec; 4] = [
    linear("bits", "Bits", 1.0, 16.0, 6.0, 1, "bits", "Bit depth: fewer bits give a grittier, noisier sound."),
    log("rate", "Rate", 1.0, 64.0, 8.0, 1, "x", "Holds each sample this many times longer than at 48 kHz, for a lo-fi, aliased sound."),
    percent("jitter", "Jitter", 0.0, 1.0, 0.0, "Varies each hold at random, for a rougher, unstable crush."),
    percent("mix", "Mix", 0.0, 1.0, 1.0, "Balance between the input and the crushed sound."),
];

static RING: [Spec; 4] = [
    log("freq", "Frequency", 20.0, 8000.0, 440.0, 0, "Hz", "Carrier frequency: low values wobble, high values give metallic, bell-like tones."),
    percent("shape", "Shape", 0.0, 1.0, 0.0, "Carrier wave, from a smooth sine to a harsh square."),
    percent("depth", "Depth", 0.0, 1.0, 1.0, "How much is ring modulated; at 100 % only the sum and difference tones remain."),
    percent("spread", "Spread", 0.0, 1.0, 0.0, "Shifts the carrier between left and right, up to opposite phase."),
];

static COMB: [Spec; 6] = [
    Spec {
        key: "note",
        name: "Note",
        min: 24.0,
        max: 96.0,
        default: 45.0,
        shape: Shape::Key { off: false },
        hint: "The note the comb resonates at.",
    },
    linear("feedback", "Feedback", -0.98, 0.98, 0.85, 2, "", "How long it rings; negative values sound hollow (odd harmonics only)."),
    percent("damp", "Damp", 0.0, 1.0, 0.3, "Darkens the ringing, so high harmonics die away sooner."),
    percent("wobble", "Wobble", 0.0, 1.0, 0.0, "Sweeps the comb's delay up and down by up to 50 %; on high notes this flanges."),
    division("wobble_rate", "Wobble rate", 1, "Length of one wobble cycle, in beats."),
    percent("mix", "Mix", 0.0, 1.0, 0.7, "Balance between the input and the resonance, which rings on after release."),
];

static FILTER: [Spec; 7] = [
    choice("mode", "Mode", &FILTER_MODES, 0, "Which part of the sound gets through."),
    log("cutoff", "Cutoff", 40.0, 16_000.0, 8000.0, 0, "Hz", "Cutoff frequency where the sweep starts."),
    percent("resonance", "Resonance", 0.0, 1.0, 0.5, "Emphasis around the cutoff; high values squelch and whistle."),
    linear("sweep", "Sweep", -6.0, 6.0, -4.0, 1, "oct", "How far the cutoff travels over the sweep time, in octaves."),
    division("time", "Time", 3, "How long the sweep takes, in beats."),
    toggle("loop", "Loop", "Restarts the sweep every sweep time instead of stopping at its end."),
    percent("mix", "Mix", 0.0, 1.0, 1.0, "Balance between the input and the filtered sound."),
];

static DRIVE: [Spec; 4] = [
    linear("drive", "Drive", 0.0, 48.0, 18.0, 1, "dB", "How hard the sound is pushed into the shaper."),
    percent("fold", "Fold", 0.0, 1.0, 0.0, "From smooth saturation to a wavefolder that folds loud peaks back over."),
    percent("bias", "Bias", 0.0, 1.0, 0.0, "Shapes the two halves of the wave differently, adding even harmonics."),
    percent("mix", "Mix", 0.0, 1.0, 1.0, "Balance between the input and the driven sound."),
];

static GATE: [Spec; 4] = [
    division("rate", "Rate", 12, "Length of each gate step, in beats."),
    percent("duty", "Duty", 0.05, 0.95, 0.5, "How much of each step stays open."),
    percent("shape", "Shape", 0.0, 1.0, 0.0, "From a hard on/off gate to steps that die away like plucked strings."),
    percent("depth", "Depth", 0.0, 1.0, 1.0, "How far the closed part goes down; 100 % is silence."),
];

static PAN: [Spec; 3] = [
    division("rate", "Rate", 9, "How long the sound stays on each side, in beats."),
    percent("shape", "Shape", 0.0, 1.0, 0.0, "From hard jumps between left and right to a smooth sweep."),
    percent("depth", "Depth", 0.0, 1.0, 1.0, "How far to each side; 100 % is hard left and right."),
];

static DELAY: [Spec; 5] = [
    division("time", "Time", 7, "Time between echoes, in beats; never more than 4 seconds."),
    percent("feedback", "Feedback", 0.0, 0.95, 0.55, "How much of each echo comes back again: higher rings longer."),
    percent("tone", "Tone", 0.0, 1.0, 0.4, "Brightness of the echoes; each one comes back darker than the last."),
    percent("spread", "Spread", 0.0, 1.0, 1.0, "Bounces the echoes between left and right."),
    percent("level", "Level", 0.0, 1.0, 0.8, "Loudness of the echoes, which ring on after release."),
];

// ---- pads ---------------------------------------------------------------------------------

/// One pad: a trick and its settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pad {
    pub kind: Kind,
    /// By spec index, in plain units. Slots past the kind's specs are unused (0).
    pub values: [f32; PAD_PARAMS],
    /// Chaos may fire this pad.
    pub chaos: bool,
}

pub type Bank = [Pad; PADS];

impl Pad {
    /// A pad of `kind` with every parameter at its default, open to Chaos.
    pub fn new(kind: Kind) -> Self {
        let mut values = [0.0; PAD_PARAMS];
        for (value, spec) in values.iter_mut().zip(kind.specs()) {
            *value = spec.default;
        }
        Self { kind, values, chaos: true }
    }

    /// The same pad with parameter `key` set to `value` (sanitised). Unknown keys are ignored.
    pub fn with(mut self, key: &str, value: f32) -> Self {
        if let Some(i) = self.kind.index_of(key) {
            self.values[i] = self.kind.specs()[i].sanitize(value);
        }
        self
    }

    /// Value of parameter `key`; 0 for keys this kind does not have.
    pub fn get(&self, key: &str) -> f32 {
        self.kind.index_of(key).map_or(0.0, |i| self.values[i])
    }

    /// The same pad with every value in range and the unused slots zeroed.
    pub fn sanitized(&self) -> Self {
        let mut values = [0.0; PAD_PARAMS];
        for (i, spec) in self.kind.specs().iter().enumerate() {
            values[i] = spec.sanitize(self.values[i]);
        }
        Self { values, ..*self }
    }
}

/// Index of a [`DIVISIONS`] label, as a choice value.
fn division_value(label: &str) -> f32 {
    DIVISIONS.iter().position(|(l, _)| *l == label).map_or(0.0, |i| i as f32)
}

/// Index of a [`REFRESH`] count, as a choice value.
fn refresh_value(repeats: u32) -> f32 {
    REFRESH.iter().position(|&r| r == repeats).map_or(0.0, |i| i as f32)
}

/// The factory bank, with names.
pub fn factory() -> [(&'static str, Pad); PADS] {
    let tape = |rate: &str| Pad::new(Kind::Tape).with("rate", division_value(rate));
    let pad = Pad::new;
    [
        ("Roll 1/8", tape("1/8")),
        ("Roll 1/16", tape("1/16")),
        ("Roll 1/32", tape("1/32").with("decay", 0.03)),
        ("Snare rush", tape("1/16").with("ramp", 0.2).with("climb", 0.6).with("decay", 0.05)),
        ("Bouncing ball", tape("1/8").with("ramp", 0.3).with("decay", 0.15).with("gate", 0.6)),
        ("Stairs down", tape("1/16").with("refresh", refresh_value(4)).with("climb", -3.0)),
        ("Buzz", pad(Kind::Tape).with("tone", 43.0)),
        ("Half time", tape("1/2").with("speed", 0.5).with("refresh", refresh_value(1))),
        ("Reverse", tape("1/4").with("reverse", 1.0).with("refresh", refresh_value(1))),
        ("Tape stop", Pad { chaos: false, ..tape("1/1").with("brake", 1.0) }),
        ("Stretch", tape("1/64").with("scan", 0.5)),
        ("Shuffle", tape("1/8").with("refresh", refresh_value(1)).with("shuffle", 6.0)),
        ("Octave down", pad(Kind::Pitch).with("shift", -12.0)),
        ("Dive", pad(Kind::Pitch).with("shift", -5.0).with("feedback", 0.7).with("grain", 90.0)),
        ("Crush", pad(Kind::Crush).with("bits", 5.0).with("rate", 6.0)),
        ("Alias", pad(Kind::Crush).with("bits", 16.0).with("rate", 24.0).with("jitter", 0.3)),
        ("Ring", pad(Kind::Ring).with("freq", 620.0)),
        ("Metal", pad(Kind::Comb).with("note", 50.0).with("feedback", 0.92).with("damp", 0.2)),
        (
            "Flange",
            pad(Kind::Comb)
                .with("note", 84.0)
                .with("feedback", 0.7)
                .with("wobble", 0.6)
                .with("wobble_rate", division_value("1/1"))
                .with("mix", 0.5),
        ),
        (
            "Sweep down",
            pad(Kind::Filter)
                .with("mode", 0.0)
                .with("cutoff", 12_000.0)
                .with("sweep", -5.0)
                .with("time", division_value("1/2"))
                .with("resonance", 0.35),
        ),
        (
            "Squelch",
            pad(Kind::Filter)
                .with("mode", 1.0)
                .with("cutoff", 150.0)
                .with("sweep", 4.0)
                .with("time", division_value("1/16"))
                .with("loop", 1.0)
                .with("resonance", 0.85),
        ),
        ("Fold", pad(Kind::Drive).with("drive", 24.0).with("fold", 0.7)),
        ("Trance gate", pad(Kind::Gate).with("rate", division_value("1/16"))),
        ("Dub throw", pad(Kind::Delay).with("time", division_value("1/8D")).with("feedback", 0.6)),
    ]
}

/// The factory bank without the names.
pub fn factory_bank() -> Bank {
    factory().map(|(_, pad)| pad)
}

/// Spec indices, checked against the tables by the tests, for code that reads a pad's values.
pub(crate) mod tape {
    pub const RATE: usize = 0;
    pub const TONE: usize = 1;
    pub const SPEED: usize = 2;
    pub const REVERSE: usize = 3;
    pub const REFRESH: usize = 4;
    pub const SHUFFLE: usize = 5;
    pub const GATE: usize = 6;
    pub const DECAY: usize = 7;
    pub const CLIMB: usize = 8;
    pub const RAMP: usize = 9;
    pub const SCAN: usize = 10;
    pub const BRAKE: usize = 11;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_few_uniquely_keyed_specs_with_defaults_in_range() {
        for kind in Kind::ALL {
            let specs = kind.specs();
            assert!(!specs.is_empty() && specs.len() <= PAD_PARAMS, "{kind:?}");
            for (i, spec) in specs.iter().enumerate() {
                assert!(specs[..i].iter().all(|s| s.key != spec.key && s.name != spec.name), "{kind:?}.{}", spec.key);
                assert!(spec.min < spec.max, "{kind:?}.{}", spec.key);
                assert!((spec.min..=spec.max).contains(&spec.default), "{kind:?}.{}", spec.key);
                assert_eq!(spec.sanitize(spec.default), spec.default, "{kind:?}.{}", spec.key);
                assert!(!spec.hint.is_empty() && spec.hint.len() < 110 && spec.hint.ends_with('.'), "{kind:?}.{}", spec.key);
                assert!(spec.key.chars().all(|c| c.is_ascii_lowercase() || c == '_'), "{kind:?}.{}", spec.key);
                if matches!(spec.shape, Shape::Log { .. } | Shape::LogPercent) {
                    assert!(spec.min > 0.0, "{kind:?}.{}", spec.key);
                }
                if let Shape::Choice(labels) = spec.shape {
                    assert_eq!((spec.min, spec.max), (0.0, (labels.len() - 1) as f32));
                }
                assert_eq!(kind.index_of(spec.key), Some(i));
            }
            assert_eq!(kind.index_of("nope"), None);
        }
    }

    #[test]
    fn kinds_round_trip_through_their_keys_and_are_in_chain_order() {
        for (i, kind) in Kind::ALL.into_iter().enumerate() {
            assert_eq!(kind.index(), i);
            assert_eq!(Kind::from_key(kind.key()), Some(kind));
            assert_eq!(kind.key(), kind.name().to_ascii_lowercase());
        }
        assert_eq!(Kind::from_key("Tape"), None);
        assert_eq!(Kind::from_key(""), None);
    }

    /// A spread of values for each spec, inside and outside its range.
    fn samples(spec: &Spec) -> Vec<f32> {
        let mut values: Vec<f32> = (0..=40).map(|i| spec.from_normalized(i as f32 / 40.0)).collect();
        values.extend([spec.min, spec.max, spec.default, spec.min - 1.0, spec.max * 2.0 + 1.0, 0.0, 0.37, f32::NAN]);
        values
    }

    #[test]
    fn values_round_trip_through_control_positions() {
        for kind in Kind::ALL {
            for spec in kind.specs() {
                for v in samples(spec) {
                    let v = spec.sanitize(v);
                    let back = spec.from_normalized(spec.to_normalized(v));
                    if spec.is_stepped() {
                        assert_eq!(back, v, "{kind:?}.{} {v}", spec.key);
                    } else {
                        assert!((back - v).abs() <= 1e-4 * v.abs().max(1.0), "{kind:?}.{} {v} -> {back}", spec.key);
                    }
                }
                for i in 0..=20 {
                    let n = i as f32 / 20.0;
                    let back = spec.to_normalized(spec.from_normalized(n));
                    if !spec.is_stepped() {
                        assert!((back - n).abs() < 1e-5, "{kind:?}.{} {n} -> {back}", spec.key);
                    }
                }
                assert_eq!(spec.to_normalized(spec.min), 0.0);
                assert_eq!(spec.to_normalized(spec.max), 1.0);
                assert_eq!(spec.from_normalized(f32::NAN), spec.min);
            }
        }
    }

    #[test]
    fn values_round_trip_through_their_text() {
        for kind in Kind::ALL {
            for spec in kind.specs() {
                for v in samples(spec) {
                    let v = spec.sanitize(v);
                    let text = spec.text(v);
                    let back = spec.parse(&text).unwrap_or_else(|| panic!("{kind:?}.{}: {text:?}", spec.key));
                    let tolerance = match spec.shape {
                        Shape::Linear { decimals, .. } | Shape::Log { decimals, .. } => 0.51 * 10f32.powi(-i32::from(decimals)),
                        Shape::Percent | Shape::LogPercent => 0.0051,
                        _ => 0.0,
                    };
                    assert!((back - v).abs() <= tolerance, "{kind:?}.{} {v} -> {text:?} -> {back}", spec.key);
                }
            }
        }
    }

    #[test]
    fn text_looks_right() {
        let spec = |kind: Kind, key: &str| kind.specs()[kind.index_of(key).unwrap()];
        let tone = spec(Kind::Tape, "tone");
        assert_eq!(tone.text(23.0), "Off");
        assert_eq!(tone.text(43.0), "G2");
        assert_eq!(tone.text(60.0), "C4");
        assert_eq!(tone.parse("off"), Some(23.0));
        assert_eq!(tone.parse("C#4"), Some(61.0));
        assert_eq!(tone.parse("db4"), Some(61.0));
        assert_eq!(tone.parse("bb3"), Some(58.0));
        assert_eq!(tone.parse("69"), Some(69.0));
        assert_eq!(tone.parse("c-1"), Some(23.0), "below the range: clamped to Off");
        assert_eq!(spec(Kind::Comb, "note").text(24.0), "C1");
        assert_eq!(spec(Kind::Tape, "rate").text(12.0), "1/16");
        assert_eq!(spec(Kind::Tape, "rate").parse("1/8D"), Some(7.0));
        assert_eq!(spec(Kind::Tape, "refresh").text(0.0), "Never");
        assert_eq!(spec(Kind::Tape, "speed").text(0.5), "50 %");
        assert_eq!(spec(Kind::Tape, "speed").parse("200"), Some(2.0));
        assert_eq!(spec(Kind::Tape, "climb").text(-3.0), "-3.0 st");
        assert_eq!(spec(Kind::Tape, "climb").text(0.6), "+0.6 st");
        assert_eq!(spec(Kind::Tape, "climb").text(-0.01), "0.0 st");
        assert_eq!(spec(Kind::Tape, "ramp").text(0.2), "+20 %");
        assert_eq!(spec(Kind::Tape, "reverse").text(1.0), "On");
        assert_eq!(spec(Kind::Tape, "shuffle").text(6.0), "6");
        assert_eq!(spec(Kind::Comb, "feedback").text(-0.5), "-0.50");
        assert_eq!(spec(Kind::Filter, "cutoff").text(12_000.0), "12000 Hz");
        assert_eq!(spec(Kind::Filter, "mode").text(3.0), "Notch");
        assert_eq!(spec(Kind::Crush, "rate").text(6.0), "6.0 x");
        assert_eq!(spec(Kind::Delay, "time").parse("garbage"), None);
        assert_eq!(spec(Kind::Delay, "level").parse("45 %"), Some(0.45));
    }

    #[test]
    fn the_division_and_refresh_labels_match_the_tables() {
        for (label, (want, _)) in DIVISION_LABELS.iter().zip(DIVISIONS) {
            assert_eq!(*label, want);
        }
        for (label, count) in REFRESH_LABELS.iter().zip(REFRESH) {
            assert_eq!(*label, if count == 0 { "Never".to_string() } else { count.to_string() });
        }
    }

    #[test]
    fn pads_are_built_and_read_by_key() {
        let pad = Pad::new(Kind::Ring);
        assert_eq!(pad.values[..4], [440.0, 0.0, 1.0, 0.0]);
        assert_eq!(pad.values[4..], [0.0; PAD_PARAMS - 4]);
        assert!(pad.chaos);
        let pad = pad.with("freq", 1e9).with("depth", f32::NAN).with("nope", 3.0);
        assert_eq!(pad.get("freq"), 8000.0);
        assert_eq!(pad.get("depth"), 1.0);
        assert_eq!(pad.get("nope"), 0.0);
        let mut wild = Pad::new(Kind::Gate);
        wild.values = [f32::NAN, -5.0, 0.5, 9.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
        let clean = wild.sanitized();
        assert_eq!(clean.values[..4], [12.0, 0.05, 0.5, 1.0]);
        assert_eq!(clean.values[4..], [0.0; PAD_PARAMS - 4]);
    }

    #[test]
    fn the_factory_bank_is_as_designed() {
        let bank = factory();
        let names: Vec<&str> = bank.iter().map(|(name, _)| *name).collect();
        for (i, name) in names.iter().enumerate() {
            assert!(!name.is_empty() && !names[..i].contains(name), "{name}");
        }
        for (name, pad) in &bank {
            assert_eq!(*pad, pad.sanitized(), "{name}");
            assert_eq!(pad.chaos, *name != "Tape stop", "{name}");
        }
        let kinds: Vec<Kind> = bank.iter().map(|(_, pad)| pad.kind).collect();
        assert!(kinds[..12].iter().all(|&k| k == Kind::Tape));
        assert_eq!(
            kinds[12..],
            [
                Kind::Pitch,
                Kind::Pitch,
                Kind::Crush,
                Kind::Crush,
                Kind::Ring,
                Kind::Comb,
                Kind::Comb,
                Kind::Filter,
                Kind::Filter,
                Kind::Drive,
                Kind::Gate,
                Kind::Delay
            ]
        );
        let div = |label: &str| division_value(label);
        let expected: &[(usize, &str, f32)] = &[
            (0, "rate", div("1/8")),
            (1, "rate", div("1/16")),
            (2, "rate", div("1/32")),
            (2, "decay", 0.03),
            (3, "rate", div("1/16")),
            (3, "ramp", 0.2),
            (3, "climb", 0.6),
            (3, "decay", 0.05),
            (4, "rate", div("1/8")),
            (4, "ramp", 0.3),
            (4, "decay", 0.15),
            (4, "gate", 0.6),
            (5, "rate", div("1/16")),
            (5, "refresh", 4.0),
            (5, "climb", -3.0),
            (6, "tone", 43.0),
            (7, "rate", div("1/2")),
            (7, "speed", 0.5),
            (7, "refresh", 1.0),
            (8, "rate", div("1/4")),
            (8, "reverse", 1.0),
            (8, "refresh", 1.0),
            (9, "rate", div("1/1")),
            (9, "brake", 1.0),
            (10, "rate", div("1/64")),
            (10, "scan", 0.5),
            (11, "rate", div("1/8")),
            (11, "refresh", 1.0),
            (11, "shuffle", 6.0),
            (12, "shift", -12.0),
            (13, "shift", -5.0),
            (13, "feedback", 0.7),
            (13, "grain", 90.0),
            (14, "bits", 5.0),
            (14, "rate", 6.0),
            (15, "bits", 16.0),
            (15, "rate", 24.0),
            (15, "jitter", 0.3),
            (16, "freq", 620.0),
            (17, "note", 50.0),
            (17, "feedback", 0.92),
            (17, "damp", 0.2),
            (18, "note", 84.0),
            (18, "feedback", 0.7),
            (18, "wobble", 0.6),
            (18, "wobble_rate", div("1/1")),
            (18, "mix", 0.5),
            (19, "mode", 0.0),
            (19, "cutoff", 12_000.0),
            (19, "sweep", -5.0),
            (19, "time", div("1/2")),
            // Nudged from the design (resonance 0.5, cutoff 300) after renders: the sweep
            // clipped a hot loop at 12 kHz, and the squelch was 15 dB down on drums.
            (19, "resonance", 0.35),
            (20, "mode", 1.0),
            (20, "cutoff", 150.0),
            (20, "sweep", 4.0),
            (20, "time", div("1/16")),
            (20, "loop", 1.0),
            (20, "resonance", 0.85),
            (21, "drive", 24.0),
            (21, "fold", 0.7),
            (22, "rate", div("1/16")),
            (23, "time", div("1/8D")),
            (23, "feedback", 0.6),
        ];
        for &(i, key, want) in expected {
            assert!(bank[i].1.kind.index_of(key).is_some(), "{} has no {key}", bank[i].0);
            assert_eq!(bank[i].1.get(key), want, "{}.{key}", bank[i].0);
        }
        assert_eq!(REFRESH[4], 4);
        assert_eq!(factory_bank()[5], bank[5].1);
    }

    #[test]
    fn the_tape_indices_name_the_right_specs() {
        let keys: Vec<&str> = TAPE.iter().map(|s| s.key).collect();
        let named = [
            (tape::RATE, "rate"),
            (tape::TONE, "tone"),
            (tape::SPEED, "speed"),
            (tape::REVERSE, "reverse"),
            (tape::REFRESH, "refresh"),
            (tape::SHUFFLE, "shuffle"),
            (tape::GATE, "gate"),
            (tape::DECAY, "decay"),
            (tape::CLIMB, "climb"),
            (tape::RAMP, "ramp"),
            (tape::SCAN, "scan"),
            (tape::BRAKE, "brake"),
        ];
        for (i, key) in named {
            assert_eq!(keys[i], key);
        }
    }
}
