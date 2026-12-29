//! Changing the arrangement: lanes and clips. Every function does all of its work or refuses and changes nothing.

use crate::error::{finite, not_negative};
use crate::{value_at, AudioClip, Clip, ClipContent, ClipId, Edit, EditError, EnvTarget, Lane, LaneId, MachineKind};
use crate::{ParamTarget, Pattern, PatternId, SampleId, Song, MASTER_TEMPO};
use std::sync::Arc;

/// Clips shorter than this many beats are taken for a slip of the hand or a rounding error.
const SHORTEST: f64 = 1e-6;

impl Clip {
    pub fn end(&self) -> f64 {
        self.start + self.length
    }

    /// The beat of its end belongs to what follows.
    pub fn covers(&self, beat: f64) -> bool {
        self.start <= beat && beat < self.end()
    }
}

impl Song {
    pub fn add_lane(&mut self, name: &str) -> LaneId {
        let id = LaneId(self.fresh_id());
        let name = if name.is_empty() { format!("Lane {}", self.lanes.len() + 1) } else { name.to_owned() };
        let (clips, envelopes) = (Vec::new(), Vec::new());
        self.lanes.push(Arc::new(Lane { id, name, muted: false, solo: false, tape: None, clips, envelopes }));
        id
    }

    fn lane_index(&self, id: LaneId) -> Edit<usize> {
        self.lanes.iter().position(|lane| lane.id == id).ok_or(EditError::NoLane(id))
    }

    /// With its clips and envelopes. Its tape machine stays, with whatever hangs on it.
    pub fn remove_lane(&mut self, id: LaneId) -> Edit {
        let index = self.lane_index(id)?;
        self.lanes.remove(index);
        Ok(())
    }

    /// `index` is where the lane is afterwards.
    pub fn move_lane(&mut self, id: LaneId, index: usize) -> Edit {
        let from = self.lane_index(id)?;
        if index >= self.lanes.len() {
            return Err(EditError::BadValue(format!("there are {} lanes; none can be at {index}", self.lanes.len())));
        }
        let lane = self.lanes.remove(from);
        self.lanes.insert(index, lane);
        Ok(())
    }

    pub fn rename_lane(&mut self, id: LaneId, name: &str) -> Edit {
        self.lane_mut(id).ok_or(EditError::NoLane(id))?.name = name.to_owned();
        Ok(())
    }

    pub fn clip(&self, id: ClipId) -> Option<(LaneId, &Clip)> {
        self.lanes.iter().find_map(|lane| lane.clips.iter().find(|clip| clip.id == id).map(|clip| (lane.id, clip)))
    }

    /// For muting it and for gain, fades and the like. Its time is changed through the functions here.
    pub fn clip_mut(&mut self, id: ClipId) -> Option<&mut Clip> {
        let lane = self.lanes.iter_mut().find(|lane| lane.clips.iter().any(|clip| clip.id == id))?;
        Arc::make_mut(lane).clips.iter_mut().find(|clip| clip.id == id)
    }

    fn check_clip(&self, id: ClipId) -> Edit<(LaneId, &Clip)> {
        self.clip(id).ok_or(EditError::NoClip(id))
    }

    /// Adds a clip. A lane that gets its first audio clip also gets a tape machine, cabled to the master.
    pub fn add_clip(&mut self, lane: LaneId, start: f64, length: f64, content: ClipContent) -> Edit<ClipId> {
        self.check_clip_values(start, length, &content)?;
        let is_audio = matches!(content, ClipContent::Audio(_));
        self.lane_index(lane)?;
        if is_audio {
            self.tape_for(lane)?;
        }
        let id = ClipId(self.fresh_id());
        let lane = self.lane_mut(lane).ok_or(EditError::NoLane(lane))?;
        lane.clips.push(Clip { id, start, length, muted: false, content });
        Ok(id)
    }

    fn check_clip_values(&self, start: f64, length: f64, content: &ClipContent) -> Edit {
        not_negative(start, "the start of a clip")?;
        if finite(length, "the length of a clip")? < SHORTEST {
            return Err(EditError::BadValue(format!("a clip cannot be {length} beats long")));
        }
        match content {
            ClipContent::Pattern { pattern, first_row } => {
                let pattern = self.pattern(*pattern).ok_or(EditError::NoPattern(*pattern))?;
                if *first_row >= pattern.rows {
                    return Err(EditError::NoRow { row: *first_row, rows: pattern.rows });
                }
            }
            ClipContent::Audio(audio) => {
                self.sample(audio.sample).ok_or(EditError::NoSample(audio.sample))?;
                not_negative(audio.offset, "the offset of a clip")?;
                not_negative(audio.fade_in, "a fade")?;
                not_negative(audio.fade_out, "a fade")?;
                finite(audio.gain.into(), "the gain")?;
                finite(audio.pitch.into(), "the pitch")?;
            }
        }
        Ok(())
    }

