//! The patterns of all other sounds: small pictures with a name. A click puts one here to listen to it, a
//! drag takes it to one of the eight letters below.

use super::draw::print;
use super::{feel, rows, signs, stage, Page};
use crate::editor::{areas, bottom, widgets, Ctx};
use crate::looks::Look;
use std::sync::OnceLock;
use string_engine::params::{groove, GROOVE};
use string_engine::patch::{Groove, GROOVES};
use string_engine::{factory_patches, Kind};
use ui_kit::{Align, MouseCursor, Painter, Pos, Rect, Text, Ui};

const COLUMNS: usize = 3;
/// A card with the gap under it.
const ROW: f32 = 63.0;
const GAP: f32 = 7.0;
/// How far a list scrolls with one notch of the wheel.
const NOTCH: f32 = 40.0;
const SEARCH: &str = "groove-search";
/// How far something is pulled before it is on its way.
const PULLED: f32 = 5.0;

/// A pattern that comes with a preset.
pub struct Entry {
    pub name: String,
    /// The preset, and the slot there.
    pub patch: usize,
    pub slot: usize,
    feels: u16,
    /// Name, sound and category in small letters, to be searched.
    words: String,
}

/// All patterns of the presets of an instrument.
pub fn all(kind: Kind) -> &'static [Entry] {
    static ALL: [OnceLock<Vec<Entry>>; Kind::ALL.len()] = [const { OnceLock::new() }; Kind::ALL.len()];
    ALL[kind as usize].get_or_init(|| {
        let mut out = Vec::new();
        for (patch, p) in factory_patches(kind).iter().enumerate() {
            for (slot, g) in p.grooves.iter().enumerate().filter(|(_, g)| !g.is_empty()) {
                let name = if g.name().is_empty() { format!("Pattern {}", groove::SLOTS[slot]) } else { g.name().to_owned() };
                let words = format!("{name} {} {}", p.name, p.category).to_lowercase();
                out.push(Entry { name, patch, slot, feels: feel::of(p, g), words });
            }
        }
        out
    })
}

/// The patterns that are not of `sound`, are of one sort, and have all words that were typed.
fn listed(all: &[Entry], sounds: impl Fn(usize) -> bool, feel: Option<usize>, search: &str) -> Vec<usize> {
    let search = search.to_lowercase();
    let fits = |e: &Entry| {
        sounds(e.patch) && feel.is_none_or(|i| e.feels & 1 << i != 0) && search.split_whitespace().all(|word| e.words.contains(word))
    };
    all.iter().enumerate().filter(|(_, e)| fits(e)).map(|(i, _)| i).collect()
}

#[derive(Default)]
pub struct Shelf {
    search: String,
    feel: Option<usize>,
    /// What the sound was after the last pattern was tried in a slot: the next one takes its place, and
    /// one undo brings back what was there before them.
    tried: Option<(u64, usize)>,
}

/// A pattern in the hand.
pub struct Carry {
    pub name: String,
    pub groove: Groove,
    /// The slot it is from.
    from: Option<usize>,
    began: Option<Pos>,
    moved: bool,
}

impl Carry {
    pub fn new(name: String, groove: Groove, from: Option<usize>) -> Self {
        Self { name, groove, from, began: None, moved: false }
    }
}

/// Puts a pattern into a slot.
pub fn put(ctx: &mut Ctx, slot: usize, groove: Groove, name: &str) {
    ctx.change(|p| p.grooves[slot] = groove);
    ctx.notify(format!("{name} is in {} now", groove::SLOTS[slot]), false);
}

/// Where the parts of the card are.
pub(in crate::editor) struct Room {
    pub search: Rect,
    chips: Rect,
    list: Rect,
}

pub(in crate::editor) fn room(card: Rect) -> Room {
    let mut rest = card.inset_xy(14.0, 10.0);
    rest.take_top(20.0);
    let mut head = rest.take_top(22.0);
    rest.take_top(7.0);
    let search = head.take_left(136.0);
    head.take_left(8.0);
    Room { search, chips: head, list: Rect { h: 2.0 * ROW - GAP, ..rest } }
}

/// Card `i` of the list, scrolled by `offset`.
pub(in crate::editor) fn card(list: Rect, i: usize, offset: f32) -> Rect {
    let of = Rect { w: list.w - 9.0, ..list }.column(i % COLUMNS, COLUMNS, GAP);
    Rect::new(of.x, list.y + (i / COLUMNS) as f32 * ROW - offset, of.w, ROW - GAP)
}

/// The `i`th card as the list opens.
pub(in crate::editor) fn first_cards(shelf: Rect, i: usize) -> Rect {
    card(room(shelf).list, i, 0.0)
}

