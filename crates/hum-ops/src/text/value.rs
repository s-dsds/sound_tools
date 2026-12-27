//! The value of a parameter in its own words: `800Hz`, `35%`, `Saw`.
//!
//! A plugin tells its words for a value, but cannot be asked for the value of some words. So they are searched for:
//! among the steps of a parameter that has steps, else along its range. Words are rounded; where they do not lead back
//! to the very same value it stands behind them: `812Hz@811.73`. If somebody changes the words and leaves the number
//! as it was, the words count.

use super::find::target_name;
use super::names::{in_quotes, list, loose, short};
use super::units::{number, parse_number, shortest, split_exact};
use hum_link::Link;
use hum_song::{MachineKind, Param, ParamTarget, Song, MASTER_TEMPO};

/// Whoever knows a plugin's words for its values.
pub trait Voice {
    fn say(&mut self, target: ParamTarget, plain: f64) -> Option<String>;
}

impl Voice for &mut dyn Link {
    fn say(&mut self, target: ParamTarget, plain: f64) -> Option<String> {
        self.param_text(target, plain)
    }
}

/// Nobody to ask: numbers stay numbers.
#[cfg(test)]
pub struct Silent;

#[cfg(test)]
impl Voice for Silent {
    fn say(&mut self, _: ParamTarget, _: f64) -> Option<String> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Unit<'a> {
    None,
    Percent,
    Hertz,
    Seconds,
    Decibels,
    Semitones,
    Other(&'a str),
}

/// A number with its unit. `value` is in the unit's base (Hz, s), `step` what the last digit is worth.
#[derive(Clone, Copy, Debug)]
struct Quantity<'a> {
    number: f64,
    value: f64,
    step: f64,
    unit: Unit<'a>,
}

fn quantity(text: &str) -> Option<Quantity<'_>> {
    let text = text.trim();
    let end = text.char_indices().find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || c == '\u{2212}' || (i == 0 && matches!(c, '-' | '+'))));
    let (digits, unit) = text.split_at(end.map_or(text.len(), |(at, _)| at));
    let unit = unit.trim();
    let (number, decimals, unit) = match parse_number(digits) {
        Some(number) => (number, digits.split_once('.').map_or(0, |(_, behind)| behind.len()), unit),
        None if matches!(digits, "-" | "") && unit.to_lowercase().starts_with("inf") => (f64::NEG_INFINITY, 0, unit[3..].trim()),
        None => return None,
    };
    let (unit, factor) = match unit.to_lowercase().as_str() {
        "" => (Unit::None, 1.0),
        "%" => (Unit::Percent, 1.0),
        "hz" => (Unit::Hertz, 1.0),
        "khz" | "k" => (Unit::Hertz, 1000.0),
        "s" | "sec" => (Unit::Seconds, 1.0),
        "ms" => (Unit::Seconds, 0.001),
        "us" | "\u{b5}s" => (Unit::Seconds, 1e-6),
        "db" => (Unit::Decibels, 1.0),
        "st" | "semitones" | "semitone" => (Unit::Semitones, 1.0),
        "ct" | "cent" | "cents" => (Unit::Semitones, 0.01),
        // "1/8" is no number with a unit.
        other if other.starts_with(['/', '#']) => return None,
        _ => (Unit::Other(unit), 1.0),
    };
    let step = factor * 0.1f64.powi(decimals as i32);
    Some(Quantity { number, value: number * factor, step, unit })
}

fn same_unit(a: Unit, b: Unit) -> bool {
    match (a, b) {
        // "2.2 : 1" is "2.2:1".
        (Unit::Other(a), Unit::Other(b)) => {
            let letters = |text: &str| text.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_ascii_lowercase()).collect::<String>();
            letters(a) == letters(b)
        }
        (a, b) => a == b,
    }
}

/// How many places of a range are looked at to learn how its words go.
const LOOKS: usize = 64;
/// More steps than this are not gone through one by one.
const STEPS: f64 = 4096.0;

