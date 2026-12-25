//! The steps: a bar for each note, as high as it is loud and as long as it lasts, in the colour of
//! its style.
//!
//! A click turns a step on or off. A drag draws loudness; starting on an empty step it leaves
//! notes in every step it passes. The end of a bar can be pulled for length, the wheel changes
//! the note (on guitars the style), a right click opens everything else.

use super::edit;
use super::{wah_color, Drag, ON};
use crate::editor::widgets::{self, ink_on};
use crate::core::Nudge;
use crate::editor::Editor;
use string_engine::kind::STYLES;
use string_engine::params::{play, wah, PLAY, WAH};
use string_engine::patch::{Degree, Groove, Part, Step, Stroke};
use ui_kit::{Align, Color, Interaction, MouseCursor, Pos, Rect, Text, Ui};

/// How far the pointer moves before a click is a drag.
const STILL: f32 = 4.0;
/// How near the end of a note it can be pulled.
const NEAR: f32 = 5.0;

/// Where the parts of the lane are.
pub(super) struct Cells {
    pub whole: Rect,
    /// Notes, parts and strokes over the bars.
    pub head: Rect,
    pub bars: Rect,
    pub foot: Rect,
    len: usize,
}

impl Cells {
    pub fn new(area: Rect, len: usize) -> Self {
        let mut bars = area.inset_xy(1.0, 1.0);
        let head = bars.take_top(15.0);
        let foot = bars.take_bottom(11.0);
        Self { whole: area, head, bars, foot, len: len.max(1) }
    }

    pub fn width(&self) -> f32 {
        self.bars.w / self.len as f32
    }

    pub fn column(&self, i: usize) -> Rect {
        let w = self.width();
        Rect::new(self.bars.x + i as f32 * w, self.bars.y, w, self.bars.h)
    }

    /// The bar of the note at step `i`.
    pub fn bar(&self, groove: &Groove, i: usize) -> Rect {
        let at = self.column(i);
        let h = (groove.steps[i].velocity * at.h).max(4.0);
        Rect::new(at.x + 1.5, at.bottom() - h, (edit::sounds_for(groove, i) * at.w - 3.0).max(4.0), h)
    }
}

impl Editor {
    pub(super) fn lane(&mut self, ui: &mut Ui, area: Rect) {
        let doc = self.doc.clone();
        let groove = &doc.grooves[self.slot()];
        let cells = Cells::new(area, groove.active().len());
        let it = ui.interact(Ui::id("lane"), area);
        self.edit_lane(ui, &cells, groove, it);
        // What was changed is to be seen at once.
        let doc = self.doc.clone();
        let groove = &doc.grooves[self.slot()];
        let over = (it.hovered || it.held).then(|| edit::step_at(cells.bars, cells.len, ui.input.mouse.x));
        self.draw_lane(ui, &cells, groove, over);
        self.step_menu_result(ui);
        if let Some(i) = over.filter(|i| *i < groove.active().len()) {
            let text = self.step_words(groove, i);
            self.hint = text;
        }
    }

    fn edit_lane(&mut self, ui: &mut Ui, cells: &Cells, groove: &Groove, it: Interaction) {
        let input = ui.input;
        let step = edit::step_at(cells.bars, cells.len, input.mouse.x);
        let level = edit::level_at(cells.bars, input.mouse.y);
        let end = (0..cells.len).filter(|i| groove.steps[*i].on).find(|i| {
            let bar = cells.bar(groove, *i);
            (input.mouse.x - bar.right()).abs() < NEAR && input.mouse.y > bar.y - 4.0 && bar.w > 2.0 * NEAR
        });
        if it.hovered {
            ui.set_cursor(if end.is_some() && !self.groove.wah { MouseCursor::EwResize } else { MouseCursor::Hand });
        }
        if it.right_pressed {
            self.open_step_menu(ui, step, Rect::new(input.mouse.x, input.mouse.y, 1.0, 1.0));
        }
        if it.hovered && !it.held && input.wheel.y != 0.0 && groove.steps[step].on {
            self.turn_step(step, input.wheel.y.signum() as isize);
        }
        if it.pressed {
            self.begin_gesture();
            self.groove.drag = Some(if self.groove.wah {
                self.change_groove(|g| edit::draw_wah(g, step, step, level));
                Drag::Wah { last: step }
            } else if let Some(note) = end {
                Drag::Length(note)
            } else {
                let was_on = groove.steps[step].on;
                let brush = self.new_step();
                if was_on {
                    self.groove.brush = Some(groove.steps[step]);
                } else {
                    self.change_groove(|g| edit::paint(g, step, step, brush, brush.velocity));
                }
                Drag::Pressed { step, was_on }
            });
        }
        let Some(drag) = self.groove.drag else { return };
        if it.held && !it.pressed {
            self.groove.drag = Some(self.drag_lane(cells, drag, it, step, level, input.mouse.x));
        }
        if it.released {
            if let (Drag::Pressed { step, was_on: true }, true) = (drag, it.clicked) {
                self.change_groove(|g| g.steps[step].on = false);
            }
            self.groove.drag = None;
            self.end_gesture();
        }
    }

