//! Five looks for one window: a dark stage each, and one colour that is lit.

use string_engine::Kind;
use ui_kit::{Color, Theme};

/// What kind of thing a style is, for the colours of pads and pattern steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Rings.
    Note,
    /// Short, muted, choked.
    Short,
    /// Hardly a pitch.
    Dead,
    /// Slides, bends, falls, hammers.
    Moving,
    /// Everything out of the ordinary.
    Special,
}

/// The family of style `index`.
pub fn family(kind: Kind, index: usize) -> Family {
    use Family::*;
    let all: [Family; 12] = match kind {
        Kind::Upright => [Note, Note, Note, Note, Dead, Short, Special, Moving, Moving, Moving, Special, Dead],
        Kind::Offbeat => [Short, Note, Dead, Short, Note, Note, Moving, Moving, Short, Special, Special, Special],
        Kind::Wacka => [Short, Note, Dead, Dead, Moving, Moving, Note, Moving, Moving, Moving, Special, Special],
        Kind::Roots => [Note, Note, Short, Note, Dead, Short, Moving, Moving, Moving, Special, Note, Special],
        // Has no styles.
        Kind::Dubwise => [Note; 12],
    };
    all.get(index).copied().unwrap_or(Note)
}

/// The colours of one plugin. The layout and everything else is the same in all of them.
pub struct Look {
    pub kind: Kind,
    /// Dark. `accent` is the one colour of the instrument: what is chosen, what sounds, what can be
    /// dragged. `accent2` stands beside it for the second thing of a drawing (the palm, the pedal, the
    /// style keys), `danger` for what is loud, hard or fed back, and for trouble.
    pub theme: Theme,
    /// Text on something lit in the accent colour.
    pub ink: Color,
    /// Colours by [`Family`], in its order.
    pub families: [Color; 5],
    /// One line for the hint line while the pointer rests nowhere in particular.
    pub words: &'static str,
}

impl Look {
    pub fn family(&self, style: usize) -> Color {
        self.families[family(self.kind, style) as usize]
    }
}

/// Window, panels, lines; text, dim and faint; the three colours.
const fn theme([bg, panel, line]: [u32; 3], text: [u32; 3], accents: [u32; 3]) -> Theme {
    Theme {
        bg: Color::hex(bg),
        panel: Color::hex(panel),
        well: Color::hex(bg),
        control: Color::hex(line),
        control_hover: lighter(line),
        border: Color::hex(line),
        text: Color::hex(text[0]),
        text_dim: Color::hex(text[1]),
        text_faint: Color::hex(text[2]),
        accent: Color::hex(accents[0]),
        accent2: Color::hex(accents[1]),
        danger: Color::hex(accents[2]),
        radius: 8.0,
        font_small: 11.0,
        font: 12.0,
        font_large: 14.0,
    }
}

/// A control under the pointer.
const fn lighter(rgb: u32) -> Color {
    const fn up(v: u32) -> u8 {
        let v = (v & 0xff) + 0x12;
        if v > 0xff { 0xff } else { v as u8 }
    }
    Color(up(rgb >> 16), up(rgb >> 8), up(rgb), 0xff)
}

const fn look(kind: Kind, theme: Theme, short: u32, words: &'static str) -> Look {
    let families = [theme.accent, Color::hex(short), theme.text_dim, theme.accent2, theme.danger];
    Look { kind, ink: theme.bg, families, theme, words }
}

/// A club at night: blue, and one warm lamp.
pub static UPRIGHT: Look = look(
    Kind::Upright,
    theme([0x0a0d14, 0x131924, 0x27324a], [0xecf1f8, 0x8b99b0, 0x74829a], [0x5fb0ff, 0xf2c179, 0xff6a5c]),
    0xa9c6e6,
    "Slide along the keys for legato  \u{b7}  Harder toward the front of a key",
);

