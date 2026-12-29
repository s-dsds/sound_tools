//! What every sound must do, and what makes each kind of drum sound like one, measured.

use drum_synth::analysis::*;
use drum_synth::*;

const SR: f64 = 48_000.0;

fn at(velocity: f32) -> Hit {
    Hit { velocity, ..Hit::default() }
}

fn play(sound: &Sound, hit: Hit, seconds: f64) -> Vec<f32> {
    render(sound, hit, SR, seconds).0
}

fn sound(name: &str) -> Sound {
    factory_sounds().into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no factory sound {name}")).1
}

/// Share of the energy above `hz` in the first `seconds`.
fn share_above(x: &[f32], hz: f64, seconds: f64) -> f32 {
    let x = &x[..x.len().min((seconds * SR) as usize)];
    let energy = |y: &[f32]| y.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>();
    (energy(&band(x, SR, hz, f64::INFINITY)) / energy(x).max(1e-30)) as f32
}

/// Centroid of a 4096-frame window starting at `seconds`.
fn centroid_at(x: &[f32], seconds: f64) -> f64 {
    centroid(x, SR, (seconds * SR) as usize, 4096)
}

#[test]
fn every_factory_sound_peaks_between_minus_12_and_0_dbfs_at_full_velocity() {
    for (name, s) in factory_sounds() {
        let x = play(&s, Hit::default(), 12.0);
        assert!(x.iter().all(|v| v.is_finite()), "{name} is not finite");
        let p = to_db(peak(&x));
        // A brush drawn over the head is a soft sound whoever plays it.
        let least = if name == "Brush sweep" { -20.0 } else { -12.0 };
        assert!(p > least && p < 0.0, "{name} peaks at {p:.1} dBFS");
    }
}

#[test]
fn every_factory_sound_ends_on_its_own_quietly_and_without_dc() {
    for (name, s) in factory_sounds() {
        let x = play(&s, Hit::default(), 12.0);
        assert!(x.len() < (11.0 * SR) as usize, "{name} lasts {:.1} s", x.len() as f64 / SR);
        let tail = &x[x.len().saturating_sub(480)..];
        assert!(to_db(peak(tail)) < -60.0, "{name} ends at {:.1} dBFS", to_db(peak(tail)));
        let dc = mean(&x).abs() / peak(&x);
        assert!(dc < 0.01, "{name} has DC {dc:.4} of its peak");
    }
}

#[test]
fn a_choke_fades_every_factory_sound_out_cleanly_in_its_time() {
    for (name, s) in factory_sounds() {
        let free = play(&s, Hit::default(), 1.0);
        let mut voice = Voice::new(SR);
        voice.start(&s, Hit::default());
        let mut out = vec![0.0f32; 2400];
        let mut right = vec![0.0f32; 2400];
        voice.render(&mut out, &mut right);
        voice.choke(0.02);
        let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
        while voice.active() && out.len() < 48_000 {
            voice.render(&mut l, &mut r);
            out.extend_from_slice(&l);
        }
        let frames = out.len() - 2400;
        assert!(!voice.active() && frames <= 1600, "{name} still sounds {frames} frames after a 20 ms choke");
        // The choke only ever turns the hit down, and smoothly: 60 dB down by the end of the fade.
        for (i, (c, f)) in out.iter().zip(&free).enumerate().skip(2400) {
            assert!(c.abs() <= f.abs() + 1e-6, "{name} is louder choked at frame {i}");
        }
        if free.len() < 3360 {
            continue; // gone by itself in that time
        }
        let before = peak(&free[2400..3360]);
        let late = peak(&out[3360.min(out.len())..]);
        assert!(late <= before * 0.002 + 1e-6, "{name} is only {:.1} dB down after the fade", to_db(late / before));
    }
}

