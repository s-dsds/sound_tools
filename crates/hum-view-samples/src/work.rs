//! Edits of the sound on their way: begun here, done at once or beside the screen, and handed to the program.

use crate::process::{Outcome, Process};
use crate::record::{from_sound, part, to_sound};
use crate::tools::Tool;
use crate::{Last, SamplesView};
use crate::job::{Job, Now};
use hum_song::{Sample, SampleId};
use hum_ui::{Ctx, Deed};
use sample_kit::onsets::Onsets;
use sample_kit::SampleData;
use sample_ops::clicks::{find_clicks, Click};
use sample_ops::{slices, Cancelled, Channels, Progress};
use std::ops::Range;
use std::sync::Arc;

/// Clicks are no longer than this, in seconds.
const CLICK: f64 = 0.0015;

/// What long work comes to.
pub enum Found {
    Sound { sample: Sample, was: Arc<SampleData>, data: Arc<SampleData>, outcome: Outcome, process: Process },
    Hits { hits: Onsets, range: Range<usize> },
    Clicks { clicks: Vec<Click>, range: Range<usize>, sensitivity: f64 },
}

pub struct Working {
    pub label: String,
    /// The sample it is about.
    pub id: SampleId,
    pub job: Job<Found>,
}

impl SamplesView {
    /// Does it now if that takes no time, and else on a thread.
    fn work(
        &mut self,
        ctx: &mut Ctx,
        label: String,
        cost: usize,
        work: impl FnOnce(Progress) -> Result<Found, Cancelled> + Send + 'static,
    ) {
        let Some(id) = self.shown else { return };
        if cost <= self.small {
            if let Ok(found) = work(&|_| true) {
                self.found(ctx, id, found);
            }
        } else {
            self.working = Some(Working { label, id, job: Job::start(work) });
        }
    }

    /// Looks whether the work beside the screen is done.
    pub(crate) fn poll(&mut self, ctx: &mut Ctx) {
        match self.working.as_mut().map(|working| (working.id, working.job.poll())) {
            Some((id, Now::Done(found))) => {
                self.working = None;
                self.found(ctx, id, found);
            }
            Some((_, Now::Gone)) => self.working = None,
            _ => {}
        }
    }

    pub(crate) fn is_free(&self, ctx: &mut Ctx) -> bool {
        if let Some(working) = &self.working {
            ctx.say(format!("Still at work: {}. Esc stops it.", working.label));
        }
        self.working.is_none()
    }

    /// Runs an edit over the selection, over everything, or at the cursor.
    pub(crate) fn process(&mut self, ctx: &mut Ctx, process: Process) {
        let Some((sample, was)) = self.loaded(ctx) else { return };
        if !self.is_free(ctx) {
            return;
        }
        let nothing = if process.at_cursor() { self.place.cursor..self.place.cursor } else { 0..was.frames() };
        let range = self.place.selection().unwrap_or(nothing);
        if matches!(process, Process::Delete | Process::Cut) && range == (0..was.frames()) {
            return ctx.say("That would leave nothing of the sample. Alt+D deletes it.");
        }
        let cost = was.frames().saturating_mul(process.weight());
        self.work(ctx, process.label(), cost, move |progress| {
            let mut sound = to_sound(&was, &sample);
            let outcome = process.apply(&mut sound, range, progress)?;
            let (data, sample) = from_sound(sound, &sample);
            Ok(Found::Sound { sample, was, data, outcome, process })
        });
    }

    /// Looks for every hit of the selection or of everything; then their number can be chosen.
    pub(crate) fn find_hits(&mut self, ctx: &mut Ctx) {
        let Some((_, data)) = self.loaded(ctx) else { return };
        if !self.is_free(ctx) {
            return;
        }
        let range = self.place.selection().unwrap_or(0..data.frames());
        self.work(ctx, "Looking for hits".into(), 2 * range.len(), move |progress| {
            let sound = part(&data, range.clone());
            let mut hits = slices::find_hits(&sound, sound.all(), progress)?;
            hits.hits.iter_mut().for_each(|hit| hit.frame += range.start);
            Ok(Found::Hits { hits, range })
        });
    }

    pub(crate) fn find_clicks(&mut self, ctx: &mut Ctx, range: Range<usize>, sensitivity: f64) {
        let Some((_, data)) = self.loaded(ctx) else { return };
        if !self.is_free(ctx) {
            return;
        }
        self.work(ctx, "Looking for clicks".into(), 4 * range.len(), move |progress| {
            let sound = part(&data, range.clone());
            let longest = (CLICK * sound.sample_rate) as usize;
            let mut clicks = find_clicks(&sound, sound.all(), Channels::ALL, sensitivity, longest, progress)?;
            clicks.iter_mut().for_each(|click| click.range = click.range.start + range.start..click.range.end + range.start);
            Ok(Found::Clicks { clicks, range, sensitivity })
        });
    }

    fn found(&mut self, ctx: &mut Ctx, id: SampleId, found: Found) {
        match found {
            Found::Sound { sample, was, data, outcome, process } => self.store(ctx, id, sample, was, data, outcome, process),
            Found::Hits { hits, .. } if hits.hits.is_empty() => ctx.say("No hits stand out here"),
            Found::Hits { hits, range } => self.tool = Some(Tool::Hits { hits, range, sensitivity: 0.5 }),
            Found::Clicks { clicks, range, sensitivity } => self.show_clicks(ctx, clicks, range, sensitivity),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn store(
        &mut self,
        ctx: &mut Ctx,
        id: SampleId,
        sample: Sample,
        was: Arc<SampleData>,
        data: Arc<SampleData>,
        outcome: Outcome,
        process: Process,
    ) {
        // Long work may end after someone else changed the sample.
        let now = ctx.song().sample(id).cloned();
        let same = ctx.link().sound(id).is_some_and(|now| Arc::ptr_eq(&now, &was));
        let Some(now) = now.filter(|_| same) else {
            return ctx.say(format!("{}: the sample was changed meanwhile, so nothing was done", process.label()));
        };
        if data.frames() == 0 {
            return ctx.say("That would leave nothing of the sample");
        }
        self.clicks_after(&process, &outcome.range);
        let sample = Sample { name: now.name, root: now.root, cents: now.cents, ..sample };
        let (frames, label) = (data.frames(), process.label());
        if let Some(said) = outcome.said {
            ctx.say(format!("{label}: {said}"));
        }
        ctx.perform(Deed::StoreSound { sound: data, sample, replace: Some(id), label });
        if self.shown == Some(id) && !process.keeps_selection() {
            let range = outcome.range;
            if process.at_cursor() {
                // Behind what was put in: the next one follows it. The key for the selection before selects it.
                (self.place.cursor, self.place.anchor) = (range.end, range.end);
                self.place.note(range);
            } else if self.place.selection().is_some() {
                (self.place.anchor, self.place.cursor) = (range.start, range.end);
            } else if frames != was.frames() {
                let at = self.place.cursor as f64 * frames as f64 / was.frames().max(1) as f64;
                self.place.cursor = at.round() as usize;
                self.place.anchor = self.place.cursor;
            }
        }
        if process.repeats() {
            self.last = Some(Last::Process(process));
        }
    }
}
