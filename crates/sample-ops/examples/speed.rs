//! How long the long operations take on a big recording: `speed [minutes]` of stereo at 44.1 kHz.

use sample_kit::Peaks;
use sample_ops::clicks::{find_clicks, repair_clicks};
use sample_ops::level::{fade_out, gain, Curve, Over};
use sample_ops::rate::{reduce_bits, resample, Dither, Edges};
use sample_ops::stretch::{stretch, Material};
use sample_ops::{edit, find, measure, slices, Channels, Sound};
use std::time::Instant;

fn main() {
    let minutes: f64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(10.0);
    let frames = (minutes * 60.0 * 44_100.0) as usize;
    let mut seed = 1u64;
    let mut wave = |hz: f64| -> Vec<f32> {
        (0..frames)
            .map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let t = i as f64 / 44_100.0;
                let beat = (-(t * 2.0).fract() * 8.0).exp();
                let noise = (seed >> 40) as f64 / (1u64 << 23) as f64 - 1.0;
                (0.3 * (t * hz * std::f64::consts::TAU).sin() + 0.3 * beat * noise) as f32
            })
            .collect()
    };
    let mut sound = Sound::new(vec![wave(110.0), wave(164.8)], 44_100.0);
    println!("{minutes} minutes of stereo, {frames} frames");
    let all = sound.all();
    let time = |name: &str, sound: &mut Sound, work: &mut dyn FnMut(&mut Sound)| {
        let start = Instant::now();
        work(sound);
        println!("{name:<24}{:8.2} s", start.elapsed().as_secs_f64());
    };
    let go = &|_: f64| true;
    time("peaks, two channels", &mut sound, &mut |s| {
        for channel in &s.channels {
            Peaks::build_while(&[channel], &|_| true);
        }
    });
    time("gain, soft clip", &mut sound, &mut |s| gain(s, all.clone(), Channels::ALL, 1.0, Over::Soft));
    time("fade over all of it", &mut sound, &mut |s| fade_out(s, all.clone(), Channels::ALL, Curve::Smooth));
    time("reverse", &mut sound, &mut |s| edit::reverse(s, all.clone(), Channels::ALL));
    edit::reverse(&mut sound, all.clone(), Channels::ALL);
    time("delete near the start", &mut sound, &mut |s| edit::delete(s, 10..1000));
    time("loudness", &mut sound, &mut |s| _ = measure::loudness(s, all.clone(), Channels::ALL, go));
    time("root note", &mut sound, &mut |s| _ = measure::root_note(s, all.clone(), Channels::ALL));
    time("silences", &mut sound, &mut |s| _ = find::silences(s, all.clone(), -60.0, 4410));
    time("loop ends in 2 s", &mut sound, &mut |s| _ = find::loop_ends(s, 50_000, 200_000, 44_100, 5));
    time("hits", &mut sound, &mut |s| {
        println!("{} hits", slices::find_hits(s, all.clone(), go).map_or(0, |o| o.hits.len()));
    });
    time("clicks", &mut sound, &mut |s| {
        let clicks = find_clicks(s, all.clone(), Channels::ALL, 0.5, 60, go).unwrap_or_default();
        println!("{} clicks", clicks.len());
        repair_clicks(s, &clicks);
    });
    time("8 bit, shaped dither", &mut sound, &mut |s| reduce_bits(s, all.clone(), Channels::ALL, 8, Dither::Shaped));
    time("44.1 to 48 kHz", &mut sound, &mut |s| _ = resample(s, 48_000.0, Edges::Silence, go));
    time("stretch by a quarter", &mut sound, &mut |s| {
        let (all, frames) = (s.all(), s.frames() / 4 * 5);
        let _ = stretch(s, all, frames, Material::Music, go);
    });
}
