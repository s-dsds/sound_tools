//! The clean sounds: the hand that slaps, the direct bass, and guitars without the narrow band the old ones have.

mod common;
use common::*;
use string_engine::{factory_takes, render, Kind, Patch, RenderNote};
use string_engine::player::{Action, Player, Strike, Tool};
use string_model::analysis::{centroid, fft, frequency};

const LOW_E: u8 = 28;
/// A key at the usual velocity of a written note, 70 of 80 in hex.
const V70: f32 = 112.0 / 127.0;
/// Where a note begins in what [`one`] renders.
const AT: f64 = 0.25;

fn sound(kind: Kind, take: usize, name: &str) -> Patch {
    let all = &factory_takes(kind)[take];
    all.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no {name}")).clone().with("groove_on", 0.0)
}
fn all_clean() -> Vec<(Kind, usize, String)> {
    let groups = ["Clean", "Clean Rhythm", "Ska Clean"];
    let mut out = vec![];
    for (kind, group) in [(Kind::Roots, groups[0]), (Kind::Wacka, groups[1]), (Kind::Offbeat, groups[2])] {
        for (take, all) in factory_takes(kind).iter().enumerate() {
            out.extend(all.iter().filter(|p| p.category == group).map(|p| (kind, take, p.name.clone())));
        }
    }
    out
}
/// One note or chord, `held` seconds; mono.
fn one(p: &Patch, keys: &[u8], velocity: f32, held: f64, whole: f64) -> Vec<f32> {
    let all: Vec<RenderNote> = keys.iter().map(|k| RenderNote::new(AT, held, *k, velocity)).collect();
    mono(&render(p, SR, &all, 60.0, whole))
}
/// Power between two frequencies of a stretch cut out as it is, in dB.
fn power(x: &[f32], from: f64, to: f64, low: f64, high: f64) -> f64 {
    let mut d: Vec<(f64, f64)> = part(x, from, to).iter().map(|v| (f64::from(*v), 0.0)).collect();
    let n = d.len().next_power_of_two().max(16_384);
    d.resize(n, (0.0, 0.0));
    fft(&mut d);
    let bin = SR / n as f64;
    let within = d[..n / 2].iter().enumerate().filter(|(k, _)| (low..high).contains(&(*k as f64 * bin)));
    10.0 * (within.map(|(_, (r, i))| r * r + i * i).sum::<f64>() + 1e-20).log10()
}
/// Its bands of an octave, 125 to 8000 Hz.
fn octaves(x: &[f32], from: f64, to: f64) -> [f64; 7] {
    std::array::from_fn(|i| {
        let hz = 125.0 * 2f64.powi(i as i32);
        power(x, from, to, hz / 2f64.sqrt(), hz * 2f64.sqrt())
    })
}
/// What is heard of the frets: 2 to 7 kHz of the first 15 ms, against everything in the first 100 ms.
fn click(x: &[f32]) -> f64 {
    power(x, AT, AT + 0.015, 2000.0, 7000.0) - power(x, AT, AT + 0.1, 20.0, 20_000.0)
}
fn cents(x: &[f32], hz: f64, at: f64) -> f64 {
    1200.0 * (frequency(x, SR, hz, frame(AT + at), 4096) / hz).log2()
}
/// The strokes of a sound for these keys, and the frame of each.
fn strokes(p: &Patch, keys: &[u8], velocity: f32) -> Vec<(usize, u8, Strike)> {
    let mut player = Player::new(p.kind, SR);
    player.set_values(&p.values);
    player.reset();
    keys.iter().for_each(|k| player.note_on(*k, velocity));
    let mut out = vec![];
    player.advance(frame(0.4), |at, action| {
        if let Action::Strike { string, strike } = action {
            out.push((at, string, strike));
        }
    });
    out
}
fn style(p: &Patch, name: &str) -> Patch {
    p.clone().with("play_style", p.kind.style_named(name).unwrap() as f32)
}

