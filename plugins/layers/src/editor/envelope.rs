//! The envelopes: breakpoints dragged on the picture, with the parts that repeat in two lanes above
//! them, and the plain attack, decay, sustain, release.

use super::parts::{bar, color, Look};
use super::{Drag, Editor, GAP};
use layers_engine::envelope::{FILTER_RANGE, MAX_TIME, PITCH_RANGE, POINTS};
use layers_engine::params::{ATTACK, DECAY, MOD_ATTACK, MOD_DECAY, MOD_PITCH, RELEASE, SUSTAIN, VELOCITY};
use layers_engine::{Adsr, Envelope, Envelopes, Layer, Point, Unit};
use plugin_kit::Edit;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// What the panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Volume,
    Pan,
    Pitch,
    Filter,
    /// Attack to release, and the short envelope.
    Quick,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Handle {
    Point(usize),
    /// The way from this point to the next, and the curve it had.
    Bend(usize, f32),
    /// A new part that repeats, from this point on: while the key is down, or as long as the note.
    Sustain(usize),
    Loop(usize),
}

const TABS: [(Tab, &str); 5] =
    [(Tab::Volume, "Volume"), (Tab::Pan, "Pan"), (Tab::Pitch, "Pitch"), (Tab::Filter, "Filter"), (Tab::Quick, "ADSR")];
/// How near a point or a line has to be to be taken hold of.
const REACH: f32 = 8.0;
/// Height of the two lanes.
const LANE: f32 = 13.0;
/// Share of the width that each stage of the plain envelope takes at its longest.
const STAGE: f32 = 0.28;
const ADSR: [usize; 4] = [ATTACK, DECAY, SUSTAIN, RELEASE];

impl Tab {
    fn of(self, all: &Envelopes) -> &Envelope {
        match self {
            Tab::Pan => &all.pan,
            Tab::Pitch => &all.pitch,
            Tab::Filter => &all.filter,
            _ => &all.volume,
        }
    }

    fn of_mut(self, all: &mut Envelopes) -> &mut Envelope {
        match self {
            Tab::Pan => &mut all.pan,
            Tab::Pitch => &mut all.pitch,
            Tab::Filter => &mut all.filter,
            _ => &mut all.volume,
        }
    }

    /// The values at the bottom and the top of the picture: for pitch and cutoff no more than the
    /// envelope needs, with room to go on.
    fn range(self, e: &Envelope) -> [f32; 2] {
        let most = e.points.iter().fold(0.0f32, |m, p| m.max(p.value.abs()));
        let fit = |steps: &[f32], all: f32| steps.iter().copied().find(|s| *s > most).unwrap_or(all);
        match self {
            Tab::Volume | Tab::Quick => [0.0, 1.0],
            Tab::Pan => [-1.0, 1.0],
            Tab::Pitch => [-fit(&[13.0, 25.0, 49.0], PITCH_RANGE), fit(&[13.0, 25.0, 49.0], PITCH_RANGE)],
            Tab::Filter => [-fit(&[4.1], FILTER_RANGE), fit(&[4.1], FILTER_RANGE)],
        }
    }

    fn text(self, v: f32) -> String {
        match self {
            Tab::Volume | Tab::Quick => format!("{:.0} %", v * 100.0),
            Tab::Pan => format!("{:+.0}", v * 100.0),
            Tab::Pitch => format!("{v:+.2} st"),
            Tab::Filter => format!("{v:+.2} oct"),
        }
    }

    /// What an envelope is when it is first switched on: something to hold for the volume, and nothing
    /// changed for the others.
    fn start(self) -> Envelope {
        if self == Tab::Volume {
            Envelope::new(&[Point::new(0.0, 0.0), Point::new(0.01, 1.0), Point::curved(0.3, 0.6, -0.4), Point::new(1.0, 0.0)]).with_sustain(2, 2)
        } else {
            Envelope::new(&[Point::new(0.0, 0.0), Point::new(0.5, 0.0)])
        }
    }
}

