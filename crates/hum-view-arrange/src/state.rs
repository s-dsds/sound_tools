//! Where the cursor is, what is marked and picked, and how that is kept true when the song changes.

use crate::ask::Ask;
use crate::drag::Drag;
use crate::edit::{self, Held};
use crate::grid::{self, Step};
use crate::layout::{Layout, Looks, Size};
use crate::pictures::Pictures;
use hum_screen::widgets::{List, ScrollBar};
use hum_screen::{Cells, Font};
use hum_song::{ClipId, EnvelopeId, Lane, LaneId, Song};
use hum_ui::{Ctx, Session};
use std::collections::HashMap;

/// A block: some lanes for some time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// The lane it was begun on, and the one it goes to.
    pub lanes: (LaneId, LaneId),
    pub from: f64,
    pub to: f64,
    /// The cell where it was begun.
    pub anchor: f64,
}

/// The arrangement, vertical or horizontal as the session says.
pub struct ArrangeView {
    pub(crate) step: Step,
    /// Pixels of a beat when time runs right.
    pub(crate) zoom: f64,
    /// The zoom and the rows before the whole song was brought on screen.
    pub(crate) before: Option<(f64, Step)>,
    /// The first beat and the first lane that are seen.
    pub(crate) from: f64,
    pub(crate) first_lane: usize,
    pub(crate) sizes: HashMap<LaneId, Size>,
    /// The next drawing brings the cursor in sight.
    pub(crate) reveal: bool,
    pub(crate) mark: Option<Mark>,
    /// Clips picked one by one. They stay picked while the cursor moves.
    pub(crate) picks: Vec<ClipId>,
    /// The clip that was clicked, while the cursor has not moved since.
    pub(crate) clicked: Option<ClipId>,
    /// The clips of a lane when a sound file was asked for: the one that comes with it is the one to work on.
    pub(crate) awaited: Option<(LaneId, Vec<ClipId>)>,
    /// The envelope that keys change.
    pub(crate) envelope: Option<EnvelopeId>,
    pub(crate) held: Vec<Held>,
    /// The first digit of a pattern's number.
    pub(crate) typed: Option<u32>,
    pub(crate) drag: Option<Drag>,
    pub(crate) ask: Option<Ask>,
    /// What text fields copy.
    pub(crate) clipboard: String,
    pub(crate) patterns: List,
    pub(crate) scroll: [ScrollBar; 2],
    pub(crate) pictures: Pictures,
    /// As it was drawn last.
    pub(crate) across: bool,
    pub(crate) area: Cells,
    pub(crate) font: Font,
    pub(crate) playing: bool,
    /// What plays was in sight, so that the view goes on with it, and the first beat that was seen then.
    pub(crate) along: bool,
    pub(crate) drawn_from: f64,
}

impl Default for ArrangeView {
    fn default() -> Self {
        Self::new()
    }
}

impl ArrangeView {
    pub fn new() -> Self {
        Self {
            step: Step::Bars(1),
            zoom: 16.0,
            before: None,
            from: 0.0,
            first_lane: 0,
            sizes: HashMap::new(),
            reveal: true,
            mark: None,
            picks: Vec::new(),
            clicked: None,
            awaited: None,
            envelope: None,
            held: Vec::new(),
            typed: None,
            drag: None,
            ask: None,
            clipboard: String::new(),
            patterns: List::new(Vec::<String>::new()),
            scroll: [ScrollBar::vertical(0, 1), ScrollBar::horizontal(0, 1)],
            pictures: Pictures::default(),
            across: false,
            area: Cells::new(0, 1, 100, 40),
            font: Font::Tall,
            playing: false,
            along: false,
            drawn_from: 0.0,
        }
    }

    /// Lets go of everything the song no longer has.
    pub(crate) fn settle(&mut self, ctx: &mut Ctx) {
        let song = ctx.ws.song().clone();
        ctx.session.settle(&song);
        let there = |id: &ClipId| edit::find_clip(&song, *id).is_some();
        self.picks.retain(there);
        self.clicked = self.clicked.filter(there);
        self.envelope = self.envelope.filter(|id| edit::envelope(&song, *id).is_some());
        self.mark = self.mark.filter(|mark| song.lane(mark.lanes.0).is_some() && song.lane(mark.lanes.1).is_some());
        if self.drag.as_ref().is_some_and(|drag| !drag.is_possible(&song)) {
            self.drag = None;
        }
        self.sizes.retain(|id, _| song.lane(*id).is_some());
        self.first_lane = self.first_lane.min(song.lanes.len().saturating_sub(1));
        if self.across != ctx.session.horizontal {
            self.across = ctx.session.horizontal;
            self.reveal = true;
        }
        self.settle_ask(&song);
        self.take_awaited(&song, ctx.session);
    }

    /// Without this a sound that came into a lane under a pattern would lie there and no key would reach it.
    fn take_awaited(&mut self, song: &Song, session: &Session) {
        let Some((id, known)) = &self.awaited else { return };
        let lane = song.lane(*id).filter(|_| session.lane == Some(*id));
        let new = lane.map(|lane| lane.clips.iter().find(|clip| !known.contains(&clip.id)).map(|clip| clip.id));
        match new {
            Some(None) => {}
            Some(Some(clip)) => (self.clicked, self.awaited, self.picks) = (Some(clip), None, Vec::new()),
            None => self.awaited = None,
        }
    }

    pub(crate) fn layout(&self, song: &Song, area: Cells) -> Layout {
        let step = self.step.beats(song);
        let from = if self.across { self.from } else { grid::down(self.from, step) };
        let Self { across, first_lane, zoom, sizes, font, .. } = self;
        let looks = Looks { across: *across, from, first_lane: *first_lane, step, zoom: *zoom, sizes, font: *font };
        Layout::new(song, &looks, area)
    }

