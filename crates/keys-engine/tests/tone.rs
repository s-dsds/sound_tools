//! What makes the tone: touch, pickups, switches.

mod common;
use common::*;
use keys_engine::Patch;

const H: [f64; 8] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];

fn struck(patch: &Patch, key: u8, velocity: f32) -> Vec<f32> {
    play(patch, &[(0.0, Do::On(key, velocity))], 0.8)
}

/// Power of the harmonics over the first against it, dB.
fn richness(x: &[f32], f: f64) -> f64 {
    let h = partials(x, f, &H, 0.1, 0.3);
    let over: f64 = h[1..].iter().map(|d| 10f64.powf(d / 10.0)).sum();
    10.0 * over.log10() - h[0]
}

#[test]
fn a_harder_touch_changes_the_tone_and_not_only_the_loudness() {
    for (model, name, least) in [(TINE, "tine", 12.0), (REED, "reed", 8.0)] {
        let rich = [0.2, 0.5, 0.8, 1.0].map(|v| richness(&struck(&bare(model), 55, v), hz(55.0)));
        println!("{name}: harmonics against the note at 4 touches: {rich:.1?} dB");
        assert!(rich.windows(2).all(|w| w[1] > w[0]), "{name}: {rich:.1?}");
        assert!(rich[3] - rich[0] > least, "{name}: {rich:.1?}");
        // Soft, it is nearly a sine.
        assert!(rich[0] < -13.0, "{name}: {rich:.1?}");
    }
    // The strings carry all harmonics at any touch; there it is the top that opens.
    let bright = [0.1, 0.5, 1.0].map(|v| brightness(&struck(&bare(STRINGS).pick("strings_pickup", "Upper"), 45, v)[..at(0.2)]));
    println!("strings: {bright:.0?} Hz");
    assert!(bright[1] > 1.15 * bright[0] && bright[2] > 1.15 * bright[1], "{bright:.0?}");
}

#[test]
fn the_loudness_follows_the_touch_smoothly() {
    for (model, name, range) in [(TINE, "tine", 14.0..34.0), (REED, "reed", 12.0..34.0), (STRINGS, "strings", 5.0..18.0)] {
        for key in [40, 60, 84] {
            let level: Vec<f64> = (1..=10).map(|v| db(rms(&struck(&bare(model), key, v as f32 / 10.0)[..at(0.4)]))).collect();
            assert!(level.windows(2).all(|w| w[1] > w[0] - 0.3 && w[1] - w[0] < 8.0), "{name} {key}: {level:.1?}");
            assert!(range.contains(&(level[9] - level[0])), "{name} {key}: {:.1}", level[9] - level[0]);
        }
    }
    let flat = bare(TINE).with("keys_dynamics", 0.0);
    let apart = db(rms(&struck(&flat, 60, 1.0))) - db(rms(&struck(&flat, 60, 0.1)));
    assert!(apart.abs() < 1.0, "with no dynamics every touch is the same: {apart:.2} dB");
}

#[test]
fn a_tine_in_the_middle_of_its_pickup_sounds_the_octave_and_to_a_side_the_note() {
    let h = |height: f32| partials(&struck(&bare(TINE).with("tine_height", height), 55, 0.5), hz(55.0), &H[..4], 0.1, 0.4);
    let (middle, side) = (h(0.0), h(0.5));
    println!("middle {middle:.1?} side {side:.1?}");
    // Dead centre: all odd partials go (Shear 2011, figure 2.5).
    assert!(middle[1] - middle[0] > 25.0 && middle[3] - middle[2] > 25.0);
    assert!(side[0] - side[1] > 6.0);
    // It does not matter to which side, but for the polarity.
    let other = h(-0.5);
    assert!(side.iter().zip(&other).all(|(a, b)| (a - b).abs() < 0.5), "{side:.1?} {other:.1?}");
}

#[test]
fn a_closer_pickup_barks() {
    for (model, name, key) in [(TINE, "tine", "tine_gap"), (REED, "reed", "reed_gap")] {
        // From the third harmonic up: the balance of the first two is set by the height.
        let rich = [0.9, 0.5, 0.1].map(|gap| {
            let h = partials(&struck(&bare(model).with(key, gap), 48, 0.7), hz(48.0), &H, 0.1, 0.3);
            let power = |h: &[f64]| 10.0 * h.iter().map(|d| 10f64.powf(d / 10.0)).sum::<f64>().log10();
            power(&h[2..]) - power(&h[..2])
        });
        println!("{name}: {rich:.1?}");
        assert!(rich[1] > rich[0] + 2.0 && rich[2] > rich[1] + 1.0, "{name}: {rich:.1?}");
    }
    let level = |gap: f32| db(rms(&struck(&bare(TINE).with("tine_gap", gap), 60, 0.4)));
    assert!(level(0.2) > level(0.8) + 1.0, "and is louder: {:.1} {:.1}", level(0.2), level(0.8));
}

