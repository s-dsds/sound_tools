//! How much room is around each preset: its reverb and echo as set, and what of them is heard.

use crate::loudness::{self, db, Sound};
use crate::{parallel, phrases, RATE};
use bass_engine::{render, Patch, Source};

/// What an effect adds, against the same phrase without it, in dB: everywhere, over 200 Hz where
/// it is heard, and under 200 Hz where it must not be.
struct Added {
    all: f32,
    high: f32,
    low: f32,
}

/// A value with what the macros, as they are saved, add to it. Only for parameters that go
/// straight from 0 to 1.
fn as_saved(p: &Patch, key: &str) -> f32 {
    let from_macros = |s: &bass_engine::patch::Slot| {
        let n = s.source.index().checked_sub(Source::Macro1.index())? + 1;
        (s.target == key && s.via.is_none()).then(|| s.amount * p.get(&format!("macro{n}")).unwrap_or(0.0))
    };
    (p.get(key).unwrap_or(0.0) + p.slots.iter().filter_map(from_macros).sum::<f32>()).clamp(0.0, 1.0)
}

fn added(with: &Sound, without: &Sound) -> Added {
    let wet: Sound = std::array::from_fn(|side| with[side].iter().zip(&without[side]).map(|(a, b)| a - b).collect());
    let against = |f: &dyn Fn(&Sound) -> f32| db(f(&wet)) - db(f(without));
    Added { all: against(&loudness::power), high: against(&loudness::power_over_200), low: against(&loudness::power_under_200) }
}

pub fn print(patches: &[(usize, &Patch)]) {
    println!("Added by reverb and echo, dB against the dry sound (>200: over 200 Hz, <200: under it).");
    println!("Settings with the macros as saved.");
    println!(
        "{:18} {:16} {:>5} {:>6} {:>7} {:>5} | {:>6} {:>5} {:>5} | {:>6} {:>5} {:>5} | {:>5} {:>5}",
        "preset", "category", "rev", "decay", "lowcut", "duck", "rv all", ">200", "<200", "echo", "fb", ">200", "small", ">200"
    );
    let rows = parallel(patches, |&(_, p)| {
        let (notes, bpm, seconds) = phrases::phrase(p);
        // Quieter and unclipped, so that the difference of two renderings is the effect and
        // nothing else. The pump would hide some of it.
        let volume = p.get("master_volume").unwrap() - 12.0;
        let base = p.clone().with("master_clip", 0.0).with("master_pump", 0.0).with("master_volume", volume);
        let on = |key: &str| base.get(key) == Some(1.0);
        let play = |p: &Patch| render(p, RATE, &notes, bpm, seconds);
        let whole = play(&base);
        // From the last effect back to the first: each against the sound that reaches it.
        let no_reverb = base.clone().with("reverb_on", 0.0);
        let no_echo = no_reverb.clone().with("delay_on", 0.0);
        let no_small = no_echo.clone().with("hyper_size", 0.0);
        let before_reverb = if on("reverb_on") { play(&no_reverb) } else { whole.clone() };
        let before_echo = if on("delay_on") { play(&no_echo) } else { before_reverb.clone() };
        let reverb = on("reverb_on").then(|| added(&whole, &before_reverb));
        let echo = on("delay_on").then(|| added(&before_reverb, &before_echo));
        let small = on("hyper_on").then(|| added(&before_echo, &play(&no_small)));
        (reverb, echo, small)
    });
    let level = |a: &Option<Added>, f: &dyn Fn(&Added) -> f32| {
        a.as_ref().map(f).filter(|v| *v > -80.0).map_or("-".into(), |v| format!("{v:.0}"))
    };
    for ((_, p), (reverb, echo, small)) in patches.iter().zip(rows) {
        let if_on = |on: bool, text: String| if on { text } else { "-".into() };
        let (r, e) = (reverb.is_some(), echo.is_some());
        println!(
            "{:18} {:16} {:>5} {:>6} {:>7} {:>5} | {:>6} {:>5} {:>5} | {:>6} {:>5} {:>5} | {:>5} {:>5}",
            p.name,
            p.category,
            if_on(r, format!("{:.2}", as_saved(p, "reverb_mix"))),
            if_on(r, format!("{:.1} s", p.get("reverb_decay").unwrap())),
            if_on(r, format!("{:.0} Hz", p.get("reverb_lowcut").unwrap())),
            if_on(r, format!("{:.2}", p.get("reverb_duck").unwrap())),
            level(&reverb, &|a| a.all),
            level(&reverb, &|a| a.high),
            level(&reverb, &|a| a.low),
            if_on(e, format!("{:.2}", as_saved(p, "delay_mix"))),
            if_on(e, format!("{:.2}", as_saved(p, "delay_feedback"))),
            level(&echo, &|a| a.high),
            if_on(small.is_some(), format!("{:.2}", p.get("hyper_size").unwrap())),
            level(&small, &|a| a.high),
        );
    }
}