/// The picture: times and values on the screen.
#[derive(Clone, Copy)]
struct Scale {
    r: Rect,
    span: f32,
    range: [f32; 2],
}

impl Scale {
    fn at(&self, time: f32, value: f32) -> Pos {
        let [lo, hi] = self.range;
        Pos::new(self.r.x + time / self.span * self.r.w, self.r.bottom() - (value - lo) / (hi - lo) * self.r.h)
    }

    fn time(&self, x: f32) -> f32 {
        ((x - self.r.x) / self.r.w * self.span).max(0.0)
    }

    fn value(&self, y: f32) -> f32 {
        let [lo, hi] = self.range;
        (lo + (self.r.bottom() - y) / self.r.h * (hi - lo)).clamp(lo, hi)
    }

    /// The point nearest to `x`.
    fn nearest(&self, e: &Envelope, x: f32) -> Option<usize> {
        let far = |i: &usize| (self.at(e.points[*i].time, 0.0).x - x).abs();
        (0..e.points.len()).min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// What of the line is under `at`.
    fn handle(&self, e: &Envelope, at: Pos) -> Option<Handle> {
        let far = |i: &usize| self.at(e.points[*i].time, e.points[*i].value).distance(at);
        // Of two on one spot the later one: it can go on to the right.
        let point = (0..e.points.len()).rev().min_by(|a, b| far(a).total_cmp(&far(b))).filter(|i| far(i) <= REACH);
        if let Some(i) = point {
            return Some(Handle::Point(i));
        }
        let time = self.time(at.x);
        let i = e.points.iter().rposition(|p| p.time <= time).filter(|i| i + 1 < e.points.len())?;
        let line = self.at(time, e.value(f64::from(time)) as f32);
        ((line.y - at.y).abs() <= REACH && e.points[i].value != e.points[i + 1].value).then_some(Handle::Bend(i, e.points[i].curve))
    }
}

/// How much time the picture shows: all of the envelope and room to make it longer.
fn span(e: &Envelope) -> f32 {
    (e.length() as f32 * 1.3).clamp(0.05, MAX_TIME)
}

/// The next step of 1, 2 or 5 that divides `span` into no more than eight.
fn grid(span: f32) -> f32 {
    let base = 10f32.powf((span / 8.0).log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|k| k * base).find(|s| span / s <= 8.0).unwrap_or(span)
}

/// Puts point `i` at `time` and `value`, between its neighbours. The first one stays at the start.
fn move_point(e: &mut Envelope, i: usize, time: f32, value: f32) {
    let low = if i == 0 { 0.0 } else { e.points[i - 1].time };
    let high = if i == 0 { 0.0 } else { e.points.get(i + 1).map_or(MAX_TIME, |p| p.time) };
    if let Some(p) = e.points.get_mut(i) {
        (p.time, p.value) = (time.clamp(low, high), value);
    }
}

/// Adds a point where there is none yet; the parts that repeat keep the points they had.
fn add_point(e: &mut Envelope, time: f32, value: f32) {
    if e.points.len() >= POINTS {
        return;
    }
    let at = e.points.iter().position(|p| p.time > time).unwrap_or(e.points.len());
    e.points.insert(at, Point::new(time, value));
    for i in e.sustain.iter_mut().chain(&mut e.repeat).flatten() {
        *i += usize::from(*i >= at);
    }
}

/// Takes a point away, and what repeated from there and back to it.
fn remove_point(e: &mut Envelope, i: usize) {
    if e.points.len() < 2 || i >= e.points.len() {
        return;
    }
    e.points.remove(i);
    if i == 0 {
        e.points[0].time = 0.0;
    }
    for span in [&mut e.sustain, &mut e.repeat] {
        *span = span.filter(|s| *s != [i, i]).map(|s| s.map(|k| k - usize::from(k > i)));
    }
}

impl Editor {
    pub(super) fn envelopes(&mut self, ui: &mut Ui, area: Rect, index: usize, layer: &Layer) {
        ui.panel(area);
        let mut inner = area.inset(8.0);
        let mut bar = inner.take_top(22.0);
        for (tab, label) in TABS {
            if ui.button_ex(Ui::id("tab") ^ Ui::id(label), bar.take_left(58.0), label, self.tab == tab, ui.theme.accent) {
                self.tab = tab;
            }
            bar.take_left(2.0);
        }
        inner.take_top(6.0);
        let switch = bar.take_right(82.0);
        if self.tab == Tab::Quick {
            if self.own_switch(ui, switch, "own-adsr", layer.adsr.is_some()) {
                let shared = crate::params::controls(&self.core.params).adsr;
                self.core.edit_layer(index, |l| l.adsr = if l.adsr.is_some() { None } else { Some(shared) });
            }
            self.quick(ui, inner, index, layer);
            return;
        }
        if self.own_switch(ui, switch, "own-envelopes", layer.envelopes.is_some()) {
            let shared = self.core.instrument().envelopes.clone();
            self.core.edit_layer(index, |l| l.envelopes = if l.envelopes.is_some() { None } else { Some(shared) });
        }
        let instrument = self.core.instrument();
        let own = layer.envelopes.is_some();
        let all = layer.envelopes.as_ref().unwrap_or(&instrument.envelopes);
        let row = inner.take_bottom(22.0);
        inner.take_bottom(6.0);
        self.envelope_settings(ui, row, index, own, all);
        let ink = if own { color(index) } else { ui.theme.accent2 };
        self.breakpoints(ui, inner, index, own, self.tab.of(all), ink);
    }

