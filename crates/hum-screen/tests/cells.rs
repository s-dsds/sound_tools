//! Text on the grid, and what the screen remembers of it.

mod common;
use common::*;
use hum_screen::{Align, Border, Cells, Color, Font, Image, Rect, Screen};

const PAPER: Color = Color::hex(0x202020);

#[test]
fn a_printed_glyph_lights_exactly_the_pixels_of_the_font() {
    for font in Font::ALL {
        let mut s = screen(40, 48);
        s.set_font(font);
        s.print(2, 1, "é", INK, PAPER);
        for y in 0..48 {
            for x in 0..40 {
                let (gx, gy) = (x - 16, y - font.height());
                let inside = (0..8).contains(&gx) && (0..font.height()).contains(&gy);
                let want = match inside.then(|| font.glyph('é')[gy as usize] & (0x80 >> gx) != 0) {
                    Some(true) => INK,
                    Some(false) => PAPER,
                    None => BG,
                };
                assert_eq!(s.get(x, y), Some(want), "{font:?} {x} {y}");
            }
        }
    }
}

#[test]
fn text_without_a_background_leaves_what_is_there() {
    let mut s = screen(16, 16);
    s.fill_rect(Rect::new(0, 0, 8, 16), RED);
    s.print(0, 0, "H", INK, Color::NONE);
    let ink = Font::Tall.glyph('H').iter().map(|r| r.count_ones() as usize).sum::<usize>();
    let count = |s: &Screen, c| (0..16 * 16).filter(|i| s.get(i % 16, i / 16) == Some(c)).count();
    assert_eq!((count(&s, INK), count(&s, RED)), (ink, 128 - ink));
    s.print(1, 0, "H", INK.alpha(0), RED.alpha(128));
    assert_eq!(count(&s, Color::rgb(128, 0, 0)), 128, "a background can be half transparent");
}

#[test]
fn text_is_cut_at_the_clip_in_the_middle_of_a_glyph() {
    let (mut whole, mut cut) = (screen(64, 32), screen(64, 32));
    whole.print(0, 0, "MMMMMMMM", INK, PAPER);
    cut.push_clip(Rect::new(11, 3, 30, 9));
    cut.print(0, 0, "MMMMMMMM", INK, PAPER);
    for y in 0..32 {
        for x in 0..64 {
            let want = if Rect::new(11, 3, 30, 9).contains(x, y) { whole.get(x, y) } else { Some(BG) };
            assert_eq!(cut.get(x, y), want, "{x} {y}");
        }
    }
    assert_eq!(cut.text_at(0, 0, 8), " MMMMM  ", "a glyph of which nothing shows is not on the screen");
}

#[test]
fn the_screen_remembers_what_was_printed_last_in_each_cell() {
    let mut s = screen(160, 64);
    assert_eq!((s.cols(), s.rows()), (20, 4));
    assert_eq!(s.print(1, 0, "pattern 0A", INK, BG), 11);
    s.print(9, 0, "1F", RED, PAPER);
    s.print(18, 1, "over the edge", INK, BG);
    s.print(-2, 2, "abcd", INK, BG);
    assert_eq!(s.dump_text(), " pattern 1F\n                  ov\ncd\n");
    assert_eq!(s.text_at(1, 0, 10), "pattern 1F");
    assert_eq!(s.text_at(9, 0, 4), "1F  ");
    assert_eq!(s.text_at(18, 1, 9), "ov", "ends with the screen");
    assert_eq!(s.find("1F"), Some((9, 0)));
    assert_eq!(s.find("cd"), Some((0, 2)));
    assert_eq!((s.find("0A"), s.find("")), (None, None));
    let cell = s.cell(9, 0).unwrap();
    assert_eq!((cell.ch, cell.fg, cell.bg), ('1', RED, PAPER));
    assert_eq!((s.cell(20, 0), s.cell(0, -1)), (None, None));
    s.clear(BG);
    assert_eq!(s.dump_text(), "\n\n\n");
}

