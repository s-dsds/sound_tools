//! The arrangement (F11): lanes of pattern clips, audio clips and envelopes, in two orientations.

use hum_screen::input::KeyEvent;
use hum_screen::{Align, Cells, Color, Screen};
use hum_ui::{Ctx, HelpLine, View};

/// The arrangement, vertical or horizontal as the session says.
#[derive(Default)]
pub struct ArrangeView {}

impl ArrangeView {
    pub fn new() -> Self {
        Self::default()
    }
}

impl View for ArrangeView {
    fn title(&self) -> &'static str {
        "Arrangement"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        screen.print_in(area.line(area.row + area.rows / 2), Align::Center, "Arrangement: not built yet", ctx.theme.dim, Color::NONE);
    }

    fn key(&mut self, _ctx: &mut Ctx, _event: &KeyEvent) -> bool {
        false
    }

    fn help(&self) -> Vec<HelpLine> {
        Vec::new()
    }
}
