//! A view that does what a test tells it, an app around it on the stand-in engine, and a stand-in for the deeds.
#![allow(dead_code)]

use hum_app::App;
use hum_link::{Fake, Happened, Play};
use hum_ops::Deed;
use hum_screen::input::{Key, KeyEvent, Mods, MouseEvent, Physical};
use hum_screen::{Cells, Color, Screen};
use hum_song::{Machine, MachineId, MachineKind, Param, Pattern, PatternId, PluginRef, Ports, Song};
use hum_ui::{Action, Ctx, HelpLine, View, Which};
use hum_view_misc::Settings;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

type Call = Box<dyn FnOnce(&mut Ctx)>;

/// What a probe saw, and what it is to do.
#[derive(Default)]
pub struct Seen {
    /// "enter", "leave", "key a", "up a", "draw", "mouse", "happened": in order.
    pub calls: Vec<String>,
    pub keys: Vec<KeyEvent>,
    pub mice: Vec<MouseEvent>,
    pub news: Vec<Happened>,
    pub area: Option<Cells>,
    pub mouse_area: Option<Cells>,
    /// Done at the next key, one for each.
    pub at_key: VecDeque<Call>,
    pub at_enter: Option<fn(&mut Ctx)>,
    pub at_draw: Option<fn(&mut Ctx)>,
    pub captures: bool,
    /// What takes the keys is a menu.
    pub menu: bool,
    pub lively: bool,
    /// Has a use for keys with Ctrl.
    pub takes_ctrl: bool,
    pub play: Option<Play>,
    /// Made so many times.
    pub made: u32,
}

#[derive(Clone, Default)]
pub struct Probe(pub Rc<RefCell<Seen>>, &'static str);

impl Probe {
    pub fn seen(&self) -> std::cell::RefMut<'_, Seen> {
        self.0.borrow_mut()
    }

    /// At the next key that reaches the view it does this.
    pub fn then(&self, call: impl FnOnce(&mut Ctx) + 'static) {
        self.seen().at_key.push_back(Box::new(call));
    }

    pub fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.seen().calls)
    }

    fn note(&self, call: String) {
        self.seen().calls.push(call);
    }
}

impl View for Probe {
    fn title(&self) -> &'static str {
        self.1
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        self.note("draw".into());
        self.seen().area = Some(area);
        screen.fill_cells(area, '.', ctx.theme.faint, Color::NONE);
        let title = ctx.song().title.clone();
        screen.print(area.col, area.row, &format!("{} shows {title}", self.1), ctx.theme.text, Color::NONE);
        let call = self.seen().at_draw;
        if let Some(call) = call {
            call(ctx);
        }
    }

    fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        self.note(format!("{} {}", if event.down { "key" } else { "up" }, event.key.name()));
        self.seen().keys.push(event.clone());
        let call = if event.down { self.seen().at_key.pop_front() } else { None };
        if let Some(call) = call {
            call(ctx);
        }
        !event.mods.ctrl || self.seen().takes_ctrl
    }

    fn mouse(&mut self, _ctx: &mut Ctx, event: &MouseEvent, area: Cells) -> bool {
        self.note("mouse".into());
        self.seen().mice.push(*event);
        self.seen().mouse_area = Some(area);
        true
    }

    fn happened(&mut self, _ctx: &mut Ctx, what: &Happened) {
        self.seen().news.push(what.clone());
    }

    fn help(&self) -> Vec<HelpLine> {
        vec![HelpLine::new("Probe", "Enter", "Does what the test says")]
    }

    fn enter(&mut self, ctx: &mut Ctx) {
        self.note("enter".into());
        let call = self.seen().at_enter;
        if let Some(call) = call {
            call(ctx);
        }
    }

    fn come_back(&mut self, ctx: &mut Ctx) {
        self.note("come back".into());
        self.enter(ctx);
    }

    fn leave(&mut self, _ctx: &mut Ctx) {
        self.note("leave".into());
    }

    fn captures_keys(&self) -> bool {
        self.seen().captures
    }

    fn close_menu(&mut self) -> bool {
        let menu = std::mem::take(&mut self.seen().menu);
        self.seen().captures &= !menu;
        menu
    }

    fn play_from_cursor(&self, _ctx: &Ctx) -> Option<Play> {
        self.seen().play
    }

    fn lively(&self, _ctx: &Ctx) -> bool {
        self.seen().lively
    }
}

/// What the stand-in for `hum_ops::perform` was asked for, by the names of the deeds.
pub type Deeds = Rc<RefCell<Vec<String>>>;

pub struct Rig {
    pub app: App,
    pub deeds: Deeds,
    /// In the place of the pattern editor.
    pub probe: Probe,
    pub now: f64,
}

/// The folder for one test's files, inside the build folder.
pub fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// The files screen starts in the test's folder, or it would list the home of whoever runs the tests.
pub fn settings(name: &str) -> Settings {
    Settings { folders: vec![folder(name)], ..Settings::default() }
}

impl Rig {
    pub fn new(name: &str) -> Self {
        Self::on(name, Fake::with_plugins())
    }

