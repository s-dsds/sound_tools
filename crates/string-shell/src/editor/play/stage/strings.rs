//! The strings as light: where they are stopped, how far they swing, and the stroke that ran along them.

use super::board::{Board, BRIDGE, NUT};
use super::motion::{Motion, Swing, FLASH};
use crate::editor::{widgets, Ctx};
use string_engine::player::chords::note_name;
use ui_kit::{Align, Color, Painter, Pos, Rect, Shade, Text, Theme, Ui};

/// Points along half a swinging string.
const PARTS: usize = 14;
/// How fast the light of a stroke runs, in pixels per second, and how long its tail is.
const RUN: f32 = 2600.0;
const TAIL: f32 = 130.0;

/// How wide a string is.
fn width(b: &Board, i: usize) -> f32 {
    if b.count > 4 { 3.3 - 0.42 * i as f32 } else { 5.2 - 0.8 * i as f32 }
}

/// The farthest a string swings on screen, in pixels.
fn reach(b: &Board) -> f32 {
    0.43 * b.gap
}

/// How far a string is pushed sideways at the finger, in pixels: toward the middle of the neck, less far with
/// others beside it, and a little the other way when the wheel lets it down.
fn pushed(b: &Board, swing: &Swing) -> f32 {
    let up = if swing.crowd { 0.19 } else { 0.3 };
    let far = if swing.bend > 0.0 { up * swing.bend.min(2.0) } else { 0.12 * swing.bend.max(-2.0) };
    let leader = b.string(swing.leads.min(b.count - 1), BRIDGE).y;
    far * b.gap * if leader < b.mid { 1.0 } else { -1.0 }
}

/// The line of a string at rest: straight, but for one that is bent.
fn on(b: &Board, i: usize, swing: &Swing, x: f32) -> Pos {
    let at = b.string(i, x);
    if swing.bend == 0.0 {
        return at;
    }
    let finger = b.x(swing.fret).clamp(NUT + 1.0, BRIDGE - 60.0);
    let part = if x < finger { (x - NUT) / (finger - NUT) } else { (BRIDGE - x) / (BRIDGE - finger) };
    Pos::new(x, at.y + pushed(b, swing) * part.clamp(0.0, 1.0))
}

/// How far a string is from rest at `u` (0 where it is stopped, 1 at the bridge): a corner where it was
/// plucked, which rounds off as it rings.
fn shape(u: f32, plucked: f32, round: f32) -> f32 {
    let corner = if u < plucked { u / plucked.max(0.02) } else { (1.0 - u) / (1.0 - plucked).max(0.02) };
    let arc = (u * std::f32::consts::PI).sin();
    corner + (arc - corner) * round
}

/// All strings. `struck` is where the hand was when it struck.
pub fn paint(p: &mut Painter, b: &Board, m: &Motion, struck: f32, t: &Theme) {
    if m.swings.iter().any(|s| s.amount > 0.0 || s.age < FLASH || s.bend != 0.0) {
        let room = b.strings();
        p.together(Rect::new(0.0, room.y - 4.0, BRIDGE + 14.0, room.h + 8.0), m.tick);
    }
    let still = t.text_dim.mix(t.text, 0.22);
    for i in 0..b.count {
        let swing = &m.swings[i];
        let (w, end) = (width(b, i), b.string(i, BRIDGE));
        // Its shadow on the instrument.
        let below = Pos::new(0.0, 0.10 * b.gap);
        let finger = on(b, i, swing, b.x(swing.fret).clamp(NUT, BRIDGE - 60.0));
        p.polyline(&[b.string(i, NUT) + below, finger + below, end + below], w, Color::BLACK.alpha(0.35));
        // Behind the nut it goes off into the dark.
        let (a, z) = (b.string(i, 0.0), b.string(i, NUT));
        let half = Pos::new(0.0, 0.5 * w);
        p.polygon_shaded(&[a - half, z - half, z + half, a + half], Shade::Along(a, z, still.alpha(0.0), still.alpha(0.78)));
        p.polyline(&[z, finger, end], w, still.alpha(0.78));
        if swing.amount > 0.0 {
            sounding(p, b, i, swing, struck, t);
        }
        if swing.flash() > 0.0 {
            light(p, b, i, swing, struck, t);
        }
    }
}

