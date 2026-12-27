//! The sample pool and the sample editor (F3).

use hum_screen::input::KeyEvent;
use hum_screen::{Align, Cells, Color, Screen};
use hum_ui::{Ctx, HelpLine, View};

/// The sample pool and editor.
#[derive(Default)]
pub struct SamplesView {}

impl SamplesView {
    pub fn new() -> Self {
        Self::default()
    }
}

impl View for SamplesView {
    fn title(&self) -> &'static str {
        "Samples"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        screen.print_in(area.line(area.row + area.rows / 2), Align::Center, "Samples: not built yet", ctx.theme.dim, Color::NONE);
    }

    fn key(&mut self, _ctx: &mut Ctx, _event: &KeyEvent) -> bool {
        false
    }

    fn help(&self) -> Vec<HelpLine> {
        Vec::new()
    }
}