    pub fn on(name: &str, fake: Fake) -> Self {
        let mut app = App::new(Box::new(fake), settings(name), folder(name).join("settings"));
        let probe = put(&mut app, Which::Pattern, "Probe");
        let deeds = Deeds::default();
        app.set_perform(Box::new({
            let deeds = deeds.clone();
            move |ws, deed, progress| {
                deeds.borrow_mut().push(name_of(&deed));
                match deed {
                    Deed::NewSong => ws.replace(Song::new(), None),
                    Deed::OpenSong(path) => {
                        let file = path.file_stem().unwrap().to_string_lossy().into_owned();
                        if file == "missing" {
                            return Err("There is no such file.".into());
                        }
                        ws.replace(Song { title: file, ..Song::new() }, Some(path));
                    }
                    Deed::SaveSong(path) => {
                        if path.as_ref().is_some_and(|path| path.ends_with("full disk")) {
                            return Err("The disk is full.".into());
                        }
                        ws.path = path.or(ws.path.take());
                        ws.mark_saved();
                    }
                    Deed::RecordStop => panic!("the recorder is gone"),
                    _ if !progress(0.5) => return Err("Given up.".into()),
                    _ => {}
                }
                Ok("Done.".into())
            }
        }));
        Self { app, deeds, probe, now: 0.0 }
    }

    /// A key goes down and comes up.
    pub fn press(&mut self, key: Key) {
        self.press_with(Mods::NONE, key);
    }

    pub fn press_with(&mut self, mods: Mods, key: Key) {
        let physical = match key {
            Key::Char(ch) => Physical::of_us_char(ch).unwrap_or_default(),
            key => Physical::from_name(&key.name()).unwrap_or_default(),
        };
        let down = KeyEvent::press(key).with(mods).at(physical);
        self.app.key(&down);
        self.app.key(&KeyEvent { down: false, ..down });
    }

    /// The view does this now, in answer to a key.
    pub fn view_does(&mut self, call: impl FnOnce(&mut Ctx) + 'static) {
        self.probe.then(call);
        self.press(Key::Enter);
    }

    pub fn view_asks(&mut self, actions: Vec<Action>) {
        self.view_does(move |ctx| ctx.actions.extend(actions));
    }

    /// Changes the song, so that there is something to save.
    pub fn touch(&mut self, title: &str) {
        let title = title.to_owned();
        self.app.workspace().edit("Title", |song| Ok(song.title = title)).unwrap();
    }

    /// One turn of a driver: a tick, and a frame if the app wants one. Returns whether it did.
    pub fn turn(&mut self) -> bool {
        self.now += 0.016;
        let draw = self.app.tick(self.now);
        if draw {
            self.app.draw(&mut Screen::new(1600, 1000));
        }
        draw
    }

    /// Turns until nothing is left to do.
    pub fn rest(&mut self) {
        for _ in 0..10 {
            if !self.turn() {
                return;
            }
        }
        panic!("the app never comes to rest");
    }

    pub fn text(&mut self) -> String {
        let mut screen = Screen::new(1600, 1000);
        self.app.draw(&mut screen);
        screen.dump_text()
    }

    pub fn fake(&mut self) -> &mut Fake {
        self.app.workspace().link().as_any().downcast_mut::<Fake>().unwrap()
    }

    /// What the engine was asked since the last time, without the songs it was given.
    pub fn engine(&mut self) -> Vec<String> {
        std::mem::take(&mut self.fake().calls).into_iter().filter(|call| call != "set_song").collect()
    }

    pub fn deeds(&mut self) -> Vec<String> {
        std::mem::take(&mut *self.deeds.borrow_mut())
    }

    pub fn title(&mut self) -> String {
        self.app.workspace().song().title.clone()
    }
}

/// Puts a probe in the place of a screen.
pub fn put(app: &mut App, which: Which, title: &'static str) -> Probe {
    let probe = Probe(Rc::default(), title);
    let make = probe.clone();
    app.put_view(which, move || {
        make.seen().made += 1;
        Box::new(make.clone())
    });
    probe.calls();
    probe
}

pub fn name_of(deed: &Deed) -> String {
    match deed {
        Deed::NewSong => "new".into(),
        Deed::OpenSong(path) => format!("open {}", path.display()),
        Deed::SaveSong(None) => "save".into(),
        Deed::SaveSong(Some(path)) => format!("save {}", path.display()),
        Deed::ImportSound { path, raw, replace, place } => {
            format!("import {} raw {} replace {replace:?} place {place:?}", path.display(), raw.is_some())
        }
        Deed::ExportSound { sample, frames, path } => format!("export {} {frames:?} {}", sample.0, path.display()),
        Deed::Render { what, point, to, tail } => format!("render {what:?} {point:?} {to:?} {tail}"),
        Deed::RecordStart(_) => "record".into(),
        Deed::RecordStop => "stop recording".into(),
        Deed::ToSampler(sample) => format!("slices {}", sample.0),
        _ => "something else".into(),
    }
}

pub fn pattern(id: u32) -> Arc<Pattern> {
    Arc::new(Pattern { id: PatternId(id), name: format!("Pattern {id}"), rows: 64, lpb: 0, tracks: Vec::new(), curves: Vec::new() })
}

/// A machine with two parameters, Level and Tone.
pub fn machine(id: u32, name: &str) -> Arc<Machine> {
    let plugin = PluginRef { format: "clap".into(), id: "test.synth".into(), name: name.into(), path: String::new() };
    let param = |id, name: &str| Param {
        id,
        name: name.into(),
        module: String::new(),
        min: 0.0,
        max: 1.0,
        default: 0.5,
        value: 0.5,
        stepped: false,
        hidden: false,
        automatable: true,
    };
    Arc::new(Machine {
        id: MachineId(id),
        name: name.into(),
        kind: MachineKind::Plugin(plugin),
        place: (0, 0),
        muted: false,
        bypassed: false,
        solo: false,
        ports: Ports::default(),
        params: vec![param(0, "Level"), param(1, "Tone")],
        state: None,
    })
}
