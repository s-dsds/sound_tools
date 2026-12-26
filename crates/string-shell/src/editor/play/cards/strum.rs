//! The strum of a guitar: when each string is struck, from the first to the last. The end is dragged for
//! how long it takes, the first string for how much louder it is than the last.

use super::{field_at, tag, word_choice, Live};
use crate::editor::{widgets, Ctx};
use string_engine::look;
use string_engine::params::{chord, Values, CHORD};
use string_engine::player::settings::USUAL;
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

const TIME: usize = CHORD.at(chord::STRUM);
const DIRECTION: usize = CHORD.at(chord::DIRECTION);
const ACCENT: usize = CHORD.at(chord::ACCENT);
const SETS: usize = CHORD.at(chord::STRINGS);

/// Strings of a guitar, and those of each set: the first, and the one after the last.
const STRINGS: usize = 6;
const OF_SET: [(usize, usize); 5] = [(3, 6), (2, 6), (1, 5), (0, 4), (0, 6)];
/// The size of the first dot, and how far it is pulled for all of Accent.
const DOT: f32 = 7.5;
const PULL: f32 = 70.0;

fn way(seconds: f32) -> String {
    if seconds >= 1.0 { format!("{seconds:.2} s") } else { format!("{:.0} ms", 1000.0 * seconds) }
}

/// The room of the strings in the card, where the first one is struck, and how far away the last one is at
/// the least and at the most.
fn rooms(card: Rect) -> (Rect, f32, (f32, f32)) {
    let mut room = widgets::card_room(card);
    room.take_bottom(24.0 + 20.0);
    let graph = Rect::new(room.x, room.y + 8.0, room.w, room.h - 14.0);
    (graph, graph.x + 22.0, (14.0, graph.w - 60.0))
}

/// The dot of Strum Time by its position, if the last string is the highest.
pub fn end_at(card: Rect, time: f32) -> Pos {
    let (graph, start, (least, most)) = rooms(card);
    Pos::new(start + least + (most - least) * time, graph.y)
}

pub fn frame(ui: &mut Ui, card: Rect, ctx: &mut Ctx, live: &Live, values: &Values) {
    let mut room = widgets::card(ui, card, "Strum", "");
    word_choice(ui, ctx, card, DIRECTION);
    let t = ui.theme;
    ctx.hover(ui, card, "When each string is struck, from the first to the last.");
    let sets = room.take_bottom(24.0);
    let words = room.take_bottom(20.0);
    let (graph, start, (least, most)) = rooms(card);
    let y = |i: usize| graph.bottom() - graph.h * i as f32 / (STRINGS - 1) as f32;

    let met = look::strum(ctx.kind, values, USUAL);
    let whole = met.iter().flatten().fold(0.0f32, |most, t| most.max(*t));
    let struck: Vec<(usize, f32)> = met.iter().enumerate().filter_map(|(i, t)| t.map(|t| (i, t))).collect();
    let (Some(first), Some(last)) = (
        struck.iter().min_by(|a, b| a.1.total_cmp(&b.1)).copied(), struck.iter().max_by(|a, b| a.1.total_cmp(&b.1)).copied(),
    ) else { return };
    let reach = |ctx: &Ctx| least + (most - least) * ctx.position(TIME) as f32;
    let x = |ctx: &Ctx, seconds: f32| start + reach(ctx) * if whole > 0.0 { seconds / whole } else { 0.0 };

    let begin = Pos::new(start, y(first.0));
    let end = |ctx: &Ctx| Pos::new(start + reach(ctx), y(last.0));
    let mut it = ctx.dot(ui, "strum-end", [TIME], end(ctx), |to| [(to.x - start - least) / (most - least)]);
    let on_end = it.hovered || it.held;
    let mut on_first = false;
    if !on_end {
        // The nearer to its neighbours in loudness, the smaller it is.
        it = ui.interact(crate::editor::control::param_id(ACCENT), crate::editor::play::grip::around(begin, widgets::GRIP));
        ctx.pull(ui, ACCENT, it, Pos::new(0.0, -PULL));
        ctx.hint_param(ui, crate::editor::play::grip::around(begin, widgets::GRIP), ACCENT);
        on_first = it.hovered || it.held;
    }

    let since = live.since().filter(|age| *age < 0.7);
    for i in 0..STRINGS {
        let used = met[i].is_some();
        // A string that was met in the last stroke lights up.
        let lit = match (since, live.met[i]) {
            (Some(age), Some(_)) => (1.0 - age / 0.7).max(0.0),
            _ => 0.0,
        };
        let base = if used { t.text_dim.alpha(0.55) } else { t.border.alpha(0.6) };
        ui.p.hline(graph.x, graph.right(), y(i), base);
        if lit > 0.0 {
            ui.p.line(Pos::new(graph.x, y(i)), Pos::new(graph.right(), y(i)), 1.0 + 1.5 * lit, t.accent.alpha(0.8 * lit));
        }
    }
    let path: Vec<Pos> = struck_in_order(&struck).into_iter().map(|(i, seconds)| Pos::new(x(ctx, seconds), y(i))).collect();
    ui.p.polyline(&path, 7.0, t.accent.alpha(0.12));
    ui.p.polyline(&path, 1.4, t.text.alpha(0.8));
    let accent = ctx.position(ACCENT) as f32;
    for (i, seconds) in &struck {
        // What Accent takes from the last string, in the size of its dot.
        let along = if whole > 0.0 { seconds / whole } else { 0.0 };
        let r = DOT * (1.0 - 0.72 * accent * along) * if (*i, *seconds) == first { 1.0 } else { 0.9 };
        let at = Pos::new(x(ctx, *seconds), y(*i));
        let flash = since.filter(|_| live.met[*i].is_some()).map_or(0.0, |age| (1.0 - age / 0.35).max(0.0));
        if flash > 0.0 {
            widgets::glow(&mut ui.p, at, r + 12.0 * flash, t.text);
        }
        if (*i, *seconds) != last || struck.len() == 1 {
            ui.p.circle(at, r, t.accent.mix(t.text, 0.7 * flash).alpha(1.0 - 0.45 * accent * along));
        }
    }
    if on_first {
        ui.p.circle_stroke(begin, DOT + 4.0, 1.6, t.accent);
    }
    widgets::handle(ui, end(ctx), widgets::HANDLE, on_end);
    let text = format!("{} from the first string to the last", way(whole));
    widgets::text_in(&mut ui.p, words, &text, Text::new(10.5, t.text));
    set_row(ui, sets, ctx);
    for (on, at, index) in [(on_end, end(ctx), TIME), (on_first, begin, ACCENT)] {
        if on {
            tag(ui, Rect { y: graph.y - 14.0, h: graph.h + 14.0, ..graph }, at, &format!("{} {}", ctx.name(index), ctx.value_text(index)));
        }
        ctx.typed_over(ui, index, field_at(graph, at));
    }
}

