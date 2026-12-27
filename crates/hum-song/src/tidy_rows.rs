//! In which order boxes stand in their columns, and how high.
//!
//! First the usual sweeps: each box goes to the middle of those it is joined to, and is pushed aside by its neighbours.
//! That gives a good order but knows nothing of cables that pass a column on their way to a later one. So then each
//! box is tried in other places, and goes where the lines cross less, hide less behind boxes and are shorter.

/// From one box to the next below it.
pub const ROW: i32 = 5;
/// The same in a column with much room, at first.
const WIDE: i32 = 10;
/// So many rows of boxes more than the fullest column needs may be used, up to a height that a window shows.
const SPARE: i32 = 3;
const HIGH: i32 = 9;
/// Sweeps from the master to the sources and back.
const SWEEPS: usize = 6;
/// Rounds of trying other places. Nearly always it is over after three or four.
const ROUNDS: usize = 10;
/// Pairs of lines and boxes that may be looked at in all, some tenths of a second: a very large song is laid out more
/// roughly, not slowly.
const EFFORT: usize = 10_000_000;
/// What is bad, in crossings of two sound cables: a line behind a box, and a line that climbs one row.
const HIDDEN: f32 = 4.0;
const CLIMB: f32 = 0.03;
/// What a change must gain at least, in the same coin: to move a box a little, and to give a column another order.
const SHIFT: f32 = 0.05;
const TURN: f32 = 0.4;
/// Half the size of a box with a little air around it.
const HALF: (f32, f32) = (9.0, 2.0);

/// Two boxes that are joined.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub from: usize,
    pub to: usize,
    /// How much it matters that one can follow it.
    pub weight: f32,
    /// Sound and notes go from left to right; a knob reaches anywhere.
    pub flows: bool,
}

/// The boxes by number, in columns.
pub struct Columns {
    lines: Vec<Line>,
    places: Vec<(i32, i32)>,
    placed: Vec<bool>,
    /// From the master's column to the left, the boxes of each from top to bottom.
    columns: Vec<Vec<usize>>,
    /// How high it may get.
    height: i32,
    /// Pairs looked at so far.
    looked: usize,
}

impl Columns {
    pub fn new(count: usize, lines: Vec<Line>) -> Self {
        Self { lines, places: vec![(0, 0); count], placed: vec![false; count], columns: Vec::new(), height: 0, looked: 0 }
    }

    /// A box for the column at `x`.
    pub fn add(&mut self, at: usize, x: i32) {
        (self.places[at], self.placed[at]) = ((x, 0), true);
        match self.columns.iter_mut().find(|column| self.places[column[0]].0 == x) {
            Some(column) => column.push(at),
            None => self.columns.push(vec![at]),
        }
    }

    pub fn put(&mut self, at: usize, place: (i32, i32)) {
        (self.places[at], self.placed[at]) = (place, true);
    }

    pub fn place(&self, at: usize) -> (i32, i32) {
        self.places[at]
    }

