//! The numbers under the wave. They stand in blocks side by side; where the window is too narrow for all of them, the
//! rest goes below, and where it is too low for that as well, one leafs through them.

use crate::draw::time;
use crate::process::CURVES;
use crate::SamplesView;
use hum_screen::{Cells, Color, Screen, Theme};
use hum_song::{LoopMode, Sample};
use hum_ui::{piano, Ctx};
use sample_ops::to_db;
use std::ops::Range;

/// Lines of a block.
pub const LINES: i32 = 4;
/// Selections longer than this many frames are measured on a thread.
const MEASURED: usize = 1 << 17;
/// Loudness is defined over windows of this many seconds; of less it says nothing.
const LOUD: f64 = 0.4;

#[derive(Clone, Copy)]
enum Block {
    Places,
    Levels,
    Loop,
    Sound,
    Hand,
}

/// The blocks with the columns they fill. Between two of them stand three more.
const BLOCKS: [(Block, i32); 5] =
    [(Block::Places, 42), (Block::Levels, 19), (Block::Loop, 18), (Block::Sound, 24), (Block::Hand, 18)];
const GAP: i32 = 3;

/// Which blocks stand side by side in so many columns.
fn strips(cols: i32) -> Vec<Range<usize>> {
    let mut strips = Vec::new();
    let (mut first, mut used) = (0, 0);
    for (i, (_, wide)) in BLOCKS.iter().enumerate() {
        if i > first && used + GAP + wide > cols - 1 {
            strips.push(first..i);
            (first, used) = (i, 0);
        }
        used += wide + if i > first { GAP } else { 0 };
    }
    strips.push(first..BLOCKS.len());
    strips
}

/// The lines that the numbers get in so many columns, if they may have no more than `most`.
pub fn lines(cols: i32, most: i32) -> i32 {
    (strips(cols).len() as i32).min(most / LINES).max(1) * LINES
}

fn db(level: f64) -> String {
    if level < -120.0 { "silent".into() } else { format!("{level:.1} dB") }
}

/// Where one block stands, and the colours.
struct Pen<'a> {
    screen: &'a mut Screen,
    theme: &'a Theme,
    col: i32,
    row: i32,
}

impl Pen<'_> {
    /// A name and its value beside it.
    fn field(&mut self, line: i32, name: &str, value: &str, fg: Color) {
        self.words(line, name, self.theme.dim);
        self.screen.print(self.col + 9, self.row + line, value, fg, self.theme.panel);
    }

    fn words(&mut self, line: i32, words: &str, fg: Color) {
        self.screen.print(self.col, self.row + line, words, fg, self.theme.panel);
    }

    fn right(&mut self, line: i32, end: i32, words: &str, fg: Color) {
        self.screen.print_right(self.col + end, self.row + line, words, fg, self.theme.panel);
    }
}

impl SamplesView {
    /// How many pages the numbers have, and the one that is open.
    fn pages(&self) -> (usize, usize) {
        let shown = (self.layout.info.rows / LINES).max(1) as usize;
        let pages = strips(self.layout.info.cols).len().div_ceil(shown);
        (pages, self.page.min(pages - 1))
    }

    /// Leafs on. False if everything is on the screen.
    pub(crate) fn turn_page(&mut self, back: bool) -> bool {
        let (pages, page) = self.pages();
        self.page = (page + if back { pages - 1 } else { 1 }) % pages;
        pages > 1
    }

    /// For the last line, while there is more than can be seen.
    pub(crate) fn page_mark(&self) -> Option<String> {
        let (pages, page) = self.pages();
        (pages > 1).then(|| format!("Alt+S more {}/{pages} ", page + 1))
    }

    pub(crate) fn draw_numbers(&mut self, ctx: &Ctx, s: &mut Screen) {
        let t = ctx.theme;
        let info = self.layout.info;
        let line = s.rect_of(info);
        s.hline(line.x, line.y - 2, line.w, t.grid);
        let Some(sample) = self.sample.clone() else { return };
        let shown = (info.rows / LINES).max(1) as usize;
        let strips = strips(info.cols).into_iter().skip(self.pages().1 * shown).take(shown);
        for (row, strip) in (info.row..).step_by(LINES as usize).zip(strips) {
            if row > info.row {
                s.hline(line.x, s.rect_of(Cells::new(0, row, 1, 1)).y - 1, line.w, t.grid);
            }
            let mut col = info.col + 1;
            for (block, wide) in &BLOCKS[strip] {
                if col > info.col + 1 {
                    let rect = s.rect_of(Cells::new(col - 2, row, 1, LINES));
                    s.vline(rect.x + 4, rect.y, rect.h, t.grid);
                }
                self.draw_block(ctx, *block, &sample, &mut Pen { screen: s, theme: t, col, row });
                col += wide + GAP;
            }
        }
    }

