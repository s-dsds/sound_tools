//! The program's side of the contract, for tests: a view, a song on a stand-in engine and a screen in memory.

use crate::{Action, Ctx, Session, View};
use hum_link::Fake;
use hum_ops::Workspace;
use hum_screen::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind, Physical};
use hum_screen::{Cells, Screen, Theme};
use hum_song::Song;
use std::path::Path;

pub struct Harness<V: View> {
    pub view: V,
    pub ws: Workspace,
    pub session: Session,
    pub screen: Screen,
    pub theme: Theme,
    /// Everything the view asked for, in order. Nothing carries them out here.
    pub actions: Vec<Action>,
    pub now: f64,
}

impl<V: View> Harness<V> {
    /// A screen of 1600 by 1000 pixels: 200 by 62 cells in the tall font.
    pub fn new(view: V) -> Self {
        Self::sized(view, 1600, 1000)
    }

    pub fn sized(view: V, width: i32, height: i32) -> Self {
        let mut harness = Self {
            view,
            ws: Workspace::new(Box::new(Fake::with_plugins())),
            session: Session::default(),
            screen: Screen::new(width, height),
            theme: Theme::AMBER,
            actions: Vec::new(),
            now: 0.0,
        };
        harness.session.settle(&harness.ws.song().clone());
        harness.with(|view, ctx| view.enter(ctx));
        harness
    }

    /// Starts from this song instead of the empty one.
    pub fn with_song(mut self, song: Song) -> Self {
        self.ws.replace(song, None);
        self.session.settle(&self.ws.song().clone());
        self
    }

    /// The cells a view gets: all but the top line and the status line, as in the program.
    pub fn area(&self) -> Cells {
        let all = self.screen.cells();
        Cells::new(all.col, all.row + 1, all.cols, (all.rows - 2).max(0))
    }

    /// Runs something with the view and a context, as the program would. The session is settled afterwards, as
    /// the program does after every call that may have changed the song.
    pub fn with<R>(&mut self, call: impl FnOnce(&mut V, &mut Ctx) -> R) -> R {
        let mut ctx =
            Ctx { ws: &mut self.ws, session: &mut self.session, theme: &self.theme, actions: &mut self.actions, now: self.now };
        let result = call(&mut self.view, &mut ctx);
        self.session.settle(&self.ws.song().clone());
        result
    }

    pub fn song(&self) -> &Song {
        self.ws.song()
    }

    /// The stand-in engine: what was asked of it, and what it shall answer.
    pub fn fake(&mut self) -> &mut Fake {
        self.ws.link().as_any().downcast_mut::<Fake>().expect("the harness runs on the stand-in engine")
    }

    // Keys.

    pub fn key(&mut self, event: KeyEvent) -> bool {
        self.with(|view, ctx| view.key(ctx, &event))
    }

    /// A key that types nothing goes down and comes up: Enter, an arrow, F5.
    pub fn press(&mut self, key: Key) -> bool {
        self.press_with(Mods::NONE, key)
    }

    pub fn press_with(&mut self, mods: Mods, key: Key) -> bool {
        let down = KeyEvent::press(key).with(mods);
        let used = self.key(down.clone());
        self.key(KeyEvent { down: false, ..down });
        used
    }

    /// A key goes down and comes up by its place on a US keyboard: `tap(Physical::KeyZ)` plays the first piano key
    /// whatever the layout.
    pub fn tap(&mut self, key: Physical) -> bool {
        self.tap_with(Mods::NONE, key)
    }

    pub fn tap_with(&mut self, mods: Mods, key: Physical) -> bool {
        let used = self.hold_with(mods, key);
        self.release(key);
        used
    }

    /// A key goes down and stays down.
    pub fn hold(&mut self, key: Physical) -> bool {
        self.hold_with(Mods::NONE, key)
    }

    pub fn hold_with(&mut self, mods: Mods, key: Physical) -> bool {
        self.key(Self::event(key, mods, true))
    }

    pub fn release(&mut self, key: Physical) -> bool {
        self.key(Self::event(key, Mods::NONE, false))
    }

