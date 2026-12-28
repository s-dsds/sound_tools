//! `hum` and `hum SONG`: the window program.
//!
//! The window and the app in it are hum-app's. What is added here has its turn once per frame: the [`Start`], for
//! which the window does not wait, the [`Door`] for assistants, and the [`Hands`] that play from MIDI devices and in
//! plugins' windows.

mod door;
mod hands;
mod owner;
mod start;

use crate::command::{Args, Command, Opt, Stop, Word};
use crate::pieces::{self, Scratch, PLUGINS};
use door::Door;
use hands::Hands;
use hum_app::{window, App};
use hum_ops::{mark_rescued, perform, Deed, Workspace};
use hum_song::FILE_NAME;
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
    app.workspace().places.rescue = rescued();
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
    let kept = close(app, sounds, ended.is_err());
    ended.map_err(|why| {
        let kept = kept.map_or(String::new(), |line| format!("\n{line}"));
        Stop::Failed(format!("{why}{}{kept}", if why.ends_with('.') { "" } else { "." }))
    })
}

/// The end of a session, with what there is to say if the window was lost.
fn close(mut app: App, sounds: Scratch, lost: bool) -> Option<String> {
    let kept = if lost { keep(&mut app) } else { Ok(None) };
    let made_here = app.workspace().places.cache.clone().filter(|folder| folder.exists());
    app.workspace().link().stop();
    // Closes the plugins' windows and the sound card, and takes the socket away; only then the sounds may go.
    drop(app);
    kept.unwrap_or_else(|why| {
        // They are all that is left of the song.
        sounds.leave();
        let left = made_here.map(|folder| format!(" The sounds of this session are still in \"{}\".", folder.display()));
        Some(why + &left.unwrap_or_default())
    })
}

/// The window was lost with changes that no file holds: they go into a song of their own, for the one that is open may
/// be meant to stay as it is. The next start opens it. An error if anything of it could not be kept there.
fn keep(app: &mut App) -> Result<Option<String>, String> {
    let ws = app.workspace();
    let mut take = Ok(());
    if ws.link().status().recording.is_some_and(|(_, frames)| frames > 0) {
        // What was recorded until now is a part of what was not saved. If it cannot be had, the rest still can.
        take = perform(ws, Deed::RecordStop, &mut |_| true).map(|_| ());
    }
    let lost_take = |why: String| format!("What was being recorded did not get into the song: {why}");
    if !ws.is_dirty() {
        return take.map(|()| None).map_err(lost_take);
    }
    let from = ws.path.clone();
    let folder = match rescue(ws) {
        Ok(folder) => folder,
        Err(why) => {
            // The disk may have no room, or the folder may not be ours. Where the sounds of the session are it may do.
            let here = ws.places.cache.clone().filter(|folder| folder.exists());
            let here = here.filter(|folder| perform(ws, Deed::SaveSong(Some(folder.join(FILE_NAME))), &mut |_| true).is_ok());
            let song = here.map_or(String::new(), |folder| format!(" It is as it was in \"{}\".", folder.join(FILE_NAME).display()));
            return Err(format!("The song had changes that were not saved, and they could not be kept as usual: {why}{song}"));
        }
    };
    let song = folder.join(FILE_NAME);
    let noted = mark_rescued(&folder, from.as_deref()).and_then(|()| app.comes_first(song));
    let mut line = format!("The song had changes that were not saved. It is kept as it was in \"{}\"", folder.display());
    line += &noted.map_or_else(|error| format!(", but the next start will not open it by itself: {error}."), |()| ", and opens next.".into());
    take.map_err(|why| format!("{line}\n{}", lost_take(why)))?;
    Ok(Some(line))
}

/// Saves the song in a folder of its own, which it returns.
fn rescue(ws: &mut Workspace) -> Result<PathBuf, String> {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
    let folder = rescued().ok_or("There is no home folder to keep it in.")?.join(seconds.to_string());
    std::fs::create_dir_all(&folder).map_err(|error| format!("Cannot make the folder \"{}\": {error}.", folder.display()))?;
    perform(ws, Deed::SaveSong(Some(folder.clone())), &mut |_| true)?;
    Ok(folder)
}

/// Where songs are kept of which something would be lost.
fn rescued() -> Option<PathBuf> {
    Some(data()?.join("rescued"))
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
    use hum_ops::pool::Places;

    /// A folder of its own for a test, that is also the home of what is the user's own.
    fn home(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("hum-close-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        home
    }

    /// An app with a song that has changes, and a sound in the folder of the session.
    fn session(home: &Path, title: &str) -> (App, Scratch, PathBuf) {
        let mut app = App::new(Box::new(Fake::new()), Settings::default(), home.join("settings"));
        let folder = home.join("session");
        std::fs::create_dir_all(&folder).unwrap();
        app.workspace().places = Places::new(folder.clone());
        std::fs::write(folder.join("take.wav"), "a take").unwrap();
        app.workspace().edit("Title", |song| Ok(song.title = title.into())).unwrap();
        (app, Scratch::new(Some(folder.clone())), folder)
    }

    /// All of it in one test, for the place is told by the environment, which all threads share.
    #[test]
    fn a_song_whose_window_is_lost_is_kept_and_opened_next_and_if_that_fails_its_sounds_stay() {
        let home = home("lost");
        std::env::set_var("XDG_DATA_HOME", &home);
        let (app, sounds, folder) = session(&home, "Left");
        assert_eq!(close(app, sounds, false), None);
        assert!(!folder.exists(), "who leaves as usual was asked");

        let (mut app, sounds, folder) = session(&home, "Half done");
        app.workspace().path = Some("/songs/half.hum".into());
        let told = close(app, sounds, true).unwrap();
        let rescued = std::fs::read_dir(home.join("hum/rescued")).unwrap().next().unwrap().unwrap().path();
        assert!(told.contains(rescued.to_str().unwrap()), "{told}");
        assert!(!folder.exists(), "the copy has all that it needs");
        let song = rescued.join(FILE_NAME);
        assert_eq!(hum_song::load(&song).unwrap().song.title, "Half done");
        let settings = Settings::load(&home.join("settings"));
        assert_eq!(settings.recent.first(), Some(&song), "the next start opens it");
        // And says what it is.
        let mut app = App::new(Box::new(Fake::new()), settings, home.join("settings"));
        app.act(hum_ui::Action::Do(Deed::OpenSong(song)));
        (0..5).for_each(|now| _ = app.tick(f64::from(now)));
        let line = app.message().unwrap();
        assert!(line.contains("rescued") && line.contains("/songs/half.hum"), "{line}");

        // A file where the folder would have to be.
        std::env::set_var("XDG_DATA_HOME", home.join("settings"));
        let (app, sounds, folder) = session(&home, "Lost");
        let told = close(app, sounds, true).unwrap();
        assert_eq!(std::fs::read_to_string(folder.join("take.wav")).ok().as_deref(), Some("a take"));
        assert_eq!(hum_song::load(&folder.join(FILE_NAME)).unwrap().song.title, "Lost", "there is still room beside it");
        assert!(told.contains(folder.to_str().unwrap()), "{told}");
        std::fs::remove_dir_all(home).unwrap();
    }
}
