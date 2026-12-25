//! The instrument, across the whole window: neck, strings, fingers, the striking hand, the palm,
//! and the pedal. All of it can be taken hold of.
//!
//! The nut is on the left and the low string at the bottom, as on a guitar lying in front of you
//! and as in tablature.

mod art;
mod hand;
mod offbeat;
mod pedal;
mod roots;
mod strings;
mod upright;
mod wacka;

use super::Editor;
use crate::looks::Look;
use art::Art;
use dsp_kit::spec::note_name;
use plugin_kit::Edit;
use string_engine::kind::MAX_STRINGS;
use string_engine::params::{hand as right, pickup, play, wah, HAND, PICKUP, PLAY, WAH};
use string_engine::{Kind, Telemetry};
use ui_kit::{Align, Color, MouseCursor, Painter, Pos, Rect, Text, Ui};

const PLACE: usize = HAND.at(right::PLACE);
const HARD: usize = HAND.at(right::HARD);
const MUTE: usize = HAND.at(right::MUTE);
const STYLE: usize = PLAY.at(play::STYLE);
const PEDAL: usize = WAH.at(wah::PEDAL);
/// How far the pointer goes up for all of Attack, and for all of the pedal.
const ATTACK_PX: f32 = 130.0;
const PEDAL_PX: f32 = 110.0;
/// How long the hand moves after a stroke, in seconds.
const STROKE: f64 = 0.22;

/// What the pointer holds on the stage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Drag {
    /// The hand, taken this far beside where it plays, at this Attack.
    Hand { off: f32, hard: f64 },
    Palm,
    /// The pedal, taken at this position.
    Pedal { at: f64 },
    Strings,
}

/// Where strings and frets are on the stage.
#[derive(Clone, Copy, Debug)]
pub(super) struct Board {
    pub stage: Rect,
    pub nut: f32,
    pub bridge: f32,
    /// The middle of the strings.
    pub mid: f32,
    /// From the middle to the outer strings, at the nut and at the bridge.
    nut_half: f32,
    bridge_half: f32,
    pub count: usize,
    pub frets: u8,
    /// There are frets; without them a finger is where the note is, not behind it.
    fretted: bool,
}

impl Board {
    pub fn new(kind: Kind, stage: Rect) -> Self {
        let (nut, bridge, nut_half, bridge_half) = match kind {
            Kind::Upright => (74.0, 985.0, 25.0, 40.0),
            Kind::Offbeat => (62.0, 960.0, 32.5, 41.0),
            Kind::Wacka => (54.0, 884.0, 32.5, 41.0),
            Kind::Roots => (60.0, 1010.0, 27.0, 39.0),
        };
        Self {
            stage,
            nut: stage.x + nut,
            bridge: stage.x + bridge,
            mid: stage.y + 0.5 * stage.h,
            nut_half,
            bridge_half,
            count: kind.tuning().len(),
            frets: kind.frets(),
            fretted: kind != Kind::Upright,
        }
    }

    /// Where a string is stopped at `fret`.
    pub fn x(&self, fret: f32) -> f32 {
        self.nut + (self.bridge - self.nut) * (1.0 - (-fret / 12.0).exp2())
    }

    /// Where the finger for `fret` is put: behind the fret, or beside the nut for an open string.
    pub fn dot(&self, fret: f32) -> f32 {
        if fret < 0.05 {
            self.nut - 11.0
        } else if self.fretted {
            // Never far back in the wide first frets.
            self.x(fret) - (0.5 * (self.x(fret) - self.x((fret - 1.0).max(0.0)))).min(24.0)
        } else {
            self.x(fret)
        }
    }

    /// From the middle to the outer strings at `x`.
    pub fn half(&self, x: f32) -> f32 {
        self.nut_half + (self.bridge_half - self.nut_half) * (x - self.nut) / (self.bridge - self.nut)
    }

    /// The height of string `i`, counted from the lowest, at `x`.
    pub fn y(&self, i: usize, x: f32) -> f32 {
        self.mid + self.half(x) * (1.0 - 2.0 * i as f32 / (self.count - 1) as f32)
    }

    /// Between two strings.
    pub fn spacing(&self, x: f32) -> f32 {
        2.0 * self.half(x) / (self.count - 1) as f32
    }

