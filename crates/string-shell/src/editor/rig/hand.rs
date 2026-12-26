//! What the pointer does on the canvas: from the press on, one thing is in the hand until the button is
//! up. The rig changes only then, in one step; a cable's level is heard while it is pulled.

use super::chooser::{Chooser, Purpose};
use super::edit::{self, Cord, Places};
use super::view::{Moved, Under, View};
use super::{canvas, canvas::Lit, Page};
use crate::core::Nudge;
use crate::editor::Ctx;
use string_engine::params::box_at;
use string_engine::rig::graph::LOUDEST;
use string_engine::rig::{model, Board, End, Handle};
use string_engine::Rig;
use ui_kit::{Key, MouseCursor, Pos, Rect, Shortcut, Ui};

/// Pixels until a press becomes a pull.
pub const PULL: f32 = 5.0;
/// How far the arrow of a cable is pulled for all of its level.
const LEVEL_WAY: f32 = 170.0;
/// How near to a cable a new device is dropped into it, and a box that stands somewhere already to its
/// arrow: one also moves boxes across cables.
const DROP_NEW: f32 = 30.0;
const DROP_BOX: f32 = 24.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Hand {
    #[default]
    Empty,
    /// The button is down on a box. `alone`: if it was only a click, the others chosen are let go of.
    Press { place: u8, alone: bool },
    /// The chosen boxes, moved this far.
    Boxes { by: Pos },
    /// The plug of a cable.
    Cord { cord: Cord },
    /// The arrow of a cable.
    Level { cable: usize },
    /// Choosing what lies between here and the pointer; `with`: chosen before.
    Band { from: Pos },
    /// A device from the shelf, by its row there.
    New { device: u8 },
    /// The handle of the wheel or of the pressure.
    Grip { hand: usize },
}

pub const FULL: &str = "There is no room for another box: a rig has twelve";

/// Keys and shortcuts the page asks the host for.
const KEYS: &[Key] = &[Key::Delete, Key::Backspace, Key::Left, Key::Right, Key::Up, Key::Down, Key::Escape];
const SHORTCUTS: &[Shortcut] = &[
    Shortcut { letter: 'a', shift: false },
    Shortcut { letter: 'c', shift: false },
    Shortcut { letter: 'v', shift: false },
    Shortcut { letter: 'd', shift: false },
];

const BOX_MENU: [&str; 6] = ["Exchange for\u{2026}", "Duplicate", "Switch off", "Reset its knobs", "Solo: only the way through it", "Remove"];
const SWITCH: usize = 2;
const CABLE_MENU: [&str; 5] = ["New device in between\u{2026}", "100 %", "50 %", "0 %", "Unplug"];
const GROUND_MENU: [&str; 5] = ["New device\u{2026}", "Paste", "Choose all", "Tidy", "Take everything out"];

/// What a menu was opened on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MenuOn {
    #[default]
    Ground,
    Box(u8),
    Cable(usize),
}

/// Writes down where the boxes are drawn: a rig from a file may have had them on a heap.
fn settle(rig: &mut Rig, view: &View) {
    for (b, at) in rig.boxes.iter_mut().zip(view.cells) {
        if let Some((b, (x, y))) = b.as_mut().zip(at) {
            (b.x, b.y) = (x, y);
        }
    }
}

impl Page {
    /// Boxes in the hand, for the view.
    pub(super) fn moved(&self) -> Option<Moved> {
        let Hand::Boxes { by } = self.hand else { return None };
        Some(Moved { places: self.chosen, by })
    }

    pub(super) fn menu_id() -> u64 {
        Ui::id("rig-menu")
    }

    /// Everything the pointer does on the canvas. What is lit because of it is returned for the drawing.
    pub(super) fn handle(&mut self, ui: &mut Ui, view: &View, ctx: &mut Ctx) -> Lit {
        let it = ui.interact(Ui::id("rig-canvas"), view.canvas);
        let mouse = ui.input.mouse;
        self.over = if ui.hovers(view.canvas) || it.pressed { view.under(mouse) } else { Under::Nothing };
        if it.pressed {
            self.press(ui, view, ctx, it.double);
        }
        if it.right_pressed {
            self.open_menu(ui, ctx);
        }
        if ui.hovers(view.canvas) && ui.input.wheel.y != 0.0 {
            self.wheel(ui, ctx);
        }
        self.pan_by(ui, view);
        self.pull(ui, view, ctx, it.from_press, it.delta);
        let lit = self.lit(ui, view, ctx);
        // The handles of the wheel and the pressure also go to the sliders: see `drop_grip`.
        if (ui.input.released || !ui.input.down) && !matches!(self.hand, Hand::Grip { .. }) {
            let hand = std::mem::take(&mut self.hand);
            if ui.input.released && !ui.input.let_go {
                self.drop_it(ui, view, ctx, hand, &lit);
            }
        }
        self.explain(ui, view, ctx, &lit);
        lit
    }

