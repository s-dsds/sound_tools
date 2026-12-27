//! Between the organ and its speaker: percussion and vibrato, the shape of a note, the valves, the
//! tone and the pedal.

use super::look::{self, GOLD, GREEN, RUST};
use super::Editor;
use bubble_engine::params::*;
use std::f32::consts::TAU;
use ui_kit::{Pos, Rect, Ui};

impl Editor {
    pub(super) fn percussion_and_vibrato(&mut self, ui: &mut Ui, rect: Rect) {
        if self.is_on(MODEL) {
            let mut inside = Self::panel(ui, rect, "VIBRATO");
            let top = inside.take_top(24.0);
            self.switch(ui, top, COMBO_VIB, "On", GOLD);
            inside.take_top(8.0);
            self.shake_pad(ui, inside);
            return;
        }
        let upper = Rect::new(rect.x, rect.y, rect.w, 206.0);
        let mut inside = Self::panel(ui, upper, "PERCUSSION");
        let mut row = inside.take_top(24.0);
        // How far it has rung out, beside the switch.
        let meter = row.take_right(76.0);
        self.switch(ui, row, PERC_ON, "On", GOLD);
        let ring = if self.playing { self.tel.percussion } else { 0.0 };
        let bar = Rect::new(meter.x, meter.center().y - 3.0, meter.w, 6.0);
        ui.p.rrect(bar, 3.0, ui.theme.well);
        ui.p.rrect(Rect::new(bar.x, bar.y, bar.w * ring, bar.h), 3.0, GOLD);
        let switches = [(PERC_HARMONIC, ["Second", "Third"]), (PERC_DECAY, ["Slow", "Fast"]), (PERC_VOLUME, ["Normal", "Soft"])];
        for (index, labels) in switches {
            inside.take_top(5.0);
            let row = inside.take_top(24.0);
            self.choice(ui, row, index, &labels, GOLD);
        }
        inside.take_top(7.0);
        let half = inside.w * 0.5;
        let left = inside.take_left(half - 6.0);
        inside.take_left(12.0);
        self.slider(ui, Rect::new(left.x, left.y, left.w, 26.0), PERC_AMOUNT, "Amount", GOLD);
        self.switch(ui, Rect::new(inside.x, inside.y + 2.0, inside.w, 24.0), PERC_EVERY, "Every key", GOLD);

        let lower = Rect::new(rect.x, upper.bottom() + 8.0, rect.w, rect.bottom() - upper.bottom() - 8.0);
        let mut inside = Self::panel(ui, lower, "VIBRATO");
        let now = self.value(VIBRATO) as usize;
        let off = inside.take_left(46.0);
        if ui.button_ex(Ui::id("vibrato off"), Rect::new(off.x, off.y, off.w, 55.0), "Off", now == 0, GREEN) {
            self.core.param_set(VIBRATO, 0.0);
        }
        inside.take_left(6.0);
        for (i, label) in VIBRATOS.iter().enumerate().skip(1) {
            let cell = inside.column((i - 1) % 3, 3, 3.0);
            let rect = Rect::new(cell.x, cell.y + 29.0 * ((i - 1) / 3) as f32, cell.w, 26.0);
            if ui.button_ex(Ui::id_n(Ui::id("vibrato"), i), rect, label, now == i, GREEN) {
                self.core.param_set(VIBRATO, i as f64);
            }
        }
        if ui.hovers(lower) {
            self.hint = format!("Vibrato  \u{b7}  {}", TABLE[VIBRATO].spec.hint);
        }
    }

    /// The combo's vibrato as a wave: as dense as it is fast, as high as it is deep.
    fn shake_pad(&mut self, ui: &mut Ui, rect: Rect) {
        let it = self.drag(ui, "shake", rect, &[(COMBO_RATE, 1.0 / rect.w, 0.0), (COMBO_DEPTH, 0.0, -1.0 / rect.h)]);
        ui.well(rect);
        let (rate, depth) = (self.value(COMBO_RATE), self.place(COMBO_DEPTH));
        let on = self.is_on(COMBO_VIB);
        let middle = rect.center().y;
        let since = if self.playing && on { self.time as f32 * rate } else { 0.0 };
        let line: Vec<Pos> = (0..=120)
            .map(|i| {
                let x = i as f32 / 120.0;
                let swing = depth * (rect.h * 0.5 - 22.0) * (TAU * (x * rate * 0.7 - since)).sin();
                Pos::new(rect.x + 8.0 + x * (rect.w - 16.0), middle - swing)
            })
            .collect();
        ui.p.polyline(&line, 2.0, if on { GOLD } else { ui.theme.text_faint });
        let (rate, depth) = (self.text(COMBO_RATE), self.text(COMBO_DEPTH));
        let foot = Rect::new(rect.x + 10.0, rect.bottom() - 22.0, rect.w - 20.0, 16.0);
        let color = if it.hovered || it.held { ui.theme.text } else { ui.theme.text_dim };
        look::centred(ui, foot, &format!("{rate}   {depth}"), 11.5, color);
    }

