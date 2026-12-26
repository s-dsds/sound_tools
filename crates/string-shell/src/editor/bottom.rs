//! The bar at the bottom, on every page. An effect has only the hint line there. An instrument: listen, the eight patterns and the one that runs, what one
//! key plays, the wheels, the keyboard ([`super::keys`]) and the hint line.

use super::{widgets, Ctx, Editor, Tab};
use crate::params::{BEND, SLOT};
use string_engine::params::{bass, chord, groove, play, BASS, CHORD, GROOVE, PLAY};
use string_engine::patch::GROOVES;
use string_engine::rig::{names, Handle};
use string_engine::Kind;
use ui_kit::{Align, MenuItem, MouseCursor, Pos, Rect, Text, Ui};

const ON: usize = GROOVE.at(groove::ON);
const WHEEL: usize = PLAY.at(play::WHEEL);
const PRESS: usize = PLAY.at(play::PRESS);
/// Place of "Rig" in the lists of the wheel and the pressure.
const RIG: usize = play::TARGETS.len() - 1;
/// Ranges of the pitch wheel in its menu; every other one can be typed.
const BENDS: [u8; 7] = [1, 2, 3, 5, 7, 12, 24];

/// What "Listen" holds down: a low A, or A minor where hands like to be.
const BASS_KEYS: [u8; 1] = [33];
const GUITAR_KEYS: [u8; 3] = [57, 60, 64];

/// Where everything is, for a bar that starts at 0, 0.
const LISTEN: Rect = Rect::new(20.0, 9.0, 34.0, 34.0);
const SLOTS: Rect = Rect::new(66.0, 12.0, 252.0, 28.0);
const PATTERN: Rect = Rect::new(336.0, 12.0, 512.0, 28.0);
const HOLD: Rect = Rect::new(872.0, 9.0, 152.0, 34.0);
const BEND_BAR: Rect = Rect::new(1040.0, 9.0, 60.0, 34.0);
const WHEEL_BAR: Rect = Rect::new(1116.0, 9.0, 104.0, 34.0);
const KEYS: Rect = Rect::new(20.0, 46.0, 1200.0, 74.0);
/// The hint line, at both sides and from the bottom.
const HINT_X: f32 = 20.0;
const HINT_Y: f32 = 3.0;
const HINT_H: f32 = 15.0;

/// How high the bar is.
pub(super) const fn height(kind: Kind) -> f32 {
    if kind.is_effect() { 24.0 } else { 140.0 }
}

fn at(area: Rect, part: Rect) -> Rect {
    Rect { x: area.x + part.x, y: area.y + part.y, ..part }
}

pub(super) fn listen(area: Rect) -> Rect {
    at(area, LISTEN)
}

pub(super) fn slot(area: Rect, i: usize) -> Rect {
    at(area, SLOTS).column(i, GROOVES, 4.0)
}

/// The keyboard with the line of its zones.
pub(super) fn keys(area: Rect) -> Rect {
    at(area, KEYS)
}

/// The wheels as last left with the mouse.
#[derive(Default)]
pub(super) struct Wheels {
    pub bend: f32,
    wheel: f32,
}

/// The entry that holds now is marked.
fn mark(on: bool, name: &str) -> MenuItem {
    MenuItem::new(if on { format!("\u{2022} {name}") } else { format!("   {name}") })
}

/// A submenu for the list of a parameter.
fn list(ctx: &Ctx, index: usize, title: &str) -> MenuItem {
    let dsp_kit::spec::Shape::Choice(labels) = ctx.spec(index).shape else { return MenuItem::new(title) };
    let now = ctx.value(index) as usize;
    MenuItem::submenu(title, labels.iter().enumerate().map(|(i, l)| mark(i == now, l)).collect())
}

