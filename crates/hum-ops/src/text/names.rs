//! Words of a line: names with or without quotes, options like `gain=-4dB`, comments.
//!
//! A name needs quotes if it has blanks or signs in it that mean something: `"Low Pass"`. Within quotes `\"`, `\\` and
//! `\n` stand for a quote, a backslash and a new line.

/// Goes through a text and tells for every character whether it stands outside of quotes.
fn outside(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let (mut quoted, mut escaped) = (false, false);
    text.char_indices().filter(move |&(_, c)| {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            _ => return !quoted,
        }
        false
    })
}

/// The line up to its comment, which begins with a semicolon.
pub fn without_comment(line: &str) -> &str {
    line[..find_outside(line, ";").unwrap_or(line.len())].trim()
}

/// Where a sign first stands outside of quotes.
pub fn find_outside(text: &str, sign: &str) -> Option<usize> {
    outside(text).map(|(at, _)| at).find(|&at| text[at..].starts_with(sign))
}

/// The two sides of the first such sign, trimmed.
pub fn cut<'a>(text: &'a str, sign: &str) -> Option<(&'a str, &'a str)> {
    find_outside(text, sign).map(|at| (text[..at].trim(), text[at + sign.len()..].trim()))
}

/// The pieces between the signs, trimmed.
pub fn split<'a>(text: &'a str, sign: char) -> Vec<&'a str> {
    let mut pieces = Vec::new();
    let mut start = 0;
    for (at, c) in outside(text) {
        if c == sign {
            pieces.push(text[start..at].trim());
            start = at + sign.len_utf8();
        }
    }
    pieces.push(text[start..].trim());
    pieces
}

/// The pieces between blanks, with their quotes.
pub fn words(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut start = 0;
    for (at, c) in outside(text) {
        if c.is_whitespace() {
            words.extend(Some(&text[start..at]).filter(|word| !word.is_empty()));
            start = at + c.len_utf8();
        }
    }
    words.extend(Some(&text[start..]).filter(|word| !word.is_empty()));
    words
}

/// What a raw word or name says, without its quotes.
pub fn unquote(raw: &str) -> String {
    let raw = raw.trim();
    if !raw.contains('"') {
        return raw.to_owned();
    }
    let (mut quoted, mut escaped) = (false, false);
    let mut text = String::with_capacity(raw.len());
    for c in raw.chars() {
        match c {
            _ if escaped => {
                text.push(if c == 'n' { '\n' } else { c });
                escaped = false;
            }
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            c => text.push(c),
        }
    }
    text
}

/// `key=value`, both without their quotes. A key in quotes always names a parameter, whatever else it could mean.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub key: String,
    pub value: String,
    pub quoted_key: bool,
}

pub fn setting(word: &str) -> Option<Setting> {
    let (key, value) = cut(word, "=")?;
    Some(Setting { key: unquote(key), value: unquote(value), quoted_key: key.starts_with('"') })
}

/// Words that begin or end something in one of the notations: a name that is one of them stands in quotes.
const TAKEN: [&str; 36] = [
    "at", "rest", "audio", "muted", "solo", "once", "notes", "remove", "end", "row", "hits", "line", "lane", "track", "curve",
    "show", "envelope", "hidden", "reverse", "gain", "bypassed", "inverted", "collapsed", "song", "machine", "cable", "set",
    "pattern", "marker", "sample", "instrument", "message", "knob", "sequence", "none", "direct",
];

/// The name as it can stand in a line: in quotes if it has to be.
pub fn quote(name: &str) -> String {
    let is_plain = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '+' | '/' | '&' | '\'' | '!');
    let is_count = name.strip_prefix(['x', 'X']).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    let lower = name.to_lowercase();
    if !name.is_empty() && name.chars().all(is_plain) && !TAKEN.contains(&lower.as_str()) && !is_count {
        return name.to_owned();
    }
    in_quotes(name)
}

pub fn in_quotes(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
    let printable: String = escaped.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    format!("\"{printable}\"")
}

/// Small letters and digits only: "Filter Cutoff" and "filter_cutoff" are the same.
pub fn loose(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// How many letters have to change to make one of the other.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().take(60).collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().take(60).enumerate() {
        let mut left_above = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (left_above + usize::from(x != *y)).min(above + 1).min(row[j] + 1);
            left_above = above;
        }
    }
    row[b.len()]
}

