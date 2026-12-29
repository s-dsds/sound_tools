//! When things begin and end, and what does and does not change them.

mod common;
use common::*;
use sweep_engine::render::{engine, render_through, Tempo};
use sweep_engine::{render, Engine, Expression, Note, Patch, RenderNote, Song, Who};

const LATE: usize = Engine::LATENCY;

fn at(beat: f64, key: u8) -> RenderNote {
    RenderNote { beat, beats: 1.0, key, velocity: 1.0 }
}

/// Every riser of the factory, and two bare ones.
fn risers() -> Vec<Patch> {
    let mut all: Vec<Patch> = sweep_engine::presets::factory().iter().filter(|p| p.patch.group == "Risers").map(|p| p.patch.clone()).collect();
    all.push(Patch::init().with("noise_level", 0.0).with("tone_level", 1.0).pick("tone_wave", "Sine").with("start_level", 0.0));
    all
}

#[test]
fn a_riser_ends_on_its_beat_at_any_tempo_and_through_a_ramp() {
    let tempi = [
        ("145", Tempo::steady(145.0)),
        ("174", Tempo::steady(174.0)),
        ("200", Tempo::steady(200.0)),
        ("145 to 200", Tempo { from: (4.0, 145.0), to: (20.0, 200.0) }),
        ("200 to 90", Tempo { from: (6.0, 200.0), to: (9.0, 90.0) }),
    ];
    let mut worst = 0.0f64;
    for patch in risers() {
        // The longest once: what it proves does not hang on the sound.
        let lengths = ["1 beat", "16 beats", "32 beats"];
        for length in &lengths[..if patch.name == "Noise Riser" { 3 } else { 2 }] {
            let patch = patch.clone().pick("length", length);
            for (name, tempo) in &tempi {
                let start = 3.0;
                let end = start + patch.beats();
                let (sound, beats) = render_through(&patch, SR, &[at(start, 60)], *tempo, (end + 2.0) * 0.67);
                let bar = beats.partition_point(|b| *b < end) + LATE;
                // The oversampler reaches 0.4 ms further. The last frame that is louder than what is forgiven after a cut.
                let last = last_over(&sound, -60.0);
                let off = (last as f64 - bar as f64) * 1000.0 / SR;
                assert!((-1.0..=0.4).contains(&off), "{}, {length}, {name}: ends {off:.3} ms after the bar", patch.name);
                worst = worst.max(off.abs());
                // Full until a few milliseconds before.
                let near = |from: usize, to: usize| peak(&sound[0][bar - ms(from as f64)..bar - ms(to as f64)]);
                assert!(near(60, 4) > 0.1, "{}, {length}, {name}: {}", patch.name, near(60, 4));
                assert!(last_over(&sound, -120.0) <= bar + ms(1.0), "{}: something rings on", patch.name);
            }
        }
    }
    println!("at most {worst:.3} ms off the bar");
}

#[test]
fn a_note_begins_at_its_frame_and_a_key_that_is_a_little_late_still_lands_on_the_bar() {
    let patch = Patch::init().pick("length", "4 beats").with("start_level", 0.0);
    let frame = |beat: f64| (beat * 60.0 / 150.0 * SR).round() as usize + LATE;
    let sound = render(&patch, SR, &[at(1.0, 60)], 150.0, 4.0);
    // The oversampler is heard a hair before what it passes.
    assert!(peak(&sound[0][..frame(1.0) - 20]) < 1e-4 && peak(&sound[0][frame(1.0)..frame(1.0) + ms(8.0)]) > 0.02);
    for (start, end) in [(1.04, 5.0), (0.955, 5.0), (1.125, 5.125)] {
        let sound = render(&patch, SR, &[at(start, 60)], 150.0, 4.0);
        let off = last_over(&sound, -60.0) as i64 - frame(end) as i64;
        assert!((-48..5).contains(&off), "from {start}: {off} frames after {end}");
    }
    let free = patch.with("land_on_beat", 0.0);
    let off = last_over(&render(&free, SR, &[at(1.04, 60)], 150.0, 4.0), -60.0) as i64 - frame(5.04) as i64;
    assert!((-48..5).contains(&off), "{off}");
}