/// What the wheel (0) or the pressure (1) does, in words; what it moves in the rig by its name there.
fn target(ctx: &Ctx, hand: usize) -> String {
    let does = ctx.value([WHEEL, PRESS][hand]) as usize;
    if does != RIG {
        return play::TARGETS.get(does).copied().unwrap_or("").to_owned();
    }
    let rig = &ctx.doc.rig;
    match rig.hands[hand].map(|grip| grip.on) {
        Some(Handle::Knob { place, knob }) => {
            let of = rig.device(place.into()).and_then(|m| m.knobs.get(usize::from(knob)));
            let name = names::box_name(rig, place.into()).unwrap_or_default();
            format!("{name}: {}", of.map_or("", |spec| spec.name))
        }
        Some(Handle::Cable(cable)) => {
            let to = rig.cables.get(usize::from(cable)).copied().flatten().map(|cable| ctx.end_name(cable.to));
            format!("Into {}", to.unwrap_or_default())
        }
        None => "Nothing in the rig".to_owned(),
    }
}

/// What a single key plays, in words.
fn held(ctx: &Ctx) -> String {
    let word = |index: usize| ctx.value_text(index);
    if !ctx.kind.is_guitar() {
        return format!("one key = {}", word(BASS.at(bass::CHORD)).to_lowercase());
    }
    match ctx.value(CHORD.at(chord::KEYS)) as usize {
        0 => "your own chords".to_owned(),
        1 => format!("one key = {}", word(CHORD.at(chord::QUALITY)).to_lowercase()),
        2 => format!("in {} {}", word(CHORD.at(chord::KEY)), word(CHORD.at(chord::SCALE)).to_lowercase()),
        _ => "single notes".to_owned(),
    }
}

impl Editor {
    pub(super) fn bottom_bar(&mut self, ui: &mut Ui, area: Rect) {
        ui.p.rect(area, ui.theme.panel);
        if self.ctx.kind.is_effect() {
            return;
        }
        self.listen(ui, at(area, LISTEN));
        self.slots(ui, area);
        self.running(ui, at(area, PATTERN));
        self.hold(ui, at(area, HOLD));
        self.bend(ui, at(area, BEND_BAR));
        self.wheel(ui, at(area, WHEEL_BAR));
        self.keyboard(ui, keys(area));
    }

    /// Holds a chord down so that the sound and the pattern can be heard and changed with both hands
    /// free.
    fn listen(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let ctx = &mut self.ctx;
        let holding = ctx.core.is_holding();
        let it = ui.interact(Ui::id("listen"), rect);
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if holding {
            ui.p.circle(rect.center(), 0.5 * rect.w + 3.0, t.accent.alpha(0.25));
        }
        ui.p.circle(rect.center(), 0.5 * rect.w, if it.hovered { t.accent.mix(t.text, 0.3) } else { t.accent });
        widgets::play_sign(&mut ui.p, rect.center(), holding, ctx.look.ink);
        if it.clicked {
            if holding {
                ctx.core.let_ring();
            } else {
                ctx.core.hold_keys(if ctx.kind.is_guitar() { &GUITAR_KEYS } else { &BASS_KEYS });
            }
        }
        let hint = if holding { "Lets go of the keys again." } else { "Holds down an A for you, so that you can listen and turn things. Click again to stop." };
        ctx.hover(ui, rect, hint);
    }

