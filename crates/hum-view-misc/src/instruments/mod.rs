//! The instrument list as a screen of its own.

mod draw;
pub mod edit;
pub mod roster;

use crate::commands::{self, Popup};
use crate::look;
use draw::details;
use hum_screen::input::{KeyEvent, MouseEvent};
use hum_screen::widgets::Reply;
use hum_screen::{Cells, Screen};
use hum_ui::{Ctx, HelpLine, View};
use roster::{Do, Roster, Used, TABLE};

/// The instrument list.
pub struct InstrumentsView {
    roster: Roster,
    popup: Option<Popup<Do>>,
    /// Where a menu opened by a key stands.
    corner: (i32, i32),
}

impl Default for InstrumentsView {
    fn default() -> Self {
        Self { roster: Roster::new(), popup: None, corner: (0, 0) }
    }
}

impl InstrumentsView {
    pub fn new() -> Self {
        Self::default()
    }

    fn picked(&mut self, ctx: &mut Ctx, reply: Reply<Do>) {
        match reply {
            Reply::Chosen(what) => {
                self.popup = None;
                self.roster.run(ctx, what);
            }
            Reply::Cancelled => self.popup = None,
            _ => {}
        }
    }
}

/// The keys of the list that are no commands of its menu.
pub fn more_help() -> Vec<HelpLine> {
    [
        ("Moving", "Up  Down  PgUp  PgDn  Home  End", "Choose the instrument that notes are typed with, in every screen"),
        ("Moving", "Esc  right button", "Open the menu"),
        ("Playing", "the piano keys", "Play the chosen instrument, by the place of the keys"),
    ]
    .map(|(group, keys, what)| HelpLine::new(group, keys, what))
    .into()
}

impl View for InstrumentsView {
    fn title(&self) -> &'static str {
        "Instruments"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        let (body, hint) = area.split_bottom(1);
        let (list, side) = if area.cols >= 120 { body.split_right(area.cols / 4) } else { (body, Cells::default()) };
        let list = Cells { cols: list.cols - i32::from(!side.is_empty()), ..list };
        self.roster.draw(ctx, screen, list, true);
        let theme = ctx.theme;
        let song = ctx.song().clone();
        if !side.is_empty() {
            match song.instrument(ctx.session.instrument) {
                Some(instrument) => details(&song, screen, theme, side, instrument),
                None => _ = look::part(screen, theme, side, "", "", false),
            }
        }
        let words = [("piano keys", "play"), ("Enter", "window"), ("Insert", "add"), ("Ctrl+R", "rename"), ("Ctrl+N", "number")];
        let words = [&words[..], &[("Ctrl+Up Down", "move"), ("Esc", "all commands")]].concat();
        look::hints(screen, theme, hint, &words);
        let row = (Roster::row(ctx).unwrap_or(0) - self.roster.bar.position().min(Roster::row(ctx).unwrap_or(0))) as i32;
        let corner = screen.rect_of(Cells::new(list.col + 6, list.row + row + 3, 1, 1));
        self.corner = (corner.x, corner.y);
        self.roster.draw_asking(screen, theme, area);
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
        match self.roster.key(ctx, event) {
            Used::No => false,
            Used::Yes => true,
            Used::Menu => {
                self.popup = Some(Roster::popup(ctx, self.corner));
                true
            }
        }
    }

    fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, _area: Cells) -> bool {
        if let Some(popup) = &mut self.popup {
            let reply = popup.mouse(event);
            self.picked(ctx, reply);
            return true;
        }
        match self.roster.mouse(ctx, event) {
            Used::No => crate::commands::is_right_press(event) && {
                self.popup = Some(Roster::popup(ctx, (event.x, event.y)));
                true
            },
            Used::Yes => true,
            Used::Menu => {
                self.popup = Some(Roster::popup(ctx, (event.x, event.y)));
                true
            }
        }
    }

    fn help(&self) -> Vec<HelpLine> {
        let mut help = more_help();
        help.extend(commands::help(TABLE));
        help
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        self.roster.leave(ctx);
        self.popup = None;
    }

    fn captures_keys(&self) -> bool {
        self.popup.is_some() || self.roster.captures()
    }

    fn close_menu(&mut self) -> bool {
        self.popup.take().is_some() || self.roster.close_menu()
    }

    fn lively(&self, _ctx: &Ctx) -> bool {
        self.roster.is_lively()
    }
}
