//! A static table of parameters with lock-free values.
//!
//! Values are stored "plain" (in the unit the DSP uses) and can be read from any thread.

use clack_extensions::params::{ParamDisplayWriter, ParamInfo, ParamInfoFlags, ParamInfoWriter};
use clack_plugin::events::event_types::ParamValueEvent;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::UnknownEvent;
use clack_plugin::utils::{ClapId, Cookie};
use dsp_kit::spec::{Shape, Spec};
use std::collections::BTreeMap;
use std::ffi::CStr;
use std::sync::atomic::{AtomicU64, Ordering};

/// How a value is shown and typed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    /// A bare number with this many decimals.
    Number { decimals: u8 },
    /// Plain 1.0 is shown as "100 %".
    Percent,
    /// Plain value is already in decibels; the minimum is shown as "-inf".
    Decibels,
    /// "On" / "Off"; plain is 0 or 1.
    Toggle,
    /// Whole numbers shown starting at 1 (plain 0 is "1").
    Slot,
    /// Whole numbers shown as they are.
    Whole,
    Suffix { decimals: u8, suffix: &'static str },
    /// One of a fixed list of named choices; plain is the index into `labels`.
    Choice { labels: &'static [&'static str] },
    /// Shown, typed and rounded exactly as this description says ([`Spec::text`]). With
    /// `silent_min` the minimum is shown as "-inf dB" instead (a volume all the way down).
    Spec { spec: &'static Spec, silent_min: bool },
}

/// How a 0..=1 control position maps onto the plain range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scale {
    Linear,
    /// Equal ratios per step; needs `min > 0`.
    Log,
}

#[derive(Clone, Copy, Debug)]
pub struct ParamDef {
    /// Stable CLAP id. Never reuse or renumber once released.
    pub id: u32,
    /// Stable key used in saved state.
    pub key: &'static str,
    pub name: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub unit: Unit,
    pub scale: Scale,
}

impl ParamDef {
    pub const fn is_stepped(&self) -> bool {
        match self.unit {
            Unit::Toggle | Unit::Slot | Unit::Whole | Unit::Choice { .. } => true,
            Unit::Spec { spec, .. } => matches!(spec.shape, Shape::Toggle | Shape::Choice(_) | Shape::Steps | Shape::Key { .. }),
            _ => false,
        }
    }

    /// Clamps to the range and rounds stepped parameters. Non-finite input gives the default.
    pub fn sanitize(&self, value: f64) -> f64 {
        if !value.is_finite() {
            return self.default;
        }
        let v = value.clamp(self.min, self.max);
        if self.is_stepped() {
            v.round()
        } else {
            v
        }
    }