fn sounding(p: &mut Painter, b: &Board, i: usize, swing: &Swing, struck: f32, t: &Theme) {
    let from = b.x(swing.fret).min(BRIDGE - 60.0);
    let plucked = ((struck - from) / (BRIDGE - from)).clamp(0.12, 0.95);
    let round = (swing.age / 0.35).clamp(0.0, 1.0);
    let far = swing.amount * reach(b);
    let line = |by: f32| -> Vec<Pos> {
        (0..=PARTS)
            .map(|k| {
                let u = k as f32 / PARTS as f32;
                let at = on(b, i, swing, from + (BRIDGE - from) * u);
                Pos::new(at.x, at.y + far * by * shape(u, plucked, round))
            })
            .collect()
    };
    let color = if swing.dead { t.text_dim } else { t.accent };
    // Too fast to see: the light it leaves between the ends of its way, denser in the middle.
    for (by, alpha) in [(1.3, 0.13), (1.0, 0.27), (0.6, 0.36)] {
        let mut blur = line(by);
        blur.extend(line(-by).into_iter().rev());
        p.polygon(&blur, color.alpha(alpha * (0.45 + 0.55 * swing.amount)));
    }
    // One that only hums along with the others is hardly lit.
    let lit = (1.6 * swing.amount).min(1.0);
    let wire = line(swing.phase.sin());
    let w = width(b, i);
    p.polyline(&wire, w + 3.0, color.alpha(0.35 * lit));
    p.polyline(&wire, w, t.text.mix(color, 0.12).alpha(0.25 + 0.75 * lit));
}

/// What a stroke leaves: the whole string flares up, and two lights run from the hand to its ends.
fn light(p: &mut Painter, b: &Board, i: usize, swing: &Swing, struck: f32, t: &Theme) {
    let stop = b.x(swing.fret).min(BRIDGE - 60.0);
    let (flash, w) = (swing.flash(), width(b, i));
    p.line(on(b, i, swing, stop), b.string(i, BRIDGE), w + 1.0, t.text.alpha(0.55 * flash * flash));
    let way = swing.age * RUN;
    for (end, dir) in [(stop, -1.0f32), (BRIDGE, 1.0)] {
        // At the end it goes out.
        let past = way - (end - struck).abs();
        let flash = flash * (1.0 - past / 160.0).clamp(0.0, 1.0);
        let head = struck + dir * way.min((end - struck).abs());
        let tail = head - dir * TAIL.min((head - struck).abs());
        if (head - tail).abs() < 4.0 || flash <= 0.0 {
            continue;
        }
        let (from, to) = (on(b, i, swing, tail), on(b, i, swing, head));
        let thick = Pos::new(0.0, 0.5 * w + 2.0);
        let nose = Pos::new(to.x + dir * 9.0f32.min((end - head).abs()), to.y);
        let shade = Shade::Along(from, to, t.text.alpha(0.0), t.text.alpha(0.85 * flash));
        p.polygon_shaded(&[from, to - thick, nose, to + thick], shade);
        p.circle_shaded(to, 13.0, Shade::Around(to, (0.0, 13.0), t.text.alpha(0.6 * flash), t.accent.alpha(0.0)));
    }
    // Where it was struck.
    let at = on(b, i, swing, struck.max(stop + 20.0));
    let r = 0.5 * b.gap * (0.7 + 0.8 * (1.0 - flash));
    p.circle_shaded(at, r, Shade::Around(at, (0.0, r), t.text.alpha(0.75 * flash), t.accent.alpha(0.0)));
}