    fn press(&mut self, ui: &mut Ui, view: &View, ctx: &mut Ctx, double: bool) {
        let mouse = ui.input.mouse;
        match self.over {
            Under::Box(place) => {
                let one = edit::one(place.into());
                let chosen = edit::has(self.chosen, place.into());
                if ui.input.shift || ui.input.ctrl {
                    self.chosen ^= one;
                } else if !chosen {
                    self.chosen = one;
                }
                self.main = if edit::has(self.chosen, place.into()) { Some(place) } else { edit::each(self.chosen).next().map(|p| p as u8) };
                self.hand = Hand::Press { place, alone: chosen && !ui.input.shift && !ui.input.ctrl };
            }
            Under::Lamp(place) => {
                let switch = box_at(place.into(), 0);
                ctx.set(switch, if ctx.is_on(switch) { 0.0 } else { 1.0 });
            }
            Under::Arrow(cable) if double => {
                ctx.edit_rig("Cable level", |b| set_gain(b, cable, 1.0));
            }
            Under::Arrow(cable) => {
                ctx.begin_gesture();
                self.hand = Hand::Level { cable };
            }
            Under::Cable(cable, _) if double => self.chooser = Some(Chooser::new(ctx.kind, Purpose::Between { cable }, mouse)),
            // Pulling at a cable takes out its nearer plug.
            Under::Cable(cable, along) => {
                let Some(c) = view.rig.cables[cable] else { return };
                let from = along >= 0.5;
                self.hand = Hand::Cord { cord: Cord { fixed: if from { c.from } else { c.to }, from, old: Some(cable) } };
            }
            Under::Port { end, out: true } => {
                self.hand = Hand::Cord { cord: Cord { fixed: end, from: true, old: None } };
            }
            Under::Port { end, out: false } => {
                // The cable that arrives here comes out, the last one plugged in first.
                let cables = view.rig.cables.iter().enumerate().rev();
                let old = cables.filter_map(|(i, c)| c.map(|c| (i, c))).find(|(_, c)| c.to == end);
                self.hand = Hand::Cord {
                    cord: match old {
                        Some((i, c)) => Cord { fixed: c.from, from: true, old: Some(i) },
                        None => Cord { fixed: end, from: false, old: None },
                    },
                };
            }
            Under::Nothing if double => {
                self.chooser = Some(Chooser::new(ctx.kind, Purpose::New { at: view.scale.cell(mouse) }, mouse));
            }
            Under::Nothing => {
                if !ui.input.shift {
                    self.chosen = 0;
                    self.main = None;
                }
                self.hand = Hand::Band { from: mouse };
            }
        }
    }

    fn wheel(&mut self, ui: &mut Ui, ctx: &mut Ctx) {
        let (Under::Arrow(cable) | Under::Cable(cable, _)) = self.over else { return };
        let by = ui.input.wheel.y * if ui.input.shift { 0.01 } else { 0.05 };
        ctx.nudge_rig(Nudge::Cable(cable), "Cable level", |b| {
            let now = b.rig.cables[cable].map_or(1.0, |c| c.gain);
            // Onto even steps, so that 100 % is met again.
            let step = if ui.input.shift { 0.01 } else { 0.05 };
            set_gain(b, cable, ((now + by) / step).round() * step);
        });
    }

    fn pan_by(&mut self, ui: &mut Ui, view: &View) {
        if ui.input.middle_down && ui.input.mouse_in && view.canvas.contains(ui.input.mouse) && ui.input.mouse_delta != Pos::default() {
            let pan = self.pan + ui.input.mouse_delta;
            self.pan = Pos::new(pan.x.clamp(-2000.0, 2000.0), pan.y.clamp(-1000.0, 1000.0));
            ui.set_cursor(MouseCursor::AllScroll);
        }
    }

