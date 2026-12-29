//! The machine view (F4): machines as boxes, cables between them, and a panel for what is selected.
//!
//! * [`plane`]: where boxes and cables are in pixels, what is under the pointer, which box lies next to which.
//! * `draw`, `keys`, `mouse`, `commands`: the plane on the screen and what one does there.
//! * `inspector`: the panel at the right, as a list of lines, with the pictures of a cable.
//! * `popup`, `connect`, `add`: menus, lists to choose from, new cables and new machines.
//! * `levels`, `signal`, `numbers`, `strip`, `trace`, `curve`: what moves, and how it is drawn.
//! * `graph`: changes of the song that take several of hum-song's steps.

mod add;
mod commands;
mod connect;
mod curve;
mod draw;
mod graph;
mod inspector;
mod keys;
mod levels;
mod mouse;
mod numbers;
mod plane;
mod popup;
mod signal;
mod strip;
mod text;
mod trace;

use add::Working;
use connect::Connect;
use hum_link::{Happened, Point};
use hum_screen::input::{KeyEvent, MouseEvent};
use hum_screen::{Align, Border, Cells, Color, Screen};
use hum_song::{CableKind, MachineId, ParamTarget, Song};
use hum_ui::{Ctx, Held, HelpLine, View};
use inspector::{Panel, Selected};
use levels::Levels;
use mouse::Drag;
use numbers::Numbers;
use plane::Plane;
use popup::{Input, Popup};
use signal::Signal;
use strip::Strip;
use trace::Trace;

/// The slot of the engine's watches that this view uses.
const SLOT: usize = 0;

/// Which half of the view the keys go to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Zone {
    #[default]
    Plane,
    Panel,
}

/// The machine view.
/// Columns that are left of the panel when it is folded.
const FOLDED: i32 = 3;

#[derive(Default)]
pub struct MachinesView {
    plane: Plane,
    /// How high a line of text was in the last drawing: the letters may be tall or square.
    line: i32,
    /// The boxes have been brought into sight once.
    placed: bool,
    /// The song that was drawn last, by its revision, and whether all of its boxes were in sight.
    drawn: (u64, bool),
    focus: Zone,
    /// Only a strip of the panel is there, and the boxes have the window.
    folded: bool,
    /// How large the plane was in the last drawing.
    size: (i32, i32),
    panel: Panel,
    popup: Option<Popup>,
    connect: Option<Connect>,
    drag: Drag,
    working: Option<Working>,
    held: Held,
    clipboard: String,
    levels: Levels,
    signal: Signal,
    numbers: Numbers,
    strip: Strip,
    trace: Trace,
    /// The cable that the pictures show, or the master.
    watched: Option<Selected>,
    heard: Vec<[f32; 2]>,
}

impl MachinesView {
    pub fn new() -> Self {
        Self::default()
    }

    /// The keys go to the panel, which opens for them.
    fn to_panel(&mut self) {
        (self.focus, self.folded) = (Zone::Panel, false);
    }

    fn fold(&mut self) {
        self.folded = !self.folded;
        self.focus = Zone::Plane;
    }

    /// The cell of the screen's text under a pixel.
    fn cell(&self, x: i32, y: i32) -> (i32, i32) {
        (x / 8, y / self.line.max(1))
    }

    /// What is selected. There is always something: the master, if nothing else.
    fn selected(&self, ctx: &Ctx) -> Selected {
        let song = ctx.song();
        match ctx.session.cable.filter(|id| song.cable(*id).is_some()) {
            Some(id) => Selected::Cable(id),
            None => self.base(ctx),
        }
    }

    /// The selected box, also while one of its cables is selected.
    fn base(&self, ctx: &Ctx) -> Selected {
        let song = ctx.song();
        let id = ctx.session.machine.filter(|id| song.machine(*id).is_some());
        Selected::Machine(id.unwrap_or(song.master().id))
    }

    fn select_machine(&mut self, ctx: &mut Ctx, id: MachineId) {
        (ctx.session.machine, ctx.session.cable) = (Some(id), None);
        if let Some(number) = graph::number_of(ctx.song(), id) {
            ctx.session.instrument = number;
        }
        if let Some(place) = ctx.song().machine(id).map(|m| m.place).filter(|_| self.placed) {
            self.plane.reveal(place);
        }
    }

