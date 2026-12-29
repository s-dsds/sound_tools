//! Four pictures to shape instead of knobs: how a note goes, the strings, the touch, and the strum of a
//! guitar or the low end of a bass. Each is drawn from the numbers the engine works with, and each
//! answers while something sounds.

mod low;
mod note;
mod strings;
mod strum;
mod touch;

pub use low::weight_at;
pub use note::{hand_switch, release_at};
pub use strings::{fresh_at, growl_at};
pub use strum::end_at as strum_end_at;
pub use touch::graph as touch_graph;

use super::sketch::Sketch;
use crate::editor::{widgets, Ctx};
use dsp_kit::spec::Shape;
use string_engine::params::Values;
use string_engine::telemetry::Hit;
use string_engine::Kind;
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

/// How long a stroke stays in the pictures, in seconds.
const MEMORY: f32 = 5.0;

/// A stroke that was played, fading.
#[derive(Clone, Copy, Debug)]
pub struct Played {
    velocity: f32,
    style: usize,
    age: f32,
}

/// What the pictures show of what is played.
#[derive(Default)]
pub struct Live {
    strokes: u8,
    /// The newest first.
    hits: Vec<Played>,
    /// Loudness of the loudest string, and where the lowest and its loudness are, falling slowly.
    level: f32,
    lowest: Option<(f32, f32)>,
    /// Seconds since the keys came up.
    up: f32,
    /// Seconds each string of the last strum was met after the first.
    met: [Option<f32>; string_engine::kind::MAX_STRINGS],
    phase: f32,
}

impl Live {
    fn follow(&mut self, ctx: &Ctx) {
        let (tel, dt) = (&ctx.tel, if ctx.dt.is_finite() { ctx.dt.clamp(0.0, 0.5) } else { 0.0 });
        self.hits.iter_mut().for_each(|hit| hit.age += dt);
        self.hits.retain(|hit| hit.age < MEMORY);
        if ctx.playing && self.strokes != tel.strokes {
            if let Some(Hit { velocity, style, .. }) = tel.hits[0].filter(|hit| hit.velocity.is_finite()) {
                self.hits.insert(0, Played { velocity: velocity.clamp(0.0, 1.0), style: style.into(), age: 0.0 });
                self.hits.truncate(12);
            }
        }
        self.strokes = tel.strokes;
        self.met = tel.strum.map(|t| t.filter(|t| t.is_finite()));
        let sounding = |i: &usize| ctx.playing && tel.strings[*i].level.is_finite() && tel.strings[*i].level > 0.01;
        let loud = (0..tel.strings.len()).filter(sounding).map(|i| tel.strings[i].level.min(1.0)).fold(0.0, f32::max);
        let fallen = self.level * (-6.0 * dt).exp();
        self.level = if loud.max(fallen) < 0.005 { 0.0 } else { loud.max(fallen) };
        let held = |i: &usize| tel.strings[*i].held && sounding(i);
        let strings = ctx.kind.tuning().len();
        if let Some(i) = (0..strings).find(held) {
            let bend = Some(tel.strings[i].bend).filter(|bend| bend.is_finite()).unwrap_or(0.0);
            let key = f32::from(ctx.kind.tuning()[i]) + (tel.strings[i].fret + bend).clamp(-24.0, 64.0);
            self.lowest = Some((440.0 * ((key - 69.0) / 12.0).exp2(), tel.strings[i].level.min(1.0)));
        } else if let Some((_, level)) = &mut self.lowest {
            *level *= (-6.0 * dt).exp();
            if *level < 0.01 {
                self.lowest = None;
            }
        }
        self.up = if ctx.playing && tel.strings.iter().any(|s| s.held) { 0.0 } else { (self.up + dt).min(60.0) };
        if self.level > 0.0 {
            self.phase = (self.phase + 9.0 * dt).rem_euclid(std::f32::consts::TAU);
        }
    }

    fn is_moving(&self) -> bool {
        !self.hits.is_empty() || self.level > 0.0
    }

    /// Seconds since the last stroke, if it is still remembered.
    fn since(&self) -> Option<f32> {
        self.hits.first().map(|hit| hit.age)
    }
}

pub struct Cards {
    pub live: Live,
    sketch: Sketch,
    touch: touch::Curve,
}

