//! The instrument and how it is played.
//!
//! For now a placeholder that keeps every parameter within reach: the styles, how a note goes, the
//! touch, and all the rest under More. The stage with the strings and the pictures to shape come in its
//! place.

mod sketch;
pub mod styles;

use super::control::More;
use super::{widgets, Ctx, MARGIN};
use sketch::Sketch;
use string_engine::look::{FLOOR, POINTS};
use string_engine::params::{bass, boxed, chord, exposed, hand, master, play, Block, Values};
use string_engine::params::{BASS, BODY, CHORD, FOOT, GROOVE, HAND, MASTER, PICKUP, PLAY, RIG, STRINGS};
use string_engine::Kind;
use ui_kit::{Pos, Rect, Text, Ui};

/// Columns of the sheet with the touch.
pub const COLUMNS: usize = 6;
/// The most controls in a column under More.
const ROWS: usize = 10;

pub(super) struct Parts {
    pub styles: Rect,
    note: Rect,
    touch: Rect,
    pub sheet: Rect,
    /// The button of the drawer, and the drawer: over all but the styles.
    more: Rect,
    drawer: Rect,
}

pub(super) fn parts(area: Rect) -> Parts {
    let mut rest = area.inset_xy(MARGIN, 0.0);
    rest.take_top(12.0);
    let mut styles = rest.take_top(34.0);
    let more = styles.take_right(64.0);
    styles.take_right(10.0);
    rest.take_top(10.0);
    let drawer = rest;
    let mut cards = rest.take_top(330.0);
    rest.take_top(16.0);
    let note = cards.take_left(cards.w * 0.62);
    cards.take_left(10.0);
    Parts { styles, note, touch: cards, sheet: rest, more, drawer }
}

/// What is always there in the bars, and needs no second place here.
fn elsewhere(kind: Kind) -> Vec<usize> {
    let mut all = vec![PLAY.at(play::STYLE), PLAY.at(play::WHEEL), PLAY.at(play::PRESS), PLAY.at(play::BEND)];
    all.push(MASTER.at(master::VOLUME));
    if kind.is_guitar() {
        all.extend([chord::KEYS, chord::QUALITY, chord::KEY, chord::SCALE].map(|i| CHORD.at(i)));
    } else {
        all.extend([bass::VOICES, bass::CHORD].map(|i| BASS.at(i)));
    }
    all
}

fn of_block(block: &Block, index: usize) -> bool {
    (block.first..block.first + block.len()).contains(&index)
}

/// The parameters of a block, under its name.
fn group(kind: Kind, name: &'static str, blocks: &[&Block]) -> (&'static str, Vec<usize>) {
    let elsewhere = elsewhere(kind);
    let mine = |i: &usize| blocks.iter().any(|b| of_block(b, *i)) && !elsewhere.contains(i);
    (name, exposed(kind).iter().copied().filter(mine).collect())
}

/// What is under More.
fn rest(kind: Kind) -> Vec<(&'static str, Vec<usize>)> {
    let mut all = Vec::new();
    for (name, blocks) in [
        ("Player", &[&PLAY, &BASS, &CHORD][..]), ("Strings", &[&STRINGS]), ("Body and pickup", &[&BODY, &PICKUP]),
        ("Foot", &[&FOOT]), ("Output", &[&MASTER]),
    ] {
        let (name, indices) = group(kind, name, blocks);
        all.extend(indices.chunks(ROWS).enumerate().map(|(i, part)| (if i == 0 { name } else { "" }, part.to_vec())));
    }
    all
}

/// The values that make a difference to a note on its way to the rig; the others are left at 0, so that
/// turning them asks for no new picture.
fn played(value: impl Fn(usize) -> f32) -> Values {
    let other = |i: usize| boxed(i).is_some() || [&GROOVE, &MASTER, &RIG].iter().any(|b| of_block(b, i));
    std::array::from_fn(|i| if other(i) { 0.0 } else { value(i) })
}

pub struct Page {
    touch: Vec<usize>,
    rest: Vec<(&'static str, Vec<usize>)>,
    more: More,
    sketch: Sketch,
}

impl Page {
    pub fn new(kind: Kind) -> Self {
        let touch = group(kind, "", &[&HAND]).1;
        Self { touch, rest: rest(kind), more: More::default(), sketch: Sketch::new(kind) }
    }

