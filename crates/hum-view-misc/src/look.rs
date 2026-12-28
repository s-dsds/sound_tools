//! What the smaller screens draw in the same way.

use hum_screen::{Align, Cells, Color, Screen, Theme};

/// The bar above a part of a screen: its name, then what there is to say about it.
pub fn bar(screen: &mut Screen, theme: &Theme, cells: Cells, title: &str, info: &str, active: bool) {
    let cells = cells.line(0);
    screen.fill_cells(cells, ' ', theme.text, theme.raised);
    let color = if active { theme.accent } else { theme.text };
    let after = screen.print(cells.col + 1, cells.row, &fit(title, cells.cols - 2), color, theme.raised);
    let rest = cells.right() - 1 - (after + 2);
    // Of what has no room whole parts go; of a word or two that are left one could read nothing.
    let mut info = info;
    while info.chars().count() as i32 > rest {
        let Some((front, _)) = info.rsplit_once("  ") else { break };
        info = front.trim_end();
    }
    if rest >= info.chars().count().min(8) as i32 {
        screen.print(after + 2, cells.row, &fit(info, rest), theme.dim, theme.raised);
    }
}

/// A part of a screen: a bar and the ground under it. Gives the cells below the bar.
pub fn part(screen: &mut Screen, theme: &Theme, cells: Cells, title: &str, info: &str, active: bool) -> Cells {
    let (top, below) = cells.split_top(1);
    screen.fill_cells(below, ' ', theme.text, theme.panel);
    if !top.is_empty() {
        bar(screen, theme, top, title, info, active);
    }
    below
}

/// A label in front of a value.
pub fn label(screen: &mut Screen, theme: &Theme, cells: Cells, text: &str) {
    screen.print_in(cells, Align::Left, text, theme.dim, Color::NONE);
}

/// The line under a screen: keys, and what each does now. The last one, which leads to all others, is the last to go.
pub fn hints(screen: &mut Screen, theme: &Theme, cells: Cells, words: &[(&str, &str)]) {
    let long = |words: &[(&str, &str)]| -> usize { words.iter().map(|(keys, what)| keys.chars().count() + what.chars().count() + 4).sum() };
    let mut words = words.to_vec();
    while !words.is_empty() && long(&words) as i32 - 3 >= cells.cols - 1 {
        words.remove(words.len().saturating_sub(2));
    }
    let mut col = cells.col + 1;
    for (keys, what) in words {
        col = screen.print(col, cells.row, keys, theme.dim, Color::NONE);
        col = screen.print(col + 1, cells.row, what, theme.faint, Color::NONE) + 3;
    }
}

/// The text, or as much of it as goes into so many cells with an ellipsis.
pub fn fit(text: &str, cols: i32) -> String {
    let cols = cols.max(0) as usize;
    match text.chars().count() {
        len if len <= cols => text.to_owned(),
        _ if cols == 0 => String::new(),
        _ => text.chars().take(cols - 1).chain(['…']).collect(),
    }
}

/// The end of a text that is too long: of a path that is what matters.
pub fn fit_end(text: &str, cols: i32) -> String {
    let (cols, len) = (cols.max(0) as usize, text.chars().count());
    match len {
        len if len <= cols => text.to_owned(),
        _ if cols == 0 => String::new(),
        _ => ['…'].into_iter().chain(text.chars().skip(len + 1 - cols)).collect(),
    }
}

/// Lines of no more than so many characters, broken between words where that is possible.
pub fn wrap(text: &str, cols: usize) -> Vec<String> {
    let cols = cols.max(1);
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let used = line.chars().count();
            if used > 0 && used + 1 + word.chars().count() > cols {
                lines.push(std::mem::take(&mut line));
            } else if used > 0 {
                line.push(' ');
            }
            line.push_str(word);
            while line.chars().count() > cols {
                let rest = line.chars().skip(cols).collect();
                lines.push(line.chars().take(cols).collect());
                line = rest;
            }
        }
        lines.push(line);
    }
    lines
}

/// Parts of a screen under each other in so many rows, from the first one that leaves the part `active` in sight. What
/// has no room gets no rows, and the last that has gets what is left.
pub fn stack(cells: Cells, rows: &[i32], active: usize) -> Vec<Cells> {
    let mut first = 0;
    while first < active && rows[first..=active].iter().sum::<i32>() > cells.rows {
        first += 1;
    }
    let mut rest = cells;
    let mut parts = Vec::new();
    for (i, wanted) in rows.iter().enumerate() {
        let some = if i < first || rest.rows < *wanted.min(&3) { 0 } else { *wanted };
        let (part, below) = rest.split_top(some);
        // After a gap nothing more: what is seen are neighbours.
        rest = if i >= first && some == 0 { Cells { rows: 0, ..below } } else { below };
        parts.push(part);
    }
    let left = cells.bottom() - parts.iter().map(|part| part.bottom()).max().unwrap_or(cells.row);
    if let Some(last) = parts.iter_mut().rev().find(|part| part.rows > 0) {
        last.rows += left.max(0);
    }
    parts
}

/// "1 track", "2 tracks".
pub fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

/// Seconds as "2.10 s", "1:02.5" or "1:04:10".
pub fn length(seconds: f64) -> String {
    let seconds = seconds.max(0.0);
    let (minutes, hours) = ((seconds / 60.0) as u64, (seconds / 3600.0) as u64);
    if seconds < 59.995 {
        format!("{seconds:.2} s")
    } else if hours == 0 {
        let tenths = (seconds * 10.0) as u64 % 600;
        format!("{minutes}:{:02}.{}", tenths / 10, tenths % 10)
    } else {
        format!("{hours}:{:02}:{:02}", minutes % 60, seconds as u64 % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_cut_at_the_end_and_paths_at_the_start() {
        assert_eq!(fit("warehouse", 5), "ware…");
        assert_eq!(fit_end("/home/songs/one", 9), "…ongs/one");
        assert_eq!((fit("abc", 3), fit_end("abc", 3)), ("abc".into(), "abc".into()));
        assert_eq!((fit("abc", 0), fit_end("abc", -4)), (String::new(), String::new()));
    }

    #[test]
    fn a_stack_shows_neighbours_with_the_part_one_is_in() {
        let shown = |active| stack(Cells::new(0, 1, 9, 10), &[5, 4, 3, 6], active).iter().map(|part| (part.row, part.rows)).collect::<Vec<_>>();
        assert_eq!(shown(0), [(1, 5), (6, 5), (10, 0), (10, 0)]);
        assert_eq!(shown(1), shown(0));
        assert_eq!(shown(2)[1..], [(1, 4), (5, 3), (8, 3)]);
        assert_eq!(shown(3)[2..], [(1, 3), (4, 7)]);
    }

    #[test]
    fn long_lines_break_between_words_and_long_words_inside() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("abcdefgh ij", 3), ["abc", "def", "gh", "ij"]);
        assert_eq!(wrap("a\n\nb", 9), ["a", "", "b"]);
    }

    #[test]
    fn lengths_read_well_from_a_click_to_an_hour() {
        assert_eq!(length(0.0119), "0.01 s");
        assert_eq!(length(62.56), "1:02.5");
        assert_eq!(length(3850.0), "1:04:10");
        assert_eq!(length(59.999), "0:59.9");
    }
}
