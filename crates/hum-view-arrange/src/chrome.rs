//! Puts the picture together, and draws what is around the time: the line of facts above, the names of the lanes,
//! the patterns of the song, and the line below about what the cursor is on.

use crate::ask::pattern_items;
use crate::drag::Grab;
use crate::edit;
use crate::grid;
use crate::layout::Layout;
use crate::lines::{shape_name, value_text};
use crate::mouse::scroll_unit;
use crate::sound::db_of;
use crate::state::ArrangeView;
use crate::words;
use hum_link::Link;
use hum_screen::{Align, Cells, Color, Rect, Screen, Theme};
use hum_song::{ClipContent, ClipId, Lane, LaneId, Song};
use hum_ui::Ctx;
use std::sync::Arc;

/// What one drawing needs to know.
pub struct Scene<'a> {
    /// The song, or how it would be if the mouse let go now.
    pub song: &'a Song,
    pub layout: &'a Layout,
    pub theme: &'a Theme,
    /// The cursor.
    pub lane: Option<LaneId>,
    pub beat: f64,
    pub chosen: Vec<ClipId>,
    /// Those of them that were chosen on purpose.
    pub picked: Vec<ClipId>,
    pub marked_lanes: Vec<LaneId>,
    mark: (f64, f64),
    /// The point of the edited envelope that the cursor is on.
    pub point: Option<usize>,
    /// Where the song plays.
    pub playing: Option<f64>,
    any_solo: bool,
}

/// The name of a clip on the timeline, and where it may be read.
pub struct Name {
    pub room: Rect,
    pub x: i32,
    pub text: String,
    pub ink: Color,
}

impl Scene<'_> {
    pub fn sounds(&self, lane: &Lane) -> bool {
        !lane.muted && (lane.solo || !self.any_solo)
    }

    pub fn in_mark(&self, lane: LaneId, beat: f64, step: f64) -> bool {
        self.marked_lanes.contains(&lane) && beat < self.mark.1 - edit::SAME && beat + step > self.mark.0 + edit::SAME
    }
}

impl ArrangeView {
    pub(crate) fn paint(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        (self.area, self.font) = (area, screen.font());
        let mut song = ctx.ws.song().clone();
        // A point in the hand: when it is, and its number. The cursor is shown with it, where it will be.
        let mut held = None;
        if let Some(drag) = self.drag.as_ref().filter(|drag| drag.moved) {
            let mut would_be = (*song).clone();
            if let Ok((_, at)) = drag.apply(&mut would_be) {
                if let Grab::Point { index, .. } | Grab::NewPoint { index, .. } = drag.grab {
                    held = Some((at, index));
                }
                song = Arc::new(would_be);
            }
        }
        if area.cols < 40 || area.rows < 8 {
            return;
        }
        let status = ctx.link().status();
        let started = status.playing && !self.playing;
        self.playing = status.playing;
        let playing = (status.playing && status.pattern.is_none()).then_some(status.beat);
        if std::mem::take(&mut self.reveal) && self.drag.is_none() {
            self.look_at_cursor(&song, ctx.session);
        }
        if let Some(at) = playing.filter(|_| ctx.session.follow && self.drag.is_none() && self.ask.is_none()) {
            self.follow(&song, at, started);
        }
        self.drawn_from = self.from;
        let layout = self.layout(&song, area);
        let marked_lanes = self.mark.map_or(Vec::new(), |mark| {
            let (first, last) = mark.places(&song);
            song.lanes[first..=last].iter().map(|lane| lane.id).collect()
        });
        let theme = ctx.theme;
        let scene = Scene {
            song: &song,
            layout: &layout,
            theme,
            lane: ctx.session.lane,
            beat: held.map_or(ctx.session.beat, |(at, _)| at),
            chosen: self.chosen(&song, ctx.session),
            picked: self.picked(&song, ctx.session),
            marked_lanes,
            mark: self.mark.map_or((0.0, 0.0), |mark| (mark.from, mark.to)),
            point: held.map(|(_, index)| index).or_else(|| self.envelope.and_then(|id| self.point_here(ctx, id))),
            playing,
            any_solo: song.lanes.iter().any(|lane| lane.solo),
        };
        screen.fill_cells(layout.heads, ' ', theme.text, theme.panel);
        let (heads, ruler) = (layout.heads, layout.ruler);
        let (beside, above) = if layout.across { (heads, ruler) } else { (ruler, heads) };
        let corner = Cells { col: beside.col, cols: beside.cols, ..above };
        screen.fill_cells(corner, ' ', theme.text, theme.panel);
        let current = ctx.session.pattern;
        let link = ctx.ws.link();
        let mut names = Vec::new();
        if layout.across { self.draw_across(&scene, link, screen, &mut names) } else { self.draw_down(&scene, link, screen) }
        self.draw_heads(&scene, link, screen);
        self.draw_bar(&scene, screen);
        if let Some(side) = layout.side {
            self.draw_side(&scene, screen, side, current);
        }
        self.draw_title(&scene, screen);
        self.draw_info(&scene, link, screen);
        // Last, so that no line runs through them. Also the screen looks through all text that was put on pixels for
        // each area that is filled after it: a few hundred names in between would cost more than the whole drawing.
        for name in &names {
            screen.clipped(name.room, |screen| screen.print_px(name.x, name.room.y, &name.text, name.ink, Color::NONE));
        }
        if song.lanes.is_empty() {
            let keys = "N makes a pattern here, I imports a sound file, Ctrl+Enter adds a lane, Esc shows the menu.";
            let lines = ["The song has no lanes yet.", keys];
            for (i, line) in (0..).zip(lines) {
                screen.print_in(layout.body.line(layout.body.rows / 2 - 1 + i), Align::Center, line, theme.dim, Color::NONE);
            }
        }
        self.draw_ask(screen, theme, area);
    }

