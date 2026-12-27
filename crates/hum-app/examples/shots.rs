//! Presses keys in an app that has no window, and writes what it draws as PNG files.
//!
//! cargo run -p hum-app --example shots -- FOLDER [WIDTH HEIGHT]

use hum_app::App;
use hum_link::{Fake, Point};
use hum_screen::input::{Key, KeyEvent, Mods};
use hum_screen::Screen;
use hum_song::{Pattern, PatternId};
use hum_ui::Which;
use std::path::PathBuf;
use std::sync::Arc;

struct Camera {
    app: App,
    screen: Screen,
    folder: PathBuf,
    now: f64,
    taken: u32,
}

impl Camera {
    fn press(&mut self, mods: Mods, key: Key) {
        let down = KeyEvent::press(key).with(mods);
        self.app.key(&down);
        self.app.key(&KeyEvent { down: false, ..down });
    }

    fn take(&mut self, name: &str) -> std::io::Result<()> {
        self.now += 0.1;
        self.app.tick(self.now);
        self.app.draw(&mut self.screen);
        self.taken += 1;
        let file = self.folder.join(format!("{:02}-{name}.png", self.taken));
        println!("{}", file.display());
        self.screen.save_png(file)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().ok_or("say into which folder the pictures go")?);
    let size = |arg: Option<String>, or: i32| arg.map_or(Ok(or), |arg| arg.parse());
    let screen = Screen::new(size(args.next(), 1600)?, size(args.next(), 1000)?);
    std::fs::create_dir_all(&folder)?;

    // No settings of the user's are read, and none are written: nothing here changes them.
    let app = App::new(Box::new(Fake::with_plugins()), Default::default(), folder.join("settings"));
    let mut camera = Camera { app, screen, folder, now: 0.0, taken: 0 };
    camera.take("start")?;
    camera.app.workspace().edit("Pattern", |song| {
        song.title = "Low Tide".into();
        let (name, tracks, curves) = ("Verse".into(), Vec::new(), Vec::new());
        song.patterns.push(Arc::new(Pattern { id: PatternId(1), name, rows: 64, lpb: 0, tracks, curves }));
        Ok(())
    })?;
    let screens = [
        (Key::F2, "pattern"), (Key::F3, "samples"), (Key::F4, "machines"), (Key::F4, "instruments"), (Key::F11, "arrangement"),
        (Key::F12, "song"), (Key::F12, "setup"), (Key::F9, "files"), (Key::F1, "help"), (Key::F1, "messages"),
    ];
    for (key, name) in screens {
        camera.press(Mods::NONE, key);
        camera.take(name)?;
    }
    camera.press(Mods::NONE, Key::F2);
    camera.press(Mods::NONE, Key::F5);
    if let Some(fake) = camera.app.workspace().link().as_any().downcast_mut::<Fake>() {
        fake.levels.insert(Point::Master, (0.6, 0.3));
        fake.status.beat = 37.25;
        fake.status.load = 0.14;
    }
    camera.take("playing")?;
    camera.press(Mods::NONE, Key::F8);
    camera.press(Mods::CTRL, Key::Char('q'));
    camera.take("unsaved")?;
    camera.screen = Screen::new(160, 80);
    camera.take("unsaved-tiny")?;
    camera.press(Mods::NONE, Key::Esc);
    camera.take("tiny")?;
    camera.screen = Screen::new(1600, 1000);
    camera.app.put_view(Which::Pattern, || Box::new(Broken));
    camera.take("broken")?;
    Ok(())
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