    /// Listens to the cable that is selected, or to the master, and to nothing else.
    fn watch(&mut self, ctx: &mut Ctx, song: &Song, selected: Selected) {
        let cable = if let Selected::Cable(id) = selected { song.cable(id) } else { None };
        let point = match cable {
            Some(cable) => matches!(cable.kind, CableKind::Audio { .. }).then_some(Point::Cable(cable.id)),
            None => (selected == Selected::Machine(song.master_id())).then_some(Point::Master),
        };
        let watched = (cable.is_some() || point.is_some()).then_some(selected);
        if self.watched != watched {
            self.watched = watched;
            self.signal.clear();
            self.numbers.clear();
            self.strip.clear();
            self.trace.clear();
            ctx.link().watch(SLOT, point);
        }
        self.levels.listen(song, ctx.ws.link(), cable.map(|c| c.id), ctx.now);
        if point.is_some() {
            self.heard.clear();
            let link = ctx.ws.link();
            link.scope(SLOT, &mut self.heard);
            let status = link.status();
            self.signal.feed(&self.heard, status.sample_rate);
            self.numbers.feed(&self.heard, &status, link.scope_lost(SLOT));
        }
        match cable.map(|c| &c.kind) {
            Some(CableKind::Notes { .. }) => self.strip.feed(&self.levels.notes, ctx.now),
            Some(CableKind::Control { knob, transfer, .. }) => {
                let from = cable.map_or(song.master_id(), |c| c.from);
                let input = levels::knob_now(song, ctx.ws.link(), ParamTarget { machine: from, param: *knob }).unwrap_or(0.0) as f32;
                self.trace.feed(ctx.now, input, transfer.at(input));
            }
            _ => {}
        }
    }
}

impl View for MachinesView {
    fn title(&self) -> &'static str {
        "Machines"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        self.line = screen.font().height();
        self.work(ctx);
        let song = ctx.song().clone();
        let selected = self.selected(ctx);
        if self.connect.is_some_and(|c| song.machine(c.from).is_none() || c.to.is_some_and(|to| song.machine(to).is_none())) {
            self.connect = None;
        }
        let wide = if area.cols >= 180 { 60 } else { 52 };
        let (left, panel) = area.split_right(if self.folded { FOLDED } else { wide.min(area.cols / 2) });
        let (head, rest) = left.split_top(1);
        let (plane, foot) = rest.split_bottom(1);
        self.plane.area = screen.rect_of(plane);
        if !self.placed {
            self.placed = true;
            self.show_all(&song);
        }
        let size = (plane.cols, plane.rows);
        if std::mem::replace(&mut self.size, size) != size {
            // With another size of the window or the panel one goes on seeing what one saw.
            match self.place_of_selected(&song, ctx) {
                _ if self.drawn.1 => self.show_all(&song),
                Some(place) => self.plane.reveal(place),
                None => {}
            }
        }
        // The layout moves boxes when machines come and go. If one saw all of them, one goes on seeing all.
        if song.tidy && self.drawn.1 && self.drawn.0 != ctx.ws.revision() && !self.plane.holds(&song) {
            self.show_all(&song);
        }
        self.drawn = (ctx.ws.revision(), self.plane.holds(&song));
        self.watch(ctx, &song, selected);

        self.draw_plane(ctx, screen, &song, selected);
        self.draw_head(ctx, screen, head, &song);
        self.draw_foot(ctx.theme, screen, foot);
        if self.folded {
            self.draw_folded(ctx.theme, screen, panel);
        } else {
            self.draw_panel(ctx, screen, panel, selected);
        }
        if let Some(popup) = &mut self.popup {
            popup.draw(screen, ctx.theme);
        }
        if let Some(working) = &mut self.working {
            let text = working.text();
            let cells = area.centered(text.chars().count() as i32 + 8, 3);
            screen.fill_cells(cells, ' ', ctx.theme.text, ctx.theme.panel);
            screen.frame(cells, Border::Double, None, ctx.theme.accent, ctx.theme.panel);
            screen.print_in(cells.inset(1), Align::Center, &text, ctx.theme.text, Color::NONE);
            working.drawn = true;
        }
    }

    fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        self.answer(ctx, Input::Key(event)) || self.on_key(ctx, event)
    }

    fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, _area: Cells) -> bool {
        if self.answer(ctx, Input::Mouse(event)) {
            return true;
        }
        if self.mouse_over_panel(ctx, event) || self.panel.is_held() {
            let selected = self.selected(ctx);
            return self.panel_mouse(ctx, event, selected);
        }
        self.plane_mouse(ctx, event)
    }

    fn happened(&mut self, _ctx: &mut Ctx, what: &Happened) {
        if let Happened::ShapeChanged(_) | Happened::StateChanged(_) = what {
            self.panel.forget_sounds();
        }
    }

    fn help(&self) -> Vec<HelpLine> {
        commands::help()
    }

    fn enter(&mut self, ctx: &mut Ctx) {
        // The box of the instrument that the other views work with, unless one was chosen here before.
        if ctx.session.machine.is_none() {
            ctx.session.machine = ctx.song().instrument(ctx.session.instrument).map(|i| i.machine);
        }
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        self.held.release_all(ctx.ws.link());
        ctx.link().watch(SLOT, None);
        self.watched = None;
        (self.connect, self.popup, self.drag) = (None, None, Drag::None);
    }

    fn captures_keys(&self) -> bool {
        self.popup.is_some()
    }

    fn close_menu(&mut self) -> bool {
        let chooses = matches!(&self.popup, Some(popup) if !matches!(popup, Popup::Type(..)));
        if chooses {
            self.popup = None;
        }
        chooses
    }

    /// Levels move all the time.
    fn lively(&self, _ctx: &Ctx) -> bool {
        true
    }
}