#[test]
fn a_thumb_and_a_pop_have_their_click_and_then_a_note() {
    for take in 0..2 {
        let p = sound(Kind::Roots, take, "Slap and Pop");
        for key in [LOW_E, 33, 40] {
            let [thumb, pop] = ["finger", "stop"].map(|s| one(&style(&p, s), &[key], V70, 1.0, 1.8));
            let (a, b) = (click(&thumb), click(&pop));
            assert!((-18.5..=-10.0).contains(&a), "{key}: the thumb is at {a:.1} dB");
            assert!(b >= a + 6.0, "{key}: the pop is at {b:.1} dB, the thumb at {a:.1}");
            for at in [0.08, 0.3] {
                let off = cents(&thumb, 2.0 * hz(key.into()), at);
                assert!(off.abs() < 6.0, "{key}: {off:.1} cents off after {at} s");
            }
        }
        // A line of it, without the first knock, at the speed it is for.
        let line = p.clone().with("groove_on", 1.0).with("groove_slot", 0.0);
        let x = mono(&render(&line, SR, &notes(&[33], 0.0, 4.0, 0.8), 104.0, 2.4));
        let whole = centroid(&x, SR, frame(0.15), 65_536);
        assert!(whole >= 400.0, "mean frequency {whole:.0} Hz");
    }
}

#[test]
fn a_hard_touch_pops_and_a_soft_one_is_a_dead_thumb() {
    let p = sound(Kind::Roots, 0, "Slap and Pop");
    let tool = |v: f32| strokes(&p, &[33], v)[0].2.tool;
    assert_eq!([0.5, 0.8, V70, 120.0 / 127.0].map(tool), [Tool::Slap, Tool::Slap, Tool::Slap, Tool::Pop]);
    assert_eq!(tool(0.1), Tool::Slap);
    let peaks = |v: f32| peak(part(&one(&p, &[33], v, 1.0, 1.5), AT + 0.2, AT + 0.6));
    assert!(peaks(0.15) < 0.1 * peaks(0.5), "a ghost does not ring");
}

#[test]
fn an_octave_is_a_thumb_and_a_pop_just_after_it() {
    let p = style(&sound(Kind::Roots, 0, "Slap and Pop").with("play_human", 0.0), "octave");
    let all = strokes(&p, &[33], 0.8);
    assert_eq!(all.iter().map(|s| s.2.tool).collect::<Vec<_>>(), [Tool::Slap, Tool::Pop]);
    let late = (all[1].0 - all[0].0) as f64 / SR;
    assert!((0.010..0.021).contains(&late), "{late}");
}

#[test]
fn the_hand_that_slaps_is_steady_at_every_rate_and_ends_in_silence() {
    let p = sound(Kind::Roots, 0, "Slap and Pop");
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        for v in [0.8, 1.0] {
            let all = [RenderNote::new(AT, 0.4, 33, v)];
            let x = mono(&render(&p, rate, &all, 60.0, 2.5));
            let at = |s: f64| (s * rate) as usize;
            assert!(x[..at(AT) - 1].iter().all(|v| *v == 0.0), "{rate}: before the note");
            let most = peak(&x);
            assert!(x.iter().all(|v| v.is_finite()) && (0.05..0.75).contains(&most), "{rate} {v}: {most}");
            assert!(peak(&x[at(2.0)..]) < 3.2e-5, "{rate}: {}", peak(&x[at(2.0)..]));
        }
    }
}

