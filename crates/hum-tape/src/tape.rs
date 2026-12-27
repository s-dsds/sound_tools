//! The two sides of the tape machine.

use crate::clip::{Clip, Prepared, Workshop};
use crate::clock::{Clock, Step};
use crate::handover::{ClipList, Handover};
use crate::sound::Reading;
use crate::voice::{Scratch, Settings, Voice, PIECE};
use plugin_host::{Block, Device, EventKind, Status, Transport};
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// Clips that may sound together. More are left out, and counted.
pub const CLIPS_AT_ONCE: usize = 64;
/// With those that are fading out after a cut.
const VOICES: usize = 2 * CLIPS_AT_ONCE;

/// Seconds. The short fades where a clip is cut off or begins in its middle.
const CUT: f64 = 0.005;
/// Seconds between two looks at what will be needed from disk, and how far they go.
const LOOK_EVERY: f64 = 0.01;
const LOOK_AHEAD: f64 = 2.0;
/// Seconds. What is needed this soon is read first.
const URGENT: f64 = 0.4;

/// The main thread's side.
pub struct TapeHandle {
    shared: Arc<Handover>,
    workshop: Workshop,
}

/// The audio thread's side. Its first output port gets the sound; it has no inputs.
pub struct Tape {
    shared: Arc<Handover>,
    sample_rate: f64,
    settings: Settings,
    /// The current one, and the one before while clips of it fade out.
    lists: [Option<Box<ClipList>>; 2],
    current: usize,
    voices: Vec<Voice>,
    scratch: Scratch,
    /// Where the song is, or where it stands. None until the first block.
    clock: Option<Clock>,
    playing: bool,
    /// The first clip of the current list that has not begun.
    next: usize,
    /// Frames until the next look ahead.
    look_in: i64,
}

/// Makes a tape for a sample rate, with no clips. A tape for rendering offline is made with [`Reading::Waiting`]; it
/// can play the same sounds as one that plays live.
pub fn tape(sample_rate: f64, reading: Reading) -> (TapeHandle, Tape) {
    let shared = Arc::new(Handover::default());
    let cut = (CUT * sample_rate).round().max(PIECE as f64) as u32;
    let tape = Tape {
        shared: shared.clone(),
        sample_rate,
        settings: Settings { reading, cut },
        lists: [Some(ClipList::new(Vec::new())), None],
        current: 0,
        voices: Vec::with_capacity(VOICES),
        scratch: Scratch::new(),
        clock: None,
        playing: false,
        next: 0,
        look_in: 0,
    };
    (TapeHandle { shared, workshop: Workshop::new(sample_rate) }, tape)
}

impl TapeHandle {
    /// Replaces all clips, in any order. Clips that stay as they are play on untouched. One that sounds and was
    /// changed goes over into its new self within a few milliseconds.
    ///
    /// The sounds are told apart by their `Arc`: give a clip the same one each time.
    pub fn set_clips(&mut self, clips: Vec<Clip>) {
        self.collect();
        self.shared.send(ClipList::new(self.workshop.prepare(clips)));
    }

    /// Frees the lists that the audio thread has given back, and with them sounds that no clip plays any more.
    /// Returns how many lists. To be called now and then; `set_clips` does it too.
    pub fn collect(&mut self) -> usize {
        self.shared.collect()
    }

    /// Frames that were silent because the disk was late, added up over all clips, since the tape was made.
    pub fn missed_frames(&self) -> u64 {
        self.shared.missed.load(Ordering::Relaxed)
    }

    /// Clips that were left out because too many sounded, since the tape was made.
    pub fn refused_clips(&self) -> u64 {
        self.shared.refused.load(Ordering::Relaxed)
    }
}

impl Device for Tape {
    fn process(&mut self, block: &mut Block) -> Status {
        block.silence();
        let changed = self.take_list();
        self.follow(block.transport, changed);

        let (mut at, mut event) = (0, 0);
        while at < block.frames {
            while let Some(now) = block.events.get(event).filter(|event| event.frame as usize <= at) {
                if let EventKind::Transport(transport) = &now.kind {
                    self.follow(transport, false);
                }
                event += 1;
            }
            self.start_due();
            let jump = block.events[event..].iter().find(|event| matches!(event.kind, EventKind::Transport(_)));
            let end = jump.map_or(block.frames, |event| (event.frame as usize).min(block.frames));
            let end = self.next_start().map_or(end, |start| (end as i64).min(at as i64 + start) as usize);
            if let Some([left, right, ..]) = block.outputs.first_mut() {
                self.render([&mut left[at..end], &mut right[at..end]]);
            }
            if let Some(clock) = self.clock.as_mut().filter(|_| self.playing) {
                clock.now += (end - at) as i64;
            }
            at = end;
        }
        self.give_list_back();
        self.look_in -= block.frames as i64;
        if self.look_in <= 0 && self.settings.reading == Reading::Live {
            self.look_in = (LOOK_EVERY * self.sample_rate) as i64;
            self.look_ahead(block.transport);
        }
        // Never asleep: a transport that starts is no event that would wake it, and the look ahead goes on.
        Status::Continue
    }

