//! Everything the status line has shown. It only shows the last one, and not for long.

use crate::clock;
use crate::commands::{self, command, is_right_press, Command, Popup, State};
use crate::look::{self, count, part, wrap};
use hum_screen::input::{Key, KeyEvent, MouseEvent};
use hum_screen::widgets::{List, ListItem, Reply};
use hum_screen::{Cells, Screen};
use hum_ui::{Action, Ctx, HelpLine, View};
use std::time::SystemTime;

/// More than anybody reads.
const KEPT: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Do {
    Clear,
    Back,
}

const TABLE: &[Command<Do>] = &[
    command("Messages", &["Ctrl+L"], "Clear the list", Do::Clear),
    command("Messages", &["Esc"], "Go back", Do::Back),
];

struct Message {
    /// The program's clock, in seconds.
    now: f64,
    /// The time of day.
    time: String,
    text: String,
    /// How often it was said in a row.
    times: usize,
}

/// Everything the status line has shown, with times.
pub struct MessagesView {
    messages: Vec<Message>,
    list: List,
    popup: Option<Popup<Do>>,
    /// There are messages that the list does not have yet.
    news: bool,
}

impl Default for MessagesView {
    fn default() -> Self {
        Self { messages: Vec::new(), list: List::new(Vec::<ListItem>::new()), popup: None, news: false }
    }
}

impl MessagesView {
    pub fn new() -> Self {
        Self::default()
    }

    /// A line the status bar showed, with the program's clock in seconds.
    pub fn push(&mut self, now: f64, text: &str) {
        let time = clock::time(SystemTime::now());
        self.news = true;
        if let Some(last) = self.messages.last_mut().filter(|last| last.text == text) {
            (last.now, last.time, last.times) = (now, time, last.times + 1);
            return;
        }
        if self.messages.len() == KEPT {
            // Many at once, so that a long list is not moved for each new line.
            self.messages.drain(..KEPT / 10);
        }
        self.messages.push(Message { now, time, text: text.into(), times: 1 });
    }

    /// The list follows the latest message as long as one is on the last row.
    fn take_news(&mut self) {
        if !std::mem::take(&mut self.news) {
            return;
        }
        let at_end = self.list.selected().is_none_or(|at| at + 1 == self.list.items().len());
        let items = self.messages.iter().map(|message| {
            let times = if message.times > 1 { format!("  ({} times)", message.times) } else { String::new() };
            let first = message.text.lines().next().unwrap_or("");
            ListItem::from(format!("{}  {first}{times}", message.time))
        });
        self.list.set_items(items.collect::<Vec<_>>());
        if at_end {
            self.list.select(usize::MAX);
        }
    }

    fn run(&mut self, ctx: &mut Ctx, what: Do) {
        match what {
            Do::Clear => {
                self.messages.clear();
                self.news = true;
            }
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

impl View for MessagesView {
    fn title(&self) -> &'static str {
        "Messages"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        self.take_news();
        let theme = ctx.theme;
        let (body, hint) = area.split_bottom(1);
        let message = self.list.selected().and_then(|at| self.messages.get(at));
        // The one that is chosen stands below with all its words.
        let words = message.map_or(Vec::new(), |message| wrap(&message.text, (body.cols - 2).max(1) as usize));
        let whole = (words.len() as i32).clamp(1, (body.rows / 2).max(1));
        let (list, below) = body.split_bottom(whole + 2);
        let info = match self.list.typed() {
            "" => count(self.messages.len(), "message", "messages"),
            typed => format!("find: {typed}"),
        };
        let inside = part(screen, theme, list, "Messages", &info, true).inset_xy(1, 0);
        self.list.draw(screen, theme, inside, true);
        if self.messages.is_empty() {
            screen.print(inside.col, inside.row + 1, "Nothing was said yet", theme.dim, theme.panel);
        }
        let ago = message.map_or(String::new(), |message| format!("{} ago", look::length(ctx.now - message.now)));
        let time = message.map_or("", |message| &message.time);
        let inside = part(screen, theme, below, time, &ago, false).inset_xy(1, 0);
        for (row, line) in (0..inside.rows).zip(&words) {
            screen.print(inside.col, inside.row + row, line, theme.text, theme.panel);
        }
        look::hints(screen, theme, hint, &[("Up Down", "move"), ("letters", "find"), ("Ctrl+L", "clear"), ("Esc", "back")]);
        if let Some(popup) = &mut self.popup {
            popup.draw(screen, theme);
        }
    }

    fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        self.take_news();
        if let Some(popup) = &mut self.popup {
            let reply = popup.key(event);
            self.picked(ctx, reply);
            return true;
        }
        match self.list.key(event) {
            Reply::Cancelled => self.run(ctx, Do::Back),
            Reply::Ignored => match commands::find(TABLE, event) {
                Some(what) => self.run(ctx, what),
                None => return event.down && event.key == Key::Backspace,
            },
            _ => {}
        }
        true
    }

    fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, _area: Cells) -> bool {
        if let Some(popup) = &mut self.popup {
            let reply = popup.mouse(event);
            self.picked(ctx, reply);
            return true;
        }
        if is_right_press(event) {
            let state = if self.messages.is_empty() { State::Off } else { State::Plain };
            self.popup = Some(Popup::open(TABLE, (event.x, event.y), |what| if what == Do::Clear { state } else { State::Plain }));
            return true;
        }
        !self.list.mouse(event).is_ignored()
    }

    fn help(&self) -> Vec<HelpLine> {
        let mut help = vec![
            HelpLine::new("Messages", "Up  Down  PgUp  PgDn  Home  End", "Move; the chosen message stands below with all its words"),
            HelpLine::new("Messages", "letters", "Find a message"),
        ];
        help.extend(commands::help(TABLE));
        help
    }

    fn leave(&mut self, _ctx: &mut Ctx) {
        self.popup = None;
    }

    fn captures_keys(&self) -> bool {
        self.popup.is_some()
    }

    fn close_menu(&mut self) -> bool {
        self.popup.take().is_some()
    }
}
