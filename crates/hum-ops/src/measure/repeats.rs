//! Which bars of a song are the same: by what is written in them, since nothing with noise or a free wobble in it
//! ever sounds the same twice.

use hum_song::{value_at, ClipContent, Column, EnvTarget, MachineId, ParamTarget, Pattern, PatternId, Song};

/// Longest group of bars that is looked for going round.
const PERIODS: [usize; 5] = [1, 2, 4, 8, 16];
/// Time is counted in this many parts of a beat: whole for every usual number of rows in a beat.
const GRAIN: f64 = 960.0;

/// Something written: when in the bar, for what, and which value.
type Event = (i64, u64, u64);

/// What is written in one bar, in order. Empty if nothing begins in it.
pub type Bar = Vec<Event>;

/// Bars that go round: from and to, counted from 0 with the end not included, and how many differ among them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Round {
    pub from: usize,
    pub to: usize,
    pub period: usize,
}

struct Book<'a> {
    song: &'a Song,
    machines: Option<&'a [MachineId]>,
    /// Beats: where it begins, where the first bar line after that is, how long a bar is, and where it ends.
    from: f64,
    bar: f64,
    to: f64,
    bars: Vec<Bar>,
}

/// What is written for some machines, or for all, in the bars between two beats of the song or of one pattern.
pub fn bars(song: &Song, pattern: Option<PatternId>, from: f64, to: f64, machines: Option<&[MachineId]>) -> Vec<Bar> {
    let bar = f64::from(song.beats_per_bar.max(1));
    let first = (from / bar).floor();
    let count = ((to / bar).ceil() - first).clamp(0.0, 100_000.0) as usize;
    let mut book = Book { song, machines, from, bar, to, bars: vec![Vec::new(); count] };
    if let Some(pattern) = pattern.and_then(|id| song.pattern(id)) {
        book.pattern(pattern, 0, 0.0, to);
    } else {
        book.lanes();
    }
    book.bars.iter_mut().for_each(|bar| bar.sort_unstable());
    book.bars
}

