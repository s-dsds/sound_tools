//! The pattern editor (F2): notes and values in rows, typed as on the DOS trackers.

use hum_screen::input::KeyEvent;
use hum_screen::{Align, Cells, Color, Screen};
use hum_ui::{Ctx, HelpLine, View};

/// The pattern editor.
#[derive(Default)]
pub struct PatternView {}

impl PatternView {
    pub fn new() -> Self {
        Self::default()
    }
}

impl View for PatternView {
    fn title(&self) -> &'static str {
        "Pattern"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        screen.print_in(area.line(area.row + area.rows / 2), Align::Center, "Pattern: not built yet", ctx.theme.dim, Color::NONE);
    }

    fn key(&mut self, _ctx: &mut Ctx, _event: &KeyEvent) -> bool {
        false
    }

    fn help(&self) -> Vec<HelpLine> {
        Vec::new()
    }
}