    /// Brings a place in time in sight, as few beats as it takes, or a little more if `room` says so.
    pub(crate) fn look_at(&mut self, song: &Song, beat: f64, cell: f64, room: f64) {
        let layout = self.layout(song, self.area);
        let span = layout.span();
        let last = layout.from + span - cell.min(span / 2.0);
        if beat < layout.from - edit::SAME {
            self.from = (beat - span * room).max(0.0);
        } else if beat > last + edit::SAME {
            let first = beat + cell.min(span / 2.0) - span + span * room;
            let step = self.step.beats(song);
            // Down the page the first row is a whole one.
            self.from = if self.across { first } else { (first / step - edit::SAME).ceil() * step }.max(0.0);
        }
    }

    pub(crate) fn look_at_cursor(&mut self, song: &Song, session: &Session) {
        self.look_at(song, session.beat, self.step.beats(song), 0.0);
        let Some(at) = lane_index(song, session) else { return };
        self.first_lane = self.first_lane.min(at);
        while self.first_lane < at {
            let layout = self.layout(song, self.area);
            let whole = |cells: Cells| if self.across { cells.rows >= self.size(&song.lanes[at]).rows } else { cells.cols >= 6 };
            match layout.slots.iter().find(|slot| slot.index == at) {
                Some(slot) if whole(slot.clips) => break,
                _ => self.first_lane += 1,
            }
        }
    }

    pub(crate) fn size(&self, lane: &Lane) -> Size {
        self.sizes.get(&lane.id).copied().unwrap_or(Size::usual(lane))
    }

    /// Moves the cursor. What was marked as a block is not any more; what was picked one by one stays.
    pub(crate) fn go(&mut self, ctx: &mut Ctx, lane: Option<LaneId>, beat: f64) {
        ctx.session.lane = lane.or(ctx.session.lane);
        ctx.session.beat = beat.max(0.0);
        (self.mark, self.clicked, self.reveal) = (None, None, true);
    }

    /// The clip that the cursor's cell shows: the first that begins in it, else the last that began before.
    pub(crate) fn clip_here(&self, song: &Song, session: &Session) -> Option<ClipId> {
        if self.clicked.is_some() {
            return self.clicked;
        }
        clip_in(song.lane(session.lane?)?, session.beat, self.step.beats(song))
    }

    /// The clips that commands work on: those picked, else those in the block, else the one at the cursor.
    pub(crate) fn chosen(&self, song: &Song, session: &Session) -> Vec<ClipId> {
        if !self.picks.is_empty() {
            return self.picks.clone();
        }
        match self.mark {
            Some(mark) => self.marked(song, &mark),
            None => self.clip_here(song, session).into_iter().collect(),
        }
    }

    /// The clips that were chosen on purpose, and not only by the cursor being there.
    pub(crate) fn picked(&self, song: &Song, session: &Session) -> Vec<ClipId> {
        if self.picks.is_empty() && self.mark.is_none() { self.clicked.into_iter().collect() } else { self.chosen(song, session) }
    }

    pub(crate) fn marked(&self, song: &Song, mark: &Mark) -> Vec<ClipId> {
        let (first, last) = mark.places(song);
        let lanes = song.lanes.iter().take(last + 1).skip(first);
        let inside = |clip: &&hum_song::Clip| clip.start < mark.to - edit::SAME && edit::end(clip) > mark.from + edit::SAME;
        lanes.flat_map(|lane| lane.clips.iter().filter(inside).map(|clip| clip.id)).collect()
    }

    pub(crate) fn chosen_or_say(&self, ctx: &mut Ctx) -> Option<Vec<ClipId>> {
        let ids = self.chosen(ctx.ws.song(), ctx.session);
        if ids.is_empty() {
            ctx.say("There is no clip here");
        }
        (!ids.is_empty()).then_some(ids)
    }

    /// Forgets every kind of selection.
    pub(crate) fn unmark(&mut self) {
        (self.mark, self.clicked) = (None, None);
        self.picks.clear();
    }

    /// The marked stretch of time, else that of the chosen clips.
    pub(crate) fn stretch(&self, song: &Song, session: &Session) -> Option<(f64, f64)> {
        self.mark.map(|mark| (mark.from, mark.to)).or_else(|| span_of(song, &self.chosen(song, session)))
    }
}

impl Mark {
    /// The first and the last lane, by their places in the song.
    pub fn places(&self, song: &Song) -> (usize, usize) {
        let place = |id| song.lanes.iter().position(|lane| lane.id == id).unwrap_or(0);
        let (a, b) = (place(self.lanes.0), place(self.lanes.1));
        (a.min(b), a.max(b))
    }
}

/// The earliest beginning and the latest end of some clips.
pub fn span_of(song: &Song, ids: &[ClipId]) -> Option<(f64, f64)> {
    let clips = ids.iter().filter_map(|id| edit::find_clip(song, *id)).map(|(_, clip)| (clip.start, edit::end(clip)));
    clips.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

pub fn lane_index(song: &Song, session: &Session) -> Option<usize> {
    session.lane.and_then(|id| song.lanes.iter().position(|lane| lane.id == id))
}

/// The clip that a cell of a lane shows.
pub fn clip_in(lane: &Lane, beat: f64, cell: f64) -> Option<ClipId> {
    let begins = lane.clips.iter().filter(|clip| clip.start > beat - edit::SAME && clip.start < beat + cell - edit::SAME);
    let first = begins.min_by(|a, b| a.start.total_cmp(&b.start));
    let plays = || lane.clips.iter().filter(|clip| clip.start <= beat && edit::end(clip) > beat + edit::SAME);
    first.or_else(|| plays().max_by(|a, b| a.start.total_cmp(&b.start))).map(|clip| clip.id)
}
