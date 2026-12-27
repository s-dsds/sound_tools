//! `hum` and `hum SONG`: the window program.
//!
//! The window and the app in it are hum-app's. What is added here has its turn once per frame: the [`Start`], for
//! which the window does not wait, the [`Door`] for assistants, and the [`Hands`] that play from MIDI devices and in
//! plugins' windows.

mod door;
mod hands;
mod owner;
mod start;

use crate::command::{complain, Args, Command, Opt, Stop, Word};
use crate::pieces::{self, PLUGINS};
use door::Door;
use hands::Hands;
use hum_app::{window, App};
use hum_ops::{perform, Deed};
use hum_view_misc::Settings;
use owner::Owner;
use start::Start;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const COMMAND: Command = Command {
    name: "",
    about: "a modular tracker",
    more: "\
Without a song it opens the one that was open last. The sound card, the MIDI devices, the look and whether assistants
may work on the open song are chosen on the setup screen (F12 twice). docs/hum.md is the manual; F1 is the help.",
    words: &[Word { name: "SONG", needed: false, about: "the song to open: its folder, or its file" }],
    options: &[
        Opt::switch("--no-audio", "start without a sound card and without MIDI devices; nothing is heard then"),
        PLUGINS,
        Opt::value("--socket", "PATH", "where assistants find this Hum, if not in the usual place"),
    ],
    examples: &["hum", "hum songs/dub"],
    run,
};

fn run(args: &Args) -> Result<(), Stop> {
    let settings_file = Settings::path();
    let settings = Settings::load(&settings_file);
    let song = match args.word(0).map(Path::new) {
        Some(song) if song.exists() => Some(song.to_owned()),
        Some(song) => return Err(Stop::Usage(format!("there is no song \"{}\".", song.display()))),
        // One that was moved or deleted is no reason to look at an older one.
        None => settings.recent.first().filter(|song| song.exists()).cloned(),
    };
    let audio = !args.has("--no-audio");
    // Usually there; if not, that is said once it is needed.
    let socket = args.path("--socket").map_or_else(hum_mcp::default_socket, Ok);

    let engine = pieces::unready_engine(args, settings.sample_rate);
    let mut app = App::new(Box::new(engine), settings, settings_file);
    let sounds = pieces::settle_window(app.workspace(), data().map(|data| data.join("songs")));
    if !audio {
        app.set_without_audio();
    }
    app.add_pump(Box::new(Start::new(song, audio)));
    app.add_pump(Box::new(Hands::new(audio)));
    app.add_pump(Box::new(Door::new(socket)));

    let owner = Owner::default();
    let options = window::Options { opened: Some(owner.ear()), ..window::Options::default() };
    app.add_pump(Box::new(owner));

    let ended = window::run(&mut app, options);
    let kept = if ended.is_err() { keep(&mut app) } else { None };
    app.workspace().link().stop();
    // Closes the plugins' windows and the sound card, and takes the socket away; only then the sounds may go.
    drop(app);
    drop(sounds);
    ended.map_err(|why| {
        let kept = kept.map_or(String::new(), |line| format!("\n{line}"));
        Stop::Failed(format!("{why}{}{kept}", if why.ends_with('.') { "" } else { "." }))
    })
}

/// The window was lost with changes that no file holds: they go into a song of their own, for the one that is open may
/// be meant to stay as it is.
fn keep(app: &mut App) -> Option<String> {
    let ws = app.workspace();
    if !ws.is_dirty() {
        return None;
    }
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
    let folder = data()?.join("rescued").join(seconds.to_string());
    let saved = std::fs::create_dir_all(&folder).map_err(|error| error.to_string());
    let saved = saved.and_then(|()| perform(ws, Deed::SaveSong(Some(folder.clone())), &mut |_| true));
    Some(match saved {
        Ok(_) => format!("The song had changes that were not saved. It is kept as it was in \"{}\".", folder.display()),
        Err(why) => {
            complain("The song had changes that were not saved, and they could not be kept.");
            why
        }
    })
}

/// Hum's folder for what is the user's own.
fn data() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    let base = base.or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
    Some(base.join("hum"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_link::Fake;

    #[test]
    fn a_song_whose_window_is_lost_is_kept_beside_the_others() {
        let home = std::env::temp_dir().join(format!("hum-keep-{}", std::process::id()));
        std::env::set_var("XDG_DATA_HOME", &home);
        let mut app = App::new(Box::new(Fake::new()), Settings::default(), "/dev/null/none".into());
        assert_eq!(keep(&mut app), None, "nothing to keep");
        app.workspace().edit("Title", |song| Ok(song.title = "Half done".into())).unwrap();
        let told = keep(&mut app).unwrap();
        let folder = std::fs::read_dir(home.join("hum/rescued")).unwrap().next().unwrap().unwrap().path();
        assert!(told.contains(folder.to_str().unwrap()), "{told}");
        assert_eq!(hum_song::load(&folder.join(hum_song::FILE_NAME)).unwrap().song.title, "Half done");
        std::fs::remove_dir_all(home).unwrap();
    }
}
