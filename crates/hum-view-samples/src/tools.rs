//! The two ways of working that stay open for a while: choosing among the hits found, and stepping through clicks.

use crate::process::Process;
use crate::record::tidy_slices;
use crate::SamplesView;
use hum_screen::input::{Key, KeyEvent, Mods};
use hum_ui::Ctx;
use sample_kit::onsets::Onsets;
use sample_ops::clicks::Click;
use sample_ops::slices::at_hits;
use std::ops::Range;

pub enum Tool {
    Hits { hits: Onsets, range: Range<usize>, sensitivity: f32 },
    Clicks { clicks: Vec<Click>, at: usize, range: Range<usize>, sensitivity: f64, frames: usize },
}

impl Tool {
    /// The slice points it would make, all of the sound's.
    pub fn slices(&self, now: &[u64], frames: usize) -> Option<Vec<u64>> {
        match self {
            Tool::Hits { hits, range, sensitivity } => {
                Some(with_cuts(now, range.clone(), at_hits(hits, range.clone(), *sensitivity), frames))
            }
            Tool::Clicks { .. } => None,
        }
    }
}

/// Other slice points inside a range. Its end becomes one too, so that the last slice does not run on.
pub fn with_cuts(now: &[u64], range: Range<usize>, cuts: Vec<usize>, frames: usize) -> Vec<u64> {
    let outside = now.iter().map(|at| *at as usize).filter(|at| !range.contains(at));
    tidy_slices(outside.chain(cuts).chain([range.end]), frames)
}

impl SamplesView {
    /// Keys while one of them is open. False: the key is for the view as ever.
    pub(crate) fn tool_key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        let step = if event.mods == Mods::SHIFT { 0.01 } else { 0.05 };
        let turn = match event.key {
            Key::Right | Key::Up => step,
            Key::Left | Key::Down => -step,
            _ => 0.0,
        };
        let plain = matches!(event.mods, Mods::NONE | Mods::SHIFT);
        if event.key == Key::Esc {
            self.tool = None;
            return true;
        }
        match &mut self.tool {
            Some(Tool::Hits { sensitivity, .. }) if turn != 0.0 && plain => {
                *sensitivity = (*sensitivity + turn as f32).clamp(0.0, 1.0);
                true
            }
            Some(Tool::Hits { .. }) if event.key == Key::Enter => {
                self.take_hits(ctx);
                true
            }
            Some(Tool::Clicks { clicks, at, range, sensitivity, .. }) if plain && !event.mods.shift => match event.key {
                Key::Right | Key::Left => {
                    let count = clicks.len().max(1);
                    *at = (*at + if event.key == Key::Right { 1 } else { count - 1 }) % count;
                    self.show_click();
                    true
                }
                Key::Up | Key::Down => {
                    let (range, sensitivity) = (range.clone(), (*sensitivity + 2.0 * turn).clamp(0.0, 1.0));
                    self.find_clicks(ctx, range, sensitivity);
                    true
                }
                Key::Enter => {
                    let click = clicks.get(*at).cloned();
                    self.repair(ctx, click.into_iter().collect());
                    true
                }
                _ => false,
            },
            Some(Tool::Clicks { clicks, .. }) if event.mods == Mods::CTRL && event.key == Key::Enter => {
                let all = clicks.clone();
                self.repair(ctx, all);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn take_hits(&mut self, ctx: &mut Ctx) {
        let frames = self.frames;
        let Some(Tool::Hits { hits, range, sensitivity }) = self.tool.take() else { return };
        let cuts = at_hits(&hits, range.clone(), sensitivity);
        self.edit_sample(ctx, "Slice by hits", false, |sample| sample.slices = with_cuts(&sample.slices, range, cuts, frames));
        self.say_slices(ctx);
    }

    pub(crate) fn show_clicks(&mut self, ctx: &mut Ctx, clicks: Vec<Click>, range: Range<usize>, sensitivity: f64) {
        if clicks.is_empty() && self.tool.is_none() {
            ctx.say("No clicks found. Up makes the search finer.");
        }
        self.tool = Some(Tool::Clicks { clicks, at: 0, range, sensitivity, frames: self.frames });
        self.show_click();
    }

    /// Goes to the click that is up: selected, and in the middle.
    fn show_click(&mut self) {
        let Some(Tool::Clicks { clicks, at, .. }) = &self.tool else { return };
        if let Some(range) = clicks.get(*at).map(|click| click.range.clone()) {
            let scale = self.place.scale;
            self.place.select(range.clone(), self.frames);
            // Close enough to see it, but no closer than one already is.
            let near = scale.zoomed((4.0 / scale.per_px).min(1.0), range.start, self.frames);
            self.place.scale = near.centered((range.start + range.end) as f64 / 2.0, self.frames);
        }
    }

    /// The clicks that are left after an edit: one that was repaired by hand is none any more, and after anything else
    /// nobody knows where they are.
    pub(crate) fn clicks_after(&mut self, process: &Process, changed: &Range<usize>) {
        match (&mut self.tool, process) {
            (Some(Tool::Clicks { .. }), Process::RepairClicks(_)) => {}
            (Some(Tool::Clicks { clicks, at, .. }), Process::Repair) => {
                clicks.retain(|click| click.range.end <= changed.start || click.range.start >= changed.end);
                *at = (*at).min(clicks.len().saturating_sub(1));
            }
            (Some(Tool::Clicks { .. }), _) => self.tool = None,
            _ => {}
        }
    }

    fn repair(&mut self, ctx: &mut Ctx, done: Vec<Click>) {
        if done.is_empty() || !self.is_free(ctx) {
            return;
        }
        if let Some(Tool::Clicks { clicks, at, .. }) = &mut self.tool {
            clicks.retain(|click| !done.contains(click));
            *at = (*at).min(clicks.len().saturating_sub(1));
        }
        self.process(ctx, Process::RepairClicks(done));
        self.show_click();
    }
}
