//! Pictures of the smaller screens in telling states, to look at: `shots FOLDER`. No window, no sound; files are
//! made in a temporary folder, and the user's own settings and folders are not touched.

use hum_link::{Point, Status};
use hum_screen::input::{Key, KeyEvent, Mods, Physical};
use hum_screen::{Cells, Font, Theme};
use hum_song::{Builder, Song, TrackSpec};
use hum_ui::{FileRequest, Harness, HelpLine, View};
use hum_view_misc::*;
use std::path::{Path, PathBuf};

fn wav(frames: usize, sound: impl Fn(f32) -> f32) -> Vec<u8> {
    let size = frames as u32 * 2;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend(44_100u32.to_le_bytes());
    bytes.extend(88_200u32.to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data");
    bytes.extend(size.to_le_bytes());
    bytes.extend((0..frames).flat_map(|i| ((sound(i as f32 / 44_100.0) * 30_000.0) as i16).to_le_bytes()));
    bytes
}

/// A bar of a beat, near enough.
fn beat(t: f32) -> f32 {
    let step = t * 11.0;
    let (at, since) = (step as u32 % 16, step.fract() / 11.0);
    let hiss = (t * 91_234.7).sin() * (t * 33_333.3).cos();
    match at {
        0 | 2 | 10 => (since * 380.0 - since * since * 900.0).sin() * (-since * 24.0).exp(),
        4 | 12 | 7 | 15 => hiss * (-since * 30.0).exp() * 0.9,
        _ => hiss * (-since * 90.0).exp() * 0.35,
    }
}

fn song() -> Song {
    let mut b = Builder::new("Warehouse 91", 168.0);
    let names = ["Kick", "Amen", "Hoover", "Sub bass", "Piano stab", "Dub siren", "Strings", "Organ", "Horns", "Ride"];
    let machines: Vec<_> = names.iter().map(|name| b.synth(name, &["Level", "Tone", "Attack", "Decay"])).collect();
    let numbers: Vec<u8> = machines[..9].iter().map(|machine| b.instrument(*machine)).collect();
    let tracks: Vec<_> = (0..4).map(|i| TrackSpec::notes(names[i], numbers[i], 1)).collect();
    let patterns = ["Intro", "Break", "Drop", "Breakdown", "Outro"].map(|name| b.pattern(name, 64, &tracks, ""));
    for (i, pattern) in [0, 0, 1, 2, 2, 3, 1, 2, 2, 4].iter().map(|i| patterns[*i]).enumerate() {
        b.play(pattern, i as f64 * 16.0);
    }
    b.sample("break", "break.wav", 200_000);
    let mut song = b.build();
    song.author = "nobody in particular".into();
    song.message = "Made in one night.\n\nThe break is ours: rendered from the drum machine and cut up again. Play it loud, on something that has a bottom end.\n\nThe siren is played by hand.".into();
    (song.loop_on, song.loop_start, song.loop_end) = (true, 32.0, 64.0);
    song.instruments[3].transpose = -12;
    song
}

/// Until the folder has been read.
fn settle(h: &mut Harness<FilesView>) {
    while h.with(|view, ctx| view.lively(ctx)) {
        h.now += 0.02;
        h.draw();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

struct Shots {
    to: PathBuf,
}

impl Shots {
    /// Draws the view with the two shared lines around it, as the program does, and writes the picture.
    fn take<V: View>(&self, h: &mut Harness<V>, name: &str, said: Option<(&str, f64)>) {
        for _ in 0..15 {
            h.now += 0.02;
            h.draw();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let status = h.fake().status.clone();
        let all = h.screen.cells();
        let top = Top {
            view: h.view.title(),
            song: h.ws.song(),
            name: &h.ws.song().title,
            dirty: name.contains("song"),
            status: &status,
            session: &h.session,
            level: (0.42, 0.3),
        };
        top_line(&mut h.screen, &h.theme, all.line(0), &top);
        let last = Cells::new(all.col, all.bottom() - 1, all.cols, 1);
        status_line(&mut h.screen, &h.theme, last, said, "F1 help   F2 pattern   F3 samples   F4 machines   F11 arrangement   F12 song");
        let path = self.to.join(format!("{name}.png"));
        h.screen.save_png(&path).expect("the picture can be written");
        println!("{}", path.display());
    }
}

fn playing<V: View>(h: &mut Harness<V>) {
    h.fake().status =
        Status { running: true, playing: true, beat: 37.25, tempo: 168.0, load: 0.23, ..Status::default() };
}

fn files(request: FileRequest, start: &Path, width: i32, height: i32) -> Harness<FilesView> {
    let mut view = FilesView::new();
    view.remember(&[start.join("songs/night bus.hum")], &[start.join("breaks"), start.join("songs")]);
    view.ask(request, Some(start));
    Harness::sized(view, width, height).with_song(song())
}

fn main() {
    // Nothing here may show or read what is the user's.
    std::env::set_var("HOME", "/nonexistent");
    let to = PathBuf::from(std::env::args().nth(1).expect("the folder for the pictures"));
    std::fs::create_dir_all(&to).expect("the folder can be made");
    let work = std::env::temp_dir().join(format!("hum-shots-{}", std::process::id()));
    let folder = work.join("music");
    for name in ["breaks", "songs", "field recordings", "vocals"] {
        std::fs::create_dir_all(folder.join(name)).unwrap();
    }
    std::fs::write(folder.join("breaks.wav"), wav(120_000, beat)).unwrap();
    for i in 1..=24 {
        std::fs::write(folder.join(format!("break {i}.wav")), wav(9_000 * i, beat)).unwrap();
        std::fs::write(folder.join(format!("songs/sketch {i}.hum")), vec![b' '; 3000 * i]).unwrap();
    }
    std::fs::write(folder.join("songs/night bus.hum"), vec![b' '; 41_000]).unwrap();
    std::fs::write(folder.join("editor.exe"), (0..90_000u32).map(|i| (i.wrapping_mul(i) / 71 + i / 900 * 13) as u8).collect::<Vec<_>>()).unwrap();
    std::fs::write(folder.join("letter.txt"), vec![b'a'; 4000]).unwrap();
    let shots = Shots { to };

    let import = |raw| FileRequest::ImportSound { raw, replace: None, place: None };
    let mut h = files(import(false), &folder, 1600, 1000);
    settle(&mut h);
    h.type_text("breaks.");
    shots.take(&mut h, "files-import", None);
    h.press(Key::Space);
    h.now += 0.7;
    shots.take(&mut h, "files-hearing", None);
    // The first forgets the letters.
    h.press(Key::Esc);
    h.press(Key::Esc);
    shots.take(&mut h, "files-menu", None);
    let mut h = files(import(true), &folder.join("editor.exe"), 1600, 1000);
    shots.take(&mut h, "files-raw", Some(("Nothing to undo", 0.0)));
    let mut h = files(FileRequest::OpenSong, &folder.join("songs/night bus.hum"), 1280, 720);
    shots.take(&mut h, "files-open-1280", None);
    let mut h = files(FileRequest::SaveSong, &folder.join("songs"), 1600, 1000);
    settle(&mut h);
    h.type_text("night bus");
    h.press(Key::Enter);
    shots.take(&mut h, "files-save-over", None);

    let mut h = Harness::new(SongView::new()).with_song(song());
    playing(&mut h);
    shots.take(&mut h, "song", Some(("Undo: Transpose", 0.0)));
    let mut h = Harness::sized(SongView::new(), 1280, 720).with_song(song());
    h.press(Key::Tab);
    shots.take(&mut h, "song-1280", None);

    let mut h = Harness::new(InstrumentsView::new()).with_song(song());
    playing(&mut h);
    for (machine, level) in [(1, 0.8), (3, 0.3), (5, 0.55), (7, 0.05)] {
        let id = h.song().instruments[machine].machine;
        h.fake().levels.insert(Point::Machine { machine: id, port: 0 }, (level, level));
    }
    h.press(Key::Down);
    h.hold(Physical::KeyZ);
    shots.take(&mut h, "instruments", None);
    h.key(KeyEvent::press(Key::Char('n')).with(Mods::CTRL));
    h.type_text("05");
    h.press(Key::Enter);
    shots.take(&mut h, "instruments-renumber", None);
    h.press(Key::Esc);
    h.press(Key::Insert);
    shots.take(&mut h, "instruments-add", None);

    let settings = Settings { plugin_folders: vec!["/opt/plugins".into(), folder.join("more plugins")], ..Settings::default() };
    let mut h = Harness::new(SetupView::new(settings.clone(), work.join("settings"))).with_song(song());
    h.press(Key::Down);
    h.press(Key::Enter);
    (h.fake().status.load, h.fake().status.underruns) = (0.12, 0);
    shots.take(&mut h, "setup", Some(("null is open at 48000 Hz", 1.0)));
    let mut h = Harness::new(SetupView::new(settings, work.join("settings"))).with_song(song());
    h.theme = Theme::SLATE;
    shots.take(&mut h, "setup-slate", None);

    let mut view = HelpView::new();
    let everywhere = [
        ("Screens", "F1", "The keys of this screen"), ("Screens", "F2", "Pattern editor"), ("Screens", "F3", "Samples"),
        ("Screens", "F4", "Machines; again: instruments"), ("Screens", "F11", "Arrangement; again: on its side"),
        ("Screens", "F12", "Song settings"), ("Playing", "F5", "Play the song"), ("Playing", "F6", "Play the pattern"),
        ("Playing", "F7", "Play from the cursor"), ("Playing", "F8", "Stop"), ("Files", "F9", "Open a song"),
        ("Files", "F10", "Save the song as"), ("Files", "Ctrl+S", "Save the song"), ("Changes", "Ctrl+Z", "Undo"),
        ("Changes", "Ctrl+Y  Ctrl+Shift+Z", "Redo"), ("Leaving", "Ctrl+Q", "Leave the program"),
    ];
    let everywhere = everywhere.map(|(group, keys, what)| HelpLine::new(group, keys, what)).to_vec();
    view.set("Song", SongView::new().help(), everywhere.clone());
    let mut h = Harness::new(view).with_song(song());
    shots.take(&mut h, "help", None);
    h.type_text("instrument");
    shots.take(&mut h, "help-find", None);
    let mut view = HelpView::new();
    view.set("Files", FilesView::new().help(), everywhere);
    let mut h = Harness::sized(view, 1280, 720).with_song(song());
    shots.take(&mut h, "help-1280", None);

    let mut view = MessagesView::new();
    for (now, text) in [
        (1.0, "Opened night bus.hum"), (5.0, "null is open at 48000 Hz"), (9.0, "Undo: Transpose"), (9.5, "Undo: Transpose"),
        (12.0, "The machine of Kick has no window of its own"), (14.0, "The loop ends after its start, beat 20"),
        (20.0, "The plugin Hoover could not be loaded: the file /opt/plugins/hoover.clap is not there. The machine stays in the song and is silent; once the plugin is there again, Ctrl+R in the setup screen brings it back."),
    ] {
        view.push(now, text);
    }
    let mut h = Harness::new(view).with_song(song());
    h.now = 31.0;
    shots.take(&mut h, "messages", None);

    let mut h = Harness::sized(InstrumentsView::new(), 1600, 1000).with_song(song());
    h.screen.set_font(Font::Dense);
    h.theme = Theme::SLATE;
    shots.take(&mut h, "instruments-square-slate", None);
    let _ = std::fs::remove_dir_all(&work);
}