    /// One frame of a drag; what it is from now on.
    fn drag_lane(&mut self, cells: &Cells, drag: Drag, it: Interaction, step: usize, level: f32, x: f32) -> Drag {
        match drag {
            Drag::Pressed { .. } if it.from_press.x.hypot(it.from_press.y) < STILL => drag,
            Drag::Pressed { step: from, was_on } => {
                self.draw_level(from, step, level, !was_on);
                Drag::Level { last: step, paint: !was_on }
            }
            Drag::Level { last, paint } => {
                self.draw_level(last, step, level, paint);
                Drag::Level { last: step, paint }
            }
            Drag::Length(note) => {
                let to = ((x - cells.column(note).x) / cells.width()).clamp(Step::SHORTEST, Step::LONGEST);
                // Whole steps hold the pointer a little.
                let to = if (to - to.round()).abs() < 0.08 && to > 0.5 { to.round() } else { to };
                self.change_groove(|g| g.steps[note].length = to);
                self.groove.brush = Some(self.doc.grooves[self.slot()].steps[note]);
                drag
            }
            Drag::Wah { last } => {
                self.change_groove(|g| edit::draw_wah(g, last, step, level));
                Drag::Wah { last: step }
            }
        }
    }

    fn draw_level(&mut self, from: usize, to: usize, level: f32, paint: bool) {
        let brush = self.new_step();
        self.change_groove(|g| if paint { edit::paint(g, from, to, brush, level) } else { edit::level(g, from, to, level) });
    }

    /// What a new note is like: the last one touched, or the style chosen above.
    pub(super) fn new_step(&self) -> Step {
        let style = (self.core.params.get(PLAY.at(play::STYLE)) as u8).min(STYLES as u8 - 1);
        self.groove.brush.unwrap_or(Step { style, ..Step::OFF })
    }

    /// The wheel over a note: the next note of the chord on a bass, the next style on a guitar.
    fn turn_step(&mut self, i: usize, by: isize) {
        let guitar = self.kind.is_guitar();
        self.nudge_groove(Nudge::Step { slot: self.slot(), step: i }, |g| {
            let step = &mut g.steps[i];
            if guitar && step.part != Part::Note {
                step.style = (isize::from(step.style as i8) + by).clamp(0, STYLES as isize - 1) as u8;
            } else {
                let to = (step.degree as isize + by).clamp(0, Degree::ALL.len() as isize - 1);
                step.degree = Degree::ALL[to as usize];
            }
        });
        self.groove.brush = Some(self.doc.grooves[self.slot()].steps[i]);
    }

