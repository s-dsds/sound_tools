//! Playing by hand from elsewhere than the screens: MIDI devices, and the computer's keyboard while a plugin's window
//! is in front.

use hum_app::{window::key_event, App, Pump};
use hum_engine::Engine;
use hum_link::Source;
use hum_screen::input::{Key, KeyEvent, Mods};
use hum_song::MachineId;
use hum_ui::piano::{key_of, Held};
use hum_ui::Action;
use std::time::{Duration, Instant};

/// A MIDI device may be plugged in at any time.
const LOOK_EVERY: Duration = Duration::from_secs(2);

pub struct Hands {
    midi: bool,
    opened: bool,
    looked: Option<Instant>,
    /// Devices that were there at the last look.
    known: Vec<u32>,
    /// The instrument that MIDI devices were last told to play.
    follows: Option<u8>,
    held: Held,
}

impl Hands {
    pub fn new(midi: bool) -> Self {
        Self { midi, opened: false, looked: None, known: Vec::new(), follows: None, held: Held::default() }
    }

    fn open(&mut self, app: &mut App) {
        if std::mem::replace(&mut self.opened, true) {
            return;
        }
        let off = app.settings().midi_off.clone();
        let engine = app.workspace().link().as_any().downcast_mut::<Engine>();
        if let Some(Err(why)) = engine.map(|engine| engine.open_midi(&off)) {
            app.act(Action::Say(format!("No MIDI devices: {}.", why.trim_end_matches('.'))));
        }
    }

    /// The engine leaves out the devices that were switched off when Hum started. What differs from the settings all the
    /// same is put right as soon as it turns up, such as a second device of a name switched off since; after that the setup
    /// screen decides.
    fn listen(&mut self, app: &mut App) {
        if self.looked.is_some_and(|at| at.elapsed() < LOOK_EVERY) {
            return;
        }
        self.looked = Some(Instant::now());
        let off = app.settings().midi_off.clone();
        let link = app.workspace().link();
        let sources = link.sources();
        for source in sources.iter().filter(|source| !self.known.contains(&source.id)) {
            if let Some(on) = switch(source, &off) {
                link.connect_source(source.id, on);
            }
        }
        self.known = sources.iter().map(|source| source.id).collect();
    }

    fn follow(&mut self, app: &mut App) {
        let (ws, session) = app.parts();
        if self.follows != Some(session.instrument) {
            self.follows = Some(session.instrument);
            ws.link().follow(session.instrument);
        }
    }

    /// Notes for the machine whose window it is; the program's own keys work as in its window. All others would type
    /// into a screen that the user is not looking at.
    fn key(&mut self, app: &mut App, machine: MachineId, event: &KeyEvent) {
        if !event.down {
            if !self.held.release(app.workspace().link(), event.physical) {
                app.key(event);
            }
            return;
        }
        if is_programs(event) {
            return app.key(event);
        }
        if !event.mods.is_none() {
            return;
        }
        let (ws, session) = app.parts();
        let song = ws.song();
        let plays = |number: u8| song.instrument(number).is_some_and(|instrument| instrument.machine == machine);
        let first = song.instruments.iter().map(|instrument| instrument.number).find(|number| plays(*number));
        let number = Some(session.instrument).filter(|number| plays(*number)).or(first);
        if let (Some(number), Some(key)) = (number, key_of(event.physical, session.octave)) {
            self.held.press(ws.link(), event.physical, number, key, session.velocity);
        }
    }
}

/// Whether to turn a new device on or off. None if it is as it should be.
fn switch(source: &Source, off: &[String]) -> Option<bool> {
    let on = !off.contains(&source.name);
    (on != source.connected).then_some(on)
}

fn is_programs(event: &KeyEvent) -> bool {
    use Key::*;
    match event.key {
        F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | F12 => true,
        Char('s' | 'z' | 'y') => event.mods == Mods::CTRL,
        _ => false,
    }
}