    /// The patterns: a click plays one, a click on the one that is lit goes back to playing by hand.
    fn slots(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let ctx = &mut self.ctx;
        let id = Ui::id("pattern-slot");
        let (chosen, on) = (ctx.slot(), ctx.grooves_on());
        for (i, name) in groove::SLOTS.iter().enumerate() {
            let rect = slot(area, i);
            let it = ui.interact(Ui::id_n(id, i), rect);
            let (lit, empty) = (on && i == chosen, ctx.doc.grooves[i].is_empty());
            ui.p.rrect(rect, 7.0, if lit { t.accent } else if it.hovered { t.control } else { t.bg });
            if i == chosen && !lit {
                ui.p.rrect_stroke(rect, 7.0, 1.5, t.accent.alpha(0.7));
            }
            let ink = if lit { ctx.look.ink } else if empty { t.text_faint } else { t.text };
            ui.p.text_in(rect, name, Text::new(12.0, ink).bold().align(Align::Center));
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                // Which one and whether they play: one step to undo.
                ctx.begin_gesture();
                ctx.set(ON, if lit { 0.0 } else { 1.0 });
                ctx.set(SLOT, i as f64);
                ctx.end_gesture();
            }
            if it.right_pressed {
                self.slot_menu = i;
                ui.open_menu(id, rect, Ctx::PATTERN_TOOLS.map(str::to_owned).to_vec(), None);
            }
            let what = if empty { "empty".to_owned() } else { ctx.pattern_title(i) };
            let does = if lit { "Click to play by hand again" } else { "Click, then hold a key or a chord" };
            ctx.hover(ui, rect, &format!("Pattern {name}: {what}  \u{b7}  {does}  \u{b7}  Right click: copy, paste, clear"));
        }
        if let Some(tool) = ui.menu_result(id) {
            ctx.pattern_tool(tool, self.slot_menu);
        }
    }

    /// The pattern chosen, small, with the step it is at. A click opens its page.
    fn running(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let ctx = &mut self.ctx;
        let slot = ctx.slot();
        let doc = ctx.doc.clone();
        let steps = doc.grooves[slot].active();
        let now = ctx.step_now().filter(|(playing, _)| *playing == slot).map(|(_, step)| step);
        let live = ctx.grooves_on();
        // Short patterns are not blown up.
        let w = area.w / steps.len().max(16) as f32;
        let it = ui.interact(Ui::id("running"), area);
        for (i, step) in steps.iter().enumerate() {
            let cell = Rect::new(area.x + i as f32 * w, area.y, w - 2.0, area.h);
            ui.p.rrect(cell, 3.0, if now == Some(i) { t.control_hover } else { t.bg });
            if step.on {
                let h = (step.velocity.clamp(0.1, 1.0) * cell.h).round();
                let color = super::groove::tone(ctx.look, step.style);
                let color = if now == Some(i) { t.text } else if live { color } else { color.mix(t.bg, 0.55) };
                ui.p.rrect(Rect::new(cell.x, cell.bottom() - h, cell.w, h), 3.0, color);
            }
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        let hint = format!("{}, {} steps. Click to change it.", ctx.pattern_title(slot), steps.len());
        ctx.hover(ui, area, &hint);
        if it.clicked {
            self.show(Tab::Groove);
        }
    }

    /// What a single key plays, with a menu for all that belongs to it.
    fn hold(&mut self, ui: &mut Ui, rect: Rect) {
        let ctx = &mut self.ctx;
        let id = Ui::id("hold");
        let lists: Vec<(usize, &str)> = if ctx.kind.is_guitar() {
            [(chord::KEYS, "Keys"), (chord::QUALITY, "Chord of one finger"), (chord::KEY, "Key"), (chord::SCALE, "Scale")]
                .map(|(i, name)| (CHORD.at(i), name)).to_vec()
        } else {
            vec![(BASS.at(bass::CHORD), "One key is"), (BASS.at(bass::VOICES), "Notes")]
        };
        if words(ui, id, rect, "Hold", &held(ctx)) {
            let items = lists.iter().map(|(index, title)| list(ctx, *index, title)).collect();
            ui.open_menu_tree(id, rect, items);
        }
        if let Some([row, choice]) = ui.menu_tree_result(id).as_deref() {
            if let Some((index, _)) = lists.get(*row) {
                ctx.begin_gesture();
                ctx.set(*index, *choice as f64);
                if ctx.kind.is_guitar() {
                    // A chord or a key is chosen to be heard.
                    match *row {
                        1 => ctx.set(CHORD.at(chord::KEYS), 1.0),
                        2 | 3 => ctx.set(CHORD.at(chord::KEYS), 2.0),
                        _ => {}
                    }
                }
                ctx.end_gesture();
            }
        }
        let hint = if ctx.kind.is_guitar() {
            "What keys play: the chord you hold, a whole chord for one key, the chord of the song's key, or single notes."
        } else {
            "The chord that patterns and the right hand play over when you hold a single key. Hold a chord to say it yourself."
        };
        ctx.hover(ui, rect, hint);
    }

    /// The pitch wheel. It springs back.
    fn bend(&mut self, ui: &mut Ui, rect: Rect) {
        if self.ctx.typed_over(ui, BEND, rect) {
            return;
        }
        let id = Ui::id("bend");
        let mut head = rect;
        let bar = head.take_bottom(8.0);
        let it = ui.interact(Ui::id("bend-bar"), bar);
        if it.held {
            self.wheels.bend = (2.0 * it.from_press.x / bar.w).clamp(-1.0, 1.0);
            self.ctx.core.pitch_bend(self.wheels.bend);
        }
        if it.released {
            self.release_bend();
        }
        let range = self.ctx.value(BEND);
        if words(ui, id, head, "Bend", &format!("\u{b1}{range:.0}")) {
            let mut items: Vec<String> = BENDS.iter().map(|n| format!("{n} semitones")).collect();
            items[0] = "1 semitone".to_owned();
            ui.open_menu(id, head, items, BENDS.iter().position(|n| f64::from(*n) == range));
        }
        if let Some(n) = ui.menu_result(id).and_then(|i| BENDS.get(i)) {
            self.ctx.set(BEND, f64::from(*n));
        }
        let place = 0.5 + 0.5 * self.wheels.bend;
        wheel_bar(ui, bar, 0.5, place, it.hovered || it.held);
        self.ctx.hover(ui, head, "How far the pitch wheel bends.");
        self.ctx.hover(ui, bar, "The pitch wheel. Drag it sideways; it springs back.");
    }

    /// The pitch wheel springs back, if it was held.
    pub(super) fn release_bend(&mut self) {
        if self.wheels.bend != 0.0 {
            self.wheels.bend = 0.0;
            self.ctx.core.pitch_bend(0.0);
        }
    }

    /// The modulation wheel, and what it and the pressure do.
    fn wheel(&mut self, ui: &mut Ui, rect: Rect) {
        let id = Ui::id("wheel");
        let mut head = rect;
        let bar = head.take_bottom(8.0);
        let it = ui.interact(Ui::id("wheel-bar"), bar);
        if it.held {
            self.wheels.wheel = ((ui.input.mouse.x - bar.x) / bar.w).clamp(0.0, 1.0);
            self.ctx.core.mod_wheel(self.wheels.wheel);
        }
        let ctx = &mut self.ctx;
        let does = [target(ctx, 0), target(ctx, 1)];
        if words(ui, id, head, "Wheel", &does[0]) {
            let items = [(WHEEL, "The wheel"), (PRESS, "Pressing harder")].map(|(index, title)| list(ctx, index, title));
            ui.open_menu_tree(id, head, items.to_vec());
        }
        if let Some([row, choice]) = ui.menu_tree_result(id).as_deref() {
            ctx.set([WHEEL, PRESS][(*row).min(1)], *choice as f64);
        }
        wheel_bar(ui, bar, 0.0, self.wheels.wheel, it.hovered || it.held);
        let hint = format!("The wheel: {}  \u{b7}  Pressing harder on held keys: {}", does[0], does[1]);
        ctx.hover(ui, rect, &hint);
    }

    /// After everything that may have something to say.
    pub(super) fn hint_line(&self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let mut rect = area.inset_xy(HINT_X, HINT_Y).take_bottom(HINT_H);
        if let Some(notice) = &self.ctx.notice {
            let style = Text::new(11.0, if notice.error { t.danger } else { t.accent2 }).bold();
            let shown = widgets::fit(&ui.p, &notice.text, style, rect.w * 0.55);
            let w = ui.p.text_width(&shown, style);
            ui.p.text_in(rect.take_right(w + 2.0), &shown, style.align(Align::Right));
            rect.take_right(16.0);
        }
        if self.ctx.hint.is_empty() {
            let idle = if self.ctx.kind.is_effect() {
                format!("{}  \u{b7}  Ctrl+Z undoes", self.ctx.look.words)
            } else {
                format!(
                    "{}  \u{b7}  Hold a key {} to change the style for a moment  \u{b7}  Ctrl+Z undoes", self.ctx.look.words,
                    if self.ctx.kind.is_guitar() { "from C1 to B1" } else { "from C0 to B0" },
                )
            };
            widgets::text_in(&mut ui.p, rect, &idle, Text::new(11.0, t.text_faint));
        } else {
            widgets::text_in(&mut ui.p, rect, &self.ctx.hint, Text::new(11.0, t.text_dim));
        }
    }
}

