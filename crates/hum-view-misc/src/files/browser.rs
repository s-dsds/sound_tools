//! Choosing a file or a folder: the state, and what the commands do. The files screen and the setup screen both
//! have one of these.

use super::commands::{Do, TABLE};
use super::folder::{self, plainly, Folder, SONGS, SOUNDS};
use super::preview::{self, Preview};
use super::raw::{Part, RawForm};
use crate::commands::{Popup, State as Stand};
use hum_screen::widgets::{List, ListItem, Prompt, TextField, TextPrompt};
use hum_screen::Rect;
use hum_ui::Ctx;
use sample_kit::raw::RawFormat;
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};

/// Folders and songs of old that are offered as places.
const PLACES: usize = 8;

/// What a visit is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// A song file.
    Open,
    /// A name to write to, with this ending. `own` may be written over without asking.
    Save { ending: &'static str, own: Option<PathBuf> },
    /// A sound file.
    Import,
    Folder,
}

/// How a visit ends.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Chosen(PathBuf, Option<RawFormat>),
    Back,
}

/// The parts of the screen, in the order of Tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Field,
    Files,
    Places,
    Raw,
}

/// A row of the file list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// The folder that is shown, when a folder is to be chosen.
    Here,
    Up,
    /// An entry of the folder.
    Entry(usize),
}

pub struct Place {
    pub name: String,
    pub path: PathBuf,
}

pub enum Asking {
    WriteOver(PathBuf, Prompt),
    NewFolder(TextPrompt),
}

pub struct Browser {
    pub purpose: Purpose,
    pub title: String,
    pub folder: Folder,
    pub list: List,
    pub rows: Vec<Row>,
    /// The entry to be on once the folder has been read.
    arrive_at: Option<OsString>,
    pub all: bool,
    pub hidden: bool,
    pub raw_on: bool,
    pub raw: RawForm,
    pub hear_each: bool,
    /// When the sound began that one hears.
    pub heard: Option<f64>,
    pub places: Vec<Place>,
    pub place_list: List,
    /// The folder of the open song.
    song_folder: Option<PathBuf>,
    pub used_folders: Vec<PathBuf>,
    pub used_songs: Vec<PathBuf>,
    pub field: TextField,
    /// What the field says until something else is typed.
    name: String,
    pub zone: Zone,
    pub preview: Preview,
    pub popup: Option<Popup<Do>>,
    pub asking: Option<Asking>,
    pub clipboard: String,
    /// The pixel where a menu opened by a key stands.
    pub corner: (i32, i32),
    /// Where the waveform and the list of places were drawn, and how high a row was.
    pub wave_place: Rect,
    pub places_place: Rect,
    pub row_height: i32,
    details: i32,
}

impl Browser {
    pub fn new() -> Self {
        Self {
            purpose: Purpose::Open,
            title: String::new(),
            folder: Folder::closed(PathBuf::new()),
            list: List::new(Vec::<ListItem>::new()),
            rows: Vec::new(),
            arrive_at: None,
            all: false,
            hidden: false,
            raw_on: false,
            raw: RawForm::new(),
            hear_each: false,
            heard: None,
            places: Vec::new(),
            place_list: List::new(Vec::<ListItem>::new()),
            song_folder: None,
            used_folders: Vec::new(),
            used_songs: Vec::new(),
            field: TextField::default(),
            name: String::new(),
            zone: Zone::Files,
            preview: Preview::default(),
            popup: None,
            asking: None,
            clipboard: String::new(),
            corner: (0, 0),
            wave_place: Rect::default(),
            places_place: Rect::default(),
            row_height: 16,
            details: 2,
        }
    }

