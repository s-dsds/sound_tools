//! The list of layers, and adding to it.

use super::parts::color;
use super::{Editor, GAP};
use crate::core::Status;
use layers_engine::params::{GLIDE, MONO, NEW_NOTE, NEW_NOTE_SCOPE, VOICES};
use layers_engine::{Layer, Pick, Wave, LAYERS};
use ui_kit::{Align, Rect, Text, Ui};

const ROW: f32 = 25.0;
const PICKS: [(Pick, &str); 3] = [(Pick::All, "Play all together"), (Pick::Turn, "Play in turn"), (Pick::Random, "Play one at random")];

impl Editor {
    pub(super) fn layer_list(&mut self, ui: &mut Ui, area: Rect) {
        ui.panel(area);
        self.dropped(ui, area);
        let mut inner = area.inset(8.0);
        let theme = ui.theme;
        let mut notes = inner.take_bottom(128.0);
        self.note_settings(ui, &mut notes);
        inner.take_bottom(6.0);
        let mut add = inner.take_bottom(28.0);
        inner.take_bottom(GAP);
        if ui.button(Ui::id("add-file"), add.column(0, 2, 6.0), "+ File") {
            self.show_files(None, None);
        }
        add = add.column(1, 2, 6.0);
        let menu = Ui::id("add-wave");
        if ui.button(menu, add, "+ Sound") {
            ui.open_menu(menu, add, Wave::ALL.iter().map(|w| w.name().to_owned()).collect(), None);
        }
        if let Some(wave) = ui.menu_result(menu).and_then(|i| Wave::ALL.get(i)) {
            self.core.add_layer(Layer::wave(*wave));
            // The new layer is to be seen, not the files it was not chosen from.
            self.files = None;
        }
        let instrument = self.core.instrument();
        let chosen = self.core.view().layer.min(instrument.layers.len().saturating_sub(1));
        let row_id = Ui::id("layer-row");
        let offset = ui.scroll(row_id, inner, instrument.layers.len() as f32 * ROW);
        for (i, layer) in instrument.layers.iter().enumerate().take(LAYERS) {
            let row = Rect::new(inner.x, inner.y + i as f32 * ROW - offset, inner.w, ROW - 2.0);
            if row.y < inner.y - 1.0 || row.bottom() > inner.bottom() + 1.0 {
                continue;
            }
            let dot = Rect::new(row.x, row.y, 22.0, row.h);
            let cross = Rect::new(row.right() - 20.0, row.y, 20.0, row.h);
            let mute = ui.interact(Ui::id_n(row_id, i + 100), dot);
            let remove = ui.interact(Ui::id_n(row_id, i + 200), cross);
            let it = ui.interact(Ui::id_n(row_id, i), row);
            if i == chosen || it.hovered {
                ui.p.rrect(row, 3.0, if i == chosen { theme.accent.alpha(0.22) } else { theme.control_hover });
            }
            let c = color(i);
            let center = ui_kit::Pos::new(dot.x + 11.0, dot.y + dot.h * 0.5);
            if layer.mute {
                ui.p.circle_stroke(center, 5.0, 1.5, c.alpha(0.6));
            } else {
                ui.p.circle(center, 5.0, c);
            }
            let ink = match self.core.status(&layer.source) {
                Status::Failed(_) => theme.danger,
                Status::Loading => theme.text_faint,
                _ if layer.mute => theme.text_faint,
                _ => theme.text,
            };
            let label = Rect::new(row.x + 24.0, row.y, row.w - 90.0, row.h);
            ui.p.clipped(label, |p| p.text_in(label, &layer.label(), Text::new(theme.font_small + 1.0, ink)));
            let gain = Rect::new(row.right() - 66.0, row.y, 44.0, row.h);
            let hot = if layer.gain > 0.0 { theme.accent } else { theme.text_faint };
            ui.p.text_in(gain, &format!("{:+.0} dB", layer.gain), Text::new(theme.font_small, hot).align(Align::Right));
            if it.hovered || remove.hovered || i == chosen {
                ui.p.text_in(cross, "x", Text::new(theme.font_small, theme.text_dim).align(Align::Center));
            }
            if mute.clicked {
                self.core.edit_layer(i, |l| l.mute = !l.mute);
            } else if remove.clicked {
                self.core.edit(|n| n.layers.remove(i));
                self.core.set_view(|v| v.layer = chosen.saturating_sub(usize::from(i < chosen)));
                return;
            } else if it.pressed {
                self.core.set_view(|v| v.layer = i);
            }
        }
    }

    /// What notes do to each other.
    fn note_settings(&mut self, ui: &mut Ui, area: &mut Rect) {
        let pick = self.core.instrument().pick;
        let items = PICKS.map(|p| p.1);
        let at = PICKS.iter().position(|p| p.0 == pick).unwrap_or(0);
        if let Some(i) = ui.dropdown(Ui::id("pick"), area.take_top(24.0), &items, at) {
            self.core.edit(|n| n.pick = PICKS[i].0);
        }
        ui.p.text_in(area.take_top(18.0), "A new note does this, to the same:", ui.dim_style());
        let row = area.take_top(24.0);
        self.param_menu(ui, row.column(0, 2, 6.0), NEW_NOTE);
        self.param_menu(ui, row.column(1, 2, 6.0), NEW_NOTE_SCOPE);
        area.take_top(6.0);
        let row = area.take_top(24.0);
        ui.p.text_in(row.column(0, 2, 6.0), "One at a time", ui.dim_style());
        self.param_menu(ui, row.column(1, 2, 6.0), MONO);
        area.take_top(5.0);
        let row = area.take_top(20.0);
        self.param_bar(ui, row.column(0, 2, 6.0), GLIDE, "Glide");
        self.param_bar(ui, row.column(1, 2, 6.0), VOICES, "Voices");
    }

    /// Takes files dropped on `area` as new layers.
    pub(super) fn dropped(&mut self, ui: &mut Ui, area: Rect) {
        let drop = ui.drop_target(area);
        if drop.hovered {
            ui.p.rrect_stroke(area, 4.0, 2.0, ui.theme.accent);
        }
        for path in drop.files {
            self.core.add_layer(Layer::file(path));
        }
    }
}
