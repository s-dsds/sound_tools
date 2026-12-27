//! Pictures of the view in its main states, to look at: `cargo run --example shots -- FOLDER`.

use hum_screen::input::{Key, KeyEvent, Mods, MouseEvent, Physical};
use hum_song::{Builder, Loop, LoopMode, SampleId};
use hum_ui::Harness;
use hum_view_samples::SamplesView;
use sample_kit::SampleData;
use std::path::PathBuf;
use std::sync::Arc;

const RATE: f64 = 48_000.0;

struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1 << 23) as f32 - 1.0
    }
}

/// Two bars of a break at 172 beats a minute, with a ride and a little room on the sides.
fn drum_loop() -> SampleData {
    let sixteenth = 60.0 / 172.0 / 4.0 * RATE;
    let frames = (32.0 * sixteenth) as usize;
    let (mut left, mut right) = (vec![0.0f32; frames], vec![0.0f32; frames]);
    let mut noise = Noise(7);
    for (i, step) in "k.h.s.hsk.ks.hs.k.h.s.hskkh.s.hh".chars().chain("h.h.h.h.h.h.h.h.".chars().cycle()).enumerate().take(32) {
        let at = (i as f64 * sixteenth) as usize;
        for n in 0..(3.4 * sixteenth) as usize {
            let t = n as f64 / RATE;
            let (l, r) = match step {
                'k' => {
                    let v = (0.9 * (-t * 16.0).exp() * (std::f64::consts::TAU * (48.0 * t + 2.2 * (1.0 - (-t * 45.0).exp()))).sin()) as f32;
                    (v, v)
                }
                's' => {
                    let tone = 0.35 * (-t * 22.0).exp() * (std::f64::consts::TAU * 190.0 * t).sin();
                    let body = 0.55 * (-t * 17.0).exp();
                    (tone as f32 + body as f32 * noise.next(), tone as f32 + body as f32 * noise.next())
                }
                'h' => {
                    let v = 0.3 * (-t * 60.0).exp() as f32;
                    (v * noise.next(), 0.7 * v * noise.next())
                }
                _ => (0.0, 0.0),
            };
            if let (Some(a), Some(b)) = (left.get_mut(at + n), right.get_mut(at + n)) {
                *a = (*a + l).clamp(-1.0, 1.0);
                *b = (*b + r).clamp(-1.0, 1.0);
            }
        }
    }
    SampleData::new(vec![left, right], RATE)
}

fn tone(seconds: f64, hz: f64, fall: f64) -> SampleData {
    let wave = |i: usize| {
        let t = i as f64 / 44_100.0;
        let sum = (1..12).map(|k| (std::f64::consts::TAU * hz * k as f64 * t).sin() / k as f64).sum::<f64>();
        (0.45 * sum * (-t * fall).exp()) as f32
    };
    SampleData::new(vec![(0..(seconds * 44_100.0) as usize).map(wave).collect()], 44_100.0)
}

/// A long take: phrases with pauses.
fn take(seconds: f64) -> SampleData {
    let mut noise = Noise(3);
    let mut level = 0.0f64;
    let wave = (0..(seconds * 24_000.0) as usize).map(|i| {
        let t = i as f64 / 24_000.0;
        let phrase = ((t * 0.37).sin() * (t * 0.11 + 1.0).sin()).max(0.0) * (0.55 + 0.45 * (t * 9.0).sin().abs());
        level += (phrase - level) * 0.0005;
        (level * (0.7 * (t * 900.0).sin() + 0.3 * f64::from(noise.next()))) as f32
    });
    SampleData::new(vec![wave.collect()], 24_000.0)
}

