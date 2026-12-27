//! The box in which the parts of note columns are shown and hidden: for one column, a track or the whole pattern.

use crate::commands::{Part, Span};
use crate::popup::Popup;
use crate::PatternView;
use hum_screen::input::{Key, KeyEvent, MouseEvent, MouseKind};
use hum_screen::widgets::{panel, Focus, Reply, Tabs, Toggle};
use hum_screen::{Align, Color, Screen};
use hum_song::{Column, Shown};
use hum_ui::Ctx;

const SPANS: [Span; 3] = [Span::Column, Span::Track, Span::Pattern];

pub struct PartsBox {
    spans: Tabs,
    parts: Vec<Toggle>,
    focus: Focus,
}

impl PatternView {
    pub(crate) fn open_parts(&mut self) {
        let mut spans = Tabs::new(["Column", "Track", "Pattern"]);
        spans.select(1);
        let labels = ["Instrument", "Volume", "Pan", "Delay", "Effects"];
        let parts = labels.map(|label| Toggle::new(label, false)).to_vec();
        self.popup = Some(Popup::Parts(PartsBox { spans, focus: Focus::new(parts.len()), parts }));
    }

    pub(crate) fn parts_key(&mut self, ctx: &mut Ctx, mut parts: PartsBox, event: &KeyEvent) {
        let digit = event.digit().filter(|digit| (1..=5).contains(digit)).map(|digit| digit as usize - 1);
        match event.key {
            Key::Esc => return,
            Key::Up => parts.focus.previous(),
            Key::Down => parts.focus.next(),
            Key::Enter | Key::Space if !event.repeat => self.switch_part(ctx, parts.span(), Part::ALL[parts.focus.at()]),
            _ if digit.is_some() => {
                let part = digit.unwrap_or(0);
                parts.focus.set(part);
                self.switch_part(ctx, parts.span(), Part::ALL[part]);
            }
            _ => {
                if parts.spans.key(event).is_ignored() {
                    parts.focus.key(event);
                }
            }
        }
        self.popup = Some(Popup::Parts(parts));
    }

    pub(crate) fn parts_mouse(&mut self, ctx: &mut Ctx, mut parts: PartsBox, event: &MouseEvent) {
        let mut used = !parts.spans.mouse(event).is_ignored();
        for i in 0..parts.parts.len() {
            if let Reply::Changed(_) = parts.parts[i].mouse(event) {
                parts.focus.set(i);
                self.switch_part(ctx, parts.span(), Part::ALL[i]);
                used = true;
            }
        }
        if used || !matches!(event.kind, MouseKind::Down(_)) {
            self.popup = Some(Popup::Parts(parts));
        }
    }

    pub(crate) fn draw_parts(&mut self, ctx: &mut Ctx, screen: &mut Screen) {
        let theme = ctx.theme;
        let shown = self.shown_here(ctx);
        let Some(Popup::Parts(parts)) = &mut self.popup else { return };
        screen.fill_rect(screen.area(), Color::BLACK.alpha(120));
        let cells = screen.cells().centered(48, 13);
        let inside = panel(screen, theme, cells, "Shown parts of note columns", true).inset_xy(2, 1);
        screen.print(inside.col, inside.row, "In the", theme.dim, theme.panel);
        parts.spans.draw(screen, theme, inside.line(0).split_left(8).1, false);
        let on = [shown.instrument, shown.volume, shown.pan, shown.delay, shown.effects > 0];
        for (i, part) in parts.parts.iter_mut().enumerate() {
            let line = inside.line(2 + i as i32);
            part.set(on[i]);
            part.draw(screen, theme, line.split_left(18).0, parts.focus.is(i));
            screen.print(line.col + 20, line.row, &(i + 1).to_string(), theme.dim, theme.panel);
            if i == 4 {
                screen.print(line.col + 24, line.row, &format!("{} of 2", shown.effects), theme.dim, theme.panel);
            }
        }
        let hint = "Left, Right: where   Space: switch   Esc";
        screen.print_in(inside.line(8), Align::Left, hint, theme.dim, theme.panel);
    }

    /// What the cursor's column shows, or the first note column of its track.
    fn shown_here(&self, ctx: &Ctx) -> Shown {
        let pattern = ctx.session.pattern.and_then(|id| ctx.song().pattern(id));
        let track = pattern.and_then(|pattern| pattern.tracks.get(self.cursor.track));
        let columns = track.map_or(&[][..], |track| &track.columns);
        let notes = |column: &Column| if let Column::Notes(notes) = column { Some(notes.shown) } else { None };
        columns.get(self.cursor.column).and_then(notes).or_else(|| columns.iter().find_map(notes)).unwrap_or_default()
    }
}

impl PartsBox {
    fn span(&self) -> Span {
        SPANS[self.spans.selected()]
    }
}