#[test]
fn the_same_seed_gives_the_same_bytes_and_another_one_other_noise() {
    for p in sweep_engine::presets::factory() {
        let short = p.patch.clone().pick("length", "2 beats");
        let one = play(&short, p.phrase.key, 150.0, 1.5);
        assert_eq!(one, play(&short, p.phrase.key, 150.0, 1.5), "{}", p.patch.name);
        if p.patch.name != "Sub Drop" {
            assert_ne!(one, play(&short.with("seed", 2.0), p.phrase.key, 150.0, 1.5), "{}", p.patch.name);
        }
    }
}

#[test]
fn blocks_of_any_size_give_the_same_sound() {
    for p in sweep_engine::presets::factory() {
        let patch = p.patch.clone().pick("length", "2 beats");
        let run = |sizes: &[usize]| {
            let mut e = engine(&patch, SR);
            let (mut l, mut r) = (vec![0.0; 40_000], vec![0.0; 40_000]);
            let (mut done, mut n) = (0, 0);
            // What happens, and the tempo that changes at a frame of its own.
            let marks = [0, 101, 7001, 12_345, 20_000, 26_000, 40_000];
            let (mut beat, mut bpm) = (8.0, 145.0);
            while done < l.len() {
                match marks.iter().position(|m| *m == done) {
                    Some(1) => e.note_on(Note { key: p.phrase.key, channel: 0, id: None }, 0.9),
                    Some(2) => bpm = 163.0,
                    Some(3) => e.set_value(sweep_engine::params::WIDTH_TO, 0.2),
                    Some(4) => e.note_on(Note { key: 50, channel: 0, id: None }, 0.5),
                    Some(5) => e.pitch_bend(0.7),
                    _ => {}
                }
                let next = *marks.iter().find(|m| **m > done).unwrap();
                let size = sizes[n % sizes.len()].min(next - done);
                e.song(Song { beat: Some(beat), bpm });
                e.process(&mut l[done..done + size], &mut r[done..done + size]);
                beat += size as f64 * bpm / 60.0 / SR;
                (done, n) = (done + size, n + 1);
            }
            [l, r]
        };
        let whole = run(&[1000]);
        assert!(peak(&whole[0]) > 0.02);
        for sizes in [&[1][..], &[64], &[333], &[7, 512, 31, 90]] {
            assert!(run(sizes) == whole, "{}, {sizes:?}", p.patch.name);
        }
    }
}

#[test]
fn nothing_clicks_at_either_end() {
    // A sine at full level from its first moment to its last shows every corner.
    let sine = Patch::init()
        .with("noise_level", 0.0)
        .with("tone_level", 0.5)
        .pick("tone_wave", "Sine")
        .with("tone_voices", 1.0)
        .with("start_level", 0.0)
        .with("tone_rise", 0.0)
        .pick("length", "1 beat");
    let sound = mid(&play(&sine, 60, 150.0, 1.0));
    let end = ms(400.0) + LATE;
    let steady = energy_over(&sound, 6000.0, ms(100.0), ms(120.0));
    let (first, last) = (energy_over(&sound, 6000.0, 0, ms(20.0)), energy_over(&sound, 6000.0, end - ms(10.0), end + ms(10.0)));
    let tone = sound[ms(100.0)..ms(120.0)].iter().map(|x| x * x).sum::<f64>();
    let db = |x: f64| 10.0 * (x / tone).max(1e-20).log10();
    println!("over 6 kHz against the tone: steady {:.0} dB, start {:.0} dB, end {:.0} dB", db(steady), db(first), db(last));
    assert!(db(first) < -65.0 && db(last) < -65.0);
    // Whatever the sound, its last step is nothing.
    for p in sweep_engine::presets::factory() {
        let sound = render(&p.patch, SR, &p.phrase.notes(), p.phrase.bpm, p.phrase.seconds());
        let last = sound[0].iter().rposition(|x| *x != 0.0).unwrap_or(0);
        let step = sound[0][last].abs();
        assert!(step < 3.2e-4, "{}: a last step of {:.0} dB", p.patch.name, 20.0 * step.log10());
    }
}

#[test]
fn a_riser_goes_on_when_its_key_is_up_unless_told_otherwise() {
    let patch = Patch::init().with("start_level", 0.0).pick("length", "4 beats");
    let sound = render(&patch, SR, &[at(0.0, 60)], 120.0, 2.5);
    assert!(peak(&sound[0][ms(1800.0)..ms(1950.0)]) > 0.1);
    let stops = patch.clone().pick("key_up", "Stops").with("release", 20.0);
    let sound = render(&stops, SR, &[at(0.0, 60)], 120.0, 2.5);
    assert!(peak(&sound[0][ms(300.0)..ms(490.0)]) > 0.1 && peak(&sound[0][ms(560.0)..]) == 0.0);
    // Not cut: it fades from its end on.
    let fades = patch.with("cut_at_end", 0.0).with("release", 200.0);
    let sound = render(&fades, SR, &[at(0.0, 60)], 120.0, 2.5);
    assert!(peak(&sound[0][ms(2020.0)..ms(2080.0)]) > 0.05 && peak(&sound[0][ms(2240.0)..]) == 0.0);
}

