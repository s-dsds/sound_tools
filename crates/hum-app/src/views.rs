//! The screens, one of each.

use crate::guard::guard;
use hum_ui::{FileRequest, View, Which};
use hum_view_arrange::ArrangeView;
use hum_view_machines::MachinesView;
use hum_view_misc::{FilesView, HelpView, InstrumentsView, MessagesView, Settings, SetupView, SongView};
use hum_view_pattern::PatternView;
use hum_view_samples::SamplesView;
use std::collections::VecDeque;
use std::path::PathBuf;

/// Makes a screen that starts with nothing.
pub type Maker = Box<dyn Fn() -> Box<dyn View>>;

/// Songs remembered as opened lately.
const RECENT: usize = 20;
/// Lines kept for a messages screen that has to start again.
const LOG: usize = 1000;

pub struct Views {
    /// Four screens the program talks to by more than the contract.
    pub files: FilesView,
    pub help: HelpView,
    messages: MessagesView,
    pub setup: SetupView,
    /// All others, and what stands in for one of the four, with how to make it anew.
    made: Vec<(Which, Maker, Box<dyn View>)>,
    log: VecDeque<(f64, String)>,
    settings_file: PathBuf,
    /// The files screen was in front since it was made: it knows where it was last.
    visited: bool,
}

impl Views {
    pub fn new(settings: Settings, settings_file: PathBuf) -> Self {
        let mut views = Self {
            files: files(&settings),
            help: HelpView::new(),
            messages: MessagesView::new(),
            setup: SetupView::new(settings, settings_file.clone()),
            made: Vec::new(),
            log: VecDeque::new(),
            settings_file,
            visited: false,
        };
        views.put(Which::Pattern, Box::new(|| Box::new(PatternView::new())));
        views.put(Which::Samples, Box::new(|| Box::new(SamplesView::new())));
        views.put(Which::Machines, Box::new(|| Box::new(MachinesView::new())));
        views.put(Which::Instruments, Box::new(|| Box::new(InstrumentsView::new())));
        views.put(Which::Arrange, Box::new(|| Box::new(ArrangeView::new())));
        views.put(Which::Song, Box::new(|| Box::new(SongView::new())));
        views
    }

    /// Another screen in this place from now on.
    pub fn put(&mut self, which: Which, maker: Maker) {
        let view = maker();
        self.made.retain(|(there, ..)| *there != which);
        self.made.push((which, maker, view));
    }

    pub fn get(&mut self, which: Which) -> &mut dyn View {
        if let Some(at) = self.made.iter().position(|(there, ..)| *there == which) {
            return &mut *self.made[at].2;
        }
        match which {
            Which::Files => &mut self.files,
            Which::Help => &mut self.help,
            Which::Setup => &mut self.setup,
            // `new` puts all others among the made ones, and nothing takes one away.
            _ => &mut self.messages,
        }
    }

    /// Throws a screen away and starts it anew.
    pub fn renew(&mut self, which: Which) {
        if let Some((_, maker, view)) = self.made.iter_mut().find(|(there, ..)| *there == which) {
            if let Ok(fresh) = guard(|| maker()) {
                *view = fresh;
            }
            return;
        }
        match which {
            Which::Files => (self.files, self.visited) = (files(self.setup.settings()), false),
            Which::Help => self.help = HelpView::new(),
            Which::Setup => {
                let without_audio = self.setup.is_without_audio();
                self.setup = SetupView::new(self.setup.settings().clone(), self.settings_file.clone());
                self.setup.set_without_audio(without_audio);
            }
            _ => {
                self.messages = MessagesView::new();
                for (at, text) in &self.log {
                    let _ = guard(|| self.messages.push(*at, text));
                }
            }
        }
    }

    /// Tells the files screen what it is needed for. A first visit begins where the last one of an earlier run ended.
    pub fn ask(&mut self, request: FileRequest, start: Option<PathBuf>) {
        let last = || self.setup.settings().folders.first().cloned();
        let start = start.or_else(|| if self.visited { None } else { last() });
        self.visited = true;
        let files = &mut self.files;
        if guard(|| files.ask(request, start.as_deref())).is_err() {
            self.renew(Which::Files);
        }
    }

    /// A file was chosen: the settings keep the folders used lately, and this song's file (if it is one) first among
    /// those opened lately. An error if they could not be written.
    pub fn used(&mut self, song: Option<PathBuf>) -> std::io::Result<()> {
        let mut now = self.setup.settings().clone();
        now.folders = self.files.folders().to_vec();
        if let Some(song) = song {
            now.recent.retain(|known| *known != song);
            now.recent.insert(0, song);
            now.recent.truncate(RECENT);
        }
        let written = if now == *self.setup.settings() { Ok(()) } else { self.setup.change(|settings| *settings = now) };
        let Settings { recent, folders, .. } = self.setup.settings();
        self.files.remember(recent, folders);
        written
    }

    /// A line the status bar shows, for the messages screen.
    pub fn log(&mut self, now: f64, text: &str) {
        self.log.push_back((now, text.to_owned()));
        if self.log.len() > LOG {
            self.log.pop_front();
        }
        if guard(|| self.messages.push(now, text)).is_err() {
            self.renew(Which::Messages);
        }
    }
}

fn files(settings: &Settings) -> FilesView {
    let mut files = FilesView::new();
    files.remember(&settings.recent, &settings.folders);
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setup_screen_made_anew_still_knows_that_there_is_to_be_no_sound() {
        let mut views = Views::new(Settings::default(), "/dev/null/none".into());
        views.setup.set_without_audio(true);
        views.renew(Which::Setup);
        assert!(views.setup.is_without_audio());
    }
}