    /// The string and the fret at `at`, if that is on the strings.
    pub fn spot(&self, at: Pos) -> Option<(usize, u8)> {
        let (x, reach) = (at.x, 0.5 * self.spacing(at.x) + 4.0);
        if x < self.nut - 40.0 || x > self.bridge + 4.0 || (at.y - self.mid).abs() > self.half(x) + reach {
            return None;
        }
        let from_low = (self.mid + self.half(x) - at.y) / self.spacing(x);
        let string = (from_low.round().max(0.0) as usize).min(self.count - 1);
        let along = ((x - self.nut) / (self.bridge - self.nut)).clamp(0.0, 0.999);
        let fret = -12.0 * (1.0 - along).log2();
        // Over the body it is the open string.
        let whole = if self.fretted { fret.ceil() } else { fret.round() };
        let fret = if x <= self.nut || whole > f32::from(self.frets) { 0 } else { whole as u8 };
        Some((string, fret))
    }

    /// Where the hand is for a Place of 0..=1: from the end of the neck to near the bridge.
    pub fn place(&self, place: f32) -> f32 {
        self.nut + (self.bridge - self.nut) * (0.62 + 0.33 * place)
    }

    fn place_at(&self, x: f32) -> f32 {
        (((x - self.nut) / (self.bridge - self.nut) - 0.62) / 0.33).clamp(0.0, 1.0)
    }

    /// How far the palm or the foam reaches from the bridge for a Mute of 0..=1.
    fn palm(mute: f32) -> f32 {
        if mute <= 0.004 { 0.0 } else { 12.0 + 78.0 * mute }
    }
}

/// How a string swings on screen.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Swing {
    /// 0..=1.
    pub amount: f32,
    pub phase: f32,
    hits: u8,
    /// When it was last struck, and where between nut and bridge.
    pub since: f64,
    pub place: f32,
}

pub(super) struct Stage {
    kind: Kind,
    look: &'static Look,
    pub board: Board,
    art: Art,
    pub swings: [Swing; MAX_STRINGS],
    strokes: u8,
    stroke: f64,
    up: bool,
    /// Which string the fingers were at last.
    aim: usize,
    time: f64,
    /// Goes up with every frame in which strings move.
    tick: u32,
    pub drag: Option<Drag>,
    grip: hand::Grip,
}

impl Stage {
    pub fn new(kind: Kind, look: &'static Look, area: Rect) -> Self {
        let board = Board::new(kind, area);
        let mut art = Art::new(Pos::new(area.x, board.mid));
        match kind {
            Kind::Upright => upright::draw(&mut art, look),
            Kind::Offbeat => offbeat::draw(&mut art, &board),
            Kind::Wacka => wacka::draw(&mut art, &board),
            Kind::Roots => roots::draw(&mut art, &board),
        }
        Self {
            kind,
            look,
            board,
            art,
            swings: [Swing::default(); MAX_STRINGS],
            strokes: 0,
            stroke: f64::NEG_INFINITY,
            up: false,
            aim: 2,
            time: 0.0,
            tick: 0,
            drag: None,
            grip: hand::Grip::default(),
        }
    }

    /// Takes in what the engine reports; None while it is silent.
    pub fn follow(&mut self, tel: Option<&Telemetry>, time: f64, dt: f32) {
        self.time = time;
        for (i, swing) in self.swings.iter_mut().enumerate() {
            let level = tel.map_or(0.0, |t| t.strings[i].level).clamp(0.0, 1.0);
            if let Some(view) = tel.map(|t| t.strings[i]) {
                if view.hits != swing.hits {
                    swing.hits = view.hits;
                    swing.since = time;
                    swing.place = tel.map_or(0.7, |t| t.place).clamp(0.05, 0.98);
                    if i < self.board.count {
                        self.aim = i;
                    }
                }
            }
            // Never a jump down, so that a string cut off is seen to come to rest.
            let level = if level.is_finite() { level.powf(0.6) } else { 0.0 };
            swing.amount = level.max(swing.amount * (-14.0 * dt).exp());
            if swing.amount < 0.03 {
                swing.amount = 0.0;
            } else {
                swing.phase = (swing.phase + dt * (15.0 + 3.7 * i as f32)) % std::f32::consts::TAU;
            }
        }
        if let Some(tel) = tel.filter(|t| t.strokes != self.strokes) {
            self.strokes = tel.strokes;
            self.up = tel.up;
            self.stroke = time;
        }
        if self.is_moving() {
            self.tick = self.tick.wrapping_add(1);
        }
    }

    /// Something still moves although nothing new is heard.
    pub fn is_moving(&self) -> bool {
        self.swings.iter().any(|s| s.amount > 0.0) || self.time - self.stroke < STROKE
    }

    /// How far the last stroke has come, 0..=1, if it is not over.
    fn stroke_now(&self) -> Option<f32> {
        let gone = (self.time - self.stroke) / STROKE;
        (0.0..1.0).contains(&gone).then_some(gone as f32)
    }
}

