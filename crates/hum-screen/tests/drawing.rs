//! Lines, shapes, images and the clip.

mod common;
use common::*;
use hum_screen::{Color, Image, Rect, Screen};

#[test]
fn a_line_has_both_its_ends_and_no_gaps_whichever_way_it_goes() {
    for (dx, dy) in [(7, 0), (0, 7), (7, 7), (7, 3), (3, 7), (-7, 2), (-2, 7), (5, -7), (-6, -5), (0, 0)] {
        let mut s = screen(20, 20);
        s.line(10, 10, 10 + dx, 10 + dy, INK);
        assert_eq!(s.get(10, 10), Some(INK), "{dx} {dy}");
        assert_eq!(s.get(10 + dx, 10 + dy), Some(INK), "{dx} {dy}");
        let lit = lit(&s);
        assert_eq!(lit.len() as i32, dx.abs().max(dy.abs()) + 1, "one pixel for every step: {dx} {dy}");
        for (x, y) in &lit {
            let near = lit.iter().filter(|(a, b)| (a - x).abs() <= 1 && (b - y).abs() <= 1).count();
            assert!(near >= 2 || lit.len() == 1, "{x} {y} stands alone: {dx} {dy}");
        }
    }
}

#[test]
fn a_line_is_the_same_from_either_end() {
    let (mut a, mut b) = (screen(40, 40), screen(40, 40));
    for i in 0..40 {
        a.line(3, 5, 39 - i, i, INK);
        b.line(39 - i, i, 3, 5, INK);
    }
    assert_eq!(picture(&a), picture(&b));
}

#[test]
fn a_line_that_starts_far_outside_runs_where_it_would_have_run() {
    let mut all = screen(300, 300);
    all.line(0, 20, 299, 170, INK);
    let mut part = Screen::new(300, 300);
    part.clear(BG);
    part.push_clip(Rect::new(100, 0, 50, 300));
    part.line(0, 20, 299, 170, INK);
    part.pop_clip();
    for y in 0..300 {
        for x in 100..150 {
            assert_eq!(part.get(x, y), all.get(x, y));
        }
    }
    assert_eq!(lit(&part).len(), 50);
}

#[test]
fn a_thick_line_has_its_thickness_and_touches_no_pixel_twice() {
    let mut s = screen(20, 20);
    s.thick_line(3, 10, 15, 10, 3, INK);
    assert_eq!(lit(&s).len(), 13 * 3);
    assert_eq!((s.get(3, 9), s.get(3, 11), s.get(3, 12)), (Some(INK), Some(INK), Some(BG)));

    let mut s = screen(20, 20);
    s.thick_line(3, 3, 14, 9, 3, INK.alpha(128));
    let grey = s.get(3, 3).unwrap();
    assert!(lit(&s).iter().all(|(x, y)| s.get(*x, *y) == Some(grey)));
}

#[test]
fn a_polyline_shares_its_joints() {
    let mut s = screen(20, 20);
    s.polyline(&[(2, 2), (10, 2), (10, 9), (4, 12)], 1, INK.alpha(100));
    let grey = s.get(5, 2).unwrap();
    for at in [(2, 2), (10, 2), (10, 9), (4, 12)] {
        assert_eq!(s.get(at.0, at.1), Some(grey), "{at:?}");
    }
    let mut s = screen(4, 4);
    s.polyline(&[(1, 2)], 1, INK);
    s.polyline(&[], 1, INK);
    assert_eq!(lit(&s), [(1, 2)]);
}

#[test]
fn rectangles_are_filled_and_outlined_to_the_pixel() {
    let mut s = screen(8, 6);
    s.rect(Rect::new(1, 1, 5, 4), INK);
    assert_eq!(picture(&s), ["........", ".#####..", ".#...#..", ".#...#..", ".#####..", "........"]);
    s.clear(BG);
    s.fill_rect(Rect::new(1, 1, 5, 4), INK);
    assert_eq!(picture(&s), ["........", ".#####..", ".#####..", ".#####..", ".#####..", "........"]);
    s.clear(BG);
    s.rect(Rect::new(1, 1, 1, 3), INK.alpha(90));
    s.rect(Rect::new(3, 1, 4, 1), INK.alpha(90));
    assert_eq!(picture(&s), ["........", ".#.####.", ".#......", ".#......", "........", "........"]);
    assert!(lit(&s).iter().all(|(x, y)| s.get(*x, *y) == s.get(1, 1)), "no corner is drawn twice");
}

#[test]
fn a_polygon_with_the_corners_of_a_rectangle_fills_that_rectangle() {
    let (mut a, mut b) = (screen(20, 20), screen(20, 20));
    a.polygon(&[(3, 4), (12, 4), (12, 15), (3, 15)], INK);
    b.fill_rect(Rect::new(3, 4, 9, 11), INK);
    assert_eq!(picture(&a), picture(&b));
}

