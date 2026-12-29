//! The instrument and how it is played: the stage with the strings and what plays them, the twelve styles,
//! and four pictures to shape. What is on none of them is under More.

pub mod cards;
pub mod grip;
mod sketch;
pub mod stage;
pub mod styles;

use super::control::More;
use super::{groove, Ctx, MARGIN};
use cards::Cards;
use stage::Stage;
use string_engine::params::{bass, body, boxed, chord, exposed, hand, master, pickup, play, strings, Block, Values};
use string_engine::params::{BASS, BODY, CHORD, FOOT, GROOVE, HAND, MASTER, PICKUP, PLAY, RIG, STRINGS};
use string_engine::Kind;
use ui_kit::{Rect, Ui};

/// The most controls in a column under More.
const ROWS: usize = 5;

pub(super) struct Parts {
    pub stage: Rect,
    pub styles: Rect,
    /// The four pictures.
    pub cards: [Rect; 4],
    /// The button of the drawer, and the drawer: over the stage.
    more: Rect,
    drawer: Rect,
}

pub(super) fn parts(area: Rect) -> Parts {
    let mut rest = area;
    let stage = rest.take_top(300.0);
    let mut rest = rest.inset_xy(MARGIN, 0.0);
    rest.take_top(12.0);
    let mut styles = rest.take_top(34.0);
    let more = styles.take_right(64.0);
    styles.take_right(10.0);
    rest.take_top(12.0);
    let mut drawer = stage.inset_xy(MARGIN, 0.0);
    drawer.take_top(12.0);
    let cards = std::array::from_fn(|i| rest.column(i, 4, 12.0));
    Parts { stage, styles, cards, more, drawer }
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

/// What is on the stage and in the pictures.
fn drawn(kind: Kind) -> Vec<usize> {
    let mut all: Vec<usize> = [hand::PLACE, hand::HARD, hand::DIG, hand::MUTE, hand::LENGTH, hand::RELEASE].map(|i| HAND.at(i)).into();
    all.extend([play::TOUCH, play::VELOCITY, play::SOFT, play::HARD, play::NECK].map(|i| PLAY.at(i)));
    all.extend([strings::KIND, strings::BRIGHT, strings::SUSTAIN, strings::ACTION].map(|i| STRINGS.at(i)));
    if kind == Kind::Upright {
        all.extend([body::BLEND, body::DISTANCE, body::NEAR, body::SIZE, body::WOOD, body::AIR].map(|i| BODY.at(i)));
    } else {
        all.extend([pickup::SELECT, pickup::TONE, pickup::CABLE, pickup::HEIGHT].map(|i| PICKUP.at(i)));
    }
    if kind.is_guitar() {
        all.extend([chord::STRUM, chord::DIRECTION, chord::ACCENT, chord::STRINGS].map(|i| CHORD.at(i)));
    } else {
        all.push(MASTER.at(master::WEIGHT));
    }
    if kind == Kind::Roots {
        all.push(PLAY.at(play::HAND));
    }
    all
}

fn of_block(block: &Block, index: usize) -> bool {
    (block.first..block.first + block.len()).contains(&index)
}

/// The parameters of a block, under its name.
fn group(kind: Kind, name: &'static str, blocks: &[&Block]) -> (&'static str, Vec<usize>) {
    // Chop Length is out of the picture while a long style is chosen, so it is here as well.
    let there: Vec<usize> = elsewhere(kind).into_iter().chain(drawn(kind)).filter(|i| *i != HAND.at(hand::LENGTH)).collect();
    let mine = |i: &usize| blocks.iter().any(|b| of_block(b, *i)) && !there.contains(i);
    (name, exposed(kind).iter().copied().filter(mine).collect())
}

/// What is under More.
fn rest(kind: Kind) -> Vec<(&'static str, Vec<usize>)> {
    let mut all = Vec::new();
    for (name, blocks) in [
        ("Player", &[&PLAY, &BASS, &CHORD, &HAND][..]), ("Strings", &[&STRINGS, &BODY, &PICKUP]), ("Foot on the wah", &[&FOOT]),
        ("Output", &[&MASTER]),
    ] {
        let (name, indices) = group(kind, name, blocks);
        all.extend(indices.chunks(ROWS).enumerate().map(|(i, part)| (if i == 0 { name } else { "" }, part.to_vec())));
    }
    all
}

/// Whether a column has something to move: that of the foot not on a bass without a wah. The guitars have
/// it always: a wah is what one would put there first.
fn shows(indices: &[usize], ctx: &Ctx) -> bool {
    ctx.kind.is_guitar() || groove::has_wah(ctx) || !indices.iter().any(|i| of_block(&FOOT, *i))
}

/// The values that make a difference to a note on its way to the rig; the others are left at 0, so that
/// turning them asks for no new picture.
fn played(value: impl Fn(usize) -> f32) -> Values {
    let other = |i: usize| boxed(i).is_some() || [&GROOVE, &MASTER, &RIG].iter().any(|b| of_block(b, i));
    std::array::from_fn(|i| if other(i) { 0.0 } else { value(i) })
}

pub struct Page {
    rest: Vec<(&'static str, Vec<usize>)>,
    more: More,
    stage: Stage,
    cards: Cards,
}

impl Page {
    pub fn new(kind: Kind) -> Self {
        Self { rest: rest(kind), more: More::default(), stage: Stage::new(kind), cards: Cards::new(kind) }
    }
}

impl super::Page for Page {
    fn frame(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
        let at = parts(area);
        styles::chips(ui, at.styles, ctx);
        self.more.button(ui, Ui::id("more"), at.more);
        ctx.hover(ui, at.more, "Everything else about the player, the strings and the output.");
        if self.more.open {
            let there = self.rest.iter().filter(|(_, all)| shows(all, ctx));
            let columns: Vec<(&str, &[usize])> = there.map(|(name, all)| (*name, all.as_slice())).collect();
            self.more.frame(ui, ctx, at.drawer, &columns);
        } else {
            self.stage.frame(ui, at.stage, ctx);
        }
        let values = played(|i| ctx.value(i) as f32);
        self.cards.frame(ui, at.cards, ctx, &values);
    }

    fn follow(&mut self, ctx: &Ctx) {
        self.stage.follow(ctx);
        self.cards.follow(ctx);
    }

    fn drop_all(&mut self) {
        self.stage.drop_all();
    }

    fn is_moving(&self) -> bool {
        self.stage.is_moving() || self.cards.is_moving()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::control;

    const AREA: Rect = Rect::new(0.0, 52.0, 1240.0, 580.0);

    #[test]
    fn a_note_goes_as_it_goes_whatever_the_rig_and_the_pattern_do() {
        for kind in Kind::INSTRUMENTS {
            let mut look = string_engine::look::Look::new(kind);
            for patch in string_engine::factory_patches(kind).iter().step_by(9) {
                assert_eq!(look.note(&patch.values), look.note(&played(|i| patch.values[i])), "{kind:?} {}", patch.name);
            }
        }
    }

    #[test]
    fn the_parts_fill_the_page_without_overlapping() {
        let at = parts(AREA);
        assert!(at.stage.bottom() <= at.styles.y && at.styles.right() <= at.more.x);
        assert!(at.cards.iter().all(|c| c.y >= at.styles.bottom() && c.bottom() <= AREA.bottom() && c.w >= 288.0));
        assert!(at.cards.windows(2).all(|two| two[0].right() <= two[1].x) && at.cards[3].right() <= AREA.right() - MARGIN + 0.01);
    }

    #[test]
    fn every_parameter_has_a_place() {
        for kind in Kind::INSTRUMENTS {
            let page = Page::new(kind);
            let drawer = parts(AREA).drawer.inset_xy(18.0, 14.0);
            assert!(page.rest.len() <= 6, "{kind:?}: {} columns", page.rest.len());
            let most = page.rest.iter().map(|column| column.1.len()).max().unwrap_or(0);
            assert!(control::cell(drawer, 6, 0, most - 1).bottom() <= drawer.bottom(), "{kind:?}: {most} rows");
            let mut there: Vec<usize> = page.rest.into_iter().flat_map(|s| s.1).chain(drawn(kind)).chain(elsewhere(kind)).collect();
            there.sort_unstable();
            there.dedup();
            // The pattern's and the rig's are on their own pages.
            let others = |i: &usize| !of_block(&GROOVE, *i) && !of_block(&RIG, *i) && boxed(*i).is_none();
            let wanted: Vec<usize> = exposed(kind).iter().copied().filter(others).collect();
            assert_eq!(there, wanted, "{kind:?}");
        }
    }

    #[test]
    fn the_foot_shows_where_it_has_something_to_move() {
        for kind in Kind::INSTRUMENTS {
            let core = crate::core::Core::with_folder(kind, None);
            let wah = |on: bool| {
                core.edit_rig("", |board| {
                    *board = string_engine::Board::EMPTY;
                    if on {
                        board.put("wah", (0.0, 0.0), &[]).unwrap();
                    }
                });
                let ctx = Ctx::new(core.clone(), crate::looks::of(kind));
                let shown: Vec<_> = rest(kind).into_iter().filter(|(_, all)| shows(all, &ctx)).map(|(name, _)| name).collect();
                assert!(shown.contains(&"Player") && shown.contains(&"Output"));
                shown.contains(&"Foot on the wah")
            };
            assert_eq!((wah(true), wah(false)), (true, kind.is_guitar()), "{kind:?}");
            core.shutdown();
        }
    }
}