impl Editor {
    pub(super) fn stage(&mut self, ui: &mut Ui, area: Rect) {
        let tel = self.playing.then_some(self.tel);
        let style = tel.map_or(self.core.params.get(STYLE) as usize, |t| usize::from(t.style));
        self.stage.grip = self.kind.styles().get(style).map_or_else(Default::default, |s| hand::Grip::of(s.key, self.position(HARD)));
        self.play_stage(ui, area);
        let s = &self.stage;
        let (place, hard, mute) = (self.position(PLACE), self.position(HARD), self.position(MUTE));
        let hover = ui.hovers(area).then_some(ui.input.mouse);
        let lit = self.lit_pickups();
        let pedal = (self.kind == Kind::Wacka).then(|| {
            // Under the mouse it goes where the mouse says, whatever else moves the foot.
            let held = matches!(s.drag, Some(Drag::Pedal { .. }));
            let at = tel.filter(|_| !held).map_or(self.position(PEDAL), |t| t.wah);
            // In steps, or it would be drawn anew for movements nobody can see.
            pedal::View { at: (at.clamp(0.0, 1.0) * 80.0).round() / 80.0, on: self.is_on(WAH.at(wah::ON)), held }
        });
        let spot = hover.filter(|_| s.drag.is_none()).and_then(|at| self.target(at)).filter(|t| *t == Drag::Strings);
        // Hundreds of shapes that only change with the pickup, the foam and the lamp of the pedal.
        let foam = if self.kind == Kind::Roots { (mute * 200.0).round() } else { 0.0 };
        let tag = lit.iter().chain(pedal.as_ref().map(|p| &p.on)).fold(foam as u64, |all, on| all * 2 + u64::from(*on));
        ui.p.still("instrument", area, tag, |p| {
            s.art.paint(p);
            match s.kind {
                Kind::Offbeat => offbeat::pickups(p, &s.board, lit),
                Kind::Wacka => wacka::pickups(p, &s.board, lit),
                Kind::Roots => roots::pickups(p, &s.board, lit),
                Kind::Upright => {}
            }
            if s.kind == Kind::Roots {
                s.foam(p, foam / 200.0);
            }
            s.string_shadows(p);
            if let Some(view) = &pedal {
                pedal::base(p, &s.board, s.look, view.on);
            }
        });
        ui.p.clipped(area, |p| {
            s.strings(p, tel.as_ref(), self.look);
            if let (Some(at), Some(_)) = (hover, spot) {
                s.ghost(p, at, self.look);
            }
            s.palm(p, mute);
            s.hand(p, place, hard);
            if let Some(view) = pedal {
                pedal::draw(p, &s.board, s.look, view);
            }
        });
        self.stage_labels(ui, area);
    }

    /// Which pickups listen: neck, middle, bridge.
    fn lit_pickups(&self) -> [bool; 3] {
        let select = self.core.params.get(PICKUP.at(pickup::SELECT)) as usize;
        match (self.kind, select) {
            (Kind::Roots, 0) => [false, true, false],
            (Kind::Roots, 1) => [true, false, false],
            (Kind::Roots, 2) => [true, false, true],
            (Kind::Roots, 3) => [false, false, true],
            (Kind::Roots, _) => [true, false, false],
            (_, 0) => [true, false, false],
            (_, 1) => [true, true, false],
            (_, 2) => [false, true, false],
            (_, 3) => [false, true, true],
            _ => [false, false, true],
        }
    }

    /// What there is to take hold of at `at`, the topmost thing.
    fn target(&self, at: Pos) -> Option<Drag> {
        let s = &self.stage;
        if self.kind == Kind::Wacka && pedal::area(&s.board).contains(at) {
            return Some(Drag::Pedal { at: self.core.params.normalized(PEDAL) });
        }
        let (tab, x) = (s.palm_tab(self.position(MUTE)), s.board.place(self.position(PLACE)));
        if tab.contains(at) {
            return Some(Drag::Palm);
        }
        if s.on_hand(x, at) {
            return Some(Drag::Hand { off: at.x - x, hard: self.core.params.normalized(HARD) });
        }
        s.board.spot(at).map(|_| Drag::Strings)
    }

