//! Time running right: a row for each lane, as on a tape-style workstation.

use crate::chrome::Scene;
use crate::edit;
use crate::layout::Slot;
use crate::pictures::{draw_envelope, draw_notes, draw_wave, Sound};
use crate::state::ArrangeView;
use crate::words;
use hum_link::Link;
use hum_screen::{Color, Rect, Screen};
use hum_song::{AudioClip, Clip, ClipContent, Lane};

impl ArrangeView {
    pub(crate) fn draw_across(&mut self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let body = layout.body_px();
        let cell = (layout.px_of(scene.beat), layout.px_of(scene.beat + self.step.beats(song)));
        screen.clipped(body, |screen| {
            screen.fill_rect(Rect::new(cell.0, body.y, (cell.1 - cell.0).max(2), body.h), theme.cursor_row());
            self.draw_grid(scene, screen);
        });
        for slot in &layout.slots {
            let lane = &song.lanes[slot.index];
            screen.clipped(layout.px(slot.clips), |screen| self.draw_lane(scene, link, screen, slot, lane));
            let row = layout.px(slot.clips);
            screen.hline(row.x, row.bottom() - 1, row.w, theme.grid);
        }
        self.draw_ruler(scene, screen);
        screen.clipped(body, |screen| {
            let end = edit::song_end(song);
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
                screen.rect(Rect::new(cell.0, lane.y, (cell.1 - cell.0).max(2) + 1, lane.h - 1), theme.accent);
            }
            if let Some(at) = scene.playing {
                screen.vline(layout.px_of(at), body.y, body.h, theme.live);
            }
        });
    }

    /// Lines for the rows of the grid, beats and bars, as far as they are not too close.
    fn draw_grid(&self, scene: &Scene, screen: &mut Screen) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let body = layout.body_px();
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
    fn draw_ruler(&self, scene: &Scene, screen: &mut Screen) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let (ruler, bar) = (layout.px(layout.ruler), edit::bar(song));
        let line = ruler.h / 2;
        screen.fill_cells(layout.ruler, ' ', theme.text, theme.panel);
        screen.clipped(ruler, |screen| {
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

    fn draw_lane(&mut self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen, slot: &Slot, lane: &Lane) {
        let (layout, theme) = (scene.layout, scene.theme);
        if let Some(mark) = self.mark.filter(|_| scene.marked_lanes.contains(&lane.id)) {
            let (from, to) = (layout.px_of(mark.from), layout.px_of(mark.to));
            let row = layout.px(slot.clips);
            screen.fill_rect(Rect::new(from, row.y, to - from, row.h), theme.selection());
        }
        let silent = !scene.sounds(lane);
        let mut clips: Vec<&Clip> = lane.clips.iter().collect();
        clips.sort_by(|a, b| a.start.total_cmp(&b.start));
        for clip in clips {
            let place = layout.box_of(slot, clip.start, clip.length);
            if !place.intersect(screen.clip()).is_empty() {
                self.draw_clip(scene, link, screen, clip, place, silent);
            }
        }
        for envelope in lane.envelopes.iter().filter(|envelope| envelope.shown) {
            let edited = Some(envelope.id) == self.envelope;
            draw_envelope(screen, theme, layout, slot, envelope, edited, scene.point.filter(|_| edited));
        }
    }

    fn draw_clip(&mut self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen, clip: &Clip, place: Rect, silent: bool) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let (chosen, quiet) = (scene.chosen.contains(&clip.id), silent || clip.muted);
        let picture = layout.picture_of(place);
        let dim = |color: Color| if quiet { theme.background.mix(color, 0.35) } else { color };
        screen.fill_rect(place, if chosen { theme.selection() } else { theme.panel });
        if picture.y > place.y {
            screen.fill_rect(Rect { h: picture.y - place.y, ..place }, if chosen { theme.accent } else { theme.raised });
        }
        match &clip.content {
            ClipContent::Pattern { pattern, first_row } => {
                let lpb = song.pattern(*pattern).map_or(4, |pattern| song.lpb_of(pattern));
                if let Some(notes) = self.pictures.notes(song, *pattern) {
                    let rows = song.pattern(*pattern).map_or(1.0, |pattern| f64::from(pattern.rows.max(1)));
                    let per_row = layout.px_per_beat / f64::from(lpb);
                    // Where the pattern begins again.
                    let mut again = rows - f64::from(*first_row);
                    while rows * per_row >= 6.0 && again < clip.length * f64::from(lpb) - 1e-6 {
                        screen.vline(place.x + (again * per_row).round() as i32, picture.y, picture.h, theme.grid);
                        again += rows;
                    }
                    draw_notes(screen, notes, picture, *first_row, per_row, dim(theme.note));
                }
            }
            ClipContent::Audio(audio) => self.draw_sound(scene, link, screen, clip, audio, (place, picture), dim(theme.audio)),
        }
        screen.rect(place, if chosen { theme.accent } else { theme.grid });
        let (number, name) = words::clip(song, clip);
        let x = place.x.max(screen.clip().x) + 4;
        let ink = match (chosen && picture.y > place.y, quiet) {
            (true, _) => theme.on_accent,
            (_, true) => theme.dim,
            _ => theme.text,
        };
        let state = if clip.muted { "  mute" } else { "" };
        screen.clipped(Rect { w: place.w - 2, ..place }, |screen| {
            screen.print_px(x, place.y, &format!("{number} {name}{state}"), ink, Color::NONE);
        });
    }

    fn draw_sound(
        &self, scene: &Scene, link: &mut dyn Link, screen: &mut Screen, clip: &Clip, audio: &AudioClip,
        (place, picture): (Rect, Rect), color: Color,
    ) {
        let (song, layout, theme) = (scene.song, scene.layout, scene.theme);
        let px = |seconds: f64| (edit::beats(song, seconds) * layout.px_per_beat).round() as i32;
        if let (Some(peaks), Some(sample)) = (link.peaks(audio.sample), song.sample(audio.sample)) {
            let per_px = edit::seconds(song, 1.0 / layout.px_per_beat);
            let sound = Sound { audio, peaks: &peaks, rate: f64::from(sample.rate), length: edit::seconds(song, clip.length), per_px };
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
