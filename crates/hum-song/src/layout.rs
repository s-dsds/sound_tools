//! Lays JSON out for people and for diffs: what is short stands on one line, what is long has a line for each part,
//! and numbers lose the `.0` that says nothing.

/// Lines are not made longer than this unless a single text is.
const WIDTH: usize = 118;

/// `compact` is JSON as `serde_json` writes it without white space.
pub(crate) fn lay_out(compact: &str) -> String {
    let mut out = String::with_capacity(compact.len() * 3 / 2);
    let mut rest = compact;
    value(&mut rest, 0, false, 0, &mut out);
    out.push('\n');
    out
}

/// Takes one value from the front of `rest`. `used` is the width that is taken on its line already.
fn value(rest: &mut &str, depth: usize, rows: bool, used: usize, out: &mut String) {
    let whole = &rest[..length(rest)];
    let close = match whole.as_bytes()[0] {
        b'{' => '}',
        b'[' => ']',
        _ => {
            out.push_str(whole.strip_suffix(".0").unwrap_or(whole));
            *rest = &rest[whole.len()..];
            return;
        }
    };
    // The song itself and its lists always have a line for each part, and so have the rows of a pattern.
    let is_long = depth < 2 || rows || used + spaced_width(whole) > WIDTH;
    let is_long = is_long && whole.len() > 2;
    out.push_str(&whole[..1]);
    *rest = &rest[1..];
    while !rest.starts_with(close) {
        if is_long {
            new_line(depth + 1, out);
        }
        let line = out.len() - out.rfind('\n').map_or(0, |at| at + 1);
        let mut is_rows = false;
        if close == '}' {
            let key = &rest[..length(rest)];
            is_rows = key == "\"cells\"";
            out.push_str(key);
            out.push_str(": ");
            *rest = &rest[key.len() + 1..];
        }
        let line = if is_long { out.len() - out.rfind('\n').map_or(0, |at| at + 1) } else { line };
        value(rest, depth + 1, is_rows, line, out);
        if let Some(more) = rest.strip_prefix(',') {
            *rest = more;
            out.push_str(if is_long { "," } else { ", " });
        }
    }
    if is_long {
        new_line(depth, out);
    }
    out.push(close);
    *rest = &rest[1..];
}

fn new_line(depth: usize, out: &mut String) {
    out.push('\n');
    out.extend(std::iter::repeat_n(' ', depth));
}

/// How long the value at the front is, in bytes.
fn length(text: &str) -> usize {
    let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'"' => {
                quoted = !quoted;
                if !quoted && depth == 0 {
                    return at + 1;
                }
            }
            _ if quoted => {}
            b'{' | b'[' => depth += 1,
            b'}' | b']' if depth <= 1 => return at + depth,
            b'}' | b']' => depth -= 1,
            b',' | b':' if depth == 0 => return at,
            _ => {}
        }
    }
    text.len()
}

/// Width on one line, with a space after each comma and colon. Those inside of texts count too; it is no matter.
fn spaced_width(text: &str) -> usize {
    text.len() + text.bytes().filter(|b| matches!(b, b',' | b':')).count()
}

#[cfg(test)]
mod tests {
    use super::lay_out;

    #[test]
    fn short_parts_stand_on_one_line_and_lists_of_the_song_have_a_line_for_each_part() {
        let text = lay_out(r#"{"title":"a, \"b\": [c]","tempo":125.0,"list":[{"x":1.5,"y":[0.0,-2.0]},{"x":10.05}],"none":[]}"#);
        let expected = "{\n \"title\": \"a, \\\"b\\\": [c]\",\n \"tempo\": 125,\n \"list\": [\n  \
                        {\"x\": 1.5, \"y\": [0, -2]},\n  {\"x\": 10.05}\n ],\n \"none\": []\n}\n";
        assert_eq!(text, expected);
    }

    #[test]
    fn a_text_that_ends_like_a_number_is_left_alone() {
        assert_eq!(lay_out(r#""version 2.0""#), "\"version 2.0\"\n");
    }

    #[test]
    fn the_rows_of_a_pattern_have_a_line_each_however_short() {
        let text = lay_out(r#"{"patterns":[{"rows":4,"cells":["00: C-5","01: E-5"]}]}"#);
        assert!(text.contains("\n    \"00: C-5\",\n    \"01: E-5\"\n"), "{text}");
    }
}
