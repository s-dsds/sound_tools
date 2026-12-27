//! A text of many lines: the song's message.

use hum_screen::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use hum_screen::widgets::{Clipboard, Reply, ScrollBar};
use hum_screen::{Cells, Rect, Screen, Theme};
use std::ops::Range;

pub struct TextArea {
    text: Vec<char>,
    cursor: usize,
    /// The other end of the selection.
    anchor: usize,
    bar: ScrollBar,
    /// The cursor moved: the next drawing scrolls to it.
    reveal: bool,
    dragging: bool,
    /// Characters in a line, and rows, at the last drawing.
    cols: usize,
    rows: usize,
    place: Rect,
    cell: (i32, i32),
}

impl TextArea {
    pub fn new() -> Self {
        Self {
            text: Vec::new(),
            cursor: 0,
            anchor: 0,
            bar: ScrollBar::vertical(0, 1),
            reveal: false,
            dragging: false,
            cols: 40,
            rows: 8,
            place: Rect::default(),
            cell: (8, 16),
        }
    }

    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    /// Shows another text. The cursor stays where it is, as far as there is text.
    pub fn show(&mut self, text: &str) {
        if !self.text.iter().copied().eq(text.chars()) {
            self.text = text.chars().collect();
            self.cursor = self.cursor.min(self.text.len());
            self.anchor = self.cursor;
        }
    }

    /// The characters of each line as it is shown: broken at line ends, and between words where one is too long.
    fn lines(&self) -> Vec<Range<usize>> {
        let mut lines = Vec::new();
        let mut start = 0;
        loop {
            let end = self.text[start..].iter().position(|ch| *ch == '\n').map_or(self.text.len(), |at| start + at);
            while end - start > self.cols {
                let space = self.text[start..=start + self.cols].iter().rposition(|ch| *ch == ' ');
                let next = space.map_or(start + self.cols, |at| start + at + 1);
                lines.push(start..next);
                start = next;
            }
            lines.push(start..end);
            if end == self.text.len() {
                return lines;
            }
            start = end + 1;
        }
    }