/// How much of a held note is not on its partials, in dB of all of it.
fn beside_the_partials(x: &[f32], hz: f64, from: f64) -> f64 {
    let n = 65_536;
    let window = |i: usize| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
    let mut d: Vec<(f64, f64)> = x[frame(from)..][..n].iter().enumerate().map(|(i, v)| (f64::from(*v) * window(i), 0.0)).collect();
    fft(&mut d);
    let mut power: Vec<f64> = d[..n / 2].iter().map(|(r, i)| r * r + i * i).collect();
    let (all, bin) = (power.iter().sum::<f64>(), SR / n as f64);
    // Partial for partial: stiff strings are sharp higher up, so each is looked for a little further on than the last.
    let mut spacing = hz;
    let mut at = 0.0;
    while at + spacing < 0.45 * SR {
        let near = ((at + 0.97 * spacing) / bin) as usize..((at + 1.04 * spacing) / bin) as usize + 2;
        let top = near.max_by(|a, b| power[*a].total_cmp(&power[*b])).unwrap();
        (spacing, at) = ((top as f64 * bin - at).clamp(0.98 * spacing, 1.02 * spacing), top as f64 * bin);
        // As wide as a partial that dies away is.
        power[top.saturating_sub(8)..(top + 9).min(n / 2)].fill(0.0);
    }
    10.0 * (power.iter().sum::<f64>() / all).log10()
}

#[test]
fn a_held_city_bass_is_all_note() {
    for take in 0..2 {
        let p = sound(Kind::Roots, take, "City Fingers");
        for key in [LOW_E, 36, 43] {
            let x = one(&p, &[key], V70, 3.0, 3.2);
            let beside = beside_the_partials(&x, hz(key.into()), AT + 0.3);
            assert!(beside < -45.0, "{key}: {beside:.1} dB");
        }
    }
}

