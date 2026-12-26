//! The pattern in large: where everything is on it, and what stands still.
//!
//! A note is a block: as long as it rings, as high as it is hard, in the row of what it plays.

use super::rows::{self, Place, Row, Shares};
use super::{edit, signs};
use crate::editor::widgets::{self, ink_on};
use crate::looks::{family, Family, Look};
use string_engine::patch::{Degree, Groove, Part, Step, Stroke};
use string_engine::player::groove::goes_up;
use string_engine::player::styles::{self, Ending, Into};
use string_engine::Kind;
use ui_kit::{Align, Color, Painter, Pos, Rect, Text};

/// Free between two rows.
const GAP: f32 = 3.0;
/// Room over and under the foot's line.
const EDGE: f32 = 12.0;

/// Where things are on the stage.
#[derive(Clone, Copy)]
pub struct Cells {
    pub area: Rect,
    pub len: usize,
    kind: Kind,
    shares: Shares,
}

impl Cells {
    pub fn new(area: Rect, kind: Kind, len: usize, shares: Shares) -> Self {
        Self { area, len: len.max(1), kind, shares }
    }

    pub fn width(&self) -> f32 {
        self.area.w / self.len as f32
    }

    pub fn x(&self, step: f32) -> f32 {
        self.area.x + step * self.width()
    }

    pub fn row(&self, i: usize) -> Rect {
        let (top, h) = self.shares.row(i);
        Rect::new(self.area.x, self.area.y + top * self.area.h + 0.5 * GAP, self.area.w, (h * self.area.h - GAP).max(4.0))
    }

    /// The step at `x`; beside the stage the nearest one.
    pub fn step_at(&self, x: f32) -> usize {
        (((x - self.area.x) / self.width()).max(0.0) as usize).min(self.len - 1)
    }

    /// The row at `y`, and the single note there.
    pub fn place_at(&self, y: f32) -> Place {
        let all = rows::rows(self.kind);
        let row = self.shares.at((y - self.area.y) / self.area.h.max(1.0), all.len());
        let degree = match all[row] {
            Row::Of(degree) => degree,
            _ => {
                let of = self.ladder(row);
                let up = ((of.bottom() - y) / of.h * rows::LADDER.len() as f32).max(0.0) as usize;
                rows::LADDER[up.min(rows::LADDER.len() - 1)]
            }
        };
        Place { row, degree }
    }

    /// The part of the row of single notes in which their middles are.
    fn ladder(&self, row: usize) -> Rect {
        let of = self.row(row);
        let edge = (0.12 * of.h).min(11.0);
        of.inset_xy(0.0, edge)
    }

    /// The block of a note at step `i` that rings for `steps`.
    pub fn block(&self, i: usize, note: &Step, steps: f32) -> Rect {
        let place = rows::place_of(self.kind, note);
        let row = self.row(place.row);
        let force = note.velocity.clamp(0.0, 1.0);
        let (x, w) = (self.x(i as f32) + 1.5, (steps * self.width() - 3.0).max(4.0));
        if rows::rows(self.kind)[place.row] == Row::One {
            let ladder = self.ladder(place.row);
            let h = (row.h * (0.16 + 0.16 * force)).clamp(8.0, 30.0);
            let middle = ladder.bottom() - ladder.h * (rows::rung(place.degree) as f32 + 0.5) / rows::LADDER.len() as f32;
            return Rect::new(x, (middle - 0.5 * h).clamp(row.y, (row.bottom() - h).max(row.y)), w, h);
        }
        let h = (row.h - 2.0) * (0.3 + 0.7 * force);
        Rect::new(x, row.bottom() - 1.0 - h, w, h)
    }

    /// The block of the note that is on step `i`.
    pub fn note(&self, groove: &Groove, i: usize) -> Rect {
        self.block(i, &groove.steps[i], edit::sounds_for(groove, i))
    }

    /// How far the upper edge of a note is pulled for all of its force.
    pub fn pull(&self, note: &Step) -> f32 {
        (0.7 * self.row(rows::place_of(self.kind, note).row).h).max(70.0)
    }

    /// The height of a value 0..=1 that is drawn over all rows, and back.
    pub fn level_y(&self, level: f32) -> f32 {
        self.area.bottom() - EDGE - level.clamp(0.0, 1.0) * (self.area.h - 2.0 * EDGE)
    }
    pub fn level_at(&self, y: f32) -> f32 {
        ((self.area.bottom() - EDGE - y) / (self.area.h - 2.0 * EDGE).max(1.0)).clamp(0.0, 1.0)
    }

