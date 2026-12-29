//! Drawing the plane: the cables, the boxes, the lines above and below them.

use crate::commands::{key_of, Cmd};
use crate::inspector::Selected;
use crate::plane::{leave, Wire};
use crate::{graph, text, MachinesView, Zone};
use hum_link::Point;
use hum_screen::{Align, Border, Cells, Color, Font, Rect, Screen, Theme};
use hum_song::{Cable, CableKind, Machine, MachineKind, Song};
use hum_ui::{piano, Ctx};

fn ink(theme: &Theme, kind: &CableKind) -> Color {
    match kind {
        CableKind::Audio { .. } => theme.audio,
        CableKind::Notes { .. } => theme.note,
        CableKind::Control { .. } => theme.control,
    }
}

impl MachinesView {
    pub(crate) fn draw_plane(&mut self, ctx: &mut Ctx, screen: &mut Screen, song: &Song, selected: Selected) {
        let theme = ctx.theme;
        let recording = ctx.ws.link().status().recording.map(|(point, _)| point);
        screen.push_clip(self.plane.area);
        let wires = self.plane.wires(song);
        let (cut, silenced) = (song.cut_by_solo(), song.silenced_by_solo());
        // What is selected is drawn last, over the others.
        let chosen = |wire: &&Wire| selected == Selected::Cable(wire.id);
        for wire in wires.iter().filter(|w| !chosen(w)).chain(wires.iter().filter(chosen)) {
            if let Some(cable) = song.cable(wire.id) {
                let marks = (selected == Selected::Cable(wire.id), recording == Some(Point::Cable(wire.id)));
                self.draw_wire(screen, theme, wire, cable, cable.muted || cut.contains(&wire.id), marks);
            }
        }
        for machine in &song.machines {
            let unheard = machine.muted || silenced.contains(&machine.id);
            self.draw_box(screen, theme, song, machine, unheard, selected == Selected::Machine(machine.id));
        }
        self.draw_connecting(screen, theme, song);
        screen.pop_clip();
    }

    fn draw_wire(&self, screen: &mut Screen, theme: &Theme, wire: &Wire, cable: &Cable, muted: bool, (chosen, recorded): (bool, bool)) {
        let level = self.levels.cable(wire.id);
        let kind = ink(theme, &cable.kind);
        // The line gets brighter with what passes, and thicker when that is much.
        let calm = theme.background.mix(kind, 0.45);
        let color = match () {
            _ if recorded => theme.record,
            _ if chosen => theme.accent,
            _ if muted => theme.faint,
            _ => calm.mix(kind, level).mix(theme.text, (level - 0.75).max(0.0)),
        };
        let at = |t: f32| {
            let (x, y) = wire.at(t);
            (x.round() as i32, y.round() as i32)
        };
        let loud = !muted && level > 0.7 && !matches!(cable.kind, CableKind::Control { .. });
        let thickness = if chosen || loud { 2 } else { 1 };
        if muted {
            // In dashes: nothing passes.
            let count = (wire.length() / 10.0).clamp(1.0, 400.0) as i32;
            for i in 0..count {
                let ((x0, y0), (x1, y1)) = (at(i as f32 / count as f32), at((i as f32 + 0.5) / count as f32));
                screen.thick_line(x0, y0, x1, y1, thickness, color);
            }
        } else {
            let ((x0, y0), (x1, y1)) = (at(0.0), at(1.0));
            screen.thick_line(x0, y0, x1, y1, thickness, color);
        }
        let length = wire.length();
        if length < 24.0 {
            return;
        }
        let (long, wide) = if self.plane.small { (5.0, 3.5) } else { (9.0, 5.5) };
        let (mx, my) = wire.arrow;
        let (ux, uy) = ((wire.to.0 - wire.from.0) / length, (wire.to.1 - wire.from.1) / length);
        let corner = |along: f32, aside: f32| ((mx + ux * along - uy * aside).round() as i32, (my + uy * along + ux * aside).round() as i32);
        screen.polygon(&[corner(long, 0.0), corner(-long, wide), corner(-long, -wide)], if chosen || recorded { color } else { kind });
        if !self.plane.small && !muted {
            // The level beside the arrow, on the side where the line is not.
            let x = mx as i32 + if ux.abs() > 0.9 { -12 } else { 12 };
            let y = my as i32 + if ux.abs() > 0.9 { 10 } else { -2 };
            screen.fill_rect(Rect::new(x, y, 24, 4), theme.raised);
            screen.fill_rect(Rect::new(x, y, (level * 24.0).round() as i32, 4), if level >= 1.0 { theme.accent } else { kind });
            // What a level alone does not tell: the note, and the value.
            let words = match &cable.kind {
                CableKind::Audio { .. } => None,
                CableKind::Notes { .. } => self.levels.key(wire.id).map(|key| (piano::name(key), theme.background.mix(kind, 0.7 + 0.3 * level))),
                CableKind::Control { .. } => Some((format!("{:.0}%", level * 100.0), kind)),
            };
            if let Some((words, ink)) = words {
                screen.with_font(Font::Dense, |screen| screen.print_px(x, y + 6, &words, ink, theme.background));
            }
        }
    }

