//! Renders one sound with some of its values changed, for looking at and listening to.
//!
//! cargo run --release -p drum-synth --example drum-render -- OUT.wav NAME [key=value …]
//!     [velocity=0.8] [vary=0.3] [seed=1] [tune=0] [hits=4] [gap=0.5] [rate=48000]
//!
//! With `-` for OUT.wav it prints the sound instead: key, least, most, value.
//!
//! NAME is a sound of the factory list or of the default kit. With `hits`, that many hits `gap`
//! seconds apart, each with its own seed.

mod common;

use drum_synth::analysis::{loudness, peak, to_db};
use drum_synth::{render, Hit};


fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(out), Some(name)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: drum-render OUT.wav NAME [key=value …] [velocity=1] [vary=0] [seed=0] [hits=1] [gap=0.5] [rate=48000]");
        std::process::exit(2);
    };
    let Some((_, mut sound)) = common::find_sound(name) else {
        eprintln!("no sound {name}");
        std::process::exit(2);
    };
    if out == "-" {
        for (spec, value) in sound.model.specs().iter().zip(sound.values) {
            println!("{} {} {} {value}", spec.key, spec.min, spec.max);
        }
        return;
    }
    let mut hit = Hit::default();
    let (mut hits, mut gap, mut rate) = (1usize, 0.5f64, 48_000.0f64);
    for a in &args[3..] {
        let Some((key, value)) = a.split_once('=') else { continue };
        let value: f32 = value.parse().unwrap_or(0.0);
        match key {
            "velocity" => hit.velocity = value,
            "vary" => hit.vary = value,
            "seed" => hit.seed = value as u32,
            "hits" => hits = value as usize,
            "gap" => gap = f64::from(value),
            "rate" => rate = f64::from(value),
            _ if sound.model.index_of(key).is_none() => eprintln!("{:?} has no {key}", sound.model),
            _ => sound = sound.with(key, value),
        }
    }
    let (mut left, mut right) = (vec![], vec![]);
    for k in 0..hits {
        let (l, r) = render(&sound, Hit { seed: hit.seed + k as u32, ..hit }, rate, 12.0);
        let at = (k as f64 * gap * rate) as usize;
        let end = (at + l.len()).max(left.len());
        left.resize(end, 0.0);
        right.resize(end, 0.0);
        for i in 0..l.len() {
            left[at + i] += l[i];
            right[at + i] += r[i];
        }
    }
    println!("{name}: peak {:.1} dB, {:.1} LUFS, {:.2} s", to_db(peak(&left)), loudness(&left, rate), left.len() as f64 / rate);
    common::write_wav(std::path::Path::new(out), &[&left, &right], rate).expect("cannot write");
}
