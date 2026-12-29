//! Parameter descriptions for generic editors and name-keyed saved state.
//!
//! A [`Spec`] says what one parameter of a sound is called, its range and default, and how a
//! control shows and moves through it ([`Shape`]). Engines describe their sound parameters with
//! tables of these; editors draw one control per spec and saved state stores values by key.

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

/// The same as trackers write it, and Hum: C-5 = 60, an octave number more than in [`note_name`].
///
/// ```
/// use dsp_kit::spec::tracker_name;
/// assert_eq!((tracker_name(31), tracker_name(61)), ("G-2".into(), "C#5".into()));
/// ```
pub fn tracker_name(key: u8) -> String {
    const NAMES: [&str; 12] = ["C-", "C#", "D-", "D#", "E-", "F-", "F#", "G-", "G#", "A-", "A#", "B-"];
    format!("{}{}", NAMES[usize::from(key % 12)], key / 12)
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
