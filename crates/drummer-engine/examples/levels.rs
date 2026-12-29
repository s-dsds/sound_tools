//! How loud every piece and every kit is, and how its sound spreads over the octaves:
//! `cargo run --release -p drummer-engine --example drummer-levels`.

#[path = "../tests/common/mod.rs"]
mod common;
use common::*;
use drum_synth::analysis::*;
use drummer_engine::keys::Act;

const NAMES: [&str; 7] = ["main", "kick", "snare", "hats", "toms", "over", "room"];

fn main() {
    let acts = [Act::Kick, Act::CrossStick, Act::Snare, Act::RimShot, Act::Tom(3), Act::Tom(0), Act::Hat, Act::HatOpen, Act::Crash(0), Act::Ride];
    for patch in drummer_engine::factory_patches() {
        let mut flat = patch.clone().with("bleed", 0.0).with("buzz", 0.0);
        flat = flat.with("mic_close", 0.0).with("mic_over", 0.0).with("mic_room", 0.0);
        println!("== {}", patch.name);
        for act in acts {
            let h = play(&flat, 1.0, &[(0.0, Do::Hit(act, 1.0))]);
            let l = |i: usize| (loudness(&h.0[i][0], SR), to_db(peak(&h.0[i][0]).max(peak(&h.0[i][1]))));
            let near = (1..5).max_by(|a, b| l(*a).0.total_cmp(&l(*b).0)).unwrap();
            let (bands, ring) = (octaves(&h.0[5][0]), t60(&h.0[5][0], 2000.0, 8000.0));
            println!(
                "{act:?}: {} {:.1?} over {:.1?} room {:.1?} (LUFS, peak), octaves {bands:.0?}, down 60 dB after {ring:.2} s",
                NAMES[near], l(near), l(5), l(6)
            );
        }
        let h = play(&patch, 4.8, &groove());
        println!("groove main {:.1} LUFS peak {:.1}", loudness(&h.0[0][0], SR), to_db(peak(&h.0[0][0])));
        for i in 1..7 {
            println!("   {} {:.1} {:.1}", NAMES[i], loudness(&h.0[i][0], SR), to_db(peak(&h.0[i][0])));
        }
    }
}