/// The fingers on the strings, with the notes they stop, and what is kept quiet.
pub fn fingers(ui: &mut Ui, b: &Board, m: &Motion, ctx: &Ctx, frets: bool) {
    if !ctx.playing {
        return;
    }
    let t = ui.theme;
    let held = |i: &usize| ctx.tel.strings[*i].held;
    let r = if b.count > 4 { 11.0 } else { 13.0 };
    for i in (0..b.count).filter(held) {
        let swing = &m.swings[i];
        let c = on(b, i, swing, b.finger(swing.fret, frets));
        // A hand that lies on it lets no note out of an open string.
        if swing.fret < 0.05 && ctx.tel.strings[i].damped > 0.5 {
            silent(&mut ui.p, c, t);
            continue;
        }
        let key = f32::from(b.kind.tuning()[i]) + (swing.fret + swing.bend).round();
        let name = note_name(key as u8);
        let style = Text::new(if b.count > 4 { 11.0 } else { 12.5 }, ctx.look.ink).bold().align(Align::Center);
        if swing.fret < 0.05 {
            ui.p.circle(c, r - 1.0, t.bg);
            ui.p.circle_stroke(c, r - 1.0, 1.8, t.accent);
            ui.p.text(c, name, Text { color: t.text, ..style });
            continue;
        }
        // The way it came, in a slide.
        let from = b.string(i, b.finger(swing.trail, frets));
        if (from.x - c.x).abs() > 3.0 {
            let shade = Shade::Along(from, c, t.accent.alpha(0.0), t.accent.alpha(0.75));
            let over = 0.7 * r;
            ui.p.polygon_shaded(
                &[from, Pos::new(c.x, c.y - over), Pos::new(c.x, c.y + over)], shade,
            );
        }
        let flash = swing.flash();
        if swing.amount > 0.0 || flash > 0.0 {
            let glow = r + 5.0 + 7.0 * flash;
            ui.p.circle_shaded(c, glow, Shade::Around(c, (0.6 * r, glow), t.accent.alpha(0.55), t.accent.alpha(0.0)));
        }
        ui.p.circle(c, r, t.accent.mix(Color::WHITE, 0.45 * flash));
        ui.p.text(c, name, style);
    }
    // Strings a guitarist keeps quiet.
    if b.kind.is_guitar() && (0..b.count).filter(held).count() > 1 {
        for i in (0..b.count).filter(|i| !held(i)) {
            silent(&mut ui.p, b.string(i, b.finger(0.0, frets)), t);
        }
    }
}

/// A cross on a string that is kept quiet.
fn silent(p: &mut Painter, at: Pos, t: &Theme) {
    p.circle(at, 7.0, t.bg);
    widgets::cross(p, at, 3.2, t.text_dim);
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::kind::MAX_STRINGS;
    use string_engine::Kind;

    fn bent(leads: usize, bend: f32, crowd: bool) -> Swing {
        let mut swing = Swing::default();
        (swing.fret, swing.leads, swing.bend, swing.crowd) = (7.0, leads, bend, crowd);
        swing
    }

    #[test]
    fn bent_strings_stay_on_the_neck_and_do_not_meet() {
        for kind in Kind::INSTRUMENTS {
            let b = Board::new(kind, Rect::new(0.0, 52.0, 1240.0, 300.0));
            for (leads, bend) in (0..MAX_STRINGS).flat_map(|i| [-24.0, -1.0, -0.2, 0.2, 2.0, 24.0].map(|bend| (i, bend))) {
                let at = |i: usize| on(&b, i, &bent(leads, bend, true), b.x(7.0));
                assert!((1..b.count).all(|i| at(i).y < at(i - 1).y - 0.5 * b.gap));
                let neck = b.strings();
                assert!((0..b.count).all(|i| neck.y < at(i).y && at(i).y < neck.bottom()), "{kind:?} {leads} {bend}");
                // One alone goes toward the middle.
                let own = bent(leads.min(b.count - 1), bend, false);
                let y = on(&b, own.leads, &own, b.x(7.0)).y;
                assert!(b.strings().y < y && y < b.strings().bottom(), "{kind:?} {leads} {bend}");
                assert_eq!((y - b.mid).abs() < (b.y(own.leads, b.x(7.0)) - b.mid).abs(), bend > 0.0, "{kind:?} {leads} {bend}");
            }
        }
    }

    #[test]
    fn a_plucked_string_is_still_at_both_ends_and_widest_where_it_was_plucked() {
        for round in [0.0, 0.5, 1.0] {
            assert!(shape(0.0, 0.8, round).abs() < 1e-5 && shape(1.0, 0.8, round).abs() < 1e-5);
        }
        assert!((shape(0.8, 0.8, 0.0) - 1.0).abs() < 1e-5 && (shape(0.5, 0.8, 1.0) - 1.0).abs() < 1e-5);
    }
}