    pub fn placed(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.placed.len()).filter(|&at| self.placed[at])
    }

    /// The highest and the lowest row in use.
    pub fn span(&self) -> (i32, i32) {
        let rows = || self.placed().map(|at| self.places[at].1);
        (rows().min().unwrap_or(0), rows().max().unwrap_or(0))
    }

    /// Finds the rows of all boxes that are in a column.
    pub fn arrange(&mut self) {
        self.columns.sort_by_key(|column| -self.places[column[0]].0);
        self.height = (self.columns.iter().map(|column| column.len() as i32).max().unwrap_or(1).max(5) - 1) * ROW;
        // With room to spare, so that lines can pass between the boxes.
        self.height = self.height.max((self.height + SPARE * ROW).min(HIGH * ROW));
        self.places.iter_mut().for_each(|place| place.1 = self.height / 2);
        for sweep in 0..SWEEPS {
            for step in 0..self.columns.len() {
                // The first sweep knows only the side it comes from.
                let nth = if sweep % 2 == 0 { step } else { self.columns.len() - 1 - step };
                self.sweep(nth, sweep == 0);
            }
        }
        for _ in 0..ROUNDS {
            let mut moved = false;
            for nth in 0..self.columns.len() {
                moved |= self.improve(nth);
            }
            if !moved || self.looked > EFFORT {
                break;
            }
        }
    }

    fn sweep(&mut self, nth: usize, first: bool) {
        let mut wanted: Vec<(f32, usize)> = self.columns[nth].iter().map(|&at| (self.middle(at, first), at)).collect();
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        // A column with few boxes leaves gaps between them for lines to pass.
        let apart = (self.height / wanted.len() as i32).clamp(ROW, WIDE);
        self.settle(nth, &wanted, apart);
    }

    /// The row in the middle of what a box is joined to; its own if that is nothing.
    fn middle(&self, at: usize, only_later: bool) -> f32 {
        let (mut sum, mut all) = (0.0, 0.0);
        for line in self.lines.iter().filter(|line| line.flows) {
            let other = if line.from == at { line.to } else { line.from };
            if (line.from == at || (line.to == at && !only_later)) && self.placed[other] {
                sum += self.places[other].1 as f32 * line.weight;
                all += line.weight;
            }
        }
        if all > 0.0 { sum / all } else { self.places[at].1 as f32 }
    }

    /// Puts the boxes of a column in this order, each as near to its wanted row as the others leave it.
    fn settle(&mut self, nth: usize, wanted: &[(f32, usize)], apart: i32) {
        // Boxes that want the same room form a block, which stands where they want to be on average.
        let mut blocks: Vec<(f32, usize)> = Vec::new();
        for (k, (row, _)) in wanted.iter().enumerate() {
            let mut block = (row - (k as i32 * apart) as f32, 1);
            while let Some(&(sum, count)) = blocks.last().filter(|last| last.0 / last.1 as f32 >= block.0 / block.1 as f32) {
                block = (block.0 + sum, block.1 + count);
                blocks.pop();
            }
            blocks.push(block);
        }
        let rows = blocks.iter().flat_map(|&(sum, count)| std::iter::repeat_n((sum / count as f32).round() as i32, count));
        let slack = self.height - (wanted.len() as i32 - 1) * apart;
        for (k, (row, &(_, at))) in rows.zip(wanted).enumerate() {
            self.places[at].1 = row.clamp(0, slack.max(0)) + k as i32 * apart;
        }
        self.columns[nth] = wanted.iter().map(|&(_, at)| at).collect();
    }

    /// Tries every box of a column in other places. True if one was better.
    fn improve(&mut self, nth: usize) -> bool {
        let mut moved = false;
        let mut boxes = self.columns[nth].clone();
        boxes.sort_unstable();
        for at in boxes {
            if self.looked > EFFORT {
                break;
            }
            moved |= self.slide(nth, at);
            moved |= self.reorder(nth, at);
        }
        moved |= self.part(nth);
        moved
    }

    /// Moves one box to the best free row of its column.
    fn slide(&mut self, nth: usize, at: usize) -> bool {
        let old = self.places[at].1;
        let taken: Vec<i32> = self.columns[nth].iter().filter(|&&other| other != at).map(|&other| self.places[other].1).collect();
        let mut best = (self.cost(&[at]) - SHIFT, old);
        for row in (0..=self.height).filter(|row| taken.iter().all(|other| (row - other).abs() >= ROW)) {
            if self.looked > EFFORT {
                break;
            }
            self.places[at].1 = row;
            let cost = self.cost(&[at]);
            if cost < best.0 {
                best = (cost, row);
            }
        }
        self.places[at].1 = best.1;
        let places = &self.places;
        self.columns[nth].sort_by_key(|&at| places[at].1);
        best.1 != old
    }

    /// Takes one box out of the order of its column and puts it in elsewhere, where the others make room, or lets it change
    /// places with another.
    fn reorder(&mut self, nth: usize, at: usize) -> bool {
        let column = self.columns[nth].clone();
        let from = column.iter().position(|&other| other == at).unwrap_or(0);
        let rows: Vec<f32> = column.iter().map(|&at| self.places[at].1 as f32).collect();
        let mut tries = Vec::new();
        for to in (0..column.len()).filter(|&to| to != from) {
            let mut moved = column.clone();
            moved.remove(from);
            moved.insert(to, at);
            let mut swapped = column.clone();
            swapped.swap(from, to);
            tries.extend([moved, swapped].map(|order| rows.iter().copied().zip(order).collect()));
        }
        self.choose(nth, tries, TURN)
    }

    /// Moves the upper or the lower part of a column away from the rest, so that a line can pass between.
    fn part(&mut self, nth: usize) -> bool {
        let column = self.columns[nth].clone();
        let mut tries = Vec::new();
        for cut in 0..column.len() {
            for by in [-6, -4, -2, -1, 1, 2, 4, 6] {
                let row = |k: usize| self.places[column[k]].1 + if (by < 0 && k <= cut) || (by > 0 && k >= cut) { by } else { 0 };
                tries.push(column.iter().enumerate().map(|(k, &at)| (row(k) as f32, at)).collect());
            }
        }
        self.choose(nth, tries, SHIFT)
    }

    /// Settles a column in the best of several ways, if that is better than what it is by at least so much.
    fn choose(&mut self, nth: usize, tries: Vec<Vec<(f32, usize)>>, by: f32) -> bool {
        let old = self.columns[nth].clone();
        let mut best = (self.cost(&old) - by, old.iter().map(|&at| (at, self.places[at].1)).collect::<Vec<_>>());
        let mut moved = false;
        for wanted in tries {
            if self.looked > EFFORT {
                break;
            }
            self.settle(nth, &wanted, ROW);
            let cost = self.cost(&old);
            if cost < best.0 {
                best = (cost, wanted.iter().map(|&(_, at)| (at, self.places[at].1)).collect());
                moved = true;
            }
        }
        best.1.iter().for_each(|&(at, row)| self.places[at].1 = row);
        self.columns[nth] = best.1.iter().map(|&(at, _)| at).collect();
        moved
    }

    /// Puts boxes in a row above all others, each at the spot from which its lines are clearest.
    pub fn put_above(&mut self, boxes: &[usize], spots: &[i32], apart: i32, row: i32) {
        let mut taken: Vec<(i32, i32)> = Vec::new();
        for &at in boxes {
            // Not right of all that it moves.
            let reached = self.lines.iter().filter(|line| line.from == at).map(|line| self.places[line.to].0).max().unwrap_or(0);
            let mut best: Option<(f32, (i32, i32))> = None;
            // A row further up when there is no spot left.
            for up in 0..=boxes.len() as i32 {
                for &x in spots.iter().filter(|x| **x <= reached) {
                    let place = (x, row - up * ROW);
                    if taken.iter().any(|other| other.1 == place.1 && (other.0 - x).abs() < apart) {
                        continue;
                    }
                    self.put(at, place);
                    let cost = self.cost(&[at]);
                    if best.is_none_or(|best| cost < best.0) {
                        best = Some((cost, place));
                    }
                }
                if best.is_some() {
                    break;
                }
            }
            let place = best.map_or((0, row), |best| best.1);
            self.put(at, place);
            taken.push(place);
        }
    }

    /// How bad the lines are that these boxes have to do with.
    fn cost(&mut self, boxes: &[usize]) -> f32 {
        let is_seen = |line: &Line| self.placed[line.from] && self.placed[line.to];
        let is_near = |line: &Line| boxes.contains(&line.from) || boxes.contains(&line.to);
        let near: Vec<bool> = self.lines.iter().map(is_near).collect();
        let mut cost = 0.0;
        for (nth, line) in self.lines.iter().enumerate().filter(|(_, line)| is_seen(line)) {
            let (a, b) = (self.places[line.from], self.places[line.to]);
            let hides = |&at: &usize| at != line.from && at != line.to && self.placed[at] && passes(a, b, self.places[at]);
            if !near[nth] {
                cost += HIDDEN * line.weight * boxes.iter().filter(|at| hides(at)).count() as f32;
                continue;
            }
            cost += HIDDEN * line.weight * (0..self.places.len()).filter(hides).count() as f32;
            cost += CLIMB * line.weight * ((a.1 - b.1).abs() as f32 + if line.flows { 0.0 } else { (a.0 - b.0).abs() as f32 / 4.0 });
            for (other, crossed) in self.lines.iter().enumerate().filter(|(_, line)| is_seen(line)) {
                // Two that are both near are counted once.
                if (other < nth || !near[other]) && cross((a, b), (self.places[crossed.from], self.places[crossed.to])) {
                    cost += line.weight * crossed.weight;
                }
            }
        }
        self.looked += self.lines.len() * (1 + boxes.len()) + near.iter().filter(|near| **near).count() * (self.lines.len() + self.places.len());
        cost
    }
}