    /// Cuts everything off at once. When the song goes on playing, its clips fade in again from where they are. For a
    /// jump nothing needs to be called: the tape sees it, and fades.
    fn reset(&mut self) {
        self.voices.clear();
        self.playing = false;
    }
}

impl Tape {
    fn clips(&self) -> &[Prepared] {
        self.lists[self.current].as_ref().map_or(&[], |list| &list.clips)
    }

    /// Takes a new list, unless clips of the one before last are still fading out. Then it can wait for some blocks.
    fn take_list(&mut self) -> bool {
        let free = 1 - self.current;
        if self.lists[free].is_some() {
            return false;
        }
        let Some(list) = self.shared.take() else { return false };
        self.lists[free] = Some(list);
        self.current = free;
        self.look_in = 0;
        true
    }

    fn give_list_back(&mut self) {
        let old = 1 - self.current;
        if self.voices.iter().all(|voice| voice.list != old) {
            if let Some(list) = self.lists[old].take() {
                self.shared.give_back(list);
            }
        }
    }

    /// Goes where the song is. `changed` if there is a new list since the last time.
    fn follow(&mut self, transport: &Transport, changed: bool) {
        let new = Clock::new(transport, self.sample_rate);
        let settings = self.settings;
        let (Some(new), true) = (new, transport.playing) else {
            self.voices.iter_mut().for_each(|voice| voice.release(settings));
            self.playing = false;
            self.clock = new;
            return;
        };
        let step = match &mut self.clock {
            Some(clock) if self.playing => clock.follow(transport, new),
            clock => {
                *clock = Some(new);
                Step::Jump
            }
        };
        self.playing = true;
        match step {
            Step::Jump => {
                self.voices.iter_mut().for_each(|voice| voice.release(settings));
                self.unclaim();
                self.seek();
                return;
            }
            Step::Retimed => {
                for voice in &mut self.voices {
                    if let Some(list) = &self.lists[voice.list] {
                        voice.retime(new.frame_of(list.clips[voice.clip].end), settings);
                    }
                }
            }
            Step::On => {}
        }
        if changed {
            self.unclaim();
            self.take_over();
            self.seek();
        }
    }

    fn unclaim(&mut self) {
        if let Some(list) = &mut self.lists[self.current] {
            list.clips.iter_mut().for_each(|clip| clip.claimed = false);
        }
    }

    /// Finds the clips that sound in the new list. Those that are gone fade out, and those that were changed go over.
    fn take_over(&mut self) {
        let Some(clock) = self.clock else { return };
        let (new, old) = (self.current, 1 - self.current);
        for i in 0..self.voices.len() {
            let voice = self.voices[i];
            if voice.is_released() || voice.list != old {
                continue;
            }
            let [Some(first), Some(second)] = &mut self.lists else { return };
            let (new_clips, old_clips) = if new == 0 { (first, second) } else { (second, first) };
            let clip = &old_clips.clips[voice.clip];
            let clips = &mut new_clips.clips;
            let from = clips.partition_point(|other| other.start < clip.start);
            let near = || (from..clips.len()).take_while(|&i| clips[i].start == clip.start).filter(|&i| !clips[i].claimed);
            let same = near().find(|&i| clips[i].is_same(clip));
            let Some(found) = same.or_else(|| near().find(|&i| clips[i].plays_same_place(clip))) else {
                self.voices[i].release(self.settings);
                continue;
            };
            clips[found].claimed = true;
            if same.is_some() {
                (self.voices[i].list, self.voices[i].clip) = (new, found);
                continue;
            }
            let left = clock.frame_of(clips[found].end) - clock.now;
            self.voices[i].release(self.settings);
            if left > 0 {
                self.add(voice.successor((new, found), left));
            }
        }
    }

