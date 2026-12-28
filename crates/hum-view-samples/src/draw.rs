//! The screen: the list of the pool, the title, the last line, and what lies over all of it.

use crate::tools::Tool;
use crate::{Over, SamplesView};
use hum_screen::widgets::ListItem;
use hum_screen::{Align, Cells, Font, Rect, Screen, Theme};
use hum_song::Sample;
use hum_ui::Ctx;

/// Columns from which the list of the pool has room for more than names and lengths.
const BRIEF: i32 = 35;

/// "1.392", "2:05.10": a length in the list.
pub fn time(seconds: f64) -> String {
    if seconds < 60.0 {
        return format!("{seconds:.3}");
    }
    let minutes = (seconds / 60.0).floor();
    format!("{minutes:.0}:{:04.1}", seconds - minutes * 60.0)
}

/// The first of these pairs that goes into so many columns, or the last.
fn fitting<const N: usize>(cols: i32, forms: [(String, String); N]) -> (String, String) {
    let fits = |(name, rest): &&(String, String)| (name.chars().count() + rest.chars().count()) as i32 + 3 <= cols;
    forms.iter().find(fits).or(forms.last()).cloned().unwrap_or_default()
}

/// As many of these beside each other as go into so many columns, and none of them in part.
fn whole(facts: impl IntoIterator<Item = String>, cols: i32) -> String {
    let mut line = String::new();
    for fact in facts {
        let gap = if line.is_empty() { "" } else { "   " };
        if (line.chars().count() + gap.len() + fact.chars().count()) as i32 > cols {
            break;
        }
        line = line + gap + &fact;
    }
    line
}

fn khz(rate: u32) -> String {
    format!("{:.1}", f64::from(rate) / 1000.0)
}

/// `brief`: only its length, where the list is narrow.
fn item(index: usize, sample: &Sample, brief: bool) -> ListItem {
    let seconds = sample.frames as f64 / f64::from(sample.rate.max(1));
    if brief {
        return ListItem::new(format!("{:02X} {}", index + 1, sample.name), time(seconds));
    }
    let channels = if sample.channels > 1 { "st" } else { "mo" };
    let marks = (if sample.looping.is_some() { 'L' } else { ' ' }, if sample.slices.is_empty() { ' ' } else { 'S' });
    let detail = format!("{:>7} {:>5} {channels} {}{}", time(seconds), khz(sample.rate), marks.0, marks.1);
    ListItem::new(format!("{:02X} {}", index + 1, sample.name), detail)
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
        let brief = pool.cols < BRIEF;
        s.print_right(head.right() - if brief { 1 } else { 3 }, head.row, if brief { "sec" } else { "sec   kHz ch" }, t.faint, t.panel);
        // Only when something is new: filling a list scrolls it back.
        let same = self.pool.items().len() == samples.len()
            && samples.iter().enumerate().all(|(i, sample)| self.pool.items()[i] == item(i, sample, brief));
        if !same {
            self.pool.set_items(samples.iter().enumerate().map(|(i, sample)| item(i, sample, brief)));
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
        let mut facts = vec![file, format!("{rate:.0} Hz"), channels.into(), format!("{} s", time(self.frames as f64 / rate))];
        if !sample.slices.is_empty() {
            facts.push(format!("{} slices", sample.slices.len() + 1));
        }
        let name = format!("{number:02X} {}", sample.name);
        let zoom = format!("zoom {}", self.place.scale.name());
        let detail = whole(facts, line.cols - (name.chars().count() + zoom.chars().count()) as i32 - 6);
        self.draw_bar(s, t, line, &name, &detail, !self.in_pool);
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
            let label = format!("Working: {}", working.label);
            fitting(inside.cols, [
                (label.clone(), format!("{bar} {percent} %   Esc stops it")),
                (label, format!("{percent} %   Esc stops it")),
                ("Working".into(), format!("{percent} %   Esc stops it")),
            ])
        } else {
            match &self.tool {
                Some(tool @ Tool::Hits { sensitivity, .. }) => {
                    let now = self.sample.as_ref().map_or(&[][..], |sample| &sample.slices);
                    let slices = tool.slices(now, self.frames).map_or(0, |slices| slices.len() + 1);
                    let done = (sensitivity * 20.0).round() as usize;
                    let bar = format!("{}{}", "█".repeat(done), "░".repeat(20 - done.min(20)));
                    let keys = "Left Right fewer or more   Enter takes them   Esc leaves";
                    let (name, now) = (format!("Slice by hits: {slices} slices"), format!("{:.0} %", sensitivity * 100.0));
                    fitting(inside.cols, [
                        (name.clone(), format!("{bar} {now}   {keys}")),
                        (name.clone(), format!("{now}   {keys}")),
                        (name, format!("{now}   ← →   Enter takes them   Esc leaves")),
                        (format!("{slices} slices"), format!("{now}   ← →   Enter   Esc")),
                    ])
                }
                Some(Tool::Clicks { clicks, at, sensitivity, .. }) => {
                    let which = if clicks.is_empty() { "none".into() } else { format!("{} of {}", at + 1, clicks.len()) };
                    let keys = "Left Right the next   Enter repairs   Ctrl+Enter all   Up Down search finer or coarser   Esc leaves";
                    let (name, now) = (format!("Clicks: {which}"), format!("{:.0} %", sensitivity * 100.0));
                    fitting(inside.cols, [
                        (name.clone(), format!("{now}   {keys}")),
                        (name.clone(), format!("{now}   ← → next   Enter repairs   Ctrl+Enter all   ↑ ↓ search   Esc leaves")),
                        (name, format!("{now}   ← →   Enter   Esc")),
                    ])
                }
                None if self.sample.is_none() => ("Esc all commands".into(), String::new()),
                None => {
                    let keys = ["Space play", "Insert slice", "Ctrl+H slice by hits", "Alt+M amplify", "Ctrl+T crop", "Ctrl+L loop"];
                    let taken = if self.page_mark().is_some() { self.layout.more().cols } else { 0 };
                    ("Esc all commands".into(), whole(keys.map(String::from), inside.cols - 19 - taken))
                }
            }
        };
        s.print_in(inside, Align::Left, &format!("{name}   {rest}"), t.dim, t.raised);
        if let Some(mark) = self.page_mark().filter(|_| self.working.is_none() && self.tool.is_none()) {
            let cells = self.layout.more();
            s.print_in(cells, Align::Right, &mark, t.accent, t.raised);
        }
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
            Over::Effects(effects) => effects.draw(s, t),
        }
    }
}