#[test]
fn a_clean_guitar_chord_has_notes_under_its_edge_and_nothing_after_it() {
    let mut wrong = vec![];
    for (kind, take, name) in all_clean().into_iter().filter(|(kind, ..)| kind.is_guitar()) {
        let p = sound(kind, take, &name);
        let x = one(&p, keys(kind), V70, 0.3, 6.0);
        let sum = |bands: &[f64]| 10.0 * bands.iter().map(|b| 10f64.powf(b / 10.0)).sum::<f64>().log10();
        let o = octaves(&x, AT, AT + 0.05);
        let under = sum(&o[3..6]) - sum(&o[..3]);
        let air = o[6] - o.iter().copied().fold(f64::MIN, f64::max);
        let after = db(rms(part(&x, 5.0, 6.0)));
        // One is played on one string, and the pedal of the other lies between the two.
        let own = ["Single Note Funk", "Clean Talk"].contains(&name.as_str());
        if !own && !(3.0..=10.0).contains(&under) || !own && air < -35.0 || after > -90.0 {
            wrong.push(format!("{name} {take}: notes {under:.1} dB under the edge, 8 kHz {air:.1} dB, after it {after:.1} dB"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_clean_sound_is_neither_clipped_nor_driven_and_its_hardest_stroke_has_room() {
    let mut wrong = vec![];
    for (kind, take, name) in all_clean() {
        let p = sound(kind, take, &name);
        let zero = |key: &str| p.get(key).unwrap() == 0.0;
        assert!(zero("master_clip") && zero("tape_on") && zero("master_weight"), "{name}");
        assert!((zero("amp_on") || zero("amp_drive")) && (zero("desk_on") || zero("desk_drive")), "{name} is driven");
        let chords: &[&[u8]] = if kind == Kind::Roots { &[&[28], &[33], &[40], &[43]] } else { &[&[57, 60, 64], &[56, 62, 66, 71], &[62], &[50, 57, 62, 66]] };
        for (keys, seed) in chords.iter().flat_map(|k| [(k, 1.0), (k, 2.0)]) {
            let hard = |volume: f32| one(&p.clone().with("groove_seed", seed).with("master_volume", volume), keys, 1.0, 0.3, 0.7);
            let volume = p.get("master_volume").unwrap();
            let (x, low) = (hard(volume), hard(volume - 18.0));
            if db(peak(&x)) > -3.0 {
                wrong.push(format!("{name} {take} {keys:?}: {:.1} dBFS", db(peak(&x))));
            }
            // The same shape 18 dB lower, so that nothing up there bends it.
            let off = x.iter().zip(&low).fold(0.0f32, |m, (a, b)| m.max((a - b * 10f32.powf(0.9)).abs()));
            assert!(off < 1e-3 * peak(&x) as f32, "{name} {keys:?}: bent by {off}");
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_clean_sound_goes_from_a_brush_to_a_hard_stroke_in_level_and_in_edge() {
    let mut wrong = vec![];
    for (kind, take, name) in all_clean() {
        let p = sound(kind, take, &name).with("play_human", 0.0);
        // Under the first of these a key is a ghost or a scratch.
        let all = [0.24, 0.4, 0.6, 0.8, 1.0].map(|v| one(&p, usual(&p), v, 0.3, 1.0));
        let level = all.each_ref().map(|x| db(rms(part(x, AT, AT + 0.1))));
        let (range, edges) = (level[4] - level[0], edge(&all[4]) - edge(&all[0]));
        // A thumb that slaps brings a string to the frets however softly it falls.
        let least = if name.contains("Slap") { 6.0 } else { 13.0 };
        println!("{name:18} {take}: {range:.1} dB, {edges:.1} dB more edge; {level:.1?}");
        if range < least || edges < 3.0 || level.windows(2).any(|w| w[1] < w[0] - 0.3) {
            wrong.push(format!("{name} {take}: {level:.1?}, {edges:.1} dB more edge"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn no_clean_ska_chord_stands_in_one_narrow_band() {
    let stands = |p: &Patch| {
        let x = one(p, keys(p.kind), V70, 0.3, 1.0);
        // The loudest third of an octave there, against the loudest of the chord's own notes.
        let third = |hz: f64| power(&x, AT, AT + 0.1, hz / 1.122, hz * 1.122);
        let most = |all: &[f64]| all.iter().map(|hz| third(*hz)).fold(f64::MIN, f64::max);
        most(&[1600.0, 2000.0, 2500.0]) - most(&[200.0, 250.0, 315.0, 400.0, 500.0, 630.0])
    };
    let old = stands(&sound(Kind::Offbeat, 0, "Pork Pie"));
    for take in 0..2 {
        for name in ["Hollow Upstroke", "Bright Upstroke", "Old Upstroke"] {
            let new = stands(&sound(Kind::Offbeat, take, name));
            println!("{name} {take}: {new:.1} dB, the old one {old:.1}");
            assert!(new < 8.0 && new < old - 3.0, "{name} {take}: {new:.1} dB, the old one {old:.1}");
        }
    }
}

#[test]
fn an_up_stroke_goes_over_the_high_strings_first_and_louder() {
    for (name, strum) in [("Hollow Upstroke", 0.014), ("Bright Upstroke", 0.009), ("Old Upstroke", 0.012)] {
        let p = sound(Kind::Offbeat, 0, name).with("play_human", 0.0);
        let all = strokes(&p, &[57, 60, 64, 69], 0.78);
        assert!(all.len() >= 3 && all.iter().all(|s| s.2.up), "{name}");
        assert!(all.windows(2).all(|w| w[0].1 > w[1].1 && w[0].0 < w[1].0), "{name}: the high string comes first");
        assert!(all.windows(2).all(|w| w[0].2.strength > w[1].2.strength), "{name}: and is the loudest");
        let falls = 20.0 * (all[0].2.strength / all[all.len() - 1].2.strength).log10() / (all.len() - 1) as f32;
        assert!((0.8..=2.2).contains(&falls), "{name}: {falls:.2} dB from string to string");
        let whole = (all[all.len() - 1].0 - all[0].0) as f64 / SR;
        // Strum Time is over the whole set; a full chord leaves its lowest string out on the way up.
        let set = if p.get("chord_strings") == Some(0.0) { 3 } else { 4 };
        let strum = strum * (all.len() - 1) as f64 / (set - 1) as f64;
        assert!((whole / strum - 1.0).abs() < 0.1, "{name}: {whole} s for a strum of {strum}");
    }
}

#[test]
fn no_two_scratches_are_the_same() {
    let p = style(&sound(Kind::Wacka, 0, "Sixteenth Clean"), "scratch");
    let all = [RenderNote::new(0.25, 0.1, 57, 0.7), RenderNote::new(0.25, 0.1, 60, 0.7), RenderNote::new(0.25, 0.1, 64, 0.7)];
    let again = all.iter().map(|n| RenderNote::new(0.75, 0.1, n.key, 0.7));
    let x = mono(&render(&p, SR, &all.into_iter().chain(again).collect::<Vec<_>>(), 60.0, 1.2));
    let (a, b) = (part(&x, 0.25, 0.35), part(&x, 0.75, 0.85));
    let differ: Vec<f32> = a.iter().zip(b).map(|(a, b)| a - b).collect();
    assert!(rms(&differ) > 0.3 * rms(a), "{} of {}", rms(&differ), rms(a));
}

#[test]
fn a_plastic_pick_is_brighter_than_felt() {
    let p = sound(Kind::Roots, 0, "Pick and Palm");
    let edge = |p: &Patch| click(&one(p, &[40], V70, 1.0, 1.5));
    // The rubbing of the felt hides what the string itself gets.
    let p = p.with("play_noise", 0.0);
    let (plastic, felt) = (edge(&p), edge(&p.clone().with("play_pick", 0.0)));
    assert!(plastic > felt + 3.0, "{plastic:.1} dB, felt {felt:.1}");
}
use common::measures::frame;

#[test]
#[ignore = "prints what the clean sounds measure"]
fn print_the_clean_sounds() {
    for (kind, take, name) in all_clean() {
        let p = sound(kind, take, &name);
        let own = render(&p, SR, &notes(keys(kind), 0.1, 1.2, 0.8), 60.0, 1.4);
        print!("{name:18} {take} {:6.1} LUFS vol {:.1} |", loudness(&own), p.get("master_volume").unwrap());
        // What it would reach with nothing to hold it at the top.
        let low = p.clone().with("master_volume", p.get("master_volume").unwrap() - 24.0);
        let hard = |p: &Patch, v: f32| db(peak(&one(p, keys(kind), v, 1.0, 1.5))) + 24.0;
        print!(" v.8 {:.1} hard {:.1} |", hard(&low, 0.8), hard(&low, 1.0));
        if kind == Kind::Roots {
            for (key, v) in [(28, V70), (40, V70), (28, 0.95), (40, 0.95), (43, 0.95)] {
                let x = one(&p, &[key], v, 1.0, 2.0);
                let peak = db(part(&x, AT, AT + 0.5).iter().fold(0.0f64, |m, v| m.max(f64::from(v.abs()))));
                let mean = centroid(&x, SR, frame(AT + 0.15), 16_384);
                print!(" pk {peak:.1} click {:.1} mean {mean:.0} ct {:.1} {:.1} |", click(&x), cents(&x, 2.0 * hz(key.into()), 0.08), cents(&x, 2.0 * hz(key.into()), 0.3));
            }
        } else {
            let x = one(&p, keys(kind), V70, 0.3, 1.5);
            print!(" {:.1?} after {:.1}", octaves(&x, AT, AT + 0.05), db(rms(part(&x, 1.2, 1.4))));
        }
        println!();
    }
}

/// How much edge the first 100 ms have: 2 to 8 kHz against what is under 1 kHz, in dB.
fn edge(x: &[f32]) -> f64 {
    power(x, AT, AT + 0.1, 2000.0, 8000.0) - power(x, AT, AT + 0.1, 60.0, 1000.0)
}
/// What one plays on it: the usual chord, and one string where a sound is for one string.
fn usual(p: &Patch) -> &'static [u8] {
    if p.name == "Single Note Funk" { &[62] } else { keys(p.kind) }
}

#[test]
#[ignore = "prints how the clean sounds answer to the touch; TOUCH=key:value,... changes them first, ONLY=part of a name"]
fn print_the_touch() {
    let given = |k: &str| std::env::var(k).unwrap_or_default();
    let (touch, only) = (given("TOUCH"), given("ONLY"));
    let set: Vec<(&str, f32)> = touch.split(',').filter_map(|kv| kv.split_once(':')).map(|(k, v)| (k, v.parse().unwrap())).collect();
    for (kind, take, name) in all_clean().into_iter().filter(|s| s.2.contains(&only)) {
        let p = set.iter().fold(sound(kind, take, &name), |p, (k, v)| p.with(k, *v));
        let own = render(&p, SR, &notes(usual(&p), 0.1, 1.2, 0.8), 60.0, 1.4);
        print!("{name:18} {take} vol {:5.1} {:6.1} LUFS |", p.get("master_volume").unwrap(), loudness(&own));
        for v in [0.24, 0.4, 0.6, 0.8, 0.93, 1.0] {
            let x = one(&p.clone().with("play_human", 0.0), usual(&p), v, 0.3, 1.0);
            let first = part(&x, AT, AT + 0.1);
            print!(" {:5.1} pk {:5.1} {:5.1} {:4.0}Hz|", db(rms(first)), db(peak(&x)), edge(&x), centroid(&x, SR, frame(AT), 4096));
        }
        let tops = [1, 2, 3, 4, 5, 6].map(|seed| db(peak(&one(&p.clone().with("groove_seed", seed as f32), usual(&p), 1.0, 0.3, 0.6))));
        println!(" hardest {:.1}", tops.iter().copied().fold(-99.0, f64::max));
    }
}

/// How far a dead stroke lies under a chord, both as they are usually played, in the first 100 ms: in the whole of it,
/// and at its peak. `soft`: the key that is touched so softly that it becomes one, or else the style.
fn scratch_under(p: &Patch, soft: Option<f32>) -> (f64, f64) {
    let p = p.clone().with("play_human", 0.0);
    let keys: &[u8] = if p.kind == Kind::Wacka { &[57, 60, 64, 67] } else { keys(p.kind) };
    // The chord is what a sound with single notes is measured against, too.
    let chord = one(&style(&p.clone().with("chord_keys", 0.0), "stab"), keys, V70, 0.3, 0.8);
    let dead = match soft {
        Some(v) => one(&p.clone().with("chord_keys", 0.0), keys, v, 0.3, 0.8),
        None => one(&style(&p.clone().with("chord_keys", 0.0), "scratch"), keys, V70, 0.3, 0.8),
    };
    let level = |x: &[f32]| db(rms(part(x, AT, AT + 0.1)));
    (level(&chord) - level(&dead), db(peak(&chord)) - db(peak(&dead)))
}

#[test]
fn a_scratch_lies_a_little_under_the_chord_however_softly_its_key_is_touched() {
    let mut wrong = vec![];
    for (_, take, name) in all_clean().into_iter().filter(|s| s.0 == Kind::Wacka) {
        let p = sound(Kind::Wacka, take, &name);
        // A soft touch is a scratch where the hand plays chords; a line has none.
        let touches: &[Option<f32>] = if name == "Single Note Funk" { &[None] } else { &[None, Some(0.21), Some(0.126)] };
        for &soft in touches {
            let (level, peak) = scratch_under(&p, soft);
            // The middle of the two: a scratch is over sooner than what is measured, and its peak is all it has.
            let under = 0.5 * (level + peak);
            println!("{name} {take} {soft:?}: {under:.1} dB under the chord ({level:.1}, at the peak {peak:.1})");
            // A pedal that closes under a soft touch takes some of the scratch with it.
            let most = if name == "Clean Talk" { 16.0 } else { 12.0 };
            if !(3.0..=most).contains(&under) {
                wrong.push(format!("{name} {take} {soft:?}: {under:.1} ({level:.1}, {peak:.1})"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
#[ignore = "prints how high the patterns of the clean sounds reach; TOUCH and ONLY as above"]
fn print_the_patterns() {
    let given = |k: &str| std::env::var(k).unwrap_or_default();
    let (touch, only) = (given("TOUCH"), given("ONLY"));
    let set: Vec<(&str, f32)> = touch.split(',').filter_map(|kv| kv.split_once(':')).map(|(k, v)| (k, v.parse().unwrap())).collect();
    for (kind, take, name) in all_clean().into_iter().filter(|s| s.0.is_guitar() && s.2.contains(&only)) {
        let p = set.iter().fold(sound(kind, take, &name), |p, (k, v)| p.with(k, *v)).with("groove_on", 1.0);
        print!("{name:18} {take}:");
        for slot in 0..3 {
            for bpm in [110.0, 360.0] {
                let x = render(&p.clone().with("groove_slot", slot as f32), SR, &notes(keys(kind), 0.0, 8.0, 0.8), bpm, 480.0 / bpm);
                let tops: Vec<f64> = x.iter().map(|x| db(peak(x))).collect();
                print!(" {slot} at {bpm}: {:.1}", tops[0].max(tops[1]));
            }
        }
        println!();
    }
}

#[test]
#[ignore = "prints how far the dead strokes lie under the chords"]
fn print_the_scratches() {
    let touch = std::env::var("TOUCH").unwrap_or_default();
    let set: Vec<(&str, f32)> = touch.split(',').filter_map(|kv| kv.split_once(':')).map(|(k, v)| (k, v.parse().unwrap())).collect();
    for (_, take, name) in all_clean().into_iter().filter(|s| s.0 == Kind::Wacka) {
        let p = set.iter().fold(sound(Kind::Wacka, take, &name), |p, (k, v)| p.with(k, *v));
        println!("{name:18} {take}: style {:.1?}, touched at 1B {:.1?}, at 10 {:.1?}", scratch_under(&p, None), scratch_under(&p, Some(0.21)), scratch_under(&p, Some(0.126)));
    }
}

#[test]
#[ignore = "prints which stage makes the narrow band of two old sounds"]
fn print_where_the_band_comes_from() {
    let third = |x: &[f32]| -> String {
        (0..16).map(|i| 125.0 * 2f64.powf(f64::from(i) / 3.0)).map(|f| format!("{:4.0}", power(x, AT, AT + 0.05, f / 1.122, f * 1.122))).collect()
    };
    for (kind, name) in [(Kind::Offbeat, "Pork Pie"), (Kind::Wacka, "Chicken Scratch")] {
        let base = sound(kind, 0, name);
        let show = |what: &str, p: &Patch| println!("{name:16} {what:16} {}", third(&one(p, keys(kind), V70, 0.3, 0.6)));
        show("as it is", &base);
        let no = |p: &Patch, k: &str| p.clone().with(k, 0.0);
        let a = no(&base, "tape_on");
        show("- tape", &a);
        let a = no(&a, "comp_on");
        show("- squeeze", &a);
        let b = a.clone().with("amp_cab", 0.0);
        show("- speakers", &b);
        let b = b.with("amp_on", 0.0);
        show("- amp: strings", &b);
        show(" place .3", &b.clone().with("hand_place", 0.3));
        show(" hard .4", &b.clone().with("hand_hard", 0.4));
        show(" bright .4", &b.clone().with("strings_bright", 0.4));
        show(" cable 0", &b.clone().with("pickup_cable", 0.0));
        for i in [0.0, 1.0, 2.0, 5.0] {
            show(&format!(" pickup {i}"), &b.clone().with("pickup_select", i));
        }
        show(" noise 0", &b.clone().with("play_noise", 0.0));
        show(" dig .7", &b.clone().with("hand_dig", 0.7));
        show(" strum 14", &b.clone().with("chord_strum", 14.0));
    }
}
