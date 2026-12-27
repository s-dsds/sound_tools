//! The smaller screens of Hum, and the two lines that every screen shares.
//!
//! * [`FilesView`]: choosing a file to open, save, import or export.
//! * [`SongView`]: title, tempo and the other settings of the song.
//! * [`InstrumentsView`]: the instrument list.
//! * [`SetupView`]: sound card, MIDI devices, the look, plugin folders. It owns the [`Settings`] file.
//! * [`HelpView`]: the keys of the screen one came from.
//! * [`MessagesView`]: everything the status line has shown.
//! * [`top_line`] and [`status_line`].

mod settings;

pub use settings::Settings;

use hum_link::Status;
use hum_screen::input::KeyEvent;
use hum_screen::{Align, Cells, Color, Screen, Theme};
use hum_song::Song;
use hum_ui::{Ctx, FileRequest, HelpLine, Session, View};
use std::path::{Path, PathBuf};

/// Choosing a file. The program calls [`FilesView::ask`] and then shows this screen; the answer is `Action::Chosen` or `Action::Back`.
#[derive(Default)]
pub struct FilesView {}

impl FilesView {
    pub fn new() -> Self {
        Self::default()
    }
}

impl View for FilesView {
    fn title(&self) -> &'static str {
        "Files"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        screen.print_in(area.line(area.row + area.rows / 2), Align::Center, "Files: not built yet", ctx.theme.dim, Color::NONE);
    }

    fn key(&mut self, _ctx: &mut Ctx, _event: &KeyEvent) -> bool {
        false
    }

    fn help(&self) -> Vec<HelpLine> {
        Vec::new()
    }
}
/// The song's own settings.
#[derive(Default)]
pub struct SongView {}

impl SongView {
    pub fn new() -> Self {
        Self::default()
    }
}

impl View for SongView {
    fn title(&self) -> &'static str {
        "Song"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        screen.print_in(area.line(area.row + area.rows / 2), Align::Center, "Song: not built yet", ctx.theme.dim, Color::NONE);
    }

    fn key(&mut self, _ctx: &mut Ctx, _event: &KeyEvent) -> bool {
        false
    }

    fn help(&self) -> Vec<HelpLine> {
        Vec::new()
    }
}
/// The instrument list.
#[derive(Default)]
pub struct InstrumentsView {}

impl InstrumentsView {
    pub fn new() -> Self {
        Self::default()
    }
}

impl View for InstrumentsView {
    fn title(&self) -> &'static str {
        "Instruments"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        screen.print_in(area.line(area.row + area.rows / 2), Align::Center, "Instruments: not built yet", ctx.theme.dim, Color::NONE);
    }

    fn key(&mut self, _ctx: &mut Ctx, _event: &KeyEvent) -> bool {
        false
    }

    fn help(&self) -> Vec<HelpLine> {
        Vec::new()
    }
}
/// The keys of the screen one came from, then the keys that work everywhere.
#[derive(Default)]
pub struct HelpView {}

impl HelpView {
    pub fn new() -> Self {
        Self::default()
    }
}

impl View for HelpView {
    fn title(&self) -> &'static str {
        "Help"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        screen.print_in(area.line(area.row + area.rows / 2), Align::Center, "Help: not built yet", ctx.theme.dim, Color::NONE);
    }

    fn key(&mut self, _ctx: &mut Ctx, _event: &KeyEvent) -> bool {
        false
    }

    fn help(&self) -> Vec<HelpLine> {
        Vec::new()
    }
}
/// Everything the status line has shown, with times.
#[derive(Default)]
pub struct MessagesView {}

impl MessagesView {
    pub fn new() -> Self {
        Self::default()
    }
}

impl View for MessagesView {
    fn title(&self) -> &'static str {
        "Messages"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        screen.print_in(area.line(area.row + area.rows / 2), Align::Center, "Messages: not built yet", ctx.theme.dim, Color::NONE);
    }

    fn key(&mut self, _ctx: &mut Ctx, _event: &KeyEvent) -> bool {
        false
    }

    fn help(&self) -> Vec<HelpLine> {
        Vec::new()
    }
}
impl FilesView {
    /// What the next visit is for, and the folder to start in (none: where the last visit ended).
    pub fn ask(&mut self, request: FileRequest, start: Option<&Path>) {
        let _ = (request, start);
    }
}

impl HelpView {
    /// The key table to show: the title of the screen it belongs to, its lines, and the lines for the keys that
    /// work everywhere.
    pub fn set(&mut self, title: &str, lines: Vec<HelpLine>, everywhere: Vec<HelpLine>) {
        let _ = (title, lines, everywhere);
    }
}

impl MessagesView {
    /// A line the status bar showed, with the program's clock in seconds.
    pub fn push(&mut self, now: f64, text: &str) {
        let _ = (now, text);
    }
}

/// Sound card, MIDI devices, the look and plugin folders. Every change is written to the settings file at once;
/// a change of the look is also sent to the program as `Action::SetLook`.
pub struct SetupView {
    settings: Settings,
    /// Where the settings are written. Tests give a file of their own; the program gives [`Settings::path`].
    file: PathBuf,
}

impl SetupView {
    pub fn new(settings: Settings, file: PathBuf) -> Self {
        Self { settings, file }
    }

    /// The settings as they are now.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Changes them from outside this screen (the program notes the songs opened lately) and writes the file.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) -> std::io::Result<()> {
        change(&mut self.settings);
        self.settings.save(&self.file)
    }
}

impl View for SetupView {
    fn title(&self) -> &'static str {
        "Setup"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        screen.print_in(area.line(area.row + area.rows / 2), Align::Center, "Setup: not built yet", ctx.theme.dim, Color::NONE);
    }

    fn key(&mut self, _ctx: &mut Ctx, _event: &KeyEvent) -> bool {
        false
    }

    fn help(&self) -> Vec<HelpLine> {
        Vec::new()
    }
}

/// What the top line shows.
pub struct Top<'a> {
    /// The title of the screen in front.
    pub view: &'a str,
    pub song: &'a Song,
    /// The song has changes that no file holds.
    pub dirty: bool,
    pub status: &'a Status,
    pub session: &'a Session,
    /// The level at the master, left and right, linear.
    pub level: (f32, f32),
}

/// The first line of every screen: the program's name, the song, where it plays, tempo, octave, step, instrument,
/// the record and follow marks, load and level.
pub fn top_line(screen: &mut Screen, theme: &Theme, cells: Cells, top: &Top) {
    screen.fill_cells(cells, ' ', theme.text, theme.panel);
    screen.print(cells.col + 1, cells.row, "HUM", theme.accent, theme.panel);
    screen.print(cells.col + 6, cells.row, top.view, theme.text, theme.panel);
}

/// The last line of every screen: the latest message, which dims with `age` (seconds since it was said), and at
/// the right a standing hint.
pub fn status_line(screen: &mut Screen, theme: &Theme, cells: Cells, message: Option<(&str, f64)>, hint: &str) {
    screen.fill_cells(cells, ' ', theme.text, theme.panel);
    if let Some((text, age)) = message {
        let color = if age < 4.0 { theme.text } else { theme.dim };
        screen.print(cells.col + 1, cells.row, text, color, theme.panel);
    }
    screen.print_right(cells.right() - 1, cells.row, hint, theme.dim, theme.panel);
}
