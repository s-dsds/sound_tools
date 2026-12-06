//! Work for the editor done in the background: finding transients, drawing synthesized hits and
//! decoding files to audition. Each kind has one thread at most, which takes the latest request
//! when it is free, so a slider or knob being dragged only waits for where it ends up.

use super::samples::guarded;
use super::{lock, post, Command, Core};
use crate::preview::{self, SynthPreview};
use drum_synth::Sound;
use sample_kit::{loader, slice, SampleData};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};

/// Transient analyses remembered.
const TRANSIENT_CACHE: usize = 8;
/// Synth previews remembered.
const PREVIEW_CACHE: usize = 12;

/// An analysis asked for: a file at a sensitivity in percent.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Request {
    pub(super) path: PathBuf,
    pub(super) sensitivity: u32,
}

/// Transient analyses: those done, the latest asked for, the one being worked out.
#[derive(Default)]
pub(super) struct Analyses {
    pub(super) done: VecDeque<(Request, Vec<usize>)>,
    wanted: Option<Request>,
    /// Being worked out, and whether its file was decoded again meanwhile (the result is then
    /// thrown away).
    pub(super) running: Option<(Request, bool)>,
    pub(super) busy: bool,
}

/// Synth previews made, the latest last, and the sound waiting for one.
#[derive(Default)]
pub(super) struct Previews {
    pub(super) done: VecDeque<Arc<SynthPreview>>,
    wanted: Option<Sound>,
    pub(super) busy: bool,
}

/// The file waiting to be decoded for an audition, with its audition's number.
#[derive(Default)]
pub(super) struct Auditions {
    wanted: Option<(PathBuf, u64)>,
    busy: bool,
}

fn analysis_worker(me: Weak<Core>) {
    loop {
        let Some((request, data)) = me.upgrade().and_then(|core| core.next_analysis()) else { return };
        let cuts = guarded(|| slice::transients(&data, request.sensitivity as f32 / 100.0)).unwrap_or_default();
        drop(data);
        let Some(core) = me.upgrade() else { return };
        core.analysed(request, cuts);
    }
}

fn preview_worker(me: Weak<Core>) {
    loop {
        let Some(sound) = me.upgrade().and_then(|core| core.next_preview()) else { return };
        // A drawing that breaks down is drawn as silence, so it is not asked for again and again.
        let made = guarded(|| preview::make(&sound)).unwrap_or_else(|| SynthPreview {
            sound,
            seconds: 0.0,
            span: preview::span_for(0.0),
            wave: Vec::new(),
            spectrum: Vec::new(),
        });
        let Some(core) = me.upgrade() else { return };
        core.drawn(Arc::new(made));
    }
}

fn audition_worker(me: Weak<Core>) {
    loop {
        let Some((path, generation)) = me.upgrade().and_then(|core| core.next_audition()) else { return };
        let data = guarded(|| loader::load(&path)).and_then(Result::ok);
        let Some(core) = me.upgrade() else { return };
        if let Some(data) = data {
            core.start_audition(&path, Arc::new(data), generation);
        }
    }
}

impl Core {
    // ---- slicing --------------------------------------------------------------------------------

    /// Frames where the transients of `path` start, from 0, at `sensitivity` (0..=1; see
    /// [`sample_kit::slice::transients`]). The analysis runs on a background thread: until it is
    /// done (or while the file is not decoded yet) this returns None, and the editor is woken when
    /// the result is ready. Only the latest request waits; the last few results are remembered.
    pub fn transients(&self, path: &Path, sensitivity: f32) -> Option<Vec<usize>> {
        lock(&self.pool).data(path)?;
        let request = Request { path: path.to_owned(), sensitivity: (sensitivity.clamp(0.0, 1.0) * 100.0).round() as u32 };
        let start = {
            let mut analyses = lock(&self.analyses);
            if let Some((_, cuts)) = analyses.done.iter().find(|(r, _)| *r == request) {
                return Some(cuts.clone());
            }
            if analyses.running.as_ref().is_some_and(|(r, stale)| *r == request && !stale) {
                return None;
            }
            analyses.wanted = Some(request);
            !std::mem::replace(&mut analyses.busy, true)
        };
        if start && self.spawn("pads-slice", analysis_worker).is_err() {
            let mut analyses = lock(&self.analyses);
            analyses.busy = false;
            analyses.wanted = None;
        }
        None
    }

    /// Analysis thread: the latest request whose file is decoded, and the audio; None when there
    /// is none (the thread then ends).
    fn next_analysis(&self) -> Option<(Request, Arc<SampleData>)> {
        let mut analyses = lock(&self.analyses);
        analyses.running = None;
        loop {
            let wanted = if self.stopping.load(Ordering::SeqCst) { None } else { analyses.wanted.take() };
            let Some(request) = wanted else {
                analyses.busy = false;
                return None;
            };
            if let Some(data) = lock(&self.pool).data(&request.path) {
                analyses.running = Some((request.clone(), false));
                return Some((request, data));
            }
        }
    }

    /// Analysis thread: `request` found `cuts`, kept unless its file changed meanwhile.
    pub(super) fn analysed(&self, request: Request, cuts: Vec<usize>) {
        {
            let mut analyses = lock(&self.analyses);
            let fresh = analyses.running.take().is_some_and(|(r, stale)| r == request && !stale);
            if !fresh {
                return;
            }
            if analyses.done.len() >= TRANSIENT_CACHE {
                analyses.done.pop_front();
            }
            analyses.done.push_back((request, cuts));
        }
        self.touch();
    }