/// One parameter and who speaks for it.
pub struct Scale<'a> {
    name: String,
    param: &'a Param,
    target: ParamTarget,
    kind: &'a MachineKind,
    voice: &'a mut dyn Voice,
}

impl<'a> Scale<'a> {
    pub fn new(song: &'a Song, voice: &'a mut dyn Voice, target: ParamTarget) -> Result<Self, String> {
        let param = song.target(target)?;
        let machine = song.machine(target.machine).ok_or("the machine is gone")?;
        Ok(Self { name: target_name(song, target), param, target, kind: &machine.kind, voice })
    }

    /// The words for a value, as the plugin writes them.
    pub fn show(&mut self, plain: f64) -> String {
        let own = match self.kind {
            MachineKind::Master if self.target.param == MASTER_TEMPO => Some(format!("{} BPM", number(plain, 3))),
            MachineKind::Master if plain <= 0.0 => Some("-inf dB".to_owned()),
            MachineKind::Master => Some(format!("{} dB", number(20.0 * plain.log10(), 1))),
            MachineKind::Macro => Some(format!("{} %", number(self.param.normalized(plain) * 100.0, 1))),
            _ => self.voice.say(self.target, plain).map(|words| words.trim().to_owned()).filter(|words| !words.is_empty()),
        };
        own.unwrap_or_else(|| number(plain, 4))
    }

    /// The words without the blank before the unit, so that they are one word where they can be.
    fn tight(&mut self, plain: f64) -> String {
        let words = self.show(plain);
        match quantity(&words) {
            Some(_) => words.chars().filter(|c| !c.is_whitespace()).collect(),
            None => words,
        }
    }

    fn width(&self) -> f64 {
        self.param.max - self.param.min
    }

    /// 0 at the minimum, 1 at the maximum.
    pub fn share(&self, plain: f64) -> f64 {
        self.param.normalized(plain)
    }

    fn plain(&self, share: f64) -> f64 {
        self.param.min + share * self.width()
    }

    /// `-6 dB to 12 dB`
    pub fn range(&mut self) -> String {
        format!("{} to {}", self.show(self.param.min), self.show(self.param.max))
    }

    fn refusal(&mut self, text: &str) -> String {
        let (name, range, now) = (self.name.clone(), self.range(), self.show(self.param.value));
        format!("\"{}\" is not a value of {name}, which goes from {range} (now {now}).", short(text, 40))
    }

    /// The value that some words mean.
    pub fn read(&mut self, text: &str) -> Result<f64, String> {
        let text = text.trim();
        if let Some((words, exact)) = split_exact(text) {
            let fits = exact >= self.param.min && exact <= self.param.max;
            if fits && (words.is_empty() || loose(words) == loose(&self.show(exact))) {
                return Ok(exact);
            }
            if !words.is_empty() {
                return self.read(words);
            }
        }
        let plain = match self.steps() {
            Some(steps) => self.read_step(text, &steps)?,
            None => self.read_along(text)?,
        };
        Ok(plain.clamp(self.param.min, self.param.max))
    }

    /// What there is to say if the number that was wanted is none that the parameter has: `600Hz is between steps, took
    /// 1 kHz`.
    pub fn snapped(&mut self, text: &str, plain: f64) -> Option<String> {
        let text = split_exact(text).map_or(text, |(words, _)| words).trim();
        let words = self.show(plain);
        let (wanted, took) = (quantity(text)?, quantity(&words)?);
        if !same_unit(wanted.unit, took.unit) || [wanted.value, wanted.number].contains(&plain) {
            return None;
        }
        // Many plugins show a few places on a range that calls itself smooth. Where there are more, the words are only
        // rounded, and it is what was wanted.
        let mut shown: Vec<String> = (0..=LOOKS).map(|look| self.show(self.plain(look as f64 / LOOKS as f64))).collect();
        shown.dedup();
        let rounding = if shown.len() > LOOKS / 2 { took.step } else { 0.0 };
        let near = wanted.step.max(rounding).max(wanted.value.abs() * 0.01);
        ((wanted.value - took.value).abs() > near * 1.001).then(|| format!("{} is between steps, took {words}", short(text, 40)))
    }

