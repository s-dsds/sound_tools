//! A card for each part of the sound: its parameters under each other.

use super::look;
use super::Editor;
use sweep_engine::params::*;
use sweep_engine::shape::Direction;
use ui_kit::{Color, Rect, Text, Ui};

const ROW: f32 = 20.0;
const BETWEEN: f32 = 4.0;

/// The next row of a card.
fn row(rest: &mut Rect) -> Rect {
    let row = rest.take_top(ROW);
    rest.take_top(BETWEEN);
    row
}

impl Editor {
    /// Sliders under each other.
    fn sliders(&mut self, ui: &mut Ui, rest: &mut Rect, color: Color, all: &[(usize, &str)]) {
        for (index, label) in all {
            let at = row(rest);
            self.slider(ui, *index, at, label, color);
        }
    }

    /// A list with its name before it.
    fn named(&mut self, ui: &mut Ui, index: usize, mut at: Rect, label: &str, color: Color) {
        let name = at.take_left(0.42 * at.w);
        look::text_in(&mut ui.p, name.inset_xy(6.0, 0.0), label, Text::new(10.5, ui.theme.text_dim));
        self.choice(ui, index, at, Some(color));
    }

    fn direction(&self) -> Direction {
        Direction::ALL[(self.get(DIRECTION) as usize).min(3)]
    }

    pub(super) fn time_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::TIME;
        let mut rest = self.card(ui, rect, "Way", color);
        let at = row(&mut rest);
        self.segments(ui, DIRECTION, at, &["Up", "Down", "Hit", "Back"], color);
        // A hit goes by its tail.
        let timed = if self.direction().is_timed() { color } else { ui.theme.text_faint };
        let at = row(&mut rest);
        self.named(ui, LENGTH, at, "Length", timed);
        self.sliders(ui, &mut rest, color, &[(CURVE, "Curve"), (START_LEVEL, "Start level")]);
        for (index, on, off) in [(CUT_AT_END, "Cut at its end", "Fades after its end"), (LAND, "Lands on the beat", "Ends where it ends")] {
            let at = row(&mut rest);
            let label = if self.is_on(index) { on } else { off };
            self.switch(ui, index, at, label, timed);
        }
        let at = row(&mut rest);
        self.named(ui, KEY_UP, at, "Key up", color);
        self.sliders(ui, &mut rest, color, &[(RELEASE, "Release"), (VEL_LEVEL, "Velocity")]);
    }

    pub(super) fn noise_card(&mut self, ui: &mut Ui, rect: Rect) {
        let mut rest = self.card(ui, rect, "Noise", look::NOISE);
        let all = [
            (NOISE_LEVEL, "Level"), (NOISE_LOW_FROM, "Low cut from"), (NOISE_LOW_TO, "to"), (NOISE_HIGH_FROM, "High cut from"),
            (NOISE_HIGH_TO, "to"), (NOISE_RESO, "Resonance"), (NOISE_SMOOTH, "Smooth"),
        ];
        self.sliders(ui, &mut rest, look::NOISE, &all);
    }

    pub(super) fn pulse_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::PULSE;
        let mut rest = self.card(ui, rect, "Pulse", color);
        self.sliders(ui, &mut rest, color, &[(PULSE_DEPTH, "Depth")]);
        let mut at = row(&mut rest);
        let rush = at.take_right(0.32 * at.w);
        at.take_right(BETWEEN);
        self.named(ui, PULSE_RATE, at, "Rate", color);
        self.switch(ui, RUSH, rush, "Rush", color);
    }

    pub(super) fn tone_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::TONE;
        let mut rest = self.card(ui, rect, "Tone", color);
        let at = row(&mut rest);
        self.segments(ui, TONE_WAVE, at, &WAVES, color);
        let all = [
            (TONE_LEVEL, "Level"), (TONE_VOICES, "Voices"), (TONE_DETUNE, "Detune"), (TONE_RISE, "Rise"),
            (TONE_HIGH_FROM, "High cut from"), (TONE_HIGH_TO, "to"), (ALARM, "Alarm"),
        ];
        self.sliders(ui, &mut rest, color, &all);
        let at = row(&mut rest);
        self.named(ui, ALARM_RATE, at, "Alarm rate", color);
        self.sliders(ui, &mut rest, color, &[(ALARM_GLIDE, "Alarm glide")]);
    }

    pub(super) fn impact_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = if self.direction().strikes() { look::IMPACT } else { ui.theme.text_faint };
        let mut rest = self.card(ui, rect, if self.direction().strikes() { "Impact" } else { "Impact: for Hit and Back" }, color);
        let mut second = rest.take_right(0.5 * rest.w - 3.0);
        rest.take_right(6.0);
        let sub = [(SUB_LEVEL, "Sub"), (SUB_FROM, "from"), (SUB_TO, "to"), (SUB_FALL, "Fall")];
        self.sliders(ui, &mut rest, color, &sub);
        let at = row(&mut rest);
        self.switch(ui, SUB_KEY, at, "Sub on key", color);
        self.sliders(ui, &mut rest, color, &[(CRACK_LEVEL, "Crack")]);
        let body = [
            (BODY_LEVEL, "Body"), (BODY_TO, "bright"), (BODY_FROM, "dark"), (TAIL, "Tail"), (SMEAR, "Smear"), (RING_LEVEL, "Ring"),
            (RING_TIME, "Ring time"),
        ];
        self.sliders(ui, &mut second, color, &body);
    }

    pub(super) fn out_card(&mut self, ui: &mut Ui, rect: Rect) {
        let mut rest = self.card(ui, rect, "Out", look::OUT);
        let all = [
            (WIDTH_FROM, "Width from"), (WIDTH_TO, "to"), (LOW_CUT, "Low cut"), (MONO_BELOW, "Mono below"), (PUSH, "Push"), (TUNE, "Tune"),
            (SEED, "Seed"),
        ];
        self.sliders(ui, &mut rest, look::OUT, &all);
    }
}