impl Page {
    pub(super) fn shelf(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
        let t = ui.theme;
        let entries = all(ctx.kind);
        let patches = factory_patches(ctx.kind);
        let doc = ctx.doc.clone();
        let mine = |i: usize| patches[i].name != doc.name;
        let mut shown = listed(entries, mine, self.shelf.feel, &self.shelf.search);
        widgets::card(ui, area, "Patterns of other sounds", &format!("{} patterns  \u{b7}  drag one onto a letter", shown.len()));
        let at = room(area);
        if self.filters(ui, &at, ctx) {
            shown = listed(entries, mine, self.shelf.feel, &self.shelf.search);
        }
        let id = Ui::id("groove-shelf");
        let rows = shown.len().div_ceil(COLUMNS);
        // A notch of the wheel is a row.
        let offset = ui.scroll(id, at.list, at.list.h + NOTCH * rows.saturating_sub(2) as f32) * ROW / NOTCH;
        let near = shown.iter().enumerate().map(|(k, i)| (*i, card(at.list, k, offset)));
        let near: Vec<(usize, Rect)> = near.filter(|(_, r)| r.bottom() > at.list.y && r.y < at.list.bottom()).collect();
        let mut over = None;
        for (i, rect) in &near {
            let entry = &entries[*i];
            let groove = &patches[entry.patch].grooves[entry.slot];
            let it = ui.interact(Ui::id_n(id, *i), rect.intersect(&at.list));
            if it.hovered || it.held {
                over = Some(*i);
                ui.set_cursor(if it.held { MouseCursor::HandGrabbing } else { MouseCursor::Hand });
                if it.hovered {
                    ctx.say(format!(
                        "{}, of {} ({})  \u{b7}  Click: try it in {}, undo brings yours back  \u{b7}  Drag it onto a letter below", entry.name,
                        patches[entry.patch].name, patches[entry.patch].category, groove::SLOTS[self.slot],
                    ));
                }
            }
            if it.pressed {
                self.carry = Some(Carry::new(entry.name.clone(), *groove, None));
            }
            if it.clicked && self.carry.as_ref().is_none_or(|c| !c.moved) {
                self.try_out(*groove, ctx);
            }
        }
        if shown.is_empty() {
            ui.p.text_in(Rect { h: 80.0, ..at.list }, "Nothing like that here", Text::new(12.0, t.text_dim).align(Align::Center));
            return;
        }
        let here = &ctx.doc.grooves[self.slot];
        let here = near.iter().find(|(i, _)| patches[entries[*i].patch].grooves[entries[*i].slot] == *here).map(|(i, _)| *i);
        let list = Rect { w: at.list.w - 8.0, ..at.list };
        let tag = print(
            near.iter().flat_map(|(i, r)| [*i as u64, r.y.to_bits().into()])
                .chain([over.map_or(0, |i| i as u64 + 1), here.map_or(0, |i| i as u64 + 1)]),
        );
        let look = ctx.look;
        ui.p.still("groove-shelf", list, tag, |p| {
            p.rect(list, t.panel);
            for (i, rect) in &near {
                let entry = &entries[*i];
                let patch = &patches[entry.patch];
                let ground = if over == Some(*i) { t.control } else { t.bg };
                p.rrect(*rect, 7.0, ground);
                if here == Some(*i) {
                    p.rrect_stroke(*rect, 7.0, 1.5, t.accent);
                }
                face(p, *rect, &entry.name, &patch.name, &patch.grooves[entry.slot], look);
            }
        });
    }