    /// Types text on a US keyboard, a key down and up for each character.
    pub fn type_text(&mut self, text: &str) {
        for ch in text.chars() {
            let place = Physical::of_us_char(ch).unwrap_or(Physical::Unknown);
            let mods = if ch.is_uppercase() { Mods::SHIFT } else { Mods::NONE };
            let down = KeyEvent::typed(ch).at(place).with(mods);
            self.key(down.clone());
            self.key(KeyEvent { down: false, ..down });
        }
    }

    fn event(key: Physical, mods: Mods, down: bool) -> KeyEvent {
        let ch = key.us_char().map(|ch| if mods.shift { ch.to_ascii_uppercase() } else { ch });
        let named = match key {
            Physical::Enter | Physical::NumpadEnter => Some(Key::Enter),
            Physical::Escape => Some(Key::Esc),
            Physical::Tab => Some(Key::Tab),
            Physical::Space => Some(Key::Space),
            Physical::Backspace => Some(Key::Backspace),
            Physical::Insert => Some(Key::Insert),
            Physical::Delete => Some(Key::Delete),
            Physical::Home => Some(Key::Home),
            Physical::End => Some(Key::End),
            Physical::PageUp => Some(Key::PageUp),
            Physical::PageDown => Some(Key::PageDown),
            Physical::ArrowUp => Some(Key::Up),
            Physical::ArrowDown => Some(Key::Down),
            Physical::ArrowLeft => Some(Key::Left),
            Physical::ArrowRight => Some(Key::Right),
            _ => None,
        };
        let key_value = named.or(ch.map(Key::Char)).unwrap_or(Key::Unidentified);
        let text = if named.is_none() { ch.map(|ch| ch.to_string()) } else { None };
        KeyEvent { physical: key, key: key_value, text, mods, repeat: false, down }
    }

    // Mouse.

    pub fn mouse(&mut self, event: MouseEvent) -> bool {
        let area = self.area();
        self.with(|view, ctx| view.mouse(ctx, &event, area))
    }

    /// The left button goes down and comes up in the middle of a cell.
    pub fn click(&mut self, col: i32, row: i32) {
        let (x, y) = self.middle_of(col, row);
        self.mouse(MouseEvent::down(x, y));
        self.mouse(MouseEvent::up(x, y));
    }

    pub fn right_click(&mut self, col: i32, row: i32) {
        let (x, y) = self.middle_of(col, row);
        let down = MouseEvent { kind: MouseKind::Down(MouseButton::Right), ..MouseEvent::down(x, y) };
        self.mouse(down);
        self.mouse(MouseEvent { kind: MouseKind::Up(MouseButton::Right), ..down });
    }

    /// The left button goes down in one cell, moves in a few steps and comes up in another.
    pub fn drag(&mut self, from: (i32, i32), to: (i32, i32)) {
        let (x0, y0) = self.middle_of(from.0, from.1);
        let (x1, y1) = self.middle_of(to.0, to.1);
        self.mouse(MouseEvent::down(x0, y0));
        for step in 1..=4 {
            self.mouse(MouseEvent::moved(x0 + (x1 - x0) * step / 4, y0 + (y1 - y0) * step / 4));
        }
        self.mouse(MouseEvent::up(x1, y1));
    }

    /// The pixel in the middle of a cell of the screen's font.
    pub fn middle_of(&self, col: i32, row: i32) -> (i32, i32) {
        self.screen.rect_of(Cells::new(col, row, 1, 1)).center()
    }

    // Looking.

    /// Draws the view on a cleared screen.
    pub fn draw(&mut self) -> &Screen {
        let area = self.area();
        self.screen.clear(self.theme.background);
        let mut ctx =
            Ctx { ws: &mut self.ws, session: &mut self.session, theme: &self.theme, actions: &mut self.actions, now: self.now };
        self.view.draw(&mut ctx, &mut self.screen, area);
        &self.screen
    }

    /// Draws, and gives the screen as text: one line for each row of cells.
    pub fn text(&mut self) -> String {
        self.draw().dump_text()
    }

    /// Draws, and says whether this text is somewhere on the screen.
    pub fn shows(&mut self, text: &str) -> bool {
        self.draw().find(text).is_some()
    }

    /// Draws, and writes the picture.
    pub fn save_png(&mut self, path: impl AsRef<Path>) -> std::io::Result<()> {
        if let Some(folder) = path.as_ref().parent() {
            std::fs::create_dir_all(folder)?;
        }
        self.draw().save_png(path)
    }

