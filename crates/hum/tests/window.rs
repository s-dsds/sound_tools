//! The whole program in its window, on a hidden X server and without sound. Without one these tests do nothing and say
//! so: they never open a window on a display they were not told is theirs, which HUM_TEST_DISPLAY does.

mod common;

use common::assistant::{Assistant, PATIENCE};
use common::{song, Home};
use hum_screen::{Color, Screen};
use hum_view_misc::Settings;
use serde_json::{json, Value};
use std::process::{Child, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, ImageFormat, InputFocus, MapState, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

/// One keyboard for all: the tests take turns.
static TURN: Mutex<()> = Mutex::new(());

const F2: u8 = 68;
const F5: u8 = 71;
const F8: u8 = 74;
const F4: u8 = 70;
const CTRL: u8 = 37;
const Z: u8 = 52;
const S: u8 = 39;
const X: u8 = 53;
const ENTER: u8 = 36;
const INSERT: u8 = 118;
const F12: u8 = 96;
const TAB: u8 = 23;
const RIGHT: u8 = 114;

/// The running program, and what its user sees and does.
struct Running {
    program: Child,
    conn: RustConnection,
    root: u32,
    window: u32,
    _turn: MutexGuard<'static, ()>,
}

fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed() < PATIENCE, "waited in vain: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

impl Running {
    fn start(home: &Home, words: &[&str]) -> Option<Running> {
        let Ok(display) = std::env::var("HUM_TEST_DISPLAY") else {
            eprintln!("skipped: HUM_TEST_DISPLAY does not name the display to use");
            return None;
        };
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let (conn, screen) = x11rb::connect(Some(&display)).unwrap();
        let root = conn.setup().roots[screen].root;
        let mut command = home.with_plugins();
        let program = command.args(words).env("DISPLAY", &display).stdin(Stdio::null()).spawn().unwrap();
        let mut running = Running { program, conn, root, window: 0, _turn: turn };
        until("the window is on the screen", || {
            assert_eq!(running.program.try_wait().unwrap(), None, "it ended");
            running.window = running.find().unwrap_or(0);
            running.window != 0
        });
        running.conn.set_input_focus(InputFocus::PARENT, running.window, x11rb::CURRENT_TIME).unwrap().check().unwrap();
        until("the keyboard is with the window inside", || running.conn.get_input_focus().unwrap().reply().unwrap().focus != running.window);
        Some(running)
    }

    fn atom(&self, name: &str) -> u32 {
        self.conn.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom
    }

    /// The program's own window, once it can be seen.
    fn find(&self) -> Option<u32> {
        let id = self.atom("_NET_WM_PID");
        self.conn.query_tree(self.root).unwrap().reply().unwrap().children.into_iter().find(|window| {
            let owner = self.conn.get_property(false, *window, id, AtomEnum::CARDINAL, 0, 1).unwrap().reply().ok();
            let owner = owner.and_then(|owner| owner.value32().and_then(|mut value| value.next()));
            let shown = || self.conn.get_window_attributes(*window).unwrap().reply().is_ok_and(|w| w.map_state == MapState::VIEWABLE);
            owner == Some(self.program.id()) && shown()
        })
    }

    fn title(&self) -> String {
        let read = self.conn.get_property(false, self.window, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 200).unwrap().reply();
        read.map(|read| String::from_utf8(read.value).unwrap()).unwrap_or_default()
    }

    fn until_title(&self, title: &str) {
        until(title, || self.title() == title);
    }

    fn key(&self, code: u8, down: bool) {
        let kind = if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT };
        self.conn.xtest_fake_input(kind, code, 0, self.root, 0, 0, 0).unwrap().check().unwrap();
    }

    fn tap(&self, code: u8) {
        self.key(code, true);
        self.key(code, false);
    }

    fn with_ctrl(&self, code: u8) {
        self.key(CTRL, true);
        self.tap(code);
        self.key(CTRL, false);
    }

    /// Small letters, by their places on an English keyboard.
    fn types(&self, text: &str) {
        for letter in text.chars() {
            let rows = [("qwertyuiop", 24), ("asdfghjkl", 38), ("zxcvbnm", 52)];
            let code = rows.iter().find_map(|(row, first)| row.find(letter).map(|at| first + at as u8));
            self.tap(code.unwrap_or_else(|| panic!("no key for {letter}")));
        }
    }

    /// What the X server shows in the window's place. Kept as a file in the folder HUM_TEST_SHOTS, if that is set.
    fn picture(&self, name: &str) -> Vec<u8> {
        let size = self.conn.get_geometry(self.window).unwrap().reply().unwrap();
        let (x, y, w, h) = (size.x, size.y, size.width, size.height);
        let image = self.conn.get_image(ImageFormat::Z_PIXMAP, self.root, x, y, w, h, !0).unwrap().reply().unwrap();
        if let Some(folder) = std::env::var_os("HUM_TEST_SHOTS") {
            let mut screen = Screen::new(w.into(), h.into());
            for (at, pixel) in image.data.chunks_exact(4).enumerate() {
                screen.pixel((at % usize::from(w)) as i32, (at / usize::from(w)) as i32, Color::rgb(pixel[2], pixel[1], pixel[0]));
            }
            std::fs::write(std::path::Path::new(&folder).join(format!("{name}.png")), screen.to_png()).unwrap();
        }
        image.data
    }

    /// Presses the button in the title bar.
    fn close(&self) {
        let data = [self.atom("WM_DELETE_WINDOW"), x11rb::CURRENT_TIME, 0, 0, 0];
        let event = ClientMessageEvent::new(32, self.window, self.atom("WM_PROTOCOLS"), data);
        self.conn.send_event(false, self.window, EventMask::NO_EVENT, event).unwrap().check().unwrap();
    }

    fn ended(&mut self) -> i32 {
        until("the program ends", || self.program.try_wait().unwrap().is_some());
        self.program.wait().unwrap().code().unwrap_or(-1)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}

fn call(assistant: &mut Assistant, id: u32, name: &str, arguments: Value) -> Value {
    let answer = assistant.ask(id, "tools/call", json!({"name": name, "arguments": arguments}));
    assert_eq!(answer["result"]["isError"], false, "{answer}");
    answer["result"]["content"].clone()
}

#[test]
fn an_assistant_and_the_user_work_on_the_song_in_the_window_and_everything_is_gone_when_it_closes() {
    let home = Home::new();
    song::small(&home);
    std::fs::create_dir_all(home.path("config/hum")).unwrap();
    home.write("config/hum/settings", "output = null\nassistants = yes\n");
    let Some(mut hum) = Running::start(&home, &["--no-audio", "small"]) else { return };
    hum.until_title("Hum - Small");
    let socket = home.path("run/hum/mcp.sock");
    until("the socket is there", || socket.exists());

    let mut assistant = Assistant::start(&home, &[]);
    let read = call(&mut assistant, 2, "song_read", json!({}));
    assert!(read[0]["text"].as_str().unwrap().contains("Small"), "{read}");
    let before = hum.picture("test-pattern");
    call(&mut assistant, 3, "song_set", json!({"title": "By Another Hand"}));
    hum.until_title("Hum - By Another Hand *");
    until("the window shows the change", || hum.picture("test-pattern") != before);

    let look = |assistant: &mut Assistant, id| call(assistant, id, "look", json!({}));
    let seen = look(&mut assistant, 4);
    assert_eq!((seen[0]["text"].as_str(), &seen[1]["type"]), (Some("The screen \"pattern\", which is in front of the user."), &json!("image")));
    hum.tap(F4);
    until("the machines are in front", || look(&mut assistant, 5)[0]["text"].as_str().unwrap().contains("\"machines\", which is in front"));
    hum.tap(F2);
    hum.key(CTRL, true);
    hum.tap(Z);
    hum.key(CTRL, false);
    hum.until_title("Hum - Small");

    hum.close();
    assert_eq!(hum.ended(), 0);
    assert!(!socket.exists(), "the socket is gone");
    assistant.close();
    drop(hum);
    // Opened again without a name, it shows the same song.
    let mut again = Running::start(&home, &["--no-audio"]).unwrap();
    again.until_title("Hum - Small");
    again.close();
    assert_eq!(again.ended(), 0);
}

#[test]
fn a_song_made_from_nothing_is_heard_saved_and_there_again_the_next_time() {
    let home = Home::new();
    std::fs::create_dir_all(home.path("config/hum")).unwrap();
    home.write("config/hum/settings", "output = null\nassistants = yes\n");
    let Some(mut hum) = Running::start(&home, &[]) else { return };
    hum.until_title("Hum - Untitled");
    until("the socket is there", || home.path("run/hum/mcp.sock").exists());
    let mut assistant = Assistant::start(&home, &[]);
    let mut ask = |name: &str| {
        let arguments = if name == "transport" { json!({"action": "status"}) } else { json!({}) };
        call(&mut assistant, 2, name, arguments)[0]["text"].as_str().unwrap().to_owned()
    };
    hum.tap(F4);
    hum.tap(INSERT);
    hum.types("upright");
    hum.tap(ENTER);
    until("the instrument is there", || ask("song_read").contains("Upright"));
    hum.tap(F2);
    hum.tap(ENTER);
    hum.tap(Z);
    hum.tap(X);
    hum.tap(F5);
    // Nothing is arranged: it plays what was written, and not silence.
    until("the pattern plays", || ask("transport").starts_with("Playing pattern"));
    hum.picture("test-first-song");
    hum.tap(F8);
    hum.with_ctrl(S);
    hum.types("first");
    hum.tap(ENTER);
    hum.until_title("Hum - first");
    assert!(home.path("first.hum").is_file());
    assistant.close();
    hum.close();
    assert_eq!(hum.ended(), 0);
    drop(hum);
    let mut again = Running::start(&home, &[]).unwrap();
    again.until_title("Hum - first");
    again.close();
    assert_eq!(again.ended(), 0);
}

#[test]
fn a_song_that_cannot_be_read_leaves_an_empty_one_and_the_switch_keeps_assistants_out() {
    let home = Home::new();
    home.write("broken.hum", "this is no song");
    let Some(mut hum) = Running::start(&home, &["--no-audio", "broken.hum"]) else { return };
    hum.until_title("Hum - Untitled");
    assert!(!home.path("run/hum/mcp.sock").exists());
    hum.close();
    assert_eq!(hum.ended(), 0);
}

#[test]
fn the_window_of_a_plugin_belongs_to_the_window_of_the_program() {
    let home = Home::new();
    let Some(hum) = Running::start(&home, &["--no-audio"]) else { return };
    hum.until_title("Hum - Untitled");
    hum.tap(F4);
    hum.tap(INSERT);
    hum.types("dubwise");
    hum.tap(ENTER);
    hum.until_title("Hum - Untitled *");
    hum.tap(ENTER);
    let of = |window: u32| {
        let read = hum.conn.get_property(false, window, AtomEnum::WM_TRANSIENT_FOR, AtomEnum::WINDOW, 0, 1).unwrap().reply().ok()?;
        read.value32().and_then(|mut value| value.next())
    };
    let mine = || hum.conn.query_tree(hum.root).unwrap().reply().unwrap().children.into_iter().filter(|window| of(*window) == Some(hum.window)).count();
    until("a window that belongs to it", || mine() == 1);
    hum.picture("test-plugin-window");
}

#[test]
fn without_audio_the_card_of_the_settings_stays_closed_also_when_the_setup_screen_is_used() {
    let home = Home::new();
    song::small(&home);
    std::fs::create_dir_all(home.path("config/hum")).unwrap();
    let settings = home.write("config/hum/settings", "output = null\nassistants = yes\nsample_rate = 44100\n");
    let Some(mut hum) = Running::start(&home, &["--no-audio", "small"]) else { return };
    hum.until_title("Hum - Small");
    until("the socket is there", || home.path("run/hum/mcp.sock").exists());
    let mut assistant = Assistant::start(&home, &[]);
    hum.tap(F12);
    hum.tap(F12);
    hum.tap(TAB);
    hum.tap(RIGHT);
    until("the other rate is remembered", || Settings::load(&settings).sample_rate == 48_000);
    std::thread::sleep(Duration::from_millis(300));
    hum.picture("test-no-audio");
    // It only says so of a song that plays.
    let state = call(&mut assistant, 2, "transport", json!({"action": "play"}));
    assert!(state[0]["text"].as_str().unwrap().contains("No sound card"), "{state}");
    assistant.close();
    hum.close();
    assert_eq!(hum.ended(), 0);
}

/// The only sound card that is ever opened here: it throws everything away.
#[test]
fn the_song_plays_through_the_sound_card_of_the_settings_and_stops() {
    let home = Home::new();
    song::small(&home);
    std::fs::create_dir_all(home.path("config/hum")).unwrap();
    home.write("config/hum/settings", "output = null\nassistants = yes\n");
    let Some(hum) = Running::start(&home, &["small"]) else { return };
    hum.until_title("Hum - Small");
    until("the socket is there", || home.path("run/hum/mcp.sock").exists());
    let mut assistant = Assistant::start(&home, &[]);
    let state = |assistant: &mut Assistant| {
        let answer = call(assistant, 2, "transport", json!({"action": "status"}));
        answer[0]["text"].as_str().unwrap().to_owned()
    };
    assert!(state(&mut assistant).starts_with("Stopped"));
    let song = json!({"loop": "b1 b2 on"});
    call(&mut assistant, 3, "song_set", song);
    hum.tap(F5);
    until("it plays", || state(&mut assistant).starts_with("Playing the song"));
    let playing = state(&mut assistant);
    assert!(!playing.contains("No sound card"), "{playing}");
    hum.picture("test-playing");
    hum.tap(F8);
    until("it stops", || state(&mut assistant).starts_with("Stopped"));
    assistant.close();
    // It would ask about the loop, which is a change; closing is tested above.
    drop(hum);
}
