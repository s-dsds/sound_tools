//! Where in the sample a voice is: forwards or in reverse, through loops, stretched in time.
//!
//! A [`Playhead`] is one position that walks a [`Track`]. A [`Player`] has one that says where the
//! sound has got to, and reads from it directly; while the time is stretched, two more read cycles
//! of the sound from there, one fading into the other.

use crate::instrument::{Layer, LoopMode};
use crate::reader::{Reader, Seam};
use sample_kit::SampleData;

/// Milliseconds over which a sound that starts in the middle of the file fades in.
const FADE_IN: f64 = 0.4;
/// Milliseconds over which the end of the part that plays fades out.
const FADE_OUT: f64 = 1.0;

/// A loop, in frames: `from..to`, at least one frame long.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Round {
    from: f64,
    to: f64,
    ping_pong: bool,
    /// Frames of crossfade (forward loops only).
    fade: f64,
}

impl Round {
    fn new(l: &crate::instrument::Loop, [start, end]: [usize; 2], reverse: bool, frames: usize, rate: f64) -> Option<Self> {
        if l.mode == LoopMode::Off {
            return None;
        }
        let to = l.end.map_or(end, |e| (e as usize).min(end));
        let from = (l.start as usize).max(start);
        if from >= to {
            return None;
        }
        // The crossfade mixes in what lies before the start; in reverse, what lies after the end.
        let room = if reverse { frames - to } else { from };
        let fade = (f64::from(l.crossfade) * 1e-3 * rate).min((to - from) as f64).min(room as f64);
        let ping_pong = l.mode == LoopMode::PingPong;
        Some(Self { from: from as f64, to: to as f64, ping_pong, fade: if ping_pong { 0.0 } else { fade } })
    }

    /// The last position before it turns round.
    fn top(&self) -> f64 {
        self.to - 1.0
    }
}

/// The part of a sample that a voice plays, and its loops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Track {
    start: f64,
    end: f64,
    reverse: bool,
    main: Option<Round>,
    sustain: Option<Round>,
    /// Frames of the file per second.
    rate: f64,
    frames: f64,
}

impl Track {
    /// What `layer` plays of `data`: the whole layer, or one of its slices. `flip` turns its direction
    /// round.
    pub fn new(layer: &Layer, slice: Option<usize>, data: &SampleData, flip: bool) -> Self {
        let frames = data.frames();
        let region = layer.region(slice, frames);
        let reverse = layer.reverse != flip;
        let rate = data.sample_rate();
        let round = |l| if slice.is_some() { None } else { Round::new(l, region, reverse, frames, rate) };
        Self {
            start: region[0] as f64,
            end: region[1] as f64,
            reverse,
            main: round(&layer.main_loop),
            sustain: round(&layer.sustain_loop),
            rate,
            frames: frames as f64,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    /// The loop that is active.
    fn round(&self, held: bool) -> Option<&Round> {
        if held {
            self.sustain.as_ref().or(self.main.as_ref())
        } else {
            self.main.as_ref()
        }
    }
}

/// A position walking a track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playhead {
    pub pos: f64,
    backwards: bool,
    /// It has been round the loop, so on both sides of it is the loop.
    looped: bool,
}

impl Playhead {
    /// `offset` (0 to 1) of the way into the track.
    pub fn new(track: &Track, offset: f64) -> Self {
        let into = (track.end - track.start) * offset.clamp(0.0, 1.0);
        let pos = if track.reverse { track.end - 1.0 - into } else { track.start + into };
        Self { pos: pos.floor(), backwards: track.reverse, looped: false }
    }

    /// Whether it has run off the end of the track.
    pub fn is_over(&self, track: &Track) -> bool {
        if self.backwards {
            self.pos < track.start
        } else {
            self.pos >= track.end
        }
    }

    /// Moves on by `step` frames.
    #[inline]
    pub fn advance(&mut self, track: &Track, step: f64, held: bool) {
        let before = self.pos;
        self.pos += if self.backwards { -step } else { step };
        // Let go on the way back of a ping-pong loop: it turns round once more, and leaves.
        let leaving = !held && self.backwards != track.reverse && track.main.is_none_or(|m| !m.ping_pong);
        let round = if leaving { track.sustain.as_ref().or(track.main.as_ref()) } else { track.round(held) };
        let Some(round) = round else {
            self.looped = false;
            return;
        };
        if round.ping_pong || leaving {
            self.bounce(round, before);
        } else if !self.backwards && before < round.to && self.pos >= round.to {
            self.pos = round.from + (self.pos - round.to) % (round.to - round.from);
            self.looped = true;
        } else if self.backwards && before >= round.from && self.pos < round.from {
            self.pos = round.from + (self.pos - round.from).rem_euclid(round.to - round.from);
            self.looped = true;
        }
    }

