//! The arrangement (F11): lanes of pattern clips, audio clips and envelopes, in two orientations.
//!
//! * `edit`: the changes of a song, as plain functions.
//! * `layout`: which pixels show which time and which lane.
//! * `state`: the cursor, what is marked and picked.
//! * `commands`: the table of commands with their keys; `run`, `sound` and `lines` carry them out.
//! * `keys`, `mouse`, `drag`: what the user does.
//! * `down`, `across`, `pictures`, `chrome`: drawing.
//! * `ask`, `details`: menus, lists, prompts and the form for a clip's numbers.

mod across;
mod ask;
mod chrome;
mod commands;
mod details;
mod down;
mod drag;
mod edit;
mod grid;
mod keys;
mod layout;
mod lines;
mod mouse;
mod pictures;
mod run;
mod sound;
mod state;
#[cfg(test)]
mod tests;
mod words;

use ask::Ask;
use hum_link::Play;
use hum_screen::input::{KeyEvent, MouseEvent};
use hum_screen::{Cells, Screen};
use hum_ui::{Ctx, HelpLine, View};
pub use state::ArrangeView;

impl View for ArrangeView {
    fn title(&self) -> &'static str {
        "Arrangement"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        self.settle(ctx);
        self.paint(ctx, screen, area);
    }

    fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        self.settle(ctx);
        self.on_key(ctx, event)
    }

    fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, area: Cells) -> bool {
        self.settle(ctx);
        self.on_mouse(ctx, event, area)
    }

    fn help(&self) -> Vec<HelpLine> {
        commands::help(self.across)
    }

    fn enter(&mut self, _ctx: &mut Ctx) {
        self.reveal = true;
    }

    fn leave(&mut self, _ctx: &mut Ctx) {
        self.drag = None;
        self.ask = None;
        self.typed = None;
    }

    fn captures_keys(&self) -> bool {
        self.ask.is_some()
    }

    fn close_menu(&mut self) -> bool {
        let chooses = match &self.ask {
            Some(Ask::Menu(_) | Ask::Pick(_)) => true,
            Some(Ask::Details(details)) => !details.is_typing(),
            Some(Ask::Text(..)) | None => false,
        };
        if chooses {
            self.ask = None;
        }
        chooses
    }

    fn play_from_cursor(&self, ctx: &Ctx) -> Option<Play> {
        Some(Play::Song { from: ctx.session.beat })
    }

    fn lively(&self, ctx: &Ctx) -> bool {
        // The engine can only be asked by one who may change it; a song that plays is drawn again anyway.
        let _ = ctx;
        self.playing
    }
}
