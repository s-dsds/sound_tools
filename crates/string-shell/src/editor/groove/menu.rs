//! The menu of a step: everything about it that cannot be drawn.

use crate::editor::Editor;
use string_engine::patch::{Degree, Part, Step, Stroke};
use ui_kit::{MenuItem, Rect, Ui};

/// Semitones on offer.
const SHIFTS: [i8; 13] = [12, 7, 5, 3, 2, 1, 0, -1, -2, -3, -5, -7, -12];
const LENGTHS: [(&str, f32); 7] = [
    ("Tick", 0.15), ("Short", 0.4), ("Full", 0.9), ("Tied to the next", 1.0), ("Two steps", 2.0), ("Four steps", 4.0),
    ("Until the next note", Step::LONGEST),
];

/// The rows of the menu.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    Switch,
    Style,
    Strings,
    Note,
    Stroke,
    Shift,
    Length,
}

fn rows(guitar: bool) -> &'static [Row] {
    use Row::*;
    if guitar { &[Switch, Style, Strings, Note, Stroke, Shift, Length] } else { &[Switch, Style, Note, Shift, Length] }
}

fn shift_name(n: i8) -> String {
    match n {
        0 => "As it is".into(),
        _ => format!("{n:+}"),
    }
}

impl Editor {
    pub(super) fn open_step_menu(&mut self, ui: &mut Ui, i: usize, anchor: Rect) {
        let step = self.doc.grooves[self.slot()].steps[i];
        // The entry that holds now is marked.
        let mark = |on: bool, name: &str| MenuItem::new(if on { format!("\u{2022} {name}") } else { format!("   {name}") });
        let items = rows(self.kind.is_guitar())
            .iter()
            .map(|row| match row {
                Row::Switch => MenuItem::new(if step.on { "Take it out" } else { "Put a note here" }),
                Row::Style => MenuItem::submenu(
                    "Style",
                    self.kind.styles().iter().enumerate().map(|(k, s)| mark(
                        usize::from(step.style) == k, s.name,
                    ).with_swatch(self.look.family(k))).collect(),
                ),
                Row::Strings => MenuItem::submenu(
                    "Strings",
                    Part::ALL.iter().map(|p| mark(
                        step.part == *p, if *p == Part::Note { "Single note" } else { p.name() },
                    )).collect(),
                ),
                Row::Note => {
                    let name = if self.kind.is_guitar() { "Single note" } else { "Note" };
                    let one = !self.kind.is_guitar() || step.part == Part::Note;
                    MenuItem::submenu(name, Degree::ALL.iter().map(|d| mark(one && step.degree == *d, d.name())).collect())
                }
                Row::Stroke => MenuItem::submenu("Stroke", Stroke::ALL.iter().map(|s| mark(step.stroke == *s, s.name())).collect()),
                Row::Shift => MenuItem::submenu(
                    "Semitones", SHIFTS.iter().map(|n| mark(step.shift == *n, &shift_name(*n))).collect(),
                ),
                Row::Length => MenuItem::submenu(
                    "Length", LENGTHS.iter().map(|(name, l)| mark((step.length - l).abs() < 0.01, name)).collect(),
                ),
            })
            .collect();
        self.groove.menu = Some(i);
        ui.open_menu_tree(Ui::id("step-menu"), anchor, items);
    }

    pub(super) fn step_menu_result(&mut self, ui: &mut Ui) {
        let Some(path) = ui.menu_tree_result(Ui::id("step-menu")) else { return };
        let Some(i) = self.groove.menu.take() else { return };
        let guitar = self.kind.is_guitar();
        let Some(row) = path.first().and_then(|n| rows(guitar).get(*n)) else { return };
        let k = path.get(1).copied().unwrap_or(0);
        let brush = self.new_step();
        self.change_groove(|g| {
            let step = &mut g.steps[i];
            if !step.on {
                // Choosing how a note is to be played there puts one there.
                *step = Step { on: true, wah: step.wah, ..brush };
                if *row == Row::Switch {
                    return;
                }
            }
            match row {
                Row::Switch => step.on = false,
                Row::Style => step.style = k as u8,
                Row::Strings => step.part = Part::ALL.get(k).copied().unwrap_or_default(),
                Row::Note => {
                    step.degree = Degree::ALL.get(k).copied().unwrap_or_default();
                    if guitar {
                        step.part = Part::Note;
                    }
                }
                Row::Stroke => step.stroke = Stroke::ALL.get(k).copied().unwrap_or_default(),
                Row::Shift => step.shift = SHIFTS.get(k).copied().unwrap_or(0),
                Row::Length => step.length = LENGTHS.get(k).map_or(Step::OFF.length, |l| l.1),
            }
        });
        let step = self.doc.grooves[self.slot()].steps[i];
        if step.on {
            self.groove.brush = Some(step);
        }
    }
}