    fn word(&mut self, text: &str) -> Option<f64> {
        match text.to_lowercase().as_str() {
            "default" => Some(self.param.default),
            "min" | "minimum" => Some(self.param.min),
            "max" | "maximum" => Some(self.param.max),
            _ => None,
        }
    }

    fn steps(&self) -> Option<Vec<f64>> {
        let is_countable = self.param.stepped && self.width() <= STEPS;
        is_countable.then(|| (0..=self.width().round() as u32).map(|step| self.param.min + f64::from(step)).collect())
    }

    fn read_step(&mut self, text: &str, steps: &[f64]) -> Result<f64, String> {
        let shown: Vec<String> = steps.iter().map(|&plain| self.show(plain)).collect();
        let is_same = |shown: &&String| shown.eq_ignore_ascii_case(text);
        let wanted = loose(text);
        let switch = match wanted.as_str() {
            "on" | "yes" | "true" | "1" => Some("on"),
            "off" | "no" | "false" | "0" => Some("off"),
            _ => None,
        };
        let only = |like: &dyn Fn(&String) -> bool| {
            let mut found = shown.iter().enumerate().filter(|(_, shown)| like(shown));
            found.next().filter(|_| found.next().is_none()).map(|(index, _)| index)
        };
        let number_of = |text: &str| quantity(text).filter(|q| matches!(q.unit, Unit::None)).map(|q| q.number);
        let given = quantity(text);
        let found = shown.iter().position(|shown| is_same(&shown));
        let found = found.or_else(|| only(&|shown| switch.is_some_and(|switch| shown.eq_ignore_ascii_case(switch))));
        // "2 st" is "+2 st", and 3 is "3".
        let found = found.or_else(|| {
            let given = given?;
            shown.iter().position(|shown| {
                quantity(shown).is_some_and(|q| q.value == given.value && (same_unit(q.unit, given.unit) || given.unit == Unit::None))
            })
        });
        let found = found.or_else(|| only(&|shown| !wanted.is_empty() && loose(shown) == wanted));
        let found = found.or_else(|| only(&|shown| !wanted.is_empty() && number_of(text).is_none() && loose(shown).starts_with(&wanted)));
        if let Some(index) = found {
            return Ok(steps[index]);
        }
        if let Some(plain) = self.word(text) {
            return Ok(plain);
        }
        // A bare number among names is the number of the step.
        let has_numbers = shown.iter().any(|shown| quantity(shown).is_some());
        if let Some(plain) = number_of(text).filter(|plain| !has_numbers && steps.contains(plain)) {
            return Ok(plain);
        }
        let mut different = shown;
        different.dedup();
        match different.len() {
            1..=40 => {
                let choices: Vec<_> = different.iter().map(|shown| if shown.contains(' ') { in_quotes(shown) } else { shown.clone() }).collect();
                Err(format!("\"{}\" is not a value of {}. It can be {}.", short(text, 40), self.name, list(&choices)))
            }
            _ => Err(self.refusal(text)),
        }
    }