    fn draw_box(&self, screen: &mut Screen, theme: &Theme, song: &Song, machine: &Machine, unheard: bool, chosen: bool) {
        let outline = self.plane.outline(machine.place);
        if outline.intersect(screen.clip()).is_empty() {
            return;
        }
        let font = self.plane.font();
        let cells = self.plane.cells(machine.place);
        let level = self.levels.machine(machine.id);
        let target = self.connect.is_some_and(|c| c.to == Some(machine.id) || c.from == machine.id);
        let marked = if chosen || target { theme.accent } else { theme.dim };
        let line = if chosen && self.focus == Zone::Panel { theme.text } else { marked };
        screen.fill_rect(outline, theme.panel);
        screen.with_font(font, |screen| {
            screen.frame(cells, Border::Single, None, line, Color::NONE);
            // Marks stand in the upper line.
            let mut right = cells.right() - 1;
            let small = self.plane.small;
            let lost = self.levels.lost(machine.id).is_some();
            let marks = [
                (lost, "no cable", "!"), (machine.muted, "mute", "M"), (machine.bypassed, "bypass", "B"), (machine.solo, "solo", "S"),
            ];
            for (on, long, short) in marks {
                if on {
                    let mark = if small { short } else { long };
                    screen.print_right(right, cells.row, mark, theme.accent, theme.background);
                    right -= mark.len() as i32 + 1;
                }
            }
            let inside = cells.inset(1);
            let name = if chosen { theme.accent } else if unheard { theme.faint } else { theme.text };
            let number = graph::number_of(song, machine.id).map(|n| format!("{n:02X}"));
            screen.print_in(inside.line(0), Align::Left, &machine.name, name, theme.panel);
            let mark = text::mark(machine);
            let color = if unheard { theme.faint } else { theme.dim };
            let what = text::what(machine);
            // Half a word in a small box says less than the kind, or than nothing.
            let room = inside.cols as usize - 2 - if number.is_some() { 3 } else { 0 };
            let fits = |what: &&str| !small || what.chars().count() <= room;
            let what = [&*what, text::kind(machine)].into_iter().find(fits).unwrap_or("");
            let line = Cells { cols: room as i32 + 2, ..inside.line(1) };
            screen.print_in(line, Align::Left, &format!("{mark} {what}"), color, theme.panel);
            if let Some(number) = number {
                screen.print_right(inside.right(), inside.row + 1, &format!(" {number}"), theme.note, theme.panel);
            }
        });
        if !machine.ports.audio_out.is_empty() || machine.kind == MachineKind::Master {
            // Between the text and the lower line.
            let (margin, height) = if font == Font::Tall { (5, 3) } else { (5, 2) };
            let whole = outline.w - 2 * margin;
            let bar = Rect::new(outline.x + margin, outline.bottom() - height - 2, whole, height);
            screen.fill_rect(bar, theme.raised);
            let ink = if level >= 1.0 { theme.accent } else { theme.audio };
            screen.fill_rect(Rect { w: (level * whole as f32).round() as i32, ..bar }, ink);
        }
    }

