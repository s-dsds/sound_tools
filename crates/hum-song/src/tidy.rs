//! Places for the boxes of the machine view, found from the cables alone: sound flows from left to right, the master is
//! at the right edge, knobs stand above, and what has no cables lies in a row below.
//!
//! The same machines and cables always get the same places. [`rows`](crate::tidy_rows) finds the order in a column.

use crate::tidy_rows::{Columns, Line, ROW};
use crate::{Cable, CableKind, MachineId, MachineKind, Song};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Cells of a box, and what the layout leaves around it.
pub const BOX: (i32, i32) = (18, 4);
/// From one column to the next: room for an arrow and the level beside it.
const COLUMN: i32 = BOX.0 + 10;
/// From the boxes that sound passes to the knobs above them and to the lone ones below.
const APART: i32 = ROW + 1;
/// Columns that a window of the usual size shows.
const SHOWN: i32 = 5;

impl Song {
    /// Puts every box where the layout wants it. From now on the places are the layout's own, until somebody moves one.
    pub fn tidy_up(&mut self) {
        self.tidy = true;
        for (id, place) in places(self) {
            // What stays where it was goes on being shared with the song before.
            if self.machine(id).is_some_and(|machine| machine.place != place) {
                self.machine_mut(id).into_iter().for_each(|machine| machine.place = place);
            }
        }
    }

    /// Lays the song out anew if its places are the layout's own and it has other machines or cables than `before`.
    pub fn stay_tidy(&mut self, before: &Song) {
        if self.tidy && !self.is_wired_like(before) {
            self.tidy_up();
        }
    }

    /// The same machines with cables between the same boxes, whatever is set on them.
    fn is_wired_like(&self, other: &Song) -> bool {
        let same = |a: &Cable, b: &Cable| {
            (a.from, a.to) == (b.from, b.to) && std::mem::discriminant(&a.kind) == std::mem::discriminant(&b.kind)
        };
        self.machines.len() == other.machines.len()
            && self.cables.len() == other.cables.len()
            && self.machines.iter().zip(&other.machines).all(|(a, b)| Arc::ptr_eq(a, b) || a.id == b.id)
            && self.cables.iter().zip(&other.cables).all(|(a, b)| same(a, b))
    }
}

/// Where the layout puts each machine, sorted by id. The master is always at (0, 0) and nothing is right of it.
pub fn places(song: &Song) -> Vec<(MachineId, (i32, i32))> {
    let mut ids: Vec<MachineId> = song.machines.iter().map(|machine| machine.id).collect();
    ids.sort_unstable();
    let index: HashMap<MachineId, usize> = ids.iter().copied().zip(0..).collect();
    let master = index[&song.master_id()];
    let lines = lines(song, &index);
    let is_knobs = |at: usize| song.machine(ids[at]).is_some_and(|machine| machine.kind == MachineKind::Macro);
    let joined: HashSet<usize> = lines.iter().flat_map(|line| [line.from, line.to]).collect();
    let (knobs, others): (Vec<usize>, Vec<usize>) = (0..ids.len()).filter(|at| *at == master || joined.contains(at)).partition(|&at| is_knobs(at));
    let lone = (0..ids.len()).filter(|at| *at != master && !joined.contains(at));

    let ranks = ranks(ids.len(), &lines, master);
    let mut columns = Columns::new(ids.len(), lines);
    for at in others {
        columns.add(at, -COLUMN * ranks[at]);
    }
    columns.arrange();
    let (top, bottom) = columns.span();
    let deepest = columns.placed().map(|at| ranks[at]).max().unwrap_or(0);
    // Above a column that they reach into or left of it, or between two, where fewer boxes are in the way of the cables.
    let spots: Vec<i32> = (0..=deepest.max(SHOWN - 1) * 2).map(|half| -COLUMN / 2 * half).collect();
    columns.put_above(&knobs, &spots, BOX.0 + 2, top - APART);
    for (nth, at) in lone.enumerate() {
        columns.put(at, (-COLUMN * (nth % SHOWN as usize) as i32, bottom + APART + ROW * (nth / SHOWN as usize) as i32));
    }
    let zero = columns.place(master);
    ids.into_iter().zip(0..).map(|(id, at)| (id, columns.place(at))).map(|(id, (x, y))| (id, (x - zero.0, y - zero.1))).collect()
}

/// Each pair of machines that a cable joins, once for sound, once for notes and once for knobs.
fn lines(song: &Song, index: &HashMap<MachineId, usize>) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for cable in &song.cables {
        let (Some(&from), Some(&to)) = (index.get(&cable.from), index.get(&cable.to)) else { continue };
        let (weight, flows) = match cable.kind {
            CableKind::Audio { .. } => (1.0, true),
            CableKind::Notes { .. } => (0.6, true),
            CableKind::Control { .. } => (0.3, false),
        };
        let line = Line { from, to, weight, flows };
        if from != to && !lines.contains(&line) {
            lines.push(line);
        }
    }
    // In what order the cables were made says nothing.
    lines.sort_by(|a, b| (a.from, a.to).cmp(&(b.from, b.to)).then(b.weight.total_cmp(&a.weight)));
    lines
}

/// How many cables of sound and notes lie between each machine and the master, on the longest way. What does not lead to
/// the master counts from the end of its own way, which is left of the master too.
fn ranks(count: usize, lines: &[Line], master: usize) -> Vec<i32> {
    let mut ways = vec![Vec::new(); count];
    lines.iter().filter(|line| line.flows && line.from != master).for_each(|line| ways[line.from].push(line.to));
    let mut ranks = vec![0; count];
    let mut known = vec![false; count];
    known[master] = true;
    for start in 0..count {
        // A walk with a list of its own, so that a long chain needs no deep stack: machine, and which way comes next.
        let mut walk = if known[start] { Vec::new() } else { vec![(start, 0)] };
        while let Some((at, way)) = walk.pop() {
            match ways[at].get(way) {
                Some(&next) => {
                    walk.push((at, way + 1));
                    // One that the walk is in the middle of closes a circle, which counts as cut there.
                    if !known[next] && !walk.iter().any(|&(before, _)| before == next) {
                        walk.push((next, 0));
                    }
                }
                None => {
                    ranks[at] = ways[at].iter().filter(|&&next| known[next]).map(|&next| ranks[next] + 1).max().unwrap_or(1);
                    known[at] = true;
                }
            }
        }
    }
    ranks
}
