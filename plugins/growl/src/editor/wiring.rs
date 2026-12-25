//! Modulation by hand: dragging a source onto a knob, and the menu of a knob's connections.

use super::knobs::{Dial, Typing};
use super::links;
use super::look;
use super::{Editor, Page, Tab};
use bass_engine::params;
use bass_engine::Source;
use ui_kit::{Align, Interaction, MenuItem, MouseCursor, Pos, Rect, Text, Ui};

/// How far the pointer goes before a press becomes a drag.
const SLACK: f32 = 5.0;
/// How long a dragged source rests on a tab before the tab opens.
const DWELL: f64 = 0.35;

/// A source in the hand.
pub(super) struct Wire {
    pub source: Source,
    from: Pos,
    /// It has left the place where it was pressed: this is no click.
    moved: bool,
    /// The parameter under the pointer that can take it.
    over: Option<usize>,
    /// The tab it rests on, and since when.
    resting: Option<(Rest, f64)>,
}

/// Something that opens when a dragged source rests on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Rest {
    Page(Page),
    Tab(Tab),
}

/// The menu open on a knob.
pub(super) struct KnobMenu {
    index: usize,
    slots: Vec<usize>,
}

/// What a row of a knob's menu does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    Add(Source),
    Remove(usize),
    Switch(usize),
    Center(usize),
    Invert(usize),
    Type,
    Reset,
}

/// The sources offered in menus, by family.
pub(super) const FAMILIES: [(&str, &[Source]); 5] = {
    use Source::*;
    [
        ("Wobble and Steps", &[Wobble, Steps, Chaos]),
        ("LFOs", &[Lfo1, Lfo2, Lfo3, Lfo4]),
        ("Envelopes", &[Env1, Env2, Env3]),
        ("Macros", &[Macro1, Macro2, Macro3, Macro4, Macro5, Macro6, Macro7, Macro8]),
        ("Playing", &[Velocity, Key, ModWheel, PitchBend, Pressure, Random, Alternate]),
    ]
};

const MENU: &str = "knob-menu";

/// What the row at `path` of a knob's menu does; `slots` are the knob's connections.
fn action(path: &[usize], slots: &[usize]) -> Option<Do> {
    let (&first, rest) = path.split_first()?;
    if let Some(&slot) = slots.get(first) {
        return Some(match rest.first()? {
            0 => Do::Center(slot),
            1 => Do::Invert(slot),
            2 => Do::Switch(slot),
            3 => Do::Remove(slot),
            _ => return None,
        });
    }
    match first - slots.len() {
        0 => FAMILIES.get(*rest.first()?)?.1.get(*rest.get(1)?).map(|s| Do::Add(*s)),
        1 => Some(Do::Type),
        2 => Some(Do::Reset),
        _ => None,
    }
}

impl Editor {
    /// A source is being dragged.
    pub(super) fn wiring(&self) -> bool {
        self.wire.as_ref().is_some_and(|w| w.moved)
    }

