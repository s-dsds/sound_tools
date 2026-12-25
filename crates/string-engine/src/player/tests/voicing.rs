use super::*;
use crate::kind::Kind;
use crate::player::chords::{self, note_name, Chord};

const TOP3: (usize, usize) = (3, 6);
const TOP4: (usize, usize) = (2, 6);
const MIDDLE4: (usize, usize) = (1, 5);
const LOW4: (usize, usize) = (0, 4);
const ALL6: (usize, usize) = (0, 6);
const SETS: [(usize, usize); 5] = [TOP3, TOP4, MIDDLE4, LOW4, ALL6];

fn ask(strings: (usize, usize), neck: i8) -> Ask {
    Ask { tuning: Kind::Wacka.tuning(), strings, neck, last: None, top: None, low: None, rings: Shape::NONE }
}

/// As guitarists write them down: "x7677x", with dashes from the tenth fret on.
fn text(shape: &Shape) -> String {
    let long = shape.frets.iter().any(|f| *f > 9);
    let one = |f: &i8| if *f == Shape::OFF { "x".into() } else { f.to_string() };
    shape.frets.iter().map(one).collect::<Vec<_>>().join(if long { "-" } else { "" })
}

fn chord(name: &str) -> Chord {
    let long = usize::from(name.len() > 1 && matches!(name.as_bytes()[1], b'b' | b'#')) + 1;
    let root = (0..12).find(|n| note_name(*n) == &name[..long]).unwrap();
    Chord::new(root, chords::ALL.iter().position(|q| q.suffix == &name[long..]).unwrap() as u8)
}

fn shape(name: &str, ask: &Ask) -> String {
    text(&voice(&chord(name), ask).unwrap())
}

#[test]
fn the_shapes_everybody_knows_come_out() {
    for (set, neck, shapes) in [
        // Cowboy chords by the nut.
        (ALL6, 0, "E 022100 Em 022000 A x02220 Am x02210 D xx0232 Dm xx0231 G 320033 E7 020100 Am7 x02010 Cmaj7 x32003"),
        // Barre chords of both families.
        (ALL6, 0, "F 133211 Fm 133111 Bm x24432 Bb x13331 Bbm x13321"),
        (ALL6, 5, "A 577655 Am 577555 Am7 575555 D x57775 Dm x57765 D7 x57575 Dm7 x57565 A5 577xxx"),
        // The skank of a thousand records: the top of the barre chord at the fifth fret.
        (TOP3, 5, "Am xxx555 Dm xxx765 D xxx775 E xxx454 F xxx565 Em xxx987 C xxx988"),
        (TOP4, 5, "Am xx7555 Dm xx7765 G xx5433 Em xx9987 Am6 xx4555 Am7 xx5555 Gm xx5333"),
        // One, the ninth chord, two: funk.
        (MIDDLE4, 7, "E9 x7677x D9 x5455x E7#9 x7678x Em9 x7577x E7 x7979x Dm7 x5756x E13 x5667x"),
        (TOP4, 7, "E9 xx6777 Em9 xx5777 A13 xx5677 Dm7 x-x-10-10-10-10 D7 xx7778"),
        (LOW4, 5, "A7 5756xx Am7 5755xx G5 355xxx A9 5454xx"),
    ] {
        let words: Vec<_> = shapes.split(' ').collect();
        for pair in words.chunks(2) {
            assert_eq!(shape(pair[0], &ask(set, neck)), pair[1], "{} at {neck}", pair[0]);
        }
    }
}

/// What a hand can do, written down once more and apart from the search.
fn playable(shape: &Shape, set: (usize, usize)) -> Result<(), String> {
    let frets: Vec<i8> = shape.played().map(|(_, f)| f).filter(|f| *f > 0).collect();
    let (low, high) = (frets.iter().min().copied().unwrap_or(0), frets.iter().max().copied().unwrap_or(0));
    let problem = |what: &str| Err(format!("{}: {what}", text(shape)));
    if shape.played().any(|(s, _)| !(set.0..set.1).contains(&s)) {
        return problem("strings outside of the set");
    }
    if high - low > 3 || high > 19 {
        return problem("wider than four frets, or off the neck");
    }
    if shape.open() && high > 4 {
        return problem("open strings far from the nut");
    }
    let strings: Vec<usize> = shape.played().map(|(s, _)| s).collect();
    let holes = strings.last().unwrap() - strings[0] + 1 - strings.len();
    if holes > 1 {
        return problem("too many strings to mute inside");
    }
    // Fingers: one for each fret of each group of neighbours; the first may cover its whole fret.
    let mut groups = 1;
    let mut before = None;
    for f in shape.frets {
        groups += i32::from(f > low && Some(f) != before);
        before = Some(f);
    }
    if groups > 4 {
        return problem("more than four fingers");
    }
    Ok(())
}