    /// The search field and the sorts. True if something changed.
    fn filters(&mut self, ui: &mut Ui, at: &Room, ctx: &mut Ctx) -> bool {
        let t = ui.theme;
        let id = Ui::id(SEARCH);
        let before = (self.shelf.search.clone(), self.shelf.feel);
        let done = ui.text_field(id, at.search, &mut self.shelf.search, 32);
        if done && ui.input.key(ui_kit::Key::Escape) {
            self.shelf.search.clear();
        }
        if self.shelf.search.is_empty() && !ui.is_editing(id) {
            signs::glass(&mut ui.p, Pos::new(at.search.x + 13.0, at.search.center().y), t.text_dim);
            ui.p.text_in(at.search.inset_xy(24.0, 0.0), "Search", Text::new(11.5, t.text_dim));
        }
        ctx.hover(ui, at.search, "Finds patterns by their name, their sound or its category.");
        let names: Vec<&str> = feel::names(ctx.kind).collect();
        let style = Text::new(10.5, t.text_dim).align(Align::Center);
        // Each as wide as its word, and what is left between them all.
        let words: f32 = names.iter().map(|name| ui.p.text_width(name, style.bold())).sum();
        let around = ((at.chips.w - words - 4.0 * (names.len() - 1) as f32) / names.len() as f32).clamp(6.0, 22.0);
        let mut row = at.chips;
        for (i, name) in names.iter().enumerate() {
            let rect = row.take_left(ui.p.text_width(name, style.bold()) + around);
            row.take_left(4.0);
            let it = ui.interact(Ui::id_n(Ui::id("groove-feel"), i), rect);
            let on = self.shelf.feel == Some(i);
            ui.p.rrect(rect, 0.5 * rect.h, if on { t.accent } else if it.hovered { t.control_hover } else { t.control });
            let ink = if on { ctx.look.ink } else { t.text };
            ui.p.text_in(rect, name, Text { color: ink, bold: on, ..style });
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                self.shelf.feel = (!on).then_some(i);
            }
            ctx.hover(ui, rect, if on { "Shows all patterns again." } else { "Shows only patterns of this sort." });
        }
        let changed = before != (self.shelf.search.clone(), self.shelf.feel);
        if changed {
            ui.set_scroll(Ui::id("groove-shelf"), 0.0);
        }
        changed
    }

    /// Puts a pattern in the place of the present one, and has the player use it.
    pub(super) fn try_out(&mut self, groove: Groove, ctx: &mut Ctx) {
        if self.shelf.tried == Some((ctx.core.revision(), self.slot)) {
            ctx.undo(true);
        }
        ctx.begin_gesture();
        self.change(ctx, |g| *g = groove);
        if !ctx.grooves_on() {
            ctx.set(GROOVE.at(groove::ON), 1.0);
        }
        ctx.end_gesture();
        self.forget_notes();
        self.shelf.tried = Some((ctx.core.revision(), self.slot));
        if !ctx.playing {
            ctx.notify("Press the round button, or hold a key, to hear it", false);
        }
    }

    /// What is on its way to a slot, over everything else.
    pub(super) fn carried(&mut self, ui: &mut Ui, ctx: &mut Ctx) {
        let Some(mut carry) = self.carry.take() else { return };
        let (t, mouse) = (ui.theme, ui.input.mouse);
        let began = *carry.began.get_or_insert(mouse);
        carry.moved |= began.distance(mouse) > PULLED;
        let bar = areas(ui.bounds, ctx.kind).bottom;
        let over = (0..GROOVES).find(|i| carry.moved && bottom::slot(bar, *i).inset(-2.0).contains(mouse));
        let over = over.filter(|i| carry.from != Some(*i));
        if !ui.input.down {
            if let Some(slot) = over.filter(|_| !ui.input.let_go) {
                put(ctx, slot, carry.groove, &carry.name);
            }
            return;
        }
        if carry.moved {
            for i in (0..GROOVES).filter(|i| carry.from != Some(*i)) {
                let slot = bottom::slot(bar, i);
                if over == Some(i) {
                    ui.p.rrect(slot, 7.0, t.accent);
                    ui.p.text_in(slot, groove::SLOTS[i], Text::new(12.0, ctx.look.ink).bold().align(Align::Center));
                }
                ui.p.rrect_stroke(slot.inset(-2.5), 9.0, 1.5, t.accent.alpha(if over == Some(i) { 1.0 } else { 0.6 }));
            }
            let size = (186.0, ROW - GAP);
            let x = (mouse.x - 0.5 * size.0).clamp(4.0, (ui.bounds.w - size.0 - 4.0).max(4.0));
            // It stays over the letters, so that they can be seen.
            let y = (mouse.y - size.1 - 8.0).min(bar.y - size.1 - 3.0).max(4.0);
            let rect = Rect::new(x, y, size.0, size.1);
            ui.p.shadow(rect, 7.0, 14.0, ui_kit::Color::BLACK.alpha(0.55));
            ui.p.rrect(rect, 7.0, t.control);
            ui.p.rrect_stroke(rect, 7.0, 1.5, t.accent);
            let words = match over {
                Some(i) if !ctx.doc.grooves[i].is_empty() => format!("Takes the place of {}", ctx.pattern_title(i)),
                Some(i) => format!("Into {}", groove::SLOTS[i]),
                None => "Onto a letter below".to_owned(),
            };
            face(&mut ui.p, rect, &carry.name, &words, &carry.groove, ctx.look);
            ctx.say(match over {
                Some(i) if ctx.doc.grooves[i].is_empty() => format!("Let go here to put {} into {}", carry.name, groove::SLOTS[i]),
                Some(i) => format!("Let go here to put {} into {} in the place of {}", carry.name, groove::SLOTS[i], ctx.pattern_title(i)),
                None => "Drop it on one of the letters below; anywhere else nothing happens".to_owned(),
            });
            ui.set_cursor(MouseCursor::HandGrabbing);
        }
        self.carry = Some(carry);
    }
}

