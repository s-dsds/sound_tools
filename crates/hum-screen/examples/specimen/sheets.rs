//! The fonts, the palettes and the widgets, each on a page.

use hum_screen::widgets::*;
use hum_screen::{Cells, Color, Font, Rect, Screen, Theme};

const SAMPLES: &[&str] = &[
    "C-4 01 40 A08   D#5 0F -- ---   G-3 1B 7F 0C4   0O 1lI| 5S 8B 2Z D0 6b CG",
    "00 08 80 88 B8 8B 5A A5 D0 0D FE EF 3C C3 69 96 E8 8E F7 4A B0 0B 10 01 11 77",
    "The quick brown fox jumps over the lazy dog. HUMAN MACHINES, 120.00 BPM",
    "Voix, été, garçon, où, cœur, naïf, « À bientôt », ÉCOUTE, Où ça ? Là-bas.",
    "[1, 2] {a|b} (x) <y> ~ #0 $5 100% @me & \"quote\" 'q' `b` ^_ \\ / * + = ; : . !?",
];

pub fn font(font: Font) -> Screen {
    let theme = &Theme::AMBER;
    let mut s = Screen::new(640, 32 + font.height() * 19);
    s.clear(theme.background);
    s.print(1, 0, "Hum", theme.accent, Color::NONE);
    s.print(5, 0, if font == Font::Tall { "8 by 16" } else { "8 by 8" }, theme.dim, Color::NONE);
    s.set_font(font);
    let top = 32 / font.height();
    for (i, ch) in (0..).zip(font.chars()) {
        s.put(1 + i % 39 * 2, top + i / 39 * 2, ch, theme.text, Color::NONE);
    }
    // Close together, as in a pattern.
    let top = top + 13;
    for (row, line) in (top..).zip(SAMPLES) {
        s.print(1, row, line, theme.text, Color::NONE);
    }
    s
}

pub fn palette(theme: &Theme) -> Screen {
    let mut s = Screen::new(720, 16 * 26);
    s.clear(theme.background);
    s.print(2, 1, theme.name, theme.accent, Color::NONE);
    let more = [("cursor row", theme.cursor_row()), ("play row", theme.play_row()), ("selection", theme.selection())];
    for (row, (name, color)) in (3..).zip(theme.colors().into_iter().chain(more)) {
        let swatch = s.rect_of(Cells::new(2, row, 8, 1));
        s.fill_rect(Rect { h: 15, ..swatch }, color);
        s.print(12, row, name, theme.text, Color::NONE);
        s.print(24, row, &format!("{:02X}{:02X}{:02X}", color.r, color.g, color.b), theme.dim, Color::NONE);
        s.print(32, row, &format!("{:4.1}", color.contrast(theme.background)), theme.faint, Color::NONE);
    }
    let grounds = [
        ("background", theme.background), ("panel", theme.panel), ("raised", theme.raised), ("cursor row", theme.cursor_row()),
        ("play row", theme.play_row()), ("selection", theme.selection()),
    ];
    for (i, (name, ground)) in (0..).zip(grounds) {
        let cells = Cells::new(40, 3 + 3 * i, 48, 3);
        s.fill_cells(cells, ' ', theme.text, ground);
        s.print(42, cells.row, name, theme.dim, ground);
        let mut col = 42;
        for (word, color) in [
            ("text", theme.text), ("dim", theme.dim), ("faint", theme.faint), ("accent", theme.accent), ("live", theme.live),
            ("audio", theme.audio), ("note", theme.note), ("ctrl", theme.control), ("rec", theme.record),
        ] {
            col = s.print(col, cells.row + 1, word, color, ground) + 1;
        }
    }
    s
}

#[derive(Clone, Copy)]
pub enum Do {
    Nothing,
}

pub fn menu() -> Menu<Do> {
    Menu::new([
        MenuItem::new("Render pattern to sample", Do::Nothing).with_shortcut("Ctrl+R"),
        MenuItem::new("Record from cable\u{2026}", Do::Nothing).with_shortcut("Ctrl+Shift+R"),
        MenuItem::separator(),
        MenuItem::new("Cut", Do::Nothing).with_shortcut("Ctrl+X"),
        MenuItem::new("Copy", Do::Nothing).with_shortcut("Ctrl+C"),
        MenuItem::new("Paste mixed", Do::Nothing).with_shortcut("Ctrl+Shift+V").enabled(false),
        MenuItem::separator(),
        MenuItem::new("Follow playback", Do::Nothing).with_shortcut("ScrollLock").checked(true),
        MenuItem::new("Hide column", Do::Nothing).with_shortcut("Alt+H"),
    ])
}