#[test]
fn spec_tables_have_unique_keys_sane_defaults_and_short_hints() {
    for model in Model::ALL {
        let specs = model.specs();
        assert!((8..=SOUND_PARAMS).contains(&specs.len()), "{model:?} has {} parameters", specs.len());
        assert_eq!(specs[0].key, "tune", "{model:?}");
        for (i, s) in specs.iter().enumerate() {
            assert!(specs[..i].iter().all(|o| o.key != s.key), "{model:?} repeats {}", s.key);
            assert!(!s.name.is_empty() && !s.key.is_empty());
            assert!(s.min < s.max && s.default >= s.min && s.default <= s.max, "{model:?} {}", s.key);
            assert!(!s.hint.is_empty() && s.hint.chars().count() <= 110, "{model:?} {}: {}", s.key, s.hint);
        }
    }
}

#[test]
fn the_factory_sounds_start_each_model_with_its_default_and_have_unique_names() {
    let sounds = factory_sounds();
    let mut models = vec![];
    for (i, (name, s)) in sounds.iter().enumerate() {
        assert!(sounds[..i].iter().all(|(n, _)| n != name), "{name} twice");
        assert_eq!(*s, s.sanitized(), "{name} has values out of range");
        if models.last() != Some(&s.model) {
            assert!(!models.contains(&s.model), "{:?} sounds are not together", s.model);
            assert_eq!(*s, Sound::new(s.model), "{name} is first of its model but not the default");
            models.push(s.model);
        }
    }
    assert_eq!(models, Model::ALL.to_vec());
}

/// Every kit of played drums, and the synthetic one, has the same drums on the same pads.
#[test]
fn every_kit_follows_the_general_midi_layout() {
    use Model::*;
    let names = factory_kit().map(|(n, _)| n);
    // The club kits have drums of their own: tests/club.rs.
    let (older, club) = kits().split_at(6);
    assert_eq!(older.last().unwrap().name, "Synthetic");
    assert_eq!(club.iter().map(|k| k.name).collect::<Vec<_>>(), ["Modern Bass", "Half-Time", "Hard Dance"]);
    for kit in older {
        let old = kit.name == "Synthetic";
        let want = if old {
            [Kick, Perc, Snare, Clap, Snare, Tom, Hat, Tom, Hat, Tom, Hat, Tom, Tom, Cymbal, Tom, Cymbal]
        } else {
            let (k, s, t, h, c) = (PlayedKick, PlayedSnare, PlayedTom, PlayedHat, PlayedCymbal);
            [k, Stick, s, Stick, s, t, h, t, h, t, h, t, t, c, t, c]
        };
        for (i, ((name, s), model)) in kit.sounds.iter().zip(want).enumerate() {
            // The second snare of the reggae kit is a timbale.
            let model = if kit.name == "One Drop" && i == 4 { PlayedTom } else { model };
            assert_eq!((*name, s.model), (names[i], model), "{}", kit.name);
            assert_eq!(*s, s.sanitized(), "{} {name} has values out of range", kit.name);
        }
        // Closed, pedal and open hat are the same pair of cymbals.
        let hats = [6, 8, 10].map(|k| kit.sounds[k].1);
        for key in if old { ["tune", "tone", "character"] } else { ["tune", "tone", "weight"] } {
            assert!(hats.iter().all(|h| h.get(key) == hats[0].get(key)), "{}: hats differ in {key}", kit.name);
        }
        assert!(!kit.about.is_empty() && kit.about.chars().count() <= 130, "{}", kit.name);
    }
    assert_eq!(kits()[0].sounds, factory_kit());
}

#[test]
fn the_models_know_their_family_and_have_their_own_names_and_keys() {
    for (i, m) in Model::ALL.iter().enumerate() {
        assert!(Model::ALL[..i].iter().all(|o| o.key() != m.key() && o.name() != m.name()), "{m:?}");
        assert_eq!(m.family() == Family::Synth, m.name().starts_with("Synth "), "{m:?}");
    }
    let both: Vec<Model> = Family::ALL.iter().flat_map(|f| Model::of(*f)).collect();
    assert_eq!(both.len(), Model::ALL.len());
}