    /// The note as a line with three corners.
    pub(super) fn shape(&mut self, ui: &mut Ui, rect: Rect) {
        let mut inside = Self::panel(ui, rect, "SHAPE");
        let foot = inside.take_bottom(27.0);
        inside.take_bottom(8.0);
        ui.well(inside);
        let area = inside.inset_xy(12.0, 12.0);
        let (a, d, r) = (area.w * 0.27, area.w * 0.32, area.w * 0.27);
        let top = Pos::new(area.x + a * self.place(ATTACK), area.y);
        let sustain = self.place(SUSTAIN);
        let hold = Pos::new(top.x + 14.0 + d * self.place(DECAY), area.bottom() - sustain * area.h);
        let end = area.right() - r;
        let last = Pos::new(end + r * self.place(RELEASE), area.bottom());
        let mut line = vec![Pos::new(area.x, area.bottom()), top];
        for i in 1..=16 {
            let u = i as f32 / 16.0;
            line.push(Pos::new(top.x + (hold.x - top.x) * u, hold.y + (top.y - hold.y) * (1.0 - u).powi(2)));
        }
        line.push(Pos::new(end, hold.y));
        for i in 1..=16 {
            let u = i as f32 / 16.0;
            line.push(Pos::new(end + (last.x - end) * u, last.y + (hold.y - last.y) * (1.0 - u).powi(2)));
        }
        let mut fill = line.clone();
        fill.push(Pos::new(area.x, area.bottom()));
        ui.p.polygon_gradient(&fill, (area.y, area.bottom()), RUST.alpha(0.55), RUST.alpha(0.08));
        ui.p.polyline(&line, 2.0, GOLD);
        let grip = |p: Pos| Rect::new(p.x - 10.0, p.y - 10.0, 20.0, 20.0);
        let it = self.drag(ui, "attack", grip(top), &[(ATTACK, 1.0 / a, 0.0)]);
        Self::handle(ui, top, GOLD, it.hovered || it.held);
        let it = self.drag(ui, "decay", grip(hold), &[(DECAY, 1.0 / d, 0.0), (SUSTAIN, 0.0, -1.0 / area.h)]);
        Self::handle(ui, hold, GOLD, it.hovered || it.held);
        let it = self.drag(ui, "release", grip(last), &[(RELEASE, 1.0 / r, 0.0)]);
        Self::handle(ui, last, GOLD, it.hovered || it.held);
        self.slider(ui, foot.column(0, 2, 18.0), VELOCITY, "Velocity", GOLD);
        self.slider(ui, foot.column(1, 2, 18.0), BEND, "Bend", GOLD);
    }

    pub(super) fn preamp(&mut self, ui: &mut Ui, rect: Rect) {
        let mut inside = Self::panel(ui, rect, "PREAMP");
        let switch = Rect::new(rect.x + 78.0, rect.y + 7.0, 90.0, 20.0);
        self.switch(ui, switch, DRIVE_ON, "Valves", RUST);
        let pedal = inside.take_right(64.0);
        inside.take_right(12.0);
        let valves = inside.take_left(126.0);
        inside.take_left(10.0);
        self.valves(ui, valves);
        self.tone(ui, inside);
        self.pedal(ui, pedal);
    }

    /// What goes in against what comes out: bent further by dragging up.
    fn valves(&mut self, ui: &mut Ui, rect: Rect) {
        let it = self.drag(ui, "drive", rect, &[(DRIVE, 0.0, -1.0 / rect.h)]);
        ui.well(rect);
        let area = rect.inset(10.0);
        let c = area.center();
        ui.p.hline(area.x, area.right(), c.y, ui.theme.border);
        ui.p.vline(c.x, area.y, area.bottom(), ui.theme.border);
        let on = self.is_on(DRIVE_ON);
        let gain = 0.6 + 9.0 * self.value(DRIVE).powi(2);
        let bent = |x: f32| (x * gain + 0.2) / (1.0 + (x * gain + 0.2).powi(2)).sqrt() - 0.2 / 1.04f32.sqrt();
        // It leans to one side, and downwards goes further.
        let most = bent(1.0).max(-bent(-1.0));
        let line: Vec<Pos> = (0..=60)
            .map(|i| {
                let x = i as f32 / 30.0 - 1.0;
                let y = if on { bent(x) / most } else { x };
                Pos::new(c.x + x * area.w * 0.5, c.y - y * area.h * 0.5)
            })
            .collect();
        ui.p.polyline(&line, 2.2, if on { RUST } else { ui.theme.text_faint });
        let words = Rect::new(rect.x, rect.bottom() - 18.0, rect.w - 8.0, 14.0);
        let style = ui.dim_style().align(ui_kit::Align::Right);
        let text = format!("Drive {}", self.text(DRIVE));
        ui.p.text_in(words, &text, if it.hovered { ui_kit::Text { color: ui.theme.text, ..style } } else { style });
    }

