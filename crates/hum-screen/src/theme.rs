//! The colours. Views name what a thing is, never a colour of their own.

use crate::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    /// The ground of patterns, waveforms and the machine view.
    pub background: Color,
    /// Bars and boxes around them.
    pub panel: Color,
    /// Rows on the beat, fields and buttons.
    pub raised: Color,
    /// Frames, grid lines, separators.
    pub grid: Color,
    pub text: Color,
    /// Labels next to values, and values of less weight.
    pub dim: Color,
    /// Empty places in a pattern, what cannot be used now.
    pub faint: Color,
    /// The cursor, what is selected, what has the focus.
    pub accent: Color,
    /// Text on the accent, and on the other bright colours.
    pub on_accent: Color,
    /// Where playback is, and values as they move.
    pub live: Color,
    /// Waveforms and audio cables.
    pub audio: Color,
    /// Notes in a piano roll and note cables.
    pub note: Color,
    /// Envelopes and cables that carry control.
    pub control: Color,
    /// Recording, clipping, and what cannot be undone.
    pub record: Color,
    pub good: Color,
}

impl Theme {
    /// Warm on black, like a monochrome monitor.
    pub const AMBER: Theme = Theme {
        name: "amber",
        background: Color::hex(0x0b0a08),
        panel: Color::hex(0x15130f),
        raised: Color::hex(0x221e17),
        grid: Color::hex(0x40392d),
        text: Color::hex(0xe9dfca),
        dim: Color::hex(0x9c917b),
        faint: Color::hex(0x5f5747),
        accent: Color::hex(0xffb000),
        on_accent: Color::hex(0x0b0a08),
        live: Color::hex(0x9be9f0),
        audio: Color::hex(0x3ba7b8),
        note: Color::hex(0xc9a274),
        control: Color::hex(0xa58ac4),
        record: Color::hex(0xff5040),
        good: Color::hex(0x8fb84a),
    };

    /// Blue-grey panels.
    pub const SLATE: Theme = Theme {
        name: "slate",
        background: Color::hex(0x12171d),
        panel: Color::hex(0x1d262f),
        raised: Color::hex(0x293541),
        grid: Color::hex(0x47586a),
        text: Color::hex(0xe1e7ea),
        dim: Color::hex(0x9fb1bf),
        faint: Color::hex(0x687a8b),
        accent: Color::hex(0xffcf5c),
        on_accent: Color::hex(0x12171d),
        live: Color::hex(0x86ecc0),
        audio: Color::hex(0x64b2e4),
        note: Color::hex(0xcda784),
        control: Color::hex(0xbd98dd),
        record: Color::hex(0xff6a5e),
        good: Color::hex(0x7cc46f),
    };

    pub const ALL: [&'static Theme; 2] = [&Self::AMBER, &Self::SLATE];

    pub fn by_name(name: &str) -> Option<Theme> {
        Self::ALL.into_iter().find(|theme| theme.name == name).copied()
    }

    /// The ground of the row the cursor is in.
    pub fn cursor_row(&self) -> Color {
        self.background.mix(self.accent, 0.16)
    }

    /// The ground of the row that is playing.
    pub fn play_row(&self) -> Color {
        self.background.mix(self.live, 0.2)
    }

    /// The ground of what is selected.
    pub fn selection(&self) -> Color {
        self.background.mix(self.accent, 0.26)
    }

    /// Every colour with its name, for a page that shows or edits them.
    pub fn colors(&self) -> [(&'static str, Color); 15] {
        [
            ("background", self.background), ("panel", self.panel), ("raised", self.raised), ("grid", self.grid),
            ("text", self.text), ("dim", self.dim), ("faint", self.faint), ("accent", self.accent),
            ("on accent", self.on_accent), ("live", self.live), ("audio", self.audio), ("note", self.note),
            ("control", self.control), ("record", self.record), ("good", self.good),
        ]
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::AMBER
    }
}
