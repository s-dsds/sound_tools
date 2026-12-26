//! The editor window: one frame and its pages, for four instruments and an effect.
//!
//! The frame is always there: the bar at the top ([`top`]), the one at the bottom ([`bottom`], [`keys`])
//! and, over the page when it is asked for, the presets ([`presets`]). Between the bars is one page.
//!
//! The seam between them:
//! - A page is a struct in a folder of its own ([`play`], [`rig`], [`groove`]) that is a [`Page`]. It knows
//!   nothing of the frame or of the other pages; what it remembers between frames is its own.
//! - It draws into the `area` it is given, edge to edge ([`MARGIN`] is where the bars begin their text).
//! - All it needs from outside is in [`Ctx`]: the sound and the ways to change it, the engine's report,
//!   the look, the controls of parameters ([`control`]), hints and notices. Shapes and buttons that know no
//!   parameters are in [`widgets`].
//! - Parameters change through the controls, or [`Ctx::grab`], [`Ctx::drag`], [`Ctx::let_go`], so that the host
//!   can record them; the rig through [`Ctx::edit_rig`]; patterns through [`Ctx::change`].
//! - The frame ends every gesture when the button goes up, and calls [`Page::drop_all`] when the sound in the
//!   hand is gone. Keys that only a page wants it claims in each of its frames (`ui.own_keys`,
//!   `ui.own_shortcuts`), and reads with [`Ctx::key`] and [`Ctx::shortcut`].
//! - Nothing is drawn unless something changed: a page that moves by itself says so ([`Page::is_moving`]).

mod bottom;
mod control;
mod ctx;
mod desk;
mod groove;
mod keys;
mod play;
mod presets;
mod rig;
pub mod spots;
mod top;
mod widgets;

pub use ctx::Ctx;
pub use desk::Laid as OnDesk;
pub use rig::Laid;

use crate::core::Core;
use crate::looks::Look;
use std::sync::Arc;
use string_engine::params::PARAMS;
use string_engine::{Kind, Telemetry};
use ui_kit::{App, Key, Rect, Shortcut, Ui};

pub const WIDTH: f32 = 1240.0;
pub const HEIGHT: f32 = 780.0;
const TOP_H: f32 = 52.0;
/// Between the page and the bar under it.
const GAP: f32 = 8.0;
/// Free at both sides of what is no stage.
pub const MARGIN: f32 = 20.0;

/// What fills the window between the two bars.
pub trait Page {
    /// Draws the page and does what the pointer asks for.
    fn frame(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx);

    /// Draws what is in front of the bars too: something that is dragged out of the page.
    fn on_top(&mut self, _ui: &mut Ui, _ctx: &mut Ctx) {}

    /// The engine's news, before every frame and whichever page is shown: for light that fades, and
    /// what counts strokes. `ctx.dt` is the time since the last call.
    fn follow(&mut self, _ctx: &Ctx) {}

    /// What is in the hand was for a sound that is gone: forget drags and what is half typed.
    fn drop_all(&mut self) {}

    /// Something still moves without the engine sounding: the page is drawn 30 times a second.
    fn is_moving(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Play,
    Rig,
    Groove,
    /// Of the effect: the pads, and the rig to play on.
    Desk,
}

impl Tab {
    pub const ALL: [Self; 4] = [Self::Play, Self::Rig, Self::Groove, Self::Desk];

    /// The pages of a window. The first one is there when it opens.
    pub const fn of(kind: Kind) -> &'static [Self] {
        if kind.is_effect() { &[Self::Desk, Self::Rig] } else { &[Self::Play, Self::Rig, Self::Groove] }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Play => "Play",
            Self::Rig => "Rig",
            Self::Groove => "Groove",
            Self::Desk => "Desk",
        }
    }

    const fn hint(self) -> &'static str {
        match self {
            Self::Play => "The instrument, and how it is played.",
            Self::Rig => "The amps and effects behind it, and how they are wired.",
            Self::Groove => "The pattern the player plays while you hold a key or a chord.",
            Self::Desk => "The sound on its way through the boxes, and the pads: to play a mix on.",
        }
    }
}

/// Where a page would like to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Page(Tab),
    Presets,
}

struct Areas {
    top: Rect,
    page: Rect,
    bottom: Rect,
}

fn areas(bounds: Rect, kind: Kind) -> Areas {
    let mut page = bounds;
    let top = page.take_top(TOP_H);
    let bottom = page.take_bottom(bottom::height(kind));
    page.take_bottom(GAP);
    Areas { top, page, bottom }
}

pub struct Editor {
    ctx: Ctx,
    tab: Tab,
    /// Not in an effect: it has no strings.
    play: Option<play::Page>,
    /// Only in an effect.
    desk: Option<Box<desk::Desk>>,
    rig: rig::Page,
    groove: groove::Page,
    browser: Option<Box<presets::Browser>>,
    level: top::Level,
    wheels: bottom::Wheels,
    /// The slot the open menu is for.
    slot_menu: usize,
    /// The revision of the sound that was drawn, and which loaded sound it was.
    revision: Option<u64>,
    sound: u64,
    /// The parameter values drawn last.
    drawn: Vec<u64>,
}

