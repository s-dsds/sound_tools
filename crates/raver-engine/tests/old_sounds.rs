//! The sounds that songs already use stay what they were, to the last bit.
//!
//! The checksums were taken before the clean distortion, the low cut and the air came in. If a
//! change is meant to alter an old sound: it is not. Make a new sound beside it.

mod common;
use raver_engine::render::{engine, render};
use raver_engine::{presets, Note, Patch, RenderNote};

/// How many sounds there were.
const OLD: usize = 79;

/// FNV-1a over the bits of the samples.
fn sum(hash: u64, sound: &[Vec<f32>; 2]) -> u64 {
    let bytes = sound.iter().flatten().flat_map(|x| x.to_bits().to_le_bytes());
    bytes.fold(hash, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// Its phrase, a chord at two other rates, and a note while its parameters move.
fn checksum(p: &presets::Preset) -> u64 {
    let mut hash = sum(0xcbf2_9ce4_8422_2325, &render(&p.patch, 48_000.0, &p.phrase.notes(), p.phrase.bpm, p.phrase.seconds()));
    let chord = [45, 57, 60].map(|key| RenderNote { beat: 0.0, beats: 0.5, key, velocity: 0.8 });
    for rate in [44_100.0, 96_000.0] {
        hash = sum(hash, &render(&p.patch, rate, &chord, 120.0, 0.4));
    }
    sum(hash, &moved(&p.patch))
}

fn moved(patch: &Patch) -> [Vec<f32>; 2] {
    let mut e = engine(patch, 48_000.0);
    let mut out = [Vec::new(), Vec::new()];
    e.note_on(Note { key: 50, channel: 0, id: None }, 0.9);
    for (key, value) in [("cutoff", 900.0), ("dist", 1.0), ("dist_drive", 20.0), ("dist_place", 1.0), ("volume", -6.0), ("ensemble", 3.0)] {
        e.set_value(raver_engine::params::index_of(key).unwrap(), value);
        let part = common::run(&mut e, 777);
        out.iter_mut().zip(part).for_each(|(all, part)| all.extend(part));
    }
    out
}

#[test]
fn every_old_sound_is_the_same_to_the_last_bit() {
    let old = &presets::factory()[..OLD];
    let part = |part: &'static [presets::Preset]| move || part.iter().map(|p| (p.patch.name.as_str(), checksum(p))).collect::<Vec<_>>();
    let parts: Vec<_> = old.chunks(OLD.div_ceil(4)).map(|p| std::thread::spawn(part(p))).collect();
    let now: Vec<(&str, u64)> = parts.into_iter().flat_map(|p| p.join().unwrap()).collect();
    if now != SUMS {
        now.iter().for_each(|(name, sum)| println!("    ({name:?}, {sum:#018x}),"));
    }
    let known = |name: &str| SUMS.iter().find(|s| s.0 == name).map(|s| s.1);
    let changed: Vec<&str> = now.iter().filter(|(name, sum)| known(name) != Some(*sum)).map(|s| s.0).collect();
    assert!(changed.is_empty(), "changed: {changed:?}");
    assert_eq!(now.len(), SUMS.len());
}

const SUMS: &[(&str, u64)] = &[
    ("Diving Hoover", 0xba06f840bcecb4c5),
    ("Rising Hoover", 0xb5dc010f58facf3b),
    ("Dark Hoover", 0x66ff87c1863375c4),
    ("Sliding Hoover", 0xede4e79cc262c477),
    ("Swarm Hoover", 0x327a4ce6aa6bc66c),
    ("Hoover Chord", 0xc0baccfd5b07086f),
    ("Bent Hoover", 0xbf53f6f23acc9325),
    ("Torn Hoover", 0x54912bb3eb6b2caf),
    ("Hoover Pad", 0xa7afaaf0e02e0050),
    ("Minor Stab", 0x9869f867183919a9),
    ("Major Stab", 0xfc5d6cd4eee4f6b0),
    ("Suspended Stab", 0x07e4043b40032f39),
    ("Minor Seventh Stab", 0xe02d684ee25a3d51),
    ("Short Organ Stab", 0x0d32807b0f36c148),
    ("Brassy Stab", 0x8f12c7c8562041c7),
    ("Warehouse Stab", 0xe947aecced6fb817),
    ("Hollow Stab", 0xd890a67bc772f1ed),
    ("Smoky Chord", 0x0fad82ac8cf21057),
    ("Crushed Stab", 0xa9e5bfba9c49f981),
    ("Swept Fifth Stab", 0x2dac36b7a3e992fb),
    ("Detuned Lead", 0xec3dbe18e88261c1),
    ("Wide Pad", 0x16a74723918eb7d6),
    ("Saw Pluck", 0xd9f2fa21e6e34f15),
    ("Trance Saws", 0x657f6e3dee160e47),
    ("Sync Lead", 0xf1bf8f85493d2957),
    ("Lonely Saw", 0xbd8cb67c9d988898),
    ("Chopped Saws", 0x44d1b361f16abff0),
    ("Opening Pad", 0x720badec1a365d2a),
    ("Fifth Lead", 0x2416209efcb679bb),
    ("Reese", 0x884c6890a426ba0b),
    ("Dark Reese", 0xecbac347d97d39da),
    ("Notched Reese", 0xc25f51c221be28c9),
    ("Snarling Reese", 0xc868e8c744987748),
    ("Rolling Sub", 0x9bedacf7e729c928),
    ("Deep Sine", 0x80c9dfdb34bdd670),
    ("Squelching Line", 0x91f02fd0ff98ebb1),
    ("Square Squelch", 0x153f05b7ee409d87),
    ("Hollow Square", 0x0d57ff436b6a77d1),
    ("Round Dub Bass", 0xfd7ce4895e0bb75b),
    ("Rubber Funk Bass", 0xf4b2ccea1703907d),
    ("Bent Metal Bass", 0xd33f5eafdf447f91),
    ("Long Distorted Kick", 0x7424ff26e34b76d2),
    ("Hard Short Kick", 0x9b5a5a00b21a9079),
    ("Clean Deep Kick", 0xf2f4346f66fa06bb),
    ("Screaming Kick", 0xab1f9fddf2b5b0a6),
    ("Folded Kick", 0x74f9f64cb7aa7114),
    ("Tube Kick", 0x8cc409f9eed04283),
    ("Break Kick", 0xcaf32055dd4b7161),
    ("Rumbling Kick", 0xe1bb0d24551a9f0f),
    ("Screech", 0x06e04a3bc659a96a),
    ("Torn Screech", 0x20ac2d3834bb0254),
    ("Ringing Shriek", 0xb7df1f5a9136e287),
    ("Rave Siren", 0xf24d396952144fc6),
    ("Dub Siren", 0xb2b503a330660390),
    ("Rising Dub Siren", 0xd8051cf240446f48),
    ("Air Raid", 0x0d5107d08c30dd65),
    ("Two-Tone Alarm", 0x9ff0cc36b8718169),
    ("Laser Shot", 0xa48f30140304cf37),
    ("Computer Talk", 0x5c46764b1cfe017f),
    ("Whistle Lead", 0x87e84d24e588c3d5),
    ("Horn Section Stab", 0xbf818b123f3b0874),
    ("Offbeat Horns", 0x3e6cf05d006e9e57),
    ("Funk Punch Horns", 0xbee177247fd9c2e9),
    ("Solo Horn", 0xf93551f627f014a6),
    ("Low Trombones", 0x22b9bf2fd76bb457),
    ("Soft Brass Pad", 0x2d019194ed752a22),
    ("Soft Strings", 0x952790f1cf5a855a),
    ("String Machine", 0xdbb8655e3e07142d),
    ("Disco Strings", 0x03b116267c426b27),
    ("Short Bows", 0x819ebe908f4c6b36),
    ("Hard Digital Piano", 0x052e89daa63e4649),
    ("House Piano", 0xefce8f0a5bd58c7c),
    ("Soft Electric Piano", 0xbc526006a2a1629e),
    ("Barking Electric Piano", 0xc7a5b5668fd0d186),
    ("Bell Keys", 0xf1b9aaaa2b11c155),
    ("Glass Pluck", 0x856f38944586727b),
    ("Bubbling Organ", 0x20128724dedc201e),
    ("Clicking Organ", 0x787301d163e80bc9),
    ("Damped Clav", 0x0f48d466a0ffad5c),
];
