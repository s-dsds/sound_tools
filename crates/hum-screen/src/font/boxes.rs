//! The box-drawing characters of the PC text mode, computed from which lines leave the cell where.

/// The lines from the centre of a cell to its top, right, bottom and left: 0 none, 1 single, 2 double.
pub(crate) type Arms = [u8; 4];

const ALL: [(char, Arms); 40] = [
    ('─', [0, 1, 0, 1]), ('│', [1, 0, 1, 0]), ('┌', [0, 1, 1, 0]), ('┐', [0, 0, 1, 1]), ('└', [1, 1, 0, 0]),
    ('┘', [1, 0, 0, 1]), ('├', [1, 1, 1, 0]), ('┤', [1, 0, 1, 1]), ('┬', [0, 1, 1, 1]), ('┴', [1, 1, 0, 1]),
    ('┼', [1, 1, 1, 1]), ('═', [0, 2, 0, 2]), ('║', [2, 0, 2, 0]), ('╒', [0, 2, 1, 0]), ('╓', [0, 1, 2, 0]),
    ('╔', [0, 2, 2, 0]), ('╕', [0, 0, 1, 2]), ('╖', [0, 0, 2, 1]), ('╗', [0, 0, 2, 2]), ('╘', [1, 2, 0, 0]),
    ('╙', [2, 1, 0, 0]), ('╚', [2, 2, 0, 0]), ('╛', [1, 0, 0, 2]), ('╜', [2, 0, 0, 1]), ('╝', [2, 0, 0, 2]),
    ('╞', [1, 2, 1, 0]), ('╟', [2, 1, 2, 0]), ('╠', [2, 2, 2, 0]), ('╡', [1, 0, 1, 2]), ('╢', [2, 0, 2, 1]),
    ('╣', [2, 0, 2, 2]), ('╤', [0, 2, 1, 2]), ('╥', [0, 1, 2, 1]), ('╦', [0, 2, 2, 2]), ('╧', [1, 2, 0, 2]),
    ('╨', [2, 1, 0, 1]), ('╩', [2, 2, 0, 2]), ('╪', [1, 2, 1, 2]), ('╫', [2, 1, 2, 1]), ('╬', [2, 2, 2, 2]),
];

pub(crate) fn all() -> impl Iterator<Item = (char, Arms)> {
    ALL.into_iter()
}

pub(crate) fn arms(ch: char) -> Option<Arms> {
    ALL.iter().find(|(c, _)| *c == ch).map(|(_, arms)| *arms)
}

pub(crate) fn with_arms(arms: Arms) -> Option<char> {
    ALL.iter().find(|(_, a)| *a == arms).map(|(ch, _)| *ch)
}

/// Lines one pixel thick; the two of a double line have one dark pixel between them.
pub(super) fn draw<const H: usize>(arms: Arms) -> [u8; H] {
    // Directions turn clockwise from the top. The centre is where a single line runs.
    let (cx, cy) = (3i32, H as i32 / 2 - 1);
    let mut rows = [0u8; H];
    for dir in 0..4 {
        let arm = |turn: usize| arms[(dir + turn) % 4];
        // How far a line starts from the centre, towards its own edge (below zero: beyond the centre).
        // `side` is the arm it bends into, `other` the one opposite to that.
        let start = |side: u8, other: u8| match (side, other) {
            (2, _) => 1,
            (0, 2) => -1,
            _ => 0,
        };
        let (right, across, left) = (arm(1), arm(2), arm(3));
        let mut line = |offset: i32, start: i32| {
            for step in start..H as i32 {
                let (x, y) = match dir {
                    0 => (cx + offset, cy - step),
                    1 => (cx + step, cy + offset),
                    2 => (cx - offset, cy + step),
                    _ => (cx - step, cy - offset),
                };
                if (0..8).contains(&x) && (0..H as i32).contains(&y) {
                    rows[y as usize] |= 0x80 >> x;
                }
            }
        };
        match arm(0) {
            1 => line(0, match (right, left) {
                _ if across > 0 => 0,
                (2, 2) => 1,
                (2, _) | (_, 2) => -1,
                _ => 0,
            }),
            2 => {
                line(1, start(right, left));
                line(-1, start(left, right));
            }
            _ => {}
        }
    }
    rows
}
