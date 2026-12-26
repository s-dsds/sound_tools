//! What every part of the window works with: the sound and the ways to change it, the engine's report,
//! what the user holds, and what the window says.

use super::control::{Turn, Typing};
use crate::core::{Core, Nudge};
use crate::looks::Look;
use plugin_kit::Edit;
use std::sync::Arc;
use string_engine::params::{groove, GROOVE};
use string_engine::patch::{Groove, GROOVES};
use string_engine::rig::{names, End};
use string_engine::{Board, Kind, Patch, Telemetry};
use ui_kit::{Key, Pos, Rect, Ui};

/// How long a message stays, in seconds.
const NOTICE_SECONDS: f64 = 6.0;
/// Without news from the engine for this long, nothing plays any more.
const STALE_SECONDS: f64 = 0.25;

/// A message at the bottom.
pub(super) struct Notice {
    pub text: String,
    pub error: bool,
    pub until: f64,
}

/// Lent to a page for each frame.
pub struct Ctx {
    pub core: Arc<Core>,
    pub kind: Kind,
    pub look: &'static Look,
    /// The rig, the patterns and the names, as they are now. Not the values: for those there is
    /// [`Ctx::value`].
    pub doc: Arc<Patch>,
    /// The engine's last report. What moves in it is only to be shown while [`Ctx::playing`].
    pub tel: Telemetry,
    /// Something sounds, and the engine reports.
    pub playing: bool,
    /// Seconds since the window opened, and since the last frame.
    pub time: f64,
    pub dt: f32,
    /// A pattern that was copied.
    pub copied: Option<Box<Groove>>,
    pub(super) hint: String,
    pub(super) notice: Option<Notice>,
    heard_at: f64,
    /// Take the last report for a living one (development snapshots).
    pub(super) hold: bool,
    /// An undo gesture is open.
    pub(super) gesture: bool,
    /// Parameters whose gesture with the host is open.
    pub(super) in_hand: Vec<usize>,
    pub(super) turn: Option<Turn>,
    /// How far a dot in the hand is from the pointer.
    pub(super) off: Pos,
    pub(super) typing: Option<Typing>,
    /// A parameter that is on while the button is down.
    pub(super) momentary: Option<usize>,
    /// The page asks for another one.
    pub(super) wish: Option<super::Wish>,
}

/// Whether the engine's report is of something that sounds or moves.
pub(super) fn sounds(tel: &Telemetry) -> bool {
    tel.groove.is_some() || tel.strings.iter().any(|s| s.held || s.level > 1e-3) || tel.peak.iter().chain(&tel.input).any(|p| *p > 1e-4)
}

impl Ctx {
    pub(super) fn new(core: Arc<Core>, look: &'static Look) -> Self {
        Self {
            kind: core.kind(),
            look,
            doc: core.doc(),
            tel: Telemetry::default(),
            playing: false,
            time: 0.0,
            dt: 0.0,
            copied: None,
            hint: String::new(),
            notice: None,
            heard_at: f64::NEG_INFINITY,
            hold: false,
            gesture: false,
            in_hand: Vec::new(),
            turn: None,
            off: Pos::default(),
            typing: None,
            momentary: None,
            wish: None,
            core,
        }
    }

    /// Takes in what is new at the start of a frame.
    pub(super) fn refresh(&mut self, ui: &Ui) {
        // A snapshot stands still at the moment it was rehearsed up to.
        self.dt = if self.hold { 0.0 } else { ui.input.dt.clamp(0.0, 0.5) };
        if !self.hold {
            self.time = ui.input.time;
        }
        self.reload();
        let tel = self.core.telemetry.load();
        if tel != self.tel {
            self.tel = tel;
            self.heard_at = self.time;
        }
        self.playing = sounds(&self.tel) && (self.hold || self.time - self.heard_at < STALE_SECONDS);
        if self.notice.as_ref().is_some_and(|notice| notice.until < self.time) {
            self.notice = None;
        }
        self.hint.clear();
        if let Some(typing) = &mut self.typing {
            typing.seen = false;
        }
    }

    // ---- the sound ----------------------------------------------------------------------------

    /// The rig with its knobs as they stand now.
    pub fn board(&self) -> Board {
        self.core.board()
    }

    /// Changes patterns and names, as one undo step or part of the open gesture, and sees the result at
    /// once. Rigs are for [`Ctx::edit_rig`].
    pub fn change<R>(&mut self, edit: impl FnOnce(&mut Patch) -> R) -> R {
        let result = self.core.edit(edit);
        self.reload();
        result
    }

    /// The same for one small change of `what`: several in a row are one undo step.
    pub fn nudge<R>(&mut self, what: Nudge, edit: impl FnOnce(&mut Patch) -> R) -> R {
        let result = self.core.nudge(what, edit);
        self.reload();
        result
    }

    /// Changes the rig: see [`Core::edit_rig`].
    pub fn edit_rig<R>(&mut self, label: &'static str, edit: impl FnOnce(&mut Board) -> R) -> R {
        let result = self.core.edit_rig(label, edit);
        self.reload();
        result
    }

    /// See [`Core::nudge_rig`].
    pub fn nudge_rig<R>(&mut self, what: Nudge, label: &'static str, edit: impl FnOnce(&mut Board) -> R) -> R {
        let result = self.core.nudge_rig(what, label, edit);
        self.reload();
        result
    }

    pub fn undo(&mut self, back: bool) {
        if back {
            self.core.undo();
        } else {
            self.core.redo();
        }
        self.reload();
    }

