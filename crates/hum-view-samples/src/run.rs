//! What each command does.

use crate::ask::{number, Ask, Clock};
use crate::commands::{need, Cmd, Go, Need};
use crate::play::{self, Playing};
use crate::process::{Process, CURVES};
use crate::record::{crossing, from_sound, part, spans, to_sound};
use crate::scale::Scale;
use crate::tools::with_cuts;
use crate::{Over, SamplesView};
use hum_screen::input::Physical;
use hum_screen::widgets::{List, ListItem, Prompt, TextPrompt};
use hum_song::{ClipContent, Loop, LoopMode, MachineId, MachineKind, Sample, SampleId, Song};
use hum_ui::{piano, Action, Ctx, Deed, FileRequest, Which};
use sample_kit::SampleData;
use sample_ops::find::{loop_ends, Side};
use sample_ops::{measure, slices, Channels, Sound};
use std::ops::Range;
use std::sync::Arc;

/// One key press of zoom.
const ZOOM: f64 = std::f64::consts::SQRT_2;
/// Longest part that is copied for a note of the piano keys, in seconds.
const NOTE: f64 = 60.0;
/// Longest selection that is redrawn as a click, in seconds.
const CLICK: f64 = 0.5;
/// Seconds played on each side of a join.
const JOIN: f64 = 1.0;

/// The ends that were found for a loop, best first, and which one it has.
#[derive(Clone, Debug, PartialEq)]
pub struct Ends {
    start: usize,
    list: Vec<usize>,
    at: usize,
}

fn told<T>(edit: hum_song::Edit<T>) -> Result<T, String> {
    edit.map_err(|why| why.to_string())
}

impl SamplesView {
    pub(crate) fn has(&self, need: Need) -> bool {
        let sample = self.sample.as_ref();
        let channels = self.wave.data.as_ref().map_or(0, |data| data.channels().len());
        match need {
            Need::Nothing => true,
            Need::Sample => sample.is_some(),
            Need::Sound => self.wave.data.is_some(),
            Need::Selection => self.wave.data.is_some() && self.place.selection().is_some(),
            Need::Stereo => channels > 1,
            Need::Clip => self.wave.data.is_some() && self.clip.is_some(),
            Need::Loop => self.wave.data.is_some() && sample.is_some_and(|sample| sample.looping.is_some()),
            Need::Slices => self.wave.data.is_some() && sample.is_some_and(|sample| !sample.slices.is_empty()),
        }
    }