    /// The two cuts and the tilt between them, as one curve.
    fn tone(&mut self, ui: &mut Ui, rect: Rect) {
        const LOW: f32 = 20.0;
        const OCTAVES: f32 = 9.97;
        const RANGE: f32 = 18.0;
        ui.well(rect);
        let area = rect.inset_xy(12.0, 10.0);
        let x_of = |hz: f32| area.x + (hz / LOW).log2() / OCTAVES * area.w;
        let y_of = |db: f32| area.center().y - 0.12 * area.h - db / RANGE * area.h * 0.38;
        let (low, high, tone) = (self.value(LOW_CUT), self.value(HIGH_CUT), self.value(TONE));
        let level = |hz: f32| {
            let (under, over) = (10f32.powf(-0.35 * tone), 10f32.powf(0.35 * tone));
            let share = 1.0 / (1.0 + (hz / 700.0).powi(2));
            let tilt = under * share + over * (1.0 - share);
            let (a, b) = ((hz / low).powi(2), (high / hz).powi(2));
            // Second order each; at the ends of their ranges they are not there.
            let low_cut = if low > 20.5 { a / (1.0 + a * a).sqrt() } else { 1.0 };
            let high_cut = if high < 19_500.0 { b / (1.0 + b * b).sqrt() } else { 1.0 };
            20.0 * (tilt * low_cut * high_cut).max(1e-4).log10()
        };
        for hz in [100.0, 1000.0, 10_000.0] {
            ui.p.vline(x_of(hz), rect.y + 3.0, rect.bottom() - 3.0, ui.theme.border.alpha(0.7));
        }
        let line: Vec<Pos> = (0..=100)
            .map(|i| {
                let hz = LOW * (OCTAVES * i as f32 / 100.0).exp2();
                Pos::new(x_of(hz), y_of(level(hz)).min(area.bottom()))
            })
            .collect();
        let mut fill = line.clone();
        fill.extend([Pos::new(area.right(), area.bottom()), Pos::new(area.x, area.bottom())]);
        ui.p.polygon_gradient(&fill, (area.y, area.bottom()), GREEN.alpha(0.35), GREEN.alpha(0.04));
        ui.p.polyline(&line, 2.0, GREEN);
        let grip = |p: Pos| Rect::new(p.x - 10.0, p.y - 10.0, 20.0, 20.0);
        let full = OCTAVES / area.w;
        let at = Pos::new(x_of(low), y_of(level(low)).min(area.bottom()));
        let it = self.drag(ui, "low cut", grip(at), &[(LOW_CUT, full / 50f32.log2(), 0.0)]);
        Self::handle(ui, at, GREEN, it.hovered || it.held);
        let at = Pos::new(x_of(high).min(area.right()), y_of(level(high)).min(area.bottom()));
        let it = self.drag(ui, "high cut", grip(at), &[(HIGH_CUT, full / 40f32.log2(), 0.0)]);
        Self::handle(ui, at, GREEN, it.hovered || it.held);
        // The tilt is taken anywhere else.
        let it = self.drag(ui, "tone", rect, &[(TONE, 0.0, -0.5 / area.h)]);
        let words = Rect::new(rect.x + 8.0, rect.bottom() - 18.0, rect.w - 16.0, 14.0);
        let color = if it.hovered || it.held { ui.theme.text } else { ui.theme.text_dim };
        let text = format!("{}   Tone {}   {}", self.text(LOW_CUT), self.text(TONE), self.text(HIGH_CUT));
        look::centred(ui, words, &text, 11.0, color);
    }

    /// The swell pedal from above: the plate tips forward as it opens.
    fn pedal(&mut self, ui: &mut Ui, rect: Rect) {
        let it = self.drag(ui, "swell", rect, &[(SWELL, 0.0, -1.0 / (rect.h - 20.0))]);
        let plate = Rect::new(rect.x, rect.y, rect.w, rect.h - 18.0);
        ui.well(plate);
        let open = self.value(SWELL);
        let body = plate.inset(5.0);
        let up = body.h * open;
        let color = if it.hovered || it.held { GOLD.mix(ui.theme.text, 0.25) } else { GOLD };
        ui.p.rrect_gradient(Rect::new(body.x, body.bottom() - up, body.w, up), 4.0, color, RUST);
        for i in 1..7 {
            ui.p.hline(body.x + 7.0, body.right() - 7.0, body.y + body.h * i as f32 / 7.0, ui.theme.bg.alpha(0.7));
        }
        let words = Rect::new(rect.x, rect.bottom() - 15.0, rect.w, 14.0);
        look::centred(ui, words, &format!("Swell {:.0}", open * 100.0), 11.0, ui.theme.text_dim);
    }
}