    /// Changes the envelopes shown: the layer's own, or those all share.
    fn edit_envelopes(&self, index: usize, own: bool, change: impl FnOnce(&mut Envelopes)) {
        self.core.edit(|i| {
            let all = if own { i.layers.get_mut(index).and_then(|l| l.envelopes.as_mut()) } else { Some(&mut i.envelopes) };
            if let Some(all) = all {
                change(all);
            }
        });
    }

    fn edit_envelope(&self, index: usize, own: bool, change: impl FnOnce(&mut Envelope)) {
        let tab = self.tab;
        self.edit_envelopes(index, own, |all| change(tab.of_mut(all)));
    }

    /// Switches it on, with something to begin with, or off.
    fn switch_envelope(&self, index: usize, own: bool) {
        let tab = self.tab;
        self.edit_envelope(index, own, |e| {
            if e.points.is_empty() {
                *e = tab.start();
            } else {
                e.on = !e.on;
            }
        });
    }

    fn envelope_settings(&mut self, ui: &mut Ui, mut row: Rect, index: usize, own: bool, all: &Envelopes) {
        let e = self.tab.of(all);
        if ui.button_ex(Ui::id("envelope-on"), row.take_left(44.0), if e.is_on() { "On" } else { "Off" }, e.is_on(), ui.theme.accent) {
            self.switch_envelope(index, own);
        }
        row.take_left(GAP);
        const UNITS: [&str; 2] = ["Seconds", "Beats"];
        if let Some(i) = ui.dropdown(Ui::id("envelope-unit"), row.take_left(92.0), &UNITS, usize::from(e.unit == Unit::Beats)) {
            self.edit_envelope(index, own, |e| e.unit = if i == 1 { Unit::Beats } else { Unit::Seconds });
        }
        // The fade-out is one for all of them, up to ten of its unit, finer at the short end.
        let fade = row.take_right(190.0);
        let (now, beats) = (all.fade_out, all.fade_unit == Unit::Beats);
        let mut fade = fade;
        if ui.button(Ui::id("fade-unit"), fade.take_right(24.0), if beats { "b" } else { "s" }) {
            self.edit_envelopes(index, own, |all| all.fade_unit = if beats { Unit::Seconds } else { Unit::Beats });
        }
        fade.take_right(2.0);
        let text = if now > 0.0 { format!("{now:.2}") } else { "none".to_owned() };
        let look = Look { label: "Fade after key up", text: &text, bipolar: false };
        let slide = bar(ui, &mut self.grab, Ui::id("fade-out"), fade, f64::from(now / 10.0).sqrt(), 0.0, look);
        if slide.began {
            self.core.begin_gesture();
        }
        if let Some(v) = slide.value {
            self.edit_envelopes(index, own, |all| all.fade_out = (v * v * 10.0) as f32);
        }
        if slide.ended {
            self.core.end_gesture();
        }
    }