    /// A clip that plays a whole pattern once.
    pub fn add_pattern_clip(&mut self, lane: LaneId, pattern: PatternId, start: f64) -> Edit<ClipId> {
        let length = self.pattern_beats(self.pattern(pattern).ok_or(EditError::NoPattern(pattern))?);
        self.add_clip(lane, start, length, ClipContent::Pattern { pattern, first_row: 0 })
    }

    /// A clip that plays a whole sample once, as long as it takes at the tempo there.
    pub fn add_audio_clip(&mut self, lane: LaneId, sample: SampleId, start: f64) -> Edit<ClipId> {
        let sound = self.sample(sample).ok_or(EditError::NoSample(sample))?;
        if sound.frames == 0 || sound.rate == 0 {
            return Err(EditError::BadValue(format!("sample \"{}\" is empty", sound.name)));
        }
        let seconds = sound.frames as f64 / f64::from(sound.rate);
        let length = self.beats_for(not_negative(start, "the start of a clip")?, seconds);
        self.add_clip(lane, start, length, ClipContent::Audio(AudioClip::whole(sample)))
    }

    /// The tape machine of a lane. If it has none one is made, named after the lane and cabled to the master.
    pub fn tape_for(&mut self, lane: LaneId) -> Edit<crate::MachineId> {
        let index = self.lane_index(lane)?;
        if let Some(tape) = self.lanes[index].tape {
            return Ok(tape);
        }
        let name = self.free_machine_name(&format!("Tape {}", self.lanes[index].name));
        let place = self.machines.iter().map(|machine| machine.place.1).max().unwrap_or(0).saturating_add(4);
        let master = self.master();
        if master.ports.audio_in.is_empty() {
            let (machine, side) = (master.name.clone(), crate::PortSide::AudioIn);
            return Err(EditError::NoPort { machine, side, port: 0, there: Vec::new() });
        }
        let tape = self.add_machine(&name, MachineKind::Tape, (0, place))?;
        self.connect_audio(tape, self.master_id())?;
        Arc::make_mut(&mut self.lanes[index]).tape = Some(tape);
        Ok(tape)
    }

    pub fn remove_clip(&mut self, id: ClipId) -> Edit<Clip> {
        let (lane, _) = self.check_clip(id)?;
        let clips = &mut self.lane_mut(lane).ok_or(EditError::NoLane(lane))?.clips;
        let at = clips.iter().position(|clip| clip.id == id).ok_or(EditError::NoClip(id))?;
        Ok(clips.remove(at))
    }

    /// To another time, and to another lane or the same.
    pub fn move_clip(&mut self, id: ClipId, lane: LaneId, start: f64) -> Edit {
        not_negative(start, "the start of a clip")?;
        let (from, clip) = self.check_clip(id)?;
        let is_audio = matches!(clip.content, ClipContent::Audio(_));
        self.lane_index(lane)?;
        if from != lane {
            if is_audio {
                self.tape_for(lane)?;
            }
            let clip = self.remove_clip(id)?;
            self.lane_mut(lane).ok_or(EditError::NoLane(lane))?.clips.push(clip);
        }
        self.clip_mut(id).ok_or(EditError::NoClip(id))?.start = start;
        Ok(())
    }

    /// Moves the right edge.
    pub fn resize_clip(&mut self, id: ClipId, length: f64) -> Edit {
        let (_, clip) = self.check_clip(id)?;
        self.check_clip_values(clip.start, length, &clip.content)?;
        self.clip_mut(id).ok_or(EditError::NoClip(id))?.length = length;
        Ok(())
    }

    /// Moves the left edge; what plays stays where it is in time. A pattern clip can only begin on one of its rows,
    /// and an audio clip not before its sample.
    pub fn trim_clip(&mut self, id: ClipId, start: f64) -> Edit {
        let (_, clip) = self.check_clip(id)?;
        let seconds = self.seconds_between(clip.start, finite(start, "the start of a clip")?);
        let trimmed = self.with_start(clip, start, seconds)?;
        *self.clip_mut(id).ok_or(EditError::NoClip(id))? = trimmed;
        Ok(())
    }