#[test]
fn all_places_of_a_text_are_found_in_reading_order() {
    let mut s = screen(160, 32);
    s.print(0, 0, "C-4 .. C-4", INK, BG);
    s.print(3, 1, "C-4", INK, BG);
    assert_eq!(s.find_all("C-4"), [(0, 0), (7, 0), (3, 1)]);
}

#[test]
fn paint_that_covers_a_cell_wholly_takes_its_text_away() {
    let mut s = screen(64, 32);
    s.print(0, 0, "abcdefgh", INK, BG);
    s.fill_rect(Rect::new(8, 0, 16, 16), RED);
    assert_eq!(s.text_at(0, 0, 8), "a  defgh");
    s.fill_rect(Rect::new(28, 0, 7, 16), RED);
    s.fill_rect(Rect::new(32, 0, 8, 16), RED.alpha(200));
    s.vline(3, 0, 16, RED);
    assert_eq!(s.text_at(0, 0, 8), "a  defgh", "it can still be made out");
    s.blit(&Image::filled(8, 16, RED), 56, 0, 1);
    assert_eq!(s.text_at(0, 0, 8), "a  defg ");
    s.push_clip(Rect::new(0, 0, 4, 32));
    s.fill_rect(Rect::new(0, 0, 64, 32), RED);
    assert_eq!(s.text_at(0, 0, 8), "a  defg ", "only what the clip lets through counts");
}

#[test]
fn both_fonts_can_be_on_one_screen_and_a_cell_belongs_to_the_last_print() {
    let mut s = screen(64, 32);
    s.print(0, 0, "tall", INK, BG);
    s.with_font(Font::Dense, |s| {
        assert_eq!((s.cols(), s.rows()), (8, 4));
        s.print(1, 1, "x", INK, BG);
        s.print(4, 3, "low", INK, BG);
        assert_eq!(s.dump_text(), "\n x\n\n    low");
    });
    assert_eq!(s.font(), Font::Tall);
    assert_eq!(s.dump_text(), "t ll\n");
    s.print(4, 1, "T", INK, BG);
    assert_eq!(s.dump_text_in(Font::Dense), "\n x\n\n     ow");
    let runs: Vec<_> = s.runs().into_iter().map(|run| (run.x, run.y, run.font, run.text)).collect();
    assert_eq!(runs, [
        (0, 0, Font::Tall, "t".to_string()),
        (16, 0, Font::Tall, "ll".to_string()),
        (8, 8, Font::Dense, "x".to_string()),
        (32, 16, Font::Tall, "T".to_string()),
        (40, 24, Font::Dense, "ow".to_string()),
    ]);
}

#[test]
fn cells_of_one_font_are_found_in_the_other() {
    let tall = Cells::new(3, 5, 10, 4);
    let dense = tall.to_font(Font::Tall, Font::Dense);
    assert_eq!(dense, Cells::new(3, 10, 10, 8));
    assert_eq!(dense.pixels(Font::Dense), tall.pixels(Font::Tall));
    assert_eq!(dense.to_font(Font::Dense, Font::Tall), tall);
    let odd = Cells::new(0, 3, 1, 2).to_font(Font::Dense, Font::Tall);
    assert_eq!(odd, Cells::new(0, 1, 1, 2), "every cell it touches");
}

#[test]
fn labels_off_the_grid_are_remembered_with_their_place_until_they_are_covered() {
    let mut s = screen(200, 100);
    assert_eq!(s.print_px(21, 13, "Bass 303", INK, BG), 21 + 64);
    s.print_big(100, 50, 2, "120", INK, BG);
    s.print_px(300, 0, "outside", INK, BG);
    assert_eq!(s.dump_text().trim(), "", "they are not on the grid");
    let runs: Vec<_> = s.runs().into_iter().map(|run| (run.x, run.y, run.scale, run.text)).collect();
    assert_eq!(runs, [(21, 13, 1, "Bass 303".to_string()), (100, 50, 2, "120".to_string())]);
    assert_eq!(s.find_px("303"), Some((61, 13)));
    s.fill_cells(Cells::new(7, 0, 20, 3), ' ', INK, BG);
    assert_eq!(s.runs()[0].text, "Bass", "what a menu covers is gone");
    s.fill_rect(Rect::new(0, 0, 200, 100), BG);
    assert_eq!(s.runs(), []);
}