    /// Points of a smooth line for each step. An even number, so that one is in the middle, where the value is.
    fn fine(&self) -> usize {
        2 * (self.width() / 12.0).clamp(2.0, 12.0) as usize
    }

    /// The foot's line, as smooth as a foot is. It goes round the end, as the pattern does.
    pub fn foot(&self, groove: &Groove) -> Vec<Pos> {
        let steps = groove.active();
        let n = steps.len();
        let at = |i: usize| steps[i % n].wah;
        let fine = self.fine();
        (0..=n * fine)
            .map(|k| {
                // The place of a step's value is its middle.
                let along = k as f32 / fine as f32 + n as f32 - 0.5;
                let (i, u) = (along as usize, along.fract());
                let (a, b, c, d) = (at(i + n - 1), at(i), at(i + 1), at(i + 2));
                let curve = b + 0.5 * u * (c - a + u * (2.0 * a - 5.0 * b + 4.0 * c - d + u * (3.0 * (b - c) + d - a)));
                Pos::new(self.x(k as f32 / fine as f32), self.level_y(curve))
            })
            .collect()
    }

    /// The height of the foot's line at `x`.
    pub fn foot_y(&self, groove: &Groove, x: f32) -> f32 {
        let line = self.foot(groove);
        let k = ((x - self.area.x) / self.width() * self.fine() as f32).max(0.0);
        let (i, u) = ((k as usize).min(line.len() - 1), k.fract());
        let next = line[(i + 1).min(line.len() - 1)];
        line[i].y + (next.y - line[i].y) * u
    }
}

/// The colour of a style: its family's, but that on the guitars the short stroke is the plain one, and lit
/// in the colour of the instrument; what rings is a little paler.
pub fn tone(look: &Look, style: u8) -> Color {
    let style = usize::from(style);
    match family(look.kind, style) {
        Family::Short if look.kind.is_guitar() => look.families[Family::Note as usize],
        Family::Note if look.kind.is_guitar() => look.families[Family::Note as usize].mix(look.families[Family::Short as usize], 0.55),
        _ => look.family(style),
    }
}

/// The style that needs no word: the plain one, unless there is hardly any of it, and then the one most
/// of the notes have.
pub fn usual(kind: Kind, groove: &Groove) -> u8 {
    let mut count = [0; string_engine::kind::STYLES];
    for step in groove.active().iter().filter(|s| s.on && !rows::is_dead(kind, s.style)) {
        count[usize::from(step.style).min(count.len() - 1)] += 1;
    }
    let most = count.iter().max().copied().unwrap_or(0);
    if 3 * count[0] >= most {
        return 0;
    }
    count.iter().position(|n| *n == most).unwrap_or(0) as u8
}

/// Whether a stroke goes up, and whether that was drawn: if not, the hand goes as it likes.
pub fn stroke(kind: Kind, groove: &Groove, i: usize) -> (bool, bool) {
    let step = &groove.steps[i];
    match (step.stroke, styles::manner(kind, step.style).stroke) {
        (Stroke::Down, _) => (false, true),
        (Stroke::Up, _) => (true, true),
        (Stroke::Auto, Stroke::Down) => (false, false),
        (Stroke::Auto, Stroke::Up) => (true, false),
        _ => (goes_up(groove.grid, i as i64), false),
    }
}

/// How the notes are painted.
pub struct Skin<'a> {
    pub look: &'a Look,
    /// How far everything steps back, 0..=1: the patterns are off, or something is drawn over them.
    pub back: f32,
    /// The style without a word.
    pub usual: u8,
    /// How far a note is lit because it sounds, 0..=1.
    pub lit: f32,
}

impl Skin<'_> {
    fn color(&self, note: &Step) -> Color {
        let ground = self.look.theme.bg;
        let force = 0.55 + 0.45 * note.velocity.clamp(0.0, 1.0);
        ground.mix(tone(self.look, note.style), force * (1.0 - 0.6 * self.back)).mix(Color::WHITE, self.lit)
    }
}

