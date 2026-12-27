//! Keys and mouse of the files screen.

use super::browser::{Asking, Browser, Outcome, Purpose, Zone};
use super::commands::{Do, TABLE};
use crate::commands;
use hum_screen::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use hum_screen::widgets::Reply;
use hum_ui::Ctx;

/// What came of an event: whether it was used, and perhaps the end of the visit.
pub type Used = (bool, Option<Outcome>);

impl Browser {
    /// A menu or a question is open: it gets every key.
    pub fn captures(&self) -> bool {
        self.popup.is_some() || self.asking.is_some()
    }

    pub fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> Used {
        self.tick(ctx);
        if let Some(popup) = &mut self.popup {
            let reply = popup.key(event);
            return (true, self.picked(ctx, reply));
        }
        if let Some(asking) = &mut self.asking {
            let reply = match asking {
                Asking::WriteOver(_, prompt) => prompt.key(event).into(),
                Asking::NewFolder(prompt) => prompt.key(event, &mut self.clipboard).into(),
            };
            return (true, self.answered(ctx, reply));
        }
        if !event.down {
            return (false, None);
        }
        if let (Mods::ALT, Some(number @ 1..)) = (event.mods, event.digit()) {
            return (true, self.go_to_place(number as usize - 1));
        }
        let reply = match self.zone {
            Zone::Field => match self.field.key(event, &mut self.clipboard) {
                Reply::Chosen(()) => return (true, self.typed(ctx)),
                Reply::Cancelled => Reply::Cancelled,
                Reply::Ignored => Reply::Ignored,
                _ => Reply::Used,
            },
            // The space bar belongs to the name one looks for only as long as it finds something.
            Zone::Files if event.key == Key::Space && !self.finds_with_space() => Reply::Ignored,
            Zone::Files => match self.list.key(event) {
                Reply::Chosen(_) => return (true, self.choose(ctx)),
                reply => reply,
            },
            Zone::Places => match self.place_list.key(event) {
                Reply::Chosen(at) => return (true, self.go_to_place(at)),
                reply => reply,
            },
            Zone::Raw => match self.raw.key(event, &mut self.clipboard) {
                Reply::Cancelled => Reply::Cancelled,
                Reply::Ignored => Reply::Ignored,
                _ => Reply::Used,
            },
        };
        let outcome = match reply {
            Reply::Cancelled => {
                self.open_menu(self.corner);
                None
            }
            Reply::Ignored => {
                if self.walk(event) {
                    return (true, None);
                }
                let Some(what) = commands::find(TABLE, event) else {
                    return (false, None);
                };
                self.run(ctx, what)
            }
            _ => None,
        };
        // Whatever moved, the sound of the new file is asked for at once.
        self.tick(ctx);
        (true, outcome)
    }

    fn finds_with_space(&self) -> bool {
        let typed = format!("{} ", self.list.typed());
        typed.len() > 1 && self.list.items().iter().any(|item| item.text.to_lowercase().contains(&typed))
    }

    /// The parts of the screen there are now.
    fn zones(&self) -> Vec<Zone> {
        let raw = self.raw_on && self.purpose == Purpose::Import;
        [Zone::Field, Zone::Files, Zone::Places].into_iter().chain(raw.then_some(Zone::Raw)).collect()
    }

    pub fn go_zone(&mut self, zone: Zone) {
        if self.zone == Zone::Raw && zone != Zone::Raw {
            self.raw.leave();
        }
        self.zone = zone;
    }

    /// Keys that lead from part to part.
    fn walk(&mut self, event: &KeyEvent) -> bool {
        let zones = self.zones();
        let at = zones.iter().position(|zone| *zone == self.zone).unwrap_or(0);
        let to = match (event.key, event.mods, self.zone) {
            (Key::Tab, Mods::NONE, _) => zones[(at + 1) % zones.len()],
            (Key::Tab, Mods::SHIFT, _) => zones[(at + zones.len() - 1) % zones.len()],
            (Key::Down, Mods::NONE, Zone::Field) => Zone::Files,
            (Key::Left, Mods::NONE, Zone::Files) => Zone::Places,
            (Key::Right, Mods::NONE, Zone::Places) => Zone::Files,
            (Key::Right, Mods::NONE, Zone::Files) if zones.contains(&Zone::Raw) => Zone::Raw,
            _ => return false,
        };
        self.go_zone(to);
        true
    }

