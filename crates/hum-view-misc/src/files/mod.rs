//! The files screen.

pub mod browser;
mod commands;
mod draw;
mod folder;
mod keys;
mod preview;
mod raw;

use browser::{Browser, Outcome, Purpose};
use hum_screen::input::{KeyEvent, MouseEvent};
use hum_screen::{Cells, Screen};
use hum_ui::{Action, Ctx, FileRequest, HelpLine, RenderWhat, View};
use std::path::{Path, PathBuf};

/// The ending of song files.
pub const SONG_ENDING: &str = folder::SONGS[0];

/// Choosing a file. The program calls [`FilesView::ask`] and then shows this screen; the answer is
/// `Action::Chosen` or `Action::Back`.
pub struct FilesView {
    request: FileRequest,
    /// Asked for, but not begun: that takes a look at the song. Holds the folder to start in.
    fresh: Option<Option<PathBuf>>,
    browser: Browser,
}

impl Default for FilesView {
    fn default() -> Self {
        Self { request: FileRequest::OpenSong, fresh: Some(None), browser: Browser::new() }
    }
}

impl FilesView {
    pub fn new() -> Self {
        Self::default()
    }

    /// What the next visit is for, and the folder to start in (none: where the last visit ended).
    pub fn ask(&mut self, request: FileRequest, start: Option<&Path>) {
        self.request = request;
        self.fresh = Some(start.map(Path::to_owned));
    }

    /// Songs and folders used in earlier runs, the latest first, to offer as places: see
    /// [`Settings::recent`](crate::Settings) and [`Settings::folders`](crate::Settings).
    pub fn remember(&mut self, songs: &[PathBuf], folders: &[PathBuf]) {
        (self.browser.used_songs, self.browser.used_folders) = (songs.to_vec(), folders.to_vec());
    }

    /// The folders used lately, the latest first, to keep in the settings.
    pub fn folders(&self) -> &[PathBuf] {
        &self.browser.used_folders
    }

    /// Begins the visit that was asked for.
    fn begin(&mut self, ctx: &mut Ctx) {
        let Some(start) = self.fresh.take() else {
            return;
        };
        self.browser.quiet(ctx);
        let song = ctx.song().clone();
        let own = ctx.ws.path.clone();
        let song_folder = ctx.ws.folder().map(Path::to_owned);
        let song_name = match own.as_deref() {
            Some(path) => path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            None if song.title.trim().is_empty() => "untitled".into(),
            None => song.title.clone(),
        };
        let save = |ending, own| Purpose::Save { ending, own };
        let sample_name = |id| song.sample(id).map_or("sample".into(), |sample| sample.name.clone());
        let mut start = start;
        let (purpose, title, name) = match &self.request {
            FileRequest::OpenSong => (Purpose::Open, "Open a song".into(), String::new()),
            FileRequest::SaveSong => {
                start = start.or(song_folder.clone());
                (save(SONG_ENDING, own), "Save the song".into(), file_name(&song_name, SONG_ENDING))
            }
            FileRequest::ImportSound { replace: Some(sample), .. } => {
                (Purpose::Import, format!("New sound for {}", sample_name(*sample)), String::new())
            }
            FileRequest::ImportSound { place: Some((lane, _)), .. } => {
                let lane = song.lane(*lane).map_or("the arrangement".into(), |lane| lane.name.clone());
                (Purpose::Import, format!("Bring a sound to {lane}"), String::new())
            }
            FileRequest::ImportSound { .. } => (Purpose::Import, "Import a sound".into(), String::new()),
            FileRequest::ExportSound { sample, .. } => {
                let name = sample_name(*sample);
                (save("wav", None), format!("Write {name} to a file"), file_name(&portable(&name), "wav"))
            }
            FileRequest::RenderFile { what, .. } => {
                let name = match what {
                    RenderWhat::Pattern(id) | RenderWhat::PatternAt { pattern: id, .. } => song.pattern(*id).map_or("pattern".into(), |pattern| pattern.name.clone()),
                    _ if !song.title.trim().is_empty() => song.title.clone(),
                    // A song in a folder of its own is known by that: its file has the same name in all of them.
                    _ if own.as_ref().is_some_and(|own| own.file_name().is_some_and(|name| name == hum_song::FILE_NAME)) => {
                        let folder = song_folder.as_deref().and_then(Path::file_name);
                        folder.map_or(song_name, |name| name.to_string_lossy().into_owned())
                    }
                    _ => song_name,
                };
                (save("wav", None), "Render to a file".into(), file_name(&portable(&name), "wav"))
            }
        };
        self.browser.visit(purpose, &title, start.as_deref(), &name, song_folder);
        if let FileRequest::ImportSound { raw: true, .. } = self.request {
            self.browser.raw_on = true;
        }
    }

    fn end(&mut self, ctx: &mut Ctx, outcome: Option<Outcome>) {
        let Some(outcome) = outcome else {
            return;
        };
        self.browser.quiet(ctx);
        ctx.act(match outcome {
            Outcome::Chosen(path, raw) => Action::Chosen { request: self.request.clone(), path, raw },
            Outcome::Back => Action::Back,
        });
    }
}

/// Without the signs that other systems do not take in the name of a file, and not longer than they do: a file that
/// was rendered goes to other people.
fn portable(title: &str) -> String {
    let name: String = title.trim().chars().map(|ch| if r#"\:*?"<>|/"#.contains(ch) { '-' } else { ch }).take(80).collect();
    name.trim_end_matches([' ', '.']).to_owned()
}

/// A name for a file, from a title: strokes and dots at its start would lead elsewhere or hide it.
fn file_name(title: &str, ending: &str) -> String {
    let ending = format!(".{ending}");
    let title = title.trim().trim_start_matches('.');
    let title = title.strip_suffix(&ending).unwrap_or(title);
    let name: String = title.chars().map(|ch| if ch == '/' || ch.is_control() { '-' } else { ch }).collect();
    if name.is_empty() { format!("untitled{ending}") } else { name + &ending }
}

impl View for FilesView {
    fn title(&self) -> &'static str {
        "Files"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        self.begin(ctx);
        self.browser.draw(ctx, screen, area);
    }

    fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        self.begin(ctx);
        let (used, outcome) = self.browser.key(ctx, event);
        self.end(ctx, outcome);
        used
    }

    fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, _area: Cells) -> bool {
        self.begin(ctx);
        let (used, outcome) = self.browser.mouse(ctx, event);
        self.end(ctx, outcome);
        used
    }

    fn help(&self) -> Vec<HelpLine> {
        let mut help = commands::more_help();
        help.extend(crate::commands::help(commands::TABLE));
        help
    }

    fn enter(&mut self, ctx: &mut Ctx) {
        self.begin(ctx);
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        self.browser.quiet(ctx);
    }

    fn captures_keys(&self) -> bool {
        self.browser.captures()
    }

    fn close_menu(&mut self) -> bool {
        self.browser.close_menu()
    }

    fn lively(&self, _ctx: &Ctx) -> bool {
        self.browser.is_busy()
    }
}
