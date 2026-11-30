//! The move editor: two breakpoint lanes (record motion and fader) over a shared timeline.

use scratch_engine::{Curve, Point, Shape};
use ui_kit::{Color, MouseCursor, Pos, Rect, Text, Ui};

pub struct Lane<'a> {
    pub id: u64,
    pub rect: Rect,
    pub label: &'a str,
    /// Captions for the top and bottom of the value range, shown in the left gutter.
    pub top: &'a str,
    pub bottom: &'a str,
    /// Value range, bottom to top.
    pub lo: f32,
    pub hi: f32,
    pub color: Color,
    /// Vertical snap step (ignored while Shift is held).
    pub snap_y: f32,
    /// Shape given to newly added points.
    pub new_shape: Shape,
    /// Shade the area between the curve and `lo`.
    pub filled: bool,
    pub min_points: usize,
    /// Length of the move in beats, for the grid.
    pub beats: f32,
    /// Where playback is (0..=1), if this move is playing.
    pub playhead: Option<f32>,
    /// What the knobs make of the curve: values in lane units at evenly spaced x from 0 to 1.
    pub ghost: Option<&'a [f32]>,
    /// Faint caption in the gutter, vertically centred; empty for none.
    pub note: &'a str,
}

const PAD: f32 = 10.0;
/// Width of the caption column left of the plot.
const GUTTER: f32 = 78.0;
const HIT: f32 = 9.0;
const SHAPES: [(&str, Shape); 3] = [("Smooth", Shape::Smooth), ("Straight", Shape::Linear), ("Step", Shape::Hold)];