    fn pull(&mut self, ui: &mut Ui, view: &View, ctx: &mut Ctx, by: Pos, delta: Pos) {
        self.far = if ui.input.pressed { 0.0 } else { self.far.max(by.x.hypot(by.y)) };
        if self.hand != Hand::Empty && ui.input.key(Key::Escape) {
            // Back to where it was.
            self.hand = Hand::Empty;
            ui.cancel_drag();
            return;
        }
        match &mut self.hand {
            Hand::Press { .. } if by.x.hypot(by.y) > PULL => self.hand = Hand::Boxes { by },
            Hand::Boxes { by: at } => *at = by,
            Hand::Level { cable } if delta.y != 0.0 => {
                let cable = *cable;
                let fine = if ui.input.shift { 0.1 } else { 1.0 };
                let now = view.rig.cables[cable].map_or(1.0, |c| c.gain);
                let to = (now - delta.y / LEVEL_WAY * LOUDEST * fine).clamp(0.0, LOUDEST);
                ctx.edit_rig("Cable level", |b| set_gain(b, cable, to));
            }
            Hand::Band { from } => {
                let band = canvas::between(*from, ui.input.mouse);
                if band.w > PULL || band.h > PULL {
                    self.chosen = view.within(band);
                    self.main = edit::each(self.chosen).next().map(|p| p as u8);
                }
            }
            _ => {}
        }
        match self.hand {
            Hand::Boxes { .. } | Hand::New { .. } | Hand::Cord { .. } | Hand::Grip { .. } => ui.set_cursor(MouseCursor::Hand),
            Hand::Level { .. } => ui.set_cursor(MouseCursor::NsResize),
            _ => match self.over {
                Under::Arrow(_) => ui.set_cursor(MouseCursor::NsResize),
                Under::Nothing => {}
                _ => ui.set_cursor(MouseCursor::Hand),
            },
        }
    }

