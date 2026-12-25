//! The strings, swinging as far as they do, and the fingers on them.

use super::art::flat;
use super::{Board, Stage, Swing};
use crate::looks::Look;
use dsp_kit::spec::note_name;
use string_engine::{Kind, Telemetry};
use ui_kit::{Align, Color, Painter, Pos, Rect, Text};

/// Points along a swinging string: up to where it was plucked, and from there to the bridge.
const PARTS: (usize, usize) = (8, 4);
/// How long after it is struck a string still has the corner of the pluck, in seconds.
const CORNER: f64 = 0.4;

/// What a string looks like: width of the lowest and the highest, and colours: wound, plain.
struct Wire {
    width: (f32, f32),
    wound: Color,
    plain: Color,
    /// Strings from this one up are plain steel.
    first_plain: usize,
    /// How far the widest swing goes, in pixels.
    reach: f32,
}

fn wire(kind: Kind) -> Wire {
    let hex = Color::hex;
    match kind {
        Kind::Upright => Wire { width: (4.2, 2.6), wound: hex(0xc9d2dd), plain: hex(0xe6dcc6), first_plain: 4, reach: 13.0 },
        Kind::Offbeat => Wire { width: (2.8, 1.2), wound: hex(0xe8dcc0), plain: hex(0xf6f3ea), first_plain: 3, reach: 7.5 },
        Kind::Wacka => Wire { width: (2.8, 1.2), wound: hex(0xf0dcb4), plain: hex(0xfaf4e4), first_plain: 3, reach: 7.5 },
        Kind::Roots => Wire { width: (4.6, 2.6), wound: hex(0xd2cdb8), plain: hex(0xe6e1cf), first_plain: 4, reach: 13.0 },
    }
}

/// How far a string is from rest at `u` (0 at the stop, 1 at the bridge), 0..=1: a corner where it
/// was plucked, which rounds off as it rings.
fn shape(u: f32, plucked: f32, round: f32) -> f32 {
    let corner = if u < plucked { u / plucked.max(0.02) } else { (1.0 - u) / (1.0 - plucked).max(0.02) };
    let arc = (u * std::f32::consts::PI).sin();
    corner + (arc - corner) * round
}

impl Stage {
    /// Where string `i` is stopped now, in frets.
    fn fret(tel: Option<&Telemetry>, i: usize) -> f32 {
        tel.map(|t| t.strings[i].fret).filter(|f| f.is_finite()).unwrap_or(0.0).clamp(0.0, 40.0)
    }

    pub(super) fn strings(&self, p: &mut Painter, tel: Option<&Telemetry>, look: &Look) {
        let b = &self.board;
        let wire = wire(self.kind);
        if self.swings.iter().any(|s| s.amount > 0.0) {
            let from = (0..b.count).filter(|i| self.swings[*i].amount > 0.0).map(|i| b.x(Self::fret(tel, i))).fold(b.bridge, f32::min);
            let half = b.bridge_half + wire.reach + 6.0;
            // The blur is so pointed at both ends that its smooth edge reaches some pixels past them.
            p.together(Rect::new(from - 10.0, b.mid - half, b.bridge - from + 20.0, 2.0 * half), self.tick);
        }
        for i in 0..b.count {
            self.string(p, tel, &wire, i);
        }
        if let Some(tel) = tel {
            self.fingers(p, tel, look);
        }
    }

    /// What the strings leave on the instrument, as if they were always at rest: nobody can tell.
    pub(super) fn string_shadows(&self, p: &mut Painter) {
        let (b, wire) = (&self.board, wire(self.kind));
        let drop = if self.kind.is_guitar() { 3.5 } else { 5.0 };
        for i in 0..b.count {
            let (a, z) = (Pos::new(b.nut, b.y(i, b.nut) + 0.6 * drop), Pos::new(b.bridge, b.y(i, b.bridge) + drop));
            p.line(a, z, self.width(&wire, i), Color::BLACK.alpha(0.28));
        }
    }

