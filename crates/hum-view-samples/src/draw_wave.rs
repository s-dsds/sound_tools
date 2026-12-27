//! The pictures of the sound: the overview, the ruler, the flags of the slices, and the wave with all that lies on it.

use crate::layout::{BAND, GUTTER};
use crate::mouse::Drag;
use crate::tools::Tool;
use crate::SamplesView;
use hum_screen::{Color, Font, Rect, Screen, Theme};
use hum_song::LoopMode;
use hum_ui::Ctx;
use sample_kit::sample::Peaks;
use std::ops::Range;

/// Frames on a pixel from which the peaks are drawn instead of the samples.
const PEAKS: f64 = 64.0;
/// Pixels for a frame from which samples are dots.
const DOTS: f64 = 4.0;
/// Least pixels between two numbers on the ruler.
const APART: f64 = 90.0;
/// Least pixels between two lines of the level scale.
const LINES: i32 = 22;

/// One above the other, with a line between them.
pub fn lanes(wave: Rect, count: usize) -> Vec<Rect> {
    let count = count.max(1) as i32;
    let high = (wave.h - (count - 1)) / count;
    (0..count).map(|i| Rect { y: wave.y + i * (high + 1), h: high, ..wave }).collect()
}

/// The steps of the ruler: a number at every `major`, a small tick at every `minor`, in seconds or beats.
fn steps(units_per_px: f64, beats: bool) -> (f64, f64) {
    let least = APART * units_per_px;
    // Halves and quarters of a beat; finer than a sixteenth of one, short numbers are worth more.
    if beats && least > 1.0 / 32.0 {
        let mut step = 1.0 / 16.0;
        while step < least {
            step *= 2.0;
        }
        return (step, step / 4.0);
    }
    let mut ten = 10f64.powf(least.log10().floor());
    loop {
        for (times, parts) in [(1.0, 10.0), (2.0, 4.0), (5.0, 5.0)] {
            if ten * times >= least {
                return (ten * times, ten * times / parts);
            }
        }
        ten *= 10.0;
    }
}

/// A place on the ruler with as many digits as the step needs.
fn mark(value: f64, step: f64, beats: bool) -> String {
    let digits = (0..9).find(|digits| {
        let scaled = step * 10f64.powi(*digits);
        (scaled - scaled.round()).abs() < 1e-6 * scaled.max(1.0)
    });
    let digits = digits.unwrap_or(9) as usize;
    if beats || value < 60.0 {
        return format!("{value:.digits$}");
    }
    let minutes = (value / 60.0 + 1e-9).floor();
    let width = if digits > 0 { digits + 3 } else { 2 };
    format!("{minutes:.0}:{:0width$.digits$}", (value - minutes * 60.0).max(0.0))
}

impl SamplesView {
    pub(crate) fn lane_count(&self) -> usize {
        let stereo = self.wave.data.as_ref().is_some_and(|data| data.channels().len() > 1);
        if self.both && stereo { 2 } else { 1 }
    }

    pub(crate) fn draw_pictures(&mut self, ctx: &Ctx, s: &mut Screen) {
        let t = ctx.theme;
        let layout = self.layout;
        s.fill_rect(layout.ground(), t.background);
        if layout.wave.h < 16 || self.frames == 0 {
            return;
        }
        self.draw_overview(s, t);
        let gutter = |s: &mut Screen, y: i32, text: &str| {
            s.print_px(layout.wave.x - 8 * (text.chars().count() as i32 + 1), y, text, t.dim, Color::NONE);
        };
        gutter(s, layout.overview.y + 8, "all");
        gutter(s, layout.ruler.y, if self.beats { "beat" } else { "sec" });
        gutter(s, layout.flags.y, "cut");
        let selected = self.place.selection();
        if let Some(range) = &selected {
            let (from, to) = self.span(range);
            let around = layout.pictures();
            s.clipped(around, |s| s.fill_rect(Rect::new(from, around.y, (to - from).max(1), around.h), t.selection()));
        }
        self.draw_ruler(ctx, s);
        let lanes = lanes(layout.wave, self.lane_count());
        for (i, lane) in lanes.iter().enumerate() {
            self.draw_lane(s, t, *lane, (lanes.len() > 1).then_some(i), selected.as_ref());
            if i > 0 {
                s.hline(lane.x - GUTTER * 8, lane.y - 1, lane.w + GUTTER * 8, t.grid);
            }
        }
        s.clipped(Rect { x: layout.wave.x, y: layout.ruler.y, h: layout.wave.bottom() - layout.ruler.y, ..layout.wave }, |s| {
            self.draw_flags(s, t);
            self.draw_cursors(ctx, s);
        });
    }

