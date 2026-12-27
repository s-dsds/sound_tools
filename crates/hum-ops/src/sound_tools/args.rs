//! Reading arguments that a language model wrote: forgiving about form, and refusing in words that say what to write.

use super::names::nearest;
use serde_json::{Map, Value};

pub(super) struct Args<'a> {
    values: Option<&'a Map<String, Value>>,
}

impl<'a> Args<'a> {
    /// Refuses names that the tool does not know: a misspelt argument that is quietly left out is a wrong answer.
    pub fn new(value: &'a Value, known: &[&str]) -> Result<Self, String> {
        let values = match value {
            Value::Null => None,
            Value::Object(values) => Some(values),
            _ => return Err("The arguments are an object, like {\"sample\": \"Break\"}.".to_owned()),
        };
        for name in values.into_iter().flat_map(|values| values.keys()) {
            // What a change expects is looked at before the tool is called.
            if !known.contains(&name.as_str()) && name != "expect_revision" {
                let near = nearest(name, known.iter().copied(), 1);
                let hint = near.first().map(|near| format!("Did you mean \"{near}\"? ")).unwrap_or_default();
                return Err(format!("There is no argument \"{}\". {hint}The arguments are: {}.", short(name), known.join(", ")));
            }
        }
        Ok(Self { values })
    }

    /// Null counts as not given.
    pub fn get(&self, name: &str) -> Option<&'a Value> {
        self.values.and_then(|values| values.get(name)).filter(|value| !value.is_null())
    }

    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    pub fn text(&self, name: &str) -> Result<Option<&'a str>, String> {
        match self.get(name) {
            None => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.trim())),
            Some(other) => Err(format!("\"{name}\" is text, not {}.", shown(other))),
        }
    }

    pub fn need_text(&self, name: &str, what: &str) -> Result<&'a str, String> {
        self.text(name)?.filter(|text| !text.is_empty()).ok_or_else(|| format!("\"{name}\" is missing: {what}."))
    }

    /// Also takes a number written as text.
    pub fn number(&self, name: &str) -> Result<Option<f64>, String> {
        let Some(value) = self.get(name) else { return Ok(None) };
        let number = value.as_f64().or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()));
        let number = number.filter(|number: &f64| number.is_finite());
        number.map(Some).ok_or_else(|| format!("\"{name}\" is a number, not {}.", shown(value)))
    }

    pub fn number_in(&self, name: &str, from: f64, to: f64) -> Result<Option<f64>, String> {
        match self.number(name)? {
            Some(number) if !(from..=to).contains(&number) => Err(format!("\"{name}\" goes from {from} to {to}, not {number}.")),
            number => Ok(number),
        }
    }

    pub fn whole(&self, name: &str, from: i64, to: i64) -> Result<Option<i64>, String> {
        match self.number_in(name, from as f64, to as f64)? {
            Some(number) if number.fract() != 0.0 => Err(format!("\"{name}\" is a whole number, not {number}.")),
            number => Ok(number.map(|number| number as i64)),
        }
    }

    pub fn flag(&self, name: &str) -> Result<Option<bool>, String> {
        match self.get(name) {
            None => Ok(None),
            Some(Value::Bool(flag)) => Ok(Some(*flag)),
            Some(Value::String(text)) if matches!(text.as_str(), "true" | "yes" | "on") => Ok(Some(true)),
            Some(Value::String(text)) if matches!(text.as_str(), "false" | "no" | "off") => Ok(Some(false)),
            Some(other) => Err(format!("\"{name}\" is true or false, not {}.", shown(other))),
        }
    }

    /// One of some words.
    pub fn word(&self, name: &str, words: &[&'static str]) -> Result<Option<&'static str>, String> {
        let Some(text) = self.text(name)? else { return Ok(None) };
        let found = words.iter().find(|word| word.eq_ignore_ascii_case(text)).copied();
        found.map(Some).ok_or_else(|| format!("\"{name}\" is one of {}, not \"{}\".", words.join(", "), short(text)))
    }

    /// A list, or one thing alone in its place. Also takes a list that was written as text.
    pub fn list(&self, name: &str) -> Option<Vec<Value>> {
        match self.get(name)? {
            Value::Array(items) => Some(items.clone()),
            Value::String(text) if text.trim_start().starts_with('[') => match serde_json::from_str(text) {
                Ok(Value::Array(items)) => Some(items),
                _ => Some(vec![Value::String(text.clone())]),
            },
            one => Some(vec![one.clone()]),
        }
    }
}

/// A value in a message, not longer than a line.
pub(super) fn shown(value: &Value) -> String {
    short(&value.to_string())
}

/// Text from outside in a message: no control characters, at most 80 letters.
pub(super) fn short(text: &str) -> String {
    let mut out: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(80).collect();
    if text.chars().nth(80).is_some() {
        out.push_str("...");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_misspelt_argument_is_refused_with_the_right_one() {
        let value = json!({"smaple": "Break"});
        let why = Args::new(&value, &["sample", "range"]).err().unwrap();
        assert!(why.contains("Did you mean \"sample\"?"), "{why}");
        assert!(Args::new(&json!([1]), &[]).is_err());
        assert!(Args::new(&Value::Null, &[]).is_ok());
    }

    #[test]
    fn values_are_read_in_the_forms_that_are_written() {
        let value = json!({"a": "12.5", "b": 3, "c": "yes", "d": "Clip", "e": "[1, 2]", "f": null, "g": "[oops"});
        let args = Args::new(&value, &["a", "b", "c", "d", "e", "f", "g"]).unwrap();
        assert_eq!((args.number("a"), args.whole("b", 1, 9), args.flag("c")), (Ok(Some(12.5)), Ok(Some(3)), Ok(Some(true))));
        assert_eq!(args.word("d", &["clip", "soft"]), Ok(Some("clip")));
        assert_eq!((args.list("e"), args.list("b"), args.has("f")), (Some(vec![json!(1), json!(2)]), Some(vec![json!(3)]), false));
        assert_eq!(args.list("g"), Some(vec![json!("[oops")]));
        assert_eq!(args.whole("a", 1, 99).unwrap_err(), "\"a\" is a whole number, not 12.5.");
        assert_eq!(args.whole("b", 5, 9).unwrap_err(), "\"b\" goes from 5 to 9, not 3.");
        assert_eq!(args.word("d", &["soft", "none"]).unwrap_err(), "\"d\" is one of soft, none, not \"Clip\".");
        assert_eq!(args.need_text("f", "the name of a sample").unwrap_err(), "\"f\" is missing: the name of a sample.");
    }
}