    fn width(&self, wire: &Wire, i: usize) -> f32 {
        wire.width.0 + (wire.width.1 - wire.width.0) * i as f32 / (self.board.count - 1) as f32
    }

    fn string(&self, p: &mut Painter, tel: Option<&Telemetry>, wire: &Wire, i: usize) {
        let b = &self.board;
        let Swing { amount, phase, since, place, .. } = self.swings[i];
        let width = self.width(wire, i);
        let color = if i >= wire.first_plain { wire.plain } else { wire.wound };
        let at = |x: f32| Pos::new(x, b.y(i, x));
        let stop = at(b.x(Self::fret(tel, i)).min(b.bridge - 40.0));
        let end = at(b.bridge);
        if amount <= 0.0 {
            draw_wire(p, &[at(b.nut), end], width, color);
            return;
        }
        let far = amount * wire.reach;
        let round = ((self.time - since) / CORNER).clamp(0.0, 1.0) as f32;
        let open = b.nut + (b.bridge - b.nut) * place;
        let plucked = ((open - stop.x) / (b.bridge - stop.x)).clamp(0.1, 0.95);
        let line = |by: f32| -> Vec<Pos> {
            (0..=PARTS.0 + PARTS.1)
                .map(|k| {
                    let (before, after) = (k.min(PARTS.0) as f32 / PARTS.0 as f32, k.saturating_sub(PARTS.0) as f32 / PARTS.1 as f32);
                    let u = plucked * before + (1.0 - plucked) * after;
                    let x = stop.x + (b.bridge - stop.x) * u;
                    Pos::new(x, b.y(i, x) + far * shape(u, plucked, round) * by)
                })
                .collect()
        };
        // Too fast to see: a blur between the two ends of its way, and the string in it.
        let mut blur = line(1.0);
        blur.extend(line(-1.0).into_iter().rev());
        p.polygon(&blur, color.alpha(0.34));
        // It is slowest at the ends of its way: there it shows on light wood too.
        blur.push(blur[0]);
        p.polyline(&blur, 1.0, color.mix(Color::BLACK, 0.55).alpha(0.55));
        let mut wire = line(phase.sin());
        if stop.x > b.nut {
            wire.insert(0, at(b.nut));
        }
        draw_wire(p, &wire, width, color);
    }

    fn fingers(&self, p: &mut Painter, tel: &Telemetry, look: &Look) {
        let b = &self.board;
        let guitar = self.kind.is_guitar();
        let r = if guitar { 7.6 } else { 11.0 };
        let (fill, ink) = look.finger;
        let held: Vec<(usize, f32)> = (0..b.count).filter(|i| tel.strings[*i].held).map(|i| (i, Self::fret(Some(tel), i))).collect();
        // One finger across several strings.
        if guitar {
            let lowest = held.iter().map(|h| h.1).filter(|f| *f > 0.5).fold(f32::MAX, f32::min);
            let under: Vec<usize> = held.iter().filter(|h| (h.1 - lowest).abs() < 0.3).map(|h| h.0).collect();
            if let (true, Some(first), Some(last)) = (under.len() > 1, under.first(), under.last()) {
                let x = b.dot(lowest);
                p.line(
                    Pos::new(x, b.y(*first, x)), Pos::new(x, b.y(*last, x)), 2.0 * r - 3.0,
                    fill.mix(Color::BLACK, 0.35).alpha(0.85),
                );
            }
        }
        for &(i, fret) in &held {
            let x = b.dot(fret);
            let c = Pos::new(x, b.y(i, x));
            let key = self.kind.tuning()[i] + fret.round() as u8;
            let name = note_name(key);
            let name = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-');
            if fret < 0.05 {
                // An open string: a ring beside the nut.
                p.circle(c, r - 0.5, Color::BLACK.alpha(0.55));
                p.circle_stroke(c, r, 1.8, fill);
                p.text(c, name, Text::new(if guitar { 8.5 } else { 11.0 }, Color::WHITE).bold().align(Align::Center));
            } else {
                p.circle(Pos::new(c.x, c.y + 1.4), r + 1.2, Color::BLACK.alpha(0.4));
                p.circle(c, r, fill);
                p.text(c, name, Text::new(if guitar { 8.5 } else { 11.5 }, ink).bold().align(Align::Center));
            }
        }
        // Strings a guitarist keeps quiet.
        if guitar && held.len() > 1 {
            for i in (0..b.count).filter(|i| !held.iter().any(|h| h.0 == *i)) {
                let x = b.dot(0.0);
                super::super::widgets::cross(p, Pos::new(x, b.y(i, x)), 3.4, Color::WHITE.alpha(0.7));
            }
        }
    }