    /// What would happen if the button came up now.
    fn lit(&self, ui: &Ui, view: &View, ctx: &Ctx) -> Lit {
        let mouse = ui.input.mouse;
        let inside = view.canvas.contains(mouse) && ui.input.mouse_in;
        let mut lit = Lit { chosen: self.chosen, ..Lit::default() };
        match self.hand {
            Hand::Boxes { by } => {
                lit.gone = !inside;
                // The middle of the box, not the pointer, meets the arrow.
                if let Some(place) = self.only_one().filter(|_| inside) {
                    let middle = view.seats.boxes[usize::from(place)].map(|r| r.center());
                    let wires = view.wires.iter().enumerate().filter_map(|(i, wire)| wire.as_ref().map(|wire| (i, wire.arrow)));
                    let fits = wires.filter(|(i, _)| edit::can_insert(&view.rig, place, *i));
                    let near = fits.map(|(i, at)| (i, middle.map_or(f32::MAX, |m| m.distance(at))));
                    let moved = by.x.hypot(by.y) > 20.0;
                    lit.cable = near.filter(|(_, far)| *far < DROP_BOX && moved).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i);
                }
            }
            Hand::New { .. } if inside => lit.cable = view.cable_near(mouse, DROP_NEW, |_| true).map(|(i, _)| i),
            Hand::New { .. } => lit.gone = true,
            Hand::Cord { cord } => {
                lit.socket = view.socket(cord, mouse).filter(|_| inside).map(|end| (end, edit::would_loop(&ctx.doc.rig, cord, end) == Some(true)));
            }
            Hand::Grip { .. } if inside => {
                let near = |at: Pos| match view.under(at) {
                    Under::Arrow(i) | Under::Cable(i, _) => Some(i),
                    _ => view.cable_near(at, 14.0, |_| true).map(|(i, _)| i),
                };
                lit.handle = near(mouse).map(|i| Handle::Cable(i as u8));
            }
            _ => {}
        }
        lit
    }

    fn only_one(&self) -> Option<u8> {
        let mut all = edit::each(self.chosen);
        all.next().filter(|_| all.next().is_none()).map(|p| p as u8)
    }

    fn drop_it(&mut self, ui: &mut Ui, view: &View, ctx: &mut Ctx, hand: Hand, lit: &Lit) {
        let mouse = ui.input.mouse;
        match hand {
            Hand::Press { place, alone: true } => (self.chosen, self.main) = (edit::one(place.into()), Some(place)),
            Hand::Boxes { .. } if lit.gone => self.remove(ctx),
            Hand::Boxes { by } => self.move_boxes(view, ctx, by, lit.cable),
            // A click pulls no plug.
            Hand::Cord { .. } if self.far <= PULL => {}
            Hand::Cord { cord } => match lit.socket {
                Some((end, _)) => {
                    let label = if cord.old.is_some() { "Move cable" } else { "New cable" };
                    if ctx.edit_rig(label, |b| edit::plug(&mut b.rig, cord, end)).is_none() {
                        ctx.notify("There is no room for another cable", true);
                    }
                }
                None if cord.old.is_some() => {
                    // Let go of over what it came from: nothing. Anywhere else it is out.
                    let cable = cord.old.unwrap_or(0);
                    ctx.edit_rig("Unplug", |b| b.rig.cables[cable] = None);
                }
                None if view.canvas.contains(mouse) && view.under(mouse) == Under::Nothing => {
                    let port = view.seats.port(cord.fixed, cord.from);
                    if port.is_some_and(|port| port.distance(mouse) > 40.0) {
                        self.chooser = Some(Chooser::new(ctx.kind, Purpose::Wire { cord, at: view.scale.cell(mouse) }, mouse));
                    }
                }
                None => {}
            },
            Hand::New { device } if !lit.gone => {
                if let Some(model) = model(device) {
                    self.add(ctx, view, model.key, view.scale.cell(mouse), lit.cable);
                }
            }
            _ => {}
        }
    }

    fn move_boxes(&mut self, view: &View, ctx: &mut Ctx, by: Pos, cable: Option<usize>) {
        let (chosen, one) = (self.chosen, self.only_one());
        if let Some((place, cable)) = one.zip(cable) {
            ctx.edit_rig("Move box", |b| {
                settle(&mut b.rig, view);
                edit::in_order(b, |b| edit::insert(b, place, cable));
            });
            return;
        }
        let lead = self.main.and_then(|place| view.cells[usize::from(place)]);
        let Some(cell) = lead else { return };
        let from = view.scale.at(cell);
        let to = view.scale.snapped(Pos::new(from.x + by.x, from.y + by.y));
        ctx.edit_rig("Move box", |b| {
            settle(&mut b.rig, view);
            edit::shift(&mut b.rig, chosen, (to.0 - cell.0, to.1 - cell.1));
        });
    }

    /// A new device; it is chosen, so that its knobs are at hand.
    pub(super) fn add(&mut self, ctx: &mut Ctx, view: &View, device: &str, at: (f32, f32), cable: Option<usize>) {
        let new = ctx.edit_rig("New box", |b| {
            settle(&mut b.rig, view);
            edit::add(b, device, at, cable)
        });
        match new {
            Some(place) => (self.chosen, self.main) = (edit::one(place.into()), Some(place)),
            None => ctx.notify(FULL, true),
        }
    }

    /// One at the end of a cable that was let go of on empty ground.
    pub(super) fn add_wired(&mut self, ctx: &mut Ctx, view: &View, device: &str, at: (f32, f32), cord: Cord) {
        let new = ctx.edit_rig("New box", |b| {
            settle(&mut b.rig, view);
            let place = edit::add(b, device, at, None)?;
            edit::plug(&mut b.rig, cord, End::Box(place));
            Some(place)
        });
        match new {
            Some(place) => (self.chosen, self.main) = (edit::one(place.into()), Some(place)),
            None => ctx.notify(FULL, true),
        }
    }

    pub(super) fn remove(&mut self, ctx: &mut Ctx) {
        let chosen = std::mem::take(&mut self.chosen);
        self.main = None;
        ctx.edit_rig("Remove box", |b| edit::in_order(b, |b| edit::remove(b, chosen)));
    }

    fn paste(&mut self, ctx: &mut Ctx, part: &Board, label: &'static str) {
        let new: Places = ctx.edit_rig(label, |b| edit::paste(b, part, (0.0, 1.0)));
        if new == 0 {
            ctx.notify(FULL, true);
        } else {
            (self.chosen, self.main) = (new, edit::each(new).next().map(|p| p as u8));
        }
    }

    fn open_menu(&mut self, ui: &mut Ui, ctx: &Ctx) {
        let at = ui.input.mouse;
        let (on, words): (MenuOn, &[&str]) = match self.over {
            Under::Box(place) | Under::Lamp(place) => {
                if !edit::has(self.chosen, place.into()) {
                    (self.chosen, self.main) = (edit::one(place.into()), Some(place));
                }
                (MenuOn::Box(place), &BOX_MENU)
            }
            Under::Arrow(cable) | Under::Cable(cable, _) => (MenuOn::Cable(cable), &CABLE_MENU),
            _ => (MenuOn::Ground, &GROUND_MENU),
        };
        (self.menu_on, self.menu_at) = (on, at);
        let mut words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
        if matches!(on, MenuOn::Box(place) if !ctx.is_on(box_at(place.into(), 0))) {
            words[SWITCH] = "Switch on".to_owned();
        }
        ui.open_menu(Self::menu_id(), Rect::new(at.x, at.y, 1.0, 1.0), words, None);
    }

    pub(super) fn menu(&mut self, ui: &mut Ui, view: &View, ctx: &mut Ctx) {
        let Some(picked) = ui.menu_result(Self::menu_id()) else { return };
        let at = self.menu_at;
        match (self.menu_on, picked) {
            (MenuOn::Box(place), 0) => self.chooser = Some(Chooser::new(ctx.kind, Purpose::Instead { place }, at)),
            (MenuOn::Box(_), 1) => {
                let part = edit::cut_out(&ctx.board(), self.chosen);
                self.paste(ctx, &part, "Duplicate");
            }
            (MenuOn::Box(place), SWITCH) => {
                let on = !ctx.is_on(box_at(place.into(), 0));
                ctx.begin_gesture();
                edit::each(self.chosen).for_each(|i| ctx.set(box_at(i, 0), f64::from(u8::from(on))));
                ctx.end_gesture();
            }
            (MenuOn::Box(_), 3) => self.reset(ctx),
            (MenuOn::Box(place), 4) => ctx.edit_rig("Solo", |b| edit::solo(&mut b.rig, place)),
            (MenuOn::Box(_), _) => self.remove(ctx),
            (MenuOn::Cable(cable), 0) => self.chooser = Some(Chooser::new(ctx.kind, Purpose::Between { cable }, at)),
            (MenuOn::Cable(cable), 4) => ctx.edit_rig("Unplug", |b| b.rig.cables[cable] = None),
            (MenuOn::Cable(cable), i) => ctx.edit_rig("Cable level", |b| set_gain(b, cable, [1.0, 1.0, 0.5, 0.0][i.min(3)])),
            (MenuOn::Ground, 0) => self.chooser = Some(Chooser::new(ctx.kind, Purpose::New { at: view.scale.cell(at) }, at)),
            (MenuOn::Ground, 1) => self.paste_copied(ctx),
            (MenuOn::Ground, 2) => self.choose_all(view),
            (MenuOn::Ground, 3) => self.tidy(ctx),
            (MenuOn::Ground, _) => {
                self.chosen = 0;
                ctx.edit_rig("Empty rig", |b| b.rig = Rig { name: b.rig.name, ..Rig::straight() });
            }
        }
    }

    /// Back to how the devices come out of their cartons.
    pub(super) fn reset(&mut self, ctx: &mut Ctx) {
        let chosen = self.chosen;
        ctx.edit_rig("Reset box", |b| {
            for i in edit::each(chosen) {
                if let Some(model) = b.rig.device(i) {
                    b.knobs[i] = string_engine::rig::board::unpacked(&model);
                }
            }
        });
    }

    fn paste_copied(&mut self, ctx: &mut Ctx) {
        match self.copied.clone() {
            Some(part) => self.paste(ctx, &part, "Paste"),
            None => ctx.notify("Nothing copied yet", false),
        }
    }

    fn choose_all(&mut self, view: &View) {
        self.chosen = edit::all(&view.rig);
        self.main = self.main.or(edit::each(self.chosen).next().map(|p| p as u8));
    }

    pub(super) fn tidy(&mut self, ctx: &mut Ctx) {
        self.pan = Pos::default();
        ctx.edit_rig("Tidy", |b| string_engine::rig::tidy::tidy(&mut b.rig));
    }

    /// The keys that do something here.
    pub(super) fn keys(&mut self, ui: &mut Ui, view: &View, ctx: &mut Ctx) {
        ui.own_keys(KEYS);
        ui.own_shortcuts(SHORTCUTS);
        if Ctx::shortcut(ui, 'a') {
            self.choose_all(view);
        }
        if Ctx::shortcut(ui, 'v') {
            self.paste_copied(ctx);
        }
        if self.chosen == 0 {
            return;
        }
        if Ctx::shortcut(ui, 'c') {
            self.copied = Some(Box::new(edit::cut_out(&ctx.board(), self.chosen)));
            let many = edit::each(self.chosen).count();
            ctx.notify(if many == 1 { "Copied one box".to_owned() } else { format!("Copied {many} boxes") }, false);
        }
        if Ctx::shortcut(ui, 'd') {
            let part = edit::cut_out(&ctx.board(), self.chosen);
            self.paste(ctx, &part, "Duplicate");
        }
        if Ctx::key(ui, Key::Delete) || Ctx::key(ui, Key::Backspace) {
            self.remove(ctx);
        }
        if Ctx::key(ui, Key::Escape) {
            (self.chosen, self.main) = (0, None);
        }
        let to = [(Key::Left, (-0.5, 0.0)), (Key::Right, (0.5, 0.0)), (Key::Up, (0.0, -0.5)), (Key::Down, (0.0, 0.5))];
        for (_, (dx, dy)) in to.into_iter().filter(|(key, _)| Ctx::key(ui, *key)) {
            let chosen = self.chosen;
            ctx.nudge_rig(Nudge::Boxes, "Move box", |b| {
                settle(&mut b.rig, view);
                for i in edit::each(chosen) {
                    if let Some(b) = &mut b.rig.boxes[i] {
                        (b.x, b.y) = (b.x + dx, b.y + dy);
                    }
                }
            });
        }
    }

    /// The hint line.
    fn explain(&self, ui: &Ui, view: &View, ctx: &mut Ctx, lit: &Lit) {
        match self.hand {
            Hand::Boxes { .. } | Hand::New { .. } if lit.cable.is_some() => {
                let name = self.cable_name(ctx, lit.cable.unwrap_or(0));
                ctx.say(format!("Let go here to put it in between: {name}"));
            }
            Hand::Boxes { .. } => ctx.say(
                "Drop it on the arrow of a cable to put it in between  \u{b7}  Drag it off the canvas to take it out  \u{b7}  Esc: leave it",
            ),
            Hand::New { .. } => ctx.say("Drop it on a cable to put it in between, or anywhere on the canvas"),
            Hand::Cord { cord } => ctx.say(if cord.old.is_some() {
                "Plug it in somewhere else, or let go of it to take it out"
            } else {
                "Drop it on a port that is lit; on empty ground a new device is plugged in there"
            }),
            Hand::Level { cable } => {
                let gain = view.rig.cables[cable].map_or(1.0, |c| c.gain);
                ctx.say(format!("{}  {}  \u{b7}  Shift: fine", self.cable_name(ctx, cable), canvas::percent(gain)));
            }
            _ if !ctx.hovering(ui, view.canvas) || self.chooser.is_some() => {}
            _ => match self.over {
                Under::Nothing => ctx.say("Double click: a new device  \u{b7}  Drag from port to port: a cable  \u{b7}  Middle button: move the canvas"),
                Under::Port { end, out } => {
                    let name = ctx.end_name(end);
                    let does = if out { "drag a cable from here" } else { "drag a cable to here, or pull out the one that is in" };
                    ctx.say(format!("{name}: {does}"));
                }
                Under::Arrow(i) | Under::Cable(i, _) => {
                    let gain = view.rig.cables[i].map_or(1.0, |c| c.gain);
                    let name = self.cable_name(ctx, i);
                    let does = "Pull the arrow up or down, or turn the wheel: level  \u{b7}  Double click: 100 %";
                    ctx.say(format!("{name}  {}  \u{b7}  {does}", canvas::percent(gain)));
                }
                Under::Lamp(place) => {
                    let name = ctx.end_name(End::Box(place));
                    ctx.say(format!("{name}: on or off; off, the sound goes past it"));
                }
                Under::Box(place) => {
                    let Some(model) = view.rig.device(place.into()) else { return };
                    ctx.say(format!("{}: {}  \u{b7}  Right click: more", ctx.end_name(End::Box(place)), model.hint));
                }
            },
        }
    }

    fn cable_name(&self, ctx: &Ctx, cable: usize) -> String {
        let Some(c) = ctx.doc.rig.cables[cable] else { return String::new() };
        format!("{} \u{2192} {}", ctx.end_name(c.from), ctx.end_name(c.to))
    }
}

fn set_gain(board: &mut Board, cable: usize, gain: f32) {
    if let Some(c) = board.rig.cables.get_mut(cable).and_then(Option::as_mut) {
        c.gain = gain.clamp(0.0, LOUDEST);
    }
}