    fn breakpoints(&mut self, ui: &mut Ui, area: Rect, index: usize, own: bool, e: &Envelope, ink: Color) {
        let theme = ui.theme;
        ui.p.rect(area, theme.well);
        let id = Ui::id("envelope");
        let it = ui.interact(id, area);
        if !e.is_on() {
            let text = Text::new(theme.font, theme.text_dim).align(Align::Center);
            ui.p.text_in(area, "Click for an envelope", text);
            if it.clicked {
                self.switch_envelope(index, own);
            }
            return;
        }
        let mouse = ui.input.mouse;
        let mut graph = area.inset_xy(10.0, 4.0);
        let lanes = [graph.take_top(LANE), graph.take_top(LANE)];
        graph.take_top(4.0);
        graph.take_bottom(12.0);
        // The scale stands still while something is dragged on it.
        if !matches!(self.drag, Drag::Envelope(_)) {
            (self.span, self.reach) = (span(e), self.tab.range(e));
        }
        let s = Scale { r: graph, span: self.span, range: self.reach };
        self.envelope_picture(ui, &s, area, e, ink);
        for (lane, part, name, c) in [(lanes[0], e.sustain, "while held", theme.accent), (lanes[1], e.repeat, "loop", theme.accent2)] {
            ui.p.rect(lane, theme.control.alpha(0.5));
            if let Some([a, b]) = part {
                let [a, b] = [a, b].map(|i| e.points.get(i).map_or(graph.x, |p| s.at(p.time, 0.0).x.min(graph.right())));
                ui.p.rect(Rect::new(a, graph.y, b - a, graph.h), c.alpha(0.08));
                ui.p.vline(a, lane.y, graph.bottom(), c.alpha(0.5));
                ui.p.vline(b, lane.y, graph.bottom(), c.alpha(0.5));
                ui.p.rrect(Rect::new(a - 4.0, lane.y + 1.0, b - a + 8.0, lane.h - 2.0), 3.0, c.alpha(0.8));
            }
            let ink = if part.is_some() { theme.text_dim } else { theme.text_faint };
            ui.p.text_in(lane.inset_xy(4.0, 0.0), name, Text::new(10.0, ink).align(Align::Right));
        }
        let lane = lanes.iter().position(|l| mouse.y >= l.y && mouse.y < l.bottom());
        let under = if lane.is_none() { s.handle(e, mouse) } else { None };
        let held = if let Drag::Envelope(handle) = self.drag { Some(handle) } else { None };
        for (i, p) in e.points.iter().enumerate() {
            let lit = held.or(under) == Some(Handle::Point(i));
            let at = s.at(p.time, p.value);
            ui.p.circle(at, if lit { 6.0 } else { 4.5 }, theme.well);
            ui.p.circle(at, if lit { 4.6 } else { 3.2 }, if lit { Color::WHITE } else { ink });
        }
        if it.hovered || it.held {
            let cursor = match held.or(under) {
                Some(Handle::Point(_)) => MouseCursor::Move,
                Some(Handle::Bend(..)) => MouseCursor::NsResize,
                Some(_) => MouseCursor::EwResize,
                None if lane.is_some() => MouseCursor::EwResize,
                None => MouseCursor::Crosshair,
            };
            ui.set_cursor(cursor);
            self.envelope_hint(ui, area, e, held.or(under), lane);
        }
        if it.right_pressed {
            match (lane, under) {
                (Some(0), _) => self.edit_envelope(index, own, |e| e.sustain = None),
                (Some(_), _) => self.edit_envelope(index, own, |e| e.repeat = None),
                (None, Some(Handle::Point(i))) => self.edit_envelope(index, own, |e| remove_point(e, i)),
                (None, Some(Handle::Bend(i, _))) => self.edit_envelope(index, own, |e| e.points[i].curve = 0.0),
                _ => {}
            }
            return;
        }
        if it.pressed {
            self.core.begin_gesture();
            let on_lane = lane.and_then(|k| s.nearest(e, mouse.x).map(|i| if k == 0 { Handle::Sustain(i) } else { Handle::Loop(i) }));
            let (time, value) = self.place_point(ui, &s, mouse, e.unit);
            if let Some(handle) = on_lane.or(under.filter(|h| !it.double || matches!(h, Handle::Point(_)))) {
                self.drag = Drag::Envelope(handle);
            } else if it.double {
                self.edit_envelope(index, own, |e| add_point(e, time, value));
            }
        }
        if let (true, Drag::Envelope(handle)) = (it.held, self.drag) {
            let moved = it.delta.x != 0.0 || it.delta.y != 0.0;
            let (time, value) = self.place_point(ui, &s, mouse, e.unit);
            let to = s.nearest(e, mouse.x).unwrap_or(0);
            self.edit_envelope(index, own, |e| match handle {
                Handle::Point(i) if moved => move_point(e, i, time, value),
                Handle::Bend(i, was) if moved => {
                    // The line goes where the hand pulls it, whichever way it runs.
                    let rises = e.points.get(i + 1).is_some_and(|b| b.value > e.points[i].value);
                    let by = it.from_press.y / 80.0;
                    e.points[i].curve = (was + if rises { by } else { -by }).clamp(-1.0, 1.0);
                }
                Handle::Sustain(from) => e.sustain = Some([from.min(to), from.max(to)]),
                Handle::Loop(from) => e.repeat = Some([from.min(to), from.max(to)]),
                _ => {}
            });
        }
    }

