//! The stage: the instrument itself is the control. Its strings swing as the engine's do, and what plays
//! them, stops them, damps them and listens to them is dragged where it is to be.

mod board;
mod body;
mod curtain;
mod hand;
mod motion;
mod mouse;
mod pickups;
mod strings;

use crate::editor::Ctx;
pub use board::Board;
pub use curtain::{knob, tab_at};
pub use hand::{rests, tool_name};
pub use pickups::name_of;

use curtain::{Frame, Palm};
use hand::Hand;
use motion::Motion;
use mouse::Mouse;
use pickups::{Microphone, Pickups};
use string_engine::player::styles::manner;
use string_engine::Kind;
use ui_kit::{Align, Rect, Text, Ui};

pub struct Stage {
    kind: Kind,
    motion: Motion,
    mouse: Mouse,
    /// Where the left hand is on the neck, in frets.
    neck: f32,
}

impl Stage {
    pub fn new(kind: Kind) -> Self {
        Self { kind, motion: Motion::default(), mouse: Mouse::default(), neck: 1.0 }
    }

    pub fn follow(&mut self, ctx: &Ctx) {
        self.motion.follow(&ctx.tel, ctx.playing, manner(ctx.kind, ctx.tel.style), ctx.dt);
        self.mouse.follow(ctx);
        // The lowest finger that is down.
        let fingers = ctx.tel.strings.iter().filter(|s| s.held && s.fret >= 0.6 && s.fret.is_finite());
        let lowest = fingers.map(|s| s.fret).fold(f32::MAX, f32::min);
        if ctx.playing && lowest < 40.0 {
            self.neck += (lowest - self.neck) * (1.0 - (-9.0 * ctx.dt).exp());
        }
    }

    pub fn is_moving(&self) -> bool {
        self.motion.is_moving() || self.mouse.is_late()
    }

    /// Whatever it holds down comes up.
    pub fn drop_all(&mut self) {
        self.mouse.let_go();
    }

    pub fn frame(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
        let b = &Board::new(self.kind, area);
        let frets = mouse::has_frets(ctx);
        // What is in front is asked first; what has the pointer keeps it from all that is behind.
        let palm = Palm::touch(ui, b, ctx, true);
        let mut free = !palm.hot();
        let hand = Hand::touch(ui, b, ctx, free);
        free &= !hand.hot();
        let frame = Frame::touch(ui, b, ctx, self.neck, free);
        free &= !frame.hot();
        let (mut pickups, mut microphone) = (None, None);
        if self.kind == Kind::Upright {
            let it = Microphone::touch(ui, b, ctx, free);
            free &= !it.hot();
            microphone = Some(it);
        } else {
            let it = Pickups::touch(ui, b, ctx, free);
            free &= !it.hot(ui);
            pickups = Some(it);
        }
        self.mouse.touch(ui, b, ctx, free || self.mouse.is_down(), frets);

        let t = ui.theme;
        ui.p.still("stage", area, u64::from(frets), |p| body::paint(p, b, t, frets));
        if let Some(pickups) = &pickups {
            pickups.paint(ui, b, ctx);
        }
        frame.paint(ui);
        let place = ctx.tel.place;
        let struck = if place.is_finite() { board::NUT + (board::BRIDGE - board::NUT) * place.clamp(0.0, 0.99) } else { hand.home.x };
        strings::paint(&mut ui.p, b, &self.motion, struck, t);
        strings::fingers(ui, b, &self.motion, ctx, frets);
        palm.paint(ui, b, ctx);
        if let Some(pickups) = &pickups {
            pickups.words(ui, b, ctx);
        }
        if let Some(microphone) = &microphone {
            microphone.paint(ui, b, ctx);
        }
        hand.paint(ui, b, &self.motion, ctx, struck);
        if free && b.strings().contains(ui.input.mouse) && ctx.hovering(ui, area) {
            self.ghost(ui, b, frets);
        }
        palm.typed(ui, ctx);
        hand.typed(ui, ctx);
        frame.typed(ui, ctx);
        if let Some(pickups) = &pickups {
            pickups.typed(ui, ctx);
        }
        if let Some(microphone) = &microphone {
            microphone.typed(ui, ctx);
        }
    }

    /// A ring where a click would stop the string, with the note.
    fn ghost(&self, ui: &mut Ui, b: &Board, frets: bool) {
        let t = ui.theme;
        let Some((at, key)) = mouse::ghost(b, ui.input.mouse, frets) else { return };
        let on = self.mouse.at().is_some();
        ui.p.circle(at, 12.0, t.bg.alpha(0.85));
        ui.p.circle_stroke(at, 12.0, if on { 2.4 } else { 1.4 }, t.text.alpha(if on { 1.0 } else { 0.75 }));
        ui.p.text(at, &mouse::name(key), Text::new(10.0, t.text).bold().align(Align::Center));
    }
}