/// Everything that stands still: rows, beats, notes and what joins them.
pub fn picture(p: &mut Painter, cells: &Cells, groove: &Groove, skin: &Skin) {
    let t = &skin.look.theme;
    let kind = skin.look.kind;
    p.rect(cells.area, t.bg);
    let mut used = [false; rows::MOST];
    let notes: Vec<usize> = (0..cells.len).filter(|i| groove.steps[*i].on).collect();
    for i in &notes {
        used[rows::place_of(kind, &groove.steps[*i]).row] = true;
    }
    for (i, used) in used.iter().enumerate().take(rows::rows(kind).len()) {
        p.rrect(cells.row(i), 3.0, if *used { t.panel.mix(t.control, 0.12) } else { t.bg.mix(t.panel, 0.6) });
    }
    beats(p, cells, groove, skin.look);
    // Not over the names of the rows.
    let near = Rect { x: cells.area.x - 4.0, w: cells.area.w + 8.0, ..cells.area };
    p.clipped(near, |p| joins(p, cells, groove, &notes, skin));
    if let Some((last, over)) = edit::rings_over(groove) {
        // What still rings when the pattern starts over.
        let end = notes.first().map_or(cells.len as f32, |i| *i as f32).min(over);
        if end > 0.02 {
            let block = cells.block(0, &groove.steps[last], end);
            p.rrect(Rect { x: cells.area.x - 4.0, w: block.w + 4.0, ..block }, radius(block), skin.color(&groove.steps[last]).alpha(0.4));
        }
    }
    for i in &notes {
        note(p, cells.note(groove, *i), &groove.steps[*i], stroke(kind, groove, *i), cells.width(), skin);
    }
}

/// The lines of the beats, and a faint one between two of them.
fn beats(p: &mut Painter, cells: &Cells, groove: &Groove, look: &Look) {
    let t = &look.theme;
    let beat = edit::beat(groove.grid);
    let half = if beat % 2 == 0 { beat / 2 } else { beat };
    for i in (0..cells.len).filter(|i| i % half == 0) {
        let x = cells.x(i as f32).round();
        let (w, color) = match i {
            i if i % (4 * beat) == 0 => (2.0, t.border.mix(t.text_dim, 0.35)),
            i if i % beat == 0 => (1.0, t.border.mix(t.text_dim, 0.12)),
            _ => (1.0, t.border.alpha(0.55)),
        };
        p.rect(Rect::new(x - 0.5 * w, cells.area.y, w, cells.area.h), color);
    }
}

fn radius(block: Rect) -> f32 {
    (0.3 * block.h).min(0.3 * block.w).min(5.0)
}

/// One block with what there is to say about it. `cell` is the width of a step.
pub fn note(p: &mut Painter, block: Rect, note: &Step, (up, sure): (bool, bool), cell: f32, skin: &Skin) {
    let kind = skin.look.kind;
    let color = skin.color(note);
    p.rrect_gradient(block, radius(block), color.mix(Color::WHITE, 0.1), color.mix(skin.look.theme.bg, 0.08));
    let ink = ink_on(color);
    let room = block.inset_xy(if block.w > 40.0 { 6.0 } else { 3.0 }, 0.0);
    if room.h < 10.0 {
        return;
    }
    let one = kind.is_guitar() && rows::rows(kind)[rows::place_of(kind, note).row] == Row::One;
    // Where a line or bars are drawn over the blocks, words would be in their way.
    let plain = note.style == skin.usual || note.style == styles::ghost(kind) || skin.back > 0.6;
    let word = if plain { "" } else { kind.styles().get(usize::from(note.style)).map_or("", |s| s.name) };
    let mut said = if one && skin.back <= 0.6 { short(note.degree).to_owned() } else { String::new() };
    if note.shift != 0 && skin.back <= 0.6 {
        said += &format!("{:+}", note.shift);
    }
    let style = Text::new(10.0, ink).bold();
    let full = [said.as_str(), word].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    if kind.is_guitar() {
        // Under the word, before it, or in its place.
        let (tall, bare) = (room.h >= 40.0, full.is_empty());
        let before = !tall && !bare && room.w >= p.text_width(&full, style) + 34.0;
        let arrow = if tall {
            Pos::new(block.center().x, block.bottom() - 11.0)
        } else {
            Pos::new(block.x + if before { 11.0 } else { 0.5 * cell.min(block.w) }, block.center().y)
        };
        if tall || bare || before {
            widgets::stroke_arrow(p, arrow, 9.0_f32.min(room.h - 2.0), !up, ink.alpha(if sure { 0.95 } else { 0.45 }));
        }
        let line = if tall { Rect { h: 14.0, y: block.y + 5.0, ..room } } else { room };
        words(p, line, &full, &said, word, note.style, style.align(Align::Center), kind);
    } else {
        words(p, Rect { h: room.h.min(24.0), y: block.center().y - 0.5 * room.h.min(24.0), ..room }, &full, &said, word, note.style, style, kind);
    }
}