#[test]
fn polygons_fill_known_shapes() {
    let mut s = screen(8, 5);
    s.polygon(&[(0, 0), (8, 0), (4, 4)], INK);
    assert_eq!(picture(&s), ["########", ".######.", "..####..", "...##...", "........"]);
    // An arrow head to the right.
    let mut s = screen(6, 7);
    s.polygon(&[(0, 0), (4, 3), (4, 4), (0, 7)], INK);
    assert_eq!(picture(&s), ["#.....", "##....", "###...", "####..", "###...", "##....", "#....."]);
    // A square with a square hole: the inner ring is walked through the same seam twice.
    let mut s = screen(6, 6);
    s.polygon(&[(0, 0), (6, 0), (6, 6), (0, 6), (0, 0), (2, 2), (4, 2), (4, 4), (2, 4), (2, 2)], INK);
    assert_eq!(picture(&s), ["######", "######", "##..##", "##..##", "######", "######"]);
    // An envelope: hollows are left out.
    let mut s = screen(8, 4);
    s.polygon(&[(0, 4), (0, 0), (4, 4), (8, 0), (8, 4)], INK);
    assert_eq!(picture(&s), ["#......#", "##....##", "###..###", "########"]);
}

#[test]
fn polygons_side_by_side_neither_overlap_nor_leave_a_gap() {
    let mut s = screen(30, 30);
    s.polygon(&[(2, 3), (27, 9), (11, 26)], INK.alpha(100));
    let grey = s.get(12, 12).unwrap();
    s.polygon(&[(2, 3), (27, 9), (28, 1)], INK.alpha(100));
    assert!(lit(&s).iter().all(|(x, y)| s.get(*x, *y) == Some(grey)));
    for y in 4..9 {
        assert_eq!(s.get(12, y), Some(grey));
    }
}

#[test]
fn a_circle_is_round_closed_and_symmetrical() {
    let mut s = screen(9, 9);
    s.circle(4, 4, 3, INK);
    assert_eq!(picture(&s), [
        ".........", "...###...", "..#...#..", ".#.....#.", ".#.....#.", ".#.....#.", "..#...#..", "...###...", ".........",
    ]);
    s.clear(BG);
    s.fill_circle(4, 4, 3, INK);
    assert_eq!(picture(&s)[4], ".#######.");
    for r in 0..14 {
        let (mut line, mut full) = (screen(31, 31), screen(31, 31));
        line.circle(15, 15, r, INK.alpha(70));
        full.fill_circle(15, 15, r, INK.alpha(70));
        let grey = line.get(15 + r, 15).unwrap();
        for (x, y) in lit(&line) {
            assert_eq!(line.get(x, y), Some(grey), "once only: radius {r}");
            assert_eq!(full.get(x, y), Some(grey), "the outline is the edge of the full one");
            assert_eq!(line.get(30 - x, y), Some(grey));
            assert_eq!(line.get(y, x), Some(grey));
        }
        // Nothing of the inside is connected to the outside.
        assert!(lit(&full).iter().all(|(x, y)| lit(&line).contains(&(*x, *y)) || full.get(x + 1, *y) == Some(grey)));
    }
}

#[test]
fn half_transparent_colours_mix_with_what_is_there() {
    let mut s = screen(4, 1);
    s.fill_rect(Rect::new(0, 0, 3, 1), RED);
    s.fill_rect(Rect::new(1, 0, 3, 1), Color::rgb(0, 0, 255).alpha(128));
    s.pixel(0, 0, Color::NONE);
    let colours: Vec<Color> = (0..4).map(|x| s.get(x, 0).unwrap()).collect();
    assert_eq!(colours, [RED, Color::rgb(127, 0, 128), Color::rgb(127, 0, 128), Color::rgb(0, 0, 128)]);
}

#[test]
fn nothing_is_drawn_outside_the_clip_and_clips_only_get_smaller() {
    let mut s = screen(20, 20);
    s.push_clip(Rect::new(5, 5, 10, 10));
    s.push_clip(Rect::new(0, 8, 9, 100));
    assert_eq!(s.clip(), Rect::new(5, 8, 4, 7));
    s.fill_rect(Rect::new(-50, -50, 500, 500), INK);
    assert_eq!(lit(&s).len(), 4 * 7);
    s.pop_clip();
    s.clear(BG);
    let shapes: [&dyn Fn(&mut Screen); 8] = [
        &|s| s.line(0, 0, 19, 19, INK),
        &|s| s.thick_line(0, 19, 19, 0, 5, INK),
        &|s| s.fill_circle(5, 5, 9, INK),
        &|s| s.circle(12, 12, 6, INK),
        &|s| s.polygon(&[(0, 0), (20, 4), (3, 20)], INK),
        &|s| s.rect(Rect::new(4, 4, 12, 6), INK),
        &|s| s.blit(&Image::filled(20, 20, INK), 0, 0, 1),
        &|s| { s.print(0, 0, "Hello", INK, RED); },
    ];
    for (i, shape) in shapes.iter().enumerate() {
        s.clear(BG);
        shape(&mut s);
        let lit = lit(&s);
        assert!(!lit.is_empty(), "shape {i}");
        assert!(lit.iter().all(|(x, y)| (5..15).contains(x) && (5..15).contains(y)), "shape {i}");
    }
    s.pop_clip();
    s.pop_clip();
    assert_eq!(s.clip(), Rect::new(0, 0, 20, 20), "the last one is the screen itself");
}

