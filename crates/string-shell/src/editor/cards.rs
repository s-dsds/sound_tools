//! The panels of controls: which there are for each instrument, and how a card is laid out.
//!
//! What is on a card is plain data, so a test can check that everything an instrument has can be
//! reached, and nothing is shown that it does not have.

use super::{Editor, GAP};
use string_engine::params::{
    amp, bass, body, chord, comp, dub, echo, fuzz, hand, master, phaser, pickup, play, room, spring, strings, trem, wah, AMP, BASS, BODY,
    CHORD, COMP, DUB, ECHO, FUZZ, HAND, MASTER, PHASER, PICKUP, PLAY, ROOM, SPRING, STRINGS, TREM, WAH,
};
use string_engine::Kind;
use ui_kit::{Align, MouseCursor, Rect, Text, Ui};

/// Width of the column with the names of the pages.
const TABS_W: f32 = 92.0;

/// One place on a card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Cell {
    Knob(usize, &'static str),
    /// Two parameters for one thing: the first while the switch `by` is on, else the second.
    Either { by: usize, on: usize, off: usize, name: &'static str },
    /// A switch the size of a knob.
    Toggle(usize, &'static str),
    /// How much the compressor takes away.
    Squeeze,
    /// Everything into the echo, while it is held.
    Throw,
    Empty,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Card {
    pub title: &'static str,
    /// The switch that turns all of it on.
    pub power: Option<usize>,
    /// Lists: beside the title, and in a row under it.
    pub list: Option<(usize, &'static str)>,
    pub lists: Vec<(usize, &'static str)>,
    /// The big stepped knob of a dub desk on the left.
    pub desk: bool,
    /// The first row has bigger knobs.
    pub lead: bool,
    pub rows: Vec<Vec<Cell>>,
    /// Share of the width.
    pub width: f32,
}

#[derive(Clone, Debug)]
pub(super) struct Page {
    pub name: [&'static str; 2],
    pub hint: &'static str,
    pub cards: Vec<Card>,
}

use Cell::{Either, Empty, Knob, Squeeze, Throw, Toggle};

fn hand_card() -> Card {
    let k = |offset, name| Knob(HAND.at(offset), name);
    Card {
        title: "RIGHT HAND",
        lead: true,
        rows: vec![
            vec![k(hand::PLACE, "Place"), k(hand::HARD, "Attack"), k(hand::DIG, "Dig"), k(hand::MUTE, "Mute")],
            vec![
                k(hand::LENGTH, "Chop"), k(hand::RELEASE, "Release"), Knob(PLAY.at(play::HUMAN), "Human"),
                Knob(PLAY.at(play::NOISE), "Noises"),
            ],
        ],
        width: 262.0,
        ..Card::default()
    }
}

fn strings_card(kind: Kind) -> Card {
    let k = |offset, name| Knob(STRINGS.at(offset), name);
    let (bright, sustain, growl) = (k(strings::BRIGHT, "Bright"), k(strings::SUSTAIN, "Sustain"), k(strings::ACTION, "Growl"));
    let (sympathy, drift, tune) = (k(strings::SYMPATHY, "Sympathy"), k(strings::DRIFT, "Drift"), Knob(PLAY.at(play::TUNE), "Tune"));
    Card {
        title: "STRINGS",
        list: Some((STRINGS.at(strings::KIND), "")),
        rows: match kind {
            Kind::Roots => vec![
                vec![bright, sustain, growl, sympathy],
                vec![drift, tune, Toggle(STRINGS.at(strings::FRETLESS), "Fretless"), Empty],
            ],
            _ => vec![vec![bright, sustain, growl], vec![sympathy, drift, tune]],
        },
        width: if kind == Kind::Roots { 236.0 } else { 176.0 },
        ..Card::default()
    }
}

/// What listens to the strings.
fn ear_card(kind: Kind) -> Card {
    if kind == Kind::Upright {
        let k = |offset, name| Knob(BODY.at(offset), name);
        return Card {
            title: "BODY",
            rows: vec![
                vec![k(body::SIZE, "Size"), k(body::WOOD, "Wood"), k(body::AIR, "Air")],
                vec![k(body::BLEND, "Blend"), k(body::DISTANCE, "Distance"), Empty],
            ],
            width: 186.0,
            ..Card::default()
        };
    }
    let k = |offset, name| Knob(PICKUP.at(offset), name);
    Card {
        title: "PICKUP",
        list: Some((PICKUP.at(pickup::SELECT), "")),
        rows: vec![vec![k(pickup::TONE, "Tone")], vec![k(pickup::HEIGHT, "Height"), k(pickup::HUM, "Hum")]],
        width: 164.0,
        ..Card::default()
    }
}

fn left_card(kind: Kind) -> Card {
    let k = |offset, name| Knob(PLAY.at(offset), name);
    Card {
        title: "LEFT HAND & TOUCH",
        lists: vec![(PLAY.at(play::LEGATO), "Legato"), (PLAY.at(play::RIGHT_KEYS), "Keys C6+")],
        rows: vec![
            vec![k(play::NECK, "Neck Pos."), k(play::SLIDE, "Slide"), k(play::VIBRATO, "Vibrato"), k(play::VIB_RATE, "Vib. Rate")],
            vec![
                k(play::VELOCITY, "Velocity"), Toggle(PLAY.at(play::TOUCH), "Touch"), Toggle(PLAY.at(play::LATCH), "Latch"),
                Empty,
            ],
        ],
        width: if kind.is_guitar() { 246.0 } else { 268.0 },
        ..Card::default()
    }
}

fn strum_card() -> Card {
    Card {
        title: "STRUM",
        list: Some((CHORD.at(chord::STRINGS), "")),
        lists: vec![(CHORD.at(chord::DIRECTION), "Goes")],
        rows: vec![vec![Knob(CHORD.at(chord::STRUM), "Strum Time")], vec![Knob(CHORD.at(chord::ACCENT), "Accent")]],
        width: 150.0,
        ..Card::default()
    }
}

/// What is turned most on a bass, beside the playing.
fn low_card(kind: Kind) -> Card {
    let weight = Knob(MASTER.at(master::WEIGHT), "Weight");
    let room = Knob(ROOM.at(room::MIX), "Room");
    let (title, rows) = match kind {
        Kind::Roots => (
            "LOW END",
            vec![
                vec![weight, Knob(DUB.at(dub::HIGHPASS), "Big Knob")],
                vec![Knob(DUB.at(dub::LOWPASS), "Low Pass"), Knob(ECHO.at(echo::SEND), "Echo Send")],
            ],
        ),
        _ => (
            "LOW END & ROOM",
            vec![vec![weight, room], vec![Knob(MASTER.at(master::WIDTH), "Width"), Knob(ROOM.at(room::SIZE), "Size")]],
        ),
    };
    Card { title, rows, width: 150.0, ..Card::default() }
}

fn comp_card() -> Card {
    let k = |offset, name| Knob(COMP.at(offset), name);
    Card {
        title: "COMPRESSOR",
        power: Some(COMP.at(comp::ON)),
        rows: vec![vec![k(comp::AMOUNT, "Squeeze"), k(comp::SPEED, "Speed")], vec![k(comp::LEVEL, "Level"), Squeeze]],
        width: 132.0,
        ..Card::default()
    }
}

fn wah_card() -> Card {
    let k = |offset, name| Knob(WAH.at(offset), name);
    Card {
        title: "WAH",
        power: Some(WAH.at(wah::ON)),
        list: Some((WAH.at(wah::MODEL), "")),
        lists: vec![(WAH.at(wah::MOTION), "Foot"), (WAH.at(wah::RATE), "Rate")],
        rows: vec![
            vec![k(wah::PEDAL, "Pedal"), k(wah::RESO, "Quack"), k(wah::DEPTH, "Depth"), k(wah::FOOT, "Foot Spd")],
            vec![k(wah::HEEL, "Heel"), k(wah::TOE, "Toe"), k(wah::MIX, "Mix"), Toggle(WAH.at(wah::AFTER_FUZZ), "After Fuzz")],
        ],
        width: 226.0,
        ..Card::default()
    }
}

fn fuzz_card() -> Card {
    let k = |offset, name| Knob(FUZZ.at(offset), name);
    Card {
        title: "FUZZ",
        power: Some(FUZZ.at(fuzz::ON)),
        rows: vec![vec![k(fuzz::GAIN, "Fuzz"), k(fuzz::TONE, "Tone")], vec![k(fuzz::STARVE, "Starve"), k(fuzz::LEVEL, "Level")]],
        width: 118.0,
        ..Card::default()
    }
}

fn phaser_card() -> Card {
    let k = |offset, name| Knob(PHASER.at(offset), name);
    Card {
        title: "PHASER",
        power: Some(PHASER.at(phaser::ON)),
        rows: vec![
            vec![k(phaser::RATE, "Rate"), k(phaser::DEPTH, "Depth")],
            vec![k(phaser::FEEDBACK, "Feedback"), k(phaser::MIX, "Mix")],
        ],
        width: 118.0,
        ..Card::default()
    }
}

fn amp_card() -> Card {
    let k = |offset, name| Knob(AMP.at(offset), name);
    Card {
        title: "AMP",
        power: Some(AMP.at(amp::ON)),
        list: Some((AMP.at(amp::MODEL), "")),
        lists: vec![(AMP.at(amp::CAB), "Cabinet")],
        rows: vec![
            vec![k(amp::DRIVE, "Drive"), k(amp::BASS, "Bass"), k(amp::MID, "Mid"), k(amp::TREBLE, "Treble")],
            vec![k(amp::SAG, "Sag"), k(amp::MIC, "Mic"), k(amp::DIRECT, "Direct"), k(amp::LEVEL, "Level")],
        ],
        width: 226.0,
        ..Card::default()
    }
}

fn tremolo_card() -> Card {
    let k = |offset, name| Knob(TREM.at(offset), name);
    let speed = Either { by: TREM.at(trem::SYNC), on: TREM.at(trem::RATE), off: TREM.at(trem::HZ), name: "Speed" };
    Card {
        title: "TREMOLO",
        power: Some(TREM.at(trem::ON)),
        rows: vec![vec![speed, Toggle(TREM.at(trem::SYNC), "Sync")], vec![k(trem::DEPTH, "Depth"), k(trem::SHAPE, "Shape")]],
        width: 118.0,
        ..Card::default()
    }
}

fn echo_card() -> Card {
    let k = |offset, name| Knob(ECHO.at(offset), name);
    let time = Either { by: ECHO.at(echo::SYNC), on: ECHO.at(echo::TIME), off: ECHO.at(echo::MS), name: "Time" };
    Card {
        title: "TAPE ECHO",
        power: Some(ECHO.at(echo::ON)),
        rows: vec![
            vec![
                time, Toggle(ECHO.at(echo::SYNC), "Sync"), k(echo::FEEDBACK, "Feedback"), k(echo::TONE, "Tone"),
                k(echo::WEAR, "Wear"),
            ],
            vec![k(echo::SEND, "Send"), Throw, k(echo::DUCK, "Duck"), k(echo::WIDTH, "Width")],
        ],
        width: 306.0,
        ..Card::default()
    }
}

fn spring_card() -> Card {
    let k = |offset, name| Knob(SPRING.at(offset), name);
    Card {
        title: "SPRING TANK",
        power: Some(SPRING.at(spring::ON)),
        rows: vec![vec![k(spring::DECAY, "Decay"), k(spring::DRIP, "Drip")], vec![k(spring::TONE, "Tone"), k(spring::MIX, "Mix")]],
        width: 138.0,
        ..Card::default()
    }
}

fn desk_card() -> Card {
    Card {
        title: "DUB DESK",
        desk: true,
        rows: vec![vec![Knob(DUB.at(dub::LOWPASS), "Low Pass")], vec![Toggle(DUB.at(dub::SENDS_ONLY), "Echoes Only")]],
        width: 262.0,
        ..Card::default()
    }
}

fn out_card(kind: Kind) -> Card {
    let (room, size) = (Knob(ROOM.at(room::MIX), "Room"), Knob(ROOM.at(room::SIZE), "Size"));
    let (width, clip) = (Knob(MASTER.at(master::WIDTH), "Width"), Knob(MASTER.at(master::CLIP), "Clip"));
    let rows = if kind.is_guitar() { vec![vec![room, size], vec![width, clip]] } else { vec![
        vec![room, size, width], vec![Knob(MASTER.at(master::WEIGHT), "Weight"), clip, Empty],
    ] };
    Card { title: "ROOM & OUTPUT", rows, width: if kind.is_guitar() { 144.0 } else { 186.0 }, ..Card::default() }
}

/// The pages of an instrument.
pub(super) fn pages(kind: Kind) -> Vec<Page> {
    let last = if kind.is_guitar() { strum_card() } else { low_card(kind) };
    let playing = Page {
        name: ["Playing", ""], hint: "How it is played: the hands, the strings, and what listens to them.",
        cards: vec![hand_card(), strings_card(kind), ear_card(kind), left_card(kind), last],
    };
    let desk = |cards| Page {
        name: ["Dub", "desk"], hint: "The tape echo, the springs, the big filter knob, the room and the output.", cards,
    };
    match kind {
        Kind::Upright => vec![
            playing,
            Page {
                name: ["Amp", "& space"],
                hint: "Compressor, amp, tape echo, filters, room and output.",
                cards: vec![comp_card(), amp_card(), echo_card(), desk_card(), out_card(kind)],
            },
        ],
        Kind::Offbeat => vec![
            playing,
            Page {
                name: ["Amp", "& pedals"], hint: "Compressor, phaser, amp and tremolo.",
                cards: vec![comp_card(), phaser_card(), amp_card(), tremolo_card()],
            },
            desk(vec![echo_card(), spring_card(), desk_card(), out_card(kind)]),
        ],
        Kind::Wacka | Kind::Roots => vec![
            playing,
            Page {
                name: ["Amp", "& pedals"],
                hint: "Compressor, wah, fuzz, phaser, amp and tremolo.",
                cards: vec![comp_card(), wah_card(), fuzz_card(), phaser_card(), amp_card(), tremolo_card()],
            },
            desk(vec![echo_card(), spring_card(), desk_card(), out_card(kind)]),
        ],
    }
}

impl Card {
    /// Every parameter with a control on this card.
    #[cfg(test)]
    pub fn params(&self) -> Vec<usize> {
        let mut all: Vec<usize> = self.power.into_iter().chain(self.list.map(|l| l.0)).chain(self.lists.iter().map(|l| l.0)).collect();
        if self.desk {
            all.push(DUB.at(dub::HIGHPASS));
        }
        for cell in self.rows.iter().flatten() {
            match *cell {
                Knob(i, _) | Toggle(i, _) => all.push(i),
                Either { on, off, .. } => all.extend([on, off]),
                Throw => all.push(ECHO.at(echo::THROW)),
                Squeeze | Empty => {}
            }
        }
        all
    }
}

/// Where the cards of a page are.
pub(super) fn card_rects(area: Rect, cards: &[Card]) -> Vec<Rect> {
    let mut rest = area;
    rest.take_left(TABS_W + GAP);
    let room = rest.w - GAP * (cards.len().max(1) - 1) as f32;
    let all: f32 = cards.iter().map(|c| c.width).sum();
    cards
        .iter()
        .map(|card| {
            let rect = rest.take_left(room * card.width / all);
            rest.take_left(GAP);
            rect
        })
        .collect()
}

/// Where things are on a card.
pub(super) struct Layout {
    title: Rect,
    lists: Rect,
    pub desk: Rect,
    pub rows: Vec<Rect>,
}

pub(super) fn layout(rect: Rect, card: &Card) -> Layout {
    let mut inner = rect.inset_xy(8.0, 6.0);
    let title = inner.take_top(20.0);
    let desk = if card.desk { inner.take_left(158.0) } else { Rect::default() };
    let mut lists = Rect::default();
    if !card.lists.is_empty() {
        inner.take_top(3.0);
        lists = inner.take_top(20.0);
    }
    inner.take_top(4.0);
    let n = card.rows.len();
    let rows = if card.lead && n == 2 {
        let first = inner.take_top(inner.h * 0.58);
        vec![first, inner]
    } else {
        (0..n).map(|i| inner.row(i, n, 2.0)).collect()
    };
    Layout { title, lists, desk, rows }
}

impl Editor {
    pub(super) fn panels(&mut self, ui: &mut Ui, area: Rect) {
        // Out of `self` while its cards are drawn.
        let pages = std::mem::take(&mut self.pages);
        self.page_tabs(ui, Rect::new(area.x, area.y, TABS_W, area.h), &pages);
        if let Some(page) = pages.get(self.page) {
            for (card, rect) in page.cards.iter().zip(card_rects(area, &page.cards)) {
                self.card(ui, rect, card);
            }
        }
        self.pages = pages;
    }

    fn page_tabs(&mut self, ui: &mut Ui, area: Rect, pages: &[Page]) {
        let t = ui.theme;
        ui.p.rrect(area, t.radius + 2.0, t.well);
        for (i, page) in pages.iter().enumerate() {
            let rect = area.inset(3.0).row(i, pages.len(), 3.0);
            let on = self.page == i;
            let it = ui.interact(Ui::id_n(Ui::id("page"), i), rect);
            if on || it.hovered {
                ui.p.rrect(rect, t.radius, if on { t.accent } else { t.control });
            }
            let color = if on { self.look.ink } else if it.hovered { t.text } else { t.text_dim };
            let style = Text { bold: on, ..Text::new(12.5, color) }.align(Align::Center);
            let c = rect.center();
            if page.name[1].is_empty() {
                ui.p.text(c, page.name[0], style);
            } else {
                ui.p.text(ui_kit::Pos::new(c.x, c.y - 8.0), page.name[0], style);
                ui.p.text(ui_kit::Pos::new(c.x, c.y + 8.0), page.name[1], style);
            }
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                self.page = i;
            }
            self.hover(ui, rect, page.hint);
        }
    }

    fn card(&mut self, ui: &mut Ui, rect: Rect, card: &Card) {
        let t = ui.theme;
        ui.panel(rect);
        let at = layout(rect, card);
        let mut title = at.title;
        let mut live = true;
        if let Some(power) = card.power {
            live = self.power(ui, power, title.take_left(18.0));
            title.take_left(5.0);
        }
        let style = Text::new(11.0, if live { t.text } else { t.text_faint }).bold();
        let w = ui.p.text_width(card.title, style);
        ui.p.text_in(title.take_left(w + 2.0), card.title, style);
        if let Some((index, what)) = card.list {
            title.take_left(8.0);
            self.choice(ui, index, title, what, live && self.counts(index));
        }
        for (i, (index, what)) in card.lists.iter().enumerate() {
            self.choice(ui, *index, at.lists.column(i, card.lists.len(), 5.0), what, live && self.counts(*index));
        }
        if card.desk {
            self.big_knob(ui, at.desk);
        }
        for (row, cells) in at.rows.iter().zip(&card.rows) {
            let shares = |c: &Cell| if *c == Throw { 2.0 } else { 1.0 };
            let all: f32 = cells.iter().map(shares).sum();
            let mut rest = *row;
            for cell in cells {
                let place = rest.take_left(row.w * shares(cell) / all);
                self.cell(ui, place, *cell, live);
            }
        }
    }

    fn cell(&mut self, ui: &mut Ui, rect: Rect, cell: Cell, live: bool) {
        match cell {
            Knob(index, name) => self.knob(ui, index, rect, name, live && self.counts(index)),
            Either { by, on, off, name } => self.knob(ui, if self.is_on(by) { on } else { off }, rect, name, live),
            Toggle(index, name) => self.toggle_cell(ui, index, rect, name, live),
            Squeeze => self.squeeze(ui, rect, live),
            Throw => self.throw(ui, rect, live),
            Empty => {}
        }
    }

    /// Whether parameter `index` matters as things are set. Its unit is on.
    pub(super) fn counts(&self, index: usize) -> bool {
        let is = |index: usize, value: usize| self.core.params.get(index) as usize == value;
        let echo = || self.is_on(ECHO.at(echo::ON));
        match index {
            i if i == WAH.at(wah::RATE) => is(WAH.at(wah::MOTION), 2),
            i if i == WAH.at(wah::DEPTH) || i == WAH.at(wah::FOOT) => !is(WAH.at(wah::MOTION), 0),
            i if i == CHORD.at(chord::QUALITY) => is(CHORD.at(chord::KEYS), 1),
            i if i == CHORD.at(chord::KEY) || i == CHORD.at(chord::SCALE) => is(CHORD.at(chord::KEYS), 2),
            i if i == PLAY.at(play::SLIDE) => !is(PLAY.at(play::LEGATO), 0),
            i if i == ECHO.at(echo::SEND) => echo(),
            i if i == BASS.at(bass::CHORD) => self.is_on(string_engine::params::GROOVE.at(0)),
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{always_there, areas, HEIGHT, WIDTH};
    use string_engine::params::{exposed, table};

    #[test]
    fn everything_an_instrument_has_can_be_reached_and_nothing_else_is_shown() {
        for kind in Kind::ALL {
            let mut placed: Vec<usize> = pages(kind).iter().flat_map(|p| &p.cards).flat_map(Card::params).chain(always_there(kind)).collect();
            placed.sort_unstable();
            placed.dedup();
            for &i in exposed(kind) {
                assert!(placed.contains(&i), "{kind:?}: {} is nowhere", table(kind)[i].key);
            }
            for i in placed {
                assert!(exposed(kind).contains(&i), "{kind:?} does not have {}", table(kind)[i].key);
            }
        }
    }

    #[test]
    fn a_page_shows_nothing_twice_and_everything_has_room() {
        for kind in Kind::ALL {
            let area = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).panels;
            for page in pages(kind) {
                let mut seen: Vec<usize> = page.cards.iter().flat_map(Card::params).chain(always_there(kind)).collect();
                let all = seen.len();
                seen.sort_unstable();
                seen.dedup();
                assert_eq!(seen.len(), all, "{kind:?} {:?}: two controls with one id", page.name);
                let rects = card_rects(area, &page.cards);
                assert!((rects.last().unwrap().right() - area.right()).abs() < 0.1);
                for (card, rect) in page.cards.iter().zip(rects) {
                    for (row, cells) in layout(rect, card).rows.iter().zip(&card.rows) {
                        assert!(row.h >= 50.0 && row.w / cells.len() as f32 >= 40.0, "{kind:?} {}: {row:?}", card.title);
                    }
                }
            }
        }
    }
}
