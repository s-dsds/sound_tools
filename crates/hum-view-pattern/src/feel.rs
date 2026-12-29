//! The box for notes as somebody would play them: a feel, chords spread out, a phrase that swells. It works on the marked
//! block, or on the whole pattern.

use crate::block_edit::span;
use crate::popup::Popup;
use crate::PatternView;
use hum_ops::hand::{self, How, FEELS};
use hum_screen::input::{Key, KeyEvent, MouseEvent, MouseKind};
use hum_screen::widgets::{panel, Focus, NumberField, Reply, Tabs};
use hum_screen::{Align, Color, Screen};
use hum_ui::Ctx;

const DIRECTIONS: [&str; 3] = ["up", "down", "alternate"];
/// Columns for what stands before a value.
const LABELS: i32 = 14;

/// What was chosen last, kept while the view lives.
#[derive(Clone, Debug)]
pub struct Chosen {
    template: usize,
    direction: usize,
    /// Of all three kinds, in the order of [`FIELDS`].
    values: Vec<f64>,
}

impl Default for Chosen {
    fn default() -> Self {
        Self { template: 1, direction: 0, values: FIELDS.iter().map(|field| field.usual).collect() }
    }
}

struct Number {
    label: &'static str,
    says: &'static str,
    unit: &'static str,
    low: f64,
    high: f64,
    usual: f64,
    step: f64,
}

const fn number(label: &'static str, says: &'static str, unit: &'static str, ends: (f64, f64), usual: f64, step: f64) -> Number {
    Number { label, says, unit, low: ends.0, high: ends.1, usual, step }
}

const FIELDS: [Number; 10] = [
    number("Push", "all of it later, below 0 earlier", "ms", (-30.0, 40.0), 0.0, 1.0),
    number("Loose", "each note by itself", "ms", (0.0, 12.0), 2.5, 0.5),
    number("Drift", "all together, slowly to and fro", "ms", (0.0, 10.0), 3.0, 0.5),
    number("Depth", "how much of the feel's timing", "%", (0.0, 100.0), 100.0, 5.0),
    number("Accents", "how much of its force; 0 leaves volumes", "%", (0.0, 100.0), 60.0, 5.0),
    number("Chance", "another number, other chances", "", (1.0, 999.0), 1.0, 1.0),
    number("Time", "from the first to the last note", "ms", (0.0, 60.0), 12.0, 1.0),
    number("Chance", "another number, other chances", "", (1.0, 999.0), 1.0, 1.0),
    number("Ends", "volume at the first and last row", "%", (0.0, 200.0), 75.0, 5.0),
    number("Middle", "volume half way", "%", (0.0, 200.0), 110.0, 5.0),
];

/// The fields of each kind; feel and spread have a list to choose from above them.
const KINDS: [std::ops::Range<usize>; 3] = [0..6, 6..8, 8..10];

/// Which of the three.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Feel,
    Spread,
    Phrase,
}

pub struct FeelBox {
    kinds: Tabs,
    choice: Tabs,
    fields: Vec<NumberField>,
    focus: Focus,
}

impl FeelBox {
    fn new(kind: usize, chosen: &Chosen) -> Self {
        let mut kinds = Tabs::new(["Feel", "Spread chords", "Phrase"]);
        kinds.select(kind);
        let mut choice = if kind == 0 { Tabs::new(FEELS) } else { Tabs::new(["Lowest first", "Highest first", "In turn"]) };
        choice.select(if kind == 0 { chosen.template } else { chosen.direction });
        let field = |i: usize| {
            let Number { low, high, step, unit, .. } = FIELDS[i];
            NumberField::new(chosen.values[i], low, high).with_step(step).with_decimals(usize::from(step < 1.0)).with_unit(unit)
        };
        let fields: Vec<_> = KINDS[kind].clone().map(field).collect();
        let focus = Focus::new(fields.len() + usize::from(kind < 2));
        Self { kinds, choice, fields, focus }
    }

    fn kind(&self) -> usize {
        self.kinds.selected()
    }

    fn has_choice(&self) -> bool {
        self.kind() < 2
    }

    /// The number that has the keys.
    fn at(&self) -> Option<usize> {
        self.focus.at().checked_sub(usize::from(self.has_choice()))
    }

    fn keep(&mut self, chosen: &mut Chosen) {
        for (i, field) in KINDS[self.kind()].clone().zip(&mut self.fields) {
            field.commit();
            chosen.values[i] = field.value();
        }
        match self.kind() {
            0 => chosen.template = self.choice.selected(),
            1 => chosen.direction = self.choice.selected(),
            _ => {}
        }
    }
}

impl PatternView {
    pub(crate) fn open_feel(&mut self, kind: Kind) {
        self.popup = Some(Popup::Feel(FeelBox::new(kind as usize, &self.feel)));
    }

    fn turn_feel(&mut self, open: &mut FeelBox, by: isize) {
        open.keep(&mut self.feel);
        *open = FeelBox::new((open.kind() as isize + by).rem_euclid(3) as usize, &self.feel);
    }