    fn play_stage(&mut self, ui: &mut Ui, area: Rect) {
        let it = ui.interact(Ui::id("stage"), area);
        let at = ui.input.mouse;
        let over = it.hovered.then(|| self.target(at)).flatten();
        if it.pressed {
            self.stage.drag = over;
            match over {
                Some(Drag::Hand { .. }) => {
                    self.begin_gesture();
                    self.grab(PLACE);
                    self.grab(HARD);
                }
                Some(Drag::Palm) => self.grab(MUTE),
                Some(Drag::Pedal { .. }) => self.grab(PEDAL),
                _ => {}
            }
        }
        // What a double click takes back to where the instrument keeps it. A string is plucked
        // again, however quickly.
        let home = match over {
            Some(Drag::Hand { .. }) => &[PLACE, HARD][..],
            Some(Drag::Palm) => &[MUTE],
            Some(Drag::Pedal { .. }) => &[PEDAL],
            _ => &[],
        };
        if it.pressed && it.double && !home.is_empty() {
            for &index in home {
                self.core.param_edit(index, Edit::Value(self.core.params.def(index).default));
            }
            self.stage.drag = None;
        } else if it.held {
            self.drag_stage(it.pressed, it.from_press, at);
        }
        if it.released {
            self.stage.drag = None;
            self.let_go();
            self.end_gesture();
        }
        self.wheel_on_stage(ui, over);
        let cursor = match self.stage.drag.or(over) {
            Some(Drag::Hand { .. }) => MouseCursor::Hand,
            Some(Drag::Palm) => MouseCursor::EwResize,
            Some(Drag::Pedal { .. }) => MouseCursor::NsResize,
            Some(Drag::Strings) => MouseCursor::Hand,
            None => return,
        };
        ui.set_cursor(cursor);
        if it.hovered || it.held {
            self.hint = self.stage_words(self.stage.drag.or(over), at);
        }
    }

    fn drag_stage(&mut self, fresh: bool, from_press: Pos, at: Pos) {
        let set = |index: usize, position: f64| {
            let value = self.core.params.def(index).from_normalized(position.clamp(0.0, 1.0));
            if value != self.core.params.get(index) {
                self.core.param_edit(index, Edit::Value(value));
            }
        };
        let board = self.stage.board;
        match self.stage.drag {
            Some(Drag::Hand { off, hard }) if !fresh => {
                set(PLACE, f64::from(board.place_at(at.x - off)));
                // A little play, so that moving along the strings does not change the attack.
                let up = -from_press.y;
                let up = up.signum() * (up.abs() - 8.0).max(0.0);
                set(HARD, hard + f64::from(up / ATTACK_PX));
            }
            Some(Drag::Palm) if !fresh => set(MUTE, f64::from((board.bridge - at.x - 12.0) / 78.0)),
            Some(Drag::Pedal { at: start }) if !fresh => set(PEDAL, start - f64::from(from_press.y / PEDAL_PX)),
            Some(Drag::Strings) => {
                if let Some((string, fret)) = board.spot(at) {
                    let key = self.kind.tuning()[string] + fret;
                    if key <= self.kind.range().1 {
                        // Harder nearer the bridge would be hidden knowledge: always the same.
                        self.core.press_pointer(key, 0.75);
                    }
                }
            }
            _ => {}
        }
    }

    /// The wheel turns what the pointer is on, up for more; not while something is held, which it
    /// would take out of the hand.
    fn wheel_on_stage(&mut self, ui: &Ui, over: Option<Drag>) {
        if ui.is_dragging() {
            return;
        }
        let index = match over {
            Some(Drag::Hand { .. }) => HARD,
            Some(Drag::Palm) => MUTE,
            Some(Drag::Pedal { .. }) => PEDAL,
            _ => return,
        };
        if ui.input.wheel.y != 0.0 {
            let to = super::knobs::notch(self.core.params.normalized(index), ui.input.wheel.y, 0, ui.input.shift);
            self.core.param_set(index, self.core.params.def(index).from_normalized(to));
        }
    }

    fn stage_words(&self, what: Option<Drag>, at: Pos) -> String {
        match what {
            Some(Drag::Hand { .. }) => format!(
                "The hand  \u{b7}  Along the strings: Place {}  \u{b7}  Up and down: Attack {} ({})  \u{b7}  Double click: back",
                self.value_text(PLACE),
                self.value_text(HARD),
                attack_words(self.position(HARD)),
            ),
            Some(Drag::Palm) => format!(
                "Mute {}  \u{b7}  Drag it in from the bridge: shorter, fatter, drier  \u{b7}  Double click: back",
                self.value_text(MUTE),
            ),
            Some(Drag::Pedal { .. }) => format!(
                "The wah pedal {}  \u{b7}  Drag it. The other motions of the foot start from here.", self.value_text(PEDAL),
            ),
            _ => match self.stage.board.spot(at) {
                Some((string, fret)) => {
                    let key = self.kind.tuning()[string] + fret;
                    let what = match fret {
                        0 => "open string".to_owned(),
                        _ if self.kind == Kind::Upright => format!("{fret} half steps up"),
                        _ => format!("fret {fret}"),
                    };
                    format!("{}  \u{b7}  {what}  \u{b7}  Click to hear it, slide along for legato", note_name(key))
                }
                None => String::new(),
            },
        }
    }