/// Draws and edits one lane. Returns true if `curve` changed.
pub fn lane(ui: &mut Ui, lane: &Lane, curve: &mut Curve) -> bool {
    let t = ui.theme;
    let gutter = Rect::new(lane.rect.x, lane.rect.y, GUTTER, lane.rect.h);
    let rect = Rect::new(lane.rect.x + GUTTER, lane.rect.y, lane.rect.w - GUTTER, lane.rect.h);
    let plot = Rect::new(rect.x + PAD, rect.y + PAD, rect.w - 2.0 * PAD, rect.h - 2.0 * PAD);
    let px = |x: f32| plot.x + x * plot.w;
    let py = |y: f32| plot.bottom() - (y - lane.lo) / (lane.hi - lane.lo) * plot.h;
    let from_px = |p: Pos| ((p.x - plot.x) / plot.w, lane.lo + (plot.bottom() - p.y) / plot.h * (lane.hi - lane.lo));
    let divisions = (lane.beats * 8.0).round().max(8.0);
    let input = ui.input;
    let free = input.shift;
    let snap_x = |x: f32| if free { x } else { (x * divisions).round() / divisions };
    let snap_y = |y: f32| if free || lane.snap_y <= 0.0 { y } else { (y / lane.snap_y).round() * lane.snap_y };
    let mut changed = false;

    // ---- points first: they sit on top of the lane body ----
    let mut hovered_point = None;
    let mut remove = None;
    let count = curve.points.len();
    for i in 0..count {
        let id = Ui::id_n(lane.id, i);
        let p = curve.points[i];
        let centre = Pos::new(px(p.x), py(p.y));
        let it = ui.interact(id, Rect::new(centre.x - HIT, centre.y - HIT, 2.0 * HIT, 2.0 * HIT));
        if it.hovered || it.held {
            hovered_point = Some(i);
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.pressed && it.double {
            remove = Some(i);
        } else if it.held && (it.delta.x != 0.0 || it.delta.y != 0.0) {
            let (x, y) = from_px(input.mouse);
            // Points never cross their neighbours, so indices stay stable during a drag.
            let left = if i > 0 { curve.points[i - 1].x } else { 0.0 };
            let right = if i + 1 < count { curve.points[i + 1].x } else { 1.0 };
            let point = &mut curve.points[i];
            point.x = snap_x(x).clamp(left, right);
            point.y = snap_y(y).clamp(lane.lo, lane.hi);
            changed = true;
        }
        if it.right_pressed {
            let mut items: Vec<String> = SHAPES.iter().map(|(name, _)| (*name).to_owned()).collect();
            items.push("Delete point".to_owned());
            let selected = SHAPES.iter().position(|(_, s)| *s == p.shape);
            ui.open_menu(id, Rect::new(centre.x, centre.y, 0.0, 0.0), items, selected);
        }
        if let Some(choice) = ui.menu_result(id) {
            match SHAPES.get(choice) {
                Some((_, shape)) => curve.points[i].shape = *shape,
                None => remove = Some(i),
            }
            changed = true;
        }
    }
    if let Some(i) = remove.filter(|_| curve.points.len() > lane.min_points) {
        curve.points.remove(i);
        changed = true;
    }

    // ---- lane body: add points, bend segments ----
    let it = ui.interact(lane.id, rect);
    if it.pressed && it.double {
        let (x, y) = from_px(input.mouse);
        curve.points.push(Point::new(snap_x(x).clamp(0.0, 1.0), snap_y(y).clamp(lane.lo, lane.hi), lane.new_shape));
        curve.normalize();
        changed = true;
    } else if it.held && it.delta.y != 0.0 {
        // Dragging up or down on a segment bends it.
        let press_x = (input.mouse.x - it.from_press.x - plot.x) / plot.w;
        let segment = curve.points.partition_point(|p| p.x <= press_x);
        if segment > 0 && segment < curve.points.len() {
            let rising = curve.points[segment].y >= curve.points[segment - 1].y;
            let point = &mut curve.points[segment - 1];
            let direction = if rising { 1.0 } else { -1.0 };
            point.tension = (point.tension + it.delta.y / 90.0 * direction).clamp(-1.0, 1.0);
            changed = true;
        }
    }
    if it.held {
        ui.set_cursor(MouseCursor::NsResize);
    }

    // ---- drawing ----
    ui.p.rrect(rect, t.radius, t.well);
    ui.p.clipped(rect, |p| {
        let per_beat = 4;
        let lines = (lane.beats * per_beat as f32).round().max(1.0) as usize;
        for i in 0..=lines {
            let strong = i % per_beat == 0;
            p.vline(px(i as f32 / lines as f32), rect.y, rect.bottom(), t.border.alpha(if strong { 0.9 } else { 0.35 }));
        }
        if lane.lo < 0.0 && lane.hi > 0.0 {
            p.hline(rect.x, rect.right(), py(0.0), t.border);
        }

        if let Some(ghost) = lane.ghost.filter(|g| g.len() >= 2) {
            let last = (ghost.len() - 1) as f32;
            let trace: Vec<Pos> = ghost.iter().enumerate().map(|(i, v)| Pos::new(px(i as f32 / last), py(*v))).collect();
            if lane.filled {
                let mut area = trace.clone();
                area.push(Pos::new(px(1.0), py(lane.lo)));
                area.push(Pos::new(px(0.0), py(lane.lo)));
                p.polygon(&area, lane.color.alpha(0.10));
            }
            p.polyline(&trace, 1.5, t.text.alpha(0.55));
        }

        let steps = (plot.w / 2.0).max(2.0) as usize;
        let mut line: Vec<Pos> = Vec::with_capacity(steps + 3);
        line.push(Pos::new(rect.x, py(curve.eval(0.0))));
        for i in 0..=steps {
            let x = i as f32 / steps as f32;
            line.push(Pos::new(px(x), py(curve.eval(x))));
        }
        line.push(Pos::new(rect.right(), py(curve.eval(1.0))));
        if lane.filled {
            let mut area = line.clone();
            area.push(Pos::new(rect.right(), py(lane.lo)));
            area.push(Pos::new(rect.x, py(lane.lo)));
            p.polygon(&area, lane.color.alpha(0.16));
        }
        p.polyline(&line, 2.0, lane.color);

        if let Some(phase) = lane.playhead {
            p.rect(Rect::new(px(phase.clamp(0.0, 1.0)) - 1.0, rect.y, 2.0, rect.h), Color::WHITE.alpha(0.9));
        }
        for (i, point) in curve.points.iter().enumerate() {
            let centre = Pos::new(px(point.x), py(point.y));
            let hot = hovered_point == Some(i);
            p.circle(centre, if hot { 6.0 } else { 4.5 }, t.well);
            p.circle_stroke(centre, if hot { 6.0 } else { 4.5 }, 2.0, if hot { t.text } else { lane.color });
        }
    });
    ui.p.rrect_stroke(rect, t.radius, 1.0, t.border.alpha(0.5));
    let caption = Text::new(t.font_small, t.text_faint);
    ui.p.text(Pos::new(gutter.x + 2.0, gutter.y + PAD), lane.label, Text::new(t.font_small, lane.color).bold());
    ui.p.text(Pos::new(gutter.x + 2.0, gutter.y + PAD + 16.0), lane.top, caption);
    ui.p.text(Pos::new(gutter.x + 2.0, gutter.bottom() - PAD), lane.bottom, caption);
    if !lane.note.is_empty() {
        ui.p.text_in(Rect::new(gutter.x + 2.0, gutter.y, gutter.w - 4.0, gutter.h), lane.note, caption);
    }
    changed
}