    /// The pixels a range of frames covers.
    fn span(&self, range: &Range<usize>) -> (i32, i32) {
        let left = self.layout.wave.x;
        (left + self.place.scale.x(range.start), left + self.place.scale.x(range.end))
    }

    fn draw_overview(&self, s: &mut Screen, t: &Theme) {
        let area = self.layout.overview;
        let per_px = self.frames as f64 / f64::from(area.w.max(1));
        let x = |frame: f64| area.x + (frame / per_px).round() as i32;
        let (first, last) = (self.place.scale.first, self.place.scale.first + self.place.scale.span());
        let (from, to) = (x(first), x(last.min(self.frames as f64)).max(x(first) + 2));
        let whole = self.place.scale.is_whole(self.frames);
        s.fill_rect(area, t.panel);
        if !whole {
            s.fill_rect(Rect::new(from, area.y, to - from, area.h), t.raised);
        }
        if let Some(range) = self.place.selection() {
            let from = x(range.start as f64);
            s.fill_rect(Rect::new(from, area.y, (x(range.end as f64) - from).max(1), area.h), t.selection());
        }
        let Some(peaks) = &self.wave.mix else { return };
        let mut columns = Columns::new(area.y + area.h / 2, f64::from(area.h / 2 - 1));
        for i in 0..area.w {
            let at = f64::from(i) * per_px;
            let inside = whole || (area.x + i >= from && area.x + i < to);
            let [low, high] = if per_px >= PEAKS { peaks.range(at, at + per_px, per_px) } else { self.samples(None, at, at + per_px) };
            columns.add(s, area.x + i, low, high, if inside { t.audio } else { t.grid });
        }
        columns.paint(s);
        if !whole {
            s.vline(from, area.y, area.h, t.dim);
            s.vline(to - 1, area.y, area.h, t.dim);
        }
    }

    /// Lowest and highest sample from one place to another, of a channel or of the mix.
    fn samples(&self, channel: Option<usize>, from: f64, to: f64) -> [f32; 2] {
        let Some(data) = &self.wave.data else {
            return self.wave.mix.as_ref().map_or([0.0; 2], |peaks| peaks.range(from, to, to - from));
        };
        let first = from.max(0.0) as usize;
        // One more, so that neighbours touch.
        let range = first.min(data.frames())..(to.max(0.0) as usize + 1).min(data.frames());
        let fold = |values: &mut dyn Iterator<Item = f32>| {
            let [low, high] = values.fold([f32::MAX, f32::MIN], |[low, high], v| [low.min(v), high.max(v)]);
            if low <= high { [low, high] } else { [0.0; 2] }
        };
        match (channel.and_then(|channel| data.channels().get(channel)), data.channels()) {
            (Some(channel), _) => fold(&mut channel[range].iter().copied()),
            (None, [only]) => fold(&mut only[range].iter().copied()),
            (None, [left, right, ..]) => fold(&mut left[range.clone()].iter().zip(&right[range]).map(|(a, b)| (a + b) * 0.5)),
            _ => [0.0; 2],
        }
    }

    fn draw_lane(&self, s: &mut Screen, t: &Theme, lane: Rect, channel: Option<usize>, selected: Option<&Range<usize>>) {
        let middle = lane.y + lane.h / 2;
        let full = f64::from(lane.h / 2 - 2).max(1.0);
        self.draw_levels(s, t, lane, channel, middle, full);
        let half = full * self.tall;
        let scale = self.place.scale;
        let bright = t.audio.mix(t.text, 0.45);
        let inside = selected.map_or((0, 0), |range| self.span(range));
        let color = |x: i32| if x >= inside.0 && x < inside.1 { bright } else { t.audio };
        s.clipped(lane, |s| {
            s.hline(lane.x, middle, lane.w, t.grid);
            if scale.per_px < 1.0 {
                return self.draw_dots(s, lane, channel, middle, half, &color);
            }
            let peaks: Option<&Peaks> = match channel {
                Some(channel) => self.wave.sides.get(channel).or(self.wave.mix.as_deref()),
                None => self.wave.mix.as_deref(),
            };
            let mut columns = Columns::new(middle, half);
            // Red where it is cut off at full level.
            let mut cut = Vec::new();
            for i in 0..lane.w {
                let (from, to) = (scale.frame_at(i), scale.frame_at(i + 1));
                if from >= self.frames as f64 {
                    break;
                }
                let [low, high] = match peaks {
                    Some(peaks) if scale.per_px >= PEAKS => peaks.range(from, to, scale.per_px),
                    _ => self.samples(channel, from, to),
                };
                columns.add(s, lane.x + i, low, high, color(lane.x + i));
                if low <= -0.9995 {
                    cut.push((lane.x + i, (middle + half as i32 - 2).min(lane.bottom() - 3)));
                }
                if high >= 0.9995 {
                    cut.push((lane.x + i, (middle - half as i32).max(lane.y)));
                }
            }
            columns.paint(s);
            cut.into_iter().for_each(|(x, y)| s.vline(x, y, 3, t.record));
        });
    }

