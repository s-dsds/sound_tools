//! The factory patches as somebody would hear them.

mod common;
use common::loudness::{db, loudness, peak, TARGET};
use horns_engine::presets::{factory_patches, factory_phrase};
use horns_engine::render::render;
use horns_engine::Patch;

#[test]
fn there_are_plenty_and_each_has_a_name_of_its_own() {
    let patches = factory_patches();
    assert!(patches.len() > 30, "{}", patches.len());
    assert_eq!(patches[0], Patch::init());
    for (i, p) in patches.iter().enumerate() {
        assert!(patches[..i].iter().all(|q| q.name != p.name), "{}", p.name);
        assert_eq!(Patch::from_json(p.to_json().as_bytes()).as_ref(), Ok(p));
        assert!(!factory_phrase(i).notes.is_empty());
    }
}

/// Breaks when a patch's `level` is no longer what was measured for it.
#[test]
fn every_patch_plays_its_phrase_about_as_loud_as_the_others() {
    let mut wrong = Vec::new();
    for (i, p) in factory_patches().iter().enumerate() {
        let phrase = factory_phrase(i);
        let sound = render(p, 48_000.0, &phrase.notes, phrase.bpm, phrase.seconds().min(8.0));
        assert!(sound.iter().flatten().all(|x| x.is_finite()), "{}", p.name);
        let (loud, peak) = (loudness(&sound), db(peak(&sound)));
        if (loud - TARGET).abs() > 2.0 || peak > -0.3 {
            wrong.push(format!("{}: {loud:.1} LUFS, peak {peak:.1} dB", p.name));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
