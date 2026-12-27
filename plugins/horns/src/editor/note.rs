//! One note as the chosen player plays it: a band whose height is the pitch and whose thickness is
//! the breath, computed by the very functions that play it, with a handle wherever there is
//! something to shape.

use super::{draw_handle, Editor, COLORS};
use horns_engine::gesture::{self, Lead, Moment, Style};
use horns_engine::params::{play, player, sect, section, Articulation};
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

/// Points along the band.
const POINTS: usize = 260;
/// Velocity of the note drawn.
const VELOCITY: f32 = 0.8;

/// Moving along a line on the screen sets a parameter: from the pixel of its lowest value to that
/// of its highest.
#[derive(Clone, Copy, Debug)]
struct Way {
    index: usize,
    from: f32,
    to: f32,
}

#[derive(Clone, Debug)]
struct Handle {
    at: Pos,
    x: Option<Way>,
    y: Option<Way>,
    hint: &'static str,
}

/// The drawing of one note: where in time each place from left to right is, and the handles.
struct Sketch {
    /// Pixels and the seconds they stand for.
    knots: Vec<(f32, f32)>,
    /// When the key is let go, in seconds.
    let_go: Option<f32>,
    /// Pixels per semitone of the bend, and per cent of the vibrato.
    bend: f32,
    vibrato: f32,
    handles: Vec<Handle>,
}

