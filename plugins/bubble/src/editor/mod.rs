//! The editor window.
//!
//! Left the organ (drawbars, or the combo's tabs), beside it percussion and vibrato, right the
//! rotary speaker from above; under them the shape of a note and the preamp, and a keyboard. The
//! line at the bottom says what is under the pointer. Everything is dragged where it is drawn;
//! parameters go through [`Core::param_edit`], so that the host records them and undo knows them.

mod bars;
mod colour;
mod controls;
mod keys;
mod look;
mod presets;
mod rotary;

use crate::core::Core;
use bubble_engine::params::*;
use bubble_engine::Telemetry;
use look::GOLD;
use std::sync::Arc;
use ui_kit::{App, Key, Rect, Shortcut, Text, Ui};

pub const WIDTH: f32 = 1120.0;
pub const HEIGHT: f32 = 690.0;

const MARGIN: f32 = 10.0;
const GAP: f32 = 8.0;
/// Without news from the engine for this long, nothing plays any more.
const STALE: f64 = 0.3;
/// Seconds a message stays.
const SAID: f64 = 5.0;

struct Areas {
    top: Rect,
    organ: Rect,
    colour: Rect,
    rotary: Rect,
    shape: Rect,
    preamp: Rect,
    keys: Rect,
    hint: Rect,
    /// What the preset browser covers.
    pages: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let top = area.take_top(40.0);
    area.take_top(GAP);
    let hint = area.take_bottom(14.0);
    area.take_bottom(6.0);
    let keys = area.take_bottom(66.0);
    area.take_bottom(GAP);
    let pages = area;
    let mut upper = area.take_top(326.0);
    area.take_top(GAP);
    let organ = upper.take_left(484.0);
    upper.take_left(GAP);
    let colour = upper.take_left(246.0);
    upper.take_left(GAP);
    let shape = area.take_left(400.0);
    area.take_left(GAP);
    Areas { top, organ, colour, rotary: upper, shape, preamp: area, keys, hint, pages }
}

/// The next button of a row; dull and dead when there is nothing for it to do.
fn live_button(ui: &mut Ui, row: &mut Rect, w: f32, label: &str, live: bool) -> bool {
    let cell = row.take_left(w);
    row.take_left(4.0);
    if live {
        return ui.button(Ui::id(label), cell, label);
    }
    ui.p.rrect(cell, ui.theme.radius, ui.theme.control.alpha(0.4));
    look::centred(ui, cell, label, ui.theme.font, ui.theme.text_faint);
    false
}

/// The inside of a panel, as [`Editor::panel`] gives it.
fn inside(rect: Rect) -> Rect {
    let mut inside = rect.inset_xy(12.0, 8.0);
    inside.take_top(24.0);
    inside
}

/// Where things are in a window of the default size, for tests that drive it with a pointer.
pub mod spots {
    use super::*;

    fn areas() -> Areas {
        super::areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT))
    }

    /// The cap of a drawbar pulled out to `step`.
    pub fn drawbar(bar: usize, step: f32) -> Rect {
        bars::cap_rect(bars::bars_area(inside(areas().organ)), bar, step)
    }

    /// The right microphone at a place in the range of the distance and at a spread in degrees.
    pub fn microphone(distance: f32, spread: f32) -> Rect {
        let at = rotary::microphone(inside(areas().rotary), distance, spread, 1.0);
        Rect::new(at.x - 4.0, at.y - 4.0, 8.0, 8.0)
    }

    pub fn key(key: u8) -> Rect {
        keys::key_rect(areas().keys.inset_xy(4.0, 4.0), key)
    }
}

