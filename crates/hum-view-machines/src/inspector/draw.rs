//! Drawing the panel and finding what is under the mouse in it.

use super::act::{transfer, Move};
use super::pictures::level_of;
use super::{lines, Field, Line, Placed, Selected};
use crate::commands::{self, key_of};
use crate::levels::knob_now;
use crate::{graph, text, MachinesView, Zone};
use hum_link::Link;
use hum_screen::input::{MouseButton, MouseEvent, MouseKind};
use hum_screen::widgets::ScrollBar;
use hum_screen::{Align, Border, Cells, Color, Rect, Screen, Theme};
use hum_song::{CableKind, MachineId, MachineKind, ParamTarget, Song};
use hum_ui::{piano, Ctx};

/// Rows at the foot of the master's panel for how loud it is.
const MASTER: i32 = 10;

/// Columns for labels, and for values at the right, in a panel of so many. A narrow one still has a bar between them.
fn label_cols(cols: i32) -> i32 {
    // "Instrument" is the longest name that is not a parameter's.
    if cols < 32 { 11 } else { (cols * 9 / 20).min(22) }
}

fn value_cols(cols: i32) -> i32 {
    if cols < 44 { 10 } else { 13 }
}

/// How one line looks: a label, perhaps a bar, a value.
struct Shown {
    label: String,
    ink: Color,
    bar: Option<Bar>,
    value: String,
    value_ink: Color,
}

struct Bar {
    share: f32,
    /// From the middle to both sides.
    middle: bool,
    /// Of less weight than the line above it, which it belongs to.
    thin: bool,
    ink: Color,
    /// Where the value is at this moment, if that is not where it was set.
    live: Option<f32>,
}

fn draw_bar(screen: &mut Screen, theme: &Theme, cells: Cells, bar: &Bar, focused: bool) {
    // Ground shows between the bars of two lines, or a list of them would run into one block.
    let (area, gap) = (screen.rect_of(cells), if bar.thin { 5 } else { 2 });
    let area = Rect { y: area.y + gap, h: area.h - 2 * gap, ..area };
    let at = (bar.share.clamp(0.0, 1.0) * area.w as f32).round() as i32;
    let ink = if focused { theme.accent } else { bar.ink };
    screen.fill_rect(area, if focused { theme.grid } else { theme.raised });
    if bar.middle {
        let half = area.w / 2;
        let (left, right) = (at.min(half), at.max(half));
        screen.fill_rect(Rect { x: area.x + left, w: (right - left).max(2), ..area }, ink);
        screen.vline(area.x + half, area.y, area.h, theme.dim);
    } else {
        screen.fill_rect(Rect { w: at, ..area }, ink);
    }
    if let Some(live) = bar.live {
        let x = area.x + (live.clamp(0.0, 1.0) * (area.w - 2) as f32) as i32;
        screen.fill_rect(Rect { x, w: 2, ..area }, theme.live);
    }
}

impl MachinesView {
    /// The lines for what is selected, with what the engine has to say about it.
    pub(crate) fn panel_lines(&mut self, ctx: &mut Ctx, selected: Selected) -> Vec<Line> {
        self.panel.turn_to(selected);
        let (mut sounds, mut editor) = (0, false);
        if let Selected::Machine(id) = selected {
            let plugin = ctx.song().machine(id).is_some_and(|m| matches!(m.kind, MachineKind::Plugin(_)));
            if plugin {
                editor = ctx.link().has_editor(id);
                if self.panel.sounds.as_ref().is_none_or(|(of, _)| *of != id) {
                    self.panel.sounds = Some((id, ctx.link().sounds(id)));
                }
                sounds = self.panel.sounds.as_ref().map_or(0, |(_, sounds)| sounds.len());
            }
        }
        let mut lines = lines(ctx.song(), selected, sounds, editor);
        if let Selected::Machine(id) = selected {
            let name = |port: u16| Some(ctx.song().machine(id)?.ports.audio_out.get(usize::from(port))?.clone());
            if let Some(output) = self.levels.lost(id).and_then(name) {
                let at = lines.iter().position(|line| matches!(line, Line::Fact("Ports", _))).map_or(0, |at| at + 1);
                lines.insert(at, Line::Fact("Lost", format!("{output} sounds without a cable")));
            }
        }
        lines
    }