    /// The time and value under the pointer: whole semitones and sixteenths unless Shift is down.
    fn place_point(&self, ui: &Ui, s: &Scale, at: Pos, unit: Unit) -> (f32, f32) {
        let (mut time, mut value) = (s.time(at.x.min(s.r.right())), s.value(at.y));
        if !ui.input.shift {
            if unit == Unit::Beats {
                time = (time * 4.0).round() / 4.0;
            }
            if self.tab == Tab::Pitch {
                value = value.round();
            }
        }
        (time, value)
    }

    fn envelope_picture(&self, ui: &mut Ui, s: &Scale, area: Rect, e: &Envelope, ink: Color) {
        let (theme, r) = (ui.theme, s.r);
        let step = grid(s.span);
        for k in 0..=(s.span / step) as usize {
            let time = k as f32 * step;
            let x = s.at(time, 0.0).x;
            ui.p.vline(x, r.y, r.bottom(), theme.border.alpha(0.6));
            let label = if step < 0.01 { format!("{time:.3}") } else if step < 1.0 { format!("{time:.2}") } else { format!("{time:.0}") };
            if x < r.right() - 16.0 {
                ui.p.text(Pos::new(x + 2.0, area.bottom() - 7.0), &label, Text::new(9.0, theme.text_faint));
            }
        }
        let zero = s.at(0.0, 0.0).y;
        ui.p.hline(r.x, r.right(), zero, theme.border);
        let mut line = vec![Pos::new(r.x, s.at(0.0, e.points[0].value).y)];
        for (a, b) in e.points.iter().zip(&e.points[1..]) {
            let steps = if a.curve == 0.0 { 1 } else { 24 };
            line.extend((0..steps).map(|k| {
                let t = k as f32 / steps as f32;
                let y = layers_engine::envelope::bend(f64::from(t), f64::from(a.curve)) as f32;
                s.at(a.time + (b.time - a.time) * t, a.value + (b.value - a.value) * y)
            }));
        }
        let last = e.points[e.points.len() - 1];
        line.push(s.at(last.time, last.value));
        line.push(Pos::new(r.right().max(s.at(last.time, 0.0).x), s.at(0.0, last.value).y));
        let mut fill = line.clone();
        fill.push(Pos::new(line[line.len() - 1].x, zero));
        fill.push(Pos::new(r.x, zero));
        ui.p.clipped(area, |p| {
            p.polygon(&fill, ink.alpha(0.16));
            p.polyline(&line, 2.0, ink);
        });
    }