/// All that is to be said if it fits, or what is most needed, or a sign.
#[allow(clippy::too_many_arguments)]
fn words(p: &mut Painter, room: Rect, full: &str, said: &str, word: &str, style: u8, text: Text, kind: Kind) {
    if full.is_empty() {
        return;
    }
    let fits = |p: &Painter, s: &str| p.text_width(s, text) <= room.w;
    if fits(p, full) {
        p.text_in(room, full, text);
    } else if !said.is_empty() && fits(p, said) {
        p.text_in(room, said, text);
    } else if !word.is_empty() && room.w >= 7.0 {
        let r = (0.5 * room.w).min(5.5);
        let x = if text.align == Align::Center { room.center().x } else { room.x + r + 1.0 };
        signs::style(p, kind, style, Pos::new(x, room.center().y), r, text.color);
    }
}

/// A note of the chord in as few letters as will do.
pub fn short(degree: Degree) -> &'static str {
    ["1", "2", "3", "4", "5", "6", "7", "8", "10", "\u{2193}5", "\u{2193}7", "b1", "#1", "walk"][degree as usize]
}

/// A line that leaves one height level and comes in level at another.
fn bow(p: &mut Painter, from: Pos, to: Pos, width: f32, color: Color) {
    let points: Vec<Pos> = (0..=8)
        .map(|k| k as f32 / 8.0)
        .map(|u| Pos::new(from.x + (to.x - from.x) * u, from.y + (to.y - from.y) * u * u * (3.0 - 2.0 * u)))
        .collect();
    p.polyline(&points, width, color);
}

/// What leads from one note to the next, or off it.
fn joins(p: &mut Painter, cells: &Cells, groove: &Groove, notes: &[usize], skin: &Skin) {
    let kind = skin.look.kind;
    let w = cells.width();
    let live = |i: usize| !rows::is_dead(kind, groove.steps[i].style);
    for (k, &i) in notes.iter().enumerate().filter(|(_, i)| live(**i)) {
        let (step, block) = (&groove.steps[i], cells.note(groove, i));
        let color = skin.color(step);
        let before = k.checked_sub(1).map(|k| notes[k]).filter(|b| live(*b)).map(|b| (b, cells.note(groove, b)));
        let manner = styles::manner(kind, step.style);
        let middle = Pos::new(block.x + 1.0, block.center().y);
        let reach = (0.8 * w).min(30.0);
        match manner.into {
            Into::Slide(_) | Into::Push { .. } => {
                // From the note before, if that is near; if not, from below.
                let near = before.filter(|(_, b)| !kind.is_guitar() && block.x - b.right() < 2.2 * w);
                let from = near.map_or(Pos::new(middle.x - reach, middle.y + 14.0), |(_, b)| Pos::new(b.right() - 1.0, b.center().y));
                let from = if middle.x - from.x < 5.0 { Pos::new(middle.x - 5.0, from.y) } else { from };
                bow(p, from, middle, 2.5, color.alpha(0.85));
            }
            Into::Hammer { .. } => {
                let from = Pos::new(middle.x - 0.6 * reach, middle.y + 9.0);
                p.polyline(&[from, Pos::new(middle.x - 0.2 * reach, from.y), Pos::new(middle.x - 0.2 * reach, middle.y), middle], 2.0, color.alpha(0.85));
            }
            Into::Rake { .. } => {
                for n in 1..=3 {
                    let x = middle.x - 4.5 * n as f32;
                    p.line(Pos::new(x - 2.0, middle.y + 5.0), Pos::new(x + 2.0, middle.y - 5.0), 1.6, color.alpha(1.0 - 0.22 * n as f32));
                }
            }
            _ => {}
        }
        let end = Pos::new(block.right() - 1.0, block.center().y);
        match manner.ending {
            Ending::Fall { .. } => bow(p, end, Pos::new(end.x + 1.1 * reach, end.y + 24.0), 2.5, color.alpha(0.8)),
            Ending::Dive { .. } => bow(p, end, Pos::new(end.x + 1.4 * reach, end.y + 40.0), 2.5, color.alpha(0.8)),
            _ => {}
        }
        // Tied: it rings until the very moment the next one starts.
        if let Some((b, from)) = before.filter(|(b, _)| !kind.is_guitar() && edit::sounds_for(groove, *b) >= (i - b) as f32 - 0.02) {
            if matches!(manner.into, Into::Straight) && (from.center().y - block.center().y).abs() > 3.0 {
                let x = block.x - 1.5;
                let color = skin.color(&groove.steps[b]).alpha(0.7);
                p.line(Pos::new(x, from.center().y), Pos::new(x, block.center().y), 2.0, color);
            }
        }
    }
}