    fn bounce(&mut self, round: &Round, before: f64) {
        let length = round.top() - round.from;
        let over = if self.backwards {
            if before < round.from || self.pos >= round.from {
                return;
            }
            round.from - self.pos
        } else {
            if before > round.top() || self.pos <= round.top() {
                return;
            }
            self.pos - round.top()
        };
        self.looped = true;
        if length <= 0.0 {
            self.pos = round.from;
            return;
        }
        // How far it has got from the end it bounced off, there and back as often as it takes.
        let low = self.backwards;
        let way = over % (2.0 * length);
        let way = if way <= length {
            self.backwards = !self.backwards;
            way
        } else {
            2.0 * length - way
        };
        self.pos = if low { round.from + way } else { round.top() - way };
    }

    /// The sound here, fading out towards the end of the track.
    #[inline]
    fn read(&self, track: &Track, data: &SampleData, reader: &Reader, speed: f64, held: bool) -> [f32; 2] {
        let inside = track.round(held).filter(|r| if self.backwards { self.pos >= r.from } else { self.pos < r.to });
        let Some(round) = inside else {
            let left = if self.backwards { self.pos - track.start + 1.0 } else { track.end - self.pos };
            if left <= 0.0 {
                return [0.0; 2];
            }
            let out = reader.read(data, self.pos, None);
            let fade = FADE_OUT * 1e-3 * track.rate * speed.max(0.05);
            let gain = if left < fade { (left / fade) as f32 } else { 1.0 };
            return [out[0] * gain, out[1] * gain];
        };
        if round.fade >= 1.0 {
            let left = if self.backwards { self.pos - round.from } else { round.to - self.pos };
            let out = reader.read(data, self.pos, None);
            if left >= round.fade {
                return out;
            }
            let length = round.to - round.from;
            let other = reader.read(data, if self.backwards { self.pos + length } else { self.pos - length }, None);
            let t = (1.0 - left / round.fade) as f32;
            return [out[0] + t * (other[0] - out[0]), out[1] + t * (other[1] - out[1])];
        }
        let seam = Seam {
            from: round.from as i64,
            to: round.to as i64,
            ping_pong: round.ping_pong,
            before: self.looped || self.backwards,
            after: self.looped || !self.backwards,
        };
        reader.read(data, self.pos, Some(&seam))
    }

    /// After the loop was moved: back into it, if it was there before.
    fn follow(&mut self, old: &Track, new: &Track, held: bool) {
        let (Some(was), Some(is)) = (old.round(held), new.round(held)) else { return };
        let inside = |r: &Round| self.pos >= r.from && self.pos < r.to;
        if inside(was) && !inside(is) && (self.looped || self.pos >= is.to) {
            self.pos = is.from + (self.pos - is.from).rem_euclid(is.to - is.from);
        }
    }
}

/// How the time is stretched at the moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cycles {
    /// Frames of the output per cycle, at least 1.
    pub length: f64,
    /// The part of a cycle that fades into the next.
    pub crossfade: f64,
}

/// What reads a voice's sample.
#[derive(Clone, Debug)]
pub struct Player {
    track: Track,
    /// Where the sound has got to.
    head: Playhead,
    /// While stretched: the cycle that is heard, the one before it, and how far they are.
    cycle: Option<[Playhead; 2]>,
    at: f64,
    fade_in: u32,
    fade_in_left: u32,
}

impl Player {
    pub fn new(track: Track, offset: f64, sample_rate: f64) -> Self {
        let head = Playhead::new(&track, offset);
        let first = if track.reverse { track.frames - 1.0 } else { 0.0 };
        let fade_in = if head.pos == first { 0 } else { (FADE_IN * 1e-3 * sample_rate).round() as u32 };
        Self { track, head, cycle: None, at: 0.0, fade_in, fade_in_left: fade_in }
    }

    pub fn is_over(&self) -> bool {
        self.head.is_over(&self.track)
    }

    /// The frame of the file it has got to.
    pub fn position(&self) -> f64 {
        self.head.pos
    }

    pub fn is_reversed(&self) -> bool {
        self.track.reverse
    }

    /// Plays `track` from now on, from the same place.
    pub fn retrack(&mut self, track: Track, held: bool) {
        self.head.follow(&self.track, &track, held);
        for head in self.cycle.iter_mut().flatten() {
            head.follow(&self.track, &track, held);
        }
        self.track = track;
    }