#[test]
fn softer_hits_are_quieter_and_duller() {
    for (name, s) in factory_sounds() {
        // Soft snare hits are mostly wires, which is right and makes a whole ghost note bright;
        // the head under them must still be struck duller.
        let s = match s.model {
            Model::Snare => s.with("snares", 0.0),
            Model::PlayedSnare => s.with("wires", 0.0),
            _ => s,
        };
        let hits: Vec<Vec<f32>> = [0.3, 0.6, 1.0].iter().map(|&v| play(&s, at(v), 1.0)).collect();
        let loud: Vec<f32> = hits.iter().map(|x| loudness(x, SR)).collect();
        assert!(loud[0] < loud[1] - 3.0 && loud[1] < loud[2] - 2.0, "{name}: loudness {loud:?}");
        // Brightness of the attack: the share of the first 20 ms above the hard hit's centroid.
        // (Played: above 3 kHz, where the stick is; the heads themselves barely change. The wires of
        // a brush and a foot are as bright softly as hard.)
        if s.model.family() == Family::Played && s.get("with") > 0.0 {
            continue;
        }
        let split = match s.model {
            // Nearly all of a hat is over 3 kHz.
            Model::PlayedHat => 8000.0,
            m if m.family() == Family::Played => 3000.0,
            _ => centroid(&hits[2], SR, 0, 4096),
        };
        let bright: Vec<f32> = hits.iter().map(|x| share_above(x, split, 0.02)).collect();
        assert!(bright[0] < bright[2], "{name}: share above {split:.0} Hz {bright:?}");
    }
}

#[test]
fn without_vary_a_hit_repeats_exactly_and_with_it_hits_differ_by_a_little() {
    for model in Model::ALL {
        let s = Sound::new(model);
        let a = play(&s, Hit { seed: 1, ..Hit::default() }, 2.0);
        let b = play(&s, Hit { seed: 2, ..Hit::default() }, 2.0);
        assert!(a == b, "{model:?} differs without vary");
        if model.is_exact() {
            continue;
        }
        let c = play(&s, Hit { seed: 1, vary: 0.4, ..Hit::default() }, 2.0);
        let d = play(&s, Hit { seed: 2, vary: 0.4, ..Hit::default() }, 2.0);
        let e = play(&s, Hit { seed: 1, vary: 0.4, ..Hit::default() }, 2.0);
        assert!(c != d, "{model:?} does not vary");
        assert!(c == e, "{model:?}: the same seed gives a different hit");
        let gap = (loudness(&c, SR) - loudness(&d, SR)).abs();
        assert!(gap < 3.0, "{model:?} varies by {gap:.1} dB");
    }
}

#[test]
fn tune_moves_the_pitch_by_the_interval_asked() {
    for (name, low, high) in [("Synth tom", 60.0, 400.0), ("Synth snare", 120.0, 500.0), ("Synth conga", 150.0, 700.0), ("Synth cowbell", 300.0, 1200.0)] {
        let s = sound(name);
        let base = fundamental(&play(&s, Hit::default(), 0.5), SR, low, high).unwrap();
        for semitones in [-5.0, 7.0] {
            let up = fundamental(&play(&s.with("tune", semitones), Hit::default(), 0.5), SR, low, high * 2.0).unwrap();
            let want = base * 2f64.powf(f64::from(semitones) / 12.0);
            assert!((up / want - 1.0).abs() < 0.03, "{name} {semitones:+} st: {up:.1} Hz, want {want:.1}");
        }
        // The hit's own tune adds to the sound's.
        let up = fundamental(&play(&s, Hit { tune: 12.0, ..Hit::default() }, 0.5), SR, low, high * 2.0).unwrap();
        assert!((up / (2.0 * base) - 1.0).abs() < 0.03, "{name} an octave up: {up:.1} Hz from {base:.1}");
    }
}