    pub(crate) fn run(&mut self, ctx: &mut Ctx, cmd: Cmd) {
        let need = need(cmd);
        if !self.has(need) {
            let sound = matches!(need, Need::Selection | Need::Stereo | Need::Clip | Need::Loop | Need::Slices);
            let need = if !self.has(Need::Sample) && need != Need::Nothing {
                Need::Sample
            } else if sound && !self.has(Need::Sound) {
                Need::Sound
            } else {
                need
            };
            return ctx.say(need.missing());
        }
        let frames = self.frames;
        match cmd {
            Cmd::Go(go) => self.go(go, false),
            Cmd::GoTo
            | Cmd::InsertSilence
            | Cmd::Amplify
            | Cmd::Gain
            | Cmd::NormaliseTo
            | Cmd::Bits
            | Cmd::Pitch
            | Cmd::Shift
            | Cmd::Stretch
            | Cmd::StretchBeats
            | Cmd::Rate
            | Cmd::LoopFade
            | Cmd::SliceEven
            | Cmd::SliceBeats
            | Cmd::Rename
            | Cmd::Root
            | Cmd::Tune => self.ask(ctx, cmd),
            Cmd::ZoomIn => self.zoom(1.0 / ZOOM, self.place.cursor),
            Cmd::ZoomOut => self.zoom(ZOOM, self.place.cursor),
            Cmd::ZoomAll => self.place.scale = Scale::whole(frames, self.place.scale.width),
            Cmd::ZoomSelection => {
                if let Some(range) = self.place.selection() {
                    self.place.scale = Scale::of(range, frames, self.place.scale.width);
                }
            }
            Cmd::ZoomClosest => self.place.scale = self.place.scale.closest(self.place.cursor, frames),
            Cmd::Taller => self.taller(ZOOM),
            Cmd::Flatter => self.taller(1.0 / ZOOM),
            Cmd::Channels => self.both = !self.both,
            Cmd::Units => self.beats = !self.beats,
            Cmd::SelectAll => self.place.select(0..frames, frames),
            Cmd::SelectNone => self.place.deselect(),
            Cmd::SelectSlice => self.place.select(self.slice_at(self.place.cursor), frames),
            Cmd::SelectBefore => {
                if !self.place.back(frames) {
                    ctx.say("There is no selection before this one");
                }
            }
            Cmd::SnapSelection => self.snap_selection(ctx),
            Cmd::SelectionDouble | Cmd::SelectionHalf | Cmd::SelectionLeft | Cmd::SelectionRight => self.reshape(cmd),
            Cmd::Play | Cmd::PlayLooped | Cmd::PlayAll | Cmd::PlayLoop | Cmd::PlayJoin => self.listen(ctx, cmd),
            Cmd::Cut | Cmd::Copy => self.copy(ctx, cmd),
            Cmd::Paste | Cmd::PasteOver | Cmd::PasteMix => {
                if let Some(clip) = self.clip.clone() {
                    self.process(ctx, match cmd {
                        Cmd::Paste => Process::Paste(clip),
                        Cmd::PasteOver => Process::PasteOver(clip),
                        _ => Process::Mix(clip),
                    });
                }
            }
            Cmd::Delete => self.process(ctx, Process::Delete),
            Cmd::Crop => self.process(ctx, Process::Crop),
            Cmd::Silence => self.process(ctx, Process::Silence),
            Cmd::Again => match self.last.clone() {
                Some(process) => self.process(ctx, process),
                None => ctx.say("Nothing was edited yet"),
            },
            Cmd::Normalise => self.process(ctx, Process::Normalise(0.0)),
            Cmd::FadeIn => self.process(ctx, Process::FadeIn(CURVES[self.curve].0)),
            Cmd::FadeOut => self.process(ctx, Process::FadeOut(CURVES[self.curve].0)),
            Cmd::FadeCurve => {
                self.curve = (self.curve + 1) % CURVES.len();
                ctx.say(format!("Fades: {}", CURVES[self.curve].1));
            }
            Cmd::Invert => self.process(ctx, Process::Invert),
            Cmd::RemoveDc => self.process(ctx, Process::RemoveDc),
            Cmd::Reverse => self.process(ctx, Process::Reverse),
            Cmd::StretchWay => {
                self.way = self.way.next();
                ctx.say(format!("Stretching: {}", self.way.name()));
            }
            Cmd::SwapChannels => self.process(ctx, Process::SwapChannels),
            Cmd::ToMono => self.process(ctx, Process::ToMono),
            Cmd::ToStereo if self.has(Need::Stereo) => ctx.say("It is stereo already"),
            Cmd::ToStereo => self.process(ctx, Process::ToStereo),
            Cmd::Through => self.choose_machine(ctx),
            Cmd::Repair => {
                let long = self.place.selection().map_or(0.0, |range| range.len() as f64) / self.clock(ctx).rate;
                if long > CLICK {
                    ctx.say("That is no click: select half a second at most");
                } else {
                    self.process(ctx, Process::Repair);
                }
            }
            Cmd::FindClicks => {
                let range = self.place.selection().unwrap_or(0..frames);
                self.find_clicks(ctx, range, 0.5);
            }
            Cmd::LoopSet => {
                let range = self.place.selection().unwrap_or(0..frames);
                self.set_loop(ctx, range);
            }
            Cmd::LoopStart | Cmd::LoopEnd => {
                let now = self.turn().unwrap_or(0..frames);
                let at = self.place.cursor;
                let range = if cmd == Cmd::LoopStart { at..now.end } else { now.start..at };
                if range.start >= range.end {
                    return ctx.say("The loop's start has to lie before its end");
                }
                self.set_loop(ctx, range);
            }
            Cmd::LoopMode => self.edit_sample(ctx, "Loop mode", false, |sample| {
                if let Some(turn) = &mut sample.looping {
                    turn.mode = if turn.mode == LoopMode::Forward { LoopMode::PingPong } else { LoopMode::Forward };
                }
            }),
            Cmd::LoopFind => self.find_loop_end(ctx),
            Cmd::LoopOff => self.edit_sample(ctx, "No loop", false, |sample| sample.looping = None),
            Cmd::CutBeforeLoop => self.process(ctx, Process::CutBeforeLoop),
            Cmd::CutAfterLoop => self.process(ctx, Process::CutAfterLoop),
            Cmd::SliceAdd => {
                let at = self.place.cursor;
                if at == 0 || at >= frames {
                    return ctx.say("The first slice begins there already");
                }
                self.edit_sample(ctx, "Slice point", false, |sample| {
                    let all = sample.slices.iter().map(|at| *at as usize).chain([at]);
                    sample.slices = crate::record::tidy_slices(all, frames);
                });
            }
            Cmd::SliceRemove => {
                if let Some(near) = self.nearest_slice() {
                    self.edit_sample(ctx, "Remove slice point", false, |sample| sample.slices.retain(|at| *at != near));
                }
            }
            Cmd::SliceHits => self.find_hits(ctx),
            Cmd::SliceSnap | Cmd::SliceSnapAll => self.snap_slices(ctx, cmd == Cmd::SliceSnapAll),
            Cmd::SliceClear => self.edit_sample(ctx, "Remove all slice points", false, |sample| sample.slices.clear()),
            Cmd::ToSampler | Cmd::ToLayer | Cmd::ToPattern | Cmd::ToSamples => {
                if let Some(id) = self.shown {
                    ctx.perform(match cmd {
                        Cmd::ToSampler => Deed::ToSampler(id),
                        Cmd::ToLayer => Deed::ToLayer(id, ctx.session.instrument),
                        Cmd::ToPattern => Deed::SlicesToPattern(id),
                        _ => Deed::SlicesToSamples(id),
                    });
                }
            }
            _ => self.run_pool(ctx, cmd),
        }
    }

