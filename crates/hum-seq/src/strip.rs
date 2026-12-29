//! A note column while its clip plays: where it is, what it sounds, and what its commands do to that.

use crate::clock::{Clock, NEVER};
use crate::effects::{self, Memory, Wave};
use crate::plan::{Plan, Voicing};
use crate::score::{Heard, Place};
use crate::{Event, EventKind, Expression, NoteAddress, Sink};
use hum_song::{ClipId, Fx, LaneId, MachineId, Note, NoteCell, PatternId};

/// Note ids go from 1 to this and then begin again. The numbers above are free for notes the player knows nothing of,
/// such as those played live.
pub const LAST_NOTE_ID: i32 = 0x3FFF_FFFF;

/// A clip while it plays.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub clip: ClipId,
    pub lane: LaneId,
    /// Index into the plan's patterns.
    pub pattern: usize,
    pub start: f64,
    pub end: f64,
    pub first_row: u32,
    pub rows: u32,
    pub rows_per_beat: f64,
}

impl Run {
    /// The pattern's row for a row counted from the clip's start.
    pub fn row(&self, row: u32) -> u32 {
        ((u64::from(self.first_row) + u64::from(row)) % u64::from(self.rows.max(1))) as u32
    }

    pub fn beat(&self, row: u32, part: f64) -> f64 {
        self.start + (f64::from(row) + part) / self.rows_per_beat
    }

    /// Rows are at the same beats.
    pub fn same_rows(&self, other: &Run) -> bool {
        (self.start, self.first_row, self.rows, self.rows_per_beat) == (other.start, other.first_row, other.rows, other.rows_per_beat)
    }
}

/// Which cell of the song a note comes from, to find out whether it is still there after an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Origin {
    pub clip: ClipId,
    pub pattern: PatternId,
    pub track: u32,
    pub column: u32,
    pub row: u32,
    pub key: u8,
}

/// A sounding note.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Voice {
    pub machine: MachineId,
    pub note: NoteAddress,
    pub origin: Origin,
    /// The column it began in, as it is found in other patterns.
    pub place: Place,
    /// The velocity it began with; expressions are relative to it.
    pub struck: f64,
    /// 0 to 1.
    level: f64,
    /// Semitones away from its key.
    pitch: f64,
    /// Where `G` slides it, in the same measure.
    goal: f64,
    pan: f64,
    /// Tuning, volume and pan as last sent.
    pub sent: [f64; 3],
}

/// What the row's commands add to the sound for one tick.
#[derive(Clone, Copy, Debug)]
struct Sway {
    /// Semitones.
    pitch: f64,
    level: f64,
    pan: f64,
    silent: bool,
}

impl Sway {
    const NONE: Self = Self { pitch: 0.0, level: 0.0, pan: 0.0, silent: false };
}

/// Where events of the frame being played go.
pub(crate) struct Out<'a> {
    pub sink: &'a mut dyn Sink,
    /// From the start of the segment.
    pub frame: u32,
    pub last_id: &'a mut i32,
}

