//! Time running down: a column for each lane, as in a tracker's sequence editor.

use crate::chrome::Scene;
use crate::edit;
use crate::pictures::{draw_envelope, draw_wave, Sound};
use crate::state::{clip_in, ArrangeView};
use crate::words;
use hum_link::Link;
use hum_screen::{Align, Cells, Color, Rect, Screen};
use hum_song::{Clip, ClipContent};

impl ArrangeView {
    pub(crate) fn draw_down(&mut self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let step = self.step.beats(song);
        let bar = edit::bar(song);
        screen.clipped(layout.body_px(), |screen| self.draw_waves_down(scene, link, screen));
        for i in 0..layout.body.rows {
            let beat = layout.from + f64::from(i) * step;
            let row = layout.body.row + i;
            let on = |length: f64| ((beat + 1e-6) % length) < 2e-6;
            let cursor = scene.beat > beat - edit::SAME && scene.beat < beat + step - edit::SAME;
            let plays = scene.playing.is_some_and(|at| at >= beat && at < beat + step);
            let strong = if step < bar - edit::SAME { on(bar) } else { on(bar * 4.0) };
            let ground = match () {
                _ if cursor => theme.cursor_row(),
                _ if plays => theme.play_row(),
                _ if strong => theme.raised,
                _ if step < 1.0 - edit::SAME && on(1.0) => theme.panel,
                _ => Color::NONE,
            };
            if ground != Color::NONE {
                // Laid under the waveforms that are there already, so mixed and not opaque.
                let whole = Cells { col: layout.ruler.col, cols: layout.body.right() - layout.ruler.col, row, rows: 1 };
                screen.fill_rect(layout.px(whole), ground.alpha(if cursor || plays { 200 } else { 150 }));
            }
            self.draw_time(scene, screen, row, beat, step, (cursor, plays));
            for slot in &layout.slots {
                self.draw_cell(scene, screen, slot.index, Cells { row, rows: 1, ..slot.clips }, beat, cursor);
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

    fn draw_cell(&self, scene: &Scene, screen: &mut Screen, lane: usize, cells: Cells, beat: f64, cursor_row: bool) {
        let (song, theme) = (scene.song, scene.theme);
        let step = self.step.beats(song);
        let lane = &song.lanes[lane];
        let cursor = cursor_row && scene.lane == Some(lane.id);
        let clip = clip_in(lane, beat, step).and_then(|id| lane.clips.iter().find(|clip| clip.id == id));
        let marked = scene.in_mark(lane.id, beat, step) || clip.is_some_and(|clip| scene.chosen.contains(&clip.id) && self.mark.is_none());
        let ground = if marked { theme.selection() } else { Color::NONE };
        if marked {
            screen.fill_cells(cells, ' ', theme.text, ground);
        }
        let silent = !scene.sounds(lane);
        match clip {
            Some(clip) => self.draw_clip_row(scene, screen, clip, cells, beat, (silent, ground)),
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
    fn draw_clip_row(&self, scene: &Scene, screen: &mut Screen, clip: &Clip, cells: Cells, beat: f64, (silent, ground): (bool, Color)) {
        let (song, theme) = (scene.song, scene.theme);
        let step = self.step.beats(song);
        let quiet = silent || clip.muted;
        let sound = matches!(clip.content, ClipContent::Audio(_));
        let (strong, weak) = match (quiet, sound) {
            (true, _) => (theme.faint, theme.faint),
            (_, true) => (theme.audio, theme.audio),
            _ => (theme.text, theme.dim),
        };
        if clip.start > beat - edit::SAME {
            let (number, name) = words::clip(song, clip);
            screen.print(cells.col, cells.row, &number, strong, ground);
            let more = scene.song.lane(scene.lane_of(clip.id)).map_or(0, |lane| {
                lane.clips.iter().filter(|other| self.in_cell(other.start, beat, step)).count()
            });
            let tail = if more > 1 { 3 } else { 0 };
            let name = if clip.muted { format!("{name} mute") } else { name };
            let place = Cells { col: cells.col + 3, cols: cells.cols - 3 - tail, ..cells };
            screen.print_in(place, Align::Left, &name, weak, ground);
            if more > 1 {
                // The row is too long to show all that begins in it.
                screen.print_right(cells.right(), cells.row, &format!("+{}", more - 1), theme.accent, ground);
            }
            return;
        }
        if let ClipContent::Pattern { pattern, first_row } = clip.content {
            if let Some(known) = song.pattern(pattern) {
                let lpb = f64::from(song.lpb_of(known));
                let rows = f64::from(known.rows.max(1));
                let played = |beat: f64| (beat - clip.start) * lpb + f64::from(first_row);
                if (played(beat + step - edit::SAME) / rows).floor() > (played(beat - edit::SAME) / rows).floor() {
                    screen.print(cells.col, cells.row, &words::clip(song, clip).0, theme.faint, ground);
                    return;
                }
            }
        }
        let last = edit::end(clip) <= beat + step + edit::SAME;
        screen.put(cells.col, cells.row, if last { '└' } else { '│' }, if quiet { theme.grid } else { theme.faint }, ground);
    }

    fn draw_waves_down(&self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        for slot in &layout.slots {
            let lane = &song.lanes[slot.index];
            for clip in &lane.clips {
                let ClipContent::Audio(audio) = &clip.content else { continue };
                let place = layout.box_of(slot, clip.start, clip.length);
                if place.intersect(screen.clip()).is_empty() {
                    continue;
                }
                let (Some(peaks), Some(sample)) = (link.peaks(audio.sample), song.sample(audio.sample)) else { continue };
                let per_px = edit::seconds(song, 1.0 / layout.px_per_beat);
                let length = edit::seconds(song, clip.length);
                let sound = Sound { audio, peaks: &peaks, rate: f64::from(sample.rate), length, per_px };
                let color = if clip.muted || !scene.sounds(lane) { theme.grid } else { theme.background.mix(theme.audio, 0.45) };
                // The first row holds the name.
                let name = Rect { y: place.y + 16, h: place.h - 16, ..place };
                let wave = Rect { x: place.x + 16, w: place.w - 16, ..place };
                screen.clipped(name, |screen| draw_wave(screen, &sound, wave, false, color));
            }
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
            let end = edit::song_end(song);
            if end > 0.0 {
                screen.hline(body.x, layout.px_of(end), body.w, theme.dim);
            }
            if let Some(at) = scene.playing {
                screen.hline(body.x, layout.px_of(at), body.w, theme.live);
            }
        });
    }
}
