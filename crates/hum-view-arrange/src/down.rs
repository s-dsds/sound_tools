//! Time running down: a column for each lane, as in a tracker's sequence editor.

use crate::chrome::Scene;
use crate::edit;
use crate::layout::Slot;
use crate::pictures::{draw_envelope, draw_wave, Sound};
use crate::state::{clip_in, ArrangeView};
use crate::words;
use hum_link::Link;
use hum_screen::{Align, Cells, Color, Rect, Screen};
use hum_song::{Clip, ClipContent, Lane};

/// A row of the screen.
struct Row {
    row: i32,
    beat: f64,
    cursor: bool,
    plays: bool,
    ground: Color,
}

impl ArrangeView {
    pub(crate) fn draw_down(&mut self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let step = self.step.beats(song);
        let bar = edit::bar(song);
        // First the ground of every row, then what is drawn on it, then the text: a waveform and a line that plays
        // stay whole, and stay behind the words.
        let rows: Vec<Row> = (0..layout.body.rows)
            .map(|i| {
                let beat = layout.from + f64::from(i) * step;
                let on = |length: f64| ((beat + 1e-6) % length) < 2e-6;
                let cursor = scene.beat > beat - edit::SAME && scene.beat < beat + step - edit::SAME;
                let plays = scene.playing.is_some_and(|at| at >= beat && at < beat + step);
                let strong = if step < bar - edit::SAME { on(bar) } else { on(bar * 4.0) };
                let ground = match () {
                    _ if cursor => theme.cursor_row(),
                    _ if plays => theme.play_row(),
                    _ if strong => theme.raised,
                    _ if step < 1.0 - edit::SAME && on(1.0) => theme.panel,
                    _ => theme.background,
                };
                Row { row: layout.body.row + i, beat, cursor, plays, ground }
            })
            .collect();
        for Row { row, ground, .. } in &rows {
            let whole = Cells { col: layout.ruler.col, cols: layout.body.right() - layout.ruler.col, row: *row, rows: 1 };
            screen.fill_rect(layout.px(whole), *ground);
        }
        screen.clipped(layout.body_px(), |screen| {
            for slot in &layout.slots {
                self.draw_chosen_down(scene, screen, slot, &rows);
                self.draw_waves_down(scene, link, screen, slot);
            }
            if let Some(at) = scene.playing {
                let lanes = layout.lanes_px();
                screen.hline(lanes.x, layout.px_of(at), lanes.w, theme.live);
            }
        });
        for row in &rows {
            self.draw_time(scene, screen, row.row, row.beat, step, (row.cursor, row.plays));
            for slot in &layout.slots {
                self.draw_cell(scene, screen, &song.lanes[slot.index], Cells { row: row.row, rows: 1, ..slot.clips }, row);
            }
        }
        screen.clipped(layout.body_px(), |screen| {
            for slot in &layout.slots {
                for envelope in song.lanes[slot.index].envelopes.iter().filter(|envelope| envelope.shown) {
                    let edited = Some(envelope.id) == self.envelope;
                    let place = layout.px(slot.lines);
                    screen.clipped(place, |screen| {
                        draw_envelope(screen, theme, layout, slot, envelope, edited, scene.point.filter(|_| edited));
                    });
                }
            }
        });
        self.draw_edges_down(scene, screen);
    }

    /// The ground of the block and of the clips that were picked.
    fn draw_chosen_down(&self, scene: &Scene, screen: &mut Screen, slot: &Slot, rows: &[Row]) {
        let (layout, ground) = (scene.layout, scene.theme.selection());
        let step = self.step.beats(scene.song);
        if self.mark.is_some() {
            for row in rows.iter().filter(|row| scene.in_mark(slot.id, row.beat, step)) {
                screen.fill_rect(layout.px(Cells { row: row.row, rows: 1, ..slot.clips }), ground);
            }
            return;
        }
        for clip in scene.song.lanes[slot.index].clips.iter().filter(|clip| scene.picked.contains(&clip.id)) {
            let shows = |row: &&Row| clip.start < row.beat + step - edit::SAME && edit::end(clip) > row.beat + edit::SAME;
            for row in rows.iter().filter(shows) {
                screen.fill_rect(layout.px(Cells { row: row.row, rows: 1, ..slot.clips }), ground);
            }
        }
    }

