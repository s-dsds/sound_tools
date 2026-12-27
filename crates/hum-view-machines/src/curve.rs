//! The transfer curve as a square picture whose points one moves, adds and removes.

use crate::text::percent;
use hum_screen::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use hum_screen::{Cells, Color, Rect, Screen, Theme};
use hum_song::Transfer;

/// How far from a point it can still be taken, in pixels.
const REACH: i32 = 8;
const STEP: f32 = 0.05;
const FINE: f32 = 0.01;

#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Ignored,
    Used,
    Changed(Transfer),
    Refused(&'static str),
    /// The point's two values are to be typed.
    Type,
}

#[derive(Default)]
pub struct Curve {
    /// The point that keys work on.
    pub point: usize,
    dragging: bool,
    area: Rect,
}

impl Curve {
    pub fn reset(&mut self) {
        (self.point, self.dragging) = (0, false);
    }

    /// Left and Right go from point to point, with Ctrl the arrows move it (with Shift finely), Insert adds one behind
    /// it, Delete removes it, Enter types its values.
    pub fn key(&mut self, event: &KeyEvent, transfer: &Transfer) -> Reply {
        let last = transfer.points.len().saturating_sub(1);
        self.point = self.point.min(last);
        let step = match event.mods {
            Mods::NONE => 0.0,
            Mods::CTRL => STEP,
            mods if mods == Mods::CTRL | Mods::SHIFT => FINE,
            _ => return Reply::Ignored,
        };
        let moved = match event.key {
            Key::Left => (-step, 0.0),
            Key::Right => (step, 0.0),
            Key::Up => (0.0, step),
            Key::Down => (0.0, -step),
            Key::Insert if step == 0.0 => return self.split(transfer),
            Key::Delete if step == 0.0 => return self.remove(transfer),
            Key::Enter if step == 0.0 => return Reply::Type,
            _ => return Reply::Ignored,
        };
        if step > 0.0 {
            let (x, y) = transfer.points.get(self.point).copied().unwrap_or_default();
            return self.place(transfer, x + moved.0, y + moved.1);
        }
        match event.key {
            Key::Left if self.point > 0 => self.point -= 1,
            Key::Right if self.point < last => self.point += 1,
            Key::Left | Key::Right => {}
            _ => return Reply::Ignored,
        }
        Reply::Used
    }

    /// Moves the point no further than to its neighbours.
    pub fn place(&self, transfer: &Transfer, x: f32, y: f32) -> Reply {
        let mut next = transfer.clone();
        let low = self.point.checked_sub(1).and_then(|i| next.points.get(i)).map_or(0.0, |p| p.0);
        let high = next.points.get(self.point + 1).map_or(1.0, |p| p.0);
        let Some(point) = next.points.get_mut(self.point) else { return Reply::Used };
        let tidy = |v: f32| (v * 1000.0).round() / 1000.0;
        *point = (tidy(x).clamp(low, high), tidy(y).clamp(0.0, 1.0));
        if next == *transfer { Reply::Used } else { Reply::Changed(next) }
    }