/// What a note plays, in words: "Slide, the fifth +2".
pub fn said(kind: Kind, note: &Step) -> String {
    let style = kind.styles().get(usize::from(note.style)).map_or("", |s| s.name);
    if rows::is_dead(kind, note.style) {
        return style.to_owned();
    }
    let what = if !kind.is_guitar() || note.part == Part::Note || rows::is_line(kind, note.style) {
        rows::degree_words(note.degree)
    } else {
        rows::rows(kind)[rows::place_of(kind, note).row].words()
    };
    if note.shift == 0 { format!("{style}, {what}") } else { format!("{style}, {what} {:+}", note.shift) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full(kind: Kind, len: usize) -> (Cells, Groove) {
        let mut g = Groove::empty();
        g.len = len as u8;
        for (i, s) in g.steps.iter_mut().enumerate() {
            *s = Step { on: true, length: 16.0, velocity: 1.0, style: (i % 12) as u8, degree: Degree::ALL[i % 14], ..Step::OFF };
        }
        (Cells::new(Rect::new(76.0, 144.0, 1144.0, 288.0), kind, len, Shares::of(kind, &g, None)), g)
    }

    #[test]
    fn blocks_stay_on_the_stage_and_apart() {
        for kind in Kind::INSTRUMENTS {
            for len in [1usize, 7, 16, 32] {
                let (cells, g) = full(kind, len);
                for i in 0..len {
                    let (b, a) = (cells.note(&g, i), cells.area);
                    assert!(b.x >= a.x && b.right() <= a.right() && b.y >= a.y && b.bottom() <= a.bottom(), "{kind:?} {len} {i}: {b:?}");
                    assert!(i == 0 || b.x >= cells.note(&g, i - 1).right());
                    assert_eq!(cells.step_at(b.center().x), i);
                    assert_eq!(cells.place_at(b.center().y).row, rows::place_of(kind, &g.steps[i]).row, "{kind:?} {i}");
                }
            }
        }
    }

    #[test]
    fn a_single_note_on_a_guitar_is_found_where_it_is_drawn() {
        let mut g = Groove::empty();
        g.steps[0] = Step { on: true, part: Part::Note, ..Step::OFF };
        let cells = Cells::new(Rect::new(76.0, 144.0, 1144.0, 288.0), Kind::Wacka, 16, Shares::of(Kind::Wacka, &g, None));
        let middles: Vec<f32> = rows::LADDER[2..11]
            .iter()
            .map(|degree| {
                g.steps[0].degree = *degree;
                let y = cells.note(&g, 0).center().y;
                assert_eq!(cells.place_at(y).degree, *degree);
                y
            })
            .collect();
        assert!(middles.windows(2).all(|w| w[1] < w[0] - 4.0), "each is higher than the one before");
    }

    #[test]
    fn the_foots_line_goes_through_every_step_and_closes() {
        let (cells, mut g) = full(Kind::Wacka, 16);
        g.steps.iter_mut().enumerate().for_each(|(i, s)| s.wah = ((i * 7) % 16) as f32 / 15.0);
        for i in 0..16 {
            let x = cells.x(i as f32 + 0.5);
            assert!((cells.foot_y(&g, x) - cells.level_y(g.steps[i].wah)).abs() < 0.5, "step {i}");
        }
        let line = cells.foot(&g);
        assert!((line[0].y - line.last().unwrap().y).abs() < 0.01 && line.iter().all(|p| cells.area.contains(*p) || p.x == cells.area.right()));
        for y in [0.0, 0.3, 1.0] {
            assert!((cells.level_at(cells.level_y(y)) - y).abs() < 1e-5);
        }
    }

    #[test]
    fn every_style_and_note_can_be_said() {
        for kind in Kind::INSTRUMENTS {
            for style in 0..12 {
                for degree in Degree::ALL {
                    assert!(said(kind, &Step { style, degree, shift: 1, ..Step::OFF }).len() > 3);
                }
            }
        }
        assert_eq!(said(Kind::Wacka, &Step { part: Part::High, ..Step::OFF }), "Stab, the high strings");
        assert_eq!(said(Kind::Roots, &Step { degree: Degree::Fifth, shift: -1, ..Step::OFF }), "Finger, the fifth -1");
    }
}
