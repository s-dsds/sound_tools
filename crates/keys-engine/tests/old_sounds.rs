//! The first sounds are in people's songs: they stay as they are to the last bit.
//!
//! The sums hold where the mathematics library is the one they were made with, so only there are
//! they compared.
#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]

use keys_engine::presets::phrase;
use keys_engine::{factory_patches, render};

/// Of each sound the first five seconds of its phrase at 48 kHz.
const SUMS: [(&str, u64); 38] = [
    ("Init", 0xa85f0dbfeb30dedd),
    ("Warm Ballad", 0xde4481d292570d4d),
    ("Barking Hard", 0x0dc5ac33532d3465),
    ("Clear Bell", 0x0e49f4b6b6e29795),
    ("Wandering Suitcase", 0x9ddaae3dc590d9ab),
    ("Reggae Chord Chop", 0x4cb11b0617d857b9),
    ("Dub Chord", 0x7646d9954fc87057),
    ("Octave Voicing", 0xf3fb56f60ce07471),
    ("Late Night", 0x457796d1230d6435),
    ("Slow Bloom", 0x9d11d5690518e43d),
    ("Never Serviced", 0x6c866dd803877793),
    ("Breakbeat Chords", 0xf037f6ffbcd95ffd),
    ("Funk Sixteenths", 0x89d2097baba642ff),
    ("Pushed Too Far", 0xf5bafbd78f5977c2),
    ("Tine Bass", 0xdbc52a0bb0c07f05),
    ("Soul Stabs", 0x79a10ed6d5c78edb),
    ("Sweet Reed", 0x24b9c90d050b9e51),
    ("Reed Bite", 0xfc9d180bdf015996),
    ("Trembling Reed", 0x91a3be8a494ca65b),
    ("Ska Offbeat", 0x0a84119fff3b309d),
    ("Rocksteady Bubble", 0x6ec801d37598ea28),
    ("Smoky Corner", 0xfeb8c6d46df701ae),
    ("Hollow Reed", 0xc050d3ab1ccd9cb5),
    ("Torn Speaker", 0x459bcc94f4a44299),
    ("Reed Bass", 0x3f1b2c3539e69fb1),
    ("Bright Comping", 0xa84262b674511889),
    ("Muted Percussive", 0xffc7c7b659237969),
    ("Thin and Hollow", 0x30071c0b8ccb4691),
    ("Bass Riff", 0x56e33c6d780505b5),
    ("Lower Warmth", 0x09aa3d06097588d9),
    ("Upper Wire", 0x302fa12f2ce9da6d),
    ("Half Muted", 0xe004160225bc920d),
    ("Small Amp Funk", 0xd53b7ba7a1d8aea1),
    ("Reggae Clicks", 0x2352c3a12b94b054),
    ("Offbeat Pluck", 0x08aa54662aa6094a),
    ("Old Parlour", 0x27e6ffe9ffc9942d),
    ("Rubber Bass", 0x6cf7858584365a01),
    ("Growling Riff", 0xcb34b6f2b1b92679),
];

fn sum(sound: &[Vec<f32>; 2]) -> u64 {
    let bytes = sound.iter().flatten().flat_map(|x| x.to_bits().to_le_bytes());
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

#[test]
fn the_old_sounds_are_what_they_were_to_the_last_bit() {
    let of = |i: usize| {
        let patch = &factory_patches()[i];
        let phrase = phrase(patch);
        (patch.name.as_str(), sum(&render(patch, 48_000.0, &phrase.notes, phrase.bpm, phrase.seconds.min(5.0))))
    };
    const THREADS: usize = 4;
    let part = &|n: usize| (n..SUMS.len()).step_by(THREADS).map(|i| (i, of(i))).collect::<Vec<_>>();
    let mut now: Vec<_> = std::thread::scope(|scope| {
        let all: Vec<_> = (0..THREADS).map(|n| scope.spawn(move || part(n))).collect();
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    now.sort_by_key(|x| x.0);
    let now: Vec<_> = now.into_iter().map(|x| x.1).collect();
    assert_eq!(now, SUMS);
}
