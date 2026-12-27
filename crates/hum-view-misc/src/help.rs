//! The help screen: the keys of the screen one came from, then the keys that work everywhere.

use crate::commands::{command, is_right_press, Command, Popup, State};
use crate::look::{self, fit, part};
use hum_screen::input::{Key, KeyEvent, MouseEvent};
use hum_screen::widgets::{Reply, ScrollBar};
use hum_screen::{Cells, Color, Screen, Theme};
use hum_ui::{Action, Ctx, HelpLine, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Do {
    Forget,
    Back,
}

const TABLE: &[Command<Do>] = &[
    command("Help", &["Ctrl+Backspace"], "Forget what was typed to find", Do::Forget),
    command("Help", &["Esc"], "Go back", Do::Back),
];

/// Cells of the keys, in front of what they do.
const KEYS: i32 = 30;

enum Row<'a> {
    /// The heading of one of the two tables.
    Table(&'a str),
    Group(&'a str),
    Line(&'a HelpLine),
    Blank,
}

/// The keys of the screen one came from, then the keys that work everywhere.
#[derive(Default)]
pub struct HelpView {
    title: String,
    lines: Vec<HelpLine>,
    everywhere: Vec<HelpLine>,
    find: String,
    bar: Option<ScrollBar>,
    popup: Option<Popup<Do>>,
}

impl HelpView {
    pub fn new() -> Self {
        Self::default()
    }

    /// The key table to show: the title of the screen it belongs to, its lines, and the lines for the keys that
    /// work everywhere.
    pub fn set(&mut self, title: &str, lines: Vec<HelpLine>, everywhere: Vec<HelpLine>) {
        (self.title, self.lines, self.everywhere) = (title.into(), lines, everywhere);
        self.find.clear();
        self.bar = None;
    }

    /// Every word that was typed is somewhere in the line.
    fn shows(&self, line: &HelpLine) -> bool {
        if self.find.is_empty() {
            return true;
        }
        let all = format!("{} {} {}", line.group, line.keys, line.what).to_lowercase();
        self.find.to_lowercase().split_whitespace().all(|word| all.contains(word))
    }

    fn rows<'a>(&self, title: &'a str, lines: &'a [HelpLine]) -> Vec<Row<'a>> {
        let mut rows = Vec::new();
        // Groups may come in pieces; each stands once, where it began.
        let mut groups: Vec<&str> = Vec::new();
        for line in lines.iter().filter(|line| self.shows(line)) {
            if !groups.contains(&line.group.as_str()) {
                groups.push(&line.group);
            }
        }
        for group in groups {
            rows.push(if rows.is_empty() { Row::Table(title) } else { Row::Blank });
            rows.push(Row::Group(group));
            rows.extend(lines.iter().filter(|line| line.group == group && self.shows(line)).map(Row::Line));
        }
        rows
    }

    fn run(&mut self, ctx: &mut Ctx, what: Do) {
        match what {
            Do::Forget => self.find.clear(),
            Do::Back => ctx.act(Action::Back),
        }
    }

    fn picked(&mut self, ctx: &mut Ctx, reply: Reply<Do>) {
        match reply {
            Reply::Chosen(what) => {
                self.popup = None;
                self.run(ctx, what);
            }
            Reply::Cancelled => self.popup = None,
            _ => {}
        }
    }
}

/// Where the second column begins: at a group, so that both become about as long. The second table gets the
/// second column to itself if both have room.
fn split(rows: &[Row], second_table: usize, room: usize) -> usize {
    if second_table <= room && rows.len() - second_table <= room {
        return second_table;
    }
    let half = rows.len().div_ceil(2);
    let starts = |i: &usize| matches!(rows.get(*i), Some(Row::Blank | Row::Table(_)) | None);
    (0..=rows.len()).filter(starts).min_by_key(|i| (*i).max(rows.len() - i).max(half)).unwrap_or(half)
}

impl View for HelpView {
    fn title(&self) -> &'static str {
        "Help"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        let theme = ctx.theme;
        let (body, hint) = area.split_bottom(1);
        let title = if self.title.is_empty() { "Keys".to_owned() } else { format!("Keys: {}", self.title) };
        let info = if self.find.is_empty() { "type to find".to_owned() } else { format!("find: {}", self.find) };
        let inside = part(screen, theme, body, &title, &info, !self.find.is_empty()).inset_xy(1, 0);
        let mut rows = self.rows(&self.title, &self.lines);
        let second = rows.len();
        let everywhere = self.rows("Everywhere", &self.everywhere);
        if !rows.is_empty() && !everywhere.is_empty() {
            rows.push(Row::Blank);
        }
        let second = if rows.is_empty() { 0 } else { second + 1 };
        rows.extend(everywhere);

        let room = inside.rows.max(1) as usize;
        let columns = if inside.cols >= 100 { 2 } else { 1 };
        let at = if columns == 2 { split(&rows, second.min(rows.len()), room) } else { rows.len() };
        // An empty row at the top of the second column would only push it down.
        let from = at + usize::from(matches!(rows.get(at), Some(Row::Blank)));
        let longest = at.max(rows.len() - from.min(rows.len()));
        let mut bar = self.bar.take().unwrap_or_else(|| ScrollBar::vertical(0, 1));
        bar.set_range(longest, room);
        let (mut text, edge) = inside.split_right(2);
        if bar.is_needed() {
            bar.draw(screen, theme, edge.split_right(1).1, false);
        }
        let first = bar.position();
        if columns == 2 {
            let (left, right) = text.split_left(text.cols / 2);
            draw_rows(screen, theme, right, rows.get(from + first..).unwrap_or_default());
            text = Cells { cols: left.cols - 2, ..left };
        }
        draw_rows(screen, theme, text, rows[..at].get(first..).unwrap_or_default());
        if rows.is_empty() {
            let words = if self.find.is_empty() { "This screen has no keys of its own" } else { "No key and no command has that" };
            screen.print(inside.col, inside.row + 1, words, theme.dim, theme.panel);
        }
        drop(rows);
        self.bar = Some(bar);
        let words = [("letters", "find a key or a command"), ("Up Down PgUp PgDn", "scroll"), ("Esc", "back")];
        look::hints(screen, theme, hint, &words);
        if let Some(popup) = &mut self.popup {
            popup.draw(screen, theme);
        }
    }

    fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        if let Some(popup) = &mut self.popup {
            let reply = popup.key(event);
            self.picked(ctx, reply);
            return true;
        }
        if let Some(text) = event.typed_text() {
            if !(self.find.is_empty() && text == " ") {
                self.find.push_str(text);
                self.bar = None;
                return true;
            }
            return false;
        }
        if !event.down {
            return false;
        }
        match event.key {
            Key::Backspace if event.mods.is_none() => {
                self.find.pop();
                true
            }
            Key::Esc if self.find.is_empty() => {
                self.run(ctx, Do::Back);
                true
            }
            Key::Esc => {
                self.find.clear();
                true
            }
            _ => match crate::commands::find(TABLE, event) {
                Some(what) => {
                    self.run(ctx, what);
                    true
                }
                None => self.bar.as_mut().is_some_and(|bar| !bar.key(event).is_ignored()),
            },
        }
    }

    fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, _area: Cells) -> bool {
        if let Some(popup) = &mut self.popup {
            let reply = popup.mouse(event);
            self.picked(ctx, reply);
            return true;
        }
        if is_right_press(event) {
            let state = if self.find.is_empty() { State::Off } else { State::Plain };
            self.popup = Some(Popup::open(TABLE, (event.x, event.y), |what| if what == Do::Forget { state } else { State::Plain }));
            return true;
        }
        let Some(bar) = &mut self.bar else {
            return false;
        };
        if let hum_screen::input::MouseKind::Wheel { y, .. } = event.kind {
            bar.set_position(bar.position().saturating_add_signed((-y * 3.0).round() as isize));
            return true;
        }
        !bar.mouse(event).is_ignored()
    }

    fn help(&self) -> Vec<HelpLine> {
        let mut help = vec![
            HelpLine::new("Help", "letters", "Show only the keys and commands that have them"),
            HelpLine::new("Help", "Up  Down  PgUp  PgDn  Home  End", "Scroll"),
        ];
        help.extend(crate::commands::help(TABLE));
        help
    }

    fn leave(&mut self, _ctx: &mut Ctx) {
        self.popup = None;
    }

    fn captures_keys(&self) -> bool {
        self.popup.is_some()
    }
}

fn draw_rows(screen: &mut Screen, theme: &Theme, cells: Cells, rows: &[Row]) {
    let keys = KEYS.min(cells.cols / 2);
    for (row, content) in (0..cells.rows).zip(rows) {
        let line = cells.line(row);
        let mut print = |from: i32, cols: i32, text: &str, color: Color| {
            screen.print(line.col + from, line.row, &fit(text, cols), color, theme.panel);
        };
        match content {
            Row::Table(title) => print(0, cells.cols, title, theme.accent),
            Row::Group(group) => print(0, cells.cols, group, theme.dim),
            Row::Line(help) => {
                print(2, keys - 3, &help.keys, theme.note);
                print(keys, cells.cols - keys, &help.what, theme.text);
            }
            Row::Blank => {}
        }
    }
}