    pub(super) fn reload(&mut self) {
        self.doc = self.core.doc();
    }

    /// Everything until [`Ctx::end_gesture`] is one undo step. It ends by itself when the button goes up.
    pub fn begin_gesture(&mut self) {
        if !self.gesture {
            self.core.begin_gesture();
            self.gesture = true;
        }
    }

    pub fn end_gesture(&mut self) {
        if self.gesture {
            self.core.end_gesture();
            self.gesture = false;
        }
    }

    /// What an end of a cable is called.
    pub fn end_name(&self, end: End) -> String {
        match end {
            End::Input(1) => if self.kind == Kind::Upright { "Mic" } else { "Direct" }.to_owned(),
            End::Input(_) => if self.kind.is_effect() { "In" } else { "Strings" }.to_owned(),
            End::Box(place) => names::box_name(&self.doc.rig, place.into()).unwrap_or_default(),
            End::Output => "Out".to_owned(),
        }
    }

    // ---- parameters in the hand ---------------------------------------------------------------

    /// The user takes hold of parameter `index`, by some drawing of it: the host hears of it until
    /// [`Ctx::let_go`], which comes by itself when the button goes up. Any number may be held at once.
    pub fn grab(&mut self, index: usize) {
        if self.core.in_use(index) && !self.in_hand.contains(&index) {
            self.core.param_edit(index, Edit::Begin);
            self.in_hand.push(index);
        }
    }

    /// Moves a parameter that is held to a value.
    pub fn drag(&mut self, index: usize, value: f64) {
        if value != self.value(index) {
            self.core.param_edit(index, Edit::Value(value));
        }
    }

    pub fn let_go(&mut self) {
        for index in self.in_hand.drain(..) {
            self.core.param_edit(index, Edit::End);
        }
    }

    /// The button is up: whatever was held has ended, also if what it was held by is gone.
    pub(super) fn button_up(&mut self, typing: bool) {
        self.turn = None;
        self.release_momentary();
        self.let_go();
        if !typing {
            self.end_gesture();
        }
    }

    /// Everything in the hand was for a sound that is gone: puts it down where it is.
    pub(super) fn drop_all(&mut self) {
        self.typing = None;
        self.button_up(false);
    }

    pub(super) fn release_momentary(&mut self) {
        if let Some(index) = self.momentary.take() {
            self.drag(index, 0.0);
            self.let_go();
        }
    }

    // ---- what the window says -----------------------------------------------------------------

    /// The pointer is over `rect`, and nothing is in front of it.
    pub fn hovering(&self, ui: &Ui, rect: Rect) -> bool {
        ui.input.mouse_in && rect.contains(ui.input.mouse) && !ui.menu_is_open()
    }

    /// Explains something in the hint line while the pointer is over `rect`, unless a parameter is being
    /// turned. The last one to speak in a frame is heard: large areas first, what lies in them after.
    pub fn hover(&mut self, ui: &Ui, rect: Rect, hint: &str) {
        if self.turn.is_none() && self.hovering(ui, rect) {
            hint.clone_into(&mut self.hint);
        }
    }

    /// Says something in the hint line in this frame, whatever the pointer is over.
    pub fn say(&mut self, hint: impl Into<String>) {
        self.hint = hint.into();
    }

    /// A message that stays for a few seconds.
    pub fn notify(&mut self, text: impl Into<String>, error: bool) {
        self.notice = Some(Notice { text: text.into(), error, until: self.time + NOTICE_SECONDS });
    }

    /// `key` was pressed, and not into a text field, for a menu or in the middle of a drag. The host keeps
    /// it unless the page asks for it (`ui.own_keys`).
    pub fn key(ui: &Ui, key: Key) -> bool {
        ui.input.key(key) && !ui.editing_text() && !ui.menu_is_open() && !ui.is_dragging()
    }

    /// The same for a letter with Ctrl; whether Shift is down with it is in `ui.input`. The host keeps it
    /// unless the page asks for it (`ui.own_shortcuts`).
    pub fn shortcut(ui: &Ui, letter: char) -> bool {
        ui.input.ctrl && Self::key(ui, Key::Char(letter))
    }

    // ---- patterns, for the page and for the slots at the bottom ---------------------------------

    /// The pattern that is chosen.
    pub fn slot(&self) -> usize {
        (self.value(crate::params::SLOT) as usize).min(GROOVES - 1)
    }

    /// The pattern that plays and the step it is at.
    pub fn step_now(&self) -> Option<(usize, usize)> {
        self.tel.groove.filter(|_| self.playing).map(|(slot, step)| (slot.into(), step.into()))
    }

    pub fn pattern_title(&self, slot: usize) -> String {
        let name = self.doc.grooves[slot].name();
        if name.is_empty() { format!("Pattern {}", groove::SLOTS[slot]) } else { name.to_owned() }
    }

    /// What can be done to a whole pattern, by its place in this list.
    pub const PATTERN_TOOLS: [&'static str; 3] = ["Copy", "Paste", "Clear"];

    pub fn pattern_tool(&mut self, tool: usize, slot: usize) {
        match tool {
            0 => self.copied = Some(Box::new(self.doc.grooves[slot])),
            1 => match self.copied.clone() {
                Some(copied) => self.change(|p| p.grooves[slot] = *copied),
                None => self.notify("Nothing copied yet", false),
            },
            _ => self.change(|p| super::groove::edit::clear(&mut p.grooves[slot])),
        }
    }

    /// Whether the player uses the patterns.
    pub fn grooves_on(&self) -> bool {
        self.is_on(GROOVE.at(groove::ON))
    }
}