    /// Tags on what is being dragged or can be.
    fn stage_labels(&mut self, ui: &mut Ui, area: Rect) {
        let s = &self.stage;
        let over = if s.drag.is_some() { s.drag } else if ui.hovers(area) { self.target(ui.input.mouse) } else { None };
        let x = s.board.place(self.position(PLACE));
        match over {
            Some(Drag::Hand { .. }) => {
                let text = format!(
                    "Place {}    Attack {}  {}", self.value_text(PLACE), self.value_text(HARD), attack_words(self.position(HARD)),
                );
                tag(&mut ui.p, self.look, Pos::new(x + 16.0, area.y + 17.0), &text, area);
            }
            Some(Drag::Pedal { .. }) => {
                let c = pedal::area(&s.board);
                tag(
                    &mut ui.p, self.look, Pos::new(c.center().x, area.y + 17.0), &format!("Pedal {}", self.value_text(PEDAL)),
                    area,
                );
            }
            _ => {}
        }
    }
}

/// A small sign with text, centred on `at`, kept inside `area`.
fn tag(p: &mut Painter, look: &Look, at: Pos, text: &str, area: Rect) {
    let t = &look.theme;
    let style = Text::new(11.5, t.text).bold().align(Align::Center);
    let w = p.text_width(text, style) + 18.0;
    let x = (at.x - 0.5 * w).clamp(area.x + 6.0, area.right() - w - 6.0);
    let r = Rect::new(x, at.y - 11.0, w, 22.0);
    p.shadow(r, 5.0, 6.0, Color::BLACK.alpha(0.4));
    p.rrect(r, 5.0, t.panel);
    p.rrect_stroke(r, 5.0, 1.0, t.accent);
    p.text_in(r, text, style);
}

/// What strikes the string.
fn attack_words(hard: f32) -> &'static str {
    match hard {
        h if h < 0.18 => "flesh",
        h if h < 0.42 => "fingertip",
        h if h < hand::PICK => "nail",
        _ => "pick",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::looks;

    fn stage(kind: Kind) -> Stage {
        Stage::new(kind, looks::of(kind), Rect::new(0.0, 62.0, 1180.0, 204.0))
    }

    #[test]
    fn a_click_on_a_finger_dot_plays_that_fret() {
        for kind in Kind::ALL {
            let b = stage(kind).board;
            for string in 0..b.count {
                for fret in 0..=b.frets.min(19) {
                    let x = b.dot(f32::from(fret));
                    assert_eq!(b.spot(Pos::new(x, b.y(string, x))), Some((string, fret)), "{kind:?}");
                }
            }
            assert_eq!(b.spot(Pos::new(b.nut, b.stage.y)), None);
            assert_eq!(b.spot(Pos::new(b.bridge - 5.0, b.mid)).map(|s| s.1), Some(0), "over the body: the open string");
        }
    }

    #[test]
    fn the_hand_is_where_it_is_dragged_to() {
        for kind in Kind::ALL {
            let b = stage(kind).board;
            for place in [0.0, 0.3, 1.0] {
                assert!((b.place_at(b.place(place)) - place).abs() < 1e-4);
            }
            assert_eq!((b.place_at(0.0), b.place_at(9999.0)), (0.0, 1.0));
            assert!(b.place(1.0) < b.bridge);
        }
    }

    #[test]
    fn strings_start_with_a_stroke_and_come_to_rest() {
        let mut s = stage(Kind::Roots);
        let mut tel = Telemetry { strokes: 1, ..Telemetry::default() };
        tel.strings[2].hits = 1;
        tel.strings[2].level = 0.5;
        s.follow(Some(&tel), 1.0, 0.033);
        assert!(s.is_moving() && s.aim == 2 && s.swings[2].amount > 0.5 && s.swings[1].amount == 0.0);
        for k in 0..60 {
            s.follow(None, 1.0 + 0.033 * f64::from(k), 0.033);
        }
        assert!(!s.is_moving());
        tel.strings[0].level = f32::NAN;
        s.follow(Some(&tel), 9.0, 0.033);
        assert!(s.swings.iter().all(|s| s.amount.is_finite()));
    }
}