/// A pattern with its name and where it is from.
fn face(p: &mut Painter, rect: Rect, name: &str, sound: &str, groove: &Groove, look: &Look) {
    let t = &look.theme;
    let mut inner = rect.inset_xy(9.0, 6.0);
    let mut words = inner.take_top(14.0);
    // Both on one line if they fit.
    let (big, small) = (Text::new(11.5, t.text).bold(), Text::new(10.0, t.text_dim));
    let (a, b) = (p.text_width(name, big), p.text_width(sound, small));
    if a + b + 10.0 <= words.w {
        p.text_in(words.take_right(b + 1.0), sound, small);
        p.text_in(words, name, big);
        inner.take_top(6.0);
    } else {
        widgets::text_in(p, words, name, big);
        widgets::text_in(p, inner.take_top(11.0), sound, small);
        inner.take_top(2.0);
    }
    mini(p, inner, groove, look);
}

/// A pattern small: on the guitars how hard, on the basses how high.
fn mini(p: &mut Painter, rect: Rect, groove: &Groove, look: &Look) {
    let t = &look.theme;
    let steps = groove.active();
    // Short patterns are not blown up.
    let w = rect.w / steps.len().max(16) as f32;
    let beat = super::edit::beat(groove.grid);
    for (i, step) in steps.iter().enumerate() {
        let x = rect.x + i as f32 * w;
        let dead = step.on && rows::is_dead(look.kind, step.style);
        if !step.on {
            let color = t.text_dim.alpha(if i % beat == 0 { 0.6 } else { 0.3 });
            p.rect(Rect::new(x, rect.bottom() - 1.5, w - 1.5, 1.5), color);
        } else if dead || look.kind.is_guitar() {
            let h = (step.velocity.clamp(0.15, 1.0) * rect.h * if dead { 0.6 } else { 1.0 }).max(3.0);
            p.rrect(Rect::new(x, rect.bottom() - h, w - 1.5, h), 1.0, stage::tone(look, step.style));
        } else {
            let up = rows::rung(step.degree) as f32 / (rows::LADDER.len() - 1) as f32;
            let long = super::edit::sounds_for(groove, i).max(1.0) * w - 1.5;
            p.rrect(Rect::new(x, rect.bottom() - 5.0 - up * (rect.h - 5.0), long, 4.0), 1.5, stage::tone(look, step.style));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Core;
    use crate::looks;

    #[test]
    fn every_factory_pattern_is_on_the_shelf_once() {
        for kind in Kind::INSTRUMENTS {
            let there: usize = factory_patches(kind).iter().map(|p| p.grooves.iter().filter(|g| !g.is_empty()).count()).sum();
            assert_eq!(all(kind).len(), there);
            assert!(there > 60 && all(kind).iter().all(|e| !e.name.is_empty()), "{kind:?}: {there}");
            assert_eq!(listed(all(kind), |_| true, None, "  ").len(), there);
        }
    }

    #[test]
    fn typed_words_find_name_sound_and_category() {
        for kind in Kind::INSTRUMENTS {
            let entries = all(kind);
            for e in entries.iter().step_by(7) {
                let sound = &factory_patches(kind)[e.patch].name;
                let found = listed(entries, |_| true, None, &format!("{} {}", e.name.to_uppercase(), sound));
                assert!(found.iter().any(|i| entries[*i].name == e.name), "{}", e.name);
            }
            assert!(listed(entries, |_| true, None, "xyzzy").is_empty() && listed(entries, |_| false, None, "").is_empty());
        }
    }

    #[test]
    fn patterns_tried_one_after_the_other_are_one_step_to_undo() {
        for kind in Kind::INSTRUMENTS {
            let core = Core::with_folder(kind, None);
            let mut ctx = Ctx::new(core.clone(), looks::of(kind));
            let mut page = Page { slot: 2, ..Page::default() };
            let before = core.doc();
            let on = GROOVE.at(groove::ON);
            for e in &all(kind)[..4] {
                let groove = factory_patches(kind)[e.patch].grooves[e.slot];
                page.try_out(groove, &mut ctx);
                assert!(core.doc().grooves[2] == groove && core.params.get(on) == 1.0 && core.doc().name == before.name);
            }
            core.undo();
            assert!(core.doc().grooves == before.grooves && core.params.get(on) == 0.0, "{kind:?}");
            assert!(!core.can_undo());
            // Something else in between: that is a step of its own.
            page.try_out(factory_patches(kind)[all(kind)[0].patch].grooves[all(kind)[0].slot], &mut ctx);
            page.change(&mut ctx, |g| g.steps[1].on ^= true);
            page.try_out(factory_patches(kind)[all(kind)[1].patch].grooves[all(kind)[1].slot], &mut ctx);
            assert_eq!(std::iter::from_fn(|| core.undo().then_some(())).count(), 3);
            core.shutdown();
        }
    }
}
