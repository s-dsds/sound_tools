//! The screen: the list of the pool, the title, the numbers under the wave, and what lies over all of it.

use crate::process::CURVES;
use crate::tools::Tool;
use crate::{Over, SamplesView};
use hum_screen::widgets::{panel, List, ListItem};
use hum_screen::{Align, Cells, Color, Font, Rect, Screen, Theme};
use hum_song::{LoopMode, Sample};
use hum_ui::{piano, Ctx};
use sample_ops::to_db;

/// Selections longer than this many frames are measured on a thread.
const MEASURED: usize = 1 << 17;

/// Loudness is defined over windows of this many seconds; of less it says nothing.
const LOUD: f64 = 0.4;

/// "1.392", "2:05.10": a length in the list.
fn time(seconds: f64) -> String {
    if seconds < 60.0 {
        return format!("{seconds:.3}");
    }
    let minutes = (seconds / 60.0).floor();
    format!("{minutes:.0}:{:04.1}", seconds - minutes * 60.0)
}

fn khz(rate: u32) -> String {
    format!("{:.1}", f64::from(rate) / 1000.0)
}

fn db(level: f64) -> String {
    if level < -120.0 { "silent".into() } else { format!("{level:.1} dB") }
}

fn item(index: usize, sample: &Sample) -> ListItem {
    let seconds = sample.frames as f64 / f64::from(sample.rate.max(1));
    let channels = if sample.channels > 1 { "st" } else { "mo" };
    let marks = (if sample.looping.is_some() { 'L' } else { ' ' }, if sample.slices.is_empty() { ' ' } else { 'S' });
    let detail = format!("{:>7} {:>5} {channels} {}{}", time(seconds), khz(sample.rate), marks.0, marks.1);
    ListItem::new(format!("{:02X} {}", index + 1, sample.name), detail)
}

/// A name and its value beside it.
fn field(s: &mut Screen, t: &Theme, col: i32, row: i32, name: &str, value: &str, fg: Color) {
    s.print(col, row, name, t.dim, t.panel);
    s.print(col + 9, row, value, fg, t.panel);
}

impl SamplesView {
    pub(crate) fn draw_all(&mut self, ctx: &mut Ctx, s: &mut Screen, area: Cells) {
        s.with_font(Font::Tall, |s| {
            // Not under the pictures, which have a ground of their own.
            let (all, pictures) = (s.rect_of(area), self.layout.ground());
            let right = Rect::new(pictures.right(), pictures.y, all.right() - pictures.right(), pictures.h);
            let below = Rect::new(all.x, pictures.bottom(), all.w, all.bottom() - pictures.bottom());
            for rect in [Rect { h: pictures.y - all.y, ..all }, Rect { w: pictures.x - all.x, ..all }, right, below] {
                s.fill_rect(rect, ctx.theme.panel);
            }
            self.draw_pool(ctx, s);
            self.draw_title(ctx, s);
            self.draw_pictures(ctx, s);
            self.draw_notes(ctx, s);
            self.draw_numbers(ctx, s);
            self.draw_hint(ctx, s);
            // Between the list and the wave.
            let gap = s.rect_of(Cells { col: self.layout.pool.right(), cols: 1, ..self.layout.pool });
            s.vline(gap.x + 3, gap.y, gap.h, ctx.theme.grid);
            self.draw_over(ctx, s);
        });
    }

    fn draw_pool(&mut self, ctx: &Ctx, s: &mut Screen) {
        let t = ctx.theme;
        let samples = &ctx.song().samples;
        let pool = self.layout.pool;
        let (title, below) = pool.split_top(1);
        self.draw_bar(s, t, title, "Samples", &format!("{}", samples.len()), self.in_pool);
        let (head, list) = below.split_top(2);
        let head = head.line(1);
        s.print(head.col + 1, head.row, "Nr Name", t.faint, t.panel);
        s.print_right(head.right() - 3, head.row, "sec   kHz ch", t.faint, t.panel);
        // Only when something is new: filling a list scrolls it back.
        let same = self.pool.items().len() == samples.len()
            && samples.iter().enumerate().all(|(i, sample)| self.pool.items()[i] == item(i, sample));
        if !same {
            self.pool.set_items(samples.iter().enumerate().map(|(i, sample)| item(i, sample)));
        }
        let at = samples.iter().position(|sample| Some(sample.id) == self.shown);
        if let Some(at) = at.filter(|at| self.pool.selected() != Some(*at)) {
            self.pool.select(at);
        }
        let list = Cells { col: list.col + 1, cols: list.cols - 1, ..list };
        self.pool.draw(s, t, list, self.in_pool);
    }