#[test]
fn the_chime_of_the_tine_is_where_it_was_measured_and_gone_soon() {
    // 7.11 times the note, by laser on the real thing.
    let x = struck(&bare(TINE).with("tine_bell", 0.7).with("keys_hardness", 0.7), 60, 0.8);
    let f = hz(60.0);
    let early = partials(&x, f, &[6.55, 7.11, 7.55], 0.01, 0.08);
    assert!(early[1] > early[0] + 6.0 && early[1] > early[2] + 6.0, "{early:.1?}");
    let late = partials(&x, f, &[7.11, 1.0], 0.6, 0.15);
    let first = partials(&x, f, &[1.0], 0.01, 0.08)[0];
    assert!((early[1] - first) - (late[0] - late[1]) > 15.0, "{early:.1?} {late:.1?}");
}

#[test]
fn hammer_and_bell_bring_the_chime_out() {
    let chime = |hardness: f32, bell: f32| {
        let x = struck(&bare(TINE).with("keys_hardness", hardness).with("tine_bell", bell), 60, 0.6);
        let p = partials(&x, hz(60.0), &[1.0, 7.11], 0.01, 0.08);
        p[1] - p[0]
    };
    let (soft, usual, hard) = (chime(0.0, 0.4), chime(0.5, 0.4), chime(1.0, 0.4));
    println!("chime against the note: soft {soft:.1}, usual {usual:.1}, hard {hard:.1}, near the root {:.1}", chime(0.5, 1.0));
    assert!(hard > usual + 1.0 && usual > soft + 4.0, "{soft:.1} {usual:.1} {hard:.1}");
    assert!(chime(0.5, 1.0) > chime(0.5, 0.0) + 5.0);
}

#[test]
fn the_reed_is_full_of_even_harmonics_unlike_a_level_one() {
    let h = |height: f32| partials(&struck(&bare(REED).with("reed_height", height), 52, 0.7), hz(52.0), &H[..3], 0.1, 0.4);
    let (set, level) = (h(0.33), h(0.0));
    println!("set to a side {set:.1?}, level {level:.1?}");
    assert!(set[1] - set[0] > -14.0, "a strong second harmonic");
    assert!(level[1] - level[0] > 25.0, "level with the plate only the octave is left");
}

/// The first eight harmonics of a string through one pickup setting, all switches off: as amplitudes.
fn through(pickup: &str, key: u8) -> Vec<f64> {
    let patch = ["strings_brilliant", "strings_treble", "strings_medium"].iter().fold(bare(STRINGS), |p, k| p.with(k, 0.0));
    let x = struck(&patch.pick("strings_pickup", pickup), key, 0.6);
    partials(&x, hz(f64::from(key)), &H, 0.05, 0.4).iter().map(|d| 10f64.powf(d / 20.0)).collect()
}

#[test]
fn the_four_pickup_settings_add_up_as_pairs_in_and_out_of_phase_must() {
    for key in [40, 52, 64] {
        let [lower, upper, both, against] = ["Lower", "Upper", "Both", "Out of phase"].map(|p| through(p, key));
        println!("{key}\nlower {lower:.4?}\nupper {upper:.4?}\nboth {both:.4?}\nagainst {against:.4?}");
        // Gains of the four settings: 1, 1.9, (0.65, 1.2), (0.9, -1.9). Up to the first node of the lower
        // pickup both hear the string moving the same way, so each pair is a sum or a difference.
        let node = (1.0 / keys_engine::strings::pickups(hz(f64::from(key)))[0]) as usize;
        for h in 0..node.min(4) {
            let sum = 0.65 * lower[h] + 1.2 / 1.9 * upper[h];
            let difference = (0.9 * lower[h] - upper[h]).abs();
            assert!((both[h] / sum - 1.0).abs() < 0.12, "{key} harmonic {}: {} {sum}", h + 1, both[h]);
            assert!((against[h] - difference).abs() < 0.12 * sum, "{key} harmonic {}: {} {difference}", h + 1, against[h]);
        }
        // Out of phase most of the note itself cancels: thin.
        assert!(against[0] < 0.5 * both[0]);
        // The one near the bridge has less of it than the one near the tips.
        assert!(upper[0] / upper[3] < 0.6 * lower[0] / lower[3]);
    }
}

#[test]
fn the_tone_switches_take_away_what_they_say() {
    let bright = |on: &str| {
        let patch = ["brilliant", "treble", "medium", "soft"]
            .iter()
            .fold(bare(STRINGS), |p, s| p.with(&format!("strings_{s}"), f32::from(on.contains(s))));
        brightness(&struck(&patch, 48, 0.7)[..at(0.3)])
    };
    let [none, brilliant, treble, medium, soft] = ["", "brilliant", "treble", "medium", "soft"].map(bright);
    println!("none {none:.0} brilliant {brilliant:.0} treble {treble:.0} medium {medium:.0} soft {soft:.0} Hz");
    assert!(brilliant > 1.2 * treble && treble > 1.1 * none && none > 1.05 * medium && medium > 1.2 * soft);
}

#[test]
fn mute_chokes_the_strings_and_dulls_them() {
    let rings = [0.0, 0.5, 1.0].map(|m| t60(&struck(&bare(STRINGS).with("strings_mute", m), 52, 0.6), hz(52.0), 0.08, 0.3, 0.08));
    println!("{rings:.2?} s");
    assert!(rings[0] > 2.0 && rings[1] < 0.5 * rings[0] && (0.1..0.5).contains(&rings[2]), "{rings:.2?}");
}
