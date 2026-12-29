//! How a note goes: the tick of what strikes it, its lows and its highs, when the hand ends it and how
//! long it takes to be gone. The time is stretched so that the handles stand still while the rest moves.

use super::{field_at, tag, Live};
use crate::editor::play::stage::tool_name;
use crate::editor::{widgets, Ctx};
use string_engine::look::{NoteShape, POINTS};
use crate::editor::play::styles::{manner, HAND as HAND_SWITCH, STYLE};
use string_engine::params::{hand, Values, HAND};
use string_engine::player::styles::{Grip, Length, Manner, Means};
use string_engine::player::Tool;
use string_engine::Kind;
use ui_kit::{Align, Pos, Rect, Text, Ui};

const HARD: usize = HAND.at(hand::HARD);
const LENGTH: usize = HAND.at(hand::LENGTH);
const RELEASE: usize = HAND.at(hand::RELEASE);

/// Under this nothing is drawn, in dB, and from here on it counts as gone.
const DEEP: f32 = 50.0;
const GONE: f32 = -46.0;

/// What ends a note.
#[derive(Clone, Copy, PartialEq)]
enum End {
    /// The hand, after Chop Length.
    Chop,
    /// The key.
    Key,
    /// It hardly sounds at all.
    Itself,
}

fn end(m: &Manner) -> End {
    match (m.grip, m.means, m.length) {
        (Grip::Dead(_), ..) | (_, Means::Knock, _) => End::Itself,
        (.., Length::Chop(_)) => End::Chop,
        _ => End::Key,
    }
}

/// Where the right hand of the electric bass is chosen.
pub fn hand_switch(card: Rect) -> Rect {
    Rect::new(card.right() - 134.0, card.y + 7.0, 122.0, 22.0)
}

/// The room of the curve in its card, and where it begins.
fn graph(card: Rect) -> (Rect, f32) {
    let room = widgets::card_room(card);
    (Rect::new(room.x, room.y + 8.0, room.w, room.h - 34.0), room.x + 7.0)
}

/// Where the note begins, where the hand ends it and where it is gone, by the positions of Chop Length and
/// Release.
fn reach(start: f32, end: End, length: f32, release: f32) -> (f32, f32, f32) {
    let chop = match end {
        End::Chop => 24.0 + 128.0 * length,
        End::Key => 136.0,
        End::Itself => 56.0,
    };
    let over = if end == End::Itself { 60.0 } else { 14.0 + 84.0 * release };
    (start, start + chop, start + chop + over)
}

/// The dot of Release for a style whose notes end with the key.
pub fn release_at(card: Rect, release: f32) -> Pos {
    let (graph, start) = graph(card);
    Pos::new(reach(start, End::Key, 0.0, release).2, graph.bottom())
}

/// How high something is drawn that is so many dB under the loudest, 0..=1.
fn height(db: f32) -> f32 {
    if db.is_finite() { (1.0 + db / DEEP).clamp(0.0, 1.0).powf(1.35) } else { 0.0 }
}

/// Where a moment of the note is: the time to its end is stretched from `x.0` to `x.1`, the rest from there
/// to `x.2`, where it is gone.
struct Axis {
    x: (f32, f32, f32),
    ends: f32,
    gone: f32,
}

impl Axis {
    fn at(&self, seconds: f32) -> f32 {
        if seconds <= self.ends {
            self.x.0 + (self.x.1 - self.x.0) * (seconds / self.ends.max(1e-3)).clamp(0.0, 1.0).powf(0.6)
        } else {
            self.x.1 + (self.x.2 - self.x.1) * ((seconds - self.ends) / (self.gone - self.ends).max(1e-3)).powf(0.8)
        }
    }
}

/// When its lows and highs are both gone.
fn gone(shape: &NoteShape) -> f32 {
    let last = (0..POINTS).rev().find(|i| shape.lows[*i].max(shape.highs[*i]) > GONE).unwrap_or(0);
    (shape.seconds * (last + 1) as f32 / (POINTS - 1) as f32).max(shape.ends + 0.004)
}

/// A line without the trembling of a chord that beats.
fn smooth(levels: &[f32; POINTS]) -> [f32; POINTS] {
    let mut out = *levels;
    for _ in 0..2 {
        let from = out;
        for i in 1..POINTS - 1 {
            out[i] = 0.25 * from[i - 1] + 0.5 * from[i] + 0.25 * from[i + 1];
        }
    }
    out
}

