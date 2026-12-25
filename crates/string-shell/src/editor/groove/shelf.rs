//! The menu of all patterns that come with the presets of this instrument.

use crate::editor::{widgets, Editor};
use string_engine::{factory_patches, Patch};
use ui_kit::{MenuItem, Rect, Ui};

/// The most presets a menu lists without sorting them by category.
const FEW: usize = 10;

/// A row of the menu.
#[derive(Clone, Debug, PartialEq)]
enum Entry {
    /// A pattern, by its preset and its slot there.
    Pattern(String, (usize, usize)),
    Group(String, Vec<Entry>),
}

/// The patterns of `patches`, grouped by preset, and those by category if there are too many.
fn entries(patches: &[Patch]) -> Vec<Entry> {
    let presets: Vec<(&str, Entry)> =
        patches.iter().enumerate().filter_map(|(i, p)| Some((p.category.as_str(), preset(i, p)?))).collect();
    if presets.len() <= FEW {
        return presets.into_iter().map(|p| p.1).collect();
    }
    let mut shelves: Vec<Entry> = Vec::new();
    for (category, entry) in presets {
        let there = shelves.iter_mut().find_map(|s| match s {
            Entry::Group(name, inside) if name == category => Some(inside),
            _ => None,
        });
        match there {
            Some(inside) => inside.push(entry),
            None => shelves.push(Entry::Group(category.to_owned(), vec![entry])),
        }
    }
    shelves
}

/// The patterns of one preset, if it has any. A single one needs no menu of its own.
fn preset(at: usize, patch: &Patch) -> Option<Entry> {
    let patterns: Vec<(String, usize)> = patch
        .grooves
        .iter()
        .enumerate()
        .filter(|(_, g)| !g.is_empty())
        .map(|(slot, g)| (if g.name().is_empty() { format!("Pattern {}", slot + 1) } else { g.name().to_owned() }, slot))
        .collect();
    match patterns.as_slice() {
        [] => None,
        [(name, slot)] => {
            let label = if *name == patch.name { name.clone() } else { format!("{}  \u{b7}  {name}", patch.name) };
            Some(Entry::Pattern(label, (at, *slot)))
        }
        _ => {
            let inside = patterns.into_iter().map(|(name, slot)| Entry::Pattern(name, (at, slot))).collect();
            Some(Entry::Group(patch.name.clone(), inside))
        }
    }
}

fn items(entries: &[Entry]) -> Vec<MenuItem> {
    entries
        .iter()
        .map(|e| match e {
            Entry::Pattern(name, _) => MenuItem::new(name.clone()),
            Entry::Group(name, inside) => MenuItem::submenu(name.clone(), items(inside)),
        })
        .collect()
}

/// The pattern that was picked, as preset and slot.
fn picked(entries: &[Entry], path: &[usize]) -> Option<(usize, usize)> {
    match (entries.get(*path.first()?)?, &path[1..]) {
        (Entry::Pattern(_, from), []) => Some(*from),
        (Entry::Group(_, inside), rest) => picked(inside, rest),
        _ => None,
    }
}

impl Editor {
    pub(super) fn pattern_menu(&mut self, ui: &mut Ui, rect: Rect) {
        let id = Ui::id("groove-patterns");
        let patches = factory_patches(self.kind);
        if widgets::icon_button(ui, id, rect, true, widgets::chevron) {
            ui.open_menu_tree(id, rect, items(&entries(patches)));
        }
        if let Some((preset, slot)) = ui.menu_tree_result(id).and_then(|path| picked(&entries(patches), &path)) {
            self.take_pattern(&patches[preset], slot);
        }
        self.hover(ui, rect, "All patterns of the presets: puts one here and leaves the sound as it is.");
    }

    /// Puts a pattern of `patch` into the slot on show.
    fn take_pattern(&mut self, patch: &Patch, slot: usize) {
        self.change_groove(|g| *g = patch.grooves[slot]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Core;
    use crate::looks;
    use crate::params::SLOT;
    use string_engine::Kind;

    /// The most rows a menu may have and still fit into the window.
    const MOST: usize = 24;

    /// Every pattern in the menu with the way to it.
    fn all(entries: &[Entry], way: &[usize], out: &mut Vec<(Vec<usize>, (usize, usize))>) {
        assert!((1..=MOST).contains(&entries.len()), "{} rows at {way:?}", entries.len());
        for (i, e) in entries.iter().enumerate() {
            let way = [way, &[i]].concat();
            match e {
                Entry::Pattern(name, from) => {
                    assert!(!name.is_empty());
                    out.push((way, *from));
                }
                Entry::Group(_, inside) => all(inside, &way, out),
            }
        }
    }

    #[test]
    fn every_factory_pattern_is_in_a_menu_that_fits_the_window() {
        for kind in Kind::ALL {
            let patches = factory_patches(kind);
            let menu = entries(patches);
            let mut found = Vec::new();
            all(&menu, &[], &mut found);
            for (way, from) in &found {
                assert_eq!(picked(&menu, way), Some(*from));
            }
            let there: usize = patches.iter().map(|p| p.grooves.iter().filter(|g| !g.is_empty()).count()).sum();
            assert_eq!(found.len(), there, "{}", kind.name());
            assert_eq!((picked(&menu, &[]), picked(&menu, &[99])), (None, None));
        }
    }

    #[test]
    fn a_pattern_goes_into_the_slot_on_show_and_one_undo_takes_it_out() {
        for kind in Kind::ALL {
            let core = Core::with_folder(kind, None);
            let mut editor = Editor::new(core.clone(), looks::of(kind));
            core.param_set(SLOT, 2.0);
            let before = core.doc();
            let mut found = Vec::new();
            all(&entries(factory_patches(kind)), &[], &mut found);
            let (preset, slot) = found[found.len() / 2].1;
            let patch = &factory_patches(kind)[preset];
            editor.take_pattern(patch, slot);
            let now = core.doc();
            assert!(now.grooves[2] == patch.grooves[slot] && now.name == before.name, "{}", kind.name());
            assert!((0..now.grooves.len()).all(|i| i == 2 || now.grooves[i] == before.grooves[i]));
            core.undo();
            assert!(core.doc().grooves == before.grooves);
            core.shutdown();
        }
    }

    #[test]
    fn many_presets_are_grouped_by_category_and_one_pattern_needs_no_menu_of_its_own() {
        let groove = factory_patches(Kind::Roots).iter().flat_map(|p| p.grooves).find(|g| !g.is_empty()).unwrap();
        let make = |name: &str, category: &str, n: usize| {
            (0..n).fold(Patch::named(Kind::Roots, name, category), |p, slot| p.groove(slot, groove))
        };
        let few = entries(&[make("One", "Dub", 1), make("Two", "Dub", 2), make("None", "Dub", 0)]);
        assert!(matches!(&few[..], [Entry::Pattern(name, (0, 0)), Entry::Group(two, inside)]
            if name.starts_with("One") && two == "Two" && inside.len() == 2));
        let many: Vec<Patch> = (0..30).map(|i| make(&format!("P{i}"), if i % 3 == 0 { "Dub" } else { "Roots" }, 1)).collect();
        let shelves = entries(&many);
        assert!(matches!(&shelves[..], [Entry::Group(a, dub), Entry::Group(b, roots)]
            if a == "Dub" && b == "Roots" && dub.len() == 10 && roots.len() == 20));
        assert_eq!(picked(&shelves, &[1, 2]), Some((4, 0)));
    }
}