impl Book<'_> {
    fn is_in(&self, machine: MachineId) -> bool {
        self.machines.is_none_or(|machines| machines.contains(&machine))
    }

    fn note(&mut self, beat: f64, what: u64, value: u64) {
        if beat < self.from - 1e-9 || beat >= self.to - 1e-9 {
            return;
        }
        let grain = (beat * GRAIN).round() as i64;
        let bar = (self.bar * GRAIN).round() as i64;
        let first = (self.from / self.bar).floor() as i64;
        let at = usize::try_from(grain.div_euclid(bar) - first).ok();
        if let Some(found) = at.and_then(|at| self.bars.get_mut(at)) {
            found.push((grain.rem_euclid(bar), what, value));
        }
    }

    fn lanes(&mut self) {
        let (song, from, to) = (self.song, self.from, self.to);
        for lane in song.lanes.iter().filter(|lane| song.lane_sounds(lane)) {
            for clip in lane.clips.iter().filter(|clip| !clip.muted && clip.end() > from && clip.start < to) {
                match &clip.content {
                    ClipContent::Pattern { pattern, first_row } => {
                        if let Some(pattern) = song.pattern(*pattern) {
                            self.pattern(pattern, *first_row, clip.start, clip.end());
                        }
                    }
                    ClipContent::Audio(audio) if lane.tape.is_none_or(|tape| self.is_in(tape)) => {
                        // In every bar it plays another part of its sound.
                        let mut beat = clip.start;
                        while beat < clip.end().min(self.to) {
                            let offset = audio.offset + song.seconds_between(clip.start, beat) * audio.speed();
                            self.note(beat, 1 << 40 | u64::from(audio.sample.0), (offset * 1000.0).round() as u64);
                            beat = ((beat / self.bar).floor() + 1.0) * self.bar;
                        }
                    }
                    ClipContent::Audio(_) => {}
                }
            }
            for envelope in &lane.envelopes {
                let (machine, what) = match envelope.target {
                    EnvTarget::Param(target) => (target.machine, param(target)),
                    EnvTarget::CableGain(id) => match song.cable(id) {
                        Some(cable) => (cable.from, 3 << 40 | u64::from(id.0)),
                        None => continue,
                    },
                };
                if self.is_in(machine) {
                    let half = |k: u32| from + f64::from(k) * 0.5;
                    let beats: Vec<f64> = (0..).map(half).take_while(|beat| *beat < to).collect();
                    for beat in beats {
                        self.curve(beat, what, value_at(&envelope.points, beat));
                    }
                }
            }
        }
    }

    fn curve(&mut self, beat: f64, what: u64, value: Option<f32>) {
        if let Some(value) = value {
            self.note(beat, what, (f64::from(value) * 100.0).round() as u64);
        }
    }

    fn pattern(&mut self, pattern: &Pattern, first_row: u32, start: f64, end: f64) {
        let (song, rows) = (self.song, pattern.rows.max(1));
        let lpb = f64::from(song.lpb_of(pattern).max(1));
        let begin = ((self.from.max(start) - start) * lpb).floor().max(0.0) as u32;
        for k in begin.. {
            let beat = start + f64::from(k) / lpb;
            if beat >= end.min(self.to) - 1e-9 {
                break;
            }
            let row = ((first_row + k) % rows) as usize;
            for (track, number) in pattern.tracks.iter().zip(0u64..).filter(|(track, _)| !track.muted) {
                for (column, place) in track.columns.iter().zip(0u64..) {
                    match column {
                        Column::Notes(notes) => {
                            let Some(cell) = notes.cells.get(row).filter(|cell| !cell.is_empty()) else { continue };
                            let instrument = if cell.instrument > 0 { cell.instrument } else { track.instrument };
                            let machine = song.instrument(instrument).map(|instrument| instrument.machine);
                            if machine.is_none_or(|machine| self.is_in(machine)) {
                                self.note(beat, number << 8 | place, hash(&(cell.note, instrument, cell.volume, cell.pan, cell.delay, cell.fx.map(|fx| (fx.command, fx.value)))));
                            }
                        }
                        Column::Param(column) if self.is_in(column.target.machine) => {
                            if let Some(value) = column.cells.get(row).and_then(|cell| cell.value) {
                                self.note(beat, param(column.target), value.into());
                            }
                        }
                        Column::Param(_) => {}
                    }
                }
            }
            for curve in &pattern.curves {
                if self.is_in(curve.target.machine) {
                    self.curve(beat, param(curve.target), value_at(&curve.points, row as f64));
                }
            }
        }
    }
}

fn param(target: ParamTarget) -> u64 {
    1 << 63 | u64::from(target.machine.0) << 32 | u64::from(target.param)
}