#[test]
fn images_are_copied_in_whole_steps_and_leave_their_holes() {
    let sprite = Image::from_art(&["#.", ".#"], INK);
    let mut s = screen(6, 4);
    s.blit(&sprite, 1, 0, 2);
    assert_eq!(picture(&s), [".##...", ".##...", "...##.", "...##."]);
    let mut t = screen(6, 4);
    t.blit(&sprite, -1, -1, 1);
    assert_eq!(lit(&t), [(0, 0)]);
    let part = s.image(Rect::new(3, 2, 9, 9));
    assert_eq!((part.width(), part.height()), (3, 2));
    assert_eq!((part.get(0, 0), part.get(2, 0)), (Some(INK), Some(BG)));
    let outside = s.image(Rect::new(100, 0, 5, 5));
    assert_eq!((outside.width(), outside.height()), (0, 0));
    t.clear(BG);
    t.blit(&part, 0, 0, 2);
    assert_eq!(picture(&t), ["####..", "####..", "####..", "####.."]);
}

#[test]
fn drawing_far_outside_never_panics_and_never_writes() {
    const FAR: [i32; 6] = [i32::MIN, i32::MIN + 1, -100_000, 100_000, i32::MAX - 1, i32::MAX];
    let mut s = screen(16, 16);
    let dot = Image::filled(3, 3, INK);
    for a in FAR {
        for b in FAR {
            s.pixel(a, b, INK);
            s.hline(a, b, 10, INK);
            s.vline(a, b, 10, INK);
            s.fill_rect(Rect::new(a, b, 10, 10), INK);
            s.rect(Rect::new(a, b, 10, 10), INK);
            s.fill_circle(a, b, 20, INK);
            s.circle(a, b, 20, INK);
            s.blit(&dot, a, b, 4);
            s.print(a, b, "far", INK, RED);
            s.print_px(a, b, "far", INK, RED);
            s.print_big(a, b, 3, "far", INK, RED);
            s.frame(hum_screen::Cells::new(a, b, 4, 4), hum_screen::Border::Single, Some("far"), INK, RED);
            s.line(a, 30, b, 30, INK);
            s.polyline(&[(a, a), (a, b)], 3, INK);
            s.polygon(&[(a, 20), (b, 30), (a, 40)], INK);
            assert_eq!(s.get(a, b), None);
        }
    }
    assert_eq!(lit(&s), []);
    // Endless sizes: they must end soon, whatever they draw.
    for a in FAR {
        for b in FAR {
            s.hline(a, 0, b, INK);
            s.vline(0, a, b, INK);
            s.rect(Rect::new(a, a, b, b), INK);
            s.fill_rect(Rect::new(a, a, b, b), INK);
            s.line(a, b, b, a, INK);
            s.thick_line(a, b, 5, 5, b, INK);
            s.circle(0, 0, b, INK);
            s.fill_circle(a, 0, b, INK);
            s.polygon(&[(a, b), (b, a), (0, 0), (a, a)], INK);
            s.blit(&dot, a, a, b);
            s.fill_cells(hum_screen::Cells::new(a, a, b, b), 'x', INK, BG);
            s.rule_h(a, a, b, hum_screen::Border::Single, INK, BG);
            s.rule_v(a, a, b, hum_screen::Border::Single, INK, BG);
            s.push_clip(Rect::new(a, a, b, b));
            s.fill_rect(Rect::new(0, 0, 16, 16), INK);
            s.pop_clip();
        }
    }
    let mut none = Screen::new(-5, 0);
    none.clear(BG);
    none.print(0, 0, "x", INK, BG);
    none.fill_rect(Rect::new(0, 0, 5, 5), INK);
    assert_eq!((none.width(), none.height(), none.pixels().len()), (0, 0, 0));
}

#[test]
fn a_screen_of_a_new_size_starts_empty_with_no_clip() {
    let mut s = screen(16, 16);
    s.push_clip(Rect::new(0, 0, 1, 1));
    s.print(0, 0, "ab", INK, BG);
    s.resize(33, 17);
    assert_eq!((s.width(), s.height(), s.pixels().len()), (33, 17, 33 * 17 * 4));
    assert_eq!((s.clip(), s.cols(), s.rows()), (Rect::new(0, 0, 33, 17), 4, 1));
    assert_eq!(s.dump_text(), "");
}