    /// A line on raised ground: a name, and what is to be said of it.
    fn draw_bar(&self, s: &mut Screen, t: &Theme, cells: Cells, name: &str, detail: &str, active: bool) {
        s.print_in(cells, Align::Left, "", t.dim, t.raised);
        let after = s.print(cells.col + 1, cells.row, name, if active { t.accent } else { t.text }, t.raised);
        let rest = Cells { col: after + 2, cols: cells.right() - after - 3, ..cells };
        s.print_in(rest, Align::Left, detail, t.dim, t.raised);
    }

    fn draw_title(&self, ctx: &Ctx, s: &mut Screen) {
        let t = ctx.theme;
        let line = self.layout.editor.line(0);
        let Some(sample) = &self.sample else {
            return self.draw_bar(s, t, line, "Sample", "", !self.in_pool);
        };
        let number = ctx.song().samples.iter().position(|other| other.id == sample.id).map_or(0, |at| at + 1);
        let rate = self.clock(ctx).rate;
        let file = std::path::Path::new(&sample.file).file_name().map_or(sample.file.clone(), |name| name.to_string_lossy().into());
        let channels = if sample.channels > 1 { "stereo" } else { "mono" };
        let mut detail = format!("{file}   {rate:.0} Hz   {channels}   {} s", time(self.frames as f64 / rate));
        if !sample.slices.is_empty() {
            detail.push_str(&format!("   {} slices", sample.slices.len() + 1));
        }
        self.draw_bar(s, t, line, &format!("{number:02X} {}", sample.name), &detail, !self.in_pool);
        let zoom = format!("zoom {}", self.place.scale.name());
        s.print_right(line.right() - 1, line.row, &zoom, t.dim, t.raised);
    }

    /// Why there is no wave to see.
    fn draw_notes(&self, ctx: &Ctx, s: &mut Screen) {
        let t = ctx.theme;
        let failed = self.failed.as_ref().filter(|(id, _)| Some(*id) == self.shown);
        if self.sample.is_none() {
            let lines = ["The pool is empty", "Ctrl+O loads a sound", "Ctrl+Shift+O loads any file at all as raw sound"];
            self.draw_note(s, t, &lines);
        } else if let Some((_, why)) = failed.filter(|_| self.wave.data.is_none()) {
            self.draw_note(s, t, &["This sound could not be loaded", why, "Alt+R takes another file for it"]);
        } else if self.wave.data.is_none() {
            self.draw_note(s, t, &["Loading…"]);
        }
    }