    /// Commands about the pool and its files.
    fn run_pool(&mut self, ctx: &mut Ctx, cmd: Cmd) {
        let import = |raw, replace| Action::Ask(FileRequest::ImportSound { raw, replace, place: None });
        match cmd {
            Cmd::Import => return ctx.act(import(false, None)),
            Cmd::ImportRaw => return ctx.act(import(true, None)),
            _ => {}
        }
        let (Some(id), Some(sample)) = (self.shown, self.sample.clone()) else { return };
        match cmd {
            Cmd::Previous | Cmd::Next => self.step_sample(ctx, if cmd == Cmd::Next { 1 } else { -1 }),
            Cmd::MoveUp | Cmd::MoveDown => {
                let at = ctx.song().samples.iter().position(|sample| sample.id == id).unwrap_or(0);
                let to = if cmd == Cmd::MoveUp { at.checked_sub(1) } else { Some(at + 1) };
                if let Some(to) = to.filter(|to| *to < ctx.song().samples.len()) {
                    ctx.edit("Move sample", |song| Ok(song.samples.swap(at, to)));
                }
            }
            Cmd::Duplicate => {
                let new = ctx.edit("Copy sample", |song| told(copy_sample(song, id)));
                ctx.session.sample = new.or(Some(id));
            }
            Cmd::Remove => match ctx.song().sample_uses(id) {
                0 => self.remove_sample(ctx, id),
                uses => {
                    let clips = if uses == 1 { "One clip plays".to_owned() } else { format!("{uses} clips play") };
                    let message = format!("{clips} \"{}\". They go with it.", sample.name);
                    self.over = Over::Confirm { prompt: Prompt::new("Delete the sample", &message, &["Delete", "Cancel"]), id };
                }
            },
            Cmd::Replace => ctx.act(import(false, Some(id))),
            Cmd::Export => ctx.act(Action::Ask(FileRequest::ExportSound { sample: id, frames: self.place.selection() })),
            Cmd::NewFromSelection => self.new_sample(ctx, sample),
            Cmd::ToTimeline => self.to_timeline(ctx, id),
            Cmd::GuessRoot => self.guess_root(ctx),
            _ => {}
        }
    }

    /// The record and the sound of the sample on screen.
    pub(crate) fn loaded(&self, ctx: &mut Ctx) -> Option<(Sample, Arc<SampleData>)> {
        let loaded = self.sample.clone().zip(self.wave.data.clone());
        if loaded.is_none() {
            ctx.say(if self.sample.is_none() { Need::Sample.missing() } else { Need::Sound.missing() });
        }
        loaded
    }

    pub(crate) fn clock(&self, ctx: &Ctx) -> Clock {
        let record = self.sample.as_ref().map_or(48_000.0, |sample| f64::from(sample.rate));
        let rate = self.wave.data.as_ref().map_or(record, |data| data.sample_rate());
        Clock { rate: rate.max(1.0), tempo: ctx.song().tempo().max(1.0) }
    }

    /// One undo step for a change of the record alone.
    pub(crate) fn edit_sample(&mut self, ctx: &mut Ctx, label: &str, more: bool, change: impl FnOnce(&mut Sample)) {
        let Some(id) = self.shown else { return };
        let change = |song: &mut Song| {
            change(song.sample_mut(id).ok_or("the sample is gone")?);
            Ok(())
        };
        if more { ctx.edit_more(label, change) } else { ctx.edit(label, change) };
        self.sample = ctx.song().sample(id).cloned();
    }

    // Moving.