    pub(crate) fn draw_panel(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells, selected: Selected) {
        let song = ctx.song().clone();
        let theme = *ctx.theme;
        screen.fill_rect(screen.rect_of(area), theme.panel);
        screen.rule_v(area.col, area.row, area.rows, Border::Single, theme.grid, theme.panel);
        let (_, area) = area.split_left(2);
        let (head, body) = area.split_top(1);
        let active = self.focus == Zone::Panel;
        let title = match selected {
            Selected::Machine(id) => text::name(&song, id).to_owned(),
            Selected::Cable(id) => song.cable(id).map_or_else(String::new, |cable| {
                format!("{} → {}", text::name(&song, cable.from), text::name(&song, cable.to))
            }),
        };
        let ink = if active { theme.accent } else { theme.text };
        screen.print_in(Cells { cols: head.cols - 14, ..head }, Align::Left, &title, ink, theme.panel);
        let hint = if active { "Tab: boxes ▶" } else { "Tab: panel ▶" };
        screen.print_right(head.right(), head.row, &format!(" {hint} "), theme.faint, theme.panel);

        self.panel.mark = head.split_right(3).1;

        let lines = self.panel_lines(ctx, selected);
        let now = self.panel.at(&lines);
        let body = Cells { row: body.row + 1, rows: body.rows - 1, ..body };
        let (list, rest) = match selected {
            // The master says how loud all of it is, below its parameters.
            Selected::Machine(id) if id == song.master_id() && body.rows >= 2 * MASTER => {
                let (list, rest) = body.split_bottom(MASTER);
                (list, Some(rest))
            }
            Selected::Machine(_) => (body, None),
            Selected::Cable(_) => {
                let shown = lines.iter().filter(|line| !matches!(line, Line::Field(Field::Curve))).count() as i32;
                let (list, rest) = body.split_top(shown + 1);
                (list, Some(rest))
            }
        };
        self.panel.placed.clear();
        self.draw_lines(ctx.ws.link(), screen, &theme, list, &song, selected, &lines, now.filter(|_| active));
        if let (Selected::Cable(id), Some(rest)) = (selected, rest) {
            self.draw_pictures(ctx, screen, rest, &song, id, active && now == Some(Field::Curve));
        } else if let Some(rest) = rest {
            level_of(screen, &theme, Cells { cols: rest.cols - 1, ..rest }, &self.signal, &self.numbers);
        }
    }