#[test]
fn more_decay_rings_longer() {
    for model in Model::ALL {
        let Some(i) = model.index_of("decay") else { continue };
        let spec = model.specs()[i];
        let lengths: Vec<f64> = [0.1, 0.5, 0.9]
            .iter()
            .map(|&p| {
                let s = Sound::new(model).with("decay", spec.from_normalized(p));
                time_to_drop(&play(&s, Hit::default(), 12.0), SR, 40.0).unwrap_or(12.0)
            })
            .collect();
        assert!(lengths[0] < lengths[1] && lengths[1] < lengths[2], "{model:?}: {lengths:?}");
    }
}

#[test]
fn a_larger_decay_scale_rings_longer_for_every_model() {
    for model in Model::ALL {
        let (name, s) = factory_sounds().into_iter().find(|(_, s)| s.model == model).unwrap();
        assert_eq!(s.with_decay_scaled(1.0), s, "{name}");
        assert_eq!(s.with_decay_scaled(f32::NAN), s, "{name}");
        assert_eq!(s.with_decay_scaled(-1.0), s, "{name}");
        let lengths: Vec<f64> = [0.4, 1.0, 2.5]
            .iter()
            .map(|&scale| time_to_drop(&play(&s.with_decay_scaled(scale), Hit::default(), 20.0), SR, 40.0).unwrap_or(20.0))
            .collect();
        assert!(lengths[0] < lengths[1] && lengths[1] < lengths[2], "{name}: {lengths:?}");
        // Out of range is held at the range's ends.
        let huge = s.with_decay_scaled(1e6);
        for (i, spec) in s.model.specs().iter().enumerate() {
            assert!(huge.values[i] >= spec.min && huge.values[i] <= spec.max, "{name} {}", spec.key);
        }
    }
}

#[test]
fn the_kick_drops_in_pitch_onto_a_deep_note() {
    for name in ["Synth kick", "Punchy kick", "Long sub kick"] {
        let x = play(&sound(name), Hit::default(), 1.0);
        let note = fundamental(&x, SR, 30.0, 120.0).unwrap();
        assert!((40.0..70.0).contains(&note), "{name} settles at {note:.1} Hz");
        let early = pitch_at(&x, SR, note * 1.4, 0.006).unwrap_or(0.0);
        let late = pitch_at(&x, SR, note, 0.15).unwrap();
        assert!(early > late * 1.15, "{name} goes from {early:.1} to {late:.1} Hz");
        let above = share_above(&x, 250.0, 1.0);
        assert!(above < 0.15, "{name} has {above:.2} of its energy above 250 Hz");
    }
}

#[test]
fn the_snare_has_a_tonal_body_and_wires_that_outlast_the_crack() {
    for name in ["Synth snare", "Tight snare", "Deep snare"] {
        let x = play(&sound(name), Hit::default(), 2.0);
        let note = fundamental(&x, SR, 120.0, 400.0).unwrap();
        assert!((140.0..300.0).contains(&note), "{name} body at {note:.1} Hz");
        let wires = band(&x, SR, 3000.0, f64::INFINITY);
        let ring = time_to_drop(&wires, SR, 30.0).unwrap();
        assert!(ring > 0.08, "{name}: wires gone {:.0} ms after the hit", ring * 1e3);
        assert!(share_above(&x, 3000.0, 2.0) > 0.1, "{name} has too little wire");
    }
    // Ghost notes: soft hits are mostly wires.
    let s = sound("Synth snare");
    let ghost = share_above(&play(&s, at(0.25), 1.0), 1000.0, 1.0);
    let full = share_above(&play(&s, Hit::default(), 1.0), 1000.0, 1.0);
    assert!(ghost > 0.25, "a ghost note has {ghost:.2} above 1 kHz (full: {full:.2})");
}

#[test]
fn toms_ring_low_and_long_from_the_floor_up() {
    let kit = kits().iter().find(|k| k.name == "Synthetic").unwrap().sounds;
    let mut last = 0.0;
    for k in [5, 7, 9, 11, 12, 14] {
        let (name, s) = kit[k];
        let x = play(&s, Hit::default(), 4.0);
        let note = fundamental(&x, SR, 50.0, 400.0).unwrap();
        assert!((65.0..270.0).contains(&note) && note > last, "{name} at {note:.1} Hz");
        last = note;
        let ring = time_to_drop(&x, SR, 40.0).unwrap();
        assert!(ring > 0.4, "{name} rings {ring:.2} s");
    }
}