    /// Makes `rect` something `source` can be dragged from. `clicked` in the result means it was
    /// not a drag.
    pub(super) fn drag_source(&mut self, ui: &mut Ui, id: u64, rect: Rect, source: Source) -> Interaction {
        let mut it = ui.interact(id, rect);
        if it.pressed {
            self.wire = Some(Wire { source, from: ui.input.mouse, moved: false, over: None, resting: None });
        }
        if it.held && it.from_press.distance(Pos::default()) > SLACK {
            if let Some(wire) = &mut self.wire {
                wire.moved = true;
            }
        }
        if self.wiring() {
            it.clicked = false;
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        it
    }

    /// Lights parameter `index` up while a source is dragged, and notes when it is over it.
    pub(super) fn catch(&mut self, ui: &mut Ui, index: usize, cell: Rect, dial: &Dial) {
        let Some(wire) = self.wire.as_mut().filter(|w| w.moved) else { return };
        if !params::table()[index].modulatable() {
            return;
        }
        let color = look::source_color(wire.source);
        let over = cell.contains(ui.input.mouse);
        if over {
            wire.over = Some(index);
            ui.p.circle(dial.center, dial.radius + 5.0, color.alpha(0.3));
        }
        ui.p.circle_stroke(dial.center, dial.radius + 5.0, if over { 2.2 } else { 1.0 }, color.alpha(if over { 1.0 } else { 0.55 }));
    }

    /// Opens `what` when a dragged source has rested on `rect` for a moment.
    pub(super) fn open_when_resting(&mut self, ui: &mut Ui, rect: Rect, what: Rest) {
        let time = self.time;
        let Some(wire) = self.wire.as_mut().filter(|w| w.moved && rect.contains(ui.input.mouse)) else { return };
        match wire.resting {
            Some((there, since)) if there == what => {
                if time - since > DWELL {
                    match what {
                        Rest::Page(page) => self.page = page,
                        Rest::Tab(tab) => self.tab = tab,
                    }
                }
            }
            _ => wire.resting = Some((what, time)),
        }
        ui.request_redraw();
    }

    /// Before anything is drawn.
    pub(super) fn start_wiring_frame(&mut self) {
        if let Some(wire) = &mut self.wire {
            wire.over = None;
        }
    }

    /// After everything else: the cable to the pointer, and the connection when it is let go.
    pub(super) fn finish_wiring(&mut self, ui: &mut Ui) {
        if !ui.input.down {
            let Some(wire) = self.wire.take().filter(|w| w.moved && !ui.input.let_go) else { return };
            if let Some(index) = wire.over {
                self.connect(wire.source, index);
            }
            return;
        }
        let Some(wire) = self.wire.as_ref().filter(|w| w.moved) else { return };
        let color = look::source_color(wire.source);
        let (a, b) = (wire.from, ui.input.mouse);
        // A cable that hangs a little.
        let sag = 20.0 + 0.12 * a.distance(b);
        let line: Vec<Pos> = (0..=24)
            .map(|i| {
                let u = i as f32 / 24.0;
                Pos::new(a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * u + sag * 4.0 * u * (1.0 - u))
            })
            .collect();
        look::glow_line(&mut ui.p, &line, 2.2, color);
        ui.p.circle(a, 4.0, color);
        ui.p.circle(b, 5.0, color);
        let name = links::source_name(&self.doc, wire.source);
        let text = match wire.over {
            Some(index) => format!("{name} \u{2192} {}", params::table()[index].name),
            None => name.clone(),
        };
        let style = Text::new(11.5, look::INK).bold();
        let w = ui.p.text_width(&text, style) + 16.0;
        let x = (b.x + 12.0).min(ui.bounds.right() - w - 4.0);
        let tag = Rect::new(x, (b.y - 30.0).max(4.0), w, 20.0);
        ui.p.shadow(tag, 5.0, 8.0, ui_kit::Color::BLACK.alpha(0.6));
        ui.p.rrect(tag, 5.0, color);
        ui.p.text_in(tag, &text, style.align(Align::Center));
        self.hint = match wire.over {
            Some(_) => "Let go to connect them".to_owned(),
            None => format!("Drop {name} on a ringed knob to modulate it  \u{b7}  Rest on a page or tab to open it"),
        };
        ui.set_cursor(MouseCursor::Hand);
    }

    /// Connects `source` to parameter `index`, or says why not.
    pub(super) fn connect(&mut self, source: Source, index: usize) {
        let position = self.core.params.normalized(index) as f32;
        match self.change(|patch| links::connect(&mut patch.slots, source, index, position)) {
            Ok(slot) => {
                self.touched = Some(slot);
                let amount = self.doc.slots.get(slot).map_or(String::new(), |s| links::amount_text(s.amount));
                let text = format!("{} \u{2192} {} {amount}: drag the coloured dot beside the knob for more or less", links::source_name(&self.doc, source), params::table()[index].name);
                self.notify(text, false);
            }
            Err(refusal) => self.notify(refusal.text(), true),
        }
    }

    pub(super) fn open_knob_menu(&mut self, ui: &mut Ui, index: usize, anchor: Rect) {
        let p = &params::table()[index];
        let slots = if p.modulatable() { self.links[index].clone() } else { Vec::new() };
        let mut items: Vec<MenuItem> = slots
            .iter()
            .filter_map(|&i| self.doc.slots.get(i))
            .map(|s| {
                let tick = |on: bool, text: &str| MenuItem::new(if on { format!("\u{2713} {text}") } else { text.to_owned() });
                let label = format!("{}  {}{}", links::source_name(&self.doc, s.source), links::amount_text(s.amount), if s.off { " (off)" } else { "" });
                let more = vec![tick(s.centered, "Both ways"), MenuItem::new("Invert"), MenuItem::new(if s.off { "Turn on" } else { "Turn off" }), MenuItem::new("Remove")];
                MenuItem::submenu(label, more).with_swatch(look::source_color(s.source))
            })
            .collect();
        let family = |(name, sources): &(&str, &[Source])| {
            let rows = sources.iter().map(|s| MenuItem::new(links::source_name(&self.doc, *s)).with_swatch(look::source_color(*s))).collect();
            MenuItem::submenu(*name, rows)
        };
        items.push(MenuItem::submenu("Modulate with", FAMILIES.iter().map(family).collect()).with_disabled(!p.modulatable()));
        items.push(MenuItem::new("Type a value..."));
        items.push(MenuItem::new(format!("Reset to {}", self.in_words(index, f64::from(p.spec.default)))));
        self.menu = Some(KnobMenu { index, slots });
        ui.open_menu_tree(Ui::id(MENU), anchor, items);
    }

    /// Does what was picked from a knob's menu.
    pub(super) fn knob_menu_result(&mut self, ui: &mut Ui) {
        let Some(path) = ui.menu_tree_result(Ui::id(MENU)) else { return };
        let Some(KnobMenu { index, slots }) = self.menu.take() else { return };
        let key = &params::table()[index].key;
        let Some(action) = action(&path, &slots) else { return };
        match action {
            Do::Add(source) => self.connect(source, index),
            Do::Type => {
                self.typing = Some(Typing { index, text: String::new(), seen: true });
                ui.set_focus(Ui::id("typed-value"));
            }
            Do::Reset => {
                let def = self.core.params.def(index);
                self.core.param_set(index, def.default);
            }
            Do::Remove(i) | Do::Switch(i) | Do::Center(i) | Do::Invert(i) => {
                // The sound may be another one by now.
                if self.doc.slots.get(i).is_none_or(|s| s.target != *key) {
                    return;
                }
                self.touched = None;
                self.change(|patch| {
                    let Some(slot) = patch.slots.get_mut(i) else { return };
                    match action {
                        Do::Remove(_) => drop(patch.slots.remove(i)),
                        Do::Switch(_) => slot.off = !slot.off,
                        Do::Center(_) => slot.centered = !slot.centered,
                        _ => slot.amount = -slot.amount,
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_of_a_knobs_menu_do_what_they_say() {
        let slots = [4, 9];
        assert_eq!(action(&[0, 3], &slots), Some(Do::Remove(4)));
        assert_eq!(action(&[1, 0], &slots), Some(Do::Center(9)));
        assert_eq!(action(&[1, 1], &slots), Some(Do::Invert(9)));
        assert_eq!(action(&[2, 0, 0], &slots), Some(Do::Add(Source::Wobble)));
        assert_eq!(action(&[0, 1, 3], &[]), Some(Do::Add(Source::Lfo4)));
        assert_eq!(action(&[3], &slots), Some(Do::Type));
        assert_eq!(action(&[2], &[]), Some(Do::Reset));
        for odd in [&[][..], &[0], &[2, 9, 9], &[7], &[1, 7]] {
            assert_eq!(action(odd, &slots), None, "{odd:?}");
        }
    }

    #[test]
    fn the_menus_offer_every_source_once() {
        let mut all: Vec<usize> = FAMILIES.iter().flat_map(|(_, s)| s.iter().map(|s| s.index())).collect();
        all.sort_unstable();
        assert_eq!(all, (0..Source::COUNT).collect::<Vec<_>>());
    }
}