    /// Where a move leads from the cursor.
    pub(crate) fn go(&mut self, go: Go, select: bool) {
        let (at, frames) = (self.place.cursor, self.frames);
        let step = self.place.scale.step();
        let screen = self.place.scale.span() as usize;
        let cross = |side| self.wave.data.as_ref().and_then(|data| crossing(data, at, side));
        let to = match go {
            Go::Left => at.saturating_sub(step),
            Go::Right => at + step,
            Go::ScreenLeft => at.saturating_sub(screen),
            Go::ScreenRight => at + screen,
            Go::ZeroLeft => cross(Side::Before).unwrap_or(0),
            Go::ZeroRight => cross(Side::After).unwrap_or(frames),
            Go::Start => 0,
            Go::End => frames,
            Go::MarkLeft => self.marks().into_iter().rev().find(|mark| *mark < at).unwrap_or(0),
            Go::MarkRight => self.marks().into_iter().find(|mark| *mark > at).unwrap_or(frames),
        };
        self.place.go(to, select, frames);
    }

    /// Slice points and the ends of the loop, in order.
    fn marks(&self) -> Vec<usize> {
        let mut marks: Vec<usize> = self.turn().map_or(Vec::new(), |turn| vec![turn.start, turn.end]);
        marks.extend(self.sample.iter().flat_map(|sample| &sample.slices).map(|at| *at as usize));
        marks.sort_unstable();
        marks
    }

    pub(crate) fn turn(&self) -> Option<Range<usize>> {
        let turn = self.sample.as_ref()?.looping?;
        let range = turn.start as usize..(turn.end as usize).min(self.frames);
        (range.start < range.end).then_some(range)
    }

    pub(crate) fn slices(&self) -> Vec<Range<usize>> {
        self.sample.as_ref().map_or(Vec::new(), |sample| spans(&sample.slices, self.frames))
    }

    pub(crate) fn slice_at(&self, frame: usize) -> Range<usize> {
        self.slices().into_iter().rev().find(|slice| slice.start <= frame).unwrap_or(0..self.frames)
    }

    /// The slice that is worked on: the one where the selection begins, or the one at the cursor.
    pub(crate) fn slice_here(&self) -> Range<usize> {
        self.slice_at(self.place.selection().map_or(self.place.cursor, |range| range.start))
    }

    fn nearest_slice(&self) -> Option<u64> {
        let at = self.place.cursor as u64;
        self.sample.as_ref()?.slices.iter().copied().min_by_key(|slice| slice.abs_diff(at))
    }

    pub(crate) fn zoom(&mut self, factor: f64, around: usize) {
        self.place.scale = self.place.scale.zoomed(factor, around, self.frames);
    }

    pub(crate) fn taller(&mut self, factor: f64) {
        self.tall = (self.tall * factor).clamp(1.0, 256.0);
        if (self.tall - self.tall.round()).abs() < 1e-6 {
            self.tall = self.tall.round();
        }
    }

    fn snap_selection(&mut self, ctx: &mut Ctx) {
        let (Some(range), Some(data)) = (self.place.selection(), self.wave.data.clone()) else { return };
        let near = |at| crossing(&data, at, Side::Around).unwrap_or(at);
        let snapped = near(range.start)..near(range.end);
        if snapped.start >= snapped.end {
            return ctx.say("Both ends would meet at the same zero crossing");
        }
        self.place.select(snapped, self.frames);
    }

    /// Longer, shorter, or on by its own length: loops are found this way.
    fn reshape(&mut self, cmd: Cmd) {
        let Some(range) = self.place.selection() else { return };
        let long = range.len();
        let new = match cmd {
            Cmd::SelectionDouble => range.start..range.start + 2 * long,
            Cmd::SelectionHalf => range.start..range.start + (long / 2).max(1),
            Cmd::SelectionLeft => range.start.saturating_sub(long)..range.start.saturating_sub(long) + long,
            _ => range.end..range.end + long,
        };
        if new.start < self.frames {
            self.place.select(new, self.frames);
        }
    }

    // Listening.

    /// Sends a sound to the output and remembers where the play line has to run.
    fn audition(&mut self, ctx: &mut Ctx, sound: Arc<SampleData>, frames: Range<usize>, looped: bool, playing: Playing) {
        self.note = None;
        if frames.is_empty() {
            return;
        }
        ctx.link().audition(sound, frames, looped);
        self.playing = Some(playing);
    }

    pub(crate) fn hush(&mut self, ctx: &mut Ctx) {
        if self.playing.take().is_some() {
            ctx.link().audition_stop();
        }
        self.note = None;
    }

