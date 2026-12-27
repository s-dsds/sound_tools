//! The screens, one of each.

use crate::guard::guard;
use hum_ui::{View, Which};
use hum_view_arrange::ArrangeView;
use hum_view_machines::MachinesView;
use hum_view_misc::{FilesView, HelpView, InstrumentsView, MessagesView, Settings, SetupView, SongView};
use hum_view_pattern::PatternView;
use hum_view_samples::SamplesView;
use std::collections::VecDeque;
use std::path::PathBuf;

/// Makes a screen that starts with nothing.
pub type Maker = Box<dyn Fn() -> Box<dyn View>>;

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
}

impl Views {
    pub fn new(settings: Settings, settings_file: PathBuf) -> Self {
        let mut views = Self {
            files: FilesView::new(),
            help: HelpView::new(),
            messages: MessagesView::new(),
            setup: SetupView::new(settings, settings_file.clone()),
            made: Vec::new(),
            log: VecDeque::new(),
            settings_file,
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
            Which::Files => self.files = FilesView::new(),
            Which::Help => self.help = HelpView::new(),
            Which::Setup => self.setup = SetupView::new(self.setup.settings().clone(), self.settings_file.clone()),
            _ => {
                self.messages = MessagesView::new();
                for (at, text) in &self.log {
                    let _ = guard(|| self.messages.push(*at, text));
                }
            }
        }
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