    /// Forgets the analyses of `path`, whose audio changed; one running is thrown away.
    pub(super) fn forget_analyses(&self, path: &Path) {
        let mut analyses = lock(&self.analyses);
        analyses.done.retain(|(r, _)| r.path != path);
        if let Some((running, stale)) = &mut analyses.running {
            if running.path == path {
                *stale = true;
            }
        }
    }

    /// `parts` slices of frames `start..end` of `path` (a layer's region: `end` past the file,
    /// such as `u32::MAX`, means its end) as even as whole frames allow: the frames of the file
    /// where they start, the first being `start`. Cheap; None while the file is not decoded.
    pub fn grid(&self, path: &Path, start: u32, end: u32, parts: usize) -> Option<Vec<usize>> {
        let frames = lock(&self.pool).data(path)?.frames();
        let end = (end as usize).min(frames);
        let start = (start as usize).min(end);
        Some(slice::grid(end - start, parts).into_iter().map(|cut| start + cut).collect())
    }

    /// The tempo of `path` if it is a loop of whole bars (see [`sample_kit::slice::guess_bpm`]).
    /// Cheap; None while the file is not decoded, or when no tempo fits.
    pub fn guess_bpm(&self, path: &Path) -> Option<f64> {
        let data = lock(&self.pool).data(path)?;
        slice::guess_bpm(&data)
    }

    // ---- synth previews -------------------------------------------------------------------------

    /// The drawing of one hit of `sound` (see [`preview`]). It is made on a background thread:
    /// until it is ready this returns None, and the editor is woken when it is. Asking for
    /// another sound meanwhile replaces the request, so a knob being turned only waits for the
    /// latest sound. The last few drawings are remembered, so asking again is cheap.
    pub fn synth_preview(&self, sound: &Sound) -> Option<Arc<SynthPreview>> {
        {
            let mut previews = lock(&self.previews);
            if let Some(found) = previews.done.iter().find(|p| p.sound == *sound) {
                return Some(Arc::clone(found));
            }
            previews.wanted = Some(*sound);
            if std::mem::replace(&mut previews.busy, true) {
                return None;
            }
        }
        if self.spawn("pads-preview", preview_worker).is_err() {
            lock(&self.previews).busy = false;
        }
        None
    }

    fn next_preview(&self) -> Option<Sound> {
        let mut previews = lock(&self.previews);
        let wanted = previews.wanted.take().filter(|_| !self.stopping.load(Ordering::SeqCst));
        if wanted.is_none() {
            previews.busy = false;
        }
        wanted
    }

    fn drawn(&self, made: Arc<SynthPreview>) {
        {
            let mut previews = lock(&self.previews);
            if previews.done.len() >= PREVIEW_CACHE {
                previews.done.pop_front();
            }
            previews.done.push_back(made);
        }
        self.touch();
    }

    // ---- audition -------------------------------------------------------------------------------

    /// Previews `path` on the main output, from its start; decodes it in the background first
    /// unless the kit already has it. A newer audition (or [`Core::stop_audition`]) replaces it.
    /// The whole file is decoded: the decoder cannot stop early.
    pub fn audition(&self, path: &Path) {
        let generation = self.audition_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let in_kit = lock(&self.pool).data(path);
        let ready = in_kit.or_else(|| lock(&self.audition).as_ref().filter(|(p, _)| p == path).map(|(_, data)| Arc::clone(data)));
        if let Some(data) = ready {
            self.start_audition(path, data, generation);
            return;
        }
        let start = {
            let mut auditions = lock(&self.auditions);
            auditions.wanted = Some((path.to_owned(), generation));
            !std::mem::replace(&mut auditions.busy, true)
        };
        if start && self.spawn("pads-audition", audition_worker).is_err() {
            let mut auditions = lock(&self.auditions);
            auditions.busy = false;
            auditions.wanted = None;
        }
    }

    /// Audition thread: the file of the latest audition, unless it was stopped or replaced.
    fn next_audition(&self) -> Option<(PathBuf, u64)> {
        let mut auditions = lock(&self.auditions);
        let current = self.audition_generation.load(Ordering::SeqCst);
        let wanted = auditions.wanted.take().filter(|(_, g)| *g == current && !self.stopping.load(Ordering::SeqCst));
        if wanted.is_none() {
            auditions.busy = false;
        }
        wanted
    }

    /// Plays `data` (the audio of `path`) for audition number `generation`, if it is still the
    /// latest. Checked and sent with the mailbox held, as a stop is: a stop either comes first
    /// (and this is not sent) or after (and wins).
    pub(super) fn start_audition(&self, path: &Path, data: Arc<SampleData>, generation: u64) {
        let mut commands = lock(&self.commands);
        if self.audition_generation.load(Ordering::SeqCst) != generation {
            return;
        }
        let previous = lock(&self.audition).replace((path.to_owned(), Arc::clone(&data)));
        if let Some((_, old)) = previous {
            // The audio thread may still be playing it.
            self.graveyard.bury(&old);
        }
        post(&mut commands, Command::Audition(Some(data)));
    }

    /// Stops the preview (it fades out over a few ms) and any decode still on its way.
    pub fn stop_audition(&self) {
        let mut commands = lock(&self.commands);
        self.audition_generation.fetch_add(1, Ordering::SeqCst);
        post(&mut commands, Command::Audition(None));
    }
}
