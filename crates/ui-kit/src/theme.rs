//! The look shared by every editor built with this toolkit.

use crate::paint::Color;

#[derive(Clone, Debug)]
pub struct Theme {
    /// Window background.
    pub bg: Color,
    /// Raised surfaces: panels, cards.
    pub panel: Color,
    /// Recessed surfaces: editors, wells, track of a control.
    pub well: Color,
    /// Controls at rest / hovered.
    pub control: Color,
    pub control_hover: Color,
    pub border: Color,
    pub text: Color,
    pub text_dim: Color,
    pub text_faint: Color,
    /// Primary accent: the record, the selected thing.
    pub accent: Color,
    /// Secondary accent: the fader.
    pub accent2: Color,
    pub danger: Color,
    pub radius: f32,
    pub font_small: f32,
    pub font: f32,
    pub font_large: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            bg: Color::hex(0x0e1014),
            panel: Color::hex(0x171a21),
            well: Color::hex(0x0a0b0e),
            control: Color::hex(0x232733),
            control_hover: Color::hex(0x2e3442),
            border: Color::hex(0x2a2f3b),
            text: Color::hex(0xe8ebf2),
            text_dim: Color::hex(0x9aa3b5),
            text_faint: Color::hex(0x5d6576),
            accent: Color::hex(0xff7a3d),
            accent2: Color::hex(0x35d6c2),
            danger: Color::hex(0xff5468),
            radius: 6.0,
            font_small: 11.0,
            font: 13.0,
            font_large: 16.0,
        }
    }
}