    /// A new point in the middle between this one and the next, on the line.
    fn split(&mut self, transfer: &Transfer) -> Reply {
        let at = self.point.min(transfer.points.len().saturating_sub(2));
        let (Some(a), Some(b)) = (transfer.points.get(at), transfer.points.get(at + 1)) else {
            return self.add(transfer, 0.5, transfer.at(0.5));
        };
        self.add(transfer, (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
    }

    fn add(&mut self, transfer: &Transfer, x: f32, y: f32) -> Reply {
        let mut next = transfer.clone();
        self.point = next.points.partition_point(|p| p.0 <= x);
        next.points.insert(self.point, (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
        Reply::Changed(next)
    }

    fn remove(&mut self, transfer: &Transfer) -> Reply {
        if transfer.points.len() <= 2 {
            return Reply::Refused("a curve keeps at least two points");
        }
        let mut next = transfer.clone();
        next.points.remove(self.point);
        self.point = self.point.min(next.points.len() - 1);
        Reply::Changed(next)
    }

    /// A click takes the point under it, or puts a new one there; a double click on a point removes it.
    pub fn mouse(&mut self, event: &MouseEvent, transfer: &Transfer) -> Reply {
        let field = self.field();
        let (x, y) = ((event.x - field.x) as f32 / field.w.max(1) as f32, (field.bottom() - event.y) as f32 / field.h.max(1) as f32);
        match event.kind {
            MouseKind::Down(MouseButton::Left) if self.area.contains(event.x, event.y) => {
                let distance = |p: &(f32, f32)| {
                    let (px, py) = at(field, *p);
                    (px - event.x).abs().max((py - event.y).abs())
                };
                let nearest = (0..transfer.points.len()).min_by_key(|i| distance(&transfer.points[*i]));
                if let Some(point) = nearest.filter(|i| distance(&transfer.points[*i]) <= REACH) {
                    self.point = point;
                    if event.clicks > 1 {
                        self.dragging = false;
                        return self.remove(transfer);
                    }
                    self.dragging = true;
                    return Reply::Used;
                }
                self.dragging = true;
                self.add(transfer, x.clamp(0.0, 1.0), y)
            }
            MouseKind::Move if self.dragging => self.place(transfer, x, y),
            MouseKind::Up(MouseButton::Left) if self.dragging => {
                self.dragging = false;
                Reply::Used
            }
            _ => Reply::Ignored,
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// Where values are, inside the frame: a margin leaves room for the points at the edges.
    fn field(&self) -> Rect {
        self.area.inset(6)
    }

    /// The square at the left of the cells, and the list of points beside it. `live` is what goes in and what comes out
    /// at this moment.
    pub fn draw(
        &mut self, screen: &mut Screen, theme: &Theme, cells: Cells, transfer: &Transfer, live: Option<(f32, f32)>, color: Color,
        focused: bool,
    ) {
        self.point = self.point.min(transfer.points.len().saturating_sub(1));
        let side = (cells.rows * screen.font().height()).min((cells.cols - 20) * 8);
        let corner = screen.rect_of(cells);
        self.area = Rect::new(corner.x, corner.y, side, side);
        let field = self.field();
        screen.fill_rect(self.area, theme.background);
        for i in 0..=4 {
            let line = if i % 4 == 0 { theme.grid } else { theme.raised };
            screen.vline(field.x + field.w * i / 4, field.y, field.h, line);
            screen.hline(field.x, field.y + field.h * i / 4, field.w + 1, line);
        }
        let mut line: Vec<(i32, i32)> = Vec::with_capacity(transfer.points.len() + 2);
        line.push(at(field, (0.0, transfer.at(0.0))));
        line.extend(transfer.points.iter().map(|p| at(field, *p)));
        line.push(at(field, (1.0, transfer.at(1.0))));
        screen.polyline(&line, 2, color);
        if let Some((x, y)) = live {
            let (px, py) = at(field, (x, y));
            screen.vline(px, py, field.bottom() - py, theme.live);
            screen.hline(field.x, py, px - field.x, theme.live);
            screen.fill_circle(px, py, 3, theme.live);
        }
        for (i, point) in transfer.points.iter().enumerate() {
            let (x, y) = at(field, *point);
            let square = Rect::new(x - 4, y - 4, 9, 9);
            let chosen = i == self.point && focused;
            screen.fill_rect(square, if chosen { theme.accent } else { theme.background });
            screen.rect(square, if chosen { theme.accent } else { theme.text });
        }
        self.list(screen, theme, cells, side, transfer, live, focused);
    }

    fn list(
        &self, screen: &mut Screen, theme: &Theme, cells: Cells, side: i32, transfer: &Transfer, live: Option<(f32, f32)>, focused: bool,
    ) {
        let (_, list) = cells.split_left(side / 8 + 2);
        let mut rows = list.rows;
        screen.print(list.col, list.row, "    In   Out", theme.dim, theme.panel);
        if let Some((x, y)) = live {
            rows -= 2;
            let text = format!("{:>6}{:>6}", percent(x), percent(y));
            screen.print(list.col, list.bottom() - 1, &text, theme.live, theme.panel);
        }
        let shown = (rows - 1).max(1) as usize;
        let first = (self.point + 1).saturating_sub(shown);
        for (i, point) in transfer.points.iter().enumerate().skip(first).take(shown) {
            let row = list.row + 1 + (i - first) as i32;
            let (fg, bg) = match i == self.point && focused {
                true => (theme.on_accent, theme.accent),
                false => (theme.text, theme.panel),
            };
            screen.print(list.col, row, &format!("{:>6}{:>6}", percent(point.0), percent(point.1)), fg, bg);
        }
    }
}

fn at(field: Rect, point: (f32, f32)) -> (i32, i32) {
    (field.x + (point.0 * field.w as f32).round() as i32, field.bottom() - (point.1 * field.h as f32).round() as i32)
}

/// Two values in percent as one types them: "75 33", "75% 33%", "75, 33".
pub fn parse(text: &str) -> Option<(f32, f32)> {
    let mut numbers = text.split(|c: char| c.is_whitespace() || c == ',' || c == '%').filter(|part| !part.is_empty());
    let mut next = || numbers.next()?.parse::<f32>().ok().filter(|v| (0.0..=100.0).contains(v)).map(|v| v / 100.0);
    let both = (next()?, next()?);
    numbers.next().is_none().then_some(both)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_percentages_are_read_however_they_are_written() {
        assert_eq!(parse("75 33"), Some((0.75, 0.33)));
        assert_eq!(parse("75% , 33 %"), Some((0.75, 0.33)));
        assert_eq!(parse("75"), None);
        assert_eq!(parse("75 120"), None);
        assert_eq!(parse("1 2 3"), None);
    }

    #[test]
    fn a_point_cannot_pass_its_neighbours() {
        let transfer = Transfer { points: vec![(0.0, 0.0), (0.5, 0.5), (1.0, 1.0)] };
        let curve = Curve { point: 1, ..Curve::default() };
        let Reply::Changed(next) = curve.place(&transfer, 1.4, -2.0) else { panic!() };
        assert_eq!(next.points[1], (1.0, 0.0));
    }
}
