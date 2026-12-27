//! Drives an app without a window through a small song, and writes what it draws as PNG files: every screen in both
//! themes, and what stands in their way at times.
//!
//! cargo run -p hum-app --example shots -- FOLDER [WIDTH HEIGHT]

use hum_app::App;
use hum_link::{Fake, Point};
use hum_screen::input::{Key, KeyEvent, Mods};
use hum_screen::Screen;
use hum_song::{Builder, Song, TrackSpec};
use hum_ui::Which;
use hum_view_misc::Settings;
use sample_kit::sample::SampleData;
use std::error::Error;
use std::f32::consts::TAU;
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::Arc;

/// Four bars: drums, a bass line, chords through an echo, and a voice as an audio clip.
fn song() -> Song {
    let mut b = Builder::new("Dub One", 140.0);
    let kick = b.synth("Kick", &["Punch", "Decay"]);
    let bass = b.synth("Bass", &["Cutoff", "Fold", "Resonance"]);
    let stab = b.synth("Stab", &["Cutoff", "Release"]);
    let echo = b.effect("Echo", &["Send", "Feedback", "Time"]);
    b.through(stab, echo);
    let [kicks, basses, stabs] = [kick, bass, stab].map(|machine| b.instrument(machine));
    let tracks = [
        TrackSpec::notes("Kick", kicks, 1),
        TrackSpec::notes("Bass", basses, 1).value(bass, 0),
        TrackSpec::notes("Stab", stabs, 3).value(echo, 1),
    ];
    let mut text = String::new();
    for bar in 0..4 {
        let (low, high) = if bar % 2 == 0 { ("F-2", "G#2") } else { ("D#2", "A#2") };
        for (line, cells) in [
            (0, format!("C-4 01 7F | {low} 02 7F  20~ | ...  ...  ...  40")),
            (4, "... | ... | F-4 03 50  G#4 03 48  C-5 03 48  70".to_owned()),
            (6, format!("... | {high} 02 60  80~")),
            (8, format!("C-4 01 7F | {low} 02 70  40 | ===  ===  ===")),
            (12, "... | === | F-4 03 58  G#4 03 50  C-5 03 50  90".to_owned()),
            (14, "C-4 01 50 | ...".to_owned()),
        ] {
            let _ = writeln!(text, "{:02X}: {cells}", bar * 16 + line);
        }
    }
    let verse = b.pattern("Verse", 64, &tracks, &text);
    let low = b.pattern("Low", 32, &[TrackSpec::notes("Bass", basses, 1)], "00: F-1 02 7F\n10: D#1 02 70\n1C: ===");
    let (one, two, three) = (b.lane("Verses"), b.lane("Bass"), b.lane("Voice"));
    for bar in 0..4 {
        b.clip(one, verse, f64::from(bar) * 16.0);
    }
    b.clip(two, low, 16.0);
    b.clip(two, low, 32.0);
    let voice = b.sample("Voice", "samples/voice.wav", 4 * 48_000);
    b.audio(three, voice, 8.0);
    b.build()
}

/// Something like four words, one after the other.
fn voice() -> SampleData {
    let wave = |shift: f32| {
        (0..4 * 48_000).map(move |i| {
            let t = i as f32 / 48_000.0;
            let word = (t.fract() * 1.3).min(1.0);
            let loud = (word * TAU / 2.0).sin().max(0.0).powf(0.7) * (0.5 + 0.12 * t);
            loud * ((t * 170.0 * TAU + shift).sin() * 0.6 + (t * 510.0 * TAU).sin() * 0.25 + (t * 37.0 * TAU).sin() * 0.15)
        })
    };
    SampleData::new(vec![wave(0.0).collect(), wave(0.8).collect()], 48_000.0)
}

fn engine(song: &Song) -> Fake {
    let mut fake = Fake::with_plugins();
    let voice = Arc::new(voice());
    fake.sounds.extend(song.samples.iter().map(|sample| (sample.id, Arc::clone(&voice))));
    for (nth, machine) in song.machines.iter().enumerate() {
        let level = [0.7, 0.5, 0.6, 0.3, 0.45][nth % 5];
        fake.levels.insert(Point::Machine { machine: machine.id, port: 0 }, (level, level * 0.9));
    }
    for (nth, cable) in song.cables.iter().enumerate() {
        fake.levels.insert(Point::Cable(cable.id), ([0.5, 0.6, 0.3, 0.4][nth % 4], 0.4));
    }
    fake.wave = (0..4096).map(|i| (i as f32 * 0.02).sin() * 0.5).map(|at| [at, at * 0.8]).collect();
    (fake.status.running, fake.status.load, fake.status.tempo) = (true, 0.14, 140.0);
    fake
}