    /// The line and column of the cursor.
    fn position(&self, lines: &[Range<usize>]) -> (usize, usize) {
        let row = lines.iter().rposition(|line| line.start <= self.cursor).unwrap_or(0);
        (row, self.cursor - lines[row].start)
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    fn go(&mut self, to: usize, select: bool) {
        self.cursor = to.min(self.text.len());
        if !select {
            self.anchor = self.cursor;
        }
        self.reveal = true;
    }

    fn replace(&mut self, range: Range<usize>, new: &str) -> Reply<()> {
        let new: Vec<char> = new.chars().filter(|ch| *ch == '\n' || !ch.is_control()).collect();
        if range.is_empty() && new.is_empty() {
            return Reply::Used;
        }
        let after = range.start + new.len();
        self.text.splice(range, new);
        self.go(after, false);
        Reply::Changed(())
    }

    /// Enter begins a new line; Up in the first line and Down in the last are not used, so that one can leave.
    pub fn key(&mut self, event: &KeyEvent, clipboard: &mut dyn Clipboard) -> Reply<()> {
        if !event.down {
            return Reply::Ignored;
        }
        if let Some(text) = event.typed_text() {
            return self.replace(self.selection(), text);
        }
        let Mods { ctrl, shift, alt, meta } = event.mods;
        if alt || meta {
            return Reply::Ignored;
        }
        let lines = self.lines();
        let (row, col) = self.position(&lines);
        let selected = self.selection();
        let to_row = |to: usize| {
            let line = &lines[to.min(lines.len() - 1)];
            // The character that ends a broken line belongs to that line, not to the start of the next.
            let last = if lines.get(to + 1).is_some_and(|next| next.start == line.end) { line.end - 1 } else { line.end };
            (line.start + col).min(last.max(line.start))
        };
        match event.key {
            Key::Enter if event.mods.is_none() => return self.replace(selected, "\n"),
            Key::Esc => return Reply::Cancelled,
            Key::Backspace if !ctrl && selected.is_empty() => return self.replace(self.cursor.saturating_sub(1)..self.cursor, ""),
            Key::Delete if !ctrl && selected.is_empty() => {
                return self.replace(self.cursor..(self.cursor + 1).min(self.text.len()), "");
            }
            Key::Backspace | Key::Delete => return self.replace(selected, ""),
            Key::Left => self.go(self.cursor.saturating_sub(1), shift),
            Key::Right => self.go(self.cursor + 1, shift),
            Key::Up if !ctrl && row > 0 => self.go(to_row(row - 1), shift),
            Key::Down if !ctrl && row + 1 < lines.len() => self.go(to_row(row + 1), shift),
            Key::PageUp => self.go(to_row(row.saturating_sub(self.rows)), shift),
            Key::PageDown => self.go(to_row((row + self.rows).min(lines.len() - 1)), shift),
            Key::Home if ctrl => self.go(0, shift),
            Key::End if ctrl => self.go(self.text.len(), shift),
            Key::Home => self.go(lines[row].start, shift),
            Key::End => self.go(to_row_end(&lines, row), shift),
            Key::Char('a' | 'A') if ctrl => (self.anchor, self.cursor) = (0, self.text.len()),
            Key::Char('c' | 'C') if ctrl => self.copy(clipboard),
            Key::Char('x' | 'X') if ctrl => {
                self.copy(clipboard);
                return self.replace(selected, "");
            }
            Key::Char('v' | 'V') if ctrl => {
                let text = clipboard.paste().unwrap_or_default().replace("\r\n", "\n");
                return self.replace(selected, &text);
            }
            _ => return Reply::Ignored,
        }
        Reply::Used
    }

    fn copy(&self, clipboard: &mut dyn Clipboard) {
        if !self.selection().is_empty() {
            clipboard.copy(&self.text[self.selection()].iter().collect::<String>());
        }
    }

    /// A click sets the cursor, dragging selects, the wheel scrolls.
    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<()> {
        if self.bar.is_needed() && !self.bar.mouse(event).is_ignored() {
            return Reply::Used;
        }
        let over = self.place.contains(event.x, event.y);
        match event.kind {
            MouseKind::Wheel { y, .. } if over => {
                self.bar.set_position(self.bar.position().saturating_add_signed((-y * 3.0).round() as isize));
                return Reply::Used;
            }
            MouseKind::Down(MouseButton::Left) if over => self.dragging = true,
            MouseKind::Move if self.dragging => {}
            MouseKind::Up(MouseButton::Left) if std::mem::take(&mut self.dragging) => return Reply::Used,
            _ => return Reply::Ignored,
        }
        let lines = self.lines();
        let row = self.bar.position() as i32 + (event.y - self.place.y).div_euclid(self.cell.1);
        let line = &lines[(row.max(0) as usize).min(lines.len() - 1)];
        let col = (event.x - self.place.x + self.cell.0 / 2).div_euclid(self.cell.0).max(0) as usize;
        let select = event.kind == MouseKind::Move || event.mods.shift;
        self.go((line.start + col).min(line.end), select);
        Reply::Used
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, focused: bool) {
        let (text, bar) = cells.split_right(1);
        self.place = screen.rect_of(text);
        self.cell = (screen.font().width(), screen.font().height());
        (self.cols, self.rows) = ((text.cols - 1).max(1) as usize, text.rows.max(1) as usize);
        screen.fill_cells(cells, ' ', theme.text, theme.raised);
        let lines = self.lines();
        self.bar.set_range(lines.len(), self.rows);
        let (row, _) = self.position(&lines);
        if std::mem::take(&mut self.reveal) {
            self.bar.reveal(row);
        }
        if self.bar.is_needed() {
            self.bar.draw(screen, theme, bar, focused);
        }
        let selection = self.selection();
        for i in 0..text.rows {
            let at = self.bar.position() + i as usize;
            let Some(line) = lines.get(at) else { break };
            // One more than the text: the cursor stands behind it.
            for (col, index) in (text.col..text.right()).zip(line.start..=line.end) {
                let here = focused && index == self.cursor && at == row;
                if index == line.end && !here {
                    break;
                }
                let (fg, bg) = match () {
                    _ if here => (theme.on_accent, theme.accent),
                    _ if focused && selection.contains(&index) => (theme.text, theme.raised.mix(theme.accent, 0.35)),
                    _ => (theme.text, theme.raised),
                };
                let ch = self.text.get(index).copied().filter(|ch| *ch != '\n').unwrap_or(' ');
                screen.put(col, text.row + i, ch, fg, bg);
            }
        }
    }
}

fn to_row_end(lines: &[Range<usize>], row: usize) -> usize {
    let line = &lines[row];
    let broken = lines.get(row + 1).is_some_and(|next| next.start == line.end);
    if broken { line.end - 1 } else { line.end }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(text: &str, cols: usize) -> TextArea {
        let mut area = TextArea { cols, ..TextArea::new() };
        area.show(text);
        area
    }

    fn press(area: &mut TextArea, key: Key) -> Reply<()> {
        area.key(&KeyEvent::press(key), &mut String::new())
    }

    fn lines(area: &TextArea) -> Vec<String> {
        area.lines().into_iter().map(|line| area.text[line].iter().collect()).collect()
    }

    #[test]
    fn long_lines_go_on_below_without_a_character_lost() {
        assert_eq!(lines(&area("one two three", 8)), ["one two ", "three"]);
        assert_eq!(lines(&area("abcdefgh", 3)), ["abc", "def", "gh"]);
        assert_eq!(lines(&area("a\n\nb\n", 9)), ["a", "", "b", ""]);
        assert_eq!(lines(&area("", 9)), [""]);
    }

    #[test]
    fn up_and_down_keep_the_column_and_are_not_used_at_the_ends() {
        let mut area = area("abcd\nx\nefgh", 20);
        area.go(3, false);
        assert_eq!(press(&mut area, Key::Up), Reply::Ignored);
        press(&mut area, Key::Down);
        assert_eq!(area.cursor, 6, "behind the x");
        press(&mut area, Key::Down);
        assert_eq!(press(&mut area, Key::Down), Reply::Ignored);
    }

    #[test]
    fn typing_replaces_the_selection_and_enter_begins_a_line() {
        let mut area = area("abc", 20);
        area.key(&KeyEvent::press(Key::Right).with(Mods::SHIFT), &mut String::new());
        assert_eq!(area.key(&KeyEvent::typed('X'), &mut String::new()), Reply::Changed(()));
        assert_eq!(area.text(), "Xbc");
        press(&mut area, Key::Enter);
        assert_eq!(area.text(), "X\nbc");
        press(&mut area, Key::Backspace);
        assert_eq!(area.text(), "Xbc");
        assert_eq!(press(&mut area, Key::Home), Reply::Used);
        assert_eq!(press(&mut area, Key::Backspace), Reply::Used, "nothing is before it");
    }

    #[test]
    fn end_of_a_broken_line_stays_in_that_line() {
        let mut area = area("one two three", 8);
        press(&mut area, Key::End);
        assert_eq!(area.position(&area.lines()), (0, 7));
        press(&mut area, Key::Down);
        assert_eq!(area.position(&area.lines()), (1, 5));
    }

    #[test]
    fn copied_text_keeps_its_line_ends() {
        let mut area = area("a\nb", 20);
        let mut clipboard = String::new();
        area.key(&KeyEvent::typed('a').with(Mods::CTRL), &mut clipboard);
        area.key(&KeyEvent::typed('c').with(Mods::CTRL), &mut clipboard);
        assert_eq!(clipboard, "a\nb");
        press(&mut area, Key::End);
        area.key(&KeyEvent::typed('v').with(Mods::CTRL), &mut clipboard);
        assert_eq!(area.text(), "a\nba\nb");
    }
}