#[test]
fn the_closed_hat_is_much_shorter_than_the_open_hat_and_both_are_bright() {
    let closed = play(&sound("Synth closed hat"), Hit::default(), 4.0);
    let open = play(&sound("Synth open hat"), Hit::default(), 4.0);
    let (c, o) = (time_to_drop(&closed, SR, 40.0).unwrap(), time_to_drop(&open, SR, 40.0).unwrap());
    assert!(c < 0.12 && o > 0.5 && o > 5.0 * c, "closed {c:.2} s, open {o:.2} s");
    for (name, x) in [("closed", &closed), ("open", &open)] {
        let bright = share_above(x, 3000.0, 4.0);
        assert!(bright > 0.6, "{name} hat has {bright:.2} above 3 kHz");
    }
    let pedal = play(&sound("Synth pedal hat"), Hit::default(), 4.0);
    assert!(share_above(&pedal, 3000.0, 4.0) < share_above(&closed, 3000.0, 4.0), "the pedal hat is not duller");
}

#[test]
fn the_crash_blooms_then_darkens() {
    let x = play(&sound("Synth crash"), Hit::default(), 6.0);
    let (start, bloom, late) = (centroid_at(&x, 0.0), centroid_at(&x, 0.2), centroid_at(&x, 2.5));
    assert!(bloom > start * 1.3, "centroid {start:.0} Hz at the hit, {bloom:.0} Hz at 200 ms");
    assert!(late < bloom * 0.9, "centroid {bloom:.0} Hz at 200 ms, {late:.0} Hz at 2.5 s");
    let ring = time_to_drop(&x, SR, 40.0).unwrap();
    assert!(ring > 1.5, "the crash rings {ring:.2} s");
}

#[test]
fn a_clap_is_several_claps_then_a_room() {
    for name in ["Synth clap", "Room clap"] {
        let x = play(&sound(name), Hit::default(), 2.0);
        let claps = onsets(&x, SR, 6.0, 0.002);
        let early = claps.iter().filter(|&&t| t < 0.05).count();
        assert!(early >= 3, "{name}: claps at {claps:?}");
        let tail = time_to_drop(&x, SR, 40.0).unwrap();
        assert!((0.1..0.8).contains(&tail), "{name}: tail {tail:.2} s");
    }
}

#[test]
fn rendering_in_blocks_of_1_17_or_256_frames_gives_the_same_samples() {
    for (name, s) in factory_sounds() {
        let hit = Hit { velocity: 0.8, vary: 0.3, seed: 7, ..Hit::default() };
        let mut outputs = vec![];
        for block in [1, 17, 256] {
            let mut voice = Voice::new(SR);
            voice.start(&s, hit);
            let mut out = vec![];
            let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
            while out.len() < 48_000 {
                voice.render(&mut l, &mut r);
                out.extend(l.iter().zip(&r).flat_map(|(l, r)| [*l, *r]));
            }
            out.truncate(48_000);
            outputs.push(out);
        }
        assert!(outputs[0] == outputs[1] && outputs[1] == outputs[2], "{name} depends on the block size");
    }
}