    /// The next frame. `speed`: frames of the file per frame of the output that are heard; `pace`: that
    /// the sound goes on by, which differs from it when `cycles` stretch the time.
    #[inline]
    pub fn next(&mut self, data: &SampleData, reader: &Reader, speed: f64, pace: f64, cycles: Option<&Cycles>, held: bool) -> [f32; 2] {
        if self.is_over() {
            return [0.0; 2];
        }
        let mut out = match cycles {
            None => {
                self.cycle = None;
                self.head.read(&self.track, data, reader, speed, held)
            }
            Some(cycles) => self.stretched(data, reader, speed, cycles, held),
        };
        if self.fade_in_left > 0 {
            let gain = 1.0 - self.fade_in_left as f32 / (self.fade_in + 1) as f32;
            out = [out[0] * gain, out[1] * gain];
            self.fade_in_left -= 1;
        }
        self.head.advance(&self.track, if cycles.is_some() { pace } else { speed }, held);
        out
    }

    fn stretched(&mut self, data: &SampleData, reader: &Reader, speed: f64, cycles: &Cycles, held: bool) -> [f32; 2] {
        let heads = match &mut self.cycle {
            None => {
                self.at = 0.0;
                self.cycle.insert([self.head; 2])
            }
            Some(heads) => {
                if self.at >= cycles.length {
                    self.at = (self.at - cycles.length) % cycles.length;
                    // The next cycle starts where the sound has got to.
                    *heads = [self.head, heads[0]];
                }
                heads
            }
        };
        let mut out = heads[0].read(&self.track, data, reader, speed, held);
        let fade = cycles.crossfade * cycles.length;
        if self.at < fade {
            let old = heads[1].read(&self.track, data, reader, speed, held);
            let t = ((self.at + 1.0) / (fade + 1.0)) as f32;
            out = [old[0] + t * (out[0] - old[0]), old[1] + t * (out[1] - old[1])];
        }
        for head in heads {
            head.advance(&self.track, speed, held);
        }
        self.at += 1.0;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::{Loop, Quality};

    /// A file whose frames say where they are.
    fn numbers(n: usize) -> SampleData {
        SampleData::new(vec![(0..n).map(|i| i as f32).collect()], 1000.0)
    }

    fn layer(main: Loop, sustain: Loop) -> Layer {
        Layer { main_loop: main, sustain_loop: sustain, quality: Quality::Linear, ..Layer::default() }
    }

    /// Positions passed, the key coming up before frame `off`.
    fn walk(layer: &Layer, frames: usize, step: f64, count: usize, off: usize) -> Vec<f64> {
        let track = Track::new(layer, None, &numbers(frames), false);
        let mut head = Playhead::new(&track, 0.0);
        let mut out = Vec::new();
        for i in 0..count {
            if head.is_over(&track) {
                break;
            }
            out.push(head.pos);
            head.advance(&track, step, i < off);
        }
        out
    }

    #[test]
    fn a_forward_loop_comes_back_to_its_start() {
        let l = layer(Loop::forward(2, 5), Loop::default());
        assert_eq!(walk(&l, 8, 1.0, 9, 99), [0.0, 1.0, 2.0, 3.0, 4.0, 2.0, 3.0, 4.0, 2.0]);
        assert_eq!(walk(&l, 8, 1.5, 6, 99), [0.0, 1.5, 3.0, 4.5, 3.0, 4.5], "what is over the end is kept");
        assert_eq!(walk(&l, 8, 7.0, 3, 99), [0.0, 4.0, 2.0], "even several rounds at once");
        assert_eq!(walk(&Layer { reverse: true, ..l }, 8, 1.0, 9, 99), [7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 4.0, 3.0, 2.0]);
    }

    #[test]
    fn a_ping_pong_loop_turns_round_at_both_ends() {
        let l = layer(Loop::ping_pong(2, 5), Loop::default());
        assert_eq!(walk(&l, 8, 1.0, 11, 99), [0.0, 1.0, 2.0, 3.0, 4.0, 3.0, 2.0, 3.0, 4.0, 3.0, 2.0]);
        assert_eq!(walk(&l, 8, 1.5, 7, 99), [0.0, 1.5, 3.0, 3.5, 2.0, 3.5, 3.0]);
        assert_eq!(walk(&Layer { reverse: true, ..l.clone() }, 8, 1.0, 9, 99), [7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 3.0, 4.0, 3.0]);
        // Any step stays inside, once in.
        for step in [0.3, 2.9, 4.0, 5.3, 17.0] {
            assert!(walk(&l, 8, step, 400, 999)[20..].iter().all(|p| (2.0..=4.0).contains(p)), "step {step}");
        }
        let one = layer(Loop::ping_pong(3, 4), Loop::default());
        assert_eq!(walk(&one, 8, 1.0, 6, 99), [0.0, 1.0, 2.0, 3.0, 3.0, 3.0]);
    }

    #[test]
    fn the_sustain_loop_is_left_when_the_key_comes_up() {
        let l = layer(Loop::default(), Loop::forward(1, 3));
        assert_eq!(walk(&l, 6, 1.0, 20, 5), [0.0, 1.0, 2.0, 1.0, 2.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        let into_the_other = layer(Loop::forward(4, 6), Loop::forward(1, 3));
        assert_eq!(walk(&into_the_other, 8, 1.0, 11, 4), [0.0, 1.0, 2.0, 1.0, 2.0, 3.0, 4.0, 5.0, 4.0, 5.0, 4.0]);
        // Let go on the way back: once more round and out.
        let back = layer(Loop::default(), Loop::ping_pong(1, 5));
        assert_eq!(walk(&back, 7, 1.0, 20, 6), [0.0, 1.0, 2.0, 3.0, 4.0, 3.0, 2.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    }

    fn play(player: &mut Player, data: &SampleData, speed: f64, pace: f64, cycles: Option<Cycles>, count: usize) -> Vec<f32> {
        let reader = Reader::new(Quality::Linear, speed);
        (0..count).map(|_| player.next(data, &reader, speed, pace, cycles.as_ref(), true)[0]).collect()
    }

    #[test]
    fn the_offset_starts_part_of_the_way_in_from_either_side() {
        let data = numbers(100);
        let head = |reverse: bool, offset: f64| {
            let l = Layer { reverse, start: 20, end: Some(60), ..Layer::default() };
            Playhead::new(&Track::new(&l, None, &data, false), offset).pos
        };
        assert_eq!([head(false, 0.0), head(false, 0.25), head(true, 0.0), head(true, 0.25)], [20.0, 30.0, 59.0, 49.0]);
        let flipped = Track::new(&Layer::default(), None, &data, true);
        assert_eq!(Playhead::new(&flipped, 0.0).pos, 99.0);
    }

    #[test]
    fn a_crossfaded_loop_has_no_step_at_its_seam() {
        // A ramp jumps where a loop goes back, unless the jump is faded.
        let data = numbers(400);
        let steps = |crossfade: f32| {
            let l = layer(Loop { crossfade, ..Loop::forward(100, 200) }, Loop::default());
            let mut player = Player::new(Track::new(&l, None, &data, false), 0.0, 48_000.0);
            let out = play(&mut player, &data, 1.0, 1.0, None, 600);
            out.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()))
        };
        assert!(steps(0.0) > 90.0 && steps(50.0) < 2.0, "{} {}", steps(0.0), steps(50.0));
    }

    #[test]
    fn a_stretched_sound_lasts_longer_or_shorter_and_is_read_at_the_same_speed() {
        let data = numbers(1000);
        let track = Track::new(&layer(Loop::default(), Loop::default()), None, &data, false);
        for (pace, lasts) in [(0.5, 2000), (2.0, 500)] {
            let mut player = Player::new(track, 0.0, 48_000.0);
            let cycles = Cycles { length: 20.0, crossfade: 0.0 };
            let out = play(&mut player, &data, 1.0, pace, Some(cycles), lasts);
            assert!(player.is_over());
            assert_eq!(out[..20], (0..20).map(|i| i as f32).collect::<Vec<_>>());
            assert_eq!(out[20], 20.0 * pace as f32, "the second cycle starts where the sound has got to");
            assert_eq!(out[21], out[20] + 1.0);
        }
    }

    #[test]
    fn stretching_by_nothing_changes_nothing() {
        let data = numbers(1000);
        let track = Track::new(&layer(Loop::ping_pong(300, 420), Loop::default()), None, &data, false);
        let cycles = Cycles { length: 17.0, crossfade: 0.5 };
        let plain = play(&mut Player::new(track, 0.1, 1000.0), &data, 0.7, 0.7, None, 2000);
        let same = play(&mut Player::new(track, 0.1, 1000.0), &data, 0.7, 0.7, Some(cycles), 2000);
        assert!(plain.iter().zip(&same).all(|(a, b)| (a - b).abs() < 1e-3));
    }
}
