//! Changing patterns within the song, envelopes, samples and markers. Every function does all of its work or refuses
//! and changes nothing.

use crate::error::not_negative;
use crate::pattern_edit::check_rows;
use crate::room::{self, check_pattern};
use crate::{add_point, move_point, remove_point, simplify, CableKind, ClipContent, ColumnSpec, Curve, Edit, EditError};
use crate::{EnvTarget, Envelope, EnvelopeId, LaneId, Marker, ParamTarget, Pattern, PatternId, Point, Sample, SampleId};
use crate::{Song, TrackSpec};
use std::sync::Arc;

/// Patterns.
impl Song {
    /// An empty pattern with the song's rows in a beat.
    pub fn add_pattern(&mut self, name: &str, rows: u32, tracks: &[TrackSpec]) -> Edit<PatternId> {
        check_rows(rows)?;
        tracks.iter().try_for_each(|track| self.check_track(track))?;
        let columns = tracks.iter().map(|track| track.columns.len()).sum();
        check_pattern(self, None, name, rows, columns).map_err(EditError::BadValue)?;
        let tracks = tracks.iter().map(|track| track.build(rows)).collect::<Edit<_>>()?;
        let name = if name.is_empty() { format!("Pattern {:02X}", self.patterns.len()) } else { name.to_owned() };
        let id = PatternId(self.fresh_id());
        self.patterns.push(Arc::new(Pattern { id, name, rows, lpb: 0, tracks, curves: Vec::new() }));
        Ok(id)
    }

    fn check_track(&self, track: &TrackSpec) -> Edit {
        track.columns.iter().filter_map(ColumnSpec::target).try_for_each(|target| self.target(target).map(|_| ()))
    }

    /// Changes the cells, columns and curves of a pattern, all or nothing: after an error it is as it was, and still
    /// shared with older copies of the song. Columns for parameters are added with [`add_track`](Self::add_track)
    /// and [`add_column`](Self::add_column), which know what parameters there are.
    pub fn edit_pattern<T>(&mut self, id: PatternId, edit: impl FnOnce(&mut Pattern) -> Edit<T>) -> Edit<T> {
        let index = self.patterns.iter().position(|pattern| pattern.id == id).ok_or(EditError::NoPattern(id))?;
        let mut pattern = Pattern::clone(&self.patterns[index]);
        let answer = edit(&mut pattern)?;
        check_rows(pattern.rows)?;
        let mut columns = pattern.tracks.iter().flat_map(|track| &track.columns);
        if pattern.id != id || columns.any(|column| column.len() != pattern.rows as usize) {
            return Err(EditError::BadValue("a pattern keeps its id and one cell for each row in every column".to_owned()));
        }
        check_pattern(self, Some(index), &pattern.name, pattern.rows, room::columns(&pattern)).map_err(EditError::BadValue)?;
        self.patterns[index] = Arc::new(pattern);
        Ok(answer)
    }

    /// Puts it right behind the pattern it was made from.
    pub fn copy_pattern(&mut self, id: PatternId) -> Edit<PatternId> {
        let index = self.patterns.iter().position(|pattern| pattern.id == id).ok_or(EditError::NoPattern(id))?;
        let old = &self.patterns[index];
        check_pattern(self, None, &old.name, old.rows, room::columns(old)).map_err(EditError::BadValue)?;
        let mut copy = Pattern::clone(old);
        copy.id = PatternId(self.fresh_id());
        copy.name = crate::edit_machines::free_name(&copy.name, |name| self.patterns.iter().any(|other| other.name == name));
        let new = copy.id;
        self.patterns.insert(index + 1, Arc::new(copy));
        Ok(new)
    }

    pub fn rename_pattern(&mut self, id: PatternId, name: &str) -> Edit {
        self.pattern_mut(id).ok_or(EditError::NoPattern(id))?.name = name.to_owned();
        Ok(())
    }

    /// With the clips that play it.
    pub fn remove_pattern(&mut self, id: PatternId) -> Edit {
        let index = self.patterns.iter().position(|pattern| pattern.id == id).ok_or(EditError::NoPattern(id))?;
        self.patterns.remove(index);
        self.drop_clips(|content| matches!(content, ClipContent::Pattern { pattern, .. } if *pattern == id));
        Ok(())
    }