#[test]
fn a_hit_sounds_the_same_at_44_1_and_96_khz() {
    let mut wrong = vec![];
    for (name, s) in factory_sounds() {
        // Hard things hitting hard things are over within a few frames: a coarser rate tells a
        // little less of them.
        let played = s.model.family() == Family::Played;
        // And two whole cymbals clapped together by the foot tell the least the same.
        let clap = s.model == Model::PlayedHat && s.get("with") > 0.0;
        let a = render(&s, Hit::default(), 44_100.0, 6.0).0;
        let b = render(&s, Hit::default(), 96_000.0, 6.0).0;
        // Noise feeding long-ringing modes makes the loudness of one hit wander by half a
        // decibel or so from seed to seed, so compare the mean of a few.
        let mean_loudness = |rate: f64| -> f32 {
            (1..=4).map(|seed| loudness(&render(&s, Hit { vary: 0.001, seed, ..Hit::default() }, rate, 6.0).0, rate)).sum::<f32>() / 4.0
        };
        let (la, lb) = (mean_loudness(44_100.0), mean_loudness(96_000.0));
        if (la - lb).abs() >= if clap { 3.0 } else if played { 1.6 } else { 1.0 } {
            wrong.push(format!("{name}: {la:.1} LUFS at 44.1 kHz, {lb:.1} at 96 kHz"));
        }
        let ta = time_to_drop(&a, 44_100.0, 40.0).unwrap_or(6.0);
        let tb = time_to_drop(&b, 96_000.0, 40.0).unwrap_or(6.0);
        // Within 10 %, or a frame of the 5 ms envelope for the shortest sounds.
        if (ta - tb).abs() > if clap { 0.2 } else { 0.1 } * tb + 0.005 {
            wrong.push(format!("{name}: rings {ta:.3} s at 44.1 kHz, {tb:.3} s at 96 kHz"));
        }
        // The noise in a hit is drawn sample by sample, so it differs between rates as it does
        // between seeds: compare a few hits' share of energy above a few frequencies in their
        // first 300 ms.
        let shares = |rate: f64| -> Vec<f32> {
            // Up to 16 kHz, which both rates carry in full.
            let hits: Vec<Vec<f32>> = (1..=4)
                .map(|seed| band(&render(&s, Hit { vary: 0.001, seed, ..Hit::default() }, rate, 0.3).0, rate, 0.0, 16_000.0))
                .collect();
            [500.0, 2000.0, 6000.0]
                .iter()
                .map(|&hz| {
                    hits.iter()
                        .map(|x| {
                            let energy = |y: &[f32]| y.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>();
                            (energy(&band(x, rate, hz, f64::INFINITY)) / energy(x).max(1e-30)) as f32
                        })
                        .sum::<f32>()
                        / 4.0
                })
                .collect()
        };
        let (sa, sb) = (shares(44_100.0), shares(96_000.0));
        if sa.iter().zip(&sb).any(|(a, b)| (a - b).abs() >= if clap { 0.25 } else if played { 0.11 } else { 0.07 }) {
            wrong.push(format!("{name}: shares above 0.5/2/6 kHz {sa:.3?} at 44.1 kHz, {sb:.3?} at 96 kHz"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_voice_is_small_and_a_zero_velocity_hit_is_silent() {
    let size = std::mem::size_of::<Voice>();
    assert!(size < 32 * 1024, "a voice takes {size} bytes");
    let mut voice = Voice::new(SR);
    voice.start(&Sound::new(Model::Snare), at(0.0));
    let (mut l, mut r) = ([1.0f32; 64], [1.0f32; 64]);
    voice.render(&mut l, &mut r);
    assert!(!voice.active() && l.iter().chain(&r).all(|&v| v == 0.0));
}

#[test]
fn random_settings_and_hits_stay_finite_and_below_full_scale() {
    let mut state = 0x2545_f491u32;
    let mut rand = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as f32 / u32::MAX as f32
    };
    for round in 0..120 {
        let model = Model::ALL[round % Model::ALL.len()];
        let mut s = Sound::new(model);
        for (i, spec) in model.specs().iter().enumerate() {
            s.values[i] = spec.from_normalized(rand());
        }
        let hit = Hit { velocity: rand(), tune: rand() * 48.0 - 24.0, vary: rand(), seed: round as u32 };
        let rate = [44_100.0, 48_000.0, 96_000.0][round % 3];
        let (x, _) = render(&s, hit, rate, 1.5);
        assert!(x.iter().all(|v| v.is_finite() && v.abs() < 1.0), "{model:?} {:?} {hit:?}", s.values);
    }
}