    /// Bar and beat, the loop beside them, and the marker of this row.
    fn draw_time(&self, scene: &Scene, screen: &mut Screen, row: i32, beat: f64, step: f64, (cursor, plays): (bool, bool)) {
        let (song, theme, ruler) = (scene.song, scene.theme, scene.layout.ruler);
        let bar = edit::bar(song);
        let whole = (beat + 1e-6) % bar < 2e-6;
        let color = match () {
            _ if cursor => theme.accent,
            _ if plays => theme.live,
            _ if whole => theme.text,
            _ => theme.dim,
        };
        let text = match () {
            _ if whole => format!("{}", (beat / bar).round() as i64 + 1),
            _ if (beat + 1e-6).fract() < 2e-6 => format!(".{}", (beat % bar).round() as i64 + 1),
            _ => "·".into(),
        };
        // Beats stand a little further in than bars.
        let end = ruler.col + if whole { 5 } else { 7 };
        screen.print_right(end, row, &text, if text == "·" && !cursor { theme.faint } else { color }, Color::NONE);
        if ruler.cols > 8 {
            let here = song.markers.iter().find(|marker| self.in_cell(marker.at, beat, step));
            if let Some(marker) = here {
                let place = Cells { col: ruler.col + 8, cols: ruler.cols - 9, row, rows: 1 };
                screen.print_in(place, Align::Left, &marker.name, theme.text, Color::NONE);
            }
        }
    }

    fn draw_cell(&self, scene: &Scene, screen: &mut Screen, lane: &Lane, cells: Cells, row: &Row) {
        let theme = scene.theme;
        let step = self.step.beats(scene.song);
        let cursor = row.cursor && scene.lane == Some(lane.id);
        let clip = clip_in(lane, row.beat, step).and_then(|id| lane.clips.iter().find(|clip| clip.id == id));
        // The line that plays ends where a word begins; a waveform goes on behind it.
        let chosen = match self.mark {
            Some(_) => scene.in_mark(lane.id, row.beat, step),
            None => clip.is_some_and(|clip| scene.picked.contains(&clip.id)),
        };
        let wave = clip.is_some_and(|clip| matches!(clip.content, ClipContent::Audio(_)));
        let ground = match (row.plays, chosen) {
            (false, _) if wave => Color::NONE,
            (_, true) => theme.selection(),
            _ => row.ground,
        };
        match clip {
            Some(clip) => self.draw_clip_row(scene, screen, lane, clip, cells, (row.beat, ground)),
            None => {
                screen.print(cells.col, cells.row, "··", if cursor { theme.dim } else { theme.faint }, ground);
            }
        }
        if cursor {
            let place = Cells { cols: 2, ..cells };
            let text = match self.typed {
                Some(digit) => format!("{digit:X}_"),
                None => screen.text_at(place.col, place.row, 2),
            };
            let on = if self.envelope.is_some() { (theme.accent, theme.selection()) } else { (theme.on_accent, theme.accent) };
            screen.print(place.col, place.row, &text, on.0, on.1);
        }
    }

