//! The machine view (F4): machines as boxes, cables between them, and an inspector for what is selected.

use hum_screen::input::KeyEvent;
use hum_screen::{Align, Cells, Color, Screen};
use hum_ui::{Ctx, HelpLine, View};

/// The machine view.
#[derive(Default)]
pub struct MachinesView {}

impl MachinesView {
    pub fn new() -> Self {
        Self::default()
    }
}

impl View for MachinesView {
    fn title(&self) -> &'static str {
        "Machines"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        screen.print_in(area.line(area.row + area.rows / 2), Align::Center, "Machines: not built yet", ctx.theme.dim, Color::NONE);
    }

    fn key(&mut self, _ctx: &mut Ctx, _event: &KeyEvent) -> bool {
        false
    }

    fn help(&self) -> Vec<HelpLine> {
        Vec::new()
    }
}