    pub(crate) fn play_range(&mut self, ctx: &mut Ctx, range: Range<usize>, looped: bool) {
        let Some((_, data)) = self.loaded(ctx) else { return };
        let mode = looped.then_some(LoopMode::Forward);
        let playing = Playing::new(range.start, range.clone(), mode, data.sample_rate(), ctx.now);
        self.audition(ctx, data, range, looped, playing);
    }

    fn listen(&mut self, ctx: &mut Ctx, cmd: Cmd) {
        let Some((sample, data)) = self.loaded(ctx) else { return };
        let (frames, rate) = (data.frames(), data.sample_rate());
        if cmd == Cmd::Play && self.playing.as_ref().is_some_and(|playing| playing.at(ctx.now).is_some()) {
            return self.hush(ctx);
        }
        match cmd {
            Cmd::Play => {
                let from = if self.place.cursor < frames { self.place.cursor } else { 0 };
                self.play_range(ctx, self.place.selection().unwrap_or(from..frames), false);
            }
            Cmd::PlayLooped => self.play_range(ctx, self.place.selection().unwrap_or(0..frames), true),
            Cmd::PlayAll => self.play_range(ctx, 0..frames, false),
            Cmd::PlayJoin => {
                let Some(gap) = self.place.selection() else { return };
                let sound = play::joined(&data, gap.clone(), JOIN);
                let from = gap.start.saturating_sub((JOIN * rate) as usize);
                // The line runs up to the gap; what follows it is over soon.
                let playing = Playing::new(from, from..gap.start.max(from), None, rate, ctx.now);
                let all = 0..sound.frames();
                self.audition(ctx, sound, all, false, playing);
            }
            _ => {
                let (Some(turn), Some(looping)) = (self.turn(), sample.looping) else { return };
                let playing = Playing::new(turn.start, turn.clone(), Some(looping.mode), rate, ctx.now);
                if looping.mode == LoopMode::Forward {
                    self.audition(ctx, data, turn, true, playing);
                } else {
                    let sound = play::there_and_back(&data, turn);
                    let all = 0..sound.frames();
                    self.audition(ctx, sound, all, true, playing);
                }
            }
        }
    }

    /// A key of the piano went down: plays the selection, the slice at the cursor, or the sample with its loop.
    pub(crate) fn play_note(&mut self, ctx: &mut Ctx, key: Physical) -> bool {
        let Some(midi) = piano::key_of(key, ctx.session.octave) else { return false };
        let Some((sample, data)) = self.sample.clone().zip(self.wave.data.clone()) else { return true };
        let ratio = 2f64.powf((f64::from(midi) - f64::from(sample.root) - f64::from(sample.cents) / 100.0) / 12.0);
        let speed = data.sample_rate() * ratio;
        let range = self.place.selection().unwrap_or_else(|| self.slice_at(self.place.cursor));
        let whole = range == (0..data.frames());
        if let (Some(turn), Some(looping), true) = (self.turn(), sample.looping, whole) {
            let sound = play::unrolled(&data, 0, turn.clone(), looping.mode, ratio);
            let playing = Playing::new(0, turn, Some(looping.mode), speed, ctx.now);
            let all = 0..sound.frames();
            self.audition(ctx, sound, all, false, playing);
            self.note = Some(key);
            return true;
        }
        let range = range.start..range.end.min(range.start + (NOTE * data.sample_rate()) as usize);
        let playing = Playing::new(range.start, range.clone(), None, speed, ctx.now);
        if ratio == 1.0 {
            self.audition(ctx, data, range, false, playing);
        } else {
            let sound = play::pitched(&data, range, ratio);
            let all = 0..sound.frames();
            self.audition(ctx, sound, all, false, playing);
        }
        true
    }

    /// A number key: hears a slice and goes to it.
    pub(crate) fn play_slice(&mut self, ctx: &mut Ctx, index: usize) {
        if let Some(slice) = self.slices().get(index).cloned() {
            self.place.go(slice.start, false, self.frames);
            self.play_range(ctx, slice, false);
        }
    }

    // Edits that are no process.

    fn copy(&mut self, ctx: &mut Ctx, cmd: Cmd) {
        let Some((_, data)) = self.loaded(ctx) else { return };
        let range = self.place.selection().unwrap_or(0..data.frames());
        if cmd == Cmd::Cut && (range == (0..data.frames()) || self.working.is_some()) {
            return self.process(ctx, Process::Cut);
        }
        self.clip = Some(Arc::new(part(&data, range)));
        if cmd == Cmd::Cut {
            self.process(ctx, Process::Cut);
        }
    }