pub fn prompt() -> Prompt {
    let message = "The song has changes that are not saved. Save them before it is closed?";
    Prompt::new("Close song", message, &["Save", "Discard", "Cancel"])
}

/// Every widget without the focus on the left and with it on the right.
pub fn widgets(theme: &Theme) -> Screen {
    let mut s = Screen::new(1120, 16 * 40);
    s.clear(theme.background);
    for (col, focused) in [(2, false), (70, true)] {
        let title = if focused { "With the focus" } else { "Without" };
        let inside = panel(&mut s, theme, Cells::new(col, 1, 66, 25), title, focused);
        let at = |row: i32, cols: i32| Cells::new(inside.col + 14, inside.row + row, cols, 1);
        for (row, name) in [
            (1, "Tabs"), (3, "Text"), (5, "Number"), (7, "Hex"), (9, "Slider"), (11, "Toggle"), (13, "Button"), (15, "Meter"),
            (18, "Scroll"), (20, "List"),
        ] {
            s.print(inside.col + 1, inside.row + row, name, theme.dim, theme.panel);
        }
        Tabs::new(["Pattern", "Machines", "Sample"]).draw(&mut s, theme, at(1, 40), focused);
        let mut field = TextField::new("amen break.wav");
        if focused {
            field.mouse(&hum_screen::input::MouseEvent::down(0, 0));
            for _ in 0..9 {
                field.key(&"Shift+Left".parse::<hum_screen::input::Shortcut>().unwrap().event(), &mut String::new());
            }
        }
        field.draw(&mut s, theme, at(3, 32), focused);
        NumberField::new(172.0, 32.0, 999.0).with_decimals(2).with_unit("BPM").draw(&mut s, theme, at(5, 12), focused);
        HexField::new(0x3c, 2).draw(&mut s, theme, at(7, 2), focused);
        Slider::new(-7.5, -60.0, 12.0).with_decimals(1).with_unit("dB").draw(&mut s, theme, at(9, 40), focused);
        Toggle::new("Loop", true).draw(&mut s, theme, at(11, 10), focused);
        Toggle::new("Reverse", false).draw(&mut s, theme, Cells { col: at(11, 0).col + 14, ..at(11, 10) }, false);
        Button::new("Render").draw(&mut s, theme, at(13, 12), focused);
        Button::new("Cancel").draw(&mut s, theme, Cells { col: at(13, 0).col + 14, ..at(13, 12) }, false);
        for (row, level, before) in [(15, 0.3, 0.6), (16, 0.9, 1.3)] {
            let mut meter = Meter::new();
            meter.feed(before, 0.0);
            meter.feed(level, 0.2);
            meter.draw(&mut s, theme, at(row, 40));
        }
        let mut bar = ScrollBar::horizontal(100, 30);
        bar.set_position(20);
        bar.draw(&mut s, theme, at(18, 40), focused);
        let items = [("amen.wav", "1.39 s"), ("think.wav", "2.10 s"), ("kick 909.wav", "0.42 s"), ("notepad.exe", "raw")];
        let mut list = List::new(items.map(|(name, detail)| ListItem::new(name, detail)));
        list.select(1);
        list.draw(&mut s, theme, Cells { rows: 3, ..at(20, 40) }, focused);
    }
    menu().draw(&mut s, theme, 2, 27);
    let mut inner = Screen::new(66 * 8, 16 * 11);
    inner.clear(theme.background);
    TextPrompt::new("Rename pattern", "Name of pattern 0A", "Amen chop").draw(&mut inner, theme);
    s.blit_screen(&inner, 70 * 8, 27 * 16, 1);
    let line = StatusLine {
        left: vec![Span::new("Pattern 0A", theme.text), Span::new("Enter chooses, Esc goes back", theme.dim)],
        right: vec![Span::new("CPU 12%", theme.dim), Span::new("● REC", theme.record)],
    };
    line.draw(&mut s, theme, Cells::new(0, 39, 140, 1));
    s
}