impl Cards {
    pub fn new(kind: Kind) -> Self {
        Self { live: Live::default(), sketch: Sketch::new(kind), touch: touch::Curve::default() }
    }

    pub fn follow(&mut self, ctx: &Ctx) {
        self.live.follow(ctx);
    }

    pub fn is_moving(&self) -> bool {
        self.live.is_moving() || self.sketch.is_waiting()
    }

    pub fn frame(&mut self, ui: &mut Ui, at: [Rect; 4], ctx: &mut Ctx, values: &Values) {
        let mut shape = self.sketch.of(values);
        // A snapshot is to have it.
        while ctx.hold && self.sketch.is_waiting() {
            std::thread::sleep(std::time::Duration::from_millis(1));
            shape = self.sketch.of(values);
        }
        note::frame(ui, at[0], ctx, &self.live, shape, values);
        strings::frame(ui, at[1], ctx, &self.live);
        self.touch.frame(ui, at[2], ctx, &self.live, values);
        if ctx.kind.is_guitar() {
            strum::frame(ui, at[3], ctx, &self.live, values);
        } else {
            low::frame(ui, at[3], ctx, &self.live, self.sketch.low());
        }
    }
}

// ---- what they have in common -------------------------------------------------------------------------

/// The place for something small at the right of a card's title.
fn aside(card: Rect, wide: f32) -> Rect {
    Rect::new(card.right() - 14.0 - wide, card.y + 8.0, wide, 20.0)
}

/// A choice as a word at the right of a card's title: click for the list, wheel for the next.
fn word_choice(ui: &mut Ui, ctx: &mut Ctx, card: Rect, index: usize) {
    let Shape::Choice(labels) = ctx.spec(index).shape else { return };
    let (t, chosen, id) = (ui.theme, ctx.plain(index) as usize, crate::editor::control::param_id(index));
    let text = labels.get(chosen).copied().unwrap_or("");
    let style = Text::new(11.0, t.text_dim);
    let rect = aside(card, ui.p.text_width(text, style) + 26.0);
    let it = ui.interact(id, rect);
    if it.hovered || it.held {
        ui.p.rrect(rect, 6.0, t.control);
        ui.set_cursor(MouseCursor::Hand);
    }
    let color = if it.hovered { t.text } else { t.text_dim };
    ui.p.text(Pos::new(rect.x + 7.0, rect.center().y), text, Text { color, ..style });
    widgets::chevron(&mut ui.p, Pos::new(rect.right() - 9.0, rect.center().y), color);
    if it.clicked {
        ui.open_menu(id, rect, labels.iter().map(|s| (*s).to_owned()).collect(), Some(chosen));
    }
    if let Some(i) = ui.menu_result(id) {
        ctx.choose(index, i);
    }
    if ui.hovers(rect) && ui.input.wheel.y != 0.0 {
        let to = if ui.input.wheel.y < 0.0 { chosen + 1 } else { chosen.saturating_sub(1) };
        ctx.choose(index, to.min(labels.len() - 1));
    }
    ctx.hint_param(ui, rect, index);
}

/// A few words over a handle that is in use, within `room`.
fn tag(ui: &mut Ui, room: Rect, at: Pos, text: &str) {
    let t = ui.theme;
    let style = Text::new(11.0, t.text).align(Align::Center);
    let (w, h) = (ui.p.text_width(text, style) + 14.0, 18.0);
    let y = if at.y - 32.0 < room.y { at.y + 14.0 } else { at.y - 32.0 };
    let rect = Rect::new((at.x - 0.5 * w).clamp(room.x, (room.right() - w).max(room.x)), y, w, h);
    ui.p.shadow(rect, 6.0, 8.0, ui_kit::Color::BLACK.alpha(0.5));
    ui.p.rrect(rect, 6.0, t.control_hover);
    ui.p.text(rect.center(), text, style);
}

/// The field a value is typed into, at a handle.
fn field_at(room: Rect, at: Pos) -> Rect {
    let x = (at.x - 45.0).clamp(room.x, (room.right() - 90.0).max(room.x));
    Rect::new(x, (at.y - 11.0).clamp(room.y, (room.bottom() - 22.0).max(room.y)), 90.0, 22.0)
}