    fn new_sample(&mut self, ctx: &mut Ctx, sample: Sample) {
        let Some((_, data)) = self.loaded(ctx) else { return };
        let range = self.place.selection().unwrap_or(0..data.frames());
        let piece = sample_ops::edit::copy(&to_sound(&data, &sample), range);
        let name = format!("{} part", sample.name);
        let (sound, sample) = from_sound(piece, &Sample { name, ..sample });
        ctx.perform(Deed::StoreSound { sound, sample, replace: None, label: "New sample".into() });
    }

    fn to_timeline(&mut self, ctx: &mut Ctx, id: SampleId) {
        let (beat, lane, clock) = (ctx.session.beat, ctx.session.lane, self.clock(ctx));
        let part = self.place.selection();
        let lane = ctx.edit("Sample to the timeline", |song| {
            let lane = lane.filter(|lane| song.lane(*lane).is_some()).unwrap_or_else(|| song.add_lane(""));
            let clip = told(song.add_audio_clip(lane, id, beat))?;
            if let (Some(part), Some(clip)) = (part, song.clip_mut(clip)) {
                clip.length = clock.beats(part.len());
                if let ClipContent::Audio(audio) = &mut clip.content {
                    audio.offset = clock.seconds(part.start);
                }
            }
            Ok(lane)
        });
        if lane.is_some() {
            ctx.session.lane = lane;
            ctx.show(Which::Arrange);
        }
    }

    fn step_sample(&mut self, ctx: &mut Ctx, by: isize) {
        let samples = &ctx.song().samples;
        let at = samples.iter().position(|sample| Some(sample.id) == self.shown).unwrap_or(0);
        let to = at.saturating_add_signed(by).min(samples.len().saturating_sub(1));
        ctx.session.sample = samples.get(to).map(|sample| sample.id);
    }

    pub(crate) fn remove_sample(&mut self, ctx: &mut Ctx, id: SampleId) {
        let at = ctx.song().samples.iter().position(|sample| sample.id == id).unwrap_or(0);
        if ctx.edit("Delete sample", |song| told(song.remove_sample(id, true))).is_some() {
            // The one that is now in its place.
            let samples = &ctx.song().samples;
            ctx.session.sample = samples.get(at).or(samples.last()).map(|sample| sample.id);
        }
    }

    // Loop.

    pub(crate) fn set_loop(&mut self, ctx: &mut Ctx, range: Range<usize>) {
        self.edit_sample(ctx, "Loop", false, |sample| {
            let mode = sample.looping.map_or(LoopMode::Forward, |turn| turn.mode);
            sample.looping = Some(Loop { start: range.start as u64, end: range.end as u64, mode });
        });
    }

    fn find_loop_end(&mut self, ctx: &mut Ctx) {
        let Some((_, data)) = self.loaded(ctx) else { return };
        let Some(turn) = self.turn() else { return };
        let again = self.ends.as_mut().filter(|ends| ends.start == turn.start && ends.list.get(ends.at) == Some(&turn.end));
        if let Some(ends) = again {
            ends.at = (ends.at + 1) % ends.list.len();
        } else {
            let rate = data.sample_rate();
            let around = (0.05 * rate) as usize;
            let reach = (turn.len() / 4).clamp((0.01 * rate) as usize, (0.25 * rate) as usize);
            let from = turn.start.saturating_sub(around);
            let near = part(&data, from..turn.end + reach + around);
            let ends = loop_ends(&near, turn.start - from, turn.end - from, reach, 8);
            let list: Vec<usize> = ends.iter().map(|end| end.end + from).collect();
            if list.is_empty() {
                return ctx.say("Nothing here goes on like the start of the loop");
            }
            self.ends = Some(Ends { start: turn.start, list, at: 0 });
        }
        let Some((end, at, count)) = self.ends.as_ref().map(|ends| (ends.list[ends.at], ends.at + 1, ends.list.len())) else { return };
        self.set_loop(ctx, turn.start..end);
        ctx.say(format!("Loop end {at} of {count}, the best first"));
    }

    // Slices.

    fn snap_slices(&mut self, ctx: &mut Ctx, all: bool) {
        let Some((sample, data)) = self.loaded(ctx) else { return };
        let near = self.nearest_slice();
        let moved = sample.slices.iter().map(|at| match all || Some(*at) == near {
            true => crossing(&data, *at as usize, Side::Around).unwrap_or(*at as usize),
            false => *at as usize,
        });
        let slices = crate::record::tidy_slices(moved, data.frames());
        self.edit_sample(ctx, "Slices to zero crossings", false, |sample| sample.slices = slices);
    }