pub struct Editor {
    core: Arc<Core>,
    tel: Telemetry,
    /// The engine reports.
    playing: bool,
    heard_at: f64,
    /// Horn and drum as drawn, 0..1 of a turn.
    places: [f32; 2],
    /// Take the last report for a living one (development snapshots).
    hold: bool,
    level: [f32; 2],
    time: f64,
    /// Parameters in the hand.
    grabs: Vec<controls::Grab>,
    hint: String,
    said: Option<(String, f64)>,
    browser: Option<presets::Browser>,
    /// [`Editor::state`] when the last frame was drawn.
    drawn: (u64, Vec<u64>),
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        core.rescan_presets();
        Self {
            core,
            tel: Telemetry::default(),
            playing: false,
            heard_at: f64::NEG_INFINITY,
            places: [0.0; 2],
            hold: false,
            level: [0.0; 2],
            time: 0.0,
            grabs: Vec::new(),
            hint: String::new(),
            said: None,
            browser: None,
            drawn: (u64::MAX, Vec::new()),
        }
    }

    /// Goes on showing the engine's last report (development snapshots).
    pub fn hold_report(&mut self) {
        self.hold = true;
    }

    pub fn show_presets(&mut self) {
        let (name, _, _) = self.core.title();
        self.browser = Some(presets::Browser::new(&name));
    }

    fn say(&mut self, text: String) {
        self.said = Some((text, self.time));
    }

    /// What is on screen apart from the engine's report, to see whether it changed.
    fn state(&self) -> (u64, Vec<u64>) {
        (self.core.revision(), (0..PARAMS).map(|i| self.core.params.get(i).to_bits()).collect())
    }

    fn shortcuts(&mut self, ui: &mut Ui) {
        if ui.editing_text() || ui.is_dragging() || !ui.input.ctrl {
            return;
        }
        let z = ui.input.key(Key::Char('z'));
        if z && !ui.input.shift {
            self.core.undo();
        } else if z || ui.input.key(Key::Char('y')) {
            self.core.redo();
        }
    }

    fn listen(&mut self, dt: f32) {
        let tel = self.core.telemetry.load();
        if tel != self.tel {
            self.heard_at = self.time;
            self.places = tel.place;
        } else if self.playing {
            // Between two reports the rotors go on.
            for (place, speed) in self.places.iter_mut().zip(self.tel.speed) {
                *place = (*place + speed * dt).fract();
            }
        }
        self.tel = tel;
        self.playing = self.hold || self.time - self.heard_at < STALE;
        for (level, peak) in self.level.iter_mut().zip(self.core.take_peaks()) {
            *level = (*level * (-dt / 0.3).exp()).max(peak);
        }
    }

    fn top(&mut self, ui: &mut Ui, rect: Rect) {
        let mut row = rect.inset_xy(0.0, 5.0);
        let (name, category, original) = self.core.title();
        if live_button(ui, &mut row, 28.0, "\u{2039}", true) {
            self.core.step_preset(-1);
        }
        let shown = format!("{}{}", name, if original { "" } else { " *" });
        // Its own id, not the name's: the name changes.
        let title = row.take_left(250.0);
        row.take_left(4.0);
        if ui.button_ex(Ui::id("title"), title, &shown, self.browser.is_some(), GOLD) {
            if self.browser.is_some() {
                self.browser = None;
            } else {
                self.show_presets();
            }
        }
        if ui.hovers(title) {
            self.hint = format!("{category}  \u{b7}  Every sound, and saving your own.");
        }
        if live_button(ui, &mut row, 28.0, "\u{203a}", true) {
            self.core.step_preset(1);
        }
        if live_button(ui, &mut row, 54.0, "Undo", self.core.can_undo()) {
            self.core.undo();
        }
        if live_button(ui, &mut row, 54.0, "Redo", self.core.can_redo()) {
            self.core.redo();
        }
        row.take_left(14.0);
        let model = row.take_left(200.0);
        self.choice(ui, model, MODEL, MODELS, GOLD);

        let meter = row.take_right(110.0);
        row.take_right(14.0);
        let volume = row.take_right(120.0);
        row.take_right(18.0);
        let tune = row.take_right(110.0);
        self.slider(ui, tune, TUNE, "Tune", GOLD);
        self.slider(ui, volume, VOLUME, "Volume", GOLD);
        for (i, level) in self.level.iter().enumerate() {
            let bar = Rect::new(meter.x, meter.y + 8.0 + 8.0 * i as f32, meter.w, 5.0);
            ui.p.rrect(bar, 2.5, ui.theme.well);
            let db = 20.0 * level.max(1e-5).log10();
            let full = ((db + 48.0) / 48.0).clamp(0.0, 1.0);
            ui.p.rrect(Rect::new(bar.x, bar.y, bar.w * full, bar.h), 2.5, if db > -2.0 { look::RED } else { look::GREEN });
        }
    }
}

impl App for Editor {
    fn own_keys(&self) -> &'static [Shortcut] {
        Shortcut::UNDO_AND_REDO
    }

    fn poll(&mut self) -> bool {
        let said = self.said.as_ref().is_some_and(|(_, at)| self.time - at < SAID + 0.1);
        self.playing || said || self.core.telemetry.load() != self.tel || self.drawn != self.state()
    }

    fn frame(&mut self, ui: &mut Ui) {
        ui.theme = &look::THEME;
        self.drawn = self.state();
        self.time = ui.input.time;
        self.listen(ui.input.dt);
        self.hint.clear();
        let bounds = ui.bounds;
        ui.p.rect(bounds, ui.theme.bg);
        let a = areas(bounds);
        self.shortcuts(ui);
        self.top(ui, a.top);
        if self.browser.is_some() {
            self.browser(ui, a.pages);
        } else {
            self.organ(ui, a.organ);
            self.percussion_and_vibrato(ui, a.colour);
            self.rotary(ui, a.rotary);
            self.shape(ui, a.shape);
            self.preamp(ui, a.preamp);
        }
        self.keyboard(ui, a.keys);
        if !ui.input.down {
            // Whatever was held is not there any more to let go of it.
            self.let_go();
        }
        let (words, color) = match &self.said {
            Some((text, at)) if self.time - at < SAID => (text.as_str(), GOLD),
            _ => (self.hint.as_str(), ui.theme.text_dim),
        };
        ui.p.text_in(a.hint, words, Text::new(11.5, color));
    }
}