    fn drop_clips(&mut self, gone: impl Fn(&ClipContent) -> bool) {
        for lane in self.lanes.iter_mut().filter(|lane| lane.clips.iter().any(|clip| gone(&clip.content))) {
            Arc::make_mut(lane).clips.retain(|clip| !gone(&clip.content));
        }
    }

    /// `index` is where the track is afterwards; one beyond the last adds it at the end.
    pub fn add_track(&mut self, pattern: PatternId, index: usize, track: &TrackSpec) -> Edit {
        self.check_track(track)?;
        self.edit_pattern(pattern, |pattern| {
            if index > pattern.tracks.len() {
                return Err(EditError::NoTrack(index));
            }
            pattern.tracks.insert(index, track.build(pattern.rows)?);
            Ok(())
        })
    }

    /// As [`add_track`](Self::add_track), for a column of a track.
    pub fn add_column(&mut self, pattern: PatternId, track: usize, index: usize, column: ColumnSpec) -> Edit {
        column.target().map_or(Ok(()), |target| self.target(target).map(|_| ()))?;
        self.edit_pattern(pattern, |pattern| {
            let new = column.build(pattern.rows)?;
            let columns = &mut pattern.tracks.get_mut(track).ok_or(EditError::NoTrack(track))?.columns;
            if index > columns.len() {
                return Err(EditError::NoColumn { track, column: index });
            }
            columns.insert(index, new);
            Ok(())
        })
    }

    /// An empty curve over a pattern; the answer is its index. Its points are changed with the functions for points,
    /// inside [`edit_pattern`](Self::edit_pattern).
    pub fn add_curve(&mut self, pattern: PatternId, target: ParamTarget) -> Edit<usize> {
        self.target(target)?;
        self.edit_pattern(pattern, |pattern| {
            pattern.curves.push(Curve { target, points: Vec::new() });
            Ok(pattern.curves.len() - 1)
        })
    }
}

/// Envelopes of the arrangement.
impl Song {
    pub fn add_envelope(&mut self, lane: LaneId, target: EnvTarget) -> Edit<EnvelopeId> {
        match target {
            EnvTarget::Param(target) => _ = self.target(target)?,
            EnvTarget::CableGain(id) => match self.cable(id).ok_or(EditError::NoCable(id))?.kind {
                CableKind::Audio { .. } => {}
                _ => return Err(EditError::WrongCable { cable: id, wanted: "audio" }),
            },
        }
        self.lane(lane).ok_or(EditError::NoLane(lane))?;
        let id = EnvelopeId(self.fresh_id());
        let lane = self.lane_mut(lane).ok_or(EditError::NoLane(lane))?;
        lane.envelopes.push(Envelope { id, target, points: Vec::new(), shown: true });
        Ok(id)
    }

    pub fn envelope(&self, id: EnvelopeId) -> Option<(LaneId, &Envelope)> {
        let envelopes = self.lanes.iter().flat_map(|lane| lane.envelopes.iter().map(|envelope| (lane.id, envelope)));
        envelopes.into_iter().find(|(_, envelope)| envelope.id == id)
    }

    pub fn remove_envelope(&mut self, id: EnvelopeId) -> Edit<Envelope> {
        let lane = self.envelope(id).ok_or(EditError::NoEnvelope(id))?.0;
        let envelopes = &mut self.lane_mut(lane).ok_or(EditError::NoLane(lane))?.envelopes;
        let index = envelopes.iter().position(|envelope| envelope.id == id).ok_or(EditError::NoEnvelope(id))?;
        Ok(envelopes.remove(index))
    }

    /// All or nothing, as [`edit_pattern`](Self::edit_pattern).
    fn edit_points<T>(&mut self, id: EnvelopeId, edit: impl FnOnce(&mut Vec<Point>) -> Edit<T>) -> Edit<T> {
        let (lane, envelope) = self.envelope(id).ok_or(EditError::NoEnvelope(id))?;
        let mut points = envelope.points.clone();
        let answer = edit(&mut points)?;
        let lane = self.lane_mut(lane).ok_or(EditError::NoLane(lane))?;
        lane.envelopes.iter_mut().filter(|envelope| envelope.id == id).for_each(|e| e.points = std::mem::take(&mut points));
        Ok(answer)
    }