#[test]
fn every_chord_is_playable_on_every_set_of_strings() {
    for quality in 0..chords::ALL.len() as u8 {
        for root in 0..12 {
            for set in SETS {
                for neck in [0, 3, 5, 7, 12] {
                    let c = Chord::new(root, quality);
                    let name = format!("{}{} on {set:?} at {neck}", note_name(root), chords::ALL[quality as usize].suffix);
                    let s = voice(&c, &ask(set, neck)).unwrap_or_else(|| panic!("{name}: nothing"));
                    playable(&s, set).unwrap_or_else(|e| panic!("{name}: {e}"));
                    let notes = s.played().fold(0u16, |m, (i, f)| m | 1 << ((Kind::Wacka.tuning()[i] as i8 + f) % 12));
                    assert_eq!(notes & !c.notes, 0, "{name} {}: only notes of the chord", text(&s));
                    let count = s.count();
                    assert!(count >= 2 && count + 2 >= set.1.min(5) - set.0 || c.notes.count_ones() < 3, "{name} {}: thin", text(&s));
                    // Third and seventh, or what takes their place, make the chord.
                    for n in (0..12).filter(|n| c.need(*n) >= 30.0) {
                        assert!(notes & 1 << n != 0, "{name} {}: {} is missing", text(&s), note_name(n));
                    }
                    // Its colour too, as soon as there are strings for it.
                    for n in (0..12).filter(|n| c.need(*n) > 25.0 && set != TOP3) {
                        assert!(notes & 1 << n != 0, "{name} {}: {} is missing", text(&s), note_name(n));
                    }
                }
            }
        }
    }
}

#[test]
fn a_melody_stays_on_top() {
    // Three keys as a keyboard player holds them; what is on top of the shape is their top note,
    // in its own octave if the strings have it there.
    let mut kept = 0;
    let mut all = 0;
    for root in 55..68u8 {
        for third in [3, 4] {
            for turn in [[0, third, 7], [third, 7, 12], [7, 12, 12 + third]] {
                let keys = turn.map(|i| root + i);
                if keys[2] > 78 {
                    continue;
                }
                let c = Chord::recognize(keys.iter().fold(0, |m, k| m | 1 << (k % 12)), keys[0]);
                let s = voice(&c, &Ask { top: Some(keys[2]), ..ask(TOP4, 5) }).unwrap();
                playable(&s, TOP4).unwrap();
                let (i, f) = s.played().last().unwrap();
                let top = Kind::Wacka.tuning()[i] + f as u8;
                kept += usize::from(top == keys[2]);
                all += 1;
                assert!(top.abs_diff(keys[2]) <= 7, "{keys:?} {}", text(&s));
            }
        }
    }
    assert!(kept * 10 >= all * 8, "{kept} of {all}");
}

#[test]
fn the_hand_stays_where_it_is_when_it_can() {
    // Songs, each chord found from where the one before left the hand.
    for (set, neck, song, most) in [
        (TOP4, 5, &["Am", "G", "F", "G", "Am", "Dm", "Em", "Am"][..], 3),
        (TOP3, 5, &["C", "Am", "F", "G", "C"], 4),
        (ALL6, 5, &["Am", "Dm", "Em", "Am"], 3),
        (MIDDLE4, 7, &["E9", "Eb9", "D9", "Eb9", "E9"], 1),
        (TOP4, 7, &["Dm7", "G9", "Dm7"], 4),
    ] {
        let mut last: Option<Shape> = None;
        for name in song {
            let s = voice(&chord(name), &Ask { last, ..ask(set, neck) }).unwrap();
            if let Some(l) = last {
                let way = (s.position() - l.position()).abs();
                assert!(way <= most, "{name}: {} to {} is {way} frets", text(&l), text(&s));
            }
            last = Some(s);
        }
        // And back home: the same chord at the end as at the start.
        assert_eq!(last, voice(&chord(song[0]), &ask(set, neck)), "{song:?}");
    }
}

#[test]
fn higher_keys_choose_higher_inversions() {
    let c = chord("C");
    let mut before = 0;
    let mut shapes = std::collections::BTreeSet::new();
    for key in [48u8, 60, 72] {
        let s = voice(&c, &Ask { low: Some(key), ..ask(TOP4, 5) }).unwrap();
        assert!(s.position() >= before, "{key}: {}", text(&s));
        before = s.position();
        shapes.insert(text(&s));
    }
    assert_eq!(shapes.len(), 3, "{shapes:?}");
}

