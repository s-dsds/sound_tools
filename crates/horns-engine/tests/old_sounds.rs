//! The first forty sounds are in people's songs: they stay as they are to the last bit.
//!
//! The sums hold where the mathematics library is the one they were made with, so only there are
//! they compared.
#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]

use horns_engine::presets::{factory_patches, factory_phrase};
use horns_engine::render::render;

/// Of each sound the first five seconds of its phrase at 48 kHz.
const SUMS: [(&str, u64); 40] = [
    ("Init", 0xe997d59758b15b07),
    ("Offbeat Stabs", 0xb3106efdf0ab2a36),
    ("Major Stabs", 0xbf5d99f577b16211),
    ("Minor Stabs", 0xd15029b6ce90c705),
    ("Marching Riff", 0xf7c7ec7fb2af3a4c),
    ("Unison Shout", 0x22346bfeb7a215f9),
    ("Punchy Accents", 0x97037488b48b805c),
    ("Trombone Melody", 0xb22ff912fe204125),
    ("Easy Section", 0xeb896b892524519a),
    ("Trumpet over Trombone", 0x40473097944d130c),
    ("Mellow Tenor", 0x4535b8bea0c96c65),
    ("Cup Mute Trumpet", 0x8ae07e17eb35b2b1),
    ("Faraway Trombone", 0xce5773eb04c76a19),
    ("Minor Shot", 0x063320615cd82478),
    ("Straight Mute Stabs", 0x76253ddcd0b458b9),
    ("Talking Trombone", 0x1f9687fd99a7f6bd),
    ("Dread Octaves", 0x1aa602fd660f6e4a),
    ("Hits with Falls", 0x800fc972634508fb),
    ("Ninth Stabs", 0x031cca19b675deb2),
    ("Long Fall Offs", 0x231c21cbc0326d9a),
    ("Doit Hits", 0x920e5d7423a632a0),
    ("Shaking Section", 0x8c0d4f820771bcc0),
    ("Swell and Cut", 0xfc61ff19efa291de),
    ("Unison Line", 0x3137c903d69e6982),
    ("Tenor Lead", 0x523baa564a267fd1),
    ("Growling Tenor", 0xebc1627748c85859),
    ("Blaring Trumpet", 0x28f2fcf35d035b59),
    ("Wah Trumpet", 0xd0b8556fd01df08d),
    ("Flutter Trombone", 0x2032f16b8d1cd535),
    ("Soft Section", 0x9b1796ce30f126d5),
    ("Slow Crescendo", 0x37a9017a2b2c4914),
    ("Trombone Choir", 0xc53cf5a2d64e1b85),
    ("Muted Choir", 0xc10026f624630999),
    ("Trombone Slide", 0xc8357eb68cd98551),
    ("Scooped Section", 0x3327f4a6a117ea95),
    ("Lazy Scoop Tenor", 0x81f3b929309da739),
    ("Trumpet", 0x7e6098844e6b08d9),
    ("Trombone", 0x589b2fcd0ad6a3dd),
    ("Tenor Saxophone", 0x0f58324a787be1c5),
    ("Dealt Chords", 0xd52c4cae8a912acc),
];

fn sum(sound: &[Vec<f32>; 2]) -> u64 {
    let bytes = sound.iter().flatten().flat_map(|x| x.to_bits().to_le_bytes());
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

#[test]
fn the_old_sounds_are_what_they_were_to_the_last_bit() {
    let of = |i: usize| {
        let (patch, phrase) = (&factory_patches()[i], factory_phrase(i));
        (patch.name.as_str(), sum(&render(patch, 48_000.0, &phrase.notes, phrase.bpm, phrase.seconds().min(5.0))))
    };
    const THREADS: usize = 4;
    let part = &|n: usize| (n..40).step_by(THREADS).map(|i| (i, of(i))).collect::<Vec<_>>();
    let mut now: Vec<_> = std::thread::scope(|scope| {
        let all: Vec<_> = (0..THREADS).map(|n| scope.spawn(move || part(n))).collect();
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    now.sort_by_key(|x| x.0);
    let now: Vec<_> = now.into_iter().map(|x| x.1).collect();
    assert_eq!(now, SUMS);
}