    /// Starts all clips of the current list that have begun before now and do not sound yet.
    fn seek(&mut self) {
        let Some(clock) = self.clock else { return };
        self.look_in = 0;
        self.next = self.clips().partition_point(|clip| clock.frame_of(clip.start) < clock.now);
        for i in 0..self.next {
            if !self.clips()[i].claimed {
                self.start(i, clock.frame_of(self.clips()[i].start));
            }
        }
    }

    /// Frames until the next clip begins.
    fn next_start(&self) -> Option<i64> {
        let clock = self.clock.filter(|_| self.playing)?;
        self.clips().get(self.next).map(|clip| clock.frame_of(clip.start) - clock.now)
    }

    fn start_due(&mut self) {
        while self.next_start().is_some_and(|frames| frames <= 0) {
            // Later than it should be only if the tempo moved it to before now.
            let now = self.clock.map_or(0, |clock| clock.now);
            self.start(self.next, now);
            self.next += 1;
        }
    }

    /// Lets a clip sound that begins, or has begun, at a frame of the clock.
    fn start(&mut self, clip: usize, begin: i64) {
        let Some(clock) = self.clock else { return };
        let prepared = &self.clips()[clip];
        let left = clock.frame_of(prepared.end) - clock.now;
        if left > 0 {
            let place = place(prepared, &clock, begin);
            self.add(Voice::new((self.current, clip), clock.now - begin, left, place, self.settings));
        }
    }

    fn add(&mut self, voice: Voice) {
        if self.voices.iter().filter(|voice| !voice.is_released()).count() >= CLIPS_AT_ONCE {
            self.shared.refused.fetch_add(1, Ordering::Relaxed);
            return;
        }
        if self.voices.len() == VOICES {
            // Cuts within a few milliseconds of each other. The one that has faded most goes.
            let faded = (0..VOICES).min_by_key(|&i| self.voices[i].release_left());
            faded.map(|i| self.voices.remove(i));
        }
        self.voices.push(voice);
    }

    fn render(&mut self, out: [&mut [f32]; 2]) {
        let [left, right] = out;
        let mut missed = 0;
        for voice in &mut self.voices {
            if let Some(list) = &self.lists[voice.list] {
                let clip = &list.clips[voice.clip];
                missed += voice.render(clip, [&mut *left, &mut *right], &mut self.scratch, self.settings);
            }
        }
        // Keeps the order: sums come out the same whatever the blocks.
        self.voices.retain(|voice| !voice.is_over());
        if missed > 0 {
            self.shared.missed.fetch_add(missed as u64, Ordering::Relaxed);
        }
    }

    /// Tells the sounds what will be needed.
    fn look_ahead(&self, transport: &Transport) {
        let Some(clock) = self.clock else { return };
        let frames = |seconds: f64| (seconds * self.sample_rate) as i64;
        let (urgent, ahead) = (frames(URGENT), frames(LOOK_AHEAD));
        let look = |clip: &Prepared, clock: &Clock| {
            let begin = clock.frame_of(clip.start);
            clip.want(place(clip, clock, begin), clock.now - begin, clock.frame_of(clip.end) - begin, urgent, ahead);
        };
        for voice in &self.voices {
            if let Some(list) = &self.lists[voice.list] {
                let (now, end) = voice.upcoming(self.settings);
                list.clips[voice.clip].want(voice.place(), now, end, urgent, ahead);
            }
        }
        let begun = if self.playing { self.next } else { 0 };
        let near = |clip: &&Prepared| clock.frame_of(clip.start) < clock.now + ahead;
        self.clips()[begun..].iter().take_while(near).for_each(|clip| look(clip, &clock));

        // Back at the start of a loop there is no time to read anything.
        let start = transport.loop_range.map(|range| Transport { position_beats: range.start_beats, ..*transport });
        if let Some(clock) = start.filter(|_| self.playing).and_then(|start| Clock::new(&start, self.sample_rate)) {
            let near = |clip: &&Prepared| clock.frame_of(clip.start) < ahead;
            self.clips().iter().take_while(near).for_each(|clip| look(clip, &clock));
        }
    }
}

/// Where in its sound a clip begins that begins at a frame of the clock. Beats lie between frames: what the frame is
/// behind the beat is skipped, so that two clips cut from one go on from each other.
fn place(clip: &Prepared, clock: &Clock, begin: i64) -> f64 {
    let place = clip.offset + clock.behind(clip.start, begin) * clip.speed;
    if clip.kernel.is_some() {
        place
    } else {
        Clock::whole(place)
    }
}