    /// The cable that is being pulled, to the chosen box or to the pointer.
    fn draw_connecting(&self, screen: &mut Screen, theme: &Theme, song: &Song) {
        let Some(connect) = self.connect else { return };
        let outline = |id| song.machine(id).map(|m| self.plane.outline(m.place));
        let Some(from) = outline(connect.from) else { return };
        let middle = |r: Rect| (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
        let whole = |(x, y): (f32, f32)| (x.round() as i32, y.round() as i32);
        // From edge to edge, so that no name is crossed out.
        let end = match (connect.pointer, connect.to.and_then(outline)) {
            (Some(pointer), _) => Some(pointer),
            (None, Some(to)) => Some(whole(leave(to, middle(to), middle(from)))),
            _ => None,
        };
        if let Some((x, y)) = end.filter(|(x, y)| !from.contains(*x, *y)) {
            let start = whole(leave(from, middle(from), (x as f32, y as f32)));
            screen.thick_line(start.0, start.1, x, y, 2, theme.accent);
            screen.fill_rect(Rect::new(x - 3, y - 3, 7, 7), theme.accent);
        }
    }

    pub(crate) fn draw_head(&self, ctx: &mut Ctx, screen: &mut Screen, cells: Cells, song: &Song) {
        let theme = ctx.theme;
        screen.fill_cells(cells, ' ', theme.dim, theme.panel);
        let title = if self.focus == Zone::Plane { theme.accent } else { theme.text };
        let col = screen.print(cells.col + 1, cells.row, "Machines", title, theme.panel) + 2;
        let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        let counts = format!("{}  {}", count(song.machines.len(), "machine"), count(song.cables.len(), "cable"));
        // In a narrow window the news below need the room.
        let news = self.connect.is_some() || ctx.ws.link().status().recording.is_some();
        let fits = col + counts.chars().count() as i32 <= cells.right() - if news { 60 } else { 0 };
        let col = if fits { screen.print(col, cells.row, &counts, theme.dim, theme.panel) + 3 } else { col };
        let print = |screen: &mut Screen, words: &str, ink| {
            screen.print_in(Cells { col, cols: cells.right() - col, ..cells }, Align::Left, words, ink, theme.panel);
        };
        if let Some(connect) = self.connect {
            let from = text::name(song, connect.from);
            let words = match connect.to {
                Some(to) => format!("Connect {from} to {}: Enter makes the cable, Esc gives up", text::name(song, to)),
                None => format!("Connect {from} to ... : choose the other box with the arrows"),
            };
            print(screen, &words, theme.accent);
        } else if let Some((_, frames)) = ctx.ws.link().status().recording {
            let seconds = frames as f64 / f64::from(ctx.ws.link().status().sample_rate.max(1));
            print(screen, &format!("● Recording {seconds:.1} s   {} stops", key_of(Cmd::Record)), theme.record);
        }
    }

    pub(crate) fn draw_foot(&self, theme: &Theme, screen: &mut Screen, cells: Cells) {
        screen.fill_cells(cells, ' ', theme.dim, theme.panel);
        let all = "Esc all commands".len() as i32;
        let mut col = cells.col + 1;
        for (color, name) in [(theme.audio, "sound"), (theme.note, "notes"), (theme.control, "control")] {
            // In a narrow window the way to the commands comes first.
            if cells.cols < 32 + all {
                break;
            }
            screen.print(col, cells.row, "■", color, theme.panel);
            col = screen.print(col + 2, cells.row, name, theme.dim, theme.panel) + 2;
        }
        let fold = if self.folded { "show it" } else { "hide it" };
        let mut keys =
            vec![("Ins", "add"), ("Alt+C", "connect"), ("PgDn", "next cable"), ("Tab", "panel"), ("Alt+P", fold), ("Esc", "all commands")];
        let wide = |keys: &[(&str, &str)]| keys.iter().map(|(key, what)| (key.chars().count() + what.chars().count()) as i32 + 4).sum::<i32>() - 2;
        // The last leads to all others: it is the last to go.
        while !keys.is_empty() && cells.right() - wide(&keys) <= col {
            keys.remove(keys.len().saturating_sub(2));
        }
        let mut at = cells.right() - wide(&keys);
        for (key, what) in keys {
            at = screen.print(at, cells.row, key, theme.text, theme.panel) + 1;
            at = screen.print(at, cells.row, what, theme.dim, theme.panel) + 3;
        }
    }
}