    fn read_along(&mut self, text: &str) -> Result<f64, String> {
        let looks: Vec<f64> = (0..=LOOKS).map(|look| self.plain(look as f64 / LOOKS as f64)).collect();
        let shown: Vec<String> = looks.iter().map(|&plain| self.show(plain)).collect();
        if let Some(index) = shown.iter().position(|shown| loose(shown) == loose(text) && shown.contains('-') == text.contains('-')) {
            // Words that are no number may stand for a stretch of the range; any of it will do.
            if quantity(text).is_none() {
                return Ok(looks[index]);
            }
        }
        if let Some(plain) = self.word(text) {
            return Ok(plain);
        }
        let Some(given) = quantity(text) else { return Err(self.refusal(text)) };
        let quantities: Vec<_> = shown.iter().map(|shown| quantity(shown)).collect();
        let is_shown_in = |unit: Unit| quantities.iter().flatten().any(|q| same_unit(q.unit, unit));
        if given.unit == Unit::None {
            let (min, max) = (self.param.min, self.param.max);
            let in_range = (min..=max).contains(&given.number);
            // A share may be written as 0.4 or as 40: only numbers up to 1, or broken ones, can be the first.
            if is_shown_in(Unit::Percent) && max <= 10.0 && in_range && (given.number.abs() <= 1.0 || given.number.fract() != 0.0) {
                return Ok(given.number);
            }
            if in_range && quantity(&self.show(given.number)).is_some_and(|q| (q.number - given.number).abs() <= q.step.min(1.0)) {
                return Ok(given.number);
            }
            let units: Vec<Unit> = quantities.iter().flatten().map(|q| q.unit).collect();
            let found = units.first().and_then(|&unit| self.search(Quantity { unit, ..given }, &looks));
            return found.or(Some(given.number).filter(|_| in_range)).ok_or_else(|| self.refusal(text));
        }
        if !is_shown_in(given.unit) {
            // A share of the range for a parameter that is not itself a share.
            if given.unit == Unit::Percent && (0.0..=100.0).contains(&given.number) {
                return Ok(self.plain(given.number / 100.0));
            }
            return Err(self.refusal(text));
        }
        self.search(given, &looks).ok_or_else(|| self.refusal(text))
    }

    /// What is shown for a value, in the base of the unit; nothing if it is shown in another one.
    fn shown_as(&mut self, plain: f64, unit: Unit) -> Option<(f64, f64)> {
        let words = self.show(plain);
        quantity(&words).filter(|q| same_unit(q.unit, unit)).map(|q| (q.value, q.step))
    }

    /// The value whose words are nearest to what is wanted.
    fn search(&mut self, wanted: Quantity, looks: &[f64]) -> Option<f64> {
        let (goal, unit) = (wanted.value, wanted.unit);
        let near = |shown: f64, step: f64| shown == goal || (shown - goal).abs() <= step.max(goal.abs() * 1e-9) * 0.501;
        // Most often the number itself is the value, or a hundredth or thousandth of it. 0 dB is most often the default.
        let ends = [self.param.default, self.param.max, self.param.min];
        for plain in [goal, goal / 100.0, goal / 1000.0, goal * 1000.0, wanted.number].into_iter().chain(ends) {
            let in_range = plain >= self.param.min && plain <= self.param.max;
            if in_range && self.shown_as(plain, unit).is_some_and(|(shown, step)| near(shown, step)) {
                return Some(plain);
            }
        }
        let shown: Vec<_> = looks.iter().map(|&plain| self.shown_as(plain, unit).map(|(shown, _)| (plain, shown))).collect();
        let shown: Vec<(f64, f64)> = shown.into_iter().flatten().collect();
        let (mut low, mut high) = shown.windows(2).map(|pair| (pair[0], pair[1])).find(|(a, b)| {
            (a.1 <= goal && goal <= b.1) || (b.1 <= goal && goal <= a.1)
        })?;
        for _ in 0..60 {
            let middle = (low.0 + high.0) / 2.0;
            let Some((shown, _)) = self.shown_as(middle, unit) else { break };
            if shown == goal {
                return Some(self.middle_of(middle, goal, unit, (low.0, high.0)));
            }
            let is_low_side = (shown < goal) == (low.1 < goal || high.1 > goal);
            if is_low_side {
                low = (middle, shown);
            } else {
                high = (middle, shown);
            }
        }
        Some(if (low.1 - goal).abs() <= (high.1 - goal).abs() { low.0 } else { high.0 })
    }

