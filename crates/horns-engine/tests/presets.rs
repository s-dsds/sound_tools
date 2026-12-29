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
/// The peak says how far the crests go into the rounding at the output: 2 dB over at the most.
#[test]
fn every_patch_plays_its_phrase_about_as_loud_as_the_others() {
    let patches = factory_patches();
    let off = &|i: usize| {
        let (p, phrase) = (&patches[i], factory_phrase(i));
        let sound = render(p, 48_000.0, &phrase.notes, phrase.bpm, phrase.seconds().min(8.0));
        assert!(sound.iter().flatten().all(|x| x.is_finite()), "{}", p.name);
        let (loud, peak) = (loudness(&sound), db(peak(&sound)));
        // The clean ones leave the rounding alone (at -1 dB it takes 0.2 dB), so hits are quieter.
        let (under, most) = if p.category.starts_with("Clean") { (5.0, -0.9) } else { (2.0, -0.1) };
        (loud > TARGET + 2.0 || loud < TARGET - under || peak > most).then(|| format!("{}: {loud:.1} LUFS, peak {peak:.1} dB", p.name))
    };
    // Some minutes of music: on a few threads it takes seconds.
    const THREADS: usize = 4;
    let part = &|n: usize| (n..patches.len()).step_by(THREADS).filter_map(off).collect::<Vec<_>>();
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let all: Vec<_> = (0..THREADS).map(|n| scope.spawn(move || part(n))).collect();
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
}
