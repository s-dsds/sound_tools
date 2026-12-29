//! Notes that sound on after the clip they began in, found by playing the song without a sound: so whatever the player
//! does with clips that touch, this says the same.

use crate::chase::Silent;
use crate::plan::Plan;
use crate::strip::Origin;
use hum_song::{ClipId, Column, MachineId, PatternId, Song};
use std::collections::HashMap;
use std::sync::Arc;

/// Frames in a second for a player that only counts. Coarse, but no row is lost by it.
const RATE: f64 = 2_000.0;

/// A note that its own clip did not end. Times are beats of the song.
#[derive(Clone, Debug, PartialEq)]
pub struct Overhang {
    pub machine: MachineId,
    pub clip: ClipId,
    pub pattern: PatternId,
    /// Of the pattern: the track, the column in it, and the row.
    pub track: usize,
    pub column: usize,
    pub row: u32,
    /// As it is written, before the instrument transposes it.
    pub key: u8,
    pub began: f64,
    /// Where its clip ends.
    pub left: f64,
    /// Where the note ends.
    pub ended: f64,
    /// The pattern it went on into has no column for its machine.
    pub is_lost: bool,
}

/// All of them, in the order in which their clips end.
pub fn overhangs(song: &Song) -> Vec<Overhang> {
    // What only moves parameters takes the player long and holds no note.
    let mut bare = song.clone();
    for lane in &mut bare.lanes {
        if !lane.envelopes.is_empty() {
            Arc::make_mut(lane).envelopes.clear();
        }
    }
    let plan = Arc::new(Plan::compile(&bare, None));
    let mut ends: Vec<f64> = plan.clips.iter().map(|clip| clip.end).filter(|end| end.is_finite()).collect();
    ends.sort_by(f64::total_cmp);
    ends.dedup();
    let mut silent = Silent::new(&plan, RATE);
    silent.log.ended = Some(HashMap::new());
    let mut open: Vec<(i32, Overhang)> = Vec::new();
    let mut found = Vec::new();
    for end in ends {
        silent.go(end);
        // The frame of the end itself: what follows takes the notes over, or ends them.
        silent.go(end + 1.5 * silent.player.transport().tempo / 60.0 / RATE);
        close(&mut silent, &mut open, &mut found);
        let state = &silent.player.state;
        for strip in &state.strips {
            let Some(voice) = strip.voice.filter(|voice| voice.origin.clip != strip.run.clip) else { continue };
            if open.iter().any(|(id, _)| *id == voice.note.id) {
                continue;
            }
            let Origin { clip, pattern, track, column, row, key } = voice.origin;
            let is_lost = !plays(song, plan.patterns[strip.run.pattern].id, voice.machine);
            let began = silent.log.began.get(&voice.note.id).copied().unwrap_or(end);
            let (track, column) = (track as usize, column as usize);
            open.push((voice.note.id, Overhang { machine: voice.machine, clip, pattern, track, column, row, key, began, left: end, ended: end, is_lost }));
        }
    }
    close(&mut silent, &mut open, &mut found);
    let last = silent.player.transport().position_beats;
    found.extend(open.into_iter().map(|(_, one)| Overhang { ended: last, ..one }));
    found.sort_by(|a, b| a.left.total_cmp(&b.left).then(a.began.total_cmp(&b.began)));
    found
}

/// Those of the open ones that have ended since.
fn close(silent: &mut Silent, open: &mut Vec<(i32, Overhang)>, found: &mut Vec<Overhang>) {
    let Some(ended) = &mut silent.log.ended else { return };
    open.retain(|(id, one)| match ended.get(id) {
        Some(&beat) => {
            found.push(Overhang { ended: beat, ..one.clone() });
            false
        }
        None => true,
    });
    ended.clear();
}

/// Whether a pattern has a note column for a machine.
fn plays(song: &Song, pattern: PatternId, machine: MachineId) -> bool {
    let ours = |number: u8| song.instrument(number).is_some_and(|instrument| instrument.machine == machine);
    song.pattern(pattern).is_some_and(|pattern| {
        pattern.tracks.iter().any(|track| ours(track.instrument) && track.columns.iter().any(|column| matches!(column, Column::Notes(_))))
            || pattern.instruments().into_iter().any(ours)
    })
}
