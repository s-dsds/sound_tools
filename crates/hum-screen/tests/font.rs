//! The fonts: complete, distinct, and frames that meet.

use hum_screen::Font;
use std::collections::HashMap;

/// What the interface may print, written out here on purpose and not taken from the font.
fn required() -> Vec<char> {
    let more = "─│┌┐└┘├┤┬┴┼═║╒╓╔╕╖╗╘╙╚╛╜╝╞╟╠╡╢╣╤╥╦╧╨╩╪╫╬█▀▄▌▐░▒▓←→↑↓▲▼◀▶▴▾◂▸•·°±×…♪✓éèêëàâäçîïôöùûüœæÉÈÀÇÊ«»";
    (' '..='~').chain(more.chars()).collect()
}

fn lit(font: Font, ch: char, x: i32, y: i32) -> bool {
    font.glyph(ch)[y as usize] & (0x80 >> x) != 0
}

#[test]
fn both_fonts_have_every_character_the_interface_prints() {
    for font in Font::ALL {
        for ch in required() {
            assert!(font.has(ch), "{font:?} lacks {ch:?}");
            assert_eq!(font.glyph(ch).len(), font.height() as usize);
            assert_eq!(font.glyph(ch).iter().all(|row| *row == 0), ch == ' ', "{font:?} {ch:?}");
        }
    }
}

#[test]
fn no_two_characters_look_the_same() {
    for font in Font::ALL {
        let mut seen: HashMap<&[u8], char> = HashMap::new();
        for ch in font.chars() {
            if let Some(twin) = seen.insert(font.glyph(ch), ch) {
                panic!("{font:?}: {ch:?} is drawn like {twin:?}");
            }
        }
        assert!(seen.len() > 200);
        assert!(!seen.contains_key(font.glyph('\u{4e00}')), "the box for a missing glyph is no character's");
    }
}

/// Pairs a wall of hex or a machine name must not confuse: more than a pixel or two apart.
#[test]
fn characters_that_are_easily_mixed_up_differ_in_several_pixels() {
    for font in Font::ALL {
        for (a, b, least) in [('0', 'O', 1), ('0', '8', 5), ('1', 'l', 6), ('1', 'I', 4), ('l', 'I', 6), ('5', 'S', 4),
            ('8', 'B', 4), ('0', 'D', 6), ('6', 'b', 6), ('C', 'E', 6), ('E', 'F', 5), ('A', '4', 8), ('2', 'Z', 4),
            ('│', '|', 8), ('·', '.', 2)]
        {
            let apart: u32 = font.glyph(a).iter().zip(font.glyph(b)).map(|(a, b)| (a ^ b).count_ones()).sum();
            assert!(apart >= least, "{font:?}: {a} and {b} are {apart} pixels apart");
        }
    }
}

#[test]
fn a_character_the_font_lacks_shows_as_a_box() {
    for font in Font::ALL {
        assert!(!font.has('漢'));
        assert!(font.glyph('漢').iter().map(|row| row.count_ones()).sum::<u32>() > 15);
        assert_eq!(font.glyph('漢'), font.glyph('\u{1f600}'));
    }
}

#[test]
fn aliases_are_drawn_like_what_they_stand_for() {
    for (alias, like) in Font::aliases() {
        assert!(Font::Tall.has(*alias));
        assert_eq!(Font::Tall.glyph(*alias), Font::Tall.glyph(*like), "{alias:?}");
        assert_eq!(Font::Dense.glyph(*alias), Font::Dense.glyph(*like), "{alias:?}");
    }
}

#[test]
fn letters_and_digits_leave_a_dark_column_on_the_right() {
    for font in Font::ALL {
        for ch in (' '..='~').filter(|ch| font.has(*ch)) {
            assert!(font.glyph(ch).iter().all(|row| row & 1 == 0), "{font:?} {ch:?} touches its neighbour");
        }
    }
}

