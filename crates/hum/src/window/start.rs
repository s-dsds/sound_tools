//! What takes time at the start happens when the window is there to say so.

use hum_app::{App, Pump};
use hum_ui::{Action, Deed};
use std::path::PathBuf;

/// The turns it takes until a frame with the first message has been on the screen.
const SHOWN: u8 = 3;

pub struct Start {
    turns: u8,
    song: Option<PathBuf>,
    audio: bool,
    /// Why there is no sound, until that was said.
    silent: Option<String>,
}

impl Start {
    pub fn new(song: Option<PathBuf>, audio: bool) -> Self {
        Self { turns: 0, song, audio, silent: None }
    }

    /// Searches for plugins before it opens the song, which is told what is missing when it is opened.
    fn go(&mut self, app: &mut App) {
        if let Err(why) = app.workspace().link().rescan() {
            app.act(Action::Say(format!("Could not look for plugins: {why}")));
        }
        if self.audio {
            self.silent = open_card(app).err();
        }
        if let Some(song) = self.song.take() {
            app.act(Action::Do(Deed::OpenSong(song)));
        }
    }

    /// Said once the song is open: the line about that would cover it at once.
    fn explain(&mut self, app: &mut App) -> bool {
        let Some(why) = self.silent.take_if(|_| !app.is_working()) else { return false };
        let before = app.message().unwrap_or_default().to_owned();
        app.act(Action::Say(format!("No sound: {why}. Another sound card can be chosen on the setup screen, F12 twice. {before}")));
        true
    }
}

impl Pump for Start {
    fn turn(&mut self, app: &mut App) -> bool {
        if self.turns > SHOWN {
            return self.explain(app);
        }
        match self.turns {
            0 => app.act(Action::Say("Looking for plugins...".into())),
            SHOWN => self.go(app),
            _ => {}
        }
        self.turns += 1;
        true
    }
}

fn open_card(app: &mut App) -> Result<(), String> {
    let settings = app.settings();
    let (output, rate, period) = (settings.output.clone(), settings.sample_rate, settings.period_frames);
    if output.is_empty() {
        return Ok(());
    }
    let opened = app.workspace().link().open_output(&output, rate, period);
    opened.map_err(|why| why.trim_end_matches('.').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_link::Fake;
    use hum_view_misc::Settings;

    fn started(settings: Settings, audio: bool) -> App {
        let mut app = App::new(Box::new(Fake::new()), settings, "/dev/null/none".into());
        app.add_pump(Box::new(Start::new(Some("/dev/null/no-song".into()), audio)));
        for frame in 0..10 {
            app.tick(f64::from(frame));
        }
        app
    }

    fn opened(app: &mut App) -> Vec<String> {
        let fake = app.workspace().link().as_any().downcast_mut::<Fake>().unwrap();
        fake.calls.iter().filter(|line| line.starts_with("open_output")).cloned().collect()
    }

    #[test]
    fn the_sound_card_of_the_settings_is_opened_once_and_none_without_audio() {
        let settings = Settings { output: "hw:9".into(), sample_rate: 44_100, period_frames: 128, ..Settings::default() };
        assert_eq!(opened(&mut started(settings.clone(), true)), ["open_output hw:9"]);
        assert_eq!(opened(&mut started(settings.clone(), false)), [""; 0]);
        assert_eq!(opened(&mut started(Settings { output: String::new(), ..settings }, true)), [""; 0]);
    }

    #[test]
    fn why_there_is_no_sound_stays_to_be_read_when_the_song_has_been_opened() {
        let fake = Fake { no_card: Some("there is no sound card \"hw:9\".".into()), ..Fake::new() };
        let settings = Settings { output: "hw:9".into(), ..Settings::default() };
        let mut app = App::new(Box::new(fake), settings, "/dev/null/none".into());
        app.add_pump(Box::new(Start::new(Some("/dev/null/no-song".into()), true)));
        (0..10).for_each(|frame| _ = app.tick(f64::from(frame)));
        let said = app.message().unwrap();
        assert!(said.starts_with("No sound: there is no sound card \"hw:9\". Another"), "{said}");
        assert!(said.contains("no-song"), "and what became of the song: {said}");
    }

    #[test]
    fn a_song_that_cannot_be_opened_is_a_message_and_not_the_end() {
        let app = started(Settings::default(), false);
        assert!(app.message().unwrap().contains("no-song") && !app.wants_quit(), "{:?}", app.message());
    }
}