    /// Turns the page when what plays leaves it. Who has scrolled or gone elsewhere stays there, until what plays
    /// comes by or the song is started again.
    fn follow(&mut self, song: &Song, at: f64, started: bool) {
        let layout = self.layout(song, self.area);
        let span = layout.span();
        let moved = (self.from - self.drawn_from).abs() > edit::SAME;
        if at >= layout.from && at < layout.from + span * 0.97 {
            self.along = true;
        } else if started || (self.along && !moved) {
            self.from = grid::down((at - span * 0.05).max(0.0), self.step.beats(song).min(span / 4.0));
            self.along = true;
        } else {
            self.along = false;
        }
    }

    fn draw_heads(&self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        for slot in &layout.slots {
            let lane = &song.lanes[slot.index];
            let here = scene.lane == Some(lane.id);
            let ground = theme.panel;
            let ink = match (here, scene.sounds(lane)) {
                (true, _) => theme.accent,
                (_, true) => theme.text,
                _ => theme.faint,
            };
            let name = slot.head.line(0);
            let start = name.col + i32::from(layout.across);
            screen.print(start, name.row, &format!("{:2}", slot.index + 1), if here { theme.accent } else { theme.dim }, ground);
            let room = name.right() - start - 3 - if layout.across { 6 } else { 0 };
            screen.print_in(Cells { col: start + 3, cols: room, ..name }, Align::Left, &lane.name, ink, ground);
            let (mute, solo) = layout.switches(slot);
            screen.put(mute.col, mute.row, 'M', if lane.muted { theme.record } else { theme.faint }, ground);
            screen.put(solo.col, solo.row, 'S', if lane.solo { theme.live } else { theme.faint }, ground);
            let mut shown = lane.envelopes.iter().filter(|envelope| envelope.shown);
            if layout.across {
                let head = layout.px(slot.head);
                for (envelope, row) in shown.zip(1..slot.head.rows) {
                    let line = Cells { col: start + 3, cols: slot.head.cols - 6, ..slot.head.line(row) };
                    let edited = self.envelope == Some(envelope.id);
                    let value = edit::value_at(&envelope.points, scene.beat).map(|v| value_text(link, song, envelope.target, v));
                    let value = value.unwrap_or_default();
                    let room = line.cols - value.chars().count() as i32 - 1;
                    let ink = if edited { theme.accent } else { theme.control };
                    screen.print_in(Cells { cols: room, ..line }, Align::Left, &words::head(song, envelope.target), ink, ground);
                    screen.print_right(line.right(), line.row, &value, theme.text, ground);
                }
                screen.hline(head.x, head.bottom() - 1, head.w, theme.grid);
            } else if slot.lines.cols > 0 {
                let edited = lane.envelopes.iter().find(|envelope| envelope.shown && Some(envelope.id) == self.envelope);
                if let Some(envelope) = edited.or_else(|| shown.next()) {
                    let place = Cells { row: slot.head.row, rows: 1, col: slot.lines.col, cols: slot.lines.cols - 1 };
                    let ink = if edited.is_some() { theme.accent } else { theme.control };
                    screen.print_in(place, Align::Left, &words::head(song, envelope.target), ink, ground);
                    if let Some(value) = edit::value_at(&envelope.points, scene.beat) {
                        let text = value_text(link, song, envelope.target, value);
                        screen.print_in(place.line(1), Align::Left, &text, theme.text, ground);
                    }
                }
            }
        }
        if layout.across {
            let head = layout.px(layout.heads);
            screen.vline(head.right() - 1, head.y, head.h, theme.grid);
        }
    }

