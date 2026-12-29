//! The pattern editor (F2): notes and values in rows, typed as on the DOS trackers.
//!
//! [`PatternView`] is the state: a cursor, a marked block, a clipboard, what is scrolled where. It holds no part of
//! the song. Before every call it checks what it remembers against the song as it is now (`settle`).
//!
//! * `fields`, `cursor`, `layout`: what a column shows, how the cursor moves, where everything is on the screen.
//! * `commands`: the one table behind the keyboard, the menu and the help; `run` carries a command out.
//! * `typing`, `hear`, `blocks`, `shape`: notes and digits, sound and recording, blocks, tracks and columns.
//! * `draw`, `heads`, `rows`, `graph`, `info`: the picture. `mouse`, `popup`, `parts`: the rest of the hand.

mod block_edit;
mod blocks;
mod clipboard;
mod commands;
mod cursor;
mod draw;
mod feel;
mod fields;
mod graph;
mod heads;
mod hear;
mod info;
mod keys;
mod layout;
mod mouse;
mod parts;
mod playing;
mod popup;
mod resolution;
mod rows;
mod run;
mod shape;
#[cfg(test)]
mod tests;
mod typing;

use clipboard::Clip;
use commands::Bindings;
use cursor::Cursor;
use hear::Hand;
use hum_link::{Happened, Play};
use hum_screen::input::{KeyEvent, MouseEvent};
use hum_screen::{Cells, Screen};
use hum_song::{Block, LaneId, ParamTarget, Pattern, PatternId, Song};
use hum_ui::{Ctx, HelpLine, View};
use layout::Grid;
use popup::Popup;
use std::collections::HashSet;
use std::sync::Arc;
use typing::{Last, Mask};

/// Seconds for which the view stays with the cursor after a key, before it follows the playing row again.
const STAY: f64 = 2.0;

/// The pattern editor.
#[derive(Default)]
pub struct PatternView {
    cursor: Cursor,
    /// The pattern that the cursor and the block were in at the last look.
    pattern: Option<PatternId>,
    mark: Option<Block>,
    clip: Clip,
    /// What was typed last, and which of it is written along with a note.
    last: Last,
    mask: Mask,
    /// Where a chord was begun while Shift is held, and whether its next note needs a new column.
    chord: Option<(Cursor, bool)>,
    /// The field that digits are being typed into: one undo step for each.
    typing: Option<(Cursor, PatternId)>,
    hand: Hand,
    keys: Bindings,
    popup: Option<Popup>,
    /// What was chosen last in the box for notes played by hand.
    feel: feel::Chosen,
    /// The list of patterns was left to ask for a file: the pattern that was marked in it.
    list_again: Option<PatternId>,
    /// What text fields copy and paste.
    text: String,
    /// The second pattern, read only.
    beside: Option<PatternId>,
    beside_ahead: Option<(Arc<Song>, PatternId, PatternId, f64)>,
    /// Columns that are shown with a graph.
    graphs: HashSet<(PatternId, ParamTarget)>,
    small: bool,
    /// Entering a track does not choose its instrument.
    keep_instrument: bool,
    /// The lane on which this pattern was heard last, to go on with that lane's next pattern.
    lane: Option<LaneId>,
    /// Until then the view shows the cursor even if it follows.
    stay: Option<f64>,
    /// The wheel moved the view away from the cursor.
    loose: bool,
    playing: bool,
    grid: Grid,
    places: draw::Places,
    drag: mouse::Drag,
}

impl PatternView {
    pub fn new() -> Self {
        Self::default()
    }

    /// The song as it is now and the pattern to work on. None if the song has no pattern.
    fn open(&self, ctx: &Ctx) -> Option<(Arc<Song>, PatternId)> {
        let song = ctx.song().clone();
        let id = ctx.session.pattern.filter(|id| song.pattern(*id).is_some())?;
        Some((song, id))
    }

    /// Checks what the view remembers against the song. Called before anything else.
    fn settle(&mut self, ctx: &mut Ctx) {
        let song = ctx.song().clone();
        ctx.session.settle(&song);
        if self.pattern != ctx.session.pattern {
            self.pattern = ctx.session.pattern;
            (self.mark, self.lane, self.chord) = (None, None, None);
        }
        self.beside = self.beside.filter(|id| song.pattern(*id).is_some() && Some(*id) != self.pattern);
        let Some(pattern) = self.pattern.and_then(|id| song.pattern(id)) else {
            // Of a song that has nothing yet: what was typed last belongs to the one before.
            (self.cursor, self.mark, self.last) = (Cursor::default(), None, Last::default());
            return;
        };
        self.cursor.settle(pattern);
        self.mark = self.mark.and_then(|mark| settled(pattern, mark));
    }