    /// Lines at every 6 dB, with their numbers beside the wave.
    fn draw_levels(&self, s: &mut Screen, t: &Theme, lane: Rect, channel: Option<usize>, middle: i32, full: f64) {
        let mut last = lane.h;
        for step in 0..12 {
            let off = (full * self.tall / 2f64.powi(step)).round() as i32;
            if off > full as i32 || last - off < LINES || off < LINES {
                continue;
            }
            last = off;
            for y in [middle - off, middle + off] {
                s.hline(lane.x, y, lane.w, t.raised);
                s.hline(lane.x - 4, y, 4, t.grid);
                let text = format!("{}", -6 * step);
                let place = (y - 8).clamp(lane.y, lane.bottom() - 16);
                s.print_px(lane.x - 8 * (text.len() as i32 + 1), place, &text, t.faint, Color::NONE);
            }
        }
        if let Some(name) = channel.and_then(|channel| ["L", "R"].get(channel)) {
            s.print_px(lane.x - GUTTER * 8 + 4, middle - 8, name, t.dim, Color::NONE);
        }
    }

    /// Closer than one sample on a pixel: lines from sample to sample, and dots where there is room for them.
    fn draw_dots(&self, s: &mut Screen, lane: Rect, channel: Option<usize>, middle: i32, half: f64, color: &dyn Fn(i32) -> Color) {
        let Some(data) = &self.wave.data else { return };
        let scale = self.place.scale;
        let value = |frame: usize| match channel.and_then(|channel| data.channels().get(channel)) {
            Some(channel) => channel[frame],
            None => data.channels().iter().map(|c| c[frame]).sum::<f32>() / data.channels().len().max(1) as f32,
        };
        let first = (scale.first.max(0.0) as usize).saturating_sub(1);
        let last = (scale.frame_at(lane.w).ceil() as usize + 1).min(data.frames());
        let dots = scale.px_per_frame() >= DOTS;
        let mut before: Option<(i32, i32)> = None;
        for frame in first..last {
            let (x, y) = (lane.x + scale.x(frame), middle - (f64::from(value(frame)) * half).round() as i32);
            if let Some((x0, y0)) = before {
                s.line(x0, y0, x, y, color(x0));
            }
            if dots {
                s.fill_rect(Rect::new(x - 1, y - 1, 3, 3), color(x).mix(Color::WHITE, 0.4));
            }
            before = Some((x, y));
        }
    }

    fn draw_ruler(&self, ctx: &Ctx, s: &mut Screen) {
        let t = ctx.theme;
        let (ruler, wave) = (self.layout.ruler, self.layout.wave);
        let clock = self.clock(ctx);
        let one = if self.beats { clock.beats_to_seconds(1.0) } else { 1.0 } * clock.rate;
        let scale = self.place.scale;
        let (major, minor) = steps(scale.per_px / one, self.beats);
        let parts = (major / minor).round() as u64;
        let first = (scale.first / one / minor).ceil().max(0.0) as u64;
        s.clipped(Rect { h: wave.bottom() - ruler.y, ..ruler }, |s| {
            s.hline(ruler.x, ruler.bottom() - 1, ruler.w, t.grid);
            for i in first.. {
                let frame = i as f64 * minor * one;
                let x = ruler.x + ((frame - scale.first) / scale.per_px).round() as i32;
                if x >= ruler.right() || frame > self.frames as f64 {
                    break;
                }
                if i % parts != 0 {
                    s.vline(x, ruler.bottom() - 4, 3, t.grid);
                    continue;
                }
                s.vline(x, ruler.y + 2, ruler.h - 3, t.grid);
                s.vline(x, wave.y, wave.h, t.raised);
                s.print_px(x + 4, ruler.y, &mark(i as f64 * minor, major, self.beats), t.dim, Color::NONE);
            }
        });
    }