    fn draw_bar(&mut self, scene: &Scene, screen: &mut Screen) {
        let (song, layout) = (scene.song, scene.layout);
        let unit = scroll_unit(song, self.step.beats(song), layout.across);
        let seen = layout.span();
        let all = song.length().max(scene.beat).max(song.loop_end).max(layout.from + seen).max(seen * 1.25);
        let bar = &mut self.scroll[usize::from(layout.across)];
        bar.set_range((all / unit).ceil() as usize, (seen / unit).floor().max(1.0) as usize);
        bar.set_position((layout.from / unit).round() as usize);
        bar.draw(screen, scene.theme, layout.scroll, false);
        if layout.across {
            let head = Cells { col: layout.heads.col, cols: layout.heads.cols, ..layout.scroll };
            screen.fill_cells(head, ' ', scene.theme.text, scene.theme.panel);
        }
    }

    fn draw_side(&mut self, scene: &Scene, screen: &mut Screen, side: Cells, current: Option<hum_song::PatternId>) {
        let (song, theme) = (scene.song, scene.theme);
        screen.fill_cells(side, ' ', theme.text, theme.panel);
        let inside = Cells { col: side.col + 1, cols: side.cols - 2, ..side };
        let (head, list) = inside.split_top(2);
        screen.print(head.col, head.row, "Patterns", theme.text, theme.panel);
        screen.print_right(head.right(), head.row, &format!("{}", song.patterns.len()), theme.dim, theme.panel);
        // The one at the cursor, else the one the pattern editor shows.
        let here = scene.chosen.first().and_then(|id| edit::find_clip(song, *id)).and_then(|(_, clip)| match clip.content {
            ClipContent::Pattern { pattern, .. } => Some(pattern),
            _ => None,
        });
        let at = here.or(current).and_then(|id| edit::pattern_number(song, id));
        let items = pattern_items(song);
        if self.patterns.items() != items {
            self.patterns.set_items(items);
        }
        if let Some(at) = at.filter(|at| self.patterns.selected() != Some(*at)) {
            self.patterns.select(at);
        }
        self.patterns.draw(screen, theme, list, false);
    }

    fn draw_title(&self, scene: &Scene, screen: &mut Screen) {
        let (song, theme) = (scene.song, scene.theme);
        let end = song.length();
        let count = song.lanes.len();
        let looped = format!("{} to {}", words::place(song, song.loop_start), words::place(song, song.loop_end));
        let facts = [
            ("Lanes", format!("{count}"), theme.text),
            ("Length", format!("{}  {}", words::length(song, end), words::clock(edit::seconds(song, 0.0, end))), theme.text),
            ("Row", self.step.name(), theme.text),
            ("Loop", looped, if song.loop_on { theme.live } else { theme.faint }),
        ];
        let end = facts_line(screen, theme, scene.layout.title, "Arrangement", &facts);
        let right = if scene.layout.across { "time runs right" } else { "time runs down" };
        if end + right.len() as i32 + 1 < scene.layout.title.right() {
            screen.print_right(scene.layout.title.right() - 1, scene.layout.title.row, right, theme.faint, theme.panel);
        }
    }