fn struck_in_order(struck: &[(usize, f32)]) -> Vec<(usize, f32)> {
    let mut all = struck.to_vec();
    all.sort_by(|a, b| a.1.total_cmp(&b.1));
    all
}

/// Which strings the chord is on, as small pictures of them.
fn set_row(ui: &mut Ui, room: Rect, ctx: &mut Ctx) {
    let t = ui.theme;
    let labels = chord::SETS;
    let chosen = ctx.value(SETS) as usize;
    let mut row = Rect::new(room.x, room.y + 3.0, room.w, 21.0);
    let mut over = None;
    for (i, (from, to)) in OF_SET.into_iter().enumerate() {
        let cell = row.take_left(33.0);
        row.take_left(4.0);
        let it = ui.interact(Ui::id_n(Ui::id("string-set"), i), cell);
        let on = i == chosen;
        ui.p.rrect(cell, 5.0, if on { t.accent.alpha(0.20) } else if it.hovered { t.control_hover } else { t.control.alpha(0.7) });
        if on {
            ui.p.rrect_stroke(cell, 5.0, 1.0, t.accent.alpha(0.8));
        }
        for s in 0..STRINGS {
            let (y, used) = (cell.bottom() - 4.0 - 2.6 * s as f32, (from..to).contains(&s));
            let color = if used && on { t.accent } else if used { t.text_dim } else { t.text_dim.alpha(0.22) };
            ui.p.line(Pos::new(cell.x + 6.0, y), Pos::new(cell.right() - 6.0, y), if used { 1.4 } else { 1.0 }, color);
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
            over = Some(i);
        }
        if it.clicked {
            ctx.choose(SETS, i);
        }
        ctx.hover(ui, cell, &format!("Strings  {}  \u{b7}  Which strings the chord is on.", labels.get(i).unwrap_or(&"")));
    }
    let shown = over.unwrap_or(chosen);
    row.take_left(6.0);
    let color = if over.is_some() { t.text } else { t.text_dim };
    ui.p.text(Pos::new(row.x, row.center().y), labels.get(shown).unwrap_or(&""), Text::new(10.5, color).align(Align::Left));
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::params::defaults;
    use string_engine::Kind;

    #[test]
    fn the_small_pictures_show_the_strings_the_engine_strums() {
        for (i, (from, to)) in OF_SET.into_iter().enumerate() {
            let mut values = defaults(Kind::Wacka);
            values[SETS] = i as f32;
            let met = look::strum(Kind::Wacka, &values, USUAL);
            let used: Vec<usize> = (0..STRINGS).filter(|s| met[*s].is_some()).collect();
            assert_eq!(used, (from..to).collect::<Vec<_>>(), "{}", chord::SETS[i]);
        }
        assert_eq!(chord::SETS.len(), OF_SET.len());
    }
}