fn harness(width: i32, height: i32) -> (Harness<SamplesView>, Vec<SampleId>) {
    let mut b = Builder::new("Shots", 172.0);
    b.effect("Dub echo", &[]);
    b.effect("Crusher", &[]);
    b.effect("Plate", &[]);
    let sounds = [
        ("Break", "break.wav", drum_loop()),
        ("Kick, long tail", "kick.wav", tone(0.42, 52.0, 9.0)),
        ("Deep bass", "deep-bass.wav", tone(1.9, 55.0, 0.6)),
        ("Stab", "stab.flac", tone(0.6, 220.0, 5.0)),
        ("Vocal take 3", "vocal-take-3.wav", take(214.0)),
        ("A text file", "notes.txt", tone(0.25, 900.0, 1.0)),
    ];
    let ids: Vec<SampleId> = sounds.iter().map(|(name, file, sound)| b.sample(name, file, sound.frames() as u64)).collect();
    let mut song = b.build();
    for (id, (.., sound)) in ids.iter().zip(&sounds) {
        let sample = song.sample_mut(*id).unwrap();
        (sample.rate, sample.channels) = (sound.sample_rate() as u32, sound.channels().len() as u8);
    }
    song.sample_mut(ids[2]).unwrap().looping = Some(Loop { start: 20_000, end: 70_000, mode: LoopMode::PingPong });
    let mut h = Harness::sized(SamplesView::new(), width, height).with_song(song);
    for (id, (.., sound)) in ids.iter().zip(sounds) {
        h.fake().sounds.insert(*id, Arc::new(sound));
    }
    h.draw();
    (h, ids)
}

/// Lets work beside the screen come to its end.
fn wait(h: &mut Harness<SamplesView>) {
    for _ in 0..200 {
        h.draw();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn main() -> std::io::Result<()> {
    let folder = PathBuf::from(std::env::args().nth(1).unwrap_or("shots".into()));
    let save = |h: &mut Harness<SamplesView>, name: &str| h.save_png(folder.join(format!("{name}.png")));

    let (mut h, ids) = harness(1600, 1000);
    save(&mut h, "1-whole")?;
    h.press_with(Mods::CTRL, Key::Char('h'));
    h.press(Key::Right);
    save(&mut h, "2-slicing")?;
    h.press(Key::Enter);
    h.press(Key::PageDown);
    h.press(Key::PageDown);
    h.press_with(Mods::CTRL, Key::Char('e'));
    h.press_with(Mods::ALT, Key::Char('u'));
    h.press_with(Mods::SHIFT, Key::Space);
    h.now = 0.05;
    save(&mut h, "3-slices")?;
    h.press_with(Mods::CTRL, Key::Up);
    save(&mut h, "4-zoomed")?;
    h.press(Key::Home);
    h.press_with(Mods::CTRL, Key::Char('d'));
    (0..40).for_each(|_| _ = h.press(Key::Right));
    h.press_with(Mods::ALT, Key::Up);
    (0..5).for_each(|_| _ = h.press_with(Mods::SHIFT, Key::Right));
    save(&mut h, "5-single-samples")?;
    h.press_with(Mods::CTRL, Key::Down);
    h.press(Key::Esc);
    save(&mut h, "6-menu")?;
    h.press(Key::End);
    h.press(Key::Up);
    h.press(Key::Up);
    h.press(Key::Enter);
    save(&mut h, "7-menu-group")?;
    h.press(Key::Esc);
    h.press(Key::Esc);
    h.press_with(Mods::ALT, Key::Char('m'));
    save(&mut h, "8-amplify")?;
    h.press(Key::Esc);
    h.press_with(Mods::CTRL, Key::Char('p'));
    save(&mut h, "9-through")?;
    h.press(Key::Esc);

    h.session.sample = Some(ids[2]);
    save(&mut h, "10-loop")?;
    h.session.sample = Some(ids[4]);
    h.key(KeyEvent::press(Key::Tab));
    wait(&mut h);
    save(&mut h, "11-long-take")?;

    // The amplifier's work: the kick at 900 percent.
    let kick = h.fake().sounds[&ids[1]].clone();
    let loud = kick.channels().iter().map(|c| c.iter().map(|v| (v * 9.0).clamp(-1.0, 1.0)).collect()).collect();
    h.fake().sounds.insert(ids[1], Arc::new(SampleData::new(loud, kick.sample_rate())));
    h.session.sample = Some(ids[1]);
    save(&mut h, "12-driven-kick")?;

    let (mut h, _) = harness(1280, 720);
    h.press_with(Mods::CTRL, Key::Char('h'));
    h.press(Key::Enter);
    let area = h.area();
    let (x, y) = h.middle_of(area.cols / 2, 20);
    h.mouse(MouseEvent::down(x, y));
    h.mouse(MouseEvent::moved(x + 200, y));
    h.mouse(MouseEvent::up(x + 200, y));
    h.tap(Physical::KeyZ);
    save(&mut h, "13-small")?;
    let mut h = Harness::new(SamplesView::new());
    save(&mut h, "14-empty")
}