    /// The first row of a clip names it, a line runs down its length, and a repeat shows its number again.
    fn draw_clip_row(
        &self, scene: &Scene, screen: &mut Screen, lane: &Lane, clip: &Clip, cells: Cells, (beat, ground): (f64, Color),
    ) {
        let (song, theme) = (scene.song, scene.theme);
        let step = self.step.beats(song);
        let quiet = !scene.sounds(lane) || clip.muted;
        let sound = matches!(clip.content, ClipContent::Audio(_));
        let (strong, weak) = match (quiet, sound) {
            (true, _) => (theme.faint, theme.faint),
            (_, true) => (theme.audio, theme.audio),
            _ => (theme.text, theme.dim),
        };
        if clip.start > beat - edit::SAME {
            let (number, name) = words::clip(song, clip);
            screen.print(cells.col, cells.row, &number, strong, ground);
            let more = lane.clips.iter().filter(|other| self.in_cell(other.start, beat, step)).count();
            let tail = if more > 1 { 3 } else { 0 };
            let name = if clip.muted { format!("{name} mute") } else { name };
            let room = cells.cols - 3 - tail;
            let place = Cells { col: cells.col + 3, cols: room.min(name.chars().count() as i32), ..cells };
            screen.print_in(place, Align::Left, &name, weak, ground);
            if more > 1 {
                // The row is too long to show all that begins in it.
                screen.print_right(cells.right(), cells.row, &format!("+{}", more - 1), theme.accent, ground);
            }
            return;
        }
        // The clip that the cursor is on shows how far it goes.
        let line = match (scene.chosen.contains(&clip.id), quiet) {
            (true, _) => theme.accent,
            (_, true) => theme.grid,
            _ => theme.faint,
        };
        if let ClipContent::Pattern { pattern, first_row } = clip.content {
            if let Some(known) = song.pattern(pattern) {
                let lpb = f64::from(song.lpb_of(known));
                let rows = f64::from(known.rows.max(1));
                let played = |beat: f64| (beat - clip.start) * lpb + f64::from(first_row);
                if (played(beat + step - edit::SAME) / rows).floor() > (played(beat - edit::SAME) / rows).floor() {
                    screen.print(cells.col, cells.row, &words::clip(song, clip).0, line, ground);
                    return;
                }
            }
        }
        let last = edit::end(clip) <= beat + step + edit::SAME;
        screen.put(cells.col, cells.row, if last { '└' } else { '│' }, line, ground);
    }

    fn draw_waves_down(&self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen, slot: &Slot) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let lane = &song.lanes[slot.index];
        for clip in &lane.clips {
            let ClipContent::Audio(audio) = &clip.content else { continue };
            let place = layout.box_of(slot, clip.start, clip.length);
            if place.intersect(screen.clip()).is_empty() {
                continue;
            }
            let peaks = link.peaks(audio.sample);
            let Some(sound) = peaks.as_ref().and_then(|peaks| Sound::new(song, clip, audio, peaks, layout.px_per_beat)) else {
                continue;
            };
            let color = if clip.muted || !scene.sounds(lane) { theme.grid } else { theme.background.mix(theme.audio, 0.6) };
            // The first row holds the name.
            let name = Rect { y: place.y + 16, h: place.h - 16, ..place };
            let wave = Rect { x: place.x + 16, w: place.w - 16, ..place };
            screen.clipped(name, |screen| draw_wave(screen, &sound, wave, false, color));
        }
    }

    /// Lines between the lanes, the loop, the song's end and the place that plays.
    fn draw_edges_down(&self, scene: &Scene, screen: &mut Screen) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let body = layout.body_px();
        let all = layout.px(Cells { row: layout.heads.row, rows: layout.heads.rows + layout.body.rows, ..layout.body });
        for slot in &layout.slots {
            screen.vline(layout.px(slot.head).x - 4, all.y, all.h, theme.grid);
            if slot.lines.cols > 0 {
                screen.vline(layout.px(slot.lines).x - 4, body.y, body.h, theme.raised);
            }
        }
        if let Some(last) = layout.slots.last() {
            screen.vline(layout.px(last.head).right() + 3, all.y, all.h, theme.grid);
        }
        screen.clipped(layout.px(Cells { row: layout.body.row, rows: layout.body.rows, ..layout.ruler }), |screen| {
            let (from, to) = (layout.px_of(song.loop_start), layout.px_of(song.loop_end));
            let color = if song.loop_on { theme.live } else { theme.faint };
            screen.fill_rect(Rect::new(layout.px(layout.ruler).x, from, 3, to - from), color);
        });
        screen.clipped(body, |screen| {
            let end = song.length();
            if end > 0.0 {
                screen.hline(body.x, layout.px_of(end), layout.lanes_px().w, theme.dim);
            }
        });
    }
}