    /// Answers the index of the new point.
    pub fn add_envelope_point(&mut self, id: EnvelopeId, point: Point) -> Edit<usize> {
        self.edit_points(id, |points| add_point(points, point))
    }

    /// The point may pass others; the answer is its index afterwards.
    pub fn move_envelope_point(&mut self, id: EnvelopeId, index: usize, to: Point) -> Edit<usize> {
        self.edit_points(id, |points| move_point(points, index, to))
    }

    pub fn remove_envelope_point(&mut self, id: EnvelopeId, index: usize) -> Edit<Point> {
        self.edit_points(id, |points| remove_point(points, index))
    }

    /// Leaves out points that change the curve by no more than `tolerance`.
    pub fn simplify_envelope(&mut self, id: EnvelopeId, tolerance: f32) -> Edit {
        self.edit_points(id, |points| {
            simplify(points, tolerance);
            Ok(())
        })
    }
}

/// Samples of the pool.
impl Song {
    /// `file` is absolute or relative to the song's folder. The sample plays at its own speed on C-5.
    pub fn add_sample(&mut self, name: &str, file: &str, frames: u64, rate: u32, channels: u8) -> Edit<SampleId> {
        if file.is_empty() {
            return Err(EditError::BadValue("a sample needs a file".to_owned()));
        }
        if rate == 0 || channels == 0 {
            return Err(EditError::BadValue(format!("a sample at {rate} Hz with {channels} channels cannot play")));
        }
        let name = match name {
            "" => std::path::Path::new(file).file_stem().map_or(file.to_owned(), |stem| stem.to_string_lossy().into_owned()),
            name => name.to_owned(),
        };
        let id = SampleId(self.fresh_id());
        let (file, slices) = (file.to_owned(), Vec::new());
        let sample = Sample { id, name, file, frames, rate, channels, root: 60, cents: 0.0, looping: None, slices };
        self.samples.push(Arc::new(sample));
        Ok(id)
    }

    pub fn rename_sample(&mut self, id: SampleId, name: &str) -> Edit {
        self.sample_mut(id).ok_or(EditError::NoSample(id))?.name = name.to_owned();
        Ok(())
    }

    /// How many clips play it.
    pub fn sample_uses(&self, id: SampleId) -> usize {
        let clips = self.lanes.iter().flat_map(|lane| &lane.clips);
        clips.filter(|clip| matches!(&clip.content, ClipContent::Audio(audio) if audio.sample == id)).count()
    }

    /// Refuses while clips play it, unless they are to go as well. The file itself stays where it is.
    pub fn remove_sample(&mut self, id: SampleId, with_clips: bool) -> Edit {
        let index = self.samples.iter().position(|sample| sample.id == id).ok_or(EditError::NoSample(id))?;
        let clips = self.sample_uses(id);
        if clips > 0 && !with_clips {
            return Err(EditError::SampleInUse { name: self.samples[index].name.clone(), clips });
        }
        self.samples.remove(index);
        self.drop_clips(|content| matches!(content, ClipContent::Audio(audio) if audio.sample == id));
        Ok(())
    }
}

/// Markers, which are kept in the order of their time and named by their index in it.
impl Song {
    pub fn add_marker(&mut self, at: f64, name: &str) -> Edit<usize> {
        let at = not_negative(at, "the place of a marker")?;
        let index = self.markers.partition_point(|marker| marker.at <= at);
        self.markers.insert(index, Marker { at, name: name.to_owned() });
        Ok(index)
    }

    pub fn rename_marker(&mut self, index: usize, name: &str) -> Edit {
        self.markers.get_mut(index).ok_or(EditError::NoMarker(index))?.name = name.to_owned();
        Ok(())
    }

    /// Answers the marker's new index.
    pub fn move_marker(&mut self, index: usize, at: f64) -> Edit<usize> {
        let at = not_negative(at, "the place of a marker")?;
        let marker = self.remove_marker(index)?;
        self.add_marker(at, &marker.name)
    }

    pub fn remove_marker(&mut self, index: usize) -> Edit<Marker> {
        if index >= self.markers.len() {
            return Err(EditError::NoMarker(index));
        }
        Ok(self.markers.remove(index))
    }
}