impl Editor {
    pub fn new(core: Arc<Core>, look: &'static Look) -> Self {
        let kind = core.kind();
        Self {
            tab: Tab::of(kind)[0],
            play: (!kind.is_effect()).then(|| play::Page::new(kind)),
            desk: kind.is_effect().then(Box::default),
            rig: rig::Page::default(),
            groove: groove::Page::default(),
            browser: None,
            level: top::Level::default(),
            wheels: bottom::Wheels::default(),
            slot_menu: 0,
            revision: None,
            sound: core.sound_id(),
            drawn: vec![0; PARAMS],
            ctx: Ctx::new(core, look),
        }
    }

    /// Shows a page, if this window has it.
    pub fn show(&mut self, tab: Tab) {
        if Tab::of(self.ctx.kind).contains(&tab) {
            self.tab = tab;
        }
        self.browser = None;
    }

    /// Opens or closes the presets.
    pub fn show_presets(&mut self, open: bool) {
        self.browser = open.then(|| Box::new(presets::Browser::new(&self.ctx)));
    }

    /// For development snapshots: watches what an engine told, a report every `dt` seconds, and shows the
    /// last moment of it from then on.
    pub fn rehearse(&mut self, told: &[Telemetry], dt: f32) {
        self.ctx.hold = true;
        for tel in told {
            self.ctx.tel = *tel;
            self.ctx.playing = ctx::sounds(tel);
            self.ctx.time += f64::from(dt);
            self.ctx.dt = dt;
            self.level.follow(tel.peak, self.ctx.time, dt);
            self.follow();
        }
        if let Some(last) = told.last() {
            self.ctx.core.store_telemetry(last);
        }
    }

    /// The page that is shown.
    fn page(&mut self) -> (&mut dyn Page, &mut Ctx) {
        let page: &mut dyn Page = match (self.tab, &mut self.play, &mut self.desk) {
            (Tab::Play, Some(play), _) => play,
            (Tab::Desk, _, Some(desk)) => &mut **desk,
            (Tab::Groove, ..) => &mut self.groove,
            _ => &mut self.rig,
        };
        (page, &mut self.ctx)
    }

    /// All there are.
    fn pages(&mut self) -> (impl Iterator<Item = &mut dyn Page>, &mut Ctx) {
        let play = self.play.as_mut().map(|play| play as &mut dyn Page);
        let desk = self.desk.as_mut().map(|desk| &mut **desk as &mut dyn Page);
        let others: [&mut dyn Page; 2] = [&mut self.rig, &mut self.groove];
        (play.into_iter().chain(desk).chain(others), &mut self.ctx)
    }

    fn follow(&mut self) {
        let (pages, ctx) = self.pages();
        pages.for_each(|page| page.follow(ctx));
    }

    /// Everything in the hand was for a sound that is gone: puts it down where it is.
    fn drop_all(&mut self) {
        let (pages, ctx) = self.pages();
        pages.for_each(Page::drop_all);
        ctx.drop_all();
    }

    fn refresh(&mut self, ui: &mut Ui) {
        self.revision = Some(self.ctx.core.revision());
        self.ctx.refresh(ui);
        let sound = self.ctx.core.sound_id();
        if self.sound != sound {
            self.sound = sound;
            self.drop_all();
            ui.cancel_drag();
        }
        let peaks = self.ctx.core.take_peaks();
        if !self.ctx.hold {
            self.level.follow(peaks, self.ctx.time, self.ctx.dt);
        }
        for (drawn, i) in self.drawn.iter_mut().zip(0..) {
            *drawn = self.ctx.core.params.get(i).to_bits();
        }
        self.follow();
    }

    fn shortcuts(&mut self, ui: &Ui) {
        let undo = Ctx::shortcut(ui, 'z');
        if undo && !ui.input.shift {
            self.ctx.undo(true);
        } else if undo || Ctx::shortcut(ui, 'y') {
            self.ctx.undo(false);
        }
        if self.browser.is_some() && Ctx::key(ui, Key::Escape) {
            self.browser = None;
        }
    }

    /// Something moves by itself. `poll` then has a frame drawn 30 times a second, which looks
    /// smooth and costs a laptop half of what every refresh of the screen would.
    fn animating(&mut self) -> bool {
        let moving = self.browser.is_none() && self.page().0.is_moving();
        !self.ctx.hold && (self.ctx.playing || self.level.shown > 0.0 || moving)
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // The window is closing in the middle of something: its end will never come.
        self.drop_all();
        self.release_bend();
        let core = &self.ctx.core;
        core.release_pointer();
        core.let_ring();
        core.end_gestures();
    }
}