/// A riser of four beats and a hit, with the song stopped or moved after a beat.
fn interrupted(after: Option<f64>) -> [f32; 2] {
    ["Up", "Hit"].map(|direction| {
        let patch = Patch::init().pick("direction", direction).pick("length", "4 beats").with("start_level", 0.0).with("body_level", 1.0);
        let mut e = engine(&patch, SR);
        e.song(Song { beat: Some(0.0), bpm: 120.0 });
        e.note_on(note(60), 1.0);
        run(&mut e, 24_000);
        e.song(Song { beat: after, bpm: 120.0 });
        run(&mut e, ms(60.0));
        peak(&run(&mut e, 4800)[0])
    })
}

#[test]
fn a_song_that_stops_or_jumps_takes_the_riser_with_it_and_lets_the_hit_ring() {
    for after in [None, Some(16.0)] {
        let [riser, hit] = interrupted(after);
        assert!(riser < 1e-4 && hit > 1e-3, "{after:?}: {riser}, {hit}");
    }
    let [riser, hit] = interrupted(Some(1.0));
    assert!(riser > 0.05 && hit > 1e-3, "it goes on with the song");
}

#[test]
fn a_length_that_comes_with_the_note_counts_and_one_that_comes_later_is_for_the_next() {
    use sweep_engine::params::{parse, LENGTH};
    let long = |e: &mut Engine| (0..).take_while(|_| run(e, 480)[0].iter().any(|x| x.abs() > 1e-4)).count();
    let two = parse(LENGTH, "2 beats").unwrap();
    let patch = Patch::init().with("start_level", 0.0).pick("length", "4 beats");
    let mut e = engine(&patch, SR);
    e.note_on(note(60), 1.0);
    e.set_value(LENGTH, two);
    assert!((98..=106).contains(&long(&mut e)), "at 120 without a host two beats are a second");
    let mut e = engine(&patch, SR);
    e.note_on(note(60), 1.0);
    run(&mut e, 480);
    e.set_value(LENGTH, two);
    assert!((195..=206).contains(&long(&mut e)));
}

#[test]
fn keys_sound_together_and_the_same_key_begins_again() {
    let patch = Patch::init().with("noise_level", 0.0).with("tone_level", 0.2).pick("tone_wave", "Sine").with("tone_voices", 1.0);
    let patch = patch.with("push", 0.0).with("tone_rise", 0.0).with("start_level", 0.0);
    let mut e = engine(&patch, SR);
    for key in [60, 64, 67, 72, 76] {
        e.note_on(note(key), 1.0);
        run(&mut e, 2400);
    }
    let sound = mid(&run(&mut e, 16_384));
    let power = spectrum(&sound, 16_384);
    let level = |key: f64| 10.0 * power[(hz(key) * 16_384.0 / SR) as usize - 2..][..6].iter().sum::<f64>().log10();
    assert!(level(60.0) < level(64.0) - 60.0, "the oldest of five is gone");
    assert!([64.0, 67.0, 72.0, 76.0].iter().all(|k| level(*k) > -40.0));
    e.express(Who::key(64), Expression::Volume(0.0));
    e.choke(Who::default());
    run(&mut e, ms(60.0));
    assert!(e.is_idle());
}

#[test]
fn silence_is_exactly_silent_at_every_rate_and_every_sound_stays_in_bounds() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        assert!(run(&mut engine(&Patch::init(), rate), 4000)[0].iter().all(|x| *x == 0.0));
        for p in sweep_engine::presets::factory() {
            let patch = p.patch.clone().pick("length", "4 beats");
            let sound = render(&patch, rate, &p.phrase.notes(), 150.0, 9.5);
            assert!(sound.iter().flatten().all(|x| x.is_finite() && x.abs() <= 0.8914 * 4.0), "{} at {rate}", p.patch.name);
            assert_eq!(peak(&sound[0][sound[0].len() - 480..]), 0.0, "{} at {rate} still sounds", p.patch.name);
        }
    }
}
