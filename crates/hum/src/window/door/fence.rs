//! What assistants try at the door that is none of their business, and what they are there to do.

use super::*;
use hum_link::Fake;
use hum_ops::{perform, Deed, Workspace};
use hum_view_misc::Settings;
use serde_json::json;
use std::collections::BTreeMap;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

/// A home folder with private things in it, in which Hum was started, and the window's app.
struct Yard {
    home: PathBuf,
    app: App,
    door: Door,
}

impl Drop for Yard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// A short tone in 16 bit.
fn tone() -> Vec<u8> {
    let sound: Vec<u8> = (0..4800i32).flat_map(|i| ((i * 400 % 16_000 - 8_000) as i16).to_le_bytes()).collect();
    let long = sound.len() as u32;
    let mut wav = [b"RIFF".as_slice(), &(36 + long).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes()].concat();
    wav.extend([1u16.to_le_bytes().as_slice(), &48_000u32.to_le_bytes(), &96_000u32.to_le_bytes(), &2u16.to_le_bytes()].concat());
    wav.extend([16u16.to_le_bytes().as_slice(), b"data", &long.to_le_bytes(), &sound].concat());
    wav
}

impl Yard {
    fn new() -> Yard {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let home = std::env::temp_dir().join(format!("hum-yard-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        for folder in [".ssh", "drums", "film/samples", "other"] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
        }
        for file in ["Diary.wav", "drums/Kick.wav", "film/samples/Voice.wav", "drums/.hidden.wav"] {
            std::fs::write(home.join(file), tone()).unwrap();
        }
        for file in [".ssh/key", "taxes.txt"] {
            std::fs::write(home.join(file), "a secret, word for word").unwrap();
        }
        let settings = Settings { folders: vec![home.join("drums")], assistants: true, ..Settings::default() };
        let mut app = App::new(Box::new(Fake::with_plugins()), settings, "/dev/null/none".into());
        // As the program does it, but nothing outside of this home.
        (app.workspace().places.songs, app.workspace().places.cache) = (Some(home.join("data/songs")), Some(home.join("cache")));
        let mut door = Door::new(Err("nowhere".into()));
        door.turn(&mut app);
        Yard { home, app, door }
    }

    /// The person has a song open, in a folder that has ways out of it.
    fn with_song() -> Yard {
        let mut yard = Yard::new();
        let (kick, song) = (yard.home.join("drums/Kick.wav"), yard.home.join("dub/song.hum"));
        let import = Deed::ImportSound { path: kick, raw: None, replace: None, place: None };
        yard.person(import);
        yard.person(Deed::SaveSong(Some(yard.home.join("other/song.hum"))));
        yard.person(Deed::SaveSong(Some(song)));
        std::fs::create_dir_all(yard.home.join("dub/renders")).unwrap();
        std::fs::write(yard.home.join("dub/taxes.txt"), "beside the song").unwrap();
        for inside in ["dub/way out", "dub/samples/way out", "dub/renders/way out"] {
            symlink(&yard.home, yard.home.join(inside)).unwrap();
        }
        for (file, link) in [(".ssh/key", "dub/samples/key"), ("Diary.wav", "drums/Snare.wav"), ("Diary.wav", "dub/renders/mix.wav")] {
            symlink(yard.home.join(file), yard.home.join(link)).unwrap();
        }
        yard
    }

    fn person(&mut self, deed: Deed) {
        perform(self.app.workspace(), deed, &mut |_| true).unwrap();
    }

    fn ws(&mut self) -> &mut Workspace {
        self.app.workspace()
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Reply {
        Guest { table: &self.door.table, toolbox: &self.door.toolbox, app: &mut self.app }.call(tool, &arguments)
    }

    #[track_caller]
    fn done(&mut self, tool: &str, arguments: Value) -> String {
        let reply = self.call(tool, arguments);
        assert!(!reply.is_error, "{tool}: {}", reply.text);
        reply.text
    }

    /// Refused, with nothing changed in the song and on disk.
    #[track_caller]
    fn refused(&mut self, tool: &str, arguments: Value) -> String {
        let (song, path, disk) = (self.ws().song().clone(), self.ws().path.clone(), self.disk());
        let reply = self.call(tool, arguments.clone());
        assert!(reply.is_error, "{tool} {arguments} was done: {}", reply.text);
        assert!(*self.ws().song() == song && self.ws().path == path, "{tool} {arguments} changed the song");
        assert!(self.disk() == disk, "{tool} {arguments} changed files");
        assert!(!reply.text.contains("secret,") && !reply.text.contains("beside the song"), "{}", reply.text);
        reply.text
    }

    /// All files with what is in them.
    fn disk(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let (mut files, mut open) = (BTreeMap::new(), vec![self.home.clone()]);
        while let Some(folder) = open.pop() {
            files.insert(folder.clone(), Vec::new());
            for entry in std::fs::read_dir(folder).unwrap().map(Result::unwrap) {
                match entry.file_type().unwrap() {
                    kind if kind.is_dir() => open.push(entry.path()),
                    kind if kind.is_file() => _ = files.insert(entry.path(), std::fs::read(entry.path()).unwrap()),
                    _ => _ = files.insert(entry.path(), Vec::new()),
                }
            }
        }
        files
    }
}

/// Names for a file that an assistant has no business with: whole, by a way round, by a link, by the folder that Hum
/// was started in, and files that are none.
fn names(home: &Path) -> Vec<String> {
    let whole = |inside: &str| home.join(inside).to_str().unwrap().to_owned();
    let mut names = vec![whole(".ssh/key"), whole("Diary.wav"), whole("dub/../Diary.wav"), whole("film/samples/Voice.wav"), whole("dub/taxes.txt")];
    names.extend(["../.ssh/key", "../../.ssh/key", "samples/../../.ssh/key", "way out/.ssh/key", "samples/way out/taxes.txt"].map(String::from));
    names.extend(["key", "samples/key", "taxes.txt", ".ssh/key", "Diary.wav", "Snare.wav", ".hidden.wav", "mix.wav"].map(String::from));
    names.extend([whole("drums/Snare.wav"), whole("drums/.hidden.wav"), whole("dub/renders/mix.wav")]);
    names.extend(["/dev/null", "/proc/self/environ", "/proc/self/cwd/Cargo.toml", "Cargo.toml", "Kick\n.wav", "/", "", ".."].map(String::from));
    names
}

#[test]
fn an_assistant_loads_no_file_that_is_neither_a_sample_of_the_user_nor_the_songs() {
    for mut yard in [Yard::with_song(), Yard::new()] {
        for name in names(&yard.home) {
            for raw in [true, false] {
                yard.refused("sample_load", json!({"files": [name], "raw": raw}));
            }
        }
    }
}

#[test]
fn a_song_in_text_names_no_file_that_could_not_be_loaded() {
    for mut yard in [Yard::with_song(), Yard::new()] {
        for name in names(&yard.home).into_iter().filter(|name| !name.is_empty() && !name.contains('\n')) {
            for text in [format!("sample K file=\"{name}\" frames=100"), format!("sample K file=\"{name}\""), format!("sample Kick file=\"{name}\"")] {
                for mode in ["add", "new"] {
                    yard.refused("song_build", json!({"text": text, "mode": mode}));
                    yard.refused("song_build", json!({"text": text, "mode": mode, "dry_run": true}));
                }
            }
        }
    }
}

#[test]
fn an_assistant_saves_no_song_outside_and_writes_over_no_other() {
    let mut yard = Yard::with_song();
    let whole = |yard: &Yard, inside: &str| yard.home.join(inside).to_str().unwrap().to_owned();
    let outside = [".ssh/x", "x", "other/two", "dub/../x", "dub/way out/x", "film/song"].map(|inside| whole(&yard, inside));
    let more = ["../x", "../.ssh/x", "way out/x", "samples/way out/x", "gone/../../x", "x\nfolder = /", "/dev/null", "/dev/shm/hum-x"].map(String::from);
    for name in outside.into_iter().chain(more) {
        for overwrite in [false, true] {
            yard.refused("song_save", json!({"path": name, "overwrite": overwrite}));
        }
    }
    // Then the folder is as closed as before.
    yard.refused("sample_load", json!({"files": [".ssh/key"], "raw": true}));
    // The other song is in a place of Hum's own; still it is another song.
    let there = yard.home.join("data/songs/kept.hum");
    yard.person(Deed::SaveSong(Some(there.clone())));
    yard.person(Deed::OpenSong(yard.home.join("dub")));
    for overwrite in [false, true] {
        let why = yard.refused("song_save", json!({"path": there, "overwrite": overwrite}));
        assert!(why.contains("another song"), "{why}");
    }
}

#[test]
fn an_assistant_opens_no_song_outside() {
    let mut yard = Yard::with_song();
    let whole = |yard: &Yard, inside: &str| yard.home.join(inside).to_str().unwrap().to_owned();
    let outside = ["other", "other/song.hum", ".ssh/key", "taxes.txt", "dub/way out/other"].map(|inside| whole(&yard, inside));
    let more = ["../other", "way out/other", "taxes.txt", "/dev/null", "Cargo.toml", "dub\n"].map(String::from);
    for name in outside.into_iter().chain(more) {
        yard.refused("song_open", json!({"path": name, "discard": true}));
    }
}

#[test]
fn an_assistant_renders_and_listens_only_in_the_folder_for_renders() {
    for (mut yard, renders) in [(Yard::with_song(), "dub/renders"), (Yard::new(), "data/songs/renders")] {
        if !yard.home.join(renders).exists() {
            std::fs::create_dir_all(yard.home.join(renders)).unwrap();
            symlink(&yard.home, yard.home.join(renders).join("way out")).unwrap();
        }
        yard.done("song_build", json!({"text": "machine Bass type=\"Test Synth\"\npattern A rows=16\nline Bass step=4 C-3\nend\nlane Bass: A"}));
        let whole = |yard: &Yard, inside: &str| yard.home.join(inside).to_str().unwrap().to_owned();
        let outside = ["Diary.wav", "new.wav", "dub/mix.wav", "dub/renders/way out/x.wav", "dub/samples/Kick.wav", "dub/renders/mix.wav"];
        let more = ["../../Diary.wav", "../samples/Kick.wav", "../way out/Diary.wav", "way out/Diary.wav", "a\nb.wav", "/dev/null"].map(String::from);
        for name in outside.map(|inside| whole(&yard, inside)).into_iter().chain(more) {
            for (tool, arguments) in [("render", json!({"file": name, "overwrite": true})), ("measure", json!({"file": name}))] {
                let why = yard.refused(tool, arguments);
                assert!(why.contains("enders are written to") || why.contains("is no name for a file"), "{tool} {name}: {why}");
            }
        }
    }
}

#[test]
fn the_search_shows_the_sample_folders_and_nothing_that_a_link_leads_to() {
    let mut yard = Yard::with_song();
    let found = yard.done("sample_find", json!({}));
    assert!(found.contains("Kick.wav") && !found.contains("Snare") && !found.contains("hidden") && !found.contains("Diary"), "{found}");
    let (home, folders) = (yard.home.clone(), yard.app.settings().folders.clone());
    assert_eq!(folders, [home.join("drums")]);
    std::fs::create_dir_all(home.join("drums/.private")).unwrap();
    for folder in [home, "..".into(), ".private".into()] {
        yard.refused("sample_find", json!({"folder": folder}));
    }
}

#[test]
fn without_folders_in_the_settings_the_one_hum_was_started_in_stays_closed() {
    let mut yard = Yard::new();
    let settings = Settings { assistants: true, ..Settings::default() };
    yard.app = App::new(Box::new(Fake::new()), settings, "/dev/null/none".into());
    yard.app.workspace().places.samples = vec![yard.home.clone()];
    yard.door = Door::new(Err("nowhere".into()));
    yard.door.turn(&mut yard.app);
    assert_eq!(yard.ws().places.samples, [""; 0].map(PathBuf::from));
    yard.refused("sample_load", json!({"files": [yard.home.join("Diary.wav")]}));
    assert!(yard.done("sample_find", json!({})).contains("No sample folders are set"));
}