impl Pump for Hands {
    fn turn(&mut self, app: &mut App) -> bool {
        if self.midi {
            self.open(app);
            self.listen(app);
            self.follow(app);
        }
        let engine = app.workspace().link().as_any().downcast_mut::<Engine>();
        let keys = engine.map(Engine::editor_keys).unwrap_or_default();
        for (machine, key) in &keys {
            let mods = Mods { ctrl: key.mods.ctrl, shift: key.mods.shift, alt: key.mods.alt, ..Mods::NONE };
            self.key(app, *machine, &key_event(key.code, key.symbol, mods, key.down, key.repeat));
        }
        !keys.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_link::Fake;
    use hum_song::Builder;
    use hum_view_misc::Settings;

    /// One of the stand-in engine's.
    const PLUGIN: &str = "test.synth";

    fn app() -> App {
        App::new(Box::new(Fake::with_plugins()), Settings::default(), "/dev/null/none".into())
    }

    fn log(app: &mut App) -> Vec<String> {
        let fake = app.workspace().link().as_any().downcast_mut::<Fake>().unwrap();
        fake.calls.iter().filter(|line| line.starts_with("note_") || line.starts_with("follow")).cloned().collect()
    }

    /// The place of the Z on an English keyboard, whatever is printed there.
    fn z(down: bool, mods: Mods) -> KeyEvent {
        key_event(52, 0x7a, mods, down, false)
    }

    #[test]
    fn a_key_in_a_plugins_window_plays_that_plugin_and_ends_with_the_key() {
        let mut app = app();
        let mut b = Builder::new("Two", 120.0);
        let template = app.workspace().link().template("clap", PLUGIN).unwrap();
        let one = b.plugin("One", PLUGIN, template.ports.clone(), template.params.clone());
        let two = b.plugin("Two", PLUGIN, template.ports, template.params);
        let (_, second) = (b.instrument(one), b.instrument(two));
        app.workspace().replace(b.build(), None);
        let mut hands = Hands::new(false);
        hands.key(&mut app, two, &z(true, Mods::NONE));
        hands.key(&mut app, two, &z(false, Mods::NONE));
        let log = log(&mut app);
        assert!(log.len() == 2 && log[0].starts_with(&format!("note_on {second} 48")), "{log:?}");
        assert!(log[1].starts_with(&format!("note_off {second} 48")), "{log:?}");
    }

    #[test]
    fn undo_and_the_screens_work_from_there_and_nothing_is_typed() {
        let mut app = app();
        app.workspace().edit("Title", |song| Ok(song.title = "New".into())).unwrap();
        let mut hands = Hands::new(false);
        let machine = app.workspace().song().master_id();
        hands.key(&mut app, machine, &z(true, Mods::NONE));
        assert_eq!(app.workspace().song().title, "New");
        hands.key(&mut app, machine, &z(true, Mods::CTRL));
        assert_eq!(app.workspace().song().title, "");
        hands.key(&mut app, machine, &key_event(70, 0xffc1, Mods::NONE, true, false));
        assert_eq!(app.in_front(), hum_ui::Which::Machines);
    }

    #[test]
    fn all_devices_are_listened_to_but_those_that_the_settings_name() {
        let source = |name: &str, connected| Source { id: 1, name: name.into(), connected };
        assert_eq!(switch(&source("Keys", true), &[]), None);
        assert_eq!(switch(&source("Keys", true), &["Pads".into()]), None);
        assert_eq!(switch(&source("Pads", true), &["Pads".into()]), Some(false));
        assert_eq!(switch(&source("Pads", false), &["Pads".into()]), None);
        assert_eq!(switch(&source("Keys", false), &["Pads".into()]), Some(true));
    }

    #[test]
    fn midi_devices_play_the_instrument_that_is_chosen_and_are_left_alone_without_audio() {
        let mut app = app();
        Hands::new(false).turn(&mut app);
        assert_eq!(log(&mut app), [""; 0]);
        let mut hands = Hands::new(true);
        hands.turn(&mut app);
        hands.turn(&mut app);
        assert_eq!(log(&mut app), ["follow 1"]);
    }
}
