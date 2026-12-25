//! Four looks for one window: colours, knobs, and what the drawings on the stage are painted in.
//!
//! Upright is a record sleeve of a jazz label at night, Offbeat a two-tone single, Wacka a
//! seventies living room, Roots the dark in front of a sound system.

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
    };
    all.get(index).copied().unwrap_or(Note)
}

/// What the cap of a knob looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    /// A turned cap with a line.
    Line,
    /// A cap with a dot of paint.
    Dot,
    /// A pointer across the cap, as on old amps.
    Pointer,
}

pub struct Knob {
    pub cap: Cap,
    /// Lit from above.
    pub face: (Color, Color),
    pub rim: Color,
    pub mark: Color,
    /// The arc behind the value.
    pub track: Color,
}

/// The hand on the strings: a print in the colours of the look, nobody's in particular.
pub struct Hand {
    pub fill: Color,
    /// Between the fingers and around them.
    pub line: Color,
    pub cuff: Color,
    pub sleeve: Color,
    /// Bands around the cuff.
    pub bands: &'static [Color],
    pub pick: Color,
}

pub struct Look {
    pub kind: Kind,
    pub theme: Theme,
    /// Text on something lit in the accent colour.
    pub ink: Color,
    /// The arc of a knob under the pointer, the brightest text.
    pub bright: Color,
    pub knob: Knob,
    /// Colours by [`Family`], in its order.
    pub families: [Color; 5],
    /// Keys: white, black; and the zones under and over the instrument.
    pub keys: (Color, Color),
    pub zones: (Color, Color),
    /// The stage behind everything.
    pub stage: Color,
    pub hand: Hand,
    /// Dots where fingers are, and the text on them.
    pub finger: (Color, Color),
    /// One line about it for the window's idle hint.
    pub words: &'static str,
}

impl Look {
    pub fn family(&self, style: usize) -> Color {
        self.families[family(self.kind, style) as usize]
    }
}

/// The theme of a look from the colours that differ.
#[allow(clippy::too_many_arguments)]
const fn theme(bg: u32, panel: u32, well: u32, control: u32, hover: u32, border: u32, text: [u32; 3], accents: [u32; 3]) -> Theme {
    Theme {
        bg: Color::hex(bg),
        panel: Color::hex(panel),
        well: Color::hex(well),
        control: Color::hex(control),
        control_hover: Color::hex(hover),
        border: Color::hex(border),
        text: Color::hex(text[0]),
        text_dim: Color::hex(text[1]),
        text_faint: Color::hex(text[2]),
        accent: Color::hex(accents[0]),
        accent2: Color::hex(accents[1]),
        danger: Color::hex(accents[2]),
        radius: 5.0,
        font_small: 11.0,
        font: 12.5,
        font_large: 15.0,
    }
}

pub static UPRIGHT: Look = Look {
    kind: Kind::Upright,
    theme: theme(
        0x0b1119, 0x141d2a, 0x080d14, 0x223044, 0x30435c, 0x27364b,
        [0xeaf0f7, 0xa3b3c7, 0x71839b],
        [0xf0b35a, 0x5da9e9, 0xff6b5e],
    ),
    ink: Color::hex(0x14100a),
    bright: Color::hex(0xffe3b0),
    knob: Knob {
        cap: Cap::Line,
        face: (Color::hex(0x35475f), Color::hex(0x1a2535)),
        rim: Color::hex(0x0a0f17),
        mark: Color::hex(0xf5e4c4),
        track: Color::hex(0x253347),
    },
    families: [Color::hex(0xf0b35a), Color::hex(0x5da9e9), Color::hex(0x8496ad), Color::hex(0x62d0b4), Color::hex(0xe58a9b)],
    keys: (Color::hex(0xd9dee6), Color::hex(0x18202c)),
    zones: (Color::hex(0x5da9e9), Color::hex(0xf0b35a)),
    stage: Color::hex(0x0d2038),
    hand: Hand {
        fill: Color::hex(0xb6cbe2),
        line: Color::hex(0x10233c),
        cuff: Color::hex(0xf4f1e8),
        sleeve: Color::hex(0x14263d),
        bands: &[],
        pick: Color::hex(0xf0b35a),
    },
    finger: (Color::hex(0xf0b35a), Color::hex(0x1a1206)),
    words: "Drag the hand along the strings, or up for more attack  \u{b7}  Click a string to hear it",
};

