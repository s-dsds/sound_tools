//! `hum shot`: what the window would show, as a picture, without a window.

use crate::command::{say, Args, Command, Opt, Stop, Word};
use crate::pieces::{self, PLUGINS, RATE};
use hum_app::App;
use hum_ops::{perform, Deed, RenderTo};
use hum_screen::input::{KeyEvent, Shortcut};
use hum_screen::{Screen, Theme};
use hum_ui::{Action, Which};
use hum_view_misc::Settings;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const COMMAND: Command = Command {
    name: "shot",
    about: "draws a screen of the program with a song in it as a picture, without a window",
    more: "\
The screen is shown first, then the keys are pressed. Keys are written like F2, Down, Ctrl+Z or Shift+Tab, with spaces
between them. The song on disk is never changed, whatever keys are pressed, and the look is Hum's own, not that of your
settings.",
    words: &[Word { name: "SONG", needed: true, about: "the song: its folder, or its file" }],
    options: &[
        Opt::value("-o", "FILE.png", "the picture to write").needed(),
        Opt::value("--view", "NAME", "pattern (the usual one), machines, instruments, samples, arrange, song, files, setup,\nhelp or messages"),
        Opt::value("--theme", "NAME", "amber (the usual one) or slate"),
        Opt::value("--size", "WIDTHxHEIGHT", "in pixels, 1600x1000 if not given"),
        Opt::value("--keys", "KEYS", "keys to press before the picture is taken"),
        PLUGINS,
    ],
    examples: &["hum shot songs/dub -o machines.png --view machines", "hum shot songs/dub -o row.png --keys \"F2 Down Down Tab\""],
    run,
};

const VIEWS: [(&str, Which); 10] = [
    ("pattern", Which::Pattern),
    ("machines", Which::Machines),
    ("instruments", Which::Instruments),
    ("samples", Which::Samples),
    ("arrange", Which::Arrange),
    ("song", Which::Song),
    ("files", Which::Files),
    ("setup", Which::Setup),
    ("help", Which::Help),
    ("messages", Which::Messages),
];
/// The smallest window of the program, and more than any screen has.
const SIZES: [std::ops::RangeInclusive<i32>; 2] = [640..=8192, 400..=8192];
/// Seconds between two frames, for the screens.
const FRAME: f64 = 0.03;
/// Frames in a row that look the same before the picture counts as finished, and frames at most.
const STILL: usize = 4;
const MOST: usize = 200;

fn run(args: &Args) -> Result<(), Stop> {
    let song = PathBuf::from(args.word(0).unwrap_or_default());
    let file = args.path("-o").unwrap_or_default();
    let view = match args.value("--view") {
        None => Which::Pattern,
        Some(name) => {
            let known = VIEWS.iter().find(|(known, _)| *known == name).map(|(_, which)| *which);
            known.ok_or_else(|| {
                let names = VIEWS.map(|(name, _)| name).join(", ");
                Stop::Usage(format!("there is no view \"{}\". They are: {names}.", name.to_string_lossy()))
            })?
        }
    };
    let theme = args.value("--theme").unwrap_or("amber".as_ref()).to_string_lossy().into_owned();
    if Theme::by_name(&theme).is_none() {
        return Err(Stop::Usage(format!("there is no theme \"{theme}\". They are: amber, slate.")));
    }
    let size = size(args)?;
    let keys = keys(args)?;

    let (engine, _) = pieces::engine(args, RATE)?;
    // The user's own settings name their folders and songs, which have no place in a picture.
    let settings = Settings { theme, ..Settings::default() };
    let mut app = App::new(Box::new(engine), settings, PathBuf::from("/dev/null/no-settings"));
    app.set_perform(Box::new(|ws, deed, progress| match writes(&deed) {
        true => Err("A picture changes no files.".to_owned()),
        false => perform(ws, deed, progress),
    }));
    let _sounds = pieces::settle_places(app.workspace(), Path::new("."))?;
    pieces::open(app.workspace(), &song)?;

    let mut camera = Camera { app, screen: Screen::new(size[0], size[1]), now: 0.0 };
    camera.app.act(Action::Show(view));
    camera.wait();
    for key in keys {
        camera.app.key(&key);
        camera.frame();
        camera.app.key(&KeyEvent { down: false, text: None, ..key });
        camera.frame();
    }
    camera.wait();
    std::fs::write(&file, camera.screen.to_png()).map_err(|error| format!("cannot write \"{}\": {error}.", file.display()))?;
    say(&format!("Wrote {} ({} by {} pixels).", file.display(), size[0], size[1]));
    Ok(())
}

/// Whether a deed would leave something behind on disk.
fn writes(deed: &Deed) -> bool {
    matches!(deed, Deed::SaveSong(_) | Deed::ExportSound { .. } | Deed::Render { to: RenderTo::File(_), .. })
}

struct Camera {
    app: App,
    screen: Screen,
    now: f64,
}

impl Camera {
    fn frame(&mut self) {
        self.now += FRAME;
        self.app.tick(self.now);
        self.app.draw(&mut self.screen);
    }

    /// Sounds are read and measured beside the screen, so it takes some frames until everything is there.
    fn wait(&mut self) {
        let mut still = 0;
        for _ in 0..MOST {
            let before = self.screen.pixels().to_vec();
            self.frame();
            still = if before == self.screen.pixels() { still + 1 } else { 0 };
            if still >= STILL {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn size(args: &Args) -> Result<[i32; 2], Stop> {
    let Some(given) = args.value("--size") else { return Ok([1600, 1000]) };
    let given = given.to_string_lossy();
    let numbers = given.split_once('x').and_then(|(width, height)| Some([width.parse().ok()?, height.parse().ok()?]));
    let fits = |size: &[i32; 2]| size.iter().zip(&SIZES).all(|(size, sizes)| sizes.contains(size));
    numbers.filter(fits).ok_or_else(|| {
        Stop::Usage(format!("--size must be like 1600x1000, from 640x400 to 8192x8192, not \"{given}\"."))
    })
}

fn keys(args: &Args) -> Result<Vec<KeyEvent>, Stop> {
    let given = args.value("--keys").unwrap_or_default().to_string_lossy();
    let key = |name: &str| {
        let key = name.parse::<Shortcut>().map(|key| key.event());
        key.map_err(|_| Stop::Usage(format!("\"{name}\" is no key. Write keys like F2, Down, A, Ctrl+Z, Shift+Tab, Space.")))
    };
    given.split_whitespace().map(key).collect()
}