fn hash(value: &impl std::fmt::Debug) -> u64 {
    // FNV-1a over how it is written: the types of the song have no hash of their own.
    format!("{value:?}").bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

/// How many bars have something in them, and how many different ones there are.
pub fn count(bars: &[Bar]) -> (usize, usize) {
    let mut written: Vec<&Bar> = bars.iter().filter(|bar| !bar.is_empty()).collect();
    let all = written.len();
    written.sort_unstable();
    written.dedup();
    (all, written.len())
}

/// The longest stretch in which some bars go round without a change.
pub fn longest(bars: &[Bar]) -> Option<Round> {
    let mut longest: Option<Round> = None;
    for period in PERIODS {
        let mut from = 0;
        for bar in period..=bars.len() {
            if bar < bars.len() && bars[bar] == bars[bar - period] {
                continue;
            }
            let long = bar - from;
            let is_silent = bars[from..bar].iter().take(period).all(Vec::is_empty);
            if long >= 2 * period && !is_silent && longest.is_none_or(|known| long > known.to - known.from) {
                longest = Some(Round { from, to: bar, period });
            }
            from = bar + 1 - period;
        }
    }
    longest
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::{Builder, Point, TrackSpec};

    /// Patterns of a bar for one instrument, played in this order.
    fn song(order: &str) -> (Builder, MachineId) {
        let mut b = Builder::new("", 125.0);
        let machine = b.synth("Drums", &["Tone"]);
        let number = b.instrument(machine);
        let patterns: Vec<PatternId> = ["C-5", "D-5", "E-5"]
            .iter()
            .zip(["a", "b", "c"])
            .map(|(note, name)| b.pattern(name, 16, &[TrackSpec::notes("t", number, 1)], &format!("00: {note}\n08: {note}")))
            .collect();
        for (letter, start) in order.chars().zip(0u32..) {
            if let Some(at) = "abc".find(letter) {
                b.play(patterns[at], f64::from(start) * 4.0);
            }
        }
        (b, machine)
    }

    fn all(b: &Builder, bars_long: usize) -> Vec<Bar> {
        bars(&b.song, None, 0.0, bars_long as f64 * 4.0, None)
    }

    #[test]
    fn bars_that_repeat_are_told_from_bars_that_change() {
        let (b, _) = song("aaaabcaa");
        assert_eq!(count(&all(&b, 8)), (8, 3));
        assert_eq!(longest(&all(&b, 8)), Some(Round { from: 0, to: 4, period: 1 }));
        let (b, _) = song("cabababb");
        assert_eq!(longest(&all(&b, 8)), Some(Round { from: 1, to: 7, period: 2 }));
        let (b, _) = song("..a.....");
        assert_eq!((count(&all(&b, 8)), longest(&all(&b, 8))), ((1, 1), None), "silence is no loop");
    }

    #[test]
    fn a_curve_a_mute_and_the_machine_that_is_asked_for_count() {
        let (mut b, machine) = song("aaaa");
        let lane = b.song.lanes[0].id;
        let envelope = b.song.add_envelope(lane, EnvTarget::Param(b.param(machine, "Tone"))).unwrap();
        for (at, value) in [(8.0, 0.2), (16.0, 0.9)] {
            b.song.add_envelope_point(envelope, Point { at, value, shape: Default::default() }).unwrap();
        }
        assert_eq!(count(&all(&b, 4)).1, 3, "two bars before the curve moves, two while it does");
        assert_eq!(count(&bars(&b.song, None, 0.0, 16.0, Some(&[]))), (0, 0));
        b.song.lane_mut(lane).unwrap().clips[1].muted = true;
        b.song.remove_envelope(envelope).unwrap();
        assert_eq!(count(&all(&b, 4)), (3, 1));
    }

    #[test]
    fn a_long_sound_is_another_in_each_bar_and_a_cut_one_the_same() {
        let mut b = Builder::new("", 120.0);
        let sample = b.sample("Tape", "a.wav", 48_000 * 60);
        let lane = b.lane("Tape");
        let clip = b.audio(lane, sample, 0.0);
        b.song.resize_clip(clip, 16.0).unwrap();
        assert_eq!(count(&all(&b, 4)), (4, 4));
        b.song.resize_clip(clip, 4.0).unwrap();
        for bar in [4.0, 8.0, 12.0] {
            b.song.copy_clip(clip, lane, bar).unwrap();
        }
        assert_eq!(count(&all(&b, 4)), (4, 1));
    }

    #[test]
    fn a_pattern_alone_and_odd_ranges_do_no_harm() {
        let (b, _) = song("ab");
        let id = b.song.patterns[0].id;
        assert_eq!(count(&bars(&b.song, Some(id), 0.0, 4.0, None)), (1, 1));
        for (from, to) in [(1.0, 7.0), (5.0, 5.0), (0.0, 0.0), (7.9, 8.0), (100.0, 104.0)] {
            longest(&bars(&b.song, None, from, to, None));
        }
        assert_eq!(bars(&b.song, None, 1.0, 7.0, None).len(), 2);
    }
}