    /// Control position (0..=1) for a plain value.
    pub fn to_normalized(&self, plain: f64) -> f64 {
        let v = self.sanitize(plain);
        let n = match self.scale {
            Scale::Linear => (v - self.min) / (self.max - self.min),
            Scale::Log => (v / self.min).ln() / (self.max / self.min).ln(),
        };
        if n.is_finite() {
            n.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Plain value for a control position (0..=1).
    pub fn from_normalized(&self, normalized: f64) -> f64 {
        let n = if normalized.is_finite() { normalized.clamp(0.0, 1.0) } else { 0.0 };
        self.sanitize(match self.scale {
            Scale::Linear => self.min + (self.max - self.min) * n,
            Scale::Log => self.min * (self.max / self.min).powf(n),
        })
    }

    pub fn format(&self, plain: f64, out: &mut impl std::fmt::Write) -> std::fmt::Result {
        let v = self.sanitize(plain);
        match self.unit {
            Unit::Number { decimals } => write!(out, "{:.*}", usize::from(decimals), v),
            Unit::Percent => write!(out, "{:.0} %", v * 100.0),
            Unit::Decibels if v <= self.min => out.write_str("-inf dB"),
            Unit::Decibels => write!(out, "{v:.1} dB"),
            Unit::Toggle => out.write_str(if v >= 0.5 { "On" } else { "Off" }),
            Unit::Slot => write!(out, "{:.0}", v + 1.0),
            Unit::Whole => write!(out, "{v:.0}"),
            Unit::Suffix { decimals, suffix } => write!(out, "{:.*} {}", usize::from(decimals), v, suffix),
            Unit::Choice { labels } => out.write_str(labels.get(v as usize).copied().unwrap_or("?")),
            Unit::Spec { silent_min: true, .. } if v <= self.min => out.write_str("-inf dB"),
            Unit::Spec { spec, .. } => out.write_str(&spec.text(v as f32)),
        }
    }

    pub fn text(&self, plain: f64) -> String {
        let mut s = String::new();
        let _ = self.format(plain, &mut s);
        s
    }

    /// Parses what a user typed. Accepts the formatted form with or without its unit.
    pub fn parse(&self, text: &str) -> Option<f64> {
        let t = text.trim().to_ascii_lowercase();
        if let Unit::Toggle = self.unit {
            match t.as_str() {
                "on" | "yes" | "true" | "1" => return Some(1.0),
                "off" | "no" | "false" | "0" => return Some(0.0),
                _ => return None,
            }
        }
        if let Unit::Choice { labels } = self.unit {
            // The label itself, or failing that its position in the list.
            if let Some(i) = labels.iter().position(|l| l.eq_ignore_ascii_case(&t)) {
                return Some(self.sanitize(i as f64));
            }
        }
        if matches!(self.unit, Unit::Decibels | Unit::Spec { silent_min: true, .. }) && t.starts_with("-inf") {
            return Some(self.min);
        }
        if let Unit::Spec { spec, .. } = self.unit {
            return spec.parse(text).map(|v| self.sanitize(f64::from(v)));
        }
        let end = t
            .char_indices()
            .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || ((c == '-' || c == '+') && i == 0)))
            .map_or(t.len(), |(i, _)| i);
        let number: f64 = t[..end].parse().ok()?;
        let plain = match self.unit {
            Unit::Percent => number / 100.0,
            Unit::Slot => number - 1.0,
            _ => number,
        };
        plain.is_finite().then(|| self.sanitize(plain))
    }
}

/// The values of a parameter table. Indices are positions in the table, not CLAP ids.
pub struct Params {
    defs: &'static [ParamDef],
    /// Where the host files each parameter ("Effects/Delay"); shorter than `defs`: the rest have
    /// none.
    modules: &'static [&'static str],
    values: Box<[AtomicU64]>,
}

impl Params {
    pub fn new(defs: &'static [ParamDef]) -> Self {
        Self::with_modules(defs, &[])
    }

    /// A table whose parameters the host may show in groups: `modules[i]` is the path of
    /// parameter `i`, with "/" between levels.
    pub fn with_modules(defs: &'static [ParamDef], modules: &'static [&'static str]) -> Self {
        Self { defs, modules, values: defs.iter().map(|d| AtomicU64::new(d.default.to_bits())).collect() }
    }

    pub fn defs(&self) -> &'static [ParamDef] {
        self.defs
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }

    pub fn def(&self, index: usize) -> &'static ParamDef {
        &self.defs[index]
    }

    pub fn index_of_id(&self, id: u32) -> Option<usize> {
        self.defs.iter().position(|d| d.id == id)
    }

    pub fn index_of_key(&self, key: &str) -> Option<usize> {
        self.defs.iter().position(|d| d.key == key)
    }

    pub fn get(&self, index: usize) -> f64 {
        f64::from_bits(self.values[index].load(Ordering::Relaxed))
    }

    pub fn set(&self, index: usize, plain: f64) {
        self.values[index].store(self.defs[index].sanitize(plain).to_bits(), Ordering::Relaxed);
    }

    pub fn normalized(&self, index: usize) -> f64 {
        self.defs[index].to_normalized(self.get(index))
    }

    pub fn set_normalized(&self, index: usize, normalized: f64) {
        self.set(index, self.defs[index].from_normalized(normalized));
    }

    pub fn reset(&self) {
        for (i, d) in self.defs.iter().enumerate() {
            self.set(i, d.default);
        }
    }

    /// Takes every value from a saved state: the saved one where the state has the parameter's
    /// key, the default where it does not. Each parameter is written once, so the audio thread
    /// never sees a default that was only a step on the way.
    pub fn load(&self, values: &BTreeMap<String, f64>) {
        for (i, d) in self.defs.iter().enumerate() {
            self.set(i, values.get(d.key).copied().unwrap_or(d.default));
        }
    }

    // ---- CLAP glue ----------------------------------------------------------------------------

    pub fn write_info(&self, index: u32, writer: &mut ParamInfoWriter) {
        let Some(def) = self.defs.get(index as usize) else { return };
        let mut flags = ParamInfoFlags::IS_AUTOMATABLE;
        if def.is_stepped() {
            flags |= ParamInfoFlags::IS_STEPPED;
        }
        writer.set(&ParamInfo {
            id: ClapId::new(def.id),
            flags,
            cookie: Cookie::empty(),
            name: def.name.as_bytes(),
            module: self.modules.get(index as usize).copied().unwrap_or("").as_bytes(),
            min_value: def.min,
            max_value: def.max,
            default_value: def.default,
        });
    }

    pub fn value_of_id(&self, id: ClapId) -> Option<f64> {
        self.index_of_id(id.get()).map(|i| self.get(i))
    }

    pub fn value_to_text(&self, id: ClapId, value: f64, writer: &mut ParamDisplayWriter) -> std::fmt::Result {
        match self.index_of_id(id.get()) {
            Some(i) => self.defs[i].format(value, writer),
            None => Err(std::fmt::Error),
        }
    }

    pub fn text_to_value(&self, id: ClapId, text: &CStr) -> Option<f64> {
        let i = self.index_of_id(id.get())?;
        self.defs[i].parse(text.to_str().ok()?)
    }

    /// Applies a host event if it is a value change for one of these parameters.
    /// Returns the index of the parameter that changed.
    pub fn apply_event(&self, event: &UnknownEvent) -> Option<usize> {
        let Some(CoreEventSpace::ParamValue(e)) = event.as_core_event() else { return None };
        self.apply_value(e)
    }

    pub fn apply_value(&self, event: &ParamValueEvent) -> Option<usize> {
        let index = self.index_of_id(event.param_id()?.get())?;
        self.set(index, event.value());
        Some(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFS: &[ParamDef] = &[
        ParamDef { id: 1, key: "speed", name: "Speed", min: 0.25, max: 4.0, default: 1.0, unit: Unit::Percent, scale: Scale::Log },
        ParamDef { id: 2, key: "vol", name: "Volume", min: -60.0, max: 6.0, default: 0.0, unit: Unit::Decibels, scale: Scale::Linear },
        ParamDef { id: 7, key: "on", name: "Motor", min: 0.0, max: 1.0, default: 0.0, unit: Unit::Toggle, scale: Scale::Linear },
        ParamDef { id: 9, key: "cue", name: "Cue", min: 0.0, max: 23.0, default: 0.0, unit: Unit::Slot, scale: Scale::Linear },
        ParamDef { id: 10, key: "rate", name: "Rate", min: 0.0, max: 2.0, default: 1.0, unit: Unit::Choice { labels: &["1/4", "1/8", "1/8T"] }, scale: Scale::Linear },
        ParamDef { id: 11, key: "seed", name: "Seed", min: 0.0, max: 99.0, default: 0.0, unit: Unit::Whole, scale: Scale::Linear },
    ];

    #[test]
    fn mapping_round_trips() {
        let p = Params::new(DEFS);
        assert!((p.normalized(0) - 0.5).abs() < 1e-12, "log scale puts 100% in the middle");
        for (i, def) in DEFS.iter().enumerate() {
            for step in 0..=20 {
                let n = f64::from(step) / 20.0;
                let plain = def.from_normalized(n);
                assert!((def.min..=def.max).contains(&plain));
                if !def.is_stepped() {
                    assert!((def.to_normalized(plain) - n).abs() < 1e-9);
                }
            }
            p.set(i, f64::NAN);
            assert_eq!(p.get(i), def.default);
            p.set(i, 1e9);
            assert_eq!(p.get(i), def.max);
        }
        assert_eq!(p.index_of_id(7), Some(2));
        assert_eq!(p.index_of_key("cue"), Some(3));
        assert_eq!(p.index_of_id(3), None);
    }

    #[test]
    fn loading_takes_saved_values_and_defaults_for_the_rest() {
        let p = Params::new(DEFS);
        p.set(0, 2.0);
        p.set(5, 7.0);
        let saved = BTreeMap::from([("speed".to_owned(), 0.5), ("vol".to_owned(), -3.0), ("gone".to_owned(), 1.0)]);
        p.load(&saved);
        assert_eq!((p.get(0), p.get(1)), (0.5, -3.0), "saved values are kept");
        assert_eq!(p.get(5), 0.0, "a missing parameter returns to its default");
        p.load(&BTreeMap::from([("seed".to_owned(), 1e9)]));
        assert_eq!((p.get(0), p.get(5)), (1.0, 99.0), "values are still sanitised");
    }

    #[test]
    fn a_spec_unit_shows_and_reads_what_the_spec_does() {
        const fn spec(min: f32, max: f32, shape: Shape) -> Spec {
            Spec { key: "k", name: "K", min, max, default: min, shape, hint: "" }
        }
        static VOLUME: Spec = spec(-60.0, 12.0, Shape::Linear { decimals: 1, unit: "dB" });
        static PAN: Spec = spec(-1.0, 1.0, Shape::Percent);
        static KIND: Spec = spec(0.0, 1.0, Shape::Choice(&["Low", "High"]));
        let def = |spec: &'static Spec, silent_min| ParamDef {
            id: 1, key: "k", name: "K", min: f64::from(spec.min), max: f64::from(spec.max), default: f64::from(spec.default),
            unit: Unit::Spec { spec, silent_min }, scale: Scale::Linear,
        };
        let volume = def(&VOLUME, true);
        assert_eq!((volume.text(-60.0), volume.text(3.0), volume.text(0.0)), ("-inf dB".into(), "+3.0 dB".into(), "0.0 dB".into()));
        assert_eq!((volume.parse("-inf"), volume.parse("-6 dB"), volume.parse("loud")), (Some(-60.0), Some(-6.0), None));
        assert_eq!(def(&VOLUME, false).text(-60.0), VOLUME.text(-60.0));
        assert_eq!((def(&PAN, false).text(0.5), def(&PAN, false).parse("+50 %")), ("+50 %".to_owned(), Some(0.5)));
        assert!(def(&KIND, false).is_stepped() && !volume.is_stepped());
        assert_eq!((def(&KIND, false).text(0.7), def(&KIND, false).parse("high")), ("High".to_owned(), Some(1.0)));
    }

    #[test]
    fn text_round_trips() {
        assert_eq!(DEFS[0].text(1.5), "150 %");
        assert_eq!(DEFS[0].parse("150 %"), Some(1.5));
        assert_eq!(DEFS[0].parse(" 50"), Some(0.5));
        assert_eq!(DEFS[1].text(-60.0), "-inf dB");
        assert_eq!(DEFS[1].parse("-inf dB"), Some(-60.0));
        assert_eq!(DEFS[1].parse("-3.5db"), Some(-3.5));
        assert_eq!(DEFS[2].text(1.0), "On");
        assert_eq!(DEFS[2].parse("off"), Some(0.0));
        assert_eq!(DEFS[2].parse("maybe"), None);
        assert_eq!(DEFS[3].text(4.0), "5");
        assert_eq!(DEFS[3].parse("5"), Some(4.0));
        assert_eq!(DEFS[3].parse("999"), Some(23.0));
        assert_eq!(DEFS[1].parse("loud"), None);
        assert!(DEFS[4].is_stepped());
        assert_eq!(DEFS[4].text(2.0), "1/8T");
        assert_eq!(DEFS[4].text(1.4), "1/8");
        assert_eq!(DEFS[4].parse("1/8t"), Some(2.0));
        assert_eq!(DEFS[4].parse(" 1/4 "), Some(0.0));
        assert_eq!(DEFS[4].parse("1"), Some(1.0));
        assert_eq!(DEFS[4].parse("9"), Some(2.0));
        assert!(DEFS[5].is_stepped());
        assert_eq!(DEFS[5].text(42.0), "42");
        assert_eq!(DEFS[5].text(41.6), "42", "whole numbers only");
        assert_eq!(DEFS[5].text(0.0), "0");
        assert_eq!(DEFS[5].parse("42"), Some(42.0));
        assert_eq!(DEFS[5].parse("7.4"), Some(7.0));
        assert_eq!(DEFS[5].parse("-3"), Some(0.0));
        assert_eq!(DEFS[5].parse("500"), Some(99.0));
        assert_eq!(DEFS[5].parse("many"), None);
        assert_eq!(DEFS[5].from_normalized(0.5), 50.0, "49.5 rounds up");
    }
}