    /// Where a click would put a finger, with the note.
    pub(super) fn ghost(&self, p: &mut Painter, at: Pos, look: &Look) {
        let b = &self.board;
        let Some((string, fret)) = b.spot(at) else { return };
        let x = b.dot(f32::from(fret));
        let c = Pos::new(x, b.y(string, x));
        let r = if self.kind.is_guitar() { 8.5 } else { 11.5 };
        p.circle(c, r, Color::BLACK.alpha(0.5));
        p.circle_stroke(c, r, 1.6, look.finger.0);
        let name = note_name(self.kind.tuning()[string] + fret);
        p.text(c, &name, Text::new(if self.kind.is_guitar() { 7.5 } else { 9.5 }, Color::WHITE).bold().align(Align::Center));
    }
}

/// A round wire with light on it.
fn draw_wire(p: &mut Painter, line: &[Pos], width: f32, color: Color) {
    p.polyline(line, width, color.mix(Color::BLACK, 0.5));
    let lit: Vec<Pos> = line.iter().map(|q| Pos::new(q.x, q.y - 0.18 * width)).collect();
    p.polyline(&lit, width * 0.55, color);
}

/// Frets, the nut, and the marks between them, on a neck already drawn.
pub(super) fn frets(art: &mut super::Art, b: &Board, metal: u32, nut: u32) {
    for fret in 1..=b.frets {
        let x = b.x(f32::from(fret)) - b.stage.x;
        let h = 2.0 * b.half(b.stage.x + x) + 13.0;
        art.block((x - 1.6, 0.0), (3.2, h), 1.0, flat(0x000000));
        art.block(
            (x - 1.3, 0.0), (2.2, h), 1.0,
            art.down(-0.5 * h, 0.5 * h, Color::hex(metal), Color::hex(metal).mix(Color::BLACK, 0.35)),
        );
    }
    let x = b.nut - b.stage.x;
    art.block((x - 5.0, 0.0), (6.0, 2.0 * b.half(b.nut) + 14.0), 1.5, flat(nut));
}

/// The frets with a mark, and whether it is a double one.
pub(super) fn marks(b: &Board) -> impl Iterator<Item = (f32, bool)> + '_ {
    [3u8, 5, 7, 9, 12, 15, 17, 19, 21].into_iter().filter(|f| *f <= b.frets).map(|f| {
        let f32 = f32::from(f);
        (0.5 * (b.x(f32) + b.x(f32 - 1.0)) - b.stage.x, f == 12)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plucked_string_is_still_at_both_ends_and_widest_where_it_was_plucked() {
        for round in [0.0, 0.5, 1.0] {
            assert!(shape(0.0, 0.8, round).abs() < 1e-5 && shape(1.0, 0.8, round).abs() < 1e-5);
        }
        assert!((shape(0.8, 0.8, 0.0) - 1.0).abs() < 1e-5);
        assert!((shape(0.5, 0.8, 1.0) - 1.0).abs() < 1e-5);
    }
}
