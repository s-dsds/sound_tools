//! The Rig page: the amps and effects, and how they are wired. It is meant to feel like a studio: things
//! are set up, plugged and unplugged with the hand, while it plays.
//!
//! * [`shelf`]: whole rigs and all devices, at the left. [`chooser`]: the same list where one points.
//! * [`view`]: the rig on the canvas in this frame, made of [`seats`] (where the boxes stand) and [`wires`]
//!   (which way the cables take). [`hand`]: what the pointer does there. [`canvas`]: how it looks.
//! * [`edit`]: what happens to a rig when a box comes or goes.
//! * [`large`]: the chosen box under the canvas, and [`grips`]: what the wheel and the pressure move.
//! * [`pictures`]: what each family of devices looks like, everywhere. [`alive`]: what moves in them.
//!
//! What is in the hand lives in [`Page`]; the rig itself only in the sound (`ctx.doc`), and it changes
//! only through `ctx.edit_rig`: so undo, a preset or the host may change it under the page at any time.

pub(super) mod alive;
mod canvas;
mod chooser;
mod edit;
pub(super) mod grips;
mod hand;
pub(super) mod large;
pub(super) mod pictures;
mod seats;
pub(super) mod shelf;
mod view;
mod wires;

pub(super) use canvas::scene;

use super::{widgets, Ctx};
use chooser::{Chooser, Purpose, Said};
use hand::{Hand, MenuOn};
use std::sync::LazyLock;
use string_engine::rig::{model, Board, End, Handle, Model, BOXES};
use ui_kit::{Input, Pos, Rect, Ui};
use view::{Under, View};

/// Height of the chosen box in large.
const LARGE_H: f32 = 200.0;
/// Seconds that the wheel's handle rests over a box until its sliders come up.
const REST: f32 = 0.3;

#[derive(Default)]
pub struct Page {
    /// The boxes that are chosen, and the one of them that is shown in large.
    chosen: edit::Places,
    main: Option<u8>,
    hand: Hand,
    /// How far the pointer has been pulled with a plug in the hand: a click alone unplugs nothing.
    far: f32,
    over: Under,
    /// The canvas has been pulled so far.
    pan: Pos,
    alive: alive::Alive,
    ways: [wires::Kept; 2],
    chooser: Option<Chooser>,
    shelf: shelf::Shelf,
    copied: Option<Box<Board>>,
    menu_on: MenuOn,
    menu_at: Pos,
    /// A dot of the large picture in the hand.
    pulled: Option<large::Pulled>,
    /// A box on its way over what is not the canvas, and how large it is.
    carried: Option<(Model, (f32, f32))>,
    /// What the handle of the wheel or the pressure is over; and over which box it rests, for how long.
    grip_on: Option<Handle>,
    resting: Option<(u8, f32)>,
}

pub(super) struct Parts {
    pub shelf: Rect,
    pub canvas: Rect,
    pub large: Rect,
    pub throw: Rect,
}

pub(super) fn parts(area: Rect) -> Parts {
    let mut room = area;
    let shelf = room.take_left(shelf::W);
    let low = room.take_bottom(LARGE_H + 4.0);
    let large = Rect::new(low.x + 12.0, low.y, low.w - 24.0, LARGE_H);
    let throw = grips::parts(large::parts(large).side).throw;
    Parts { shelf, canvas: room, large, throw }
}

/// Where a rig is drawn on a canvas, for tests.
pub struct Laid {
    seats: seats::Seats,
    wires: wires::Wires,
}

impl Laid {
    pub(super) fn new(kind: string_engine::Kind, rig: &string_engine::Rig, canvas: Rect) -> Self {
        let cells = seats::cells(rig);
        let seats = seats::Seats::of(kind, canvas, &seats::Scale::of(canvas, &cells, Pos::default()), rig, &cells);
        Self { wires: wires::wires(&seats, rig, canvas), seats }
    }

    pub fn place(&self, place: u8) -> Option<Rect> {
        self.seats.rect(End::Box(place))
    }

    pub fn lamp(&self, place: u8) -> Option<Rect> {
        self.place(place).map(view::lamp_in)
    }

    /// Where cables leave something (`out`), or arrive at it.
    pub fn port(&self, end: End, out: bool) -> Option<Pos> {
        self.seats.port(end, out)
    }

    pub fn arrow(&self, cable: usize) -> Option<Pos> {
        self.wires.get(cable)?.as_ref().map(|wire| wire.arrow)
    }
}

/// What a page sees that has something in front of it: a pointer that is not there.
static ELSEWHERE: LazyLock<Input> = LazyLock::new(|| Input { mouse: Pos::new(-1e4, -1e4), ..Input::default() });

impl super::Page for Page {
    fn frame(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
        let at = parts(area);
        self.keep_up(ctx);
        let input = ui.input;
        if self.chooser.is_some() {
            ui.input = &ELSEWHERE;
        }
        let view = self.view(ctx, at.canvas);
        canvas::ground(ui, at.canvas, self.pan);
        self.shelf(ui, at.shelf, ctx);
        if self.chooser.is_none() {
            self.keys(ui, &view, ctx);
            self.menu(ui, &view, ctx);
        }
        self.tidy_button(ui, at.canvas, ctx);
        let lit = self.handle(ui, &view, ctx);
        // The rig may be another one by now.
        self.keep_up(ctx);
        let view = self.view(ctx, at.canvas);
        self.rest(ui, &view, ctx);
        self.grip_on = lit.handle;
        let hand = if matches!(self.hand, Hand::Cord { .. }) && self.far <= hand::PULL { Hand::Empty } else { self.hand };
        canvas::draw(ui, &view, ctx, &self.alive, self.over, &hand, &lit);
        self.large(ui, at.large, ctx);
        self.drop_grip(ui, ctx);
        self.grip_line(ui, large::parts(at.large).side, ctx);
        let carried = match self.hand {
            Hand::New { device } => model(device),
            Hand::Boxes { .. } if lit.gone => self.main.and_then(|place| ctx.doc.rig.device(place.into())),
            _ => None,
        };
        if let Some(model) = carried.filter(|_| at.canvas.contains(ui.input.mouse)) {
            canvas::ghost(ui, &model, view.scale.size(), false);
        }
        // Outside of the canvas it goes over everything.
        self.carried = carried.filter(|_| !at.canvas.contains(ui.input.mouse)).map(|model| (model, view.scale.size()));
        if let Some(cable) = lit.cable {
            canvas::target(ui, &view, cable);
        }
        ui.input = input;
        self.choose(ui, area, &view, ctx);
    }