    /// Words are rounded, so a stretch of the range has the same. Its middle, as a number without needless digits.
    fn middle_of(&mut self, inside: f64, goal: f64, unit: Unit, around: (f64, f64)) -> f64 {
        let mut edge = |mut outside: f64| {
            let mut inside = inside;
            for _ in 0..40 {
                let middle = (inside + outside) / 2.0;
                if self.shown_as(middle, unit).is_some_and(|(shown, _)| shown == goal) {
                    inside = middle;
                } else {
                    outside = middle;
                }
            }
            inside
        };
        let (a, b) = (edge(around.0), edge(around.1));
        shortest((a + b) / 2.0, |number| number > a.min(b) && number < a.max(b))
    }

    /// Words for a value that read back as exactly this value, as one word of a line.
    pub fn exact(&mut self, plain: f64) -> String {
        let is_it = |read: f64| (read - plain).abs() <= 1e-9 * plain.abs().max(1e-3);
        self.with_number(plain, plain, &|read, _| is_it(read))
    }

    /// The same for a place between the minimum and the maximum, 0 to 1, as curves and cables keep it.
    pub fn exact_share(&mut self, share: f32) -> String {
        let plain = self.plain(share.into());
        self.with_number(plain, plain, &|read, scale| scale.share_exactly(read) == share)
    }

    fn share_exactly(&self, plain: f64) -> f32 {
        if self.width() > 0.0 { ((plain - self.param.min) / self.width()) as f32 } else { 0.0 }
    }

    fn with_number(&mut self, shown: f64, plain: f64, is_it: &dyn Fn(f64, &Self) -> bool) -> String {
        let words = self.tight(shown);
        let reads_back = self.read(&words).is_ok_and(|read| is_it(read, self));
        // A shorter number may be rounded to other words, and would then not count.
        let same_words: Vec<f64> = (0..17).filter_map(|digits| format!("{plain:.digits$e}").parse().ok()).collect();
        let exact = same_words.into_iter().find(|&number| is_it(number, self) && self.tight(number) == words).unwrap_or(plain);
        let words = if words.contains(|c: char| c.is_whitespace() || "\"=;|,~*@()[]".contains(c)) { in_quotes(&words) } else { words };
        if reads_back {
            return words;
        }
        format!("{words}@{exact}")
    }

    /// From words to a place between the minimum and the maximum.
    pub fn read_share(&mut self, text: &str) -> Result<f32, String> {
        let plain = self.read(text)?;
        Ok(self.share_exactly(plain).clamp(0.0, 1.0))
    }

    /// The words for a value of a pattern (0 to FFFF) if they say exactly the same.
    pub fn cell_words(&mut self, value: u16) -> Option<String> {
        let words = self.tight(self.plain(f64::from(value) / 65535.0));
        (self.read_cell(&words) == Ok(value) && !words.contains(['|', ';', '"', '~'])).then_some(words)
    }