    /// Begins a visit. `start` is a folder, or a file to be on; none stays where the last visit ended.
    pub fn visit(&mut self, purpose: Purpose, title: &str, start: Option<&Path>, name: &str, song_folder: Option<PathBuf>) {
        self.zone = if matches!(purpose, Purpose::Save { .. }) { Zone::Field } else { Zone::Files };
        (self.purpose, self.title, self.name, self.song_folder) = (purpose, title.into(), name.into(), song_folder);
        (self.all, self.raw_on, self.popup, self.asking, self.heard) = (false, false, None, None, None);
        self.reset_field();
        self.find_places();
        let last = Some(self.folder.path.clone()).filter(|path| !path.as_os_str().is_empty());
        let start = start.map(Path::to_owned).or(last).or(self.song_folder.clone()).or_else(home).unwrap_or_else(|| "/".into());
        let start = std::path::absolute(&start).unwrap_or(start);
        match start.is_file() {
            true => self.go_beside(&start),
            false => {
                // A folder that is gone meanwhile: the nearest one above it that is still there.
                let there = start.ancestors().find(|path| path.is_dir()).unwrap_or(Path::new("/")).to_owned();
                self.go(&there, None);
            }
        }
    }

    /// Shows a folder and goes on this entry of it.
    pub fn go(&mut self, folder: &Path, on: Option<&OsStr>) {
        self.folder = Folder::open(folder);
        self.arrive_at = on.map(OsStr::to_owned);
        self.rows.clear();
        self.list.set_items(Vec::<ListItem>::new());
        self.mark_place();
    }

    /// Marks the place that one is in: the folder that is shown, or the nearest one above it.
    fn mark_place(&mut self) {
        let above = self.places.iter().enumerate().filter(|(_, place)| self.folder.path.starts_with(&place.path));
        if let Some((at, _)) = above.max_by_key(|(_, place)| place.path.components().count()) {
            self.place_list.select(at);
        }
    }

    fn go_beside(&mut self, file: &Path) {
        if let Some(folder) = file.parent() {
            self.go(&folder.to_owned(), file.file_name());
        }
    }

    fn up(&mut self) {
        let from = self.folder.path.clone();
        if let Some(above) = from.parent() {
            self.go(above, from.file_name());
        }
    }

    pub fn reset_field(&mut self) {
        self.field = TextField::new(&self.name);
        self.field.select_all();
    }

    fn find_places(&mut self) {
        let named = |name: &str, path: PathBuf| Place { name: name.into(), path };
        self.places = home().map(|path| named("Home", path)).into_iter().collect();
        self.places.extend(self.song_folder.clone().map(|path| named("The song's folder", path)));
        self.places.push(named("Everything", "/".into()));
        let old = |paths: &[PathBuf], places: &[Place]| -> Vec<Place> {
            let new = paths.iter().filter(|path| places.iter().all(|place| place.path != **path)).take(PLACES);
            new.map(|path| Place { name: name_of(path), path: path.clone() }).collect()
        };
        let folders = old(&self.used_folders, &self.places);
        self.places.extend(folders);
        if self.purpose == Purpose::Open {
            let songs = old(&self.used_songs, &self.places);
            self.places.extend(songs);
        }
        let number = |at: usize| if at < 9 { (at + 1).to_string() } else { String::new() };
        let items = self.places.iter().enumerate().map(|(at, place)| ListItem::new(place.name.clone(), number(at)));
        self.place_list.set_items(items.collect::<Vec<_>>());
    }

    pub fn go_to_place(&mut self, at: usize) -> Option<Outcome> {
        let path = self.places.get(at)?.path.clone();
        if path.is_file() {
            return self.take(&path);
        }
        self.go(&path, None);
        self.zone = Zone::Files;
        None
    }