    /// Slice points with their numbers, and the loop.
    fn draw_flags(&self, s: &mut Screen, t: &Theme) {
        let (flags, wave) = (self.layout.flags, self.layout.wave);
        let high = wave.bottom() - flags.y;
        let x = |frame: usize| wave.x + self.place.scale.x(frame);
        let new = self.tool.as_ref().zip(self.sample.as_ref()).and_then(|(tool, sample)| tool.slices(&sample.slices, self.frames));
        let slices = match (&new, &self.sample) {
            (Some(new), _) => new.as_slice(),
            (None, Some(sample)) => sample.slices.as_slice(),
            _ => &[],
        };
        let here = self.slice_here().start;
        if !slices.is_empty() {
            let mut free = i32::MIN;
            for (i, at) in std::iter::once(0).chain(slices.iter().map(|at| *at as usize)).enumerate() {
                let at_x = x(at);
                if at_x > wave.right() {
                    break;
                }
                let held = matches!(self.drag, Some(Drag::Slice(held, _)) if held as usize == at);
                let color = if new.is_some() { t.live } else if held || at == here { t.accent } else { t.dim };
                if at > 0 {
                    s.vline(at_x, flags.y, high, color);
                }
                let text = format!("{:X}", i + 1);
                // A number only where it does not run into the one before.
                if at_x >= free && at_x + 8 * text.len() as i32 > wave.x {
                    free = s.print_px(at_x + 4, flags.y, &text, color, Color::NONE) + 2;
                }
            }
        }
        if let (Some(turn), Some(looping)) = (self.turn(), self.sample.as_ref().and_then(|sample| sample.looping)) {
            let (from, to) = (x(turn.start), x(turn.end));
            let y = flags.bottom() - BAND;
            s.vline(from, y, wave.bottom() - y, t.good);
            s.vline(to - 1, y, wave.bottom() - y, t.good);
            s.hline(from, y + 2, to - from, t.good);
            let back = looping.mode == LoopMode::PingPong;
            let arrow = |s: &mut Screen, x: i32, way: i32| {
                (0..5).for_each(|i| s.vline(x + way * i, y + 2 - (4 - i).min(2), 1 + 2 * (4 - i).min(2), t.good));
            };
            // Which way it runs at each end.
            arrow(s, from + 1, 1);
            arrow(s, to - 2, if back { -1 } else { 1 });
        }
        if let Some(Tool::Clicks { clicks, at, .. }) = &self.tool {
            for (i, click) in clicks.iter().enumerate() {
                let color = if i == *at { t.accent } else { t.live };
                s.fill_rect(Rect::new(x(click.range.start) - 1, flags.y + 4, 3, 8), color);
            }
        }
    }

    fn draw_cursors(&self, ctx: &Ctx, s: &mut Screen) {
        let t = ctx.theme;
        let around = self.layout.pictures();
        let x = |frame: usize| around.x + self.place.scale.x(frame);
        if let Some(Drag::Pencil { path, lane, .. }) = &self.drag {
            let half = f64::from(lane.h / 2 - 2).max(1.0) * self.tall;
            let y = |value: f32| lane.y + lane.h / 2 - (f64::from(value) * half).round() as i32;
            let points: Vec<(i32, i32)> = path.iter().map(|(frame, value)| (x(*frame), y(*value))).collect();
            s.polyline(&points, 1, t.accent);
            points.iter().for_each(|(x, y)| s.fill_rect(Rect::new(x - 2, y - 2, 5, 5), t.accent));
        }
        for end in [self.place.anchor, self.place.cursor] {
            // The end of the sound lies on the first pixel outside.
            s.vline(x(end).min(around.right() - 1), around.y, around.h, t.accent);
        }
        if let Some(at) = self.playing.as_ref().and_then(|playing| playing.at(ctx.now)) {
            let (x, y) = (x(at), self.layout.ruler.y);
            s.vline(x, y, around.bottom() - y, t.live);
            s.polygon(&[(x - 5, y), (x + 6, y), (x + 1, y + 7), (x, y + 7)], t.live);
        }
    }

    /// Something to read in the middle of an empty picture.
    pub(crate) fn draw_note(&self, s: &mut Screen, t: &Theme, lines: &[&str]) {
        let wave = self.layout.wave;
        let top = (wave.y + wave.h / 2) / Font::Tall.height() - 2;
        for (i, line) in (0..).zip(lines) {
            // On the grid, so that the text can be found there; a line is left free after the first.
            let col = (wave.x + (wave.w - 8 * line.chars().count() as i32) / 2) / Font::Tall.width();
            s.print(col, top + i + i.min(1), line, if i == 0 { t.text } else { t.dim }, Color::NONE);
        }
    }
}