fn time_at(knots: &[(f32, f32)], x: f32) -> f32 {
    let i = knots.windows(2).position(|w| x <= w[1].0).unwrap_or(knots.len() - 2);
    let ((x0, t0), (x1, t1)) = (knots[i], knots[i + 1]);
    t0 + (t1 - t0) * ((x - x0) / (x1 - x0).max(0.01)).clamp(0.0, 1.0)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Lays the note out in `area`, with the pitch of the key at height `middle`.
fn sketch(area: Rect, middle: f32, who: usize, how: Articulation, style: &Style, lead: &Lead, place: &dyn Fn(usize) -> f32) -> Sketch {
    let (left, right) = (area.x, area.right());
    let at = |share: f32| mix(left, right, share);
    let p = |offset| player(who, offset);
    let s = |offset| section(offset);
    let mut handles = Vec::new();
    let mut handle = |at: Pos, x: Option<Way>, y: Option<Way>, hint| handles.push(Handle { at, x, y, hint });
    let across = |index, from, to| Way { index, from, to };
    let put = |w: Way| mix(w.from, w.to, place(w.index));

    // Every note begins with the tongue.
    let tongue = across(p(play::TONGUE), middle - 16.0, area.y + 12.0);
    handle(Pos::new(left, put(tongue)), None, Some(tongue), "Tongue: how hard the note is struck. Drag up and down.");

    let (mut bend, mut vibrato) = (0.0, 0.0);
    let (knots, let_go);
    match how {
        Articulation::Fall | Articulation::Doit => {
            let down = how == Articulation::Fall;
            let (depth, time) = if down { (p(play::FALL), p(play::FALL_TIME)) } else { (p(play::DOIT), p(play::DOIT_TIME)) };
            let gone = at(0.34);
            let x = across(time, at(0.42), right);
            let y = if down { across(depth, middle + 14.0, area.bottom() - 6.0) } else { across(depth, middle - 14.0, area.y + 6.0) };
            let end = Pos::new(put(x), put(y));
            let (semitones, seconds) = if down { (-style.fall, style.fall_time) } else { (style.doit, style.doit_time) };
            bend = (end.y - middle) / semitones;
            let_go = Some(0.4);
            knots = vec![(left, 0.0), (gone, 0.4), (end.x, 0.4 + seconds)];
            let hint = if down { "The fall: how far the pitch drops after the note, and how long it takes." } else { "The doit: how far the pitch rises after the note, and how long it takes." };
            handle(end, Some(x), Some(y), hint);
        }
        Articulation::Scoop => {
            let y = across(p(play::SCOOP), middle + 14.0, area.bottom() - 6.0);
            let x = across(p(play::SCOOP_TIME), at(0.1), at(0.7));
            bend = -(put(y) - middle) / style.scoop;
            let there = put(x);
            let_go = None;
            knots = vec![(left, 0.0), (there, style.scoop_time), (right, style.scoop_time + 0.25)];
            handle(Pos::new(left, put(y)), None, Some(y), "How far below the note the scoop starts.");
            handle(Pos::new(there, middle), Some(x), None, "When the scoop arrives at the note.");
        }
        Articulation::Shake => {
            let y = across(p(play::SHAKE), middle - 12.0, area.y + 6.0);
            let x = across(p(play::SHAKE_RATE), at(0.75), at(0.2));
            bend = (put(y) - middle) / style.shake;
            // As many turns as fit: the first crest is at the handle.
            let crest = 0.07 + 0.5 / style.shake_rate;
            let_go = None;
            knots = vec![(left, 0.0), (at(0.08), 0.07), (put(x), crest), (right, crest + (right - put(x)) / (put(x) - at(0.08)) * (crest - 0.07))];
            handle(Pos::new(put(x), put(y)), Some(x), Some(y), "The shake: up for wider, left for faster.");
        }
        Articulation::Stab => {
            let x = across(s(sect::STAB), at(0.08), at(0.92));
            let_go = None;
            knots = vec![(left, 0.0), (put(x), lead.stab), (right, lead.stab + 0.05)];
            handle(Pos::new(put(x), middle), Some(x), None, "How long a stab sounds, however long the key is held.");
        }
        Articulation::Swell => {
            let x = across(s(sect::SWELL_TIME), at(0.3), right);
            let y = across(s(sect::SWELL_DIP), middle - 52.0, middle - 8.0);
            let_go = None;
            knots = vec![(left, 0.0), (at(0.16), 0.16), (put(x), 0.16 + lead.swell_time)];
            handle(Pos::new(at(0.16), put(y)), None, Some(y), "How far the swell drops after its attack.");
            handle(Pos::new(put(x), middle), Some(x), None, "How long the crescendo takes.");
        }
        Articulation::Plain | Articulation::Accent | Articulation::Growl => {
            let held = style.vib_delay + 1.1;
            let start = across(p(play::VIB_DELAY), at(0.1), at(0.5));
            let y = across(p(play::VIB_DEPTH), middle, area.y + 10.0);
            let release = across(p(play::RELEASE), at(0.84), right);
            vibrato = (put(y) - middle) / style.vib_depth.max(0.01);
            let_go = Some(held);
            knots = vec![(left, 0.0), (put(start), style.vib_delay), (at(0.82), held), (put(release), held + style.release)];
            if how == Articulation::Growl {
                let (rate, depth) = (across(p(play::GROWL_RATE), at(0.5), at(0.12)), across(p(play::GROWL), middle + 14.0, area.bottom() - 10.0));
                handle(Pos::new(put(rate), put(depth)), Some(rate), Some(depth), "The growl: down for rougher, left for faster.");
            }
            handle(Pos::new(put(start), put(y)), Some(start), Some(y), "The vibrato: when it comes in, and how deep it goes.");
            handle(Pos::new(put(release), middle), Some(release), None, "How long the breath takes to stop.");
        }
    }
    Sketch { knots, let_go, bend, vibrato, handles }
}

impl Editor {
    pub(super) fn note_card(&mut self, ui: &mut Ui, area: Rect) {
        ui.panel(area);
        let mut body = area.inset(10.0);
        let color = COLORS[self.chosen];
        self.tabs(ui, section(sect::ARTICULATION), body.take_top(24.0), color);
        body.take_top(8.0);
        ui.well(body);
        let inner = body.inset_xy(26.0, 10.0);
        let middle = inner.y + 0.46 * inner.h;
        let who = self.chosen;
        let how = self.lead().articulation;

        let lay = |this: &Self| sketch(inner, middle, who, how, &this.style(who), &this.lead(), &|index| this.place(index));
        let handles = lay(self).handles;
        let mut active = None;
        // The last ones lie on top.
        for (i, handle) in handles.iter().enumerate().rev() {
            let rect = Rect::new(handle.at.x - 13.0, handle.at.y - 13.0, 26.0, 26.0);
            let it = ui.interact(Ui::id_n(Ui::id_n(Ui::id("note"), how as usize), i), rect);
            for (way, mouse, delta) in [(handle.x, ui.input.mouse.x, it.delta.x), (handle.y, ui.input.mouse.y, it.delta.y)] {
                let Some(way) = way else { continue };
                if it.pressed {
                    self.grab(way.index);
                }
                if it.pressed && it.double {
                    self.turn(way.index, Self::spec(way.index).default);
                } else if it.held && delta != 0.0 {
                    self.turn(way.index, Self::spec(way.index).from_normalized(((mouse - way.from) / (way.to - way.from)).clamp(0.0, 1.0)));
                }
            }
            if it.hovered || it.held {
                active = Some(i);
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.held {
                let said: Vec<String> = [handle.x, handle.y].into_iter().flatten().map(|w| format!("{} {}", Self::spec(w.index).name, self.text(w.index))).collect();
                self.hint = said.join("  \u{b7}  ");
            }
            self.hover(ui, rect, handle.hint);
        }
        self.hover(ui, body, "One note of this player: height is pitch, thickness is breath. The list above says how the next notes are played.");

        let now = lay(self);
        ui.p.hline(inner.x - 14.0, inner.right() + 14.0, middle, ui.theme.border);
        self.draw_note(ui, inner, middle, how, &now);
        for (i, handle) in now.handles.iter().enumerate() {
            draw_handle(ui, handle.at, color, active == Some(i));
        }
        // The rest of what vibrato is, where there is room for it.
        if now.vibrato != 0.0 {
            let rate = player(who, play::VIB_RATE);
            let rect = Rect::new(body.right() - 190.0, body.y + 6.0, 178.0, 30.0);
            self.slider(ui, rate, rect, "Vibrato rate", color);
        }
    }

    fn draw_note(&self, ui: &mut Ui, area: Rect, middle: f32, how: Articulation, sketch: &Sketch) {
        let who = self.chosen;
        let (style, lead, color) = (self.style(who), self.lead(), COLORS[who]);
        let (x0, x1) = (sketch.knots[0].0, sketch.knots[sketch.knots.len() - 1].0);
        let force = style.force(VELOCITY);
        let (mut upper, mut lower) = (Vec::with_capacity(2 * POINTS), Vec::with_capacity(POINTS));
        let mut line = Vec::with_capacity(POINTS);
        for i in 0..POINTS {
            let x = mix(x0, x1, i as f32 / (POINTS - 1) as f32);
            let age = time_at(&sketch.knots, x);
            let moment = Moment { age, let_go: sketch.let_go.filter(|t| age > *t).map(|t| age - t) };
            let breath = gesture::breath(how, &style, &lead, moment);
            let mut thick = (force + breath.add).clamp(0.03, 1.1) * breath.press;
            if how == Articulation::Growl {
                // Drawn slower than it is, or it would be a grey smear.
                let turn = (std::f32::consts::TAU * (style.growl_rate.sqrt() * 3.0) * age).sin();
                thick *= 1.0 - 0.45 * style.growl * (1.0 + turn);
            }
            let come = gesture::vibrato(how, &style, moment);
            let wave = come * style.vib_depth * (std::f32::consts::TAU * style.vib_rate * age).sin();
            let y = middle + sketch.bend * gesture::bend(how, &style, moment) + sketch.vibrato * wave;
            let y = y.clamp(area.y - 6.0, area.bottom() + 6.0);
            let half = 1.0 + 0.17 * area.h * thick;
            line.push(Pos::new(x, y));
            upper.push(Pos::new(x, y - half));
            lower.push(Pos::new(x, y + half));
        }
        upper.extend(lower.into_iter().rev());
        ui.p.polygon_gradient(&upper, (area.y, area.bottom()), color.alpha(0.55), color.alpha(0.22));
        ui.p.polyline(&line, 1.5, color.mix(ui.theme.text, 0.35));
        let style = Text::new(10.0, ui.theme.text_faint);
        ui.p.text(Pos::new(area.right() + 14.0, middle - 6.0), "the note", style.align(Align::Right));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horns_engine::params::{defaults, table, PLAYERS};

    const AREA: Rect = Rect::new(48.0, 360.0, 944.0, 190.0);

    fn lay(who: usize, how: Articulation, values: &horns_engine::params::Values) -> Sketch {
        let place = |index: usize| table()[index].spec.to_normalized(values[index]);
        sketch(AREA, 447.0, who, how, &Style::read(values, who), &Lead::read(values), &place)
    }

    /// At every end of every parameter the drawing stays in its frame and time runs to the right.
    #[test]
    fn every_sketch_stays_in_its_frame() {
        for who in 0..PLAYERS {
            for how in Articulation::ALL {
                for n in [0.0, 0.5, 1.0] {
                    let values = std::array::from_fn(|i| table()[i].spec.from_normalized(n));
                    let s = lay(who, how, &values);
                    for h in &s.handles {
                        assert!(AREA.inset(-0.5).contains(h.at), "{how:?} at {n}: {:?}", h.at);
                    }
                    assert!(s.knots.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1), "{how:?} at {n}: {:?}", s.knots);
                    assert!(s.bend.is_finite() && s.vibrato.is_finite());
                }
            }
        }
    }

    /// Breaks when a handle no longer sits where the parameter puts the shape.
    #[test]
    fn the_fall_ends_at_its_handle() {
        let mut values = defaults();
        values[player(2, play::FALL)] = 12.0;
        let s = lay(2, Articulation::Fall, &values);
        let end = &s.handles[1];
        assert_eq!(end.at.x, s.knots[2].0);
        let style = Style::read(&values, 2);
        let last = Moment { age: s.knots[2].1, let_go: Some(style.fall_time) };
        assert!((447.0 + s.bend * gesture::bend(Articulation::Fall, &style, last) - end.at.y).abs() < 0.01);
        let way = end.y.unwrap();
        let back = table()[way.index].spec.from_normalized((end.at.y - way.from) / (way.to - way.from));
        assert!((back - 12.0).abs() < 1e-3, "dragging it nowhere changes nothing: {back}");
    }

    #[test]
    fn time_runs_between_the_knots() {
        let knots = [(0.0, 0.0), (10.0, 1.0), (30.0, 2.0)];
        assert_eq!([0.0, 5.0, 10.0, 20.0, 99.0].map(|x| time_at(&knots, x)), [0.0, 0.5, 1.0, 1.5, 2.0]);
    }
}