    pub(crate) fn feel_key(&mut self, ctx: &mut Ctx, mut open: FeelBox, event: &KeyEvent) {
        let (at, typing) = (open.at(), open.at().is_some_and(|at| open.fields[at].is_editing()));
        match event.key {
            Key::Esc if !typing => return,
            Key::Enter if event.down && !event.repeat => {
                open.keep(&mut self.feel);
                if self.play_by_hand(ctx, open.kind()) {
                    return;
                }
            }
            Key::Tab if event.down => self.turn_feel(&mut open, if event.mods.shift { -1 } else { 1 }),
            Key::Up | Key::Down if event.down => {
                if let Some(at) = at {
                    open.fields[at].commit();
                }
                if event.key == Key::Up { open.focus.previous() } else { open.focus.next() }
            }
            _ => match at {
                None => _ = open.choice.key(event),
                Some(at) => {
                    // Up and Down go to another line here, so Left and Right change the value.
                    let turned = match event.key {
                        Key::Left if !typing => KeyEvent { key: Key::Down, ..event.clone() },
                        Key::Right if !typing => KeyEvent { key: Key::Up, ..event.clone() },
                        _ => event.clone(),
                    };
                    open.fields[at].key(&turned, &mut self.text);
                }
            },
        }
        self.popup = Some(Popup::Feel(open));
    }

    pub(crate) fn feel_mouse(&mut self, _ctx: &mut Ctx, mut open: FeelBox, event: &MouseEvent) {
        let was = open.kind();
        let mut used = false;
        if let Reply::Changed(kind) = open.kinds.mouse(event) {
            open.kinds.select(was);
            self.turn_feel(&mut open, kind as isize - was as isize);
            used = true;
        }
        if open.has_choice() && !open.choice.mouse(event).is_ignored() {
            open.focus.set(0);
            used = true;
        }
        let first = usize::from(open.has_choice());
        for i in 0..open.fields.len() {
            if !open.fields[i].mouse(event).is_ignored() {
                open.focus.set(first + i);
                used = true;
            }
        }
        if used || !matches!(event.kind, MouseKind::Down(_)) {
            self.popup = Some(Popup::Feel(open));
        }
    }

    /// Does it, as one step. False if it could not be done.
    fn play_by_hand(&mut self, ctx: &mut Ctx, kind: usize) -> bool {
        let Some((song, id)) = self.open(ctx) else { return true };
        let Some(pattern) = song.pattern(id) else { return true };
        let (places, rows) = match self.mark {
            Some(block) => {
                let (places, rows) = span(pattern, block);
                (places, rows.start as u32..rows.end as u32)
            }
            None => (pattern.places(), 0..pattern.rows),
        };
        let v = &self.feel.values;
        let how = match kind {
            0 => How::Feel { name: FEELS[self.feel.template], push: v[0], loose: v[1], drift: v[2], depth: v[3], accent: v[4], seed: v[5] },
            1 => How::Spread { ms: v[6], direction: DIRECTIONS[self.feel.direction], seed: v[7] },
            _ => How::Phrase { ends: v[8], middle: v[9] },
        };
        let label = ["Feel", "Spread chords", "Phrase"][kind];
        match hand::play(&song, id, &places, rows, &how) {
            Ok((new, said)) => {
                if self.change(ctx, label, |pattern| Ok(*pattern = new)).is_some() {
                    let mut letters = said.chars();
                    ctx.say(letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect()));
                }
                true
            }
            Err(why) => {
                ctx.say(why);
                false
            }
        }
    }

    pub(crate) fn draw_feel(&mut self, ctx: &mut Ctx, screen: &mut Screen) {
        let (theme, where_to) = (ctx.theme, if self.mark.is_some() { "In the marked block" } else { "In the whole pattern: nothing is marked" });
        let Some(Popup::Feel(open)) = &mut self.popup else { return };
        screen.fill_rect(screen.area(), Color::BLACK.alpha(120));
        let cells = screen.cells().centered(92, 17);
        let inside = panel(screen, theme, cells, "Played by hand", true).inset_xy(2, 1);
        open.kinds.draw(screen, theme, inside.line(0), false);
        screen.print_in(inside.line(2), Align::Left, where_to, theme.dim, theme.panel);
        let mut row = 4;
        let label = |screen: &mut Screen, row: i32, text: &str, on: bool| {
            let line = inside.line(row);
            screen.print(line.col, line.row, text, if on { theme.accent } else { theme.dim }, theme.panel);
            line.split_left(LABELS).1
        };
        if open.kind() < 2 {
            let on = open.focus.is(0);
            let name = if open.kind() == 0 { "Of" } else { "Begins" };
            let line = label(screen, row, name, on);
            open.choice.draw(screen, theme, line, on);
            row += 1;
        }
        let first = row;
        for (i, field) in KINDS[open.kind()].clone().zip(&mut open.fields) {
            let on = open.focus.is((row - 4) as usize);
            let line = label(screen, row, FIELDS[i].label, on);
            let (value, says) = line.split_left(12);
            field.draw(screen, theme, value, on);
            screen.print(says.col + 1, says.row, FIELDS[i].says, theme.dim, theme.panel);
            row += 1;
        }
        debug_assert!(row - first <= 6);
        let hint = "Enter does it   Up, Down: line   Left, Right, digits: value   Tab: kind   Esc";
        screen.print_in(inside.line(12), Align::Left, hint, theme.dim, theme.panel);
    }
}