#[test]
fn double_stops_are_the_two_keys_and_nothing_else() {
    let tuning = Kind::Wacka.tuning();
    for low in 45..72u8 {
        for wide in 1..=9 {
            let Some(s) = double_stop([low + wide, low], &ask(TOP4, 7)) else { continue };
            let keys: Vec<u8> = s.played().map(|(i, f)| tuning[i] + f as u8).collect();
            assert_eq!(keys, [low, low + wide], "{}", text(&s));
            playable(&s, ALL6).unwrap();
        }
    }
    // Sixths on the way down, on the G and the top string.
    assert_eq!(double_stop([64, 73], &ask(TOP4, 7)).map(|s| text(&s)), Some("xxx9x9".into()));
    assert_eq!(double_stop([40, 64], &ask(TOP4, 7)), None);
}

#[test]
fn chords_are_found_quickly() {
    // Steps, not time, so a busy machine does not fail this. In release 100 steps take 6 us or so.
    for quality in 0..chords::ALL.len() as u8 {
        for root in 0..12 {
            for set in SETS {
                for neck in [0, 5, 12] {
                    let steps = search(&Chord::new(root, quality), &Ask { low: Some(48), ..ask(set, neck) }).tried;
                    assert!(steps < ENOUGH, "{}{} on {set:?}: {steps}", note_name(root), chords::ALL[quality as usize].suffix);
                }
            }
        }
    }
}

#[test]
fn only_a_forearm_on_the_keys_loses_notes_before_the_search() {
    for (i, q) in chords::ALL.iter().enumerate() {
        let c = Chord::new(0, i as u8);
        assert_eq!(thinned(c.notes, 1), c.notes, "{}", q.suffix);
    }
    // White keys only: none of them is between two neighbours, so any may go but those to keep.
    assert_eq!(thinned(0b1010_1011_0101, 1 << 0 | 1 << 11).count_ones() as usize, MOST);
    let all = thinned(0xFFF, 1 << 4 | 1 << 9);
    assert_eq!((all.count_ones() as usize, all & (1 << 4 | 1 << 9)), (MOST, 1 << 4 | 1 << 9), "{all:b}");
}

#[test]
fn any_cluster_of_keys_gives_something_a_hand_can_hold() {
    for notes in 1u16..1 << 12 {
        let c = Chord::recognize(notes, notes.trailing_zeros() as u8);
        for set in [TOP3, TOP4, ALL6] {
            let ask = Ask { top: Some(71), low: Some(40), ..ask(set, 4) };
            assert!(search(&c, &ask).tried < ENOUGH, "{notes:b} on {set:?}");
            playable(&voice(&c, &ask).unwrap(), set).unwrap();
        }
    }
}

#[test]
#[ignore = "prints shapes to look at"]
fn print_shapes() {
    for (set, neck) in [(ALL6, 0), (ALL6, 5), (TOP4, 5), (TOP3, 5), (MIDDLE4, 7), (TOP4, 7), (LOW4, 3)] {
        println!("--- strings {set:?}, neck {neck}");
        for q in ["", "m", "7", "m7", "maj7", "9", "m9", "6", "m6", "13", "7#9", "sus4", "dim", "5"] {
            let line: Vec<String> = ["C", "D", "E", "F", "G", "A", "Bb", "B"].iter().map(|r| format!("{r}{q} {}", shape(&format!("{r}{q}"), &ask(set, neck)))).collect();
            println!("{}", line.join("  "));
        }
    }
}

#[test]
#[ignore = "measures; run it in release"]
fn measure() {
    let time = |(c, ask): &(Chord, Ask), times: usize| {
        let once = || {
            let start = std::time::Instant::now();
            let steps = std::hint::black_box(search(std::hint::black_box(c), ask)).tried;
            (start.elapsed().as_secs_f64() * 1e6, steps)
        };
        (0..times).map(|_| once()).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
    };
    for set in SETS {
        let (mut named, mut any) = (Vec::new(), Vec::new());
        for neck in [0, 3, 5, 8, 12] {
            let last = voice(&Chord::new(2, 0), &ask(set, neck));
            for quality in 0..chords::ALL.len() as u8 {
                for (root, low) in (0..12).flat_map(|r| [None, Some(45), Some(60)].map(|l| (r, l))) {
                    named.push((Chord::new(root, quality), Ask { low, last, ..ask(set, neck) }));
                }
            }
            for notes in (1u16..1 << 12).step_by(5) {
                let c = Chord::recognize(notes, notes.trailing_zeros() as u8);
                any.push((c, Ask { top: Some(71), low: Some(40), last, ..ask(set, neck) }));
            }
        }
        for (asks, label) in [(named, "chords"), (any, "any keys")] {
            let mut all: Vec<_> = asks.iter().map(|a| (time(a, 3), a)).collect();
            all.sort_by(|a, b| b.0 .0.total_cmp(&a.0 .0));
            let median = all[all.len() / 2].0 .0;
            // The slowest again, many times: another program on this core is not the search.
            let worst = all[..100].iter().map(|a| time(a.1, 100)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
            println!("{set:?} {label}: median {median:.1} us, at most {:.1} us ({} steps)", worst.0, worst.1);
        }
    }
}