    fn draw_block(&mut self, ctx: &Ctx, block: Block, sample: &Sample, pen: &mut Pen) {
        let t = pen.theme;
        let clock = self.clock(ctx);
        let selected = self.place.selection();
        match block {
            // In all three ways of counting.
            Block::Places => {
                let places = [
                    ("Cursor", Some(self.place.cursor)),
                    ("Start", selected.as_ref().map(|range| range.start)),
                    ("End", selected.as_ref().map(|range| range.end)),
                    ("Length", selected.as_ref().map(|range| range.len())),
                ];
                for (i, (name, frames)) in (0..).zip(places) {
                    pen.words(i, name, t.dim);
                    let Some(frames) = frames else {
                        pen.right(i, 18, "-", t.faint);
                        continue;
                    };
                    pen.right(i, 18, &format!("{frames}"), if i == 0 && selected.is_none() { t.accent } else { t.text });
                    pen.right(i, 30, &format!("{:.4} s", clock.seconds(frames)), t.text);
                    pen.right(i, 42, &format!("{:.3} b", clock.beats(frames)), t.text);
                }
            }
            // Under the cursor, and of the selection or everything.
            Block::Levels => {
                let level = self.wave.data.as_ref().map(|data| {
                    let at = self.place.cursor.min(data.frames().saturating_sub(1));
                    let highest = data.channels().iter().filter_map(|c| c.get(at)).fold(0.0f32, |most, v| most.max(v.abs()));
                    to_db(f64::from(highest))
                });
                pen.field(0, "Level", &level.map_or("-".into(), db), t.text);
                if let Some(data) = self.wave.data.clone().filter(|_| self.drag.is_none()) {
                    self.measured.refresh(&data, selected.clone().unwrap_or(0..data.frames()), MEASURED);
                }
                let Some(levels) = self.measured.levels.as_ref().filter(|_| self.wave.data.is_some()) else {
                    return (1..).zip(["Peak", "Mean", "Loudness"]).for_each(|(i, name)| pen.field(i, name, "…", t.faint));
                };
                pen.field(1, "Peak", &db(levels.peak), if levels.peak > -0.005 { t.record } else { t.text });
                pen.field(2, "Mean", &db(levels.rms), t.text);
                let loudness = levels.loudness.filter(|loudness| *loudness > -120.0);
                let long = selected.as_ref().map_or(self.frames, |range| range.len());
                if clock.seconds(long) < LOUD {
                    pen.field(3, "Loudness", "too short", t.faint);
                } else {
                    pen.field(3, "Loudness", &loudness.map_or("silent".into(), |l| format!("{l:.1} LUFS")), t.text);
                }
            }
            Block::Loop => match (self.turn(), sample.looping) {
                (Some(turn), Some(looping)) => {
                    pen.field(0, "Loop", if looping.mode == LoopMode::PingPong { "ping-pong" } else { "forward" }, t.good);
                    pen.field(1, "Start", &turn.start.to_string(), t.text);
                    pen.field(2, "End", &turn.end.to_string(), t.text);
                    pen.field(3, "Length", &format!("{:.3} b", clock.beats(turn.len())), t.text);
                }
                _ => {
                    pen.field(0, "Loop", "off", t.faint);
                    pen.words(1, "Ctrl+L loops the", t.faint);
                    pen.words(2, "selection", t.faint);
                }
            },
            Block::Sound => {
                pen.field(0, "Root", &format!("{} {:+.0}", piano::name(sample.root), sample.cents), t.text);
                pen.field(1, "Tempo", &format!("{:.2}", clock.tempo), t.text);
                pen.field(2, "Fades", CURVES[self.curve].1, t.text);
                pen.field(3, "Stretch", &self.way.name(), t.text);
            }
            Block::Hand => {
                pen.field(0, "Mouse", if self.is_pencil() { "draws" } else { "selects" }, t.text);
                let copied = self.clip.as_ref().map_or("nothing".into(), |clip| format!("{} s", time(clip.duration())));
                pen.field(1, "Copied", &copied, t.text);
                pen.field(2, "Tall", &format!("x{:.1}", self.tall), t.text);
                let here = self.slice_here();
                let slice = self.slices().iter().position(|slice| *slice == here).filter(|_| !sample.slices.is_empty());
                pen.field(3, "Slice", &slice.map_or("-".into(), |i| format!("{:X}", i + 1)), t.text);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_width_loses_a_block_and_no_strip_is_wider_than_there_is_room() {
        for cols in 43..200 {
            let strips = strips(cols);
            assert_eq!(strips.iter().flat_map(|strip| strip.clone()).collect::<Vec<_>>(), [0, 1, 2, 3, 4], "{cols}");
            for strip in strips {
                let wide: i32 = BLOCKS[strip.clone()].iter().map(|(_, wide)| wide + GAP).sum::<i32>() - GAP;
                assert!(wide < cols, "{strip:?} in {cols}");
            }
        }
    }
}