    pub(crate) fn cut_slices(&mut self, ctx: &mut Ctx, label: &str, cuts: impl FnOnce(Range<usize>) -> Vec<usize>) {
        let frames = self.frames;
        let range = self.place.selection().unwrap_or(0..frames);
        let cuts = cuts(range.clone());
        self.edit_sample(ctx, label, false, |sample| sample.slices = with_cuts(&sample.slices, range, cuts, frames));
        self.say_slices(ctx);
    }

    pub(crate) fn say_slices(&self, ctx: &mut Ctx) {
        ctx.say(format!("{} slices", self.slices().len()));
    }

    fn guess_root(&mut self, ctx: &mut Ctx) {
        let Some((_, data)) = self.loaded(ctx) else { return };
        let range = self.place.selection().unwrap_or(0..data.frames());
        // A few seconds are plenty.
        let end = range.end.min(range.start + (4.0 * data.sample_rate()) as usize);
        let sound = part(&data, range.start..end);
        let Some(pitch) = measure::root_note(&sound, sound.all(), Channels::ALL).filter(|pitch| pitch.note >= 0.0) else {
            return ctx.say("No clear pitch in this");
        };
        let (key, cents) = (pitch.note.round().min(127.0), ((pitch.note - pitch.note.round()) * 100.0).round());
        self.edit_sample(ctx, "Root key", false, |sample| (sample.root, sample.cents) = (key as u8, cents as f32));
        ctx.say(format!("{} {cents:+.0} cents, {:.1} Hz", piano::name(key as u8), pitch.hz));
    }

    // Asking.

    fn ask(&mut self, ctx: &mut Ctx, cmd: Cmd) {
        let Some(sample) = self.sample.clone() else { return };
        let clock = self.clock(ctx);
        let range = self.place.selection();
        let (ask, text) = match cmd {
            Cmd::GoTo => {
                let text = range.map_or(self.place.cursor.to_string(), |range| format!("{} {}", range.start, range.end));
                (Ask::GoTo, text)
            }
            Cmd::InsertSilence => (Ask::InsertSilence, "1b".into()),
            Cmd::Amplify => (Ask::Amplify, format!("{:.0}", self.most_percent().floor())),
            Cmd::Gain => (Ask::Gain, "6".into()),
            Cmd::NormaliseTo => (Ask::NormaliseTo, "-1".into()),
            Cmd::Bits => (Ask::Bits, "8".into()),
            Cmd::Pitch => (Ask::Pitch, "12".into()),
            Cmd::Shift => (Ask::Shift, "12".into()),
            Cmd::Stretch => (Ask::Stretch, "100".into()),
            Cmd::StretchBeats => {
                let beats = clock.beats(range.map_or(self.frames, |range| range.len()));
                (Ask::StretchBeats, format!("{}", beats.round().max(1.0)))
            }
            Cmd::Rate => (Ask::Rate, if clock.rate == 22_050.0 { "44100".into() } else { "22050".into() }),
            Cmd::LoopFade => (Ask::LoopFade, "50".into()),
            Cmd::SliceEven => (Ask::SliceEven, "16".into()),
            Cmd::SliceBeats => (Ask::SliceBeats, "0.5".into()),
            Cmd::Rename => (Ask::Rename, sample.name),
            Cmd::Root => (Ask::Root, piano::name(sample.root)),
            _ => (Ask::Tune, format!("{:.0}", sample.cents)),
        };
        self.over = Over::Ask { ask, prompt: TextPrompt::new(ask.title(), ask.message(), &text) };
    }

    /// The largest gain in percent that does not clip.
    fn most_percent(&self) -> f64 {
        let Some(data) = &self.wave.data else { return 100.0 };
        let range = self.place.selection().unwrap_or(0..data.frames());
        let highest = |c: &Vec<f32>| c[range.clone()].iter().fold(0.0f32, |most, v| most.max(v.abs()));
        let peak = data.channels().iter().map(highest).fold(0.0, f32::max);
        if peak > 0.0 { (100.0 / f64::from(peak)).min(9999.0) } else { 100.0 }
    }