/// (character, lines leaving to the top, right, bottom, left)
const FRAMES: &str = "─0101 │1010 ┌0110 ┐0011 └1100 ┘1001 ├1110 ┤1011 ┬0111 ┴1101 ┼1111 ═0202 ║2020 ╔0220 ╗0022 ╚2200 ╝2002 \
    ╠2220 ╣2022 ╦0222 ╩2202 ╬2222 ╒0210 ╓0120 ╕0012 ╖0021 ╘1200 ╙2100 ╛1002 ╜2001 ╞1210 ╟2120 ╡1012 ╢2021 ╤0212 \
    ╥0121 ╧1202 ╨2101 ╪1212 ╫2121";

#[test]
fn frame_characters_meet_their_neighbours_exactly_where_theirs_begin() {
    for font in Font::ALL {
        let (h, mid) = (font.height(), font.height() / 2 - 1);
        for entry in FRAMES.split_whitespace() {
            let ch = entry.chars().next().unwrap();
            let arms: Vec<u32> = entry.chars().skip(1).map(|c| c.to_digit(10).unwrap()).collect();
            let edge = |count: u32, centre: i32| match count {
                0 => vec![],
                1 => vec![centre],
                _ => vec![centre - 1, centre + 1],
            };
            let column = |x: i32| (0..h).filter(|y| lit(font, ch, x, *y)).collect::<Vec<_>>();
            let row = |y: i32| (0..8).filter(|x| lit(font, ch, *x, y)).collect::<Vec<_>>();
            assert_eq!(row(0), edge(arms[0], 3), "{font:?} {ch} at the top");
            assert_eq!(column(7), edge(arms[1], mid), "{font:?} {ch} at the right");
            assert_eq!(row(h - 1), edge(arms[2], 3), "{font:?} {ch} at the bottom");
            assert_eq!(column(0), edge(arms[3], mid), "{font:?} {ch} at the left");
        }
    }
}

/// Reads a corner of the tall font around its centre, so that no line sticks out or stops short.
#[test]
fn double_corners_are_closed_and_double_crossings_are_hollow() {
    let sign = |ch, x, y| if lit(Font::Tall, ch, x, y) { '#' } else { '.' };
    let centre = |ch: char| (5..10).map(|y| (1..6).map(|x| sign(ch, x, y)).collect()).collect::<Vec<String>>();
    assert_eq!(centre('╔'), [".....", ".####", ".#...", ".#.##", ".#.#."]);
    assert_eq!(centre('╬'), [".#.#.", "##.##", ".....", "##.##", ".#.#."]);
    assert_eq!(centre('╤'), [".....", "#####", ".....", "#####", "..#.."]);
    assert_eq!(centre('╓'), [".....", ".....", ".####", ".#.#.", ".#.#."]);
    assert_eq!(centre('┼'), ["..#..", "..#..", "#####", "..#..", "..#.."]);
}

#[test]
fn blocks_fill_their_share_of_the_cell() {
    for font in Font::ALL {
        let count = |ch: char| font.glyph(ch).iter().map(|row| row.count_ones() as i32).sum::<i32>();
        let all = 8 * font.height();
        assert_eq!(count('█'), all);
        for half in "▀▄▌▐▒".chars() {
            assert_eq!(count(half), all / 2, "{half}");
        }
        assert_eq!((count('░'), count('▓')), (all / 4, all * 3 / 4));
        assert!(lit(font, '▀', 0, 0) && lit(font, '▄', 0, font.height() - 1) && lit(font, '▌', 0, 0) && lit(font, '▐', 7, 0));
        for (n, ch) in (1..).zip("▏▎▍▌▋▊▉█".chars()) {
            assert_eq!(count(ch), all * n / 8, "{ch}");
        }
        for (n, ch) in (1..).zip("▁▂▃▄▅▆▇█".chars()) {
            assert_eq!(count(ch), all * n / 8, "{ch}");
        }
    }
}
