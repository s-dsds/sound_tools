//! Sounds that were there stay as they are, to the last bit: checksums of them, taken before the
//! Clean quality came in, against what they are now. `UNCHANGED=print` prints new lines.
//!
//! The maths library decides the last bit of a sine, so this holds only where the list was made.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use bass_engine::params::{filter, osc, table, FILTER, FILTERS, OSC};
use bass_engine::{factory_patches, render, Patch, RenderNote};
use std::sync::atomic::{AtomicUsize, Ordering};

const LIST: &str = include_str!("unchanged.txt");

/// What is played: every sound of the bank there was, and an init patch through each kind of warp,
/// filter and distortion there was, hard driven.
fn sounds() -> Vec<(String, Patch)> {
    let mut all: Vec<_> = factory_patches().iter().map(|p| (format!("{}/{}", p.category, p.name), p.clone())).collect();
    let spread = || Patch::init().with("osc1_unison", 3.0).with("osc1_level", 0.9);
    for (i, name) in osc::WARPS.iter().enumerate() {
        all.push((format!("Warp/{name}"), spread().with("osc1_warp_mode", i as f32).with("osc1_warp", 0.6)));
    }
    for (i, name) in FILTERS.iter().enumerate() {
        let p = spread().on(&["filter1", "fxfilter"]).with("filter1_kind", i as f32).with("fxfilter_kind", i as f32);
        all.push((format!("Filter/{name}"), p.with("filter1_drive", 0.7).with("filter1_reso", 0.6).with("filter1_morph", 0.4)));
    }
    for (i, name) in bass_engine::params::dist::KINDS.iter().enumerate() {
        let p = spread().on(&["dist1", "dist2", "squash"]).with("dist1_kind", i as f32).with("dist2_kind", i as f32);
        all.push((format!("Dist/{name}"), p.with("dist1_drive", 0.7).with("dist2_mix", 0.5).with("dist2_lowcut", 200.0)));
    }
    all
}

/// Three notes, one of them tied to the one before, one high; two seconds with what rings on.
fn checksum(p: &Patch) -> u64 {
    let notes = [(0.0, 1.3, 29, 0.9), (1.0, 1.2, 36, 0.5), (2.5, 1.5, 60, 1.0)];
    let notes = notes.map(|(beat, beats, key, velocity)| RenderNote { beat, beats, key, velocity });
    let sound = render(p, 48_000.0, &notes, 140.0, 2.0);
    let bytes = sound.iter().flatten().flat_map(|x| x.to_bits().to_le_bytes());
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

#[test]
fn every_sound_there_was_is_the_same_to_the_last_bit() {
    let sounds = sounds();
    let next = AtomicUsize::new(0);
    let mut now: Vec<(usize, u64)> = std::thread::scope(|s| {
        let work = || std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, checksum(&sounds.get(i)?.1))))).collect::<Vec<_>>();
        let threads: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    now.sort_unstable();
    let now: Vec<String> = now.iter().map(|(i, sum)| format!("{sum:016x} {}", sounds[*i].0)).collect();
    if std::env::var("UNCHANGED").is_ok_and(|v| v == "print") {
        now.iter().for_each(|line| println!("{line}"));
        return;
    }
    let missing: Vec<&str> = LIST.lines().filter(|line| !now.iter().any(|n| n == line)).collect();
    assert!(LIST.lines().count() >= 120, "the list itself has lost lines");
    assert!(missing.is_empty(), "changed or gone:\n{}", missing.join("\n"));
}

/// Hosts and songs know parameters by these.
#[test]
fn every_parameter_there_was_keeps_its_id_key_and_default() {
    let now: Vec<String> = table().iter().map(|p| format!("{} {} {}", p.id, p.key, p.spec.default)).collect();
    if std::env::var("UNCHANGED").is_ok_and(|v| v == "print") {
        now.iter().for_each(|line| println!("{line}"));
        return;
    }
    let gone: Vec<&str> = include_str!("unchanged_params.txt").lines().filter(|line| !now.iter().any(|n| n == line)).collect();
    assert!(gone.is_empty(), "changed or gone:\n{}", gone.join("\n"));
    assert_eq!(table()[OSC.at(0, osc::ON)].id, 1000);
    assert_eq!(table()[FILTER.at(1, filter::KIND)].key, "filter2_kind");
}