#[test]
fn text_is_set_left_right_in_the_middle_and_cut_with_an_ellipsis() {
    let mut s = screen(160, 96);
    s.print_right(20, 0, "right", INK, BG);
    let line = Cells::new(5, 1, 10, 1);
    s.print_in(line, Align::Center, "mid", INK, PAPER);
    s.print_in(line.line(1), Align::Left, "a longer text", INK, PAPER);
    s.print_in(line.line(2), Align::Right, "12.5", INK, PAPER);
    s.print_in(line.line(3), Align::Left, "just right", INK, PAPER);
    let lines = ["               right", "        mid", "     a longer …", "           12.5", "     just right", ""];
    assert_eq!(s.dump_text(), lines.join("\n"));
    assert_eq!(s.cell(5, 1).unwrap().bg, PAPER, "the whole line gets the background");
}

#[test]
fn a_frame_has_corners_sides_and_a_title_that_fits() {
    let mut s = screen(160, 96);
    s.frame(Cells::new(0, 0, 12, 3), Border::Single, Some("Machines"), INK, BG);
    s.frame(Cells::new(12, 0, 8, 3), Border::Double, Some("too long a title"), INK, BG);
    s.frame(Cells::new(1, 4, 5, 2), Border::Single, None, INK, BG);
    let lines = ["┌ Machines ┐╔ too… ╗", "│          │║      ║", "└──────────┘╚══════╝", "", " ┌───┐", " └───┘"];
    assert_eq!(s.dump_text(), lines.join("\n"));
}

#[test]
fn lines_of_cells_join_the_frames_they_meet() {
    let mut s = screen(80, 80);
    s.frame(Cells::new(0, 0, 10, 5), Border::Single, None, INK, BG);
    s.rule_h(0, 2, 10, Border::Single, INK, BG);
    s.rule_v(4, 0, 5, Border::Single, INK, BG);
    assert_eq!(s.dump_text(), "┌───┬────┐\n│   │    │\n├───┼────┤\n│   │    │\n└───┴────┘");
    s.rule_h(0, 2, 10, Border::Double, INK, BG);
    assert_eq!(s.text_at(0, 2, 10), "╞═══╪════╡");
}

#[test]
fn a_full_screen_of_text_is_printed_quickly() {
    let mut s = screen(200 * 8, 60 * 16);
    let line: String = ('!'..='~').cycle().take(200).collect();
    // The fastest of many: the others were held up by something else on the machine.
    let round = |_| {
        let start = std::time::Instant::now();
        for row in 0..60 {
            s.print(0, row, &line, INK, PAPER);
        }
        start.elapsed().as_secs_f64() * 1000.0
    };
    let ms = (0..50).map(round).fold(f64::MAX, f64::min);
    println!("200 by 60 cells: {ms:.2} ms");
    assert_eq!(s.text_at(0, 59, 200), line);
    // Generous, for a debug build. The number printed in release is what counts.
    assert!(ms < 100.0, "{ms} ms");
}

#[test]
fn a_screen_goes_to_png_and_comes_back() {
    let mut s = screen(24, 16);
    s.print(0, 0, "Hum", RED, PAPER);
    let bytes = s.to_png();
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height, info.color_type), (24, 16, png::ColorType::Rgba));
    assert_eq!(pixels, s.pixels());
    let twice = s.image(s.area()).scaled(2);
    assert_eq!((twice.width(), twice.height()), (48, 32));
    assert_eq!((twice.get(3, 5), twice.get(47, 31)), (s.get(1, 2), s.get(23, 15)));
}