    /// What is left of the panel when it is folded: a strip that opens it.
    pub(crate) fn draw_folded(&mut self, theme: &Theme, screen: &mut Screen, area: Cells) {
        self.panel.placed.clear();
        screen.fill_rect(screen.rect_of(area), theme.panel);
        screen.rule_v(area.col, area.row, area.rows, Border::Single, theme.grid, theme.panel);
        screen.print(area.col + 1, area.row, "◀", theme.accent, theme.panel);
        for (row, letter) in (area.row + 2..area.bottom()).zip("Panel".chars()) {
            screen.print(area.col + 1, row, &letter.to_string(), theme.dim, theme.panel);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_lines(
        &mut self, link: &mut dyn Link, screen: &mut Screen, theme: &Theme, area: Cells, song: &Song, selected: Selected, lines: &[Line],
        focused: Option<Field>,
    ) {
        let rows = area.rows.max(1) as usize;
        let mut bar = ScrollBar::vertical(lines.len(), rows);
        bar.set_position(self.panel.scroll);
        if std::mem::take(&mut self.panel.reveal) {
            // With the line above it: that is often its heading.
            bar.reveal(self.panel.line.saturating_sub(1));
            bar.reveal(self.panel.line);
        }
        self.panel.scroll = bar.position();
        let area = if matches!(selected, Selected::Machine(_)) {
            let (left, right) = area.split_right(1);
            if bar.is_needed() {
                bar.draw(screen, theme, right, false);
            }
            Cells { cols: left.cols - 1, ..left }
        } else {
            Cells { cols: area.cols - 1, ..area }
        };
        self.panel.cols = area.cols;
        for (i, line) in lines.iter().skip(self.panel.scroll).take(rows).enumerate() {
            let cells = area.line(i as i32);
            match line {
                Line::Field(Field::Curve) => {}
                Line::Head(title, end) => {
                    screen.fill_cells(cells, ' ', theme.dim, theme.raised);
                    screen.print(cells.col, cells.row, title, theme.text, theme.raised);
                    let typed = &self.panel.typed;
                    if typed.is_empty() || title != "Parameters" && title != "Knobs" {
                        screen.print_right(cells.right(), cells.row, end, theme.dim, theme.raised);
                    } else {
                        screen.print_right(cells.right(), cells.row, &format!("Find {typed}"), theme.accent, theme.raised);
                    }
                }
                Line::Group(name) => {
                    screen.print(cells.col, cells.row, name, theme.dim, theme.panel);
                }
                Line::Fact(label, value) => {
                    screen.print(cells.col, cells.row, label, theme.dim, theme.panel);
                    let named = label_cols(cells.cols);
                    let value_cells = Cells { col: cells.col + named, cols: cells.cols - named, ..cells };
                    screen.print_in(value_cells, Align::Left, value, theme.dim, theme.panel);
                }
                Line::Field(field) => {
                    let shown = self.shown(link, theme, song, selected, *field);
                    self.draw_field(screen, theme, cells, *field, &shown, focused == Some(*field));
                }
            }
        }
    }

    fn draw_field(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, field: Field, shown: &Shown, focused: bool) {
        let ground = if focused { theme.raised } else { theme.panel };
        screen.fill_cells(cells, ' ', theme.text, ground);
        let label = if focused { theme.accent } else { shown.ink };
        let value = if focused { theme.accent } else { shown.value_ink };
        let mut placed = Placed { field, cells, bar: None };
        let (named, valued) = (label_cols(cells.cols), value_cols(cells.cols));
        match &shown.bar {
            Some(bar) => {
                screen.print_in(Cells { cols: named - 1, ..cells }, Align::Left, &shown.label, label, ground);
                let bar_cells = Cells { col: cells.col + named, cols: cells.cols - named - valued, ..cells };
                draw_bar(screen, theme, bar_cells, bar, focused);
                placed.bar = Some(bar_cells);
                let ink = if bar.live.is_some() { theme.live } else { value };
                screen.print_in(Cells { col: cells.right() - valued + 1, cols: valued - 1, ..cells }, Align::Right, &shown.value, ink, ground);
            }
            None if matches!(field, Field::Do(_)) => {
                let taken = shown.value.chars().count() as i32 + 1;
                screen.print_in(Cells { cols: cells.cols - taken, ..cells }, Align::Left, &shown.label, label, ground);
                screen.print_right(cells.right(), cells.row, &shown.value, theme.dim, ground);
            }
            None if matches!(field, Field::Cable(_)) => {
                screen.print_in(cells, Align::Left, &shown.label, label, ground);
                let taken = (shown.label.chars().count() as i32 + 1).min(cells.cols);
                let rest = Cells { col: cells.col + taken, cols: cells.cols - taken, ..cells };
                screen.print_in(rest, Align::Right, &shown.value, value, ground);
            }
            None => {
                screen.print_in(Cells { cols: named - 1, ..cells }, Align::Left, &shown.label, label, ground);
                screen.print_in(Cells { col: cells.col + named, cols: cells.cols - named, ..cells }, Align::Left, &shown.value, value, ground);
            }
        }
        self.panel.placed.push(placed);
    }

    fn shown(&self, link: &mut dyn Link, theme: &Theme, song: &Song, selected: Selected, field: Field) -> Shown {
        let row = |label: &str, value: String| {
            Shown { label: label.to_owned(), ink: theme.dim, bar: None, value, value_ink: theme.text }
        };
        let switch = |on: bool| if on { "■ on".to_owned() } else { "□ off".to_owned() };
        let gain_bar = |gain: f32| Some(Bar { share: text::gain_share(gain), middle: false, thin: false, ink: theme.audio, live: None });
        match (selected, field) {
            (_, Field::Do(cmd)) => {
                let what = match cmd {
                    commands::Cmd::Record if link.status().recording.is_some() => "Stop recording",
                    commands::Cmd::Record => "Record into a new sample",
                    cmd => commands::label(cmd),
                };
                Shown { ink: theme.text, ..row(what, key_of(cmd).to_owned()) }
            }
            (Selected::Machine(id), Field::Cable(cable)) => {
                let Some(cable) = song.cable(cable) else { return row("", String::new()) };
                let (arrow, other) = if cable.to == id { ("←", cable.from) } else { ("→", cable.to) };
                let label = format!("{arrow} {}", text::name(song, other));
                let shown = match &cable.kind {
                    CableKind::Audio { gain, .. } => Shown { bar: gain_bar(*gain), ..row(&label, text::gain(*gain)) },
                    CableKind::Notes { rule, .. } => {
                        let keys = format!("notes {} to {}", piano::name(rule.key_low), piano::name(rule.key_high));
                        let keys = if rule.transpose == 0 { keys } else { format!("{keys}, {:+}", rule.transpose) };
                        Shown { value_ink: theme.note, ..row(&label, keys) }
                    }
                    CableKind::Control { knob, param, .. } => {
                        let name = |machine, param| text::param_parts(song, machine, param).1;
                        let what = format!("{} → {}", name(cable.from, *knob), name(cable.to, *param));
                        Shown { value_ink: theme.control, ..row(&label, what) }
                    }
                };
                let value = if cable.muted { "muted".to_owned() } else { shown.value };
                Shown { ink: theme.text, value, ..shown }
            }
            (_, Field::Rule(cable)) => {
                let Some(cable) = song.cable(cable) else { return row("", String::new()) };
                let CableKind::Control { knob, param, transfer } = &cable.kind else { return row("", String::new()) };
                let input = knob_now(song, link, ParamTarget { machine: cable.from, param: *knob }).unwrap_or(0.0) as f32;
                let out = transfer.at(input);
                let target = text::param_parts(song, cable.to, *param).1;
                let label = format!("  → {}", text::fitted(text::name(song, cable.to), &target, label_cols(self.panel.cols).max(9) as usize - 5));
                let bar = Bar { share: out, middle: false, thin: true, ink: theme.control, live: None };
                let value = if cable.muted { "muted".into() } else { text::percent(out) };
                Shown { bar: Some(bar), ..row(&label, value) }
            }
            (Selected::Machine(id), field) => self.machine_field(link, theme, song, id, field, row, switch),
            (Selected::Cable(id), field) => {
                let Some(cable) = song.cable(id) else { return row("", String::new()) };
                let port = |machine: MachineId, name: Option<&String>| {
                    format!("{}  {}", text::name(song, machine), name.map_or("port gone", |n| n.as_str()))
                };
                let end = |machine, param| {
                    let (front, name) = text::param_parts(song, machine, param);
                    text::fitted(&front, &name, (self.panel.cols - label_cols(self.panel.cols)).max(0) as usize)
                };
                let ports = |machine| song.machine(machine).map(|m| &m.ports);
                match (field, &cable.kind) {
                    (Field::FromPort, CableKind::Audio { from_port, .. }) => {
                        row("From", port(cable.from, ports(cable.from).and_then(|p| p.audio_out.get(usize::from(*from_port)))))
                    }
                    (Field::ToPort, CableKind::Audio { to_port, .. }) => {
                        row("To", port(cable.to, ports(cable.to).and_then(|p| p.audio_in.get(usize::from(*to_port)))))
                    }
                    (Field::FromPort, CableKind::Notes { from_port, .. }) => {
                        row("From", port(cable.from, ports(cable.from).and_then(|p| p.note_out.get(usize::from(*from_port)))))
                    }
                    (Field::ToPort, CableKind::Notes { to_port, .. }) => {
                        row("To", port(cable.to, ports(cable.to).and_then(|p| p.note_in.get(usize::from(*to_port)))))
                    }
                    (Field::Gain, CableKind::Audio { gain, .. }) => Shown { bar: gain_bar(*gain), ..row("Gain", text::gain(*gain)) },
                    (Field::Pan, CableKind::Audio { pan, .. }) => {
                        let bar = Bar { share: (pan + 1.0) / 2.0, middle: true, thin: false, ink: theme.audio, live: None };
                        Shown { bar: Some(bar), ..row("Pan", text::pan(*pan)) }
                    }
                    (Field::Low, CableKind::Notes { rule, .. }) => row("Lowest key", piano::name(rule.key_low)),
                    (Field::High, CableKind::Notes { rule, .. }) => row("Highest key", piano::name(rule.key_high)),
                    (Field::Transpose, CableKind::Notes { rule, .. }) => row("Transpose", format!("{:+}", rule.transpose)),
                    (Field::Channel, CableKind::Notes { rule, .. }) => {
                        row("Channel", rule.channel.map_or_else(|| "all".into(), |c| (u32::from(c) + 1).to_string()))
                    }
                    (Field::Knob, CableKind::Control { knob, .. }) => {
                        row("Knob", end(cable.from, *knob))
                    }
                    (Field::Target, CableKind::Control { param, .. }) => {
                        row("Moves", end(cable.to, *param))
                    }
                    (Field::CableMute, _) => row("Muted", switch(cable.muted)),
                    _ => row("", String::new()),
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn machine_field(
        &self, link: &mut dyn Link, theme: &Theme, song: &Song, id: MachineId, field: Field, row: impl Fn(&str, String) -> Shown,
        switch: impl Fn(bool) -> String,
    ) -> Shown {
        let Some(machine) = song.machine(id) else { return row("", String::new()) };
        match field {
            Field::Name => row("Name", machine.name.clone()),
            Field::Source => match &machine.kind {
                MachineKind::MidiIn(source) => row("Listens to", text::source_name(source)),
                _ => row("", String::new()),
            },
            Field::Number => row("Instrument", graph::number_of(song, id).map_or_else(|| "none".into(), |n| format!("{n:02X}"))),
            Field::Sound => {
                let sounds = self.panel.sounds.as_ref().map_or(&[][..], |(_, sounds)| sounds);
                let name = self.panel.sound_of(id).and_then(|at| sounds.get(at)).map(|(_, name)| name.clone());
                row("Sound", name.unwrap_or_else(|| format!("choose from {}", sounds.len())))
            }
            Field::Mute => row("Muted", switch(machine.muted)),
            Field::Solo => row("Solo", switch(machine.solo)),
            Field::Bypass => row("Bypassed", switch(machine.bypassed)),
            Field::Param(param) => {
                let Some(param) = machine.params.iter().find(|p| p.id == param) else { return row("", String::new()) };
                let target = ParamTarget { machine: id, param: param.id };
                let now = link.param_now(target).unwrap_or(param.value);
                let moves = (param.normalized(now) - param.normalized(param.value)).abs() > 1e-4;
                let bar = Bar {
                    share: param.normalized(param.value) as f32,
                    middle: false,
                    thin: false,
                    ink: if machine.kind == MachineKind::Macro { theme.control } else { theme.dim },
                    live: moves.then_some(param.normalized(now) as f32),
                };
                let value = link.param_text(target, now).unwrap_or_else(|| format!("{now:.2}"));
                Shown { ink: theme.text, bar: Some(bar), ..row(&param.name, value) }
            }
            _ => row("", String::new()),
        }
    }

    /// True if the event was for the panel.
    pub(crate) fn panel_mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, selected: Selected) -> bool {
        if let Selected::Cable(id) = selected {
            let curve = ctx.song().cable(id).and_then(transfer).cloned();
            if let Some(curve) = curve {
                let reply = self.panel.curve.mouse(event, &curve);
                if reply != crate::curve::Reply::Ignored {
                    self.focus = Zone::Panel;
                    self.panel.go(Field::Curve);
                    return self.curve_replied(ctx, id, reply);
                }
            }
        }
        let (col, row) = self.cell(event.x, event.y);
        let over = self.panel.placed.iter().find(|p| p.cells.contains(col, row)).copied();
        let share = |bar: Cells| f64::from(event.x - bar.col * 8) / f64::from((bar.cols * 8).max(1));
        match event.kind {
            MouseKind::Down(MouseButton::Left) => {
                if self.folded || self.panel.mark.contains(col, row) {
                    self.fold();
                    return true;
                }
                self.focus = Zone::Panel;
                let Some(placed) = over else { return true };
                self.panel.go(placed.field);
                self.panel.typed.clear();
                if matches!(placed.field, Field::Rule(_)) || matches!(placed.field, Field::Cable(_)) && placed.bar.is_none_or(|b| col < b.col) {
                    // The name of a cable leads to it.
                    self.press(ctx, selected, placed.field);
                    return true;
                }
                match placed.bar.filter(|bar| bar.contains(col, row)) {
                    Some(_) if event.clicks > 1 => self.change(ctx, selected, placed.field, Move::Default),
                    Some(bar) => {
                        self.panel.pulled = Some(placed);
                        self.change(ctx, selected, placed.field, Move::To(share(bar)));
                    }
                    None if event.clicks > 1 => self.press(ctx, selected, placed.field),
                    // Switches and commands are pressed at once.
                    None if matches!(placed.field, Field::Mute | Field::Solo | Field::Bypass | Field::CableMute | Field::Do(_)) => {
                        self.press(ctx, selected, placed.field);
                    }
                    None => {}
                }
            }
            MouseKind::Move => {
                let Some((placed, bar)) = self.panel.pulled.and_then(|p| Some((p, p.bar?))) else { return false };
                self.change(ctx, selected, placed.field, Move::To(share(bar)));
            }
            MouseKind::Up(MouseButton::Left) if self.panel.pulled.take().is_some() => ctx.ws.settle(),
            MouseKind::Wheel { y, .. } => {
                let lines = (-y * 3.0).round() as isize;
                self.panel.scroll = self.panel.scroll.saturating_add_signed(lines);
            }
            _ => return false,
        }
        true
    }
}