    fn draw_numbers(&mut self, ctx: &Ctx, s: &mut Screen) {
        let t = ctx.theme;
        let info = self.layout.info;
        let line = s.rect_of(info);
        s.hline(line.x, line.y - 2, line.w, t.grid);
        let Some(sample) = self.sample.clone() else { return };
        let clock = self.clock(ctx);
        let selected = self.place.selection();
        let at = |i: usize| info.row + i as i32;

        // Places, in all three ways of counting.
        let mut col = info.col + 1;
        let places = [
            ("Cursor", Some(self.place.cursor)),
            ("Start", selected.as_ref().map(|range| range.start)),
            ("End", selected.as_ref().map(|range| range.end)),
            ("Length", selected.as_ref().map(|range| range.len())),
        ];
        for (i, (name, frames)) in places.into_iter().enumerate() {
            s.print(col, at(i), name, t.dim, t.panel);
            let Some(frames) = frames else {
                s.print_right(col + 18, at(i), "-", t.faint, t.panel);
                continue;
            };
            let fg = if i == 0 && selected.is_none() { t.accent } else { t.text };
            s.print_right(col + 18, at(i), &format!("{frames}"), fg, t.panel);
            s.print_right(col + 30, at(i), &format!("{:.4} s", clock.seconds(frames)), t.text, t.panel);
            s.print_right(col + 42, at(i), &format!("{:.3} b", clock.beats(frames)), t.text, t.panel);
        }
        col += 45;
        let rule = |s: &mut Screen, col: i32| {
            let rect = s.rect_of(Cells::new(col - 2, info.row, 1, info.rows));
            s.vline(rect.x + 4, rect.y, rect.h, t.grid);
        };

        // Levels: under the cursor, and of the selection or everything.
        rule(s, col);
        let level = self.wave.data.as_ref().map(|data| {
            let at = self.place.cursor.min(data.frames().saturating_sub(1));
            let highest = data.channels().iter().filter_map(|c| c.get(at)).fold(0.0f32, |most, v| most.max(v.abs()));
            to_db(f64::from(highest))
        });
        field(s, t, col, at(0), "Level", &level.map_or("-".into(), db), t.text);
        if let Some(data) = self.wave.data.clone().filter(|_| self.drag.is_none()) {
            self.measured.refresh(&data, selected.clone().unwrap_or(0..data.frames()), MEASURED);
        }
        match &self.measured.levels {
            Some(levels) if self.wave.data.is_some() => {
                let peak = if levels.peak > -0.005 { t.record } else { t.text };
                field(s, t, col, at(1), "Peak", &db(levels.peak), peak);
                field(s, t, col, at(2), "Mean", &db(levels.rms), t.text);
                let loudness = levels.loudness.filter(|loudness| *loudness > -120.0);
                let long = selected.as_ref().map_or(self.frames, |range| range.len());
                if clock.seconds(long) < LOUD {
                    field(s, t, col, at(3), "Loudness", "too short", t.faint);
                } else {
                    field(s, t, col, at(3), "Loudness", &loudness.map_or("silent".into(), |l| format!("{l:.1} LUFS")), t.text);
                }
            }
            _ => ["Peak", "Mean", "Loudness"].iter().enumerate().for_each(|(i, name)| field(s, t, col, at(i + 1), name, "…", t.faint)),
        }
        col += 21;

        rule(s, col);
        match (self.turn(), sample.looping) {
            (Some(turn), Some(looping)) => {
                let mode = if looping.mode == LoopMode::PingPong { "ping-pong" } else { "forward" };
                field(s, t, col, at(0), "Loop", mode, t.good);
                field(s, t, col, at(1), "Start", &turn.start.to_string(), t.text);
                field(s, t, col, at(2), "End", &turn.end.to_string(), t.text);
                field(s, t, col, at(3), "Length", &format!("{:.3} b", clock.beats(turn.len())), t.text);
            }
            _ => {
                field(s, t, col, at(0), "Loop", "off", t.faint);
                s.print(col, at(1), "Ctrl+L loops the", t.faint, t.panel);
                s.print(col, at(2), "selection", t.faint, t.panel);
            }
        }
        col += 21;

        rule(s, col);
        field(s, t, col, at(0), "Root", &format!("{} {:+.0}", piano::name(sample.root), sample.cents), t.text);
        field(s, t, col, at(1), "Tempo", &format!("{:.2}", clock.tempo), t.text);
        field(s, t, col, at(2), "Fades", CURVES[self.curve].1, t.text);
        field(s, t, col, at(3), "Stretch", &self.way.name(), t.text);
        if info.right() - col >= 42 {
            col += 27;
            rule(s, col);
            field(s, t, col, at(0), "Mouse", if self.is_pencil() { "draws" } else { "selects" }, t.text);
            field(s, t, col, at(1), "Copied", &self.copied(), t.text);
            field(s, t, col, at(2), "Tall", &format!("x{:.1}", self.tall), t.text);
            let here = self.slice_here();
            let slice = self.slices().iter().position(|slice| *slice == here);
            let slice = slice.filter(|_| !sample.slices.is_empty());
            field(s, t, col, at(3), "Slice", &slice.map_or("-".into(), |i| format!("{:X}", i + 1)), t.text);
        }
    }

