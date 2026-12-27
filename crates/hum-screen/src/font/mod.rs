//! Two bitmap fonts of our own, drawn as text in the files beside this one. Frames and blocks are
//! not drawn but computed ([`boxes`], [`blocks`]), so that they meet at the edges of the cells.

mod blocks;
pub(crate) mod boxes;
mod dense_ascii;
mod dense_more;
mod tall_ascii;
mod tall_more;

use std::sync::LazyLock;

/// A font. Both are eight pixels wide, so columns stay in line when a screen uses both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Font {
    /// 8 by 16 pixels, for reading.
    #[default]
    Tall,
    /// 8 by 8 pixels, for as much as possible at once.
    Dense,
}

/// Characters that look like another one on purpose.
const ALIASES: &[(char, char)] =
    &[('\u{a0}', ' '), ('►', '▶'), ('◄', '◀'), ('’', '\''), ('–', '-'), ('−', '-'), ('▪', '■')];

/// What a character without a glyph is drawn as.
const MISSING: char = '\u{fffd}';

impl Font {
    pub const ALL: [Font; 2] = [Font::Tall, Font::Dense];

    pub const fn width(self) -> i32 {
        8
    }

    pub const fn height(self) -> i32 {
        match self {
            Font::Tall => 16,
            Font::Dense => 8,
        }
    }

    /// The rows of a glyph from the top; the highest bit is the pixel on the left. A character the
    /// font does not have gives a crossed box.
    pub fn glyph(self, ch: char) -> &'static [u8] {
        let set = &*SET;
        let at = set.index(ch).unwrap_or(0);
        match self {
            Font::Tall => &set.tall[at],
            Font::Dense => &set.dense[at],
        }
    }

    /// True if there is a glyph for it. Both fonts have the same characters.
    pub fn has(self, ch: char) -> bool {
        SET.index(ch).is_some()
    }

    /// Every character with a glyph of its own, in the order of Unicode.
    pub fn chars(self) -> impl Iterator<Item = char> {
        SET.chars.iter().copied().skip(1)
    }

    /// Characters drawn exactly like another one, and that other one.
    pub const fn aliases() -> &'static [(char, char)] {
        ALIASES
    }

    pub(crate) const fn index(self) -> usize {
        self as usize
    }
}

struct Set {
    /// The first is the box for what is missing, the rest is sorted.
    chars: Vec<char>,
    tall: Vec<[u8; 16]>,
    dense: Vec<[u8; 8]>,
    /// Where a character is, plus one: up to U+0180 and for U+2500 to U+25FF, which is nearly all
    /// that is ever printed.
    low: [u16; 0x180],
    high: [u16; 0x100],
}

static SET: LazyLock<Set> = LazyLock::new(Set::new);

impl Set {
    fn new() -> Self {
        let mut all: Vec<(char, [u8; 16], [u8; 8])> = vec![(' ', [0; 16], [0; 8])];
        let tall = tall_ascii::ASCII.iter().chain(tall_more::MORE).flat_map(|(chars, art)| read::<16>(chars, art));
        let dense = dense_ascii::ASCII.iter().chain(dense_more::MORE).flat_map(|(chars, art)| read::<8>(chars, art));
        for ((ch, tall), (same, dense)) in tall.zip(dense) {
            assert_eq!(ch, same, "both fonts list the same characters in the same order");
            all.push((ch, tall, dense));
        }
        all.extend(boxes::all().map(|(ch, arms)| (ch, boxes::draw(arms), boxes::draw(arms))));
        all.extend(blocks::all().map(|ch| (ch, blocks::draw(ch), blocks::draw(ch))));
        all.sort_by_key(|(ch, ..)| (*ch != MISSING, *ch));
        let mut set = Self {
            chars: all.iter().map(|g| g.0).collect(),
            tall: all.iter().map(|g| g.1).collect(),
            dense: all.iter().map(|g| g.2).collect(),
            low: [0; 0x180],
            high: [0; 0x100],
        };
        let aliases = ALIASES.iter().filter_map(|(ch, like)| Some((set.search(*like)?, *ch))).collect::<Vec<_>>();
        for (at, ch) in set.chars.clone().into_iter().enumerate().skip(1).chain(aliases) {
            match ch as usize {
                low @ 0..0x180 => set.low[low] = at as u16 + 1,
                high @ 0x2500..0x2600 => set.high[high - 0x2500] = at as u16 + 1,
                _ => {}
            }
        }
        set
    }

    #[inline]
    fn index(&self, ch: char) -> Option<usize> {
        let slot = match ch as usize {
            low @ 0..0x180 => self.low[low],
            high @ 0x2500..0x2600 => self.high[high - 0x2500],
            _ => {
                let like = ALIASES.iter().find(|(alias, _)| *alias == ch).map_or(ch, |(_, like)| *like);
                return self.search(like);
            }
        };
        (slot > 0).then(|| slot as usize - 1)
    }

    fn search(&self, ch: char) -> Option<usize> {
        self.chars[1..].binary_search(&ch).ok().map(|at| at + 1)
    }
}

/// The glyphs of one block of art: rows of eight signs per character, `#` for a lit pixel.
fn read<const H: usize>(chars: &'static str, art: &'static str) -> impl Iterator<Item = (char, [u8; H])> {
    let rows: Vec<&str> = art.trim_start_matches('\n').lines().collect();
    assert_eq!(rows.len(), H, "the art of {chars}");
    chars.chars().enumerate().map(move |(i, ch)| {
        let bits = |row: &str| row.as_bytes()[i * 9..i * 9 + 8].iter().fold(0, |bits, b| bits << 1 | u8::from(*b == b'#'));
        (ch, std::array::from_fn(|y| bits(rows[y])))
    })
}