    /// The endings that are shown now; none for every file.
    fn endings(&self) -> Option<&'static [&'static str]> {
        match self.purpose {
            _ if self.all || self.raw_on => None,
            Purpose::Open => Some(SONGS),
            Purpose::Save { ending, .. } if SONGS.contains(&ending) => Some(SONGS),
            Purpose::Save { .. } | Purpose::Import => Some(SOUNDS),
            Purpose::Folder => Some(&[]),
        }
    }

    /// Fills the list with what is to be shown, and stays on the entry one is on.
    fn fill(&mut self) {
        let on = self.arrive_at.take().or_else(|| self.entry().map(|entry| entry.name.clone()));
        let endings = self.endings();
        let entries = self.folder.entries();
        let mut rows = Vec::with_capacity(entries.len() + 2);
        rows.extend((self.purpose == Purpose::Folder).then_some(Row::Here));
        rows.extend(self.folder.path.parent().is_some().then_some(Row::Up));
        let fixed = rows.len();
        rows.extend(entries.iter().enumerate().filter_map(|(at, entry)| {
            let shown = (self.hidden || !entry.is_hidden()) && (entry.folder || endings.is_none_or(|endings| entry.ends_in(endings)));
            shown.then_some(Row::Entry(at))
        }));
        let item = |row: &Row| match row {
            Row::Here => ListItem::new("./", "this folder"),
            Row::Up => ListItem::new("../", "up"),
            Row::Entry(at) => ListItem::new(entries[*at].shown.clone(), match self.details {
                0 => String::new(),
                1 => entries[*at].brief(),
                _ => entries[*at].detail.clone(),
            }),
        };
        let items: Vec<ListItem> = rows.iter().map(item).collect();
        let place = rows.iter().position(|row| matches!(row, Row::Entry(at) if Some(&entries[*at].name) == on.as_ref()));
        let first = if rows.len() > fixed { fixed } else { 0 };
        self.rows = rows;
        self.list.set_items(items);
        self.list.select(place.unwrap_or(first));
    }

    /// Behind the names: 2 for size and date, 1 for the size, 0 for nothing. In a narrow list the names have the room.
    pub fn show_details(&mut self, details: i32) {
        if std::mem::replace(&mut self.details, details) != details {
            self.fill();
        }
    }

    pub fn row(&self) -> Option<Row> {
        self.list.selected().and_then(|at| self.rows.get(at)).copied()
    }

    pub fn entry(&self) -> Option<&folder::Entry> {
        match self.row()? {
            Row::Entry(at) => self.folder.entries().get(at),
            _ => None,
        }
    }

    pub fn entry_path(&self) -> Option<PathBuf> {
        self.entry().map(|entry| self.folder.path.join(&entry.name))
    }

    /// Takes in what the threads have done. Before every drawing and every key.
    pub fn tick(&mut self, ctx: &mut Ctx) {
        if self.folder.poll() {
            self.fill();
        }
        let file = self.entry().filter(|entry| !entry.folder).is_some() && self.purpose == Purpose::Import;
        let wanted = self.entry_path().filter(|_| file).map(|path| (path, self.raw_on.then_some(self.raw.format)));
        if self.preview.want(wanted, ctx.now) {
            self.quiet(ctx);
        }
        if self.preview.poll(ctx.now) && self.hear_each {
            self.hear(ctx);
        }
        if self.played(ctx.now).is_some_and(|share| share >= 1.0) {
            self.heard = None;
        }
    }

    /// Something moves or is still to come.
    pub fn is_busy(&self) -> bool {
        self.folder.is_reading() || self.preview.is_working() || self.heard.is_some()
    }

    /// How much of the sound was heard, 0 to 1, while it plays.
    pub fn played(&self, now: f64) -> Option<f64> {
        let seconds = self.preview.sound()?.data.duration();
        Some(((now - self.heard?) / seconds.max(1e-3)).clamp(0.0, 1.0))
    }

    fn hear(&mut self, ctx: &mut Ctx) {
        match &self.preview.state {
            preview::State::Ready(sound) => {
                let data = sound.data.clone();
                let frames = 0..data.frames();
                ctx.link().audition(data, frames, false);
                self.heard = Some(ctx.now);
            }
            preview::State::Working => ctx.say("Still reading it"),
            preview::State::Failed(why) => ctx.say(why.clone()),
            preview::State::Nothing => ctx.say("There is nothing to hear here"),
        }
    }

    /// Ends the sound that plays.
    pub fn quiet(&mut self, ctx: &mut Ctx) {
        if self.heard.take().is_some() {
            ctx.link().audition_stop();
        }
    }

    /// How a command stands in the menu now.
    pub fn stand(&self, what: Do) -> Stand {
        let import = self.purpose == Purpose::Import;
        let tick = |on: bool| if on { Stand::On } else { Stand::Plain };
        match what {
            Do::TakeFolder if self.purpose != Purpose::Folder => Stand::Hidden,
            Do::Hear | Do::HearEach | Do::Raw if !import => Stand::Hidden,
            Do::Bits | Do::Sign | Do::Channels | Do::Order if !import => Stand::Hidden,
            Do::Bits | Do::Sign | Do::Channels | Do::Order if !self.raw_on => Stand::Off,
            Do::Choose if self.row().is_none() => Stand::Off,
            Do::Up if self.folder.path.parent().is_none() => Stand::Off,
            Do::Hear if self.preview.sound().is_none() => Stand::Off,
            Do::All => tick(self.all || self.raw_on),
            Do::Hidden => tick(self.hidden),
            Do::HearEach => tick(self.hear_each),
            Do::Raw => tick(self.raw_on),
            _ => Stand::Plain,
        }
    }

    pub fn open_menu(&mut self, at: (i32, i32)) {
        self.popup = Some(Popup::open(TABLE, at, |what| self.stand(what)));
    }

    pub fn run(&mut self, ctx: &mut Ctx, what: Do) -> Option<Outcome> {
        match what {
            _ if self.stand(what) == Stand::Hidden => {}
            Do::Choose => return self.choose(ctx),
            Do::TakeFolder => return self.take(&self.folder.path.clone()),
            Do::Up => self.up(),
            Do::Type => {
                // What stands there gives way to what is typed now.
                self.zone = Zone::Field;
                self.field.select_all();
            }
            Do::MakeFolder => {
                let where_to = format!("Its name, in {}", self.folder.path.display());
                self.asking = Some(Asking::NewFolder(TextPrompt::new("New folder", &where_to, "")));
            }
            Do::Again => {
                let on = self.entry().map(|entry| entry.name.clone());
                self.go(&self.folder.path.clone(), on.as_deref());
            }
            Do::All => {
                self.all = !self.all;
                self.fill();
            }
            Do::Hidden => {
                self.hidden = !self.hidden;
                self.fill();
            }
            Do::Hear if self.heard.is_some() => self.quiet(ctx),
            Do::Hear => self.hear(ctx),
            Do::HearEach => {
                self.hear_each = !self.hear_each;
                if !self.hear_each {
                    self.quiet(ctx);
                } else if self.preview.sound().is_some() {
                    self.hear(ctx);
                }
            }
            Do::Raw => {
                self.raw_on = !self.raw_on;
                if self.zone == Zone::Raw {
                    self.zone = Zone::Files;
                }
                self.fill();
            }
            Do::Bits | Do::Sign | Do::Channels | Do::Order => {
                self.raw_on = true;
                self.raw.next(match what {
                    Do::Bits => Part::Bits,
                    Do::Sign => Part::Sign,
                    Do::Channels => Part::Channels,
                    _ => Part::Order,
                });
            }
            Do::Back => return Some(Outcome::Back),
        }
        None
    }

    /// The row one is on: goes into a folder, takes a file.
    pub fn choose(&mut self, ctx: &mut Ctx) -> Option<Outcome> {
        match self.row()? {
            Row::Here => self.take(&self.folder.path.clone()),
            Row::Up => {
                self.up();
                None
            }
            Row::Entry(_) => {
                let (path, folder) = (self.entry_path()?, self.entry()?.folder);
                if folder {
                    self.go(&path, None);
                    return None;
                }
                if !self.raw_on && matches!(self.preview.state, preview::State::Failed(_)) {
                    ctx.say(format!("{} is no sound file. Ctrl+B reads any file as raw bytes", name_of(&path)));
                    return None;
                }
                self.take(&path)
            }
        }
    }

    /// What was typed: a folder is shown, a file taken.
    pub fn typed(&mut self, ctx: &mut Ctx) -> Option<Outcome> {
        let text = self.field.text();
        let text = text.trim();
        if text.is_empty() {
            match self.purpose {
                Purpose::Save { .. } => ctx.say("It needs a name"),
                _ => self.zone = Zone::Files,
            }
            return None;
        }
        let mut path = self.resolve(text);
        if path.is_dir() {
            self.go(&path, None);
            self.reset_field();
            self.zone = if matches!(self.purpose, Purpose::Save { .. }) { Zone::Field } else { Zone::Files };
            return None;
        }
        if let Purpose::Save { ending, .. } = &self.purpose {
            let folder = path.parent().unwrap_or(Path::new("/"));
            if text.ends_with('/') || !folder.is_dir() {
                ctx.say(format!("There is no folder {}", if text.ends_with('/') { &path } else { folder }.display()));
                return None;
            }
            if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case(ending)) {
                let mut name = path.file_name().unwrap_or_default().to_owned();
                name.push(format!(".{ending}"));
                path.set_file_name(name);
            }
            if path.is_dir() {
                ctx.say(format!("{} is a folder", path.display()));
                return None;
            }
            return self.take(&path);
        }
        if path.is_file() && self.purpose != Purpose::Folder {
            // An import shows and reads the file first if it might not be a sound, or is to be read as raw bytes.
            let is_sound = SOUNDS.iter().any(|ending| path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ending)));
            if self.purpose == Purpose::Import && (!is_sound || self.raw_on) && Some(&path) != self.entry_path().as_ref() {
                self.all |= !is_sound;
                self.go_beside(&path);
                self.zone = Zone::Files;
                self.reset_field();
                return None;
            }
            return self.take(&path);
        }
        ctx.say(format!("There is no {}", path.display()));
        None
    }

    /// A path as people type it: `~` is the home folder, and what does not begin at the top begins here.
    fn resolve(&self, text: &str) -> PathBuf {
        let rest = text.strip_prefix('~').filter(|rest| rest.is_empty() || rest.starts_with('/'));
        let path = match (rest, home()) {
            (Some(rest), Some(home)) => home.join(rest.trim_start_matches('/')),
            _ => self.folder.path.join(text),
        };
        let mut clean = PathBuf::new();
        for part in path.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    clean.pop();
                }
                part => clean.push(part),
            }
        }
        clean
    }

    /// Ends the visit with this path, or asks first if it would write over a file.
    pub fn take(&mut self, path: &Path) -> Option<Outcome> {
        if let Purpose::Save { own, .. } = &self.purpose {
            if path.exists() && own.as_deref() != Some(path) {
                let message = format!("There is already a file {}. Write over it?", name_of(path));
                let prompt = Prompt::new("The file exists", &message, &["No", "Write over it"]);
                self.asking = Some(Asking::WriteOver(path.to_owned(), prompt));
                return None;
            }
        }
        Some(self.taken(path))
    }

    /// The same without asking.
    pub fn taken(&mut self, path: &Path) -> Outcome {
        let folder = if self.purpose == Purpose::Folder { Some(path) } else { path.parent() };
        if let Some(folder) = folder.map(Path::to_owned) {
            self.used_folders.retain(|used| *used != folder);
            self.used_folders.insert(0, folder.clone());
            self.used_folders.truncate(PLACES);
            // A place beside the last visit's folder may have been taken.
            if folder != self.folder.path {
                self.folder = Folder::closed(folder);
            }
        }
        Outcome::Chosen(path.to_owned(), self.raw_on.then_some(self.raw.format))
    }

    pub fn make_folder(&mut self, ctx: &mut Ctx, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let path = self.resolve(name);
        match std::fs::create_dir(&path) {
            Ok(()) => self.go_beside(&path),
            Err(why) if why.kind() == std::io::ErrorKind::AlreadyExists => ctx.say(format!("{name} is there already")),
            Err(why) => ctx.say(format!("No folder {name}: {}", plainly(&why))),
        }
    }
}

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute())
}

pub fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}
