//! Sends a WAV through a chain of devices and writes what comes out.
//! `cargo run --release -p amp-kit --example amp-chain -- in.wav out.wav "tape drive=0.4" "room size=0.2 mix=0.3"`
//!
//! Knobs that are not named stay at their defaults; choices go by label (`speed=7.5_ips`) or number. The name of
//! a rig (`rig:ja_skank`, see `common/rigs.rs`) stands for all of its devices. `-` instead of a file reads a
//! click, writes nothing, or lists the devices when it stands alone.

mod common;
#[path = "common/rigs.rs"]
mod rigs;
use amp_kit::DEVICES;
use common::*;
use std::path::Path;

fn list() {
    for d in DEVICES {
        println!("{:10} {:20} {:9} {}", d.key, d.name, d.category.name(), d.hint);
        for k in d.knobs {
            println!("    {:10} {:12} {} to {}, {}: {}", k.key, k.name, k.text(k.min), k.text(k.max), k.text(k.default), k.hint);
        }
    }
    for r in &rigs::RIGS {
        println!("rig:{} \"{}\", for {:?}: {}", r.key, r.name, r.instrument, r.chain.join(" -> "));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        return list();
    }
    let ([mut l, mut r], sr) = match &args[0][..] {
        "-" => {
            let mut x = vec![0.0; 192_000];
            x[480] = 1.0;
            ([x.clone(), x], 48_000.0)
        }
        path => read_wav(Path::new(path)),
    };
    println!("{:44} rms {:6.1} dB  peak {:5.2}", "in", db(rms(&l)), peak(&l).max(peak(&r)));
    let chain: Vec<&str> = args[2..]
        .iter()
        .flat_map(|text| match text.strip_prefix("rig:") {
            Some(key) => rigs::RIGS.iter().find(|r| r.key == key).unwrap_or_else(|| panic!("no rig called {key}")).chain.to_vec(),
            None => vec![&text[..]],
        })
        .collect();
    rigs::play(&chain, &mut l, &mut r, sr, |text, l, r| {
        println!("{text:44} rms {:6.1} dB  peak {:5.2}", db(rms(l)), peak(l).max(peak(r)));
    });
    if args[1] != "-" {
        write_wav(Path::new(&args[1]), &l, &r, sr);
    }
}
