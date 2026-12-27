//! The lower part of the mock: a sample with its slices, and an envelope.

use crate::data::{wave, ENVELOPE, SLICES};
use crate::mock::{title, value};
use hum_screen::{Cells, Color, Rect, Screen, Theme};

const SELECTED: usize = 6;

pub fn sample(s: &mut Screen, t: &Theme, area: Cells) {
    let below = title(s, t, area, "Sample 03", "break.wav   48000 Hz   16 bit   mono   1.392 s   11 slices", false);
    let (below, info) = below.split_bottom(1);
    let ground = s.rect_of(Cells { cols: below.cols - 1, ..below });
    s.fill_rect(ground, t.background);
    // The first row of the picture is for the numbers of the slices.
    let picture = Rect { y: ground.y + 16, h: ground.h - 16, ..ground };
    let x_of = |at: f64| picture.x + (at * f64::from(picture.w - 1)).round() as i32;
    let middle = picture.y + picture.h / 2;
    let (from, to) = (x_of(SLICES[SELECTED]), x_of(SLICES[SELECTED + 1]));
    s.fill_rect(Rect::new(from, picture.y, to - from, picture.h), t.cursor_row());
    s.hline(picture.x, middle, picture.w, t.grid);
    for x in 0..picture.w {
        // The highest and lowest of the samples that fall on this column.
        let near = (0..8).map(|i| wave((f64::from(x) + f64::from(i) / 8.0) / f64::from(picture.w)));
        let (high, low) = near.fold((0f64, 0f64), |(high, low), (up, down)| (high.max(up), low.min(down)));
        let half = f64::from(picture.h / 2 - 3);
        let (top, bottom) = (middle - (high * half) as i32, middle - (low * half) as i32);
        s.vline(picture.x + x, top, bottom - top + 1, t.audio);
    }
    for (i, start) in SLICES.into_iter().enumerate() {
        let x = x_of(start);
        let color = if i == SELECTED { t.accent } else { t.dim };
        s.vline(x, ground.y, ground.h, color);
        s.print_px(x + 5, ground.y, &format!("{:X}", i + 1), color, Color::NONE);
    }
    let playing = x_of(0.612);
    s.vline(playing, ground.y, ground.h, t.live);
    s.polygon(&[(playing - 5, ground.y), (playing + 6, ground.y), (playing, ground.y + 7), (playing + 1, ground.y + 7)], t.live);
    s.fill_cells(info, ' ', t.text, t.panel);
    let mut col = info.col + 1;
    for (name, text, cols) in [
        ("Slice", "7", 8), ("Start", "22032", 12), ("Length", "6000", 12), ("Gain", "+0.0 dB", 13), ("Pitch", "0.00", 11),
        ("Loop", "off", 9), ("Zoom", "1:58", 10),
    ] {
        value(s, t, Cells::new(col, info.row, cols, 1), name, text);
        col += cols + 3;
    }
}

pub fn envelope(s: &mut Screen, t: &Theme, area: Cells) {
    let below = title(s, t, area, "Envelope", "Growl  filter cutoff", false);
    let (below, info) = below.split_bottom(1);
    let ground = s.rect_of(below);
    s.fill_rect(ground, t.background);
    let picture = Rect::new(ground.x + 8, ground.y + 16, ground.w - 16, ground.h - 24);
    for i in 0..=8 {
        s.vline(picture.x + (picture.w - 1) * i / 8, picture.y, picture.h, if i % 4 == 0 { t.grid } else { t.raised });
    }
    for i in 0..=4 {
        s.hline(picture.x, picture.y + (picture.h - 1) * i / 4, picture.w, if i % 2 == 0 { t.grid } else { t.raised });
    }
    let place = |(at, value): (f64, f64)| {
        let x = picture.x + (at * f64::from(picture.w - 1)).round() as i32;
        (x, picture.y + ((1.0 - value) * f64::from(picture.h - 1)).round() as i32)
    };
    let points = ENVELOPE.map(place);
    let mut filled = points.to_vec();
    filled.extend([(picture.right(), picture.bottom()), (picture.x, picture.bottom())]);
    s.polygon(&filled, t.control.alpha(36));
    s.polyline(&points, 2, t.control);
    let sustain = points[3].0;
    s.vline(sustain, ground.y, ground.h, t.dim);
    s.print_px(sustain + 5, ground.y, "sustain", t.dim, Color::NONE);
    for (i, (x, y)) in points.into_iter().enumerate() {
        let handle = Rect::new(x - 4, y - 4, 9, 9);
        s.fill_rect(handle, if i == 2 { t.accent } else { t.background });
        s.rect(handle, if i == 2 { t.accent } else { t.text });
    }
    s.fill_cells(info, ' ', t.text, t.panel);
    let mut col = info.col + 1;
    for (name, text, cols) in [("Point", "3", 8), ("Time", "0.220 s", 13), ("Value", "58%", 10), ("Curve", "line", 11)] {
        value(s, t, Cells::new(col, info.row, cols, 1), name, text);
        col += cols + 3;
    }
}
