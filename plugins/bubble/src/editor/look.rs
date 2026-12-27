//! The look: wood-dark and warm, with the colours of the drawbars.

use ui_kit::{Align, Color, Rect, Text, Theme, Ui};

pub static THEME: Theme = Theme {
    bg: Color::hex(0x100e0c),
    panel: Color::hex(0x1c1916),
    well: Color::hex(0x0b0a08),
    control: Color::hex(0x302b26),
    control_hover: Color::hex(0x403a33),
    border: Color::hex(0x38322b),
    text: Color::hex(0xf4ecdc),
    text_dim: Color::hex(0xb5aa98),
    text_faint: Color::hex(0x85796a),
    accent: Color::hex(0xf0a63a),
    accent2: Color::hex(0x62b58f),
    danger: Color::hex(0xe5543f),
    radius: 5.0,
    font_small: 11.0,
    font: 12.5,
    font_large: 16.0,
};

pub const INK: Color = Color::hex(0x17130f);
pub const CREAM: Color = Color::hex(0xefe5cf);
pub const RUST: Color = Color::hex(0xc65f37);
pub const COAL: Color = Color::hex(0x4a4640);
pub const GOLD: Color = Color::hex(0xf0a63a);
pub const GREEN: Color = Color::hex(0x62b58f);
pub const RED: Color = Color::hex(0xe5543f);

pub fn heading(ui: &mut Ui, rect: Rect, text: &str) {
    ui.p.text_in(rect, text, Text::new(11.5, ui.theme.text_dim).bold());
}

pub fn centred(ui: &mut Ui, rect: Rect, text: &str, size: f32, color: Color) {
    ui.p.text_in(rect, text, Text::new(size, color).align(Align::Center));
}
