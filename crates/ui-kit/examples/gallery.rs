//! Every widget on one page. `gallery [out.png]` saves a snapshot and exits when a path is given.

use ui_kit::window::Snapshot;
use ui_kit::{open, Align, App, KnobStyle, Rect, Text, Ui, WindowOptions};

struct Gallery {
    knobs: [f64; 4],
    slider: f64,
    on: bool,
    choice: usize,
    name: String,
    clicks: u32,
    dropped: Vec<String>,
}

impl App for Gallery {
    fn frame(&mut self, ui: &mut Ui) {
        let t = ui.theme.clone();
        let mut area = ui.bounds.inset(16.0);
        let header = area.take_top(32.0);
        ui.p.text_in(header, "ui-kit gallery", Text::new(t.font_large, t.text).bold());
        ui.p.text_in(header, &format!("{} clicks", self.clicks), Text::new(t.font, t.text_dim).align(Align::Right));

        area.take_top(8.0);
        let panel = area.take_top(120.0);
        ui.panel(panel);
        let inner = panel.inset(12.0);
        let names = ["Speed", "Depth", "Cut", "Weight"];
        for (i, name) in names.iter().enumerate() {
            let rect = inner.column(i, 6, 8.0);
            let text = format!("{:.0} %", self.knobs[i] * 100.0);
            let style = KnobStyle { label: name, value_text: &text, bipolar: i == 1, color: if i == 2 { t.accent2 } else { t.accent } };
            if let Some(v) = ui.knob(Ui::id_n(Ui::id("knob"), i), rect, self.knobs[i], 0.5, style).value {
                self.knobs[i] = v;
            }
        }
        let right = Rect::new(inner.column(4, 6, 8.0).x, inner.y, inner.column(4, 6, 8.0).w * 2.0 + 8.0, inner.h);
        if ui.toggle(Ui::id("motor"), right.row(0, 3, 6.0), "Motor", self.on, t.accent) {
            self.on = !self.on;
        }
        if let Some(v) = ui.slider(Ui::id("slider"), right.row(1, 3, 6.0), self.slider, 0.5, t.accent2).value {
            self.slider = v;
        }
        if let Some(i) = ui.dropdown(Ui::id("mode"), right.row(2, 3, 6.0), &["One shot", "Loop", "Gate"], self.choice) {
            self.choice = i;
        }

        area.take_top(12.0);
        let mut row = area.take_top(30.0);
        if ui.button(Ui::id("load"), row.take_left(110.0), "Load sample") {
            self.clicks += 1;
        }
        row.take_left(8.0);
        if ui.button_ex(Ui::id("sel"), row.take_left(90.0), "Selected", true, t.accent) {
            self.clicks += 1;
        }
        row.take_left(8.0);
        ui.text_field(Ui::id("name"), row.take_left(180.0), &mut self.name, 32);

        area.take_top(12.0);
        let drop = ui.drop_target(area);
        for file in &drop.files {
            self.dropped.push(file.file_name().map_or_else(|| file.display().to_string(), |n| n.to_string_lossy().into_owned()));
        }
        ui.well(area);
        if drop.hovered {
            ui.p.rrect_stroke(area, t.radius, 2.0, t.accent);
        }
        ui.caption(area.inset(10.0).row(0, 6, 0.0), "DROP FILES HERE");
        let list = area.inset(10.0);
        for (i, name) in self.dropped.iter().rev().take(4).enumerate() {
            ui.p.text_in(Rect::new(list.x, list.y + 22.0 + i as f32 * 18.0, list.w, 18.0), name, Text::new(t.font, t.text));
        }
    }
}

fn main() {
    let snapshot = std::env::args().nth(1).map(|path| Snapshot { path: path.into(), frame: 3 });
    let options = WindowOptions { title: "ui-kit gallery".into(), width: 640.0, height: 360.0, snapshot, ..WindowOptions::default() };
    let app = Gallery { knobs: [0.5, 0.75, 1.0, 0.15], slider: 0.6, on: true, choice: 1, name: "Baby".into(), clicks: 0, dropped: Vec::new() };
    let window = open(options, None, move |_| app).expect("cannot open window");
    window.run_until_closed().expect("window failed");
}
