use super::*;

const SR: f64 = 48_000.0;
const HERE: RoomParams = RoomParams { size: 0.4, decay: 0.8, damp: 0.5 };

/// The answer of a room to a click on both sides.
fn answer(kind: RoomKind, p: RoomParams, cut: usize) -> [Vec<f32>; 2] {
    let n = (p.decay * 2.5 * SR as f32) as usize + 24_000;
    let mut rooms = Rooms::new(SR, 512);
    rooms.choose(kind);
    let mut input = vec![0.0f32; n];
    input[100] = 1.0;
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    for ((x, l), r) in input.chunks(cut).zip(l.chunks_mut(cut)).zip(r.chunks_mut(cut)) {
        if !rooms.process([x, x], [l, r], &p) {
            l.fill(0.0);
            r.fill(0.0);
        }
    }
    assert!(rooms.idle(), "{kind:?} {p:?} never ends");
    [l, r]
}

fn power(x: &[f32]) -> f64 {
    x.iter().map(|v| f64::from(*v).powi(2)).sum()
}

#[test]
fn the_kinds_have_their_own_names_and_keys_and_the_first_is_the_old_room() {
    for (i, k) in RoomKind::ALL.into_iter().enumerate() {
        assert_eq!(RoomKind::from_key(k.key()), Some(k));
        assert!(RoomKind::ALL[..i].iter().all(|o| o.name() != k.name() && o.key() != k.key()));
        assert!(k.hint().ends_with('.') && k.hint().len() <= 110);
    }
    assert_eq!(RoomKind::default(), RoomKind::Smooth);
    assert_eq!(RoomKind::from_key("cave"), None);
}

#[test]
fn both_rooms_are_about_as_loud() {
    for (size, decay) in [(0.4, 0.8), (0.15, 0.35), (0.5, 0.6), (0.8, 1.5)] {
        let p = RoomParams { size, decay, damp: 0.5 };
        let [a, b] = RoomKind::ALL.map(|k| answer(k, p, 256).iter().map(|x| power(x)).sum::<f64>());
        let db = 10.0 * (b / a).log10();
        assert!(db.abs() < 3.0, "size {size}, decay {decay}: {db:+.1} dB");
    }
}

#[test]
fn a_room_does_not_depend_on_the_blocks() {
    for kind in RoomKind::ALL {
        assert_eq!(answer(kind, HERE, 256), answer(kind, HERE, 41), "{kind:?}");
    }
}

/// How crowded a stretch is, against noise, which is 1: the share of it beyond its own spread.
fn density(x: &[f32]) -> f64 {
    let spread = (power(x) / x.len() as f64).sqrt();
    x.iter().filter(|v| f64::from(v.abs()) > spread).count() as f64 / x.len() as f64 / 0.3173
}

#[test]
fn walls_of_wood_are_a_crowd_within_a_hundredth_of_a_second() {
    let p = RoomParams { size: 0.15, decay: 0.35, damp: 0.5 };
    let [l, _] = answer(RoomKind::Wood, p, 256);
    let first = l.iter().position(|v| v.abs() > 1e-4).unwrap();
    let after = |ms: f64| {
        let at = first + (ms * 1e-3 * SR) as usize;
        density(&l[at..at + 960])
    };
    assert!(after(1.0) > 0.7, "{}", after(1.0));
    assert!(after(10.0) > 0.75, "{}", after(10.0));
}

#[test]
fn another_room_takes_over_and_the_first_rings_out() {
    let mut rooms = Rooms::new(SR, 256);
    let (mut l, mut r) = (vec![0.0f32; 256], vec![0.0f32; 256]);
    let mut click = vec![0.0f32; 256];
    click[0] = 1.0;
    let none = vec![0.0f32; 256];
    assert!(rooms.process([&click, &click], [&mut l, &mut r], &HERE));
    for _ in 0..8 {
        rooms.process([&none, &none], [&mut l, &mut r], &HERE);
    }
    let before = power(&l);
    rooms.choose(RoomKind::Wood);
    rooms.process([&none, &none], [&mut l, &mut r], &HERE);
    let after = power(&l);
    assert!(after > 0.3 * before && after < 3.0 * before, "{before} {after}");
    for _ in 0..500 {
        rooms.process([&none, &none], [&mut l, &mut r], &HERE);
    }
    assert!(rooms.idle());
}

/// Writes answers to clicks for whoever wants to look at them: ROOM_DUMP=folder.
#[test]
#[ignore]
fn writes_its_answers_down() {
    let Ok(folder) = std::env::var("ROOM_DUMP") else { return };
    for (name, size, decay, damp) in [("small", 0.15, 0.35, 0.5), ("default", 0.4, 0.8, 0.5), ("roomy", 0.5, 0.7, 0.35), ("tiny", 0.05, 0.25, 0.6)] {
        for kind in RoomKind::ALL {
            let [l, r] = answer(kind, RoomParams { size, decay, damp }, 256);
            let bytes: Vec<u8> = l.iter().zip(&r).flat_map(|(l, r)| [*l, *r]).flat_map(f32::to_le_bytes).collect();
            std::fs::write(format!("{folder}/{name}-{}.f32", kind.key()), bytes).unwrap();
        }
    }
}