    fn copied(&self) -> String {
        self.clip.as_ref().map_or("nothing".into(), |clip| format!("{} s", time(clip.duration())))
    }

    /// The last line: what goes on, or the keys that are wanted most.
    fn draw_hint(&self, ctx: &Ctx, s: &mut Screen) {
        let t = ctx.theme;
        let line = self.layout.hint;
        s.print_in(line, Align::Left, "", t.dim, t.raised);
        let inside = Cells { col: line.col + 1, cols: line.cols - 2, ..line };
        let (name, rest): (String, String) = if let Some(working) = &self.working {
            let percent = working.job.percent();
            let done = (percent as usize / 5).min(20);
            let bar = format!("{}{}", "█".repeat(done), "░".repeat(20 - done));
            (format!("Working: {}", working.label), format!("{bar} {percent} %   Esc stops it"))
        } else {
            match &self.tool {
                Some(tool @ Tool::Hits { sensitivity, .. }) => {
                    let now = self.sample.as_ref().map_or(&[][..], |sample| &sample.slices);
                    let slices = tool.slices(now, self.frames).map_or(0, |slices| slices.len() + 1);
                    let done = (sensitivity * 20.0).round() as usize;
                    let bar = format!("{}{}", "█".repeat(done), "░".repeat(20 - done.min(20)));
                    let keys = "Left Right fewer or more   Enter takes them   Esc leaves";
                    (format!("Slice by hits: {slices} slices"), format!("{bar} {:.0} %   {keys}", sensitivity * 100.0))
                }
                Some(Tool::Clicks { clicks, at, sensitivity, .. }) => {
                    let which = if clicks.is_empty() { "none".into() } else { format!("{} of {}", at + 1, clicks.len()) };
                    let keys = "Left Right the next   Enter repairs   Ctrl+Enter all   Up Down search finer or coarser   Esc leaves";
                    (format!("Clicks: {which}"), format!("{:.0} %   {keys}", sensitivity * 100.0))
                }
                None if self.sample.is_none() => ("Esc all commands".into(), String::new()),
                None => {
                    let keys = "Space play   Insert slice   Ctrl+H slice by hits   Alt+M amplify   Ctrl+T crop   Ctrl+L loop";
                    ("Esc all commands".into(), keys.into())
                }
            }
        };
        s.print_in(inside, Align::Left, &format!("{name}   {rest}"), t.dim, t.raised);
        let busy = self.working.is_some() || self.tool.is_some();
        s.print(inside.col, inside.row, &name, if busy { t.accent } else { t.text }, t.raised);
    }

    fn draw_over(&mut self, ctx: &Ctx, s: &mut Screen) {
        let t = ctx.theme;
        match &mut self.over {
            Over::Nothing => {}
            Over::Menu { menu, at, .. } => menu.draw(s, t, at.0, at.1),
            Over::Ask { prompt, .. } => prompt.draw(s, t),
            Over::Confirm { prompt, .. } => prompt.draw(s, t),
            Over::Machines { list, tail, .. } => draw_machines(s, t, list, *tail),
        }
    }
}

fn draw_machines(s: &mut Screen, t: &Theme, list: &mut List, tail: f64) {
    let rows = (list.items().len() as i32).clamp(3, 20);
    let cells = s.cells().centered(60, rows + 5);
    s.fill_rect(s.area(), Color::BLACK.alpha(120));
    let inside = panel(s, t, cells, "Process through a machine", true).inset_xy(1, 0);
    list.draw(s, t, Cells { rows, ..inside }, true);
    let below = inside.line(rows + 1);
    s.print(below.col, below.row, "Tail", t.dim, t.panel);
    s.print(below.col + 6, below.row, &format!("{tail:.1} s"), t.text, t.panel);
    s.print_in(inside.line(rows + 2), Align::Left, "Left Right tail   Enter goes   Esc leaves", t.dim, t.panel);
}