    /// The marked block, or the cell under the cursor.
    fn block(&self) -> Block {
        self.mark.unwrap_or(Block { first: self.cursor.place(), last: self.cursor.place() })
    }

    /// The cursor went somewhere: the view goes along, and a track that was entered brings its instrument.
    fn moved(&mut self, ctx: &mut Ctx, before: Cursor) {
        self.loose = false;
        self.stay = Some(ctx.now + STAY);
        if self.cursor.track != before.track {
            self.take_instrument(ctx);
        }
    }

    fn take_instrument(&mut self, ctx: &mut Ctx) {
        let song = ctx.song().clone();
        let track = ctx.session.pattern.and_then(|id| song.pattern(id)).and_then(|pattern| pattern.tracks.get(self.cursor.track));
        if let Some(track) = track.filter(|track| !self.keep_instrument && song.instrument(track.instrument).is_some()) {
            self.choose_instrument(ctx, track.instrument);
        }
    }

    /// From now on this one is typed, and played by MIDI keyboards.
    fn choose_instrument(&mut self, ctx: &mut Ctx, number: u8) {
        if ctx.session.instrument != number {
            ctx.session.instrument = number;
            ctx.link().follow(number);
        }
    }

    /// Changes the pattern as one undo step.
    fn change<T>(&self, ctx: &mut Ctx, label: &str, edit: impl FnOnce(&mut Pattern) -> hum_song::Edit<T>) -> Option<T> {
        let (_, id) = self.open(ctx)?;
        ctx.edit(label, |song| song.edit_pattern(id, edit).map_err(|why| why.to_string()))
    }

    /// Changes the song as one undo step.
    fn reshape<T>(&self, ctx: &mut Ctx, label: &str, edit: impl FnOnce(&mut Song) -> hum_song::Edit<T>) -> Option<T> {
        ctx.edit(label, |song| edit(song).map_err(|why| why.to_string()))
    }
}

/// The block as far as the pattern still has it.
fn settled(pattern: &Pattern, mark: Block) -> Option<Block> {
    let mut mark = mark;
    for corner in [&mut mark.first, &mut mark.last] {
        pattern.column(corner.track, corner.column).ok()?;
        corner.row = corner.row.min(pattern.rows.checked_sub(1)?);
    }
    Some(mark)
}

impl View for PatternView {
    fn title(&self) -> &'static str {
        "Pattern"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        self.settle(ctx);
        self.paint(ctx, screen, area);
    }

    fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        self.settle(ctx);
        self.pressed(ctx, event)
    }

    fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, _area: Cells) -> bool {
        self.settle(ctx);
        self.pointed(ctx, event)
    }

    fn happened(&mut self, ctx: &mut Ctx, what: &Happened) {
        self.settle(ctx);
        self.heard(ctx, what);
    }

    fn help(&self) -> Vec<HelpLine> {
        commands::help()
    }

    fn enter(&mut self, ctx: &mut Ctx) {
        self.settle(ctx);
        self.loose = false;
        // What plays already does not start now: a pattern that was opened meanwhile stays.
        self.playing = ctx.link().status().playing;
        self.list_again = None;
    }

    fn come_back(&mut self, ctx: &mut Ctx) {
        let marked = self.list_again.take();
        self.enter(ctx);
        if marked.is_some() {
            self.ask_pattern(ctx, marked);
        }
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        self.let_go(ctx);
        self.popup = None;
    }

    fn captures_keys(&self) -> bool {
        self.popup.is_some()
    }

    fn close_menu(&mut self) -> bool {
        let chooses = matches!(&self.popup, Some(popup) if !matches!(popup, Popup::Text(..)));
        if chooses {
            self.popup = None;
        }
        chooses
    }

    fn play_from_cursor(&self, ctx: &Ctx) -> Option<Play> {
        let (_, pattern) = self.open(ctx)?;
        Some(Play::Pattern { pattern, from_row: self.cursor.row, looped: true })
    }

    fn lively(&self, ctx: &Ctx) -> bool {
        self.playing || self.hand.sounds(ctx.now) || self.meters_move()
    }
}