    // What the view asked for.

    /// The lines sent to the status bar so far.
    pub fn said(&self) -> Vec<&str> {
        self.actions.iter().filter_map(|action| if let Action::Say(text) = action { Some(text.as_str()) } else { None }).collect()
    }

    pub fn take_actions(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HelpLine, Which};
    use hum_screen::Color;

    /// Shows the song's title and what was typed; Enter writes it into the title.
    #[derive(Default)]
    struct Probe {
        typed: String,
        clicks: Vec<(i32, i32)>,
        area: Option<Cells>,
    }

    impl View for Probe {
        fn title(&self) -> &'static str {
            "Probe"
        }

        fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
            self.area = Some(area);
            let title = ctx.song().title.clone();
            screen.print(area.col, area.row, &format!("title:{title} typed:{}", self.typed), ctx.theme.text, Color::NONE);
        }

        fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
            if !event.down {
                return false;
            }
            match event.key {
                Key::Enter => {
                    let title = self.typed.clone();
                    ctx.edit("Title", |song| {
                        if title.is_empty() {
                            return Err("a title needs letters".into());
                        }
                        song.title = title;
                        Ok(())
                    });
                    true
                }
                Key::F4 => {
                    ctx.show(Which::Machines);
                    true
                }
                _ => match event.typed_text() {
                    Some(text) => {
                        self.typed.push_str(text);
                        true
                    }
                    None => false,
                },
            }
        }

        fn mouse(&mut self, _ctx: &mut Ctx, event: &MouseEvent, _area: Cells) -> bool {
            if matches!(event.kind, MouseKind::Down(MouseButton::Left)) {
                self.clicks.push((event.x, event.y));
            }
            true
        }

        fn help(&self) -> Vec<HelpLine> {
            vec![HelpLine::new("Probe", "Enter", "Write what was typed into the title")]
        }
    }

    #[test]
    fn typed_text_reaches_the_view_and_an_edit_reaches_the_song() {
        let mut h = Harness::new(Probe::default());
        h.type_text("Dub One");
        assert!(h.press(Key::Enter));
        assert_eq!(h.song().title, "Dub One");
        assert!(h.shows("title:Dub One typed:Dub One"));
        assert_eq!(h.ws.undo().as_deref(), Some("Title"));
        assert!(h.shows("title: typed:Dub One"));
    }

    #[test]
    fn a_refused_edit_changes_nothing_and_tells_why() {
        let mut h = Harness::new(Probe::default());
        h.press(Key::Enter);
        assert_eq!(h.said(), ["a title needs letters"]);
        assert!(!h.ws.is_dirty());
    }

    #[test]
    fn the_view_gets_all_cells_but_the_first_and_last_line() {
        let mut h = Harness::new(Probe::default());
        h.draw();
        assert_eq!(h.view.area, Some(Cells::new(0, 1, 200, 60)));
        assert_eq!(h.screen.find("title:"), Some((0, 1)));
    }

    #[test]
    fn a_click_lands_in_the_middle_of_its_cell() {
        let mut h = Harness::new(Probe::default());
        h.click(10, 3);
        assert_eq!(h.view.clicks, [(84, 56)]);
    }

    #[test]
    fn what_the_view_asks_for_is_kept_in_order() {
        let mut h = Harness::new(Probe::default());
        h.press(Key::Enter);
        h.press(Key::F4);
        let actions = h.take_actions();
        assert!(matches!(actions[0], Action::Say(_)));
        assert!(matches!(actions[1], Action::Show(Which::Machines)));
        assert!(h.actions.is_empty());
    }

    #[test]
    fn a_key_tapped_by_its_place_carries_what_a_us_keyboard_types_there() {
        let mut h = Harness::new(Probe::default());
        h.tap(Physical::KeyQ);
        h.tap_with(Mods::SHIFT, Physical::KeyW);
        h.tap(Physical::Digit2);
        assert_eq!(h.view.typed, "qW2");
    }

    #[test]
    fn the_stand_in_engine_can_be_reached() {
        let mut h = Harness::new(Probe::default());
        h.fake().status.playing = true;
        assert!(h.ws.link().status().playing);
        assert!(h.fake().called("set_song"));
    }
}