/// Two-tone: black, white, and a green like an old amp's lamp.
pub static OFFBEAT: Look = look(
    Kind::Offbeat,
    theme([0x0c0f0f, 0x151a1a, 0x2a3333], [0xf4f2ea, 0x8f9896, 0x77807e], [0x35d0b4, 0xf3e3b0, 0xff5a45]),
    0x9ae0d2,
    "Hold a chord as you know it: it is fingered as a guitarist would",
);

/// Tubes and brass.
pub static WACKA: Look = look(
    Kind::Wacka,
    theme([0x120d0b, 0x1c1411, 0x36271f], [0xf8ebdd, 0x9c8576, 0x887263], [0xff8a1f, 0xffd05a, 0xff4a3a]),
    0xe0b48c,
    "Hold a chord as you know it: it is fingered as a guitarist would",
);

/// The dark in front of a sound system.
pub static ROOTS: Look = look(
    Kind::Roots,
    theme([0x0a0e0b, 0x121813, 0x25302a], [0xf2efdf, 0x84907f, 0x737f6e], [0xf5b82e, 0x3fae5a, 0xe2403a]),
    0xd8cfa0,
    "Slide along the keys for legato  \u{b7}  Harder toward the front of a key",
);

/// The lamp behind the needles of an old desk: between amber and green, on dark felt.
pub static DUBWISE: Look = look(
    Kind::Dubwise,
    theme([0x0d0d09, 0x17170f, 0x313022], [0xf4f0e4, 0x9b9882, 0x83806b], [0xccd45a, 0xf0a65c, 0xff5b45]),
    0xe6e3bc,
    "What goes in comes out, and what echoes and rings beside it is made here",
);

/// The look of `kind`.
pub fn of(kind: Kind) -> &'static Look {
    match kind {
        Kind::Upright => &UPRIGHT,
        Kind::Offbeat => &OFFBEAT,
        Kind::Wacka => &WACKA,
        Kind::Roots => &ROOTS,
        Kind::Dubwise => &DUBWISE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(c: Color) -> f32 {
        let part = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(c.0) + 0.7152 * part(c.1) + 0.0722 * part(c.2)
    }

    /// As the web's accessibility rules measure it.
    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn everything_can_be_read_in_every_look() {
        for kind in Kind::ALL {
            let l = of(kind);
            let t = &l.theme;
            assert_eq!(l.kind, kind);
            for (what, text, on, least) in [
                ("text", t.text, t.panel, 7.0),
                ("dim text", t.text_dim, t.panel, 4.5),
                ("faint text", t.text_faint, t.panel, 3.4),
                ("faint text on the window", t.text_faint, t.bg, 3.4),
                ("text on a control", t.text, t.control, 6.0),
                ("ink", l.ink, t.accent, 6.0),
                ("trouble", t.danger, t.panel, 4.0),
            ] {
                assert!(contrast(text, on) >= least, "{kind:?}: {what} {:.1}", contrast(text, on));
            }
        }
    }

    #[test]
    fn no_two_instruments_are_lit_in_the_same_colour() {
        let far = |a: Color, b: Color| a.0.abs_diff(b.0).max(a.1.abs_diff(b.1)).max(a.2.abs_diff(b.2));
        for (i, a) in Kind::ALL.into_iter().enumerate() {
            assert!(light(of(a).theme.bg) < 0.01, "{a:?} is dark");
            assert!(Kind::ALL[..i].iter().all(|b| far(of(a).theme.accent, of(*b).theme.accent) > 40), "{a:?}");
        }
    }

    #[test]
    fn families_have_colours_of_their_own() {
        for kind in Kind::INSTRUMENTS {
            let colors = of(kind).families;
            for (i, a) in colors.iter().enumerate() {
                assert!(colors[..i].iter().all(|b| a != b));
            }
            let used: Vec<Family> = (0..12).map(|i| family(kind, i)).collect();
            let all = [Family::Note, Family::Short, Family::Dead, Family::Moving, Family::Special];
            assert!(all.iter().all(|f| used.contains(f)));
        }
    }
}