/// Whether two lines cross. Lines that begin or end in the same box do not.
fn cross(one: ((i32, i32), (i32, i32)), two: ((i32, i32), (i32, i32))) -> bool {
    let (ends, others) = (one.0.0.min(one.1.0), two.0.0.min(two.1.0));
    if ends >= two.0.0.max(two.1.0) || others >= one.0.0.max(one.1.0) {
        return false;
    }
    let side = |(a, b): ((i32, i32), (i32, i32)), p: (i32, i32)| {
        ((b.0 - a.0) as i64 * (p.1 - a.1) as i64 - (b.1 - a.1) as i64 * (p.0 - a.0) as i64).signum()
    };
    side(one, two.0) * side(one, two.1) < 0 && side(two, one.0) * side(two, one.1) < 0
}

/// Whether the line from the middle of one box to that of another runs behind a third one.
fn passes(a: (i32, i32), b: (i32, i32), over: (i32, i32)) -> bool {
    if (a.0.min(b.0) - over.0) as f32 >= HALF.0 || (over.0 - a.0.max(b.0)) as f32 >= HALF.0 {
        return false;
    }
    let from = ((a.0 - over.0) as f32, (a.1 - over.1) as f32);
    let way = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
    let (mut first, mut last) = (0.0f32, 1.0f32);
    for (from, way, half) in [(from.0, way.0, HALF.0), (from.1, way.1, HALF.1)] {
        if way == 0.0 {
            if from.abs() >= half {
                return false;
            }
        } else {
            let (one, two) = ((-half - from) / way, (half - from) / way);
            (first, last) = (first.max(one.min(two)), last.min(one.max(two)));
        }
    }
    first < last
}