impl App for Editor {
    fn own_keys(&self) -> &'static [Shortcut] {
        Shortcut::UNDO_AND_REDO
    }

    fn poll(&mut self) -> bool {
        let moves = self.animating();
        let core = &self.ctx.core;
        let tel = core.telemetry.load();
        self.revision != Some(core.revision())
            || ((ctx::sounds(&tel) || ctx::sounds(&self.ctx.tel)) && tel != self.ctx.tel)
            || moves
            || self.drawn.iter().zip(0..).any(|(drawn, i)| core.params.get(i).to_bits() != *drawn)
            || self.ctx.notice.as_ref().is_some_and(|notice| notice.until < self.ctx.time + 0.05)
            || self.level.clipped.is_some()
    }

    fn frame(&mut self, ui: &mut Ui) {
        ui.theme = &self.ctx.look.theme;
        ui.p.rect(ui.bounds, ui.theme.bg);
        self.refresh(ui);
        self.shortcuts(ui);
        let at = areas(ui.bounds, self.ctx.kind);
        self.top_bar(ui, at.top);
        if self.browser.is_some() {
            self.presets(ui, at.page);
        } else {
            let (page, ctx) = self.page();
            page.frame(ui, at.page, ctx);
            match self.ctx.wish.take() {
                Some(Wish::Page(tab)) => self.show(tab),
                Some(Wish::Presets) => self.show_presets(true),
                None => {}
            }
        }
        self.bottom_bar(ui, at.bottom);
        if self.browser.is_none() {
            let (page, ctx) = self.page();
            page.on_top(ui, ctx);
        }
        self.hint_line(ui, at.bottom);
        if self.ctx.typing.as_ref().is_some_and(|typing| !typing.seen) {
            self.ctx.typing = None;
        }
        // Nothing holds the button any more: whatever was being dragged has ended, even if the
        // control it was on is no longer there to notice.
        if !ui.input.down {
            self.release_bend();
            if self.ctx.core.pointer_key().is_some() {
                self.ctx.core.release_pointer();
            }
            self.ctx.button_up(ui.editing_text());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::looks;
    use plugin_kit::Edit;
    use string_engine::params::{rig as throw, RIG};

    #[test]
    fn the_bars_and_the_page_fill_the_window_without_overlapping() {
        for (kind, h) in [(Kind::Roots, 580.0), (Kind::Dubwise, 696.0)] {
            let a = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT), kind);
            assert_eq!((a.top.y, a.top.bottom(), a.bottom.bottom()), (0.0, a.page.y, HEIGHT));
            assert_eq!(a.page.bottom() + GAP, a.bottom.y);
            assert_eq!((a.page.w, a.page.h), (1240.0, h));
        }
    }

    fn editor(kind: Kind) -> (Arc<Core>, Editor) {
        let core = Core::with_folder(kind, None);
        (core.clone(), Editor::new(core, looks::of(kind)))
    }

    #[test]
    fn closing_the_window_lets_go_of_everything() {
        let (core, mut editor) = editor(Kind::Roots);
        core.pitch_bend(0.7);
        editor.wheels.bend = 0.7;
        core.press_pointer(40, 1.0);
        core.hold_keys(&[33]);
        let throw = RIG.at(throw::THROW);
        editor.ctx.grab(throw);
        core.param_edit(throw, Edit::Value(1.0));
        editor.ctx.momentary = Some(throw);
        drop(editor);
        let mut commands = Vec::new();
        core.take_commands(&mut commands);
        use crate::core::Command::*;
        for end in [Bend(0.0), NoteOff(40), LetRing] {
            assert!(commands.contains(&end), "{end:?} in {commands:?}");
        }
        assert!(core.params.get(throw) == 0.0 && !core.is_holding() && core.pointer_key().is_none());
        assert!(!core.can_undo(), "a throw leaves nothing to undo");
        core.shutdown();
    }

    #[test]
    fn a_new_sound_takes_the_old_one_out_of_the_hand() {
        let (core, mut editor) = editor(Kind::Wacka);
        editor.ctx.grab(3);
        editor.ctx.begin_gesture();
        editor.ctx.momentary = Some(RIG.at(throw::THROW));
        editor.ctx.typing = Some(control::Typing { index: 3, text: String::new(), seen: true });
        editor.groove.name = Some("x".into());
        editor.groove.drag = Some(groove::Drag::Length(1));
        editor.drop_all();
        let ctx = &editor.ctx;
        assert!(ctx.in_hand.is_empty() && !ctx.gesture && ctx.momentary.is_none() && ctx.typing.is_none());
        assert!(editor.groove.name.is_none() && editor.groove.drag.is_none());
        core.shutdown();
    }

    #[test]
    fn a_window_at_rest_asks_for_no_frames() {
        let (core, mut editor) = editor(Kind::Upright);
        assert!(editor.poll(), "the first frame");
        editor.revision = Some(core.revision());
        (0..PARAMS).for_each(|i| editor.drawn[i] = core.params.get(i).to_bits());
        assert!(!editor.poll());
        core.param_set(crate::params::VOLUME, -20.0);
        assert!(editor.poll());
        core.shutdown();
    }
}