/// `shape`: how the note goes, as soon as that is known.
pub fn frame(ui: &mut Ui, card: Rect, ctx: &mut Ctx, live: &Live, shape: Option<NoteShape>, values: &Values) {
    let end = end(manner(ctx, values[STYLE] as u8));
    let ctx_text = |ctx: &Ctx| match end {
        End::Chop => format!("chop {}", ctx.value_text(LENGTH)),
        End::Key => format!("let go {}", ctx.value_text(RELEASE)),
        End::Itself => "over by itself".to_owned(),
    };
    // The electric bass has two right hands: they are chosen where the others have what ends the note, which is
    // written at the handles too.
    let hands = ctx.kind == Kind::Roots;
    let room = widgets::card(ui, card, "How a note goes", &if hands { String::new() } else { ctx_text(ctx) });
    let t = ui.theme;
    ctx.hover(ui, card, "One note of this style over time: its lows filled, its highs in front of them. Drag what is round.");
    if hands {
        ctx.segments(ui, HAND_SWITCH, hand_switch(card));
    }
    let (graph, start) = graph(card);
    let floor = graph.bottom();

    // The handles first: the picture is drawn through them.
    let reach = |ctx: &Ctx| reach(start, end, ctx.position(LENGTH) as f32, ctx.position(RELEASE) as f32);
    let tick = |ctx: &Ctx| Pos::new(start, floor - graph.h * (0.34 + 0.66 * ctx.position(HARD) as f32));
    let x = reach(ctx);
    let release = Pos::new(x.2, floor);
    let mut it = ctx.dot(ui, "tick", [HARD], tick(ctx), |to| [((floor - to.y) / graph.h - 0.34) / 0.66]);
    let on_tick = it.hovered || it.held;
    let (mut on_chop, mut on_release) = (false, false);
    let knee = shape.map_or(0.6, |shape| height(level_at(&smooth(&shape.lows), shape.ends / shape.seconds.max(1e-3))));
    let chop = |x1: f32| Pos::new(x1, floor - graph.h * knee.clamp(0.12, 0.95));
    if end != End::Itself {
        it = ctx.dot(ui, "release", [RELEASE], release, |to| [(to.x - x.1 - 14.0) / 84.0]);
        on_release = it.hovered || it.held;
    }
    if end == End::Chop && !on_release {
        it = ctx.dot(ui, "chop", [LENGTH], chop(x.1), |to| [(to.x - start - 24.0) / 128.0]);
        on_chop = it.hovered || it.held;
    }
    let x = reach(ctx);

    ui.p.hline(graph.x, graph.right(), floor, t.border);
    if let Some(shape) = &shape {
        let axis = Axis { x, ends: shape.ends, gone: gone(shape) };
        let points = |levels: &[f32; POINTS]| -> Vec<Pos> {
            let levels = smooth(levels);
            let moment = |i: usize| shape.seconds * i as f32 / (POINTS - 1) as f32;
            let shown = (0..POINTS).filter(|i| moment(*i) <= axis.gone + 0.004 && axis.at(moment(*i)) <= graph.right());
            let mut all = vec![Pos::new(start, floor)];
            all.extend(shown.map(|i| Pos::new(axis.at(moment(i)) + 1.0, floor - graph.h * height(levels[i]))));
            all
        };
        let lows = points(&shape.lows);
        widgets::curve(&mut ui.p, &lows, floor, t.accent);
        let highs = points(&shape.highs);
        let mut area = highs.clone();
        area.push(Pos::new(highs.last().map_or(start, |p| p.x), floor));
        ui.p.polygon_gradient(&area, (graph.y, floor), t.text.alpha(0.42), t.text.alpha(0.10));
        ui.p.polyline(&highs, 1.4, t.text.alpha(0.65));
        playhead(ui, live, shape, &axis, graph, end);
    }
    // Where the hand or the key comes in.
    if end == End::Key {
        let mut y = graph.y + 4.0;
        while y < floor {
            ui.p.vline(x.1, y, (y + 3.0).min(floor), t.text_dim.alpha(0.6));
            y += 6.0;
        }
    }
    let at = tick(ctx);
    ui.p.line(Pos::new(at.x, floor), at, 6.0, t.text.alpha(0.12));
    ui.p.line(Pos::new(at.x, floor), at, 2.0, t.text);

    // Words under it, and at the tick.
    let line = floor + 15.0;
    let dim = Text::new(10.5, t.text_dim).align(Align::Center);
    let lit = |on: bool| Text { color: if on { t.text } else { t.text_dim }, ..dim };
    match end {
        End::Itself => ui.p.text(Pos::new(start, line), "dead: the hand never lets it ring", dim.align(Align::Left)),
        _ => {
            let first = if end == End::Chop { "chop" } else { "key up" };
            // Close together they make room for each other.
            let apart = (52.0 - (x.2 - x.1)).max(0.0) * 0.5;
            ui.p.text(Pos::new((x.1 - apart).max(start + 16.0), line), first, lit(on_chop));
            ui.p.text(Pos::new((x.2 + apart).max(start + 68.0), line), "let go", lit(on_release));
        }
    }
    let tool = match manner(ctx, values[STYLE] as u8).means {
        Means::Bow => "bite of the bow".to_owned(),
        Means::Knock => "knuckles".to_owned(),
        Means::Pluck(Tool::Slap) => "bone of the thumb".to_owned(),
        Means::Pluck(Tool::Pop) => "a finger that pops".to_owned(),
        Means::Pluck(_) => format!("tick of the {}", tool_name(ctx.position(HARD) as f32).to_lowercase().replace("soft ", "")),
    };
    ui.p.text(Pos::new(graph.right(), graph.y + 2.0), &tool, Text { align: Align::Right, ..lit(on_tick) });

    if end == End::Chop {
        widgets::handle(ui, chop(x.1), widgets::HANDLE, on_chop);
    }
    if end != End::Itself {
        widgets::handle(ui, Pos::new(x.2, floor), widgets::HANDLE, on_release);
    }
    widgets::handle(ui, at, widgets::HANDLE - 1.0, on_tick);
    for (on, at, index) in [(on_tick, at, HARD), (on_chop, chop(x.1), LENGTH), (on_release, Pos::new(x.2, floor), RELEASE)] {
        if on {
            tag(ui, room, at, &format!("{} {}", ctx.name(index), ctx.value_text(index)));
        }
        ctx.typed_over(ui, index, field_at(room, at));
    }
}

