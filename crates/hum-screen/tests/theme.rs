//! The two themes are easy to read.

use hum_screen::{Color, Theme};

#[test]
fn text_reads_well_on_every_ground_in_both_themes() {
    for t in Theme::ALL {
        for (ground, on) in [
            ("background", t.background), ("panel", t.panel), ("raised", t.raised), ("cursor row", t.cursor_row()),
            ("play row", t.play_row()), ("selection", t.selection()),
        ]
        {
            assert!(t.text.contrast(on) >= 7.0, "{}: text on {ground}: {}", t.name, t.text.contrast(on));
        }
        for (name, color, least) in [
            ("dim", t.dim, 5.0), ("faint", t.faint, 2.2), ("accent", t.accent, 7.0), ("live", t.live, 7.0),
            ("audio", t.audio, 4.5), ("note", t.note, 4.5), ("control", t.control, 4.5), ("record", t.record, 4.5),
            ("good", t.good, 4.5),
        ]
        {
            let least_here = color.contrast(t.background).min(color.contrast(t.panel));
            assert!(least_here >= least, "{}: {name} {least_here}", t.name);
        }
        assert!(t.on_accent.contrast(t.accent) >= 7.0);
        assert!(t.text.contrast(t.background) < 17.0, "{}: glaring", t.name);
    }
}

#[test]
fn colours_that_stand_for_different_things_can_be_told_apart() {
    let apart = |a: Color, b: Color| {
        [(a.r, b.r), (a.g, b.g), (a.b, b.b)].iter().map(|(a, b)| (f32::from(*a) - f32::from(*b)).powi(2)).sum::<f32>().sqrt()
    };
    for t in Theme::ALL {
        let signals = [t.accent, t.live, t.audio, t.note, t.control, t.record, t.good];
        for (i, a) in signals.iter().enumerate() {
            for b in &signals[i + 1..] {
                assert!(apart(*a, *b) > 60.0, "{}: {a:?} and {b:?}", t.name);
            }
        }
        let steps = [t.background, t.panel, t.raised, t.grid, t.faint, t.dim, t.text];
        let light = steps.map(|color| color.contrast(Color::BLACK));
        assert!(light.is_sorted(), "{}: from dark to light: {light:?}", t.name);
    }
}

#[test]
fn themes_are_found_by_name_and_amber_is_the_default() {
    assert_eq!(Theme::default().name, "amber");
    assert_eq!(Theme::by_name("slate").map(|t| t.panel), Some(Theme::SLATE.panel));
    assert!(Theme::by_name("pink").is_none());
}