    fn on_top(&mut self, ui: &mut Ui, ctx: &mut Ctx) {
        if let Some((model, size)) = self.carried.take() {
            canvas::ghost(ui, &model, size, true);
            let from_shelf = matches!(self.hand, Hand::New { .. });
            ctx.say(if from_shelf { "Drop it on the canvas" } else { "Let go here to take it out of the rig  \u{b7}  Esc: leave it where it was" });
        }
    }

    fn follow(&mut self, ctx: &Ctx) {
        self.alive.follow(ctx);
    }

    fn drop_all(&mut self) {
        self.hand = Hand::Empty;
        self.pulled = None;
        self.chooser = None;
        self.shelf.saving = None;
        (self.chosen, self.main) = (0, None);
        self.pan = Pos::default();
    }

    fn is_moving(&self) -> bool {
        self.alive.is_moving() || self.resting.is_some()
    }
}

impl Page {
    /// Lets go of boxes that are no longer there: undo, a preset or another window may have taken them.
    fn keep_up(&mut self, ctx: &Ctx) {
        self.chosen &= edit::all(&ctx.doc.rig);
        if !self.main.is_some_and(|place| edit::has(self.chosen, place.into())) {
            self.main = edit::each(self.chosen).next().map(|place| place as u8);
        }
        let there = |i: usize| ctx.doc.rig.cables.get(i).is_some_and(Option::is_some);
        match self.hand {
            Hand::Cord { cord } if !cord.old.is_none_or(there) => self.hand = Hand::Empty,
            Hand::Level { cable } if !there(cable) => self.hand = Hand::Empty,
            Hand::Press { place, .. } if !edit::has(edit::all(&ctx.doc.rig), place.into()) => self.hand = Hand::Empty,
            Hand::Boxes { .. } if self.chosen == 0 => self.hand = Hand::Empty,
            _ => {}
        }
    }

    fn view(&mut self, ctx: &Ctx, canvas: Rect) -> View {
        let to = seats::cells(&ctx.doc.rig);
        self.alive.walk(&to, ctx.dt);
        let moved = self.moved();
        View::new(ctx, canvas, self.pan, &self.alive.cells, moved, &mut self.ways)
    }

    /// The handle of the wheel over a box brings its sliders up after a moment.
    fn rest(&mut self, ui: &Ui, view: &View, ctx: &Ctx) {
        let over = match self.hand {
            Hand::Grip { .. } => (0..BOXES).find(|i| view.seats.boxes[*i].is_some_and(|r| r.contains(ui.input.mouse))),
            _ => None,
        };
        self.resting = over.map(|place| match self.resting {
            Some((before, time)) if usize::from(before) == place => (before, time + ctx.dt),
            _ => (place as u8, 0.0),
        });
        if let Some((place, _)) = self.resting.filter(|(_, time)| *time > REST) {
            (self.chosen, self.main) = (edit::one(place.into()), Some(place));
        }
    }

    fn tidy_button(&mut self, ui: &mut Ui, canvas: Rect, ctx: &mut Ctx) {
        let rect = tidy_button(canvas);
        if widgets::small_button(ui, Ui::id("rig-tidy"), rect, "Tidy", false) {
            self.tidy(ctx);
        }
        ctx.hover(ui, rect, "Puts every box in a good place: the dry way along the top, echoes and what else stands beside it below.");
    }

    /// The window to find a device in.
    fn choose(&mut self, ui: &mut Ui, page: Rect, view: &View, ctx: &mut Ctx) {
        let Some(mut chooser) = self.chooser.take() else { return };
        let there = if let Purpose::Instead { place } = chooser.purpose { ctx.doc.rig.device(place.into()) } else { None };
        match (chooser.purpose, there.is_some()) {
            // What it was to stand in for is gone.
            (Purpose::Instead { .. }, false) => return,
            (Purpose::Between { cable }, _) if ctx.doc.rig.cables[cable].is_none() => return,
            _ => {}
        }
        match chooser.frame(ui, page, there.as_ref()) {
            Said::Close => return,
            Said::Nothing => {}
            Said::Take { device, done } => {
                match chooser.purpose {
                    Purpose::New { at } => self.add(ctx, view, device, at, None),
                    Purpose::Between { cable } => {
                        let at = edit::middle(&ctx.doc.rig, cable).unwrap_or((3.5, 1.0));
                        self.add(ctx, view, device, at, Some(cable));
                    }
                    Purpose::Wire { cord, at } => self.add_wired(ctx, view, device, at, cord),
                    Purpose::Instead { place } => {
                        ctx.edit_rig("Exchange box", |b| edit::in_order(b, |b| b.exchange(place.into(), device)));
                    }
                }
                if done {
                    return;
                }
            }
        }
        self.chooser = Some(chooser);
    }
}

pub(super) fn tidy_button(canvas: Rect) -> Rect {
    Rect::new(canvas.right() - 62.0, canvas.y + 10.0, 50.0, 22.0)
}