    /// Cuts a clip in two; the answer is the second one. A pattern clip can only be cut on one of its rows.
    pub fn split_clip(&mut self, id: ClipId, at: f64) -> Edit<ClipId> {
        let (_, clip) = self.check_clip(id)?;
        self.split_clip_after(id, at, self.seconds_between(clip.start, finite(at, "the place of the cut")?))
    }

    /// As [`split_clip`](Self::split_clip), for a caller who knows better how many seconds pass from the clip's
    /// start to the cut: tempo changes inside patterns are unknown here.
    pub fn split_clip_after(&mut self, id: ClipId, at: f64, seconds: f64) -> Edit<ClipId> {
        let (lane, clip) = self.check_clip(id)?;
        if !(clip.start + SHORTEST..=clip.end() - SHORTEST).contains(&at) {
            let why = format!("beat {at} is not inside the clip, which goes from {} to {}", clip.start, clip.end());
            return Err(EditError::BadValue(why));
        }
        let mut second = self.with_start(clip, at, finite(seconds, "the time of the cut")?)?;
        second.id = ClipId(self.fresh_id());
        let id_of_second = second.id;
        if let ClipContent::Audio(audio) = &mut second.content {
            audio.fade_in = 0.0;
        }
        let clips = &mut self.lane_mut(lane).ok_or(EditError::NoLane(lane))?.clips;
        let index = clips.iter().position(|clip| clip.id == id).ok_or(EditError::NoClip(id))?;
        clips[index].length = at - clips[index].start;
        if let ClipContent::Audio(audio) = &mut clips[index].content {
            audio.fade_out = 0.0;
        }
        clips.insert(index + 1, second);
        Ok(id_of_second)
    }

    /// The same clip with its left edge elsewhere, `seconds` later in the song. What plays stays where it is.
    fn with_start(&self, clip: &Clip, start: f64, seconds: f64) -> Edit<Clip> {
        let mut new = Clip { start, length: clip.end() - start, ..clip.clone() };
        match &mut new.content {
            ClipContent::Pattern { pattern, first_row } => {
                let pattern = self.pattern(*pattern).ok_or(EditError::NoPattern(*pattern))?;
                let lpb = f64::from(self.lpb_of(pattern));
                let rows = (start - clip.start) * lpb;
                if (rows - rows.round()).abs() > 1e-6 {
                    return Err(EditError::BetweenRows { nearest: clip.start + rows.round() / lpb });
                }
                let row = i64::from(*first_row) + rows.round() as i64;
                *first_row = row.rem_euclid(i64::from(pattern.rows.max(1))) as u32;
            }
            ClipContent::Audio(audio) => {
                audio.offset += seconds * audio.speed();
                // A rounding error is not a start before the sample.
                if audio.offset < 0.0 && audio.offset > -1e-9 {
                    audio.offset = 0.0;
                }
            }
        }
        self.check_clip_values(new.start, new.length, &new.content)?;
        Ok(new)
    }

    /// A copy right behind the clip.
    pub fn duplicate_clip(&mut self, id: ClipId) -> Edit<ClipId> {
        let (lane, clip) = self.check_clip(id)?;
        let end = clip.end();
        self.copy_clip(id, lane, end)
    }

    pub fn copy_clip(&mut self, id: ClipId, lane: LaneId, start: f64) -> Edit<ClipId> {
        let (_, clip) = self.check_clip(id)?;
        let (length, muted, content) = (clip.length, clip.muted, clip.content.clone());
        let copy = self.add_clip(lane, start, length, content)?;
        self.clip_mut(copy).ok_or(EditError::NoClip(copy))?.muted = muted;
        Ok(copy)
    }

    /// Whether anything in this lane is heard: it is not muted, and no other lane is solo while it is not.
    pub fn lane_sounds(&self, lane: &Lane) -> bool {
        !lane.muted && (lane.solo || !self.lanes.iter().any(|lane| lane.solo))
    }