    /// Everything about a step in one line.
    fn step_words(&self, groove: &Groove, i: usize) -> String {
        let step = groove.steps[i];
        if self.groove.wah {
            return format!("Step {}  \u{b7}  Pedal {:.0} %  \u{b7}  Drag to draw where the foot goes", i + 1, step.wah * 100.0);
        }
        if !step.on {
            return format!(
                "Step {}  \u{b7}  Click for a note, drag to draw several  \u{b7}  Right click for everything else", i + 1,
            );
        }
        let style = self.kind.styles().get(usize::from(step.style)).map_or("", |s| s.name);
        let mut what = if !self.kind.is_guitar() || step.part == Part::Note {
            format!("note {}", step.degree.name())
        } else {
            format!("{} strings", step.part.name().to_lowercase())
        };
        if step.shift != 0 {
            what += &format!(" {:+}", step.shift);
        }
        let wheel = if self.kind.is_guitar() && step.part != Part::Note { "wheel: style" } else { "wheel: note" };
        format!(
            "Step {}  {style}, {what}, {:.0} %  \u{b7}  Click: off, drag: loudness, pull its end: length, {wheel}, right click: more",
            i + 1, step.velocity * 100.0,
        )
    }

    fn draw_lane(&self, ui: &mut Ui, cells: &Cells, groove: &Groove, over: Option<usize>) {
        let t = ui.theme;
        let guitar = self.kind.is_guitar();
        let live = self.is_on(ON);
        ui.p.rrect(cells.whole, t.radius, t.well);
        let beat = edit::beat(groove.grid);
        let w = cells.width();
        let now = self.tel.groove.filter(|g| self.playing && usize::from(g.0) == self.slot()).map(|g| usize::from(g.1));
        for i in 0..cells.len {
            let at = cells.column(i);
            let tall = Rect::new(at.x, cells.head.y, at.w, cells.foot.bottom() - cells.head.y);
            if i / beat % 2 == 1 {
                ui.p.rect(tall, t.panel.alpha(0.5));
            }
            if now == Some(i) {
                ui.p.rect(tall, t.accent.alpha(0.2));
                ui.p.rect(Rect::new(at.x, cells.head.y, at.w, 2.0), t.accent);
            } else if over == Some(i) {
                ui.p.rect(tall, t.text.alpha(0.06));
            }
            if i % beat == 0 {
                ui.p.vline(at.x, tall.y, tall.bottom(), t.border);
                ui.p.text(
                    Pos::new(at.x + 4.0, cells.foot.center().y), &(i / beat + 1).to_string(), Text::new(9.0, t.text_dim).bold(),
                );
            }
            if !groove.steps[i].on {
                ui.p.rrect(
                    Rect::new(at.center().x - 0.5 * (w - 8.0).min(10.0), at.bottom() - 3.0, (w - 8.0).min(10.0), 2.0), 1.0,
                    t.text_faint.alpha(0.55),
                );
            }
        }
        let quiet = self.groove.wah;
        for i in (0..cells.len).filter(|i| groove.steps[*i].on) {
            let step = groove.steps[i];
            let mut color = self.look.family(usize::from(step.style));
            if !live {
                color = color.mix(t.panel, 0.35);
            }
            if quiet {
                color = color.mix(t.well, 0.6);
            }
            let bar = cells.bar(groove, i);
            let hit = now == Some(i);
            ui.p.rrect_gradient(bar, 2.5, if hit { color.mix(Color::WHITE, 0.35) } else { color }, color.mix(t.well, 0.42));
            ui.p.rrect(Rect::new(bar.x, bar.y, bar.w, 2.5), 1.2, color.mix(if hit { Color::WHITE } else { t.text }, 0.35));
            self.step_name(ui, bar, cells, step, color);
            // What it plays, and which way the hand goes.
            let mut head = Rect::new(cells.column(i).x + 2.0, cells.head.y, w - 4.0, cells.head.h);
            if guitar {
                let (down, sure) = match step.stroke {
                    Stroke::Auto => (i % 2 == 0, false),
                    s => (s == Stroke::Down, true),
                };
                let c = Pos::new(head.x + 5.0, head.center().y);
                widgets::stroke_arrow(&mut ui.p, c, 9.0, down, if sure { t.text } else { t.text_faint });
                head.take_left(11.0);
            }
            let mut label = match step.part {
                Part::All if guitar => String::new(),
                Part::High if guitar => "hi".to_owned(),
                Part::Low if guitar => "lo".to_owned(),
                _ => short(step.degree).to_owned(),
            };
            if step.shift != 0 {
                label += &format!("{:+}", step.shift);
            }
            let style = Text::new(10.0, if quiet { t.text_faint } else { t.text }).bold();
            if ui.p.text_width(&label, style) <= head.w {
                ui.p.text_in(head, &label, if guitar { style } else { style.align(Align::Center) });
            }
        }
        if self.groove.wah || (self.has_wah() && self.core.params.get(WAH.at(wah::MOTION)) == 4.0) {
            self.draw_pedal(ui, cells, groove);
        }
        if !live {
            let text = if groove.is_empty() {
                "Draw a pattern here, then switch GROOVE on and hold a key or a chord"
            } else {
                "GROOVE is off: the switch on the left makes the player use this pattern"
            };
            let style = Text::new(12.0, t.text_dim).align(Align::Center);
            let w = ui.p.text_width(text, style) + 28.0;
            let plate = cells.bars.centered(w, 24.0);
            ui.p.rrect(plate, 12.0, t.panel);
            ui.p.rrect_stroke(plate, 12.0, 1.0, t.border);
            ui.p.text_in(plate, text, style);
        }
    }