impl Out<'_> {
    pub fn send(&mut self, machine: MachineId, kind: EventKind) {
        self.sink.event(machine, Event::new(self.frame, kind));
    }

    pub fn release(&mut self, voice: &Voice) {
        self.send(voice.machine, EventKind::NoteOff { note: voice.note, velocity: 0.0 });
    }

    pub fn end(&mut self, voice: &Voice, at_once: bool) {
        match at_once {
            true => self.send(voice.machine, EventKind::NoteChoke { note: voice.note }),
            false => self.release(voice),
        }
    }

    pub fn fresh_id(&mut self) -> i32 {
        *self.last_id = if *self.last_id < LAST_NOTE_ID { *self.last_id + 1 } else { 1 };
        *self.last_id
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Strip {
    pub run: Run,
    pub track: u32,
    pub column: u32,
    pub place: Place,
    /// The tick to play next: its row, counted from the clip's start, its number in the row, its beat and frame.
    row: u32,
    pub tick: u8,
    beat: f64,
    pub next: i64,
    /// The frame at which the clip ends.
    pub end: i64,
    /// The row that plays, with its commands as they act.
    cell: NoteCell,
    pub fx: [Fx; 2],
    pub voice: Option<Voice>,
    /// A note that began at this place in a clip before and now sounds on in this other track and column.
    pub away: Option<(u32, u32)>,
    /// The instrument named last; 0 if none was.
    instrument: u8,
    memory: Memory,
    /// Column volume, 0 to 1.
    volume: f64,
    /// Where notes begin.
    pan: f64,
    sway: Sway,
    vibrato: Wave<64>,
    tremolo: Wave<64>,
    panbrello: Wave<256>,
    /// Ticks since the note began, for tremor.
    tremor: u8,
    /// Ticks since the note last started, while the rows retrigger it.
    since_start: Option<u8>,
}

impl Strip {
    /// Begins with the first cell after the beat `from`.
    pub fn new(plan: &Plan, run: Run, heard: Heard, from: f64, now: i64, clock: &Clock) -> Self {
        let mut strip = Self {
            run,
            track: heard.track,
            column: heard.column,
            place: heard.place,
            row: ((from - run.start) * run.rows_per_beat).max(0.0) as u32,
            tick: 0,
            beat: 0.0,
            next: NEVER,
            end: clock.frame_of(run.end),
            cell: NoteCell::default(),
            fx: [Fx::default(); 2],
            voice: None,
            away: None,
            instrument: 0,
            memory: Memory::default(),
            volume: 1.0,
            pan: 0.5,
            sway: Sway::NONE,
            vibrato: Wave::default(),
            tremolo: Wave::default(),
            panbrello: Wave::default(),
            tremor: 0,
            since_start: None,
        };
        while strip.cell_beat(plan, strip.row) <= from {
            strip.row += 1;
        }
        strip.beat = strip.cell_beat(plan, strip.row);
        strip.next = clock.frame_of(strip.beat).max(now);
        strip
    }

    fn cell_of(&self, plan: &Plan, row: u32) -> NoteCell {
        plan.patterns[self.run.pattern].score.cell(self.track, self.column, self.run.row(row))
    }

    fn cell_beat(&self, plan: &Plan, row: u32) -> f64 {
        self.run.beat(row, f64::from(self.cell_of(plan, row).delay) / 256.0)
    }

    /// The next tick of this column may change the tempo.
    pub fn may_change_tempo(&self, plan: &Plan) -> bool {
        let first = self.tick == 0;
        let cell = if first { self.cell_of(plan, self.row) } else { self.cell };
        // On the first tick the memory has not been asked yet.
        let fx = if first { cell.fx } else { self.fx };
        fx.iter().any(|fx| effects::moves_tempo(fx, first)) || (plan.commands_reach_tempo && effects::sets_params(&cell))
    }

    pub fn retime(&mut self, now: i64, clock: &Clock) {
        if self.next > now {
            self.next = clock.frame_of(self.beat).max(now + 1);
        }
        if self.end > now {
            self.end = clock.frame_of(self.run.end).max(now + 1);
        }
    }

    /// Takes the sounding note of a column whose clip ends where this one begins, and if it is a column of the same
    /// pattern everything that the column remembers.
    pub fn take_over(&mut self, old: &mut Strip, same_pattern: bool) {
        self.voice = old.voice.take();
        if same_pattern {
            self.remember(old);
        } else if let Some(voice) = &mut self.voice {
            // This column has its own volume; the note is to go on as loud as it is.
            voice.level *= old.volume;
        }
    }

    fn remember(&mut self, old: &Strip) {
        self.instrument = old.instrument;
        self.memory = old.memory;
        self.volume = old.volume;
        self.pan = old.pan;
        self.since_start = old.since_start;
        (self.vibrato, self.tremolo, self.panbrello, self.tremor) = (old.vibrato, old.tremolo, old.panbrello, old.tremor);
    }

    /// Goes on for the same column in the plan before. The row that plays goes on with the cell it began with.
    pub fn follow(&mut self, old: &mut Strip, plan: &Plan, now: i64, clock: &Clock) {
        self.voice = old.voice.take();
        self.away = old.away;
        self.remember(old);
        if self.run.same_rows(&old.run) {
            (self.row, self.tick, self.cell, self.fx) = (old.row, old.tick, old.cell, old.fx);
            self.beat = if self.tick == 0 { self.cell_beat(plan, self.row) } else { old.beat };
            self.next = clock.frame_of(self.beat).max(now);
        }
    }

    /// First step of a tick: takes the cell, if it is the row's first.
    pub fn load(&mut self, plan: &Plan) {
        if self.tick == 0 {
            self.cell = self.cell_of(plan, self.row);
            for (slot, fx) in self.cell.fx.into_iter().enumerate() {
                self.fx[slot] = self.memory.recall(fx);
            }
            if self.cell.instrument != 0 {
                self.instrument = self.cell.instrument;
            }
            if !self.fx.iter().any(|fx| fx.command == b'Q') {
                self.since_start = None;
            }
        }
    }

    pub fn voicing<'a>(&self, plan: &'a Plan) -> Option<&'a Voicing> {
        let named = if self.instrument != 0 { self.instrument } else { plan.patterns[self.run.pattern].score.instrument(self.track) };
        plan.instruments[usize::from(named)].as_ref()
    }

    /// The key a note starts with at this tick, transposed, with the instrument that plays it.
    pub fn starting<'a>(&self, plan: &'a Plan) -> Option<(u8, i16, &'a Voicing)> {
        let Note::Key(key) = self.cell.note else { return None };
        let slides = self.voice.is_some() && effects::slides_to_note(&self.fx);
        if slides || self.tick != effects::start_tick(&self.fx) {
            return None;
        }
        let voicing = self.voicing(plan)?;
        let sounding = i16::from(key) + i16::from(voicing.transpose);
        (0..=127).contains(&sounding).then_some((key, sounding, voicing))
    }

    /// This tick ends what sounded in the column. Asked between the two steps.
    pub fn ends_note(&self) -> bool {
        self.cell.note != Note::Empty && self.tick == effects::start_tick(&self.fx)
    }

    /// And at once.
    pub fn cuts_note(&self) -> bool {
        self.cell.note == Note::Cut
    }

    /// Second step of a tick: notes and expressions.
    pub fn play(&mut self, plan: &Plan, out: &mut Out) {
        let mut started = false;
        self.sway = Sway::NONE;
        if self.tick == effects::start_tick(&self.fx) {
            started = self.act(plan, out);
        }
        for fx in self.fx {
            self.command(fx, started, out);
        }
        self.express(out);
    }

    /// The cell without its commands. True if a note started.
    fn act(&mut self, plan: &Plan, out: &mut Out) -> bool {
        if let Some(pan) = self.cell.pan {
            self.set_pan(f64::from(pan.min(0x80)) / 128.0);
        }
        match self.cell.note {
            Note::Key(key) => match self.voice.is_some() && effects::slides_to_note(&self.fx) {
                true => self.aim(plan, key),
                false => {
                    let start = self.starting(plan).map(|(key, sounding, voicing)| (key, sounding, voicing.machine));
                    self.end(out, false);
                    if let Some((key, sounding, machine)) = start {
                        self.start(plan, key, sounding, machine, out);
                        return true;
                    }
                }
            },
            Note::Off | Note::Fade => self.end(out, false),
            Note::Cut => self.end(out, true),
            Note::Empty => {}
        }
        if let (Some(voice), Some(volume)) = (&mut self.voice, self.cell.volume) {
            voice.level = level(volume);
        }
        false
    }

    fn start(&mut self, plan: &Plan, key: u8, sounding: i16, machine: MachineId, out: &mut Out) {
        let origin = Origin {
            clip: self.run.clip,
            pattern: plan.patterns[self.run.pattern].id,
            track: self.track,
            column: self.column,
            row: self.run.row(self.row),
            key,
        };
        let level = self.cell.volume.map_or(1.0, level);
        let note = NoteAddress { port: 0, channel: 0, key: sounding, id: out.fresh_id() };
        let sent = [0.0, 1.0, 0.5];
        let (place, pan) = (self.place, self.pan);
        self.voice = Some(Voice { machine, note, origin, place, struck: level, level, pitch: 0.0, goal: 0.0, pan, sent });
        (self.vibrato, self.tremolo, self.panbrello, self.tremor) = Default::default();
        out.send(machine, EventKind::NoteOn { note, velocity: level });
    }

    fn end(&mut self, out: &mut Out, at_once: bool) {
        if let Some(voice) = self.voice.take() {
            out.end(&voice, at_once);
        }
    }

    /// Starts the sounding note again, as it is now.
    fn start_again(&mut self, change: u8, out: &mut Out) {
        let Some(mut voice) = self.voice else { return };
        out.release(&voice);
        voice.level = effects::retriggered(change, voice.level);
        voice.struck = voice.level;
        voice.note.id = out.fresh_id();
        voice.sent = [0.0, 1.0, 0.5];
        out.send(voice.machine, EventKind::NoteOn { note: voice.note, velocity: voice.level });
        self.voice = Some(voice);
    }

    fn aim(&mut self, plan: &Plan, key: u8) {
        let transpose = self.voicing(plan).map_or(0, |voicing| voicing.transpose);
        if let Some(voice) = &mut self.voice {
            voice.goal = f64::from(i16::from(key) + i16::from(transpose) - voice.note.key);
        }
    }

    fn set_pan(&mut self, pan: f64) {
        self.pan = pan;
        if let Some(voice) = &mut self.voice {
            voice.pan = pan;
        }
    }

    /// One tick of a command. Those that set parameters were done before the notes.
    fn command(&mut self, fx: Fx, started: bool, out: &mut Out) {
        let (value, tick) = (fx.value, self.tick);
        let (x, y) = effects::digits(value);
        match fx.command {
            b'D' => self.slide_level(value),
            b'E' => self.bend(-effects::bend(value, tick)),
            b'F' => self.bend(effects::bend(value, tick)),
            b'G' => self.glide(value),
            b'H' => self.vibrate(value, 16.0),
            b'U' => self.vibrate(value, 64.0),
            b'K' => {
                self.vibrate(self.memory.vibrato(), 16.0);
                self.slide_level(value);
            }
            b'L' => {
                self.glide(self.memory.glide());
                self.slide_level(value);
            }
            b'J' => self.sway.pitch += f64::from([0, x, y][usize::from(tick % 3)]),
            b'I' => {
                let (on, off) = (x.max(1), y.max(1));
                self.sway.silent = self.tremor >= on;
                self.tremor = (self.tremor + 1) % (on + off);
            }
            b'M' if tick == 0 && value <= 0x40 => self.volume = f64::from(value) / 64.0,
            b'N' => self.volume = (self.volume + effects::slide(value, tick) / 64.0).clamp(0.0, 1.0),
            b'P' => {
                let from = self.voice.map_or(self.pan, |voice| voice.pan);
                self.set_pan((from - effects::slide(value, tick) / 64.0).clamp(0.0, 1.0));
            }
            b'X' if tick == 0 => self.set_pan(effects::pan(value)),
            b'Q' => self.retrigger(x, y.max(1), started, out),
            b'R' => self.sway.level += self.tremolo.next(x) * f64::from(y) / 32.0,
            b'Y' => self.sway.pan += self.panbrello.next(x) * f64::from(y) / 32.0,
            b'S' if x == 0xC && tick == y.max(1) => self.end(out, true),
            _ => {}
        }
    }

    fn slide_level(&mut self, value: u8) {
        if let Some(voice) = &mut self.voice {
            voice.level = (voice.level + effects::slide(value, self.tick) / 64.0).clamp(0.0, 1.0);
        }
    }

    fn bend(&mut self, semitones: f64) {
        if let Some(voice) = &mut self.voice {
            voice.pitch = (voice.pitch + semitones).clamp(-120.0, 120.0);
        }
    }

    fn glide(&mut self, value: u8) {
        if let (Some(voice), 1..) = (&mut self.voice, self.tick) {
            let step = f64::from(value) / 16.0;
            voice.pitch += (voice.goal - voice.pitch).clamp(-step, step);
        }
    }

    fn vibrate(&mut self, value: u8, part: f64) {
        let (speed, depth) = effects::digits(value);
        self.sway.pitch += self.vibrato.next(speed) * f64::from(depth) / part;
    }

    fn retrigger(&mut self, change: u8, every: u8, started: bool, out: &mut Out) {
        self.since_start = match self.since_start {
            _ if started => Some(0),
            None => Some(0),
            Some(ticks) if ticks + 1 >= every => {
                self.start_again(change, out);
                Some(0)
            }
            Some(ticks) => Some(ticks + 1),
        };
    }

    /// Sends what is not as the machine knows it.
    fn express(&mut self, out: &mut Out) {
        let Some(voice) = &mut self.voice else { return };
        let level = (voice.level + self.sway.level).clamp(0.0, 1.0) * self.volume;
        let level = if self.sway.silent { 0.0 } else { level };
        let struck = if voice.struck > 0.0 { voice.struck } else { 1.0 };
        let now = [
            (voice.pitch + self.sway.pitch).clamp(-120.0, 120.0),
            (level / struck).min(4.0),
            (voice.pan + self.sway.pan).clamp(0.0, 1.0),
        ];
        for (n, expression) in [Expression::Tuning, Expression::Volume, Expression::Pan].into_iter().enumerate() {
            if now[n] != voice.sent[n] {
                voice.sent[n] = now[n];
                out.send(voice.machine, EventKind::NoteExpression { note: voice.note, expression, value: now[n] });
            }
        }
    }

    /// Last step of a tick: finds the next one.
    pub fn advance(&mut self, plan: &Plan, now: i64, clock: &Clock) {
        let cell_beat = self.cell_beat(plan, self.row + 1);
        let cell_frame = clock.frame_of(cell_beat);
        while effects::runs_on_ticks(&self.fx) && self.tick + 1 < plan.ticks {
            self.tick += 1;
            let part = f64::from(self.cell.delay) / 256.0 + f64::from(self.tick) / f64::from(plan.ticks);
            self.beat = self.run.beat(self.row, part);
            self.next = clock.frame_of(self.beat);
            if self.next >= cell_frame {
                break;
            }
            // Ticks shorter than a frame: those that would fall on this one are left out.
            if self.next > now {
                return;
            }
        }
        (self.row, self.tick, self.beat) = (self.row + 1, 0, cell_beat);
        self.next = cell_frame.max(now + 1);
    }
}

fn level(volume: u8) -> f64 {
    f64::from(volume.min(0x7F)) / 127.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_ids_begin_again_below_those_that_are_not_the_players() {
        struct Nowhere;
        impl Sink for Nowhere {
            fn event(&mut self, _machine: MachineId, _event: Event) {}
        }
        let mut last_id = LAST_NOTE_ID - 1;
        let mut out = Out { sink: &mut Nowhere, frame: 0, last_id: &mut last_id };
        assert_eq!([out.fresh_id(), out.fresh_id(), out.fresh_id()], [LAST_NOTE_ID, 1, 2]);
    }
}
