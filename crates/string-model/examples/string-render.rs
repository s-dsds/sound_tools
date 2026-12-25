//! Writes what the strings do as WAV files, to look at and to listen to.
//!
//! `cargo run -p string-model --release --example string-render -- OUT_DIR [NAME_PART]`

use std::f64::consts::PI;
use string_model::analysis::*;
use string_model::*;

const RATE: f64 = 48_000.0;

/// An instrument, and what is done to it when.
struct Take {
    rig: Rig,
    body: Option<Body>,
    out: [Vec<f32>; 3],
}

impl Take {
    fn upright(kind: usize) -> Self {
        let specs: Vec<_> = (0..4).map(|s| StringSpec::for_upright(kind, s)).collect();
        Self { rig: Rig::new(&specs, &Support::UPRIGHT, RATE), body: Some(Body::upright(RATE)), out: Default::default() }
    }
    fn bass(kind: usize) -> Self {
        let specs: Vec<_> = (0..4).map(|s| StringSpec::for_bass(kind, s)).collect();
        let mut rig = Rig::new(&specs, &Support::SOLID_BASS, RATE);
        rig.set_pickup(&PickupSettings { coils: [Coil::at(0.155), Coil::NONE], resonance: 3000.0, peak: 1.2, ..Default::default() });
        Self { rig, body: None, out: Default::default() }
    }
    fn guitar(kind: usize) -> Self {
        let specs: Vec<_> = (0..6).map(|s| StringSpec::for_guitar(kind, s)).collect();
        Self { rig: Rig::new(&specs, &Support::SOLID_GUITAR, RATE), body: None, out: Default::default() }
    }
    fn run(&mut self, seconds: f64) {
        let n = (seconds * RATE) as usize;
        let (mut p, mut f) = (vec![0.0; n], vec![0.0; n]);
        self.rig.process(&mut p, &mut f);
        if let Some(b) = &mut self.body {
            let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
            b.process(&f, &mut l, &mut r, &mut p);
            self.out[0].extend(l);
            self.out[1].extend(r);
        } else {
            self.out[0].extend(&p);
            self.out[1].extend(&p);
        }
        self.out[2].extend(p);
    }
    fn s(&mut self, i: usize) -> &mut StringVoice {
        self.rig.string(i)
    }
}