    /// The name of the style: in its bar, or over it when the bar is low.
    fn step_name(&self, ui: &mut Ui, bar: Rect, cells: &Cells, step: Step, color: Color) {
        let name = self.kind.styles().get(usize::from(step.style)).map_or("", |s| s.name);
        let plain = Text::new(9.5, color.mix(ui.theme.text, 0.25));
        let inside = bar.h > 17.0 && ui.p.text_width(name, plain) + 6.0 <= bar.w;
        let room = if inside {
            Rect::new(bar.x + 4.0, bar.bottom() - 13.0, bar.w - 6.0, 12.0)
        } else {
            Rect::new(bar.x + 1.0, bar.y - 13.0, cells.width() - 3.0, 12.0)
        };
        let mut style = if inside { Text::new(9.5, ink_on(color.mix(ui.theme.well, 0.38))) } else { plain };
        if ui.p.text_width(name, style) > room.w {
            style.size = 8.4;
        }
        // As many letters as fit; dots would take the room of two.
        let mut end = name.len();
        while end > 0 && ui.p.text_width(&name[..end], style) > room.w {
            end -= 1;
        }
        ui.p.text_in(room, &name[..end], style);
    }

    fn draw_pedal(&self, ui: &mut Ui, cells: &Cells, groove: &Groove) {
        let color = if self.groove.wah { wah_color(ui) } else { wah_color(ui).alpha(0.5) };
        let line: Vec<Pos> = groove
            .active()
            .iter()
            .enumerate()
            .map(|(i, s)| Pos::new(cells.column(i).center().x, cells.bars.bottom() - s.wah * cells.bars.h))
            .collect();
        ui.p.polyline(&line, 6.0, color.alpha(0.18));
        ui.p.polyline(&line, 2.0, color);
        for p in line {
            ui.p.circle(p, 2.8, color);
        }
    }
}

/// The note of a step in as few letters as will do.
fn short(degree: Degree) -> &'static str {
    match degree {
        Degree::LowFifth => "\u{2193}5",
        Degree::LowSeventh => "\u{2193}7",
        Degree::Below => "b1",
        Degree::Above => "#1",
        Degree::Walk => "walk",
        other => other.name(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_stay_inside_the_lane_and_apart() {
        let area = Rect::new(10.0, 10.0, 960.0, 110.0);
        for len in [1usize, 7, 16, 32] {
            let mut g = Groove::empty();
            g.len = len as u8;
            for s in &mut g.steps {
                *s = Step { on: true, length: 16.0, velocity: 1.0, ..Step::OFF };
            }
            let cells = Cells::new(area, len);
            for i in 0..len {
                let bar = cells.bar(&g, i);
                assert!(bar.x >= area.x && bar.right() <= area.right() && bar.y >= cells.head.bottom() - 0.01, "{len} {i}");
                assert!(i == 0 || bar.x >= cells.bar(&g, i - 1).right());
                assert_eq!(edit::step_at(cells.bars, len, bar.center().x), i);
            }
        }
    }
}
