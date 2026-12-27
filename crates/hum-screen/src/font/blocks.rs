//! Block and shade characters, computed: parts of a cell counted in eighths.

const LOWER: &str = "▁▂▃▄▅▆▇█";
const LEFT: &str = "▏▎▍▌▋▊▉";

pub(super) fn all() -> impl Iterator<Item = char> {
    LOWER.chars().chain(LEFT.chars()).chain("▀▐░▒▓".chars())
}

pub(super) fn draw<const H: usize>(ch: char) -> [u8; H] {
    let eighths = |set: &str| set.chars().position(|c| c == ch).map(|at| at + 1);
    if let Some(n) = eighths(LOWER) {
        return std::array::from_fn(|y| if y >= H - H * n / 8 { 0xff } else { 0 });
    }
    if let Some(n) = eighths(LEFT) {
        return [!(0xff >> n); H];
    }
    match ch {
        '▀' => std::array::from_fn(|y| if y < H / 2 { 0xff } else { 0 }),
        '▐' => [0x0f; H],
        '░' => std::array::from_fn(|y| [0x88, 0x22][y % 2]),
        '▒' => std::array::from_fn(|y| [0xaa, 0x55][y % 2]),
        _ => std::array::from_fn(|y| [0x77, 0xdd][y % 2]),
    }
}