    pub fn read_cell(&mut self, text: &str) -> Result<u16, String> {
        let plain = self.read(text)?;
        Ok((self.share(plain) * 65535.0).round() as u16)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use hum_song::Builder;

    /// A plugin with a word for everything, as ours have them.
    pub struct Words;

    impl Voice for Words {
        fn say(&mut self, target: ParamTarget, plain: f64) -> Option<String> {
            Some(match target.param {
                0 if plain >= 1000.0 => format!("{:.1} kHz", plain / 1000.0),
                0 => format!("{plain:.0} Hz"),
                1 => format!("{:.0} %", plain * 100.0),
                2 if plain <= -60.0 => "-inf dB".to_owned(),
                2 => format!("{plain:.1} dB"),
                3 => ["Low Pass", "High Pass", "Band", "Off"][plain as usize % 4].to_owned(),
                4 => (if plain >= 0.5 { "On" } else { "Off" }).to_owned(),
                5 if plain < 0.1 => "Off".to_owned(),
                5 => format!("{:.0} ms", 10.0 * 200f64.powf(plain)),
                6 => format!("{:.0}", plain + 1.0),
                7 => return None,
                _ => format!("{plain:+.0} st"),
            })
        }
    }

    /// A machine that [`Words`] speaks for.
    pub fn song() -> Song {
        let mut b = Builder::new("Words", 120.0);
        let names = ["Cutoff", "Mix", "Level", "Mode", "Sync", "Time", "Slot", "Bare", "Tune"];
        let ranges = [(20.0, 20_000.0), (0.0, 1.0), (-60.0, 12.0), (0.0, 3.0), (0.0, 1.0), (0.0, 1.0), (0.0, 7.0), (0.0, 5.0), (-24.0, 24.0)];
        let synth = b.synth("Synth", &names);
        for (param, (min, max)) in b.song.machine_mut(synth).unwrap().params.iter_mut().zip(ranges) {
            (param.min, param.max, param.default, param.value) = (min, max, min, min);
            param.stepped = [3, 4, 6, 8].contains(&param.id);
        }
        b.song
    }

    fn read(param: u32, text: &str) -> Result<f64, String> {
        let song = song();
        let target = ParamTarget { machine: song.machines[1].id, param };
        let plain = Scale::new(&song, &mut Words, target).unwrap().read(text);
        plain
    }

    #[test]
    fn a_value_is_found_by_its_words() {
        for (param, text, plain) in [
            (0, "800 Hz", 800.0),
            (0, "800hz", 800.0),
            (0, "800", 800.0),
            (0, "2.5kHz", 2500.0),
            (0, "20.0 kHz", 20_000.0),
            (1, "35%", 0.35),
            (1, "35", 0.35),
            (1, "0.35", 0.35),
            (1, "1", 1.0),
            (1, "1%", 0.01),
            (2, "-6dB", -6.0),
            (2, "-6", -6.0),
            (2, "-inf dB", -60.0),
            (3, "high pass", 1.0),
            (3, "HighPass", 1.0),
            (3, "band", 2.0),
            (3, "low", 0.0),
            (3, "2", 2.0),
            (4, "on", 1.0),
            (4, "true", 1.0),
            (4, "0", 0.0),
            (5, "off", 0.0),
            (6, "3", 2.0),
            (7, "2.25", 2.25),
            (8, "7 st", 7.0),
            (8, "-7", -7.0),
            (0, "max", 20_000.0),
            (2, "default", -60.0),
        ] {
            assert_eq!(read(param, text), Ok(plain), "parameter {param}: {text}");
        }
    }

    #[test]
    fn a_value_on_a_curved_scale_is_searched_for() {
        let plain = read(5, "250 ms").unwrap();
        assert_eq!(format!("{:.0}", 10.0 * 200f64.powf(plain)), "250");
        assert_eq!(read(5, "0.25 s"), Ok(plain));
        assert!(plain.to_string().len() < 8, "a number without needless digits: {plain}");
    }

    /// A frequency with a few places, a ratio, and a level.
    struct Steps;

    impl Voice for Steps {
        fn say(&mut self, target: ParamTarget, plain: f64) -> Option<String> {
            Some(match target.param {
                0 => ["500 Hz", "1 kHz", "2 kHz"][(plain * 2.0).round() as usize].to_owned(),
                1 => format!("{:.1} : 1", 1.0 + 19.0 * plain),
                _ => format!("{plain:.2} dB"),
            })
        }
    }

    #[test]
    fn a_number_between_two_steps_says_what_it_became_and_a_ratio_is_read_as_it_is_shown() {
        let mut b = Builder::new("Steps", 120.0);
        let machine = b.synth("Strip", &["Freq", "Ratio", "Level"]);
        let read = |param: u32, text: &str| {
            let mut voice = Steps;
            let mut scale = Scale::new(&b.song, &mut voice, ParamTarget { machine, param }).unwrap();
            let plain = scale.read(text).unwrap();
            (scale.show(plain), scale.snapped(text, plain))
        };
        assert_eq!(read(0, "800Hz"), ("1 kHz".into(), Some("800Hz is between steps, took 1 kHz".into())));
        assert_eq!((read(0, "1 kHz").1, read(0, "1000Hz").1, read(0, "2k").1), (None, None, None));
        for text in ["2.2:1", "2.2 : 1", "2.2"] {
            assert_eq!(read(1, text), ("2.2 : 1".into(), None), "{text}");
        }
        assert_eq!((read(1, "2.25:1").1, read(2, "0.333dB").1, read(2, "50%").1), (None, None, None));
    }

    #[test]
    fn a_share_of_a_range_that_is_not_shown_in_percent_goes_from_its_end_to_its_end() {
        assert_eq!(read(2, "50%"), Ok(-24.0));
    }

    #[test]
    fn a_value_that_is_none_is_refused_with_the_range_or_the_choices() {
        let wrong = read(0, "30 kHz").unwrap_err();
        assert!(wrong.contains("Synth.Cutoff") && wrong.contains("20 Hz to 20.0 kHz"), "{wrong}");
        let wrong = read(3, "Notch").unwrap_err();
        assert!(wrong.contains("\"Low Pass\", \"High Pass\", Band and Off"), "{wrong}");
        for text in ["", "@", "Hz", "-", "800 dB", "1e400", "NaN", "∞", "--5", "é"] {
            assert!(read(0, text).is_err(), "{text}");
        }
    }

    #[test]
    fn words_that_are_rounded_get_the_exact_value_behind_them_and_read_back_as_it() {
        let song = song();
        let id = song.machines[1].id;
        for param in 0..9 {
            let target = ParamTarget { machine: id, param };
            let mut words = Words;
            let mut scale = Scale::new(&song, &mut words, target).unwrap();
            for share in [0.0, 0.1234, 0.25, 1.0 / 3.0, 0.5, 0.777_77, 1.0] {
                let plain = scale.param.plain(share);
                let text = scale.exact(plain);
                assert!((scale.read(&text).unwrap() - plain).abs() < 1e-6, "{param} {text}");
                let text = scale.exact_share(share as f32);
                let back = scale.read(&text).unwrap();
                assert_eq!(scale.share_exactly(back), share as f32, "{param} {text}");
            }
        }
        let mut words = Words;
        let mut scale = Scale::new(&song, &mut words, ParamTarget { machine: id, param: 1 }).unwrap();
        assert_eq!((scale.exact(0.35), scale.exact(0.3512)), ("35%".into(), "35%@0.3512".into()));
        assert_eq!(scale.read("40%@0.3512"), Ok(0.4), "the words were changed");
    }

    #[test]
    fn hums_own_machines_have_words_too() {
        let mut b = Builder::new("Own", 170.0);
        let knobs = b.song.add_machine("Heat", MachineKind::Macro, (0, 0)).unwrap();
        let read = |machine, param, text: &str| Scale::new(&b.song, &mut Silent, ParamTarget { machine, param }).unwrap().read(text);
        let master = b.song.master_id();
        assert_eq!(read(master, MASTER_TEMPO, "174"), Ok(174.0));
        assert_eq!(read(master, MASTER_TEMPO, "172.5 bpm"), Ok(172.5));
        assert_eq!(read(knobs, 0, "75%"), Ok(0.75));
        assert_eq!(read(knobs, 0, "0.75"), Ok(0.75));
        let half = read(master, 0, "-6 dB").unwrap();
        assert!((half - 0.501).abs() < 0.003, "{half}");
        assert_eq!(read(master, 0, "0.8"), Ok(0.8));
    }

    #[test]
    fn a_value_of_a_pattern_shows_its_words_only_if_they_say_the_same() {
        let song = song();
        let mut words = Words;
        let mut scale = Scale::new(&song, &mut words, ParamTarget { machine: song.machines[1].id, param: 1 }).unwrap();
        let cell = scale.read_cell("35%").unwrap();
        assert_eq!(scale.cell_words(cell).as_deref(), Some("35%"));
        assert_eq!(scale.cell_words(0x8080), None, "that is 50.2 %");
    }
}