/// Columns painted as one block where they overlap: the pixels of a row lie side by side in memory, those of a
/// column do not, and a wave as high as the screen is mostly the same from one column to the next.
const BLOCK: usize = 16;

/// A wave on its way to the screen, a pixel at a time from the left.
struct Columns {
    middle: i32,
    half: f64,
    /// Where the first of `spans` is.
    left: i32,
    color: Color,
    /// Top and bottom of each, the bottom not included.
    spans: Vec<(i32, i32)>,
}

impl Columns {
    fn new(middle: i32, half: f64) -> Self {
        Self { middle, half, left: 0, color: Color::NONE, spans: Vec::with_capacity(BLOCK) }
    }

    fn add(&mut self, s: &mut Screen, x: i32, low: f32, high: f32, color: Color) {
        if self.spans.len() == BLOCK || color != self.color {
            self.paint(s);
        }
        if self.spans.is_empty() {
            (self.left, self.color) = (x, color);
        }
        let y = |v: f32| self.middle - (f64::from(v) * self.half).round().clamp(-1e5, 1e5) as i32;
        let span = (y(high), y(low) + 1);
        self.spans.push(span);
    }

    fn paint(&mut self, s: &mut Screen) {
        let top = self.spans.iter().map(|span| span.0).max().unwrap_or(0);
        let bottom = self.spans.iter().map(|span| span.1).min().unwrap_or(0).max(top);
        s.fill_rect(Rect::new(self.left, top, self.spans.len() as i32, bottom - top), self.color);
        for (x, (from, to)) in (self.left..).zip(self.spans.drain(..)) {
            s.vline(x, from, to.min(top) - from, self.color);
            s.vline(x, from.max(bottom), to - from.max(bottom), self.color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ruler_has_round_numbers_far_enough_apart() {
        for per_px in [1e-6, 3e-5, 0.0004, 0.0123, 0.5, 7.0] {
            for beats in [false, true] {
                let (major, minor) = steps(per_px, beats);
                assert!(major / per_px >= APART && major / per_px < 6.0 * APART, "{per_px}: {major}");
                assert!((major / minor - (major / minor).round()).abs() < 1e-9);
            }
        }
        assert_eq!(steps(0.01, false).0, 1.0);
        assert_eq!(steps(0.01, true).0, 1.0);
        assert_eq!([steps(0.002, true).0, steps(0.0001, true).0], [0.25, 0.01]);
    }

    #[test]
    fn numbers_on_the_ruler_have_as_many_digits_as_they_need() {
        assert_eq!([mark(1.0, 0.5, false), mark(0.02, 0.02, false), mark(7.0, 1.0, false)], ["1.0", "0.02", "7"]);
        assert_eq!([mark(65.0, 5.0, false), mark(120.5, 0.5, false), mark(120.0, 4.0, true)], ["1:05", "2:00.5", "120"]);
    }

    #[test]
    fn a_wave_in_blocks_is_the_same_as_column_by_column() {
        let wave = |i: i32| ((i as f32 * 0.31).sin() * 0.9 - 0.4, (i as f32 * 0.17).cos() * 0.5 + 0.6);
        let (mut blocks, mut single) = (Screen::new(100, 60), Screen::new(100, 60));
        let mut columns = Columns::new(30, 28.0);
        for i in 0..100 {
            let (a, b) = wave(i);
            let (low, high) = (a.min(b), a.max(b));
            let color = if (37..71).contains(&i) { Color::WHITE } else { Color::rgb(9, 99, 199) };
            columns.add(&mut blocks, i, low, high, color);
            let (top, bottom) = (30 - (f64::from(high) * 28.0).round() as i32, 30 - (f64::from(low) * 28.0).round() as i32);
            single.vline(i, top, bottom - top + 1, color);
        }
        columns.paint(&mut blocks);
        assert!(blocks.pixels() == single.pixels());
    }

    #[test]
    fn two_lanes_share_the_picture() {
        let both = lanes(Rect::new(0, 100, 50, 101), 2);
        assert_eq!(both, [Rect::new(0, 100, 50, 50), Rect::new(0, 151, 50, 50)]);
        assert_eq!(lanes(Rect::new(0, 0, 50, 10), 0).len(), 1);
    }
}