struct Camera {
    app: App,
    size: (i32, i32),
    folder: PathBuf,
    now: f64,
}

impl Camera {
    fn press(&mut self, mods: Mods, key: Key) {
        let down = KeyEvent::press(key).with(mods);
        self.app.key(&down);
        self.app.key(&KeyEvent { down: false, ..down });
    }

    fn take(&mut self, name: &str) -> Result<(), Box<dyn Error>> {
        // Some frames, for what a screen reads or measures while it is there.
        let mut screen = Screen::new(self.size.0, self.size.1);
        for _ in 0..8 {
            self.now += 0.03;
            self.app.tick(self.now);
            self.app.draw(&mut screen);
        }
        let file = self.folder.join(format!("{name}.png"));
        screen.save_png(&file)?;
        println!("{}", file.display());
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let folder = std::path::absolute(args.next().ok_or("say into which folder the pictures go")?)?;
    let size = |arg: Option<String>, or: i32| arg.map_or(Ok(or), |arg| arg.parse());
    let size = (size(args.next(), 1600)?, size(args.next(), 1000)?);
    std::fs::create_dir_all(&folder)?;

    let song = song();
    for theme in ["slate", "amber"] {
        // Nothing of the user's: no settings of theirs, no folder but this one.
        let settings = Settings { theme: theme.into(), folders: vec![folder.clone()], ..Settings::default() };
        let app = App::new(Box::new(engine(&song)), settings, folder.join("settings"));
        let mut camera = Camera { app, size, folder: folder.clone(), now: 0.0 };
        camera.take(&format!("00-empty-{theme}"))?;
        camera.app.workspace().replace(song.clone(), None);
        camera.app.workspace().edit("Tempo", |_| Ok(()))?;
        let screens = [
            (Key::F2, "01-pattern"), (Key::F3, "02-samples"), (Key::F4, "03-machines"), (Key::F4, "04-instruments"),
            (Key::F11, "05-arrangement"), (Key::F11, "06-arrangement-turned"), (Key::F12, "07-song"), (Key::F12, "08-setup"),
            (Key::F9, "09-files"), (Key::F1, "10-help"), (Key::F1, "11-messages"),
        ];
        for (key, name) in screens {
            camera.press(Mods::NONE, key);
            camera.take(&format!("{name}-{theme}"))?;
        }
        if theme == "amber" {
            in_the_way(camera)?;
        }
    }
    Ok(())
}

/// Playing, the box about unsaved changes, windows that are too small, and a view that fails.
fn in_the_way(mut camera: Camera) -> Result<(), Box<dyn Error>> {
    let size = camera.size;
    camera.press(Mods::NONE, Key::F2);
    camera.press(Mods::NONE, Key::F5);
    if let Some(fake) = camera.app.workspace().link().as_any().downcast_mut::<Fake>() {
        fake.levels.insert(Point::Master, (0.6, 0.3));
        fake.status.beat = 5.25;
    }
    camera.take("20-playing")?;
    camera.press(Mods::NONE, Key::F8);
    camera.press(Mods::CTRL, Key::Char('q'));
    camera.take("21-unsaved")?;
    camera.size = (160, 80);
    camera.take("22-unsaved-tiny")?;
    camera.press(Mods::NONE, Key::Esc);
    camera.size = (640, 400);
    camera.take("23-smallest-window")?;
    camera.size = size;
    camera.app.put_view(Which::Pattern, || Box::new(Broken));
    camera.take("24-broken")
}

/// A view that cannot even draw.
struct Broken;

impl hum_ui::View for Broken {
    fn title(&self) -> &'static str {
        "Broken"
    }

    fn draw(&mut self, _: &mut hum_ui::Ctx, _: &mut Screen, _: hum_screen::Cells) {
        panic!("attempt to divide by zero");
    }

    fn key(&mut self, _: &mut hum_ui::Ctx, _: &KeyEvent) -> bool {
        false
    }

    fn help(&self) -> Vec<hum_ui::HelpLine> {
        Vec::new()
    }
}