    fn envelope_hint(&self, ui: &mut Ui, area: Rect, e: &Envelope, handle: Option<Handle>, lane: Option<usize>) {
        let unit = if e.unit == Unit::Beats { "beats" } else { "s" };
        let text = match (handle, lane) {
            (Some(Handle::Point(i)), _) => match e.points.get(i) {
                Some(p) => format!("{:.3} {unit}, {}", p.time, self.tab.text(p.value)),
                None => return,
            },
            (Some(Handle::Bend(..)), _) => "Drag to bend, right-click for a straight line".to_owned(),
            (_, Some(0)) => "Drag from point to point: repeats while the key is down".to_owned(),
            (_, Some(_)) => "Drag from point to point: repeats as long as the note sounds".to_owned(),
            _ => "Double-click for a point, right-click takes one away".to_owned(),
        };
        let line = area.inset_xy(12.0, 14.0).take_bottom(13.0);
        ui.p.text_in(line, &text, Text::new(10.0, ui.theme.text_dim).align(Align::Right));
    }

    // ---- attack, decay, sustain, release --------------------------------------------------------

    /// Where the four stand on their parameters' scales, 0 to 1.
    fn adsr_at(&self, layer: &Layer) -> [f64; 4] {
        let p = &self.core.params;
        match &layer.adsr {
            None => ADSR.map(|i| p.normalized(i)),
            Some(a) => {
                let plain = [a.attack * 1e3, a.decay * 1e3, a.sustain, a.release * 1e3];
                std::array::from_fn(|k| p.def(ADSR[k]).to_normalized(p.def(ADSR[k]).sanitize(f64::from(plain[k]))))
            }
        }
    }

    fn adsr_begin(&self, own: bool, k: usize) {
        if own {
            self.core.begin_gesture();
        } else {
            self.core.param_edit(ADSR[k], Edit::Begin);
        }
    }

    fn adsr_set(&self, index: usize, own: bool, k: usize, at: f64) {
        let def = self.core.params.def(ADSR[k]);
        let plain = def.sanitize(def.from_normalized(at.clamp(0.0, 1.0)));
        if own {
            self.core.edit_layer(index, |l| {
                if let Some(a) = &mut l.adsr {
                    set_stage(a, k, plain as f32, def.min as f32);
                }
            });
        } else {
            self.core.param_edit(ADSR[k], Edit::Value(plain));
        }
    }

    fn adsr_end(&self, own: bool, k: usize) {
        if own {
            self.core.end_gesture();
        } else {
            self.core.param_edit(ADSR[k], Edit::End);
        }
    }

