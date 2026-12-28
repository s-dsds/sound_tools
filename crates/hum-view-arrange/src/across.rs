//! Time running right: a row for each lane, as on a tape-style workstation.

use crate::chrome::{Name, Scene};
use crate::edit;
use crate::layout::Slot;
use crate::pictures::{draw_envelope, draw_notes, draw_wave, Sound};
use crate::state::ArrangeView;
use crate::words;
use hum_link::Link;
use hum_screen::{Color, Rect, Screen};
use hum_song::{AudioClip, Clip, ClipContent, Lane};

impl ArrangeView {
    pub(crate) fn draw_across(&mut self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen, names: &mut Vec<Name>) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let body = layout.lanes_px();
        let from = layout.px_of(scene.beat);
        let cell = Rect { x: from, w: (layout.px_of(scene.beat + self.step.beats(song)) - from).max(2), ..body };
        screen.clipped(body, |screen| {
            self.draw_grid(scene, screen);
            screen.fill_rect(cell, theme.cursor_row());
        });
        for slot in &layout.slots {
            let lane = &song.lanes[slot.index];
            let row = layout.px(slot.clips);
            screen.clipped(row, |screen| self.draw_lane(scene, link, screen, slot, lane, names));
            screen.hline(row.x, row.bottom() - 1, row.w, theme.grid);
        }
        screen.clipped(body, |screen| {
            let end = song.length();
            if end > 0.0 {
                screen.vline(layout.px_of(end), body.y, body.h, theme.dim);
            }
            if song.loop_on {
                for beat in [song.loop_start, song.loop_end] {
                    screen.vline(layout.px_of(beat), body.y, body.h, theme.play_row());
                }
            }
            if let Some(slot) = scene.lane.and_then(|id| layout.slot(id)) {
                let lane = layout.px(slot.clips);
                let cursor = Rect { y: lane.y, w: cell.w + 1, h: lane.h - 1, ..cell };
                screen.rect(cursor, theme.accent);
                screen.rect(Rect::new(cursor.x + 1, cursor.y + 1, cursor.w - 2, cursor.h - 2), theme.accent);
            }
            if let Some(at) = scene.playing {
                screen.vline(layout.px_of(at), body.y, body.h, theme.live);
            }
        });
        self.draw_ruler(scene, screen, cell);
    }

    /// Lines for the rows of the grid, beats and bars, as far as they are not too close.
    fn draw_grid(&self, scene: &Scene, screen: &mut Screen) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let body = layout.lanes_px();
        let bar = edit::bar(song);
        let mut lines = |every: f64, color: Color, least: f64| {
            if every * layout.px_per_beat >= least {
                let mut at = (layout.from / every).ceil() * every;
                while at < layout.from + layout.span() {
                    screen.vline(layout.px_of(at), body.y, body.h, color);
                    at += every;
                }
            }
        };
        lines(self.step.beats(song), theme.panel, 8.0);
        lines(1.0, theme.panel, 12.0);
        let coarse = coarse_bars(bar * layout.px_per_beat, 10.0) * bar;
        lines(coarse, theme.raised, 0.0);
        lines(coarse * 4.0, theme.grid, 0.0);
    }

    /// Bars above the lanes, the markers above the bars, and the loop between both.
    fn draw_ruler(&self, scene: &Scene, screen: &mut Screen, cell: Rect) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let (ruler, bar) = (layout.px(layout.ruler), edit::bar(song));
        let line = ruler.h / 2;
        screen.fill_cells(layout.ruler, ' ', theme.text, theme.panel);
        screen.clipped(ruler, |screen| {
            screen.fill_rect(Rect { y: ruler.y + line, h: line, ..cell }, theme.selection());
            let numbers = coarse_bars(bar * layout.px_per_beat, 48.0) * bar;
            let mut at = (layout.from / numbers).floor() * numbers;
            while at < layout.from + layout.span() {
                let x = layout.px_of(at);
                screen.vline(x, ruler.y + line, line, theme.grid);
                screen.print_px(x + 4, ruler.y + line, &format!("{}", (at / bar).round() as i64 + 1), theme.dim, Color::NONE);
                at += numbers;
            }
            if layout.px_per_beat >= 48.0 {
                for beat in (0..=layout.span() as i64 + 1).map(|i| layout.from.floor() + i as f64).filter(|beat| beat % bar != 0.0) {
                    let x = layout.px_of(beat);
                    screen.vline(x, ruler.bottom() - 4, 4, theme.grid);
                    screen.print_px(x + 4, ruler.y + line, &format!(".{}", (beat % bar) as i64 + 1), theme.faint, Color::NONE);
                }
            }
            let (from, to) = (layout.px_of(song.loop_start), layout.px_of(song.loop_end));
            let color = if song.loop_on { theme.live } else { theme.faint };
            screen.fill_rect(Rect::new(from, ruler.bottom() - 3, to - from, 3), color);
            for (i, marker) in song.markers.iter().enumerate() {
                let x = layout.px_of(marker.at);
                let next = song.markers.get(i + 1).map_or(i32::MAX, |next| layout.px_of(next.at) - 4);
                screen.vline(x, ruler.y, line + 4, theme.text);
                screen.clipped(Rect::new(x, ruler.y, next.saturating_sub(x), line), |screen| {
                    screen.print_px(x + 4, ruler.y, &marker.name, theme.text, Color::NONE);
                });
            }
            if let Some(at) = scene.playing {
                let x = layout.px_of(at);
                screen.polygon(&[(x - 5, ruler.bottom() - 8), (x + 6, ruler.bottom() - 8), (x, ruler.bottom())], theme.live);
            }
        });
    }

    fn draw_lane(
        &mut self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen, slot: &Slot, lane: &Lane, names: &mut Vec<Name>,
    ) {
        let (layout, theme) = (scene.layout, scene.theme);
        if let Some(mark) = self.mark.filter(|_| scene.marked_lanes.contains(&lane.id)) {
            let (from, to) = (layout.px_of(mark.from), layout.px_of(mark.to));
            let row = layout.px(slot.clips);
            screen.fill_rect(Rect::new(from, row.y, to - from, row.h), theme.selection());
        }
        let silent = !scene.sounds(lane);
        let mut clips: Vec<&Clip> = lane.clips.iter().collect();
        clips.sort_by(|a, b| a.start.total_cmp(&b.start));
        for (i, clip) in clips.iter().enumerate() {
            let place = layout.box_of(slot, clip.start, clip.length);
            if !place.intersect(screen.clip()).is_empty() {
                let mut name = self.draw_clip(scene, link, screen, clip, place, silent);
                // One that begins later may lie over it.
                let until = clips.get(i + 1).map_or(i32::MAX, |next| layout.px_of(next.start)).min(place.right());
                name.room.w = until - 2 - name.room.x;
                name.room = name.room.intersect(screen.clip());
                names.push(name);
            }
        }
        for envelope in lane.envelopes.iter().filter(|envelope| envelope.shown) {
            let edited = Some(envelope.id) == self.envelope;
            draw_envelope(screen, theme, layout, slot, envelope, edited, scene.point.filter(|_| edited));
        }
    }

    fn draw_clip(&mut self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen, clip: &Clip, place: Rect, silent: bool) -> Name {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let (picked, here, quiet) = (scene.picked.contains(&clip.id), scene.chosen.contains(&clip.id), silent || clip.muted);
        let picture = layout.picture_of(place);
        let dim = |color: Color| if quiet { theme.background.mix(color, 0.35) } else { color };
        screen.fill_rect(place, if picked { theme.selection() } else { theme.panel });
        if picture.y > place.y {
            screen.fill_rect(Rect { h: picture.y - place.y, ..place }, if picked { theme.accent } else { theme.raised });
        }
        match &clip.content {
            ClipContent::Pattern { pattern, first_row } => {
                let lpb = song.pattern(*pattern).map_or(4, |pattern| song.lpb_of(pattern));
                if let Some(notes) = self.pictures.notes(song, *pattern) {
                    let rows = song.pattern(*pattern).map_or(1.0, |pattern| f64::from(pattern.rows.max(1)));
                    let per_row = layout.px_per_beat / f64::from(lpb);
                    // Where the pattern begins again, as far as it is seen: a clip may be longer than anybody can count.
                    let seen = place.intersect(screen.clip());
                    let first = rows - f64::from(*first_row);
                    let px = |row: f64| f64::from(place.x) + row * per_row;
                    let before = ((f64::from(seen.x - 1) - px(first)) / (rows * per_row)).ceil().max(0.0);
                    let mut again = first + before * rows;
                    let end = clip.length * f64::from(lpb) - 1e-6;
                    while rows * per_row >= 6.0 && again < end && px(again) < f64::from(seen.right()) {
                        screen.vline(place.x + (again * per_row).round() as i32, picture.y, picture.h, theme.grid);
                        again += rows;
                    }
                    draw_notes(screen, notes, picture, *first_row, per_row, dim(theme.note));
                }
            }
            ClipContent::Audio(audio) => self.draw_sound(scene, link, screen, clip, audio, (place, picture), dim(theme.audio)),
        }
        screen.rect(place, if here { theme.accent } else { theme.grid });
        let (number, name) = words::clip(song, clip);
        let x = place.x.max(screen.clip().x) + 4;
        let ink = match (picked && picture.y > place.y, quiet) {
            (true, _) => theme.on_accent,
            _ if here => theme.accent,
            (_, true) => theme.dim,
            _ => theme.text,
        };
        let state = if clip.muted { "  mute" } else { "" };
        Name { room: place, x, text: format!("{number} {name}{state}"), ink }
    }

    fn draw_sound(
        &self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen, clip: &Clip, audio: &AudioClip,
        (place, picture): (Rect, Rect), color: Color,
    ) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let px = |seconds: f64| (clip.length * seconds / edit::lasts(song, clip) * layout.px_per_beat).round() as i32;
        let peaks = link.peaks(audio.sample);
        if let Some(sound) = peaks.as_ref().and_then(|peaks| Sound::new(song, clip, audio, peaks, layout.px_per_beat)) {
            screen.clipped(place, |screen| draw_wave(screen, &sound, picture, true, color));
        }
        let (top, bottom) = (picture.y + 1, picture.bottom() - 2);
        let (into, out) = (place.x + px(audio.fade_in), place.right() - 1 - px(audio.fade_out));
        if audio.fade_in > 0.0 {
            screen.line(place.x, bottom, into, top, theme.text);
        }
        if audio.fade_out > 0.0 {
            screen.line(out, top, place.right() - 1, bottom, theme.text);
        }
        if scene.chosen.contains(&clip.id) && place.w > 24 {
            for x in [into, out] {
                screen.fill_rect(Rect::new(x - 3, top - 1, 6, 6), theme.text);
            }
        }
    }
}

/// 1, 4, 16, … bars: the fewest that take so many pixels.
fn coarse_bars(bar_px: f64, least: f64) -> f64 {
    let mut bars = 1.0;
    while bars * bar_px < least && bars < 1e6 {
        bars *= if least > 20.0 { 2.0 } else { 4.0 };
    }
    bars
}