/// Where the note that sounds is on its way.
fn playhead(ui: &mut Ui, live: &Live, shape: &NoteShape, axis: &Axis, graph: Rect, end: End) {
    let (Some(since), true) = (live.since(), live.level > 0.0) else { return };
    let seconds = match end {
        End::Key if live.up == 0.0 => since.min(axis.ends),
        End::Key => axis.ends + live.up.min(since),
        _ => since,
    };
    if seconds > axis.gone.min(shape.seconds) {
        return;
    }
    let (t, x) = (ui.theme, axis.at(seconds));
    let loud = height(level_at(&smooth(&shape.lows), seconds / shape.seconds.max(1e-3)));
    let at = Pos::new(x, graph.bottom() - graph.h * loud);
    ui.p.line(Pos::new(x, graph.bottom()), at, 1.4, t.text.alpha(0.7));
    widgets::glow(&mut ui.p, at, 14.0, t.text);
    ui.p.circle(at, 3.4, t.text);
}

/// The level at `u`, 0..=1 of the whole picture.
fn level_at(levels: &[f32; POINTS], u: f32) -> f32 {
    let i = if u.is_finite() { u.clamp(0.0, 1.0) * (POINTS - 1) as f32 } else { 0.0 };
    let (a, b) = (levels[i as usize], levels[(i as usize + 1).min(POINTS - 1)]);
    a + (b - a) * i.fract()
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::player::styles::manner;
    use string_engine::Kind;

    #[test]
    fn the_time_goes_on_and_ends_at_the_handles() {
        let axis = Axis { x: (10.0, 60.0, 100.0), ends: 0.09, gone: 0.2 };
        assert_eq!((axis.at(0.0), axis.at(0.09), axis.at(0.2)), (10.0, 60.0, 100.0));
        let all: Vec<f32> = (0..50).map(|i| axis.at(i as f32 * 0.005)).collect();
        assert!(all.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn every_style_ends_in_some_way() {
        let of = |kind: Kind, key: &str| end(manner(kind, kind.style_named(key).unwrap() as u8));
        assert!(of(Kind::Wacka, "stab") == End::Chop && of(Kind::Roots, "stop") == End::Chop);
        assert!(of(Kind::Upright, "finger") == End::Key && of(Kind::Upright, "bow") == End::Key);
        assert!(of(Kind::Upright, "knock") == End::Itself && of(Kind::Offbeat, "scratch") == End::Itself);
    }

    #[test]
    fn silence_and_nonsense_have_no_height() {
        assert_eq!((height(-60.0), height(f32::NAN), height(0.0)), (0.0, 0.0, 1.0));
        assert_eq!(level_at(&[-3.0; POINTS], f32::NAN), -3.0);
    }
}