    fn draw_info(&self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen) {
        let (song, theme) = (scene.song, scene.theme);
        let mut facts = vec![("At", words::place(song, scene.beat), theme.text)];
        let lane = scene.lane.and_then(|id| song.lane(id));
        if let Some(at) = scene.playing {
            facts.push(("Plays", words::place(song, at), theme.live));
        }
        if let Some(mark) = self.mark {
            facts.push(("Block", format!("{} to {}", words::place(song, mark.from), words::place(song, mark.to)), theme.accent));
            facts.push(("Long", words::length(song, mark.to - mark.from), theme.text));
        }
        if let Some((_, envelope)) = self.envelope.and_then(|id| edit::envelope(song, id)) {
            let (of, name) = words::target(song, envelope.target);
            facts.push(("Envelope", format!("{of} {name}"), theme.accent));
            if let Some(value) = edit::value_at(&envelope.points, scene.beat) {
                facts.push(("Value", value_text(link, song, envelope.target, value), theme.text));
            }
            match scene.point {
                Some(index) => {
                    facts.push(("Point", format!("{} of {}", index + 1, envelope.points.len()), theme.text));
                    facts.push(("Then", shape_name(envelope.points[index].shape).into(), theme.text));
                }
                None => facts.push(("Points", format!("{}", envelope.points.len()), theme.text)),
            }
        } else if scene.chosen.len() > 1 {
            facts.push(("Clips", format!("{} chosen", scene.chosen.len()), theme.accent));
        } else if let Some((_, clip)) = scene.chosen.first().and_then(|id| edit::find_clip(song, *id)) {
            let (number, name) = words::clip(song, clip);
            facts.push(("Clip", format!("{number} {name}"), theme.text));
            facts.push(("Start", words::place(song, clip.start), theme.text));
            facts.push(("Length", words::length(song, clip.length), theme.text));
            match &clip.content {
                ClipContent::Pattern { first_row, .. } if *first_row > 0 => {
                    facts.push(("From row", format!("{first_row:02X}"), theme.text))
                }
                ClipContent::Pattern { .. } => {}
                ClipContent::Audio(audio) => {
                    facts.push(("Gain", words::db(db_of(audio.gain)), theme.text));
                    facts.push(("Fades", format!("{:.2} s, {:.2} s", audio.fade_in, audio.fade_out), theme.text));
                    if audio.pitch != 0.0 {
                        facts.push(("Pitch", format!("{:+.2}", audio.pitch), theme.text));
                    }
                    if audio.reverse {
                        facts.push(("", "backwards".into(), theme.text));
                    }
                }
            }
            if clip.muted {
                facts.push(("", "mute".into(), theme.record));
            }
        }
        let name = match (lane, scene.lane.and_then(|id| song.lanes.iter().position(|lane| lane.id == id))) {
            (Some(lane), Some(at)) => format!("{:02} {}", at + 1, lane.name),
            _ => "No lane".into(),
        };
        facts_line(screen, theme, scene.layout.info, &name, &facts);
    }
}

/// A bar with a name, then labels and their values, as many as have room. Gives the column where the next would begin.
fn facts_line(screen: &mut Screen, theme: &Theme, cells: Cells, name: &str, facts: &[(&str, String, Color)]) -> i32 {
    screen.fill_cells(cells, ' ', theme.text, theme.panel);
    let mut col = screen.print(cells.col + 1, cells.row, name, theme.text, theme.panel) + 3;
    for (label, value, color) in facts {
        let long = (label.chars().count() + value.chars().count() + 1) as i32;
        if col + long >= cells.right() {
            break;
        }
        if !label.is_empty() {
            col = screen.print(col, cells.row, label, theme.dim, theme.panel) + 1;
        }
        col = screen.print(col, cells.row, value, *color, theme.panel) + 3;
    }
    col
}