/// The names most like a wrong one, the best first; none if nothing is like it.
pub fn nearest(wanted: &str, names: &[String]) -> Vec<String> {
    let wanted = loose(wanted);
    let mut scored: Vec<(usize, &String)> = Vec::new();
    for name in names {
        let known = loose(name);
        let far = distance(&wanted, &known);
        let holds = wanted.len() > 1 && known.len() > 1 && (known.contains(&wanted) || wanted.contains(&known));
        if holds {
            scored.push((far.min(2), name));
        } else if far <= 1 + wanted.chars().count() / 3 {
            scored.push((far + 1, name));
        }
    }
    scored.sort_by_key(|&(far, name)| (far, name.len()));
    scored.into_iter().take(5).map(|(_, name)| name.clone()).collect()
}

/// `a, b and c`
pub fn list(names: &[String]) -> String {
    match names {
        [] => "none".to_owned(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The refusal of a name that is not there, with the ones that are. `what` is "machine", "pattern".
pub fn unknown(what: &str, wanted: &str, names: &[String]) -> String {
    let mut text = format!("There is no {what} \"{}\".", short(wanted, 60));
    let near = nearest(wanted, names);
    if !near.is_empty() {
        text.push_str(&format!(" Did you mean {}?", near.join(" or ")));
    }
    let plural = if what.ends_with('y') { format!("{}ies", &what[..what.len() - 1]) } else { format!("{what}s") };
    match names.len() {
        0 => text.push_str(&format!(" There are no {plural} yet.")),
        1..=24 => text.push_str(&format!(" The {plural} are: {}.", names.join(", "))),
        many if near.is_empty() => text.push_str(&format!(" There are {many} {plural}, such as {}.", names[..12].join(", "))),
        many => text.push_str(&format!(" There are {many} {plural}.")),
    }
    text
}

/// At most so many characters of it.
pub fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    text.chars().take(most).chain("...".chars()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_keep_together_what_stands_in_quotes() {
        assert_eq!(words(r#" machine "Low Bass"  "Osc 1 Level"=35% at=1,2 "#), ["machine", r#""Low Bass""#, r#""Osc 1 Level"=35%"#, "at=1,2"]);
        assert_eq!(setting(r#""Osc 1 Level"="a = b""#), Some(Setting { key: "Osc 1 Level".into(), value: "a = b".into(), quoted_key: true }));
        assert_eq!(setting("muted"), None);
    }

    #[test]
    fn a_comment_begins_at_a_semicolon_outside_of_quotes() {
        assert_eq!(without_comment(r#"  pattern "A;B" rows=4 ; four "rows"#), r#"pattern "A;B" rows=4"#);
    }

    #[test]
    fn every_name_reads_back_as_it_was_written() {
        for name in ["Drums", "Low Bass", "", "a.b", "say \"hi\"", "back\\slash", "two\nlines", "x4", "Rest", "A->B", "#3", "Größe", "a|b;c", " "] {
            let raw = quote(name);
            assert_eq!(unquote(&raw), if name == " " { " " } else { name }, "{raw}");
            assert_eq!(words(&raw).len(), 1, "{raw}");
            assert!(find_outside(&raw, "->").is_none());
        }
        assert_eq!(quote("Beat+Bass"), "Beat+Bass", "no quotes where none are needed");
    }

    #[test]
    fn a_wrong_name_is_answered_with_the_nearest_right_ones() {
        let names: Vec<String> = ["Master", "Drums", "Drum Room", "Bass"].map(String::from).to_vec();
        assert_eq!(nearest("drms", &names)[0], "Drums");
        assert_eq!(nearest("room", &names), ["Drum Room"]);
        assert!(nearest("zither", &names).is_empty());
        let text = unknown("machine", "Drms", &names);
        assert!(text.starts_with("There is no machine \"Drms\". Did you mean Drums") && text.contains("Bass."), "{text}");
    }

    #[test]
    fn broken_quotes_and_odd_letters_do_no_harm() {
        for text in ["\"open", "a\"b", "\\", "\"\\", "\"a\\\"", "é\"ü ö\"=", "=", "\"\"\"", ";", "|||", "->->"] {
            _ = (words(text), unquote(text), setting(text), split(text, '|'), cut(text, "->"), without_comment(text), quote(text));
            _ = unknown("machine", text, &[text.to_owned()]);
        }
    }
}