/// A faint word over what holds now, with an arrow. True when clicked.
fn words(ui: &mut Ui, id: u64, rect: Rect, what: &str, now: &str) -> bool {
    let t = ui.theme;
    let it = ui.interact(id, rect);
    if it.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    ui.p.text(Pos::new(rect.x, rect.y + 5.0), what, Text::new(10.0, t.text_dim));
    let style = Text::new(12.0, if it.hovered { t.accent } else { t.text });
    let shown = widgets::fit(&ui.p, now, style, rect.w - 14.0);
    let y = rect.y + 18.0;
    ui.p.text(Pos::new(rect.x, y), &shown, style);
    let x = rect.x + ui.p.text_width(&shown, style) + 8.0;
    widgets::chevron(&mut ui.p, Pos::new(x, y), t.text_dim);
    it.clicked
}

/// A wheel, lying down: filled from where it rests to where it is.
fn wheel_bar(ui: &mut Ui, rect: Rect, rest: f32, place: f32, hot: bool) {
    if hot {
        ui.set_cursor(MouseCursor::EwResize);
    }
    let t = ui.theme;
    let bar = Rect::new(rect.x, rect.bottom() - 5.0, rect.w, 4.0);
    widgets::bar(ui, bar, rest, place, t.accent);
    let x = bar.x + place.clamp(0.0, 1.0) * bar.w;
    ui.p.rrect(Rect::new(x - 2.5, bar.y - 3.0, 5.0, 10.0), 2.0, if hot { t.accent } else { t.text_dim });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Core;
    use crate::looks;

    #[test]
    fn nothing_in_the_bar_lies_on_anything_else() {
        let row = [LISTEN, SLOTS, PATTERN, HOLD, BEND_BAR, WHEEL_BAR];
        for pair in row.windows(2) {
            assert!(pair[0].right() < pair[1].x, "{pair:?}");
        }
        assert!(row.iter().all(|r| r.bottom() < KEYS.y) && KEYS.bottom() < height(Kind::Roots) - HINT_Y - HINT_H);
        assert!(row[5].right() <= super::super::WIDTH - 20.0);
    }

    #[test]
    fn the_wheel_says_what_it_moves_in_the_rig() {
        let core = Core::with_folder(Kind::Roots, None);
        core.param_set(WHEEL, 1.0);
        assert_eq!(target(&Ctx::new(core.clone(), looks::of(Kind::Roots)), 0), "Vibrato");
        core.param_set(WHEEL, RIG as f64);
        core.edit_rig("", |board| {
            *board = string_engine::Board::EMPTY;
            board.put("tape_echo", (0.0, 0.0), &[]);
            let knob = board.rig.device(0).unwrap().knob("feedback").unwrap() as u8;
            board.rig.hands[0] = Some(string_engine::rig::Grip { on: Handle::Knob { place: 0, knob }, to: 1.0 });
        });
        let ctx = Ctx::new(core.clone(), looks::of(Kind::Roots));
        assert_eq!(target(&ctx, 0), "Tape Echo: Repeats");
        core.edit_rig("", |board| board.rig.hands[0] = None);
        assert_eq!(target(&Ctx::new(core.clone(), looks::of(Kind::Roots)), 0), "Nothing in the rig");
        core.shutdown();
    }

    #[test]
    fn what_one_key_plays_is_said_in_words() {
        let core = Core::with_folder(Kind::Wacka, None);
        let said = |keys: f64| {
            core.param_set(CHORD.at(chord::KEYS), keys);
            held(&Ctx::new(core.clone(), looks::of(Kind::Wacka)))
        };
        core.param_set(CHORD.at(chord::QUALITY), 5.0);
        core.param_set(CHORD.at(chord::KEY), 9.0);
        core.param_set(CHORD.at(chord::SCALE), 1.0);
        assert_eq!([0.0, 1.0, 2.0, 3.0].map(said), ["your own chords", "one key = 9", "in A minor", "single notes"]);
        core.shutdown();
    }
}
