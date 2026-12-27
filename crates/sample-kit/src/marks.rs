//! What a sample carries besides its sound: loops, named markers (slice points) and the note it
//! was recorded at. Positions follow the edits made to the sound.

use std::ops::Range;

/// How a loop runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LoopKind {
    #[default]
    Forward,
    /// Forward and back again.
    PingPong,
    Backward,
}

/// A loop over the frames `start..end` (`end` is the first frame after it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loop {
    pub start: usize,
    pub end: usize,
    pub kind: LoopKind,
}

/// A named place, usually the start of a slice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    pub frame: usize,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Marks {
    pub loops: Vec<Loop>,
    pub markers: Vec<Marker>,
    /// The MIDI note at which the sample plays at its own speed; the fraction is in semitones.
    pub root: f64,
}

impl Default for Marks {
    fn default() -> Self {
        Self { loops: Vec::new(), markers: Vec::new(), root: 60.0 }
    }
}

impl Marks {
    /// Follows an edit that put `inserted` frames in the place of `removed` frames at `at`: marks in
    /// what was removed go, the ones after it move. A loop loses the removed part.
    pub fn splice(&mut self, at: usize, removed: usize, inserted: usize) {
        let gone = at + removed;
        self.markers.retain_mut(|m| {
            if m.frame >= gone {
                m.frame = m.frame - removed + inserted;
                return true;
            }
            m.frame < at
        });
        self.loops.retain_mut(|l| {
            let inside = removed > 0 && l.start >= at && l.end <= gone;
            l.start = match l.start {
                s if s >= gone => s - removed + inserted,
                s if s >= at => at + inserted,
                s => s,
            };
            l.end = match l.end {
                e if e > gone => e - removed + inserted,
                e => e.min(at),
            };
            !inside && l.end > l.start
        });
    }

    /// Follows an edit that stretched or squeezed the frames `range` to `frames` frames.
    pub fn rescale(&mut self, range: Range<usize>, frames: usize) {
        let old = range.end.saturating_sub(range.start);
        let moved = |p: usize| {
            if p <= range.start {
                p
            } else if p >= range.end {
                p - old + frames
            } else {
                range.start + ((p - range.start) as f64 * frames as f64 / old as f64).round() as usize
            }
        };
        for m in &mut self.markers {
            m.frame = moved(m.frame);
        }
        for l in &mut self.loops {
            (l.start, l.end) = (moved(l.start), moved(l.end));
        }
        self.loops.retain(|l| l.end > l.start);
    }

    /// Follows the reversal of the frames `range`. Loops that reach out of it stay where they are.
    pub fn reverse(&mut self, range: Range<usize>) {
        for m in &mut self.markers {
            if m.frame >= range.start && m.frame <= range.end {
                m.frame = range.start + range.end - m.frame;
            }
        }
        for l in &mut self.loops {
            if l.start >= range.start && l.end <= range.end {
                (l.start, l.end) = (range.start + range.end - l.end, range.start + range.end - l.start);
            }
        }
        self.markers.sort_by_key(|m| m.frame);
    }

    /// The marks of the piece `range` cut out as a sample of its own; loops only if they fit in it.
    pub fn within(&self, range: Range<usize>) -> Marks {
        let inside = |p: usize| p >= range.start && p < range.end;
        Marks {
            markers: self
                .markers
                .iter()
                .filter(|m| inside(m.frame))
                .map(|m| Marker { frame: m.frame - range.start, name: m.name.clone() })
                .collect(),
            loops: self
                .loops
                .iter()
                .filter(|l| l.start >= range.start && l.end <= range.end)
                .map(|l| Loop { start: l.start - range.start, end: l.end - range.start, kind: l.kind })
                .collect(),
            root: self.root,
        }
    }

    /// Adds the marks of a piece that was put in at `at`. Its loops only count when there were none.
    pub fn add(&mut self, at: usize, piece: &Marks) {
        self.markers.extend(piece.markers.iter().map(|m| Marker { frame: m.frame + at, name: m.name.clone() }));
        self.markers.sort_by_key(|m| m.frame);
        if self.loops.is_empty() {
            self.loops.extend(piece.loops.iter().map(|l| Loop { start: l.start + at, end: l.end + at, kind: l.kind }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marks(markers: &[usize], start: usize, end: usize) -> Marks {
        Marks {
            markers: markers.iter().map(|&frame| Marker { frame, name: format!("at {frame}") }).collect(),
            loops: vec![Loop { start, end, kind: LoopKind::Forward }],
            ..Marks::default()
        }
    }

    fn places(m: &Marks) -> (Vec<usize>, Vec<(usize, usize)>) {
        (m.markers.iter().map(|m| m.frame).collect(), m.loops.iter().map(|l| (l.start, l.end)).collect())
    }

    #[test]
    fn marks_follow_what_is_removed_and_inserted_before_them() {
        let mut m = marks(&[0, 100, 200, 300], 150, 250);
        m.splice(100, 50, 0);
        assert_eq!(places(&m), (vec![0, 150, 250], vec![(100, 200)]));
        assert_eq!(m.markers[1].name, "at 200");
        // Put in right where a mark is: the mark moves with its frame, a loop that ends there does not grow.
        m.splice(200, 0, 10);
        assert_eq!(places(&m), (vec![0, 150, 260], vec![(100, 200)]));
        m.splice(150, 0, 10);
        assert_eq!(places(&m), (vec![0, 160, 270], vec![(100, 210)]));
    }

    #[test]
    fn a_loop_loses_the_part_that_is_cut_and_goes_with_all_of_it() {
        let cut = |at, removed| {
            let mut m = marks(&[], 100, 200);
            m.splice(at, removed, 0);
            places(&m).1
        };
        assert_eq!(cut(50, 100), [(50, 100)]);
        assert_eq!(cut(150, 100), [(100, 150)]);
        assert_eq!(cut(120, 10), [(100, 190)]);
        assert_eq!(cut(200, 10), [(100, 200)]);
        assert_eq!(cut(100, 100), []);
        assert_eq!(cut(0, 300), []);
    }

    #[test]
    fn stretching_moves_the_marks_inside_in_proportion_and_the_ones_after_by_the_difference() {
        let mut m = marks(&[0, 100, 150, 200, 300], 100, 200);
        m.rescale(100..200, 300);
        assert_eq!(places(&m), (vec![0, 100, 250, 400, 500], vec![(100, 400)]));
        m.rescale(100..400, 0);
        assert_eq!(places(&m), (vec![0, 100, 100, 100, 200], vec![]));
    }

    #[test]
    fn reversing_twice_puts_every_mark_back() {
        let before = marks(&[0, 100, 150, 700], 120, 180);
        let mut m = before.clone();
        m.reverse(50..200);
        assert_eq!(places(&m), (vec![0, 100, 150, 700], vec![(70, 130)]));
        assert_eq!(m.markers[1].name, "at 150");
        m.reverse(50..200);
        assert_eq!(m, before);
    }

    #[test]
    fn a_piece_takes_its_marks_along_and_brings_them_back() {
        let m = marks(&[0, 100, 199, 200], 120, 180);
        let piece = m.within(100..200);
        assert_eq!(places(&piece), (vec![0, 99], vec![(20, 80)]));
        let mut other = marks(&[5], 1, 2);
        other.add(10, &piece);
        assert_eq!(places(&other), (vec![5, 10, 109], vec![(1, 2)]));
        let mut bare = Marks::default();
        bare.add(10, &piece);
        assert_eq!(places(&bare).1, [(30, 90)]);
    }
}