    /// The clips that are heard at a beat, with their lanes, from the first lane to the last.
    pub fn clips_at(&self, beat: f64) -> Vec<(LaneId, &Clip)> {
        let lanes = self.lanes.iter().filter(|lane| self.lane_sounds(lane));
        let clips = lanes.flat_map(|lane| lane.clips.iter().map(|clip| (lane.id, clip)));
        clips.filter(|(_, clip)| !clip.muted && clip.covers(beat)).collect()
    }

    /// The end of the last clip, in beats; 0 without clips.
    pub fn length(&self) -> f64 {
        self.lanes.iter().flat_map(|lane| &lane.clips).map(Clip::end).fold(0.0, f64::max)
    }

    pub fn pattern_beats(&self, pattern: &Pattern) -> f64 {
        f64::from(pattern.rows) / f64::from(self.lpb_of(pattern))
    }

    /// Beats per minute at a place of the song: the master's tempo, or what an envelope over it says. Tempo commands
    /// and columns inside patterns are not looked at.
    pub fn tempo_at(&self, beat: f64) -> f64 {
        let target = ParamTarget { machine: self.master_id(), param: MASTER_TEMPO };
        let mut envelopes = self.lanes.iter().filter(|lane| !lane.muted).flat_map(|lane| &lane.envelopes);
        let envelope = envelopes.find(|envelope| envelope.target == EnvTarget::Param(target) && !envelope.points.is_empty());
        let value = envelope.and_then(|envelope| value_at(&envelope.points, beat));
        let plain = value.and_then(|value| self.target(target).ok().map(|param| param.plain(value.into())));
        plain.unwrap_or_else(|| self.tempo()).max(1.0)
    }

    /// Beats per minute where a pattern plays for the first time; those of the master if it plays nowhere.
    pub fn tempo_of(&self, pattern: PatternId) -> f64 {
        let is = |clip: &&Clip| matches!(clip.content, ClipContent::Pattern { pattern: own, .. } if own == pattern);
        let clips = self.lanes.iter().filter(|lane| !lane.muted).flat_map(|lane| &lane.clips).filter(|clip| !clip.muted).filter(is);
        let first = clips.map(|clip| clip.start).min_by(f64::total_cmp);
        first.map_or(self.tempo().max(1.0), |beat| self.tempo_at(beat))
    }

    /// How long it is from one beat to another at the tempo of [`tempo_at`](Self::tempo_at); negative backwards.
    pub fn seconds_between(&self, from: f64, to: f64) -> f64 {
        if to < from {
            return -self.seconds_between(to, from);
        }
        let mut seconds = 0.0;
        self.walk(from, |start, beats, tempo| {
            let beats = beats.min(to - start);
            seconds += beats * 60.0 / tempo;
            start + beats >= to
        });
        seconds
    }

    /// Beats that pass in some seconds from a beat on.
    fn beats_for(&self, from: f64, seconds: f64) -> f64 {
        let (mut left, mut beats) = (seconds, 0.0);
        self.walk(from, |_, step, tempo| {
            let step = step.min(left * tempo / 60.0);
            beats += step;
            left -= step * 60.0 / tempo;
            left <= 1e-12
        });
        beats
    }

    /// Goes through the song in pieces of steady tempo, as (start, beats, tempo), until `done` says so.
    fn walk(&self, from: f64, mut done: impl FnMut(f64, f64, f64) -> bool) {
        let target = EnvTarget::Param(ParamTarget { machine: self.master_id(), param: MASTER_TEMPO });
        let moving = self.lanes.iter().flat_map(|lane| &lane.envelopes).filter(|envelope| envelope.target == target);
        let end = moving.flat_map(|envelope| &envelope.points).map(|point| point.at).fold(0.0, f64::max);
        let mut at = from;
        while at < end {
            // Fine enough for a curve: a 32nd of a beat, at the tempo in its middle.
            let step = (1.0f64 / 32.0).min(end - at);
            if done(at, step, self.tempo_at(at + step / 2.0)) || at + step <= at {
                return;
            }
            at += step;
        }
        done(at, f64::INFINITY, self.tempo_at(at));
    }
}

impl AudioClip {
    /// The sample from its beginning, as it is.
    pub fn whole(sample: SampleId) -> Self {
        Self { sample, offset: 0.0, gain: 1.0, fade_in: 0.0, fade_out: 0.0, pitch: 0.0, reverse: false }
    }

    /// Seconds of the sample that pass in a second.
    pub fn speed(&self) -> f64 {
        2f64.powf(f64::from(self.pitch) / 12.0)
    }
}