    fn quick(&mut self, ui: &mut Ui, mut area: Rect, index: usize, layer: &Layer) {
        let theme = ui.theme;
        let own = layer.adsr.is_some();
        let short = area.take_bottom(20.0);
        area.take_bottom(4.0);
        let numbers = area.take_bottom(20.0);
        area.take_bottom(6.0);
        let at = self.adsr_at(layer);
        const LABELS: [&str; 4] = ["Attack", "Decay", "Sustain", "Release"];
        for (k, label) in LABELS.into_iter().enumerate() {
            let def = self.core.params.def(ADSR[k]);
            let (text, default) = (def.text(def.sanitize(def.from_normalized(at[k]))), def.to_normalized(def.default));
            let look = Look { label, text: &text, bipolar: false };
            let slide = bar(ui, &mut self.grab, Ui::id_n(Ui::id("adsr"), k), numbers.column(k, 4, 6.0), at[k], default, look);
            if slide.began {
                self.adsr_begin(own, k);
            }
            if let Some(v) = slide.value {
                self.adsr_set(index, own, k, v);
            }
            if slide.ended {
                self.adsr_end(own, k);
            }
        }
        for (k, (param, label)) in [(VELOCITY, "Velocity"), (MOD_ATTACK, "Mod att"), (MOD_DECAY, "Mod dec"), (MOD_PITCH, "To pitch")].into_iter().enumerate() {
            self.param_bar(ui, short.column(k, 4, 6.0), param, label);
        }
        ui.p.rect(area, theme.well);
        let r = area.inset_xy(12.0, 10.0);
        let stage = |k: usize| r.w * STAGE * at[k] as f32;
        let sustain = r.bottom() - r.h * at[2] as f32;
        let (top, knee) = (r.x + stage(0), r.x + stage(0) + stage(1));
        let off = r.right() - r.w * STAGE;
        let end = off + stage(3);
        // They fall as a sound dies away, faster at first.
        let fall = |line: &mut Vec<Pos>, a: Pos, b: Pos| {
            line.extend((0..=20).map(|i| {
                let t = i as f32 / 20.0;
                Pos::new(a.x + (b.x - a.x) * t, b.y + (a.y - b.y) * (-5.0 * t).exp())
            }));
        };
        let mut line = vec![Pos::new(r.x, r.bottom()), Pos::new(top, r.y)];
        fall(&mut line, Pos::new(top, r.y), Pos::new(knee, sustain));
        line.push(Pos::new(off, sustain));
        fall(&mut line, Pos::new(off, sustain), Pos::new(end, r.bottom()));
        let ink = if own { color(index) } else { theme.accent2 };
        ui.p.polygon(&line, ink.alpha(0.16));
        ui.p.polyline(&line, 2.0, ink);
        ui.p.vline(off, r.y, r.bottom(), theme.border);
        ui.p.text(Pos::new(off + 4.0, r.y + 4.0), "key up", Text::new(10.0, theme.text_faint));
        let corners = [Pos::new(top, r.y), Pos::new(knee, sustain), Pos::new(end, r.bottom())];
        let near = |i: &usize| corners[*i].distance(ui.input.mouse);
        let under = (0..3).rev().min_by(|a, b| near(a).total_cmp(&near(b))).filter(|i| near(i) < 1.5 * REACH);
        let it = ui.interact(Ui::id("adsr-picture"), area);
        // Which of the four a corner moves: sideways, and up and down.
        const SIDEWAYS: [usize; 3] = [0, 1, 3];
        if let (true, Some(i)) = (it.pressed, under) {
            self.drag = Drag::Adsr(i);
            self.adsr_begin(own, SIDEWAYS[i]);
            if i == 1 {
                self.adsr_begin(own, 2);
            }
        }
        if let Drag::Adsr(i) = self.drag {
            let fine = if ui.input.shift { 0.1 } else { 1.0 };
            if it.held && it.delta.x != 0.0 {
                let k = SIDEWAYS[i];
                self.adsr_set(index, own, k, at[k] + f64::from(it.delta.x / (r.w * STAGE) * fine));
            }
            if it.held && i == 1 && it.delta.y != 0.0 {
                self.adsr_set(index, own, 2, at[2] - f64::from(it.delta.y / r.h * fine));
            }
        }
        if it.released {
            (0..4).for_each(|k| self.adsr_end(own, k));
        }
        let lit = if let Drag::Adsr(i) = self.drag { Some(i) } else { under.filter(|_| it.hovered) };
        for (i, c) in corners.into_iter().enumerate() {
            ui.p.circle(c, if lit == Some(i) { 6.0 } else { 4.5 }, theme.well);
            ui.p.circle(c, if lit == Some(i) { 4.6 } else { 3.2 }, if lit == Some(i) { Color::WHITE } else { ink });
        }
        if let Some(i) = lit {
            ui.set_cursor(if i == 1 { MouseCursor::Move } else { MouseCursor::EwResize });
        }
    }
}

/// Sets one of the four of a layer's own envelope from the parameter's plain value. The shortest attack
/// is none.
fn set_stage(a: &mut Adsr, k: usize, plain: f32, min: f32) {
    match k {
        0 => a.attack = if plain <= min { 0.0 } else { plain * 1e-3 },
        1 => a.decay = plain * 1e-3,
        2 => a.sustain = plain,
        _ => a.release = plain * 1e-3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four() -> Envelope {
        Envelope::new(&[Point::new(0.0, 0.0), Point::new(1.0, 1.0), Point::new(2.0, 0.5), Point::new(3.0, 0.0)])
    }

    #[test]
    fn points_do_not_pass_each_other_and_the_first_stays_at_the_start() {
        let mut e = four();
        move_point(&mut e, 1, 9.0, 0.3);
        assert_eq!(e.points[1], Point::new(2.0, 0.3));
        move_point(&mut e, 0, 1.0, 0.7);
        assert_eq!(e.points[0], Point::new(0.0, 0.7));
        move_point(&mut e, 3, 50.0, 0.1);
        assert_eq!(e.points[3], Point::new(50.0, 0.1));
    }

    #[test]
    fn what_repeats_keeps_its_points_when_others_come_and_go() {
        let mut e = four().with_sustain(1, 1).with_loop(1, 3);
        add_point(&mut e, 0.5, 0.9);
        assert_eq!((e.points[1], e.sustain, e.repeat), (Point::new(0.5, 0.9), Some([2, 2]), Some([2, 4])));
        add_point(&mut e, 2.5, 0.9);
        assert_eq!((e.sustain, e.repeat), (Some([2, 2]), Some([2, 5])));
        remove_point(&mut e, 0);
        assert_eq!((e.points[0].time, e.sustain, e.repeat), (0.0, Some([1, 1]), Some([1, 4])));
        remove_point(&mut e, 1);
        assert_eq!((e.sustain, e.repeat), (None, Some([1, 3])), "what was held there is gone");
        (0..9).for_each(|_| remove_point(&mut e, 0));
        assert_eq!(e.points.len(), 1, "one always stays");
        (0..50).for_each(|i| add_point(&mut e, i as f32, 0.0));
        assert_eq!(e.points.len(), POINTS);
        e.sanitize(0.0, 1.0);
    }

    #[test]
    fn the_picture_shows_all_of_the_envelope_and_finds_what_is_under_the_pointer() {
        let e = four();
        let s = Scale { r: Rect::new(10.0, 10.0, 390.0, 100.0), span: span(&e), range: Tab::Volume.range(&e) };
        for (i, p) in e.points.iter().enumerate() {
            let at = s.at(p.time, p.value);
            assert!(at.x <= s.r.right() && (s.time(at.x) - p.time).abs() < 1e-3 && (s.value(at.y) - p.value).abs() < 1e-3);
            assert_eq!(s.handle(&e, at), Some(Handle::Point(i)));
        }
        assert_eq!(s.handle(&e, s.at(1.5, 0.75)), Some(Handle::Bend(1, 0.0)));
        assert_eq!(s.handle(&e, s.at(1.5, 0.2)), None);
        assert_eq!(s.nearest(&e, s.at(1.7, 0.0).x), Some(2));
        let wide = Envelope::new(&[Point::new(0.0, 12.0), Point::new(1.0, -30.0)]);
        assert_eq!((Tab::Pitch.range(&wide), Tab::Pitch.range(&four())), ([-49.0, 49.0], [-13.0, 13.0]));
        assert_eq!([0.05, 1.0, 1.3, 9.0].map(grid).map(|g| (g * 1000.0).round()), [10.0, 200.0, 200.0, 2000.0]);
    }

    #[test]
    fn every_envelope_begins_as_something_that_can_be_heard() {
        for (tab, _) in TABS {
            let mut e = tab.start();
            let was = e.clone();
            e.sanitize(tab.range(&e)[0], tab.range(&e)[1]);
            assert!(e == was && e.is_on(), "{tab:?}");
        }
        let volume = Tab::Volume.start();
        let after = |held: bool| volume.is_over(volume.advance(0.2, 5.0, held), held);
        assert!(!after(true) && after(false), "a held note goes on, and ends");
    }
}