/// 16 bit PCM.
fn write_wav(path: &std::path::Path, channels: &[&[f32]]) -> std::io::Result<()> {
    let n = channels.iter().map(|c| c.len()).min().unwrap_or(0);
    let bytes = (n * channels.len() * 2) as u32;
    let mut b: Vec<u8> = vec![];
    b.extend(b"RIFF");
    b.extend((36 + bytes).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend((channels.len() as u16).to_le_bytes());
    b.extend((RATE as u32).to_le_bytes());
    b.extend((RATE as u32 * channels.len() as u32 * 2).to_le_bytes());
    b.extend((channels.len() as u16 * 2).to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(bytes.to_le_bytes());
    for i in 0..n {
        for c in channels {
            b.extend(((c[i].clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes());
        }
    }
    std::fs::write(path, b)
}

const FINGER: Pluck = Pluck { place: 0.24, strength: 0.55, angle: 0.25, tip: Tip::SIDE, ring_on: 0.2 };
const BASS: Pluck = Pluck { place: 0.17, strength: 0.55, angle: 0.25, tip: Tip::FINGERTIP, ring_on: 0.2 };
const PICK: Pluck = Pluck { place: 0.13, strength: 0.55, angle: 0.35, tip: Tip::PICK, ring_on: 0.1 };

type Play = (&'static str, fn() -> Take);

fn open_5_12(mut t: Take, p: Pluck, strings: &[usize], stops: &[f64]) -> Take {
    for &s in strings {
        for &stop in stops {
            t.s(s).damp(None);
            t.s(s).stop(stop);
            t.s(s).pluck(&p);
            t.run(1.6);
            t.s(s).damp(Some(0.12));
            t.run(0.15);
        }
    }
    t
}
fn loudness(mut t: Take, p: Pluck, s: usize, stop: f64) -> Take {
    for i in 1..=6 {
        t.s(s).damp(None);
        t.s(s).stop(stop);
        t.s(s).pluck(&Pluck { strength: i as f64 / 6.0, ..p });
        t.run(1.2);
        t.s(s).damp(Some(0.1));
        t.run(0.12);
    }
    t
}

const PLAYS: &[Play] = &[
    ("upright-steel", || open_5_12(Take::upright(0), FINGER, &[0, 1, 2, 3], &[0.0, 5.0, 12.0])),
    ("upright-gut", || open_5_12(Take::upright(1), FINGER, &[0, 1, 2, 3], &[0.0, 5.0, 12.0])),
    ("upright-nylon", || open_5_12(Take::upright(2), FINGER, &[0, 2], &[0.0, 5.0, 12.0])),
    ("upright-one-note", || {
        let mut t = Take::upright(0);
        t.s(0).pluck(&FINGER);
        t.run(5.0);
        t
    }),
    ("upright-loudness", || loudness(Take::upright(0), FINGER, 1, 2.0)),
    ("upright-dig", || {
        let mut t = Take::upright(0);
        for (growl, angle, strength) in [(0.2, 0.3, 1.0), (0.5, 0.3, 1.0), (0.8, 0.3, 1.0), (0.6, 1.2, 0.9), (0.9, 1.4, 1.0)] {
            t.s(0).set(&StringSettings { growl, ..Default::default() });
            t.s(0).damp(None);
            t.s(0).stop(3.0);
            t.s(0).pluck(&Pluck { angle, strength, ..FINGER });
            t.run(1.4);
            t.s(0).damp(Some(0.1));
            t.run(0.12);
        }
        t
    }),
    ("upright-slide", || {
        let mut t = Take::upright(0);
        t.s(1).stop(2.0);
        t.s(1).pluck(&FINGER);
        t.run(0.3);
        t.s(1).slide(7.0, 0.18, 0.8);
        t.run(1.0);
        t.s(1).slide(-0.0, 0.5, 0.8);
        t.run(1.0);
        t.s(1).pluck(&FINGER);
        t.run(0.25);
        t.s(1).hammer(2.0, 0.6);
        t.run(0.5);
        t.s(1).pull(0.0, 0.6);
        t.run(1.0);
        for i in 0..400 {
            t.s(1).bend(0.35 * (2.0 * PI * 5.0 * i as f64 * 0.005).sin());
            t.run(0.005);
        }
        t
    }),
    ("upright-slap", || {
        let mut t = Take::upright(1);
        for i in 0..8 {
            t.s(0).damp(None);
            t.s(0).touch(0, Touch::NONE);
            t.s(0).stop(if i % 4 < 2 { 0.0 } else { 3.0 });
            t.s(0).pluck(&Pluck { angle: 1.3, strength: 0.95, place: 0.25, tip: Tip::FINGERTIP, ring_on: 0.0 });
            t.run(0.21);
            // The palm slaps the strings back.
            t.s(0).touch(0, Touch::fingers(0.33, 0.8));
            t.s(0).strike(&Strike { place: 0.3, strength: 0.8, hard: 0.5 });
            if let Some(b) = &mut t.body {
                b.knock(0.3, 0.3, 0.6);
            }
            t.run(0.21);
        }
        t
    }),
    ("upright-ghost-mute-harmonic", || {
        let mut t = Take::upright(0);
        for s in [0, 1, 2] {
            t.s(s).touch(0, Touch::fingers(0.6, 0.7));
            t.s(s).pluck(&Pluck { strength: 0.4, ..FINGER });
            t.run(0.4);
            t.s(s).touch(0, Touch::palm(0.6));
            t.s(s).pluck(&FINGER);
            t.run(0.8);
            t.s(s).touch(0, Touch::NONE);
            let node = t.s(s).node(2);
            t.s(s).touch(1, Touch::brush(node));
            t.s(s).pluck(&Pluck { place: 0.18, ..FINGER });
            t.run(0.15);
            t.s(s).touch(1, Touch::NONE);
            t.run(1.2);
            t.s(s).damp(Some(0.1));
            t.run(0.15);
            t.s(s).damp(None);
        }
        t
    }),
    ("upright-bow", || {
        let mut t = Take::upright(0);
        for (s, stop) in [(0, 0.0), (0, 5.0), (1, 0.0), (2, 2.0), (3, 0.0), (3, 7.0)] {
            t.s(s).stop(stop);
            t.s(s).damp(None);
            t.s(s).bow(Some(Bow { place: 0.11, speed: 0.25, press: 0.5, hiss: 0.3 }));
            t.run(1.3);
            t.s(s).bow(None);
            t.run(0.2);
            t.s(s).damp(Some(0.15));
            t.run(0.2);
        }
        t
    }),
    ("upright-knocks", || {
        let mut t = Take::upright(0);
        for i in 0..8 {
            if let Some(b) = &mut t.body {
                b.knock((i % 4) as f64 / 3.0, 0.7, if i < 4 { 0.1 } else { 0.9 });
            }
            t.run(0.5);
        }
        t
    }),
    ("bass-flat", || open_5_12(Take::bass(0), BASS, &[0, 1, 2, 3], &[0.0, 5.0, 12.0])),
    ("bass-nickel", || open_5_12(Take::bass(1), BASS, &[0, 1, 2, 3], &[0.0, 5.0, 12.0])),
    ("bass-loudness", || loudness(Take::bass(0), BASS, 0, 3.0)),
    ("bass-mute-ghost", || {
        let mut t = Take::bass(0);
        for w in [0.0, 0.15, 0.3, 0.5, 0.8] {
            for s in [0, 2] {
                t.s(s).touch(0, Touch::foam(w));
                t.s(s).stop(3.0);
                t.s(s).pluck(&Pluck { tip: Tip::THUMB, ..BASS });
                t.run(0.8);
            }
        }
        t.s(0).touch(0, Touch::NONE);
        t.s(0).touch(1, Touch::fingers(0.6, 0.6));
        t.s(0).pluck(&BASS);
        t.run(0.4);
        t
    }),
    ("bass-slap-fretless", || {
        let mut t = Take::bass(3);
        t.s(0).strike(&Strike { place: 0.26, strength: 0.8, hard: 0.9 });
        t.run(0.8);
        t.s(2).stop(2.0);
        t.s(2).pluck(&Pluck { angle: 1.4, strength: 0.9, place: 0.2, ..BASS });
        t.run(0.8);
        for s in 0..4 {
            t.s(s).set(&StringSettings { fretless: true, growl: 0.75, ..Default::default() });
        }
        for (s, stop) in [(1, 5.0), (2, 5.0), (3, 7.0)] {
            t.s(s).stop(stop);
            t.s(s).pluck(&Pluck { angle: 0.5, strength: 0.6, ..BASS });
            t.run(1.2);
        }
        t.s(3).slide(12.0, 0.25, 0.5);
        t.run(1.0);
        t
    }),
    ("guitar-nickel", || open_5_12(Take::guitar(0), PICK, &[0, 2, 3, 5], &[0.0, 5.0, 12.0])),
    ("guitar-flat", || open_5_12(Take::guitar(1), PICK, &[0, 2, 3, 5], &[0.0, 5.0, 12.0])),
    ("guitar-loudness", || loudness(Take::guitar(0), PICK, 1, 3.0)),
    ("guitar-chords", || {
        let mut t = Take::guitar(0);
        let shape = [3.0, 5.0, 5.0, 4.0, 3.0, 3.0];
        // Let ring, skanks, scratches, palm muted.
        for round in 0..4 {
            for hit in 0..if round == 0 { 1 } else { 4 } {
                for s in 0..6 {
                    let v = t.s(s);
                    v.damp(None);
                    v.stop(shape[s]);
                    v.touch(0, if round == 2 { Touch::fingers(0.42, 0.55) } else { Touch::NONE });
                    v.touch(1, if round == 3 { Touch::palm(0.5) } else { Touch::NONE });
                    v.pluck(&Pluck { strength: 0.5 - 0.03 * s as f64, place: 0.12 + 0.004 * s as f64, ..PICK });
                    t.run(if hit % 2 == 0 { 0.003 } else { 0.0015 });
                }
                if round == 1 {
                    t.run(0.07);
                    for s in 0..6 {
                        t.s(s).damp(Some(0.04));
                    }
                }
                t.run(if round == 0 { 2.5 } else { 0.25 });
            }
        }
        t
    }),
    ("guitar-hands", || {
        let mut t = Take::guitar(0);
        t.s(2).stop(5.0);
        t.s(2).pluck(&PICK);
        t.run(0.3);
        t.s(2).hammer(7.0, 0.7);
        t.run(0.3);
        t.s(2).pull(5.0, 0.7);
        t.run(0.5);
        t.s(2).slide(12.0, 0.15, 1.0);
        t.run(0.6);
        t.s(2).slide(3.0, 0.4, 1.0);
        t.run(0.8);
        t.s(3).stop(7.0);
        t.s(3).pluck(&PICK);
        for i in 0..200 {
            t.s(3).bend(2.0 * (i as f64 / 60.0).min(1.0));
            t.run(0.005);
        }
        let node = t.s(4).node(2);
        t.s(4).touch(0, Touch::brush(node));
        t.s(4).pluck(&PICK);
        t.run(0.08);
        t.s(4).touch(0, Touch::NONE);
        t.run(1.5);
        t
    }),
];

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().expect("where to write the files"));
    let only = args.next().unwrap_or_default();
    std::fs::create_dir_all(&dir)?;
    for (name, play) in PLAYS.iter().filter(|p| p.0.contains(&only)) {
        let t = play();
        println!(
            "{name:30} {:5.1} s, peak {:.2}, rms {:.1} dB, direct peak {:.2}",
            t.out[0].len() as f64 / RATE,
            peak(&t.out[0]).max(peak(&t.out[1])),
            to_db(rms(&t.out[0])),
            peak(&t.out[2])
        );
        write_wav(&dir.join(format!("{name}.wav")), &[&t.out[0], &t.out[1]])?;
        if t.body.is_some() {
            write_wav(&dir.join(format!("{name}-piezo.wav")), &[&t.out[2]])?;
        }
    }
    Ok(())
}