    fn picked(&mut self, ctx: &mut Ctx, reply: Reply<Do>) -> Option<Outcome> {
        match reply {
            Reply::Chosen(what) => {
                self.popup = None;
                let outcome = self.run(ctx, what);
                self.tick(ctx);
                outcome
            }
            Reply::Cancelled => {
                self.popup = None;
                None
            }
            _ => None,
        }
    }

    fn answered(&mut self, ctx: &mut Ctx, reply: Answer) -> Option<Outcome> {
        if reply == Answer::None {
            return None;
        }
        match (self.asking.take(), reply) {
            (Some(Asking::WriteOver(path, _)), Answer::Button(1)) => return Some(self.taken(&path)),
            (Some(Asking::NewFolder(_)), Answer::Text(name)) => self.make_folder(ctx, &name),
            _ => {}
        }
        None
    }

    pub fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent) -> Used {
        self.tick(ctx);
        if let Some(popup) = &mut self.popup {
            let reply = popup.mouse(event);
            return (true, self.picked(ctx, reply));
        }
        if let Some(asking) = &mut self.asking {
            let reply = match asking {
                Asking::WriteOver(_, prompt) => prompt.mouse(event).into(),
                Asking::NewFolder(prompt) => prompt.mouse(event).into(),
            };
            return (true, self.answered(ctx, reply));
        }
        let press = event.kind == MouseKind::Down(MouseButton::Left);
        if event.kind == MouseKind::Down(MouseButton::Right) {
            // On a file the menu is about that file.
            self.list.mouse(&MouseEvent { kind: MouseKind::Down(MouseButton::Left), clicks: 1, ..*event });
            self.tick(ctx);
            self.open_menu((event.x, event.y));
            return (true, None);
        }
        if press && self.wave_place.contains(event.x, event.y) {
            return (true, self.run(ctx, Do::Hear));
        }
        let mut outcome = None;
        let mut used = false;
        if !self.field.mouse(event).is_ignored() {
            (used, _) = (true, press.then(|| self.go_zone(Zone::Field)));
        }
        match self.list.mouse(event) {
            Reply::Ignored => {}
            reply => {
                (used, _) = (true, press.then(|| self.go_zone(Zone::Files)));
                if matches!(reply, Reply::Chosen(_)) {
                    outcome = self.choose(ctx);
                }
            }
        }
        match self.place_list.mouse(event) {
            Reply::Ignored => {}
            reply => {
                used = true;
                // One click is enough to go to a place; the wheel only scrolls.
                if press && !matches!(reply, Reply::Used if self.place_list.items().is_empty()) {
                    if let Some(at) = self.place_under(event) {
                        outcome = self.go_to_place(at);
                    }
                }
            }
        }
        if self.raw_on && !self.raw.mouse(event).is_ignored() {
            (used, _) = (true, press.then(|| self.go_zone(Zone::Raw)));
        }
        self.tick(ctx);
        (used, outcome)
    }

    /// The place whose row the pointer is on. A click on it has selected it already.
    fn place_under(&self, event: &MouseEvent) -> Option<usize> {
        let rows = self.places_place.contains(event.x, event.y);
        let row = (event.y - self.places_place.y) / self.row_height.max(1);
        self.place_list.selected().filter(|_| rows && (row as usize) < self.places.len())
    }
}

/// The answer of either kind of question.
#[derive(Clone, Debug, PartialEq)]
enum Answer {
    None,
    Cancel,
    Button(usize),
    Text(String),
}

impl From<Reply<usize>> for Answer {
    fn from(reply: Reply<usize>) -> Self {
        match reply {
            Reply::Chosen(button) => Answer::Button(button),
            Reply::Cancelled => Answer::Cancel,
            _ => Answer::None,
        }
    }
}

impl From<Reply<String>> for Answer {
    fn from(reply: Reply<String>) -> Self {
        match reply {
            Reply::Chosen(text) => Answer::Text(text),
            Reply::Cancelled => Answer::Cancel,
            _ => Answer::None,
        }
    }
}