    fn note(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
        let values = played(|i| ctx.value(i) as f32);
        let mut shape = self.sketch.of(&values);
        // A snapshot is to have it.
        while ctx.hold && self.sketch.is_waiting() {
            std::thread::sleep(std::time::Duration::from_millis(1));
            shape = self.sketch.of(&values);
        }
        let seconds = shape.map_or(String::new(), |shape| format!("{:.2} s", shape.seconds));
        let mut inner = widgets::card(ui, area, "How a note goes", &seconds);
        let Some(shape) = shape else { return };
        let t = ui.theme;
        let foot = inner.take_bottom(14.0);
        let points = |levels: &[f32; POINTS]| -> Vec<Pos> {
            let at = |(i, db): (usize, &f32)| Pos::new(
                inner.x + inner.w * i as f32 / (POINTS - 1) as f32, inner.y + inner.h * (db / FLOOR).clamp(0.0, 1.0),
            );
            levels.iter().enumerate().map(at).collect()
        };
        widgets::curve(&mut ui.p, &points(&shape.lows), inner.bottom(), t.accent);
        ui.p.polyline(&points(&shape.highs), 1.6, t.accent2);
        let x = inner.x + inner.w * (shape.ends / shape.seconds.max(1e-3)).clamp(0.0, 1.0);
        ui.p.vline(x, inner.y, inner.bottom(), t.text_dim);
        ui.p.text_in(foot, "Lows filled, highs as a line", Text::new(10.5, t.text_dim));
        ctx.hover(ui, area, "The loudness of one note of this style over time.");
    }
}

impl super::Page for Page {
    fn frame(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
        let at = parts(area);
        styles::chips(ui, at.styles, ctx);
        self.more.button(ui, Ui::id("more"), at.more);
        ctx.hover(ui, at.more, "Everything else about the player, the strings and the instrument.");
        if self.more.open {
            let columns: Vec<(&str, &[usize])> = self.rest.iter().map(|(name, all)| (*name, all.as_slice())).collect();
            self.more.frame(ui, ctx, at.drawer, &columns);
            return;
        }
        self.note(ui, at.note, ctx);
        let field = widgets::card(ui, at.touch, "Where and with what", "");
        ctx.field(ui, (HAND.at(hand::PLACE), HAND.at(hand::HARD)), field, ["nail or pick", "", "over the neck, flesh", "by the bridge"]);
        let columns: Vec<(&str, &[usize])> = self.touch.chunks(1).map(|one| ("", one)).collect();
        ctx.sheet(ui, at.sheet, COLUMNS, &columns);
    }

    fn is_moving(&self) -> bool {
        self.sketch.is_waiting()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::control;

    #[test]
    fn a_note_goes_as_it_goes_whatever_the_rig_and_the_pattern_do() {
        for kind in Kind::ALL {
            let mut look = string_engine::look::Look::new(kind);
            for patch in string_engine::factory_patches(kind).iter().step_by(9) {
                assert_eq!(look.note(&patch.values), look.note(&played(|i| patch.values[i])), "{kind:?} {}", patch.name);
            }
        }
    }

    #[test]
    fn every_parameter_has_a_place() {
        for kind in Kind::ALL {
            let page = Page::new(kind);
            let drawer = parts(Rect::new(0.0, 52.0, 1240.0, 580.0)).drawer.inset_xy(18.0, 14.0);
            assert!(page.touch.len() <= COLUMNS && page.rest.len() <= 6, "{kind:?}: {} columns", page.rest.len());
            assert!(control::cell(drawer, 6, 0, ROWS - 1).bottom() <= drawer.bottom());
            let mut there: Vec<usize> = page.rest.into_iter().flat_map(|s| s.1).chain(page.touch).chain(elsewhere(kind)).collect();
            there.sort_unstable();
            // The pattern's and the rig's are on their own pages.
            let others = |i: &usize| !of_block(&GROOVE, *i) && !of_block(&RIG, *i) && boxed(*i).is_none();
            let wanted: Vec<usize> = exposed(kind).iter().copied().filter(others).collect();
            assert_eq!(there, wanted, "{kind:?}");
        }
    }
}