pub static OFFBEAT: Look = Look {
    kind: Kind::Offbeat,
    theme: theme(
        0xe9dfc8, 0xf8f2e3, 0xe0d5bb, 0xe6dcc4, 0xd8ccae, 0xcfc3a5,
        [0x1b1a17, 0x55504a, 0x777063],
        [0xd8402c, 0x0f7d74, 0xb3261e],
    ),
    ink: Color::hex(0xfff8ea),
    bright: Color::hex(0x000000),
    knob: Knob {
        cap: Cap::Pointer,
        face: (Color::hex(0x3b3833), Color::hex(0x151412)),
        rim: Color::hex(0x0c0b0a),
        mark: Color::hex(0xfaf4e6),
        track: Color::hex(0xd6caad),
    },
    families: [Color::hex(0x0f7d74), Color::hex(0xd8402c), Color::hex(0x8d8575), Color::hex(0xd99a1c), Color::hex(0x6b4fa0)],
    keys: (Color::hex(0xffffff), Color::hex(0x1b1a17)),
    zones: (Color::hex(0x0f7d74), Color::hex(0xd8402c)),
    stage: Color::hex(0x14776f),
    hand: Hand {
        fill: Color::hex(0x1b1a17),
        line: Color::hex(0xfaf4e6),
        cuff: Color::hex(0xfdf9ee),
        sleeve: Color::hex(0x1b1a17),
        bands: &[],
        pick: Color::hex(0xd8402c),
    },
    finger: (Color::hex(0xd8402c), Color::hex(0xffffff)),
    words: "Drag the hand along the strings, or up for more attack  \u{b7}  Click a string to hear it",
};

pub static WACKA: Look = Look {
    kind: Kind::Wacka,
    theme: theme(
        0x1c110b, 0x2b1a10, 0x140b06, 0x47301f, 0x5e4029, 0x4a3221,
        [0xf9ead0, 0xd0b694, 0x9c8163],
        [0xf5841f, 0xecb93d, 0xff5a4a],
    ),
    ink: Color::hex(0x1f0f06),
    bright: Color::hex(0xfff3d9),
    knob: Knob {
        cap: Cap::Dot,
        face: (Color::hex(0xefdfc0), Color::hex(0xb89a70)),
        rim: Color::hex(0x120905),
        mark: Color::hex(0xc23d1a),
        track: Color::hex(0x4b3322),
    },
    families: [Color::hex(0xecb93d), Color::hex(0xf5841f), Color::hex(0xa98f72), Color::hex(0x9cc05a), Color::hex(0xe4572e)],
    keys: (Color::hex(0xf6e7c9), Color::hex(0x2a170c)),
    zones: (Color::hex(0xecb93d), Color::hex(0xe4572e)),
    stage: Color::hex(0x3a1f10),
    hand: Hand {
        fill: Color::hex(0x5b3589),
        line: Color::hex(0xf9ead0),
        cuff: Color::hex(0xf9ead0),
        sleeve: Color::hex(0xc8401f),
        bands: &[Color::hex(0xf5841f), Color::hex(0xecb93d)],
        pick: Color::hex(0xecb93d),
    },
    finger: (Color::hex(0xc8401f), Color::hex(0xfff3d9)),
    words: "Drag the pedal, the hand along the strings, or the palm  \u{b7}  Click a string to hear it",
};

pub static ROOTS: Look = Look {
    kind: Kind::Roots,
    theme: theme(
        0x0a0c0a, 0x141815, 0x060706, 0x262c26, 0x363e36, 0x2a312a,
        [0xf1efe2, 0xacb0a0, 0x7a8073],
        [0xf2b632, 0x3da85f, 0xe5483a],
    ),
    ink: Color::hex(0x141003),
    bright: Color::hex(0xffeaa8),
    knob: Knob {
        cap: Cap::Pointer,
        face: (Color::hex(0x3a3f39), Color::hex(0x161a16)),
        rim: Color::hex(0x050605),
        mark: Color::hex(0xf2b632),
        track: Color::hex(0x272d27),
    },
    families: [Color::hex(0xf2b632), Color::hex(0x3da85f), Color::hex(0x858b7d), Color::hex(0xe07a33), Color::hex(0xe5483a)],
    keys: (Color::hex(0xdcdccd), Color::hex(0x171a16)),
    zones: (Color::hex(0x3da85f), Color::hex(0xe5483a)),
    stage: Color::hex(0x101210),
    hand: Hand {
        fill: Color::hex(0x1b211b),
        line: Color::hex(0xf2b632),
        cuff: Color::hex(0x23281f),
        sleeve: Color::hex(0x3a4330),
        bands: &[Color::hex(0xf2b632)],
        pick: Color::hex(0xe8dcc0),
    },
    finger: (Color::hex(0xf2b632), Color::hex(0x141003)),
    words: "Drag the hand along the strings, or the foam under them  \u{b7}  Click a string to hear it",
};

/// The look of `kind`.
pub fn of(kind: Kind) -> &'static Look {
    match kind {
        Kind::Upright => &UPRIGHT,
        Kind::Offbeat => &OFFBEAT,
        Kind::Wacka => &WACKA,
        Kind::Roots => &ROOTS,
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
                ("ink", l.ink, t.accent, 4.0),
                ("a finger", l.finger.1, l.finger.0, 4.0),
                ("trouble", t.danger, t.panel, 4.0),
            ] {
                assert!(contrast(text, on) >= least, "{kind:?}: {what} {:.1}", contrast(text, on));
            }
        }
    }

    #[test]
    fn families_have_colours_of_their_own() {
        for kind in Kind::ALL {
            let colors = of(kind).families;
            for (i, a) in colors.iter().enumerate() {
                assert!(colors[..i].iter().all(|b| a != b));
            }
            let used: Vec<Family> = (0..12).map(|i| family(kind, i)).collect();
            assert!([Family::Note, Family::Short, Family::Dead, Family::Moving, Family::Special].iter().all(|f| used.contains(f)));
        }
    }
}