    /// Does what was asked for. An answer that will not do comes back as what is wrong with it.
    pub(crate) fn answer(&mut self, ctx: &mut Ctx, ask: Ask, text: &str) -> Result<(), String> {
        let clock = self.clock(ctx);
        let way = self.way;
        let value = |low: f64, high: f64| match number(text) {
            Some(value) if (low..=high).contains(&value) => Ok(value),
            Some(_) => Err(format!("From {low} to {high}.")),
            None => Err("That is no number.".to_owned()),
        };
        let process = match ask {
            Ask::Amplify => Process::Amplify(value(1.0, 100_000.0)?),
            Ask::Gain => Process::Gain(value(-120.0, 60.0)?),
            Ask::NormaliseTo => Process::Normalise(value(-60.0, 0.0)?),
            Ask::Bits => Process::Bits(value(2.0, 16.0)?.round() as u32),
            Ask::Pitch => Process::Pitch(value(-48.0, 48.0)?),
            Ask::Shift => Process::Shift(value(-48.0, 48.0)?, way),
            Ask::Stretch => Process::Stretch(value(5.0, 2000.0)? / 100.0, way),
            Ask::StretchBeats => Process::Fit(clock.beats_to_seconds(value(0.01, 4096.0)?), way),
            Ask::Rate => Process::Rate(value(1000.0, 192_000.0)?.round()),
            Ask::LoopFade => Process::CrossfadeLoop(value(0.1, 10_000.0)?),
            Ask::InsertSilence => {
                let seconds = clock.length(text).filter(|seconds| *seconds > 0.0 && *seconds <= 600.0);
                Process::InsertSilence(seconds.ok_or("Seconds as 1.5, or beats as 2b; ten minutes at most.")?)
            }
            Ask::GoTo => {
                let range = clock.places(text.trim()).ok_or("Frames as 12000, seconds as 1.5s, beats as 4b.")?;
                if range.is_empty() {
                    self.place.go(range.start, false, self.frames);
                } else {
                    self.place.select(range, self.frames);
                }
                return Ok(());
            }
            Ask::SliceEven => {
                let parts = value(1.0, 1024.0)?.round() as usize;
                self.cut_slices(ctx, "Slice evenly", |range| slices::at_grid(range, parts));
                return Ok(());
            }
            Ask::SliceBeats => {
                let beats = value(1.0 / 64.0, 1024.0)?;
                // Only its length and rate matter, so it need not be a copy.
                let sound = Sound::new(vec![vec![0.0; self.frames]], clock.rate);
                self.cut_slices(ctx, "Slice by beats", |range| slices::at_tempo(&sound, range, clock.tempo, beats));
                return Ok(());
            }
            Ask::Rename => {
                let (Some(id), name) = (self.shown, text.trim()) else { return Ok(()) };
                ctx.edit("Rename sample", |song| told(song.rename_sample(id, name)));
                return Ok(());
            }
            Ask::Root => {
                let key = piano::parse(text).ok_or("A key as C-5 or F#3.")?;
                self.edit_sample(ctx, "Root key", false, |sample| sample.root = key);
                return Ok(());
            }
            Ask::Tune => {
                let cents = value(-100.0, 100.0)?;
                self.edit_sample(ctx, "Fine tune", false, |sample| sample.cents = cents as f32);
                return Ok(());
            }
        };
        self.process(ctx, process);
        Ok(())
    }

    fn choose_machine(&mut self, ctx: &mut Ctx) {
        let effect = |machine: &hum_song::Machine| {
            matches!(machine.kind, MachineKind::Plugin(_)) && !machine.ports.audio_in.is_empty() && !machine.ports.audio_out.is_empty()
        };
        let found = ctx.song().machines.iter().filter(|machine| effect(machine));
        let (ids, items): (Vec<MachineId>, Vec<ListItem>) = found
            .map(|machine| {
                let plugin = if let MachineKind::Plugin(plugin) = &machine.kind { plugin.name.clone() } else { String::new() };
                let detail = if plugin == machine.name { String::new() } else { plugin };
                (machine.id, ListItem::new(machine.name.clone(), detail))
            })
            .unzip();
        if ids.is_empty() {
            return ctx.say("The song has no effect machine yet: add one in the machine view (F4)");
        }
        self.over = Over::Machines { list: List::new(items), ids, tail: 1.0 };
    }

    pub(crate) fn through(&mut self, ctx: &mut Ctx, machine: MachineId, tail: f64) {
        let Some(sample) = self.shown else { return };
        let frames = self.place.selection().unwrap_or(0..self.frames);
        ctx.perform(Deed::Through { sample, frames, machine, tail });
    }
}

/// The same file under another record: the sounds part ways with the first edit.
fn copy_sample(song: &mut Song, id: SampleId) -> hum_song::Edit<SampleId> {
    let at = song.samples.iter().position(|sample| sample.id == id).unwrap_or(0);
    let of = song.sample(id).ok_or(hum_song::EditError::NoSample(id))?.clone();
    let new = song.add_sample(&format!("{} copy", of.name), &of.file, of.frames, of.rate, of.channels)?;
    if let Some(copy) = song.sample_mut(new) {
        *copy = Sample { id: new, name: copy.name.clone(), ..of };
    }
    if let Some(copy) = song.samples.pop() {
        song.samples.insert(at + 1, copy);
    }
    Ok(new)
}
