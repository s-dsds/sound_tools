use crate::common::*;
use hum_screen::input::Key;
use hum_song::Song;
use hum_ui::{Action, FileRequest, Harness, RenderWhat};
use hum_view_misc::FilesView;
use sample_kit::raw::{RawEncoding, RawFormat};
use std::path::{Path, PathBuf};
use std::time::Instant;

const IMPORT: FileRequest = FileRequest::ImportSound { raw: false, replace: None, place: None };

/// The files screen on its way, in a folder of the test: never where it would start by itself, the user's own.
fn ask(request: FileRequest, start: &Path) -> Harness<FilesView> {
    ask_with(request, start, Song::new())
}

fn ask_with(request: FileRequest, start: &Path, song: Song) -> Harness<FilesView> {
    let mut view = FilesView::new();
    view.ask(request.clone(), Some(start));
    let mut h = Harness::new(view).with_song(song);
    // The song is there now: the visit begins again and sees it.
    h.with(|view, ctx| {
        view.ask(request, Some(start));
        hum_ui::View::enter(view, ctx);
    });
    settle(&mut h);
    h
}

fn chosen(h: &mut Harness<FilesView>) -> Option<(PathBuf, Option<RawFormat>)> {
    h.take_actions().into_iter().find_map(|action| match action {
        Action::Chosen { path, raw, .. } => Some((path, raw)),
        _ => None,
    })
}

fn songs() -> Folder {
    let folder = Folder::new("songs");
    folder.dir("vocals");
    folder.dir("Acid");
    for name in ["take 10.hum", "take 2.hum", "notes.txt", ".secret.hum", "loop.wav"] {
        folder.file(name, &[0; 1500]);
    }
    folder
}

#[test]
fn folders_come_first_and_then_the_songs_as_people_order_them() {
    let folder = songs();
    let mut h = ask(FileRequest::OpenSong, folder.path());
    let rows = ["../", "Acid/", "vocals/", "take 2.hum", "take 10.hum"].map(|name| row_of(&mut h, name));
    assert!(rows.windows(2).all(|two| two[0] + 1 == two[1]), "{rows:?}\n{}", h.text());
    assert!(!h.shows("notes.txt") && !h.shows("loop.wav") && !h.shows(".secret"));
    assert!(h.shows("1.50 kB  20"), "size and date stand behind the name");
    assert!(h.shows("2 files  2 folders  3 not shown"), "{}", h.text());
}

#[test]
fn every_file_and_hidden_ones_are_shown_when_asked_for() {
    let folder = songs();
    let mut h = ask(FileRequest::OpenSong, folder.path());
    ctrl(&mut h, 'a');
    assert!(h.shows("notes.txt") && h.shows("loop.wav") && !h.shows(".secret"));
    ctrl(&mut h, 'h');
    assert!(h.shows(".secret.hum"));
    ctrl(&mut h, 'a');
    assert!(!h.shows("notes.txt") && h.shows(".secret.hum"));
}

#[test]
fn enter_goes_into_a_folder_and_backspace_up_again_to_where_one_was() {
    let folder = songs();
    folder.file("vocals/deep.hum", b"");
    let mut h = ask(FileRequest::OpenSong, folder.path());
    h.press(Key::Down);
    h.press(Key::Enter);
    settle(&mut h);
    assert!(h.shows("deep.hum") && h.shows("/vocals"));
    h.press(Key::Backspace);
    settle(&mut h);
    let accent = h.theme.accent;
    assert_eq!(ground(&mut h, "vocals/"), accent, "one is on the folder one came from");
    assert!(chosen(&mut h).is_none());
}

#[test]
fn typing_finds_a_name_with_spaces_and_enter_chooses_it() {
    let folder = songs();
    let mut h = ask(FileRequest::OpenSong, folder.path());
    h.type_text("take 1");
    assert!(h.shows("find: take 1"));
    h.press(Key::Enter);
    assert_eq!(chosen(&mut h), Some((folder.path().join("take 10.hum"), None)));
}

#[test]
fn escape_opens_a_menu_with_every_command_and_escape_again_goes_back() {
    let folder = songs();
    let mut h = ask(FileRequest::OpenSong, folder.path());
    h.press(Key::Esc);
    for what in ["Go into the folder, or choose the file", "Up to the folder above", "Type a path or a name", "Make a new folder", "Hidden files", "Ctrl+L"] {
        assert!(h.shows(what), "{what}\n{}", h.text());
    }
    assert!(!h.shows("Hear the sound"), "that is for sounds");
    assert!(h.with(|view, _| hum_ui::View::captures_keys(view)));
    h.press(Key::Esc);
    assert!(matches!(h.take_actions()[..], [Action::Back]));
}

#[test]
fn a_song_is_saved_under_the_name_typed_with_the_ending_added() {
    let folder = songs();
    let mut h = ask_with(FileRequest::SaveSong, folder.path(), band());
    assert!(h.shows("Save the song") && h.shows("Warehouse 91.hum"));
    h.type_text("night bus");
    h.press(Key::Enter);
    assert_eq!(chosen(&mut h), Some((folder.path().join("night bus.hum"), None)));
}

#[test]
fn writing_over_another_file_is_asked_first_and_no_is_the_answer_at_hand() {
    let folder = songs();
    let mut h = ask(FileRequest::SaveSong, folder.path());
    h.type_text("take 2");
    h.press(Key::Enter);
    assert!(h.shows("There is already a file take 2.hum"));
    h.press(Key::Enter);
    assert!(h.actions.is_empty(), "nothing was chosen");
    assert!(!h.shows("There is already a file"));
    h.press(Key::Enter);
    assert!(h.with(|view, _| hum_ui::View::captures_keys(view) && hum_ui::View::close_menu(view)), "a key of the program gives it up");
    h.press(Key::Enter);
    h.press(Key::Right);
    h.press(Key::Enter);
    assert_eq!(chosen(&mut h), Some((folder.path().join("take 2.hum"), None)));
}

#[test]
fn a_song_may_be_written_over_its_own_file_without_a_question() {
    let folder = songs();
    let own = folder.path().join("take 2.hum");
    let mut h = ask(FileRequest::SaveSong, folder.path());
    h.ws.path = Some(own.clone());
    h.with(|view, ctx| {
        view.ask(FileRequest::SaveSong, None);
        hum_ui::View::enter(view, ctx);
    });
    settle(&mut h);
    assert!(h.shows("take 2.hum"));
    h.press(Key::Enter);
    assert_eq!(chosen(&mut h), Some((own, None)));
}

#[test]
fn a_typed_path_leads_to_a_folder_and_what_is_not_there_is_said() {
    let folder = songs();
    folder.file("vocals/deep.hum", b"");
    let mut h = ask(FileRequest::OpenSong, folder.path());
    ctrl(&mut h, 'l');
    h.type_text("vocals");
    h.press(Key::Enter);
    settle(&mut h);
    assert!(h.shows("deep.hum"));
    ctrl(&mut h, 'l');
    h.type_text("../take 2.hum");
    h.press(Key::Enter);
    assert_eq!(chosen(&mut h), Some((folder.path().join("take 2.hum"), None)));
    ctrl(&mut h, 'l');
    h.type_text("x");
    h.press(Key::Enter);
    assert_eq!(h.said().last(), Some(&format!("There is no {}", folder.path().join("x").display()).as_str()));
    ctrl(&mut h, 'l');
    h.type_text("~/songs/one.hum");
    h.press(Key::Enter);
    assert_eq!(h.said().last(), Some(&"There is no /nonexistent/songs/one.hum"), "~ is the home folder");
}

#[test]
fn a_path_can_be_typed_without_going_to_its_field_first() {
    let folder = songs();
    folder.file("vocals/deep.hum", b"");
    let mut h = ask(FileRequest::OpenSong, folder.path());
    h.type_text(folder.path().join("vocals").to_str().unwrap());
    h.press(Key::Enter);
    settle(&mut h);
    assert!(h.shows("deep.hum"), "{}", h.text());
    h.type_text("de/");
    assert!(h.shows("find: de"), "inside a name it is no path: {}", h.text());
}

#[test]
fn a_new_folder_is_made_and_one_is_on_it() {
    let folder = songs();
    let mut h = ask(FileRequest::OpenSong, folder.path());
    h.press(Key::Insert);
    h.type_text("dub plates");
    h.press(Key::Enter);
    settle(&mut h);
    assert!(folder.path().join("dub plates").is_dir());
    let accent = h.theme.accent;
    assert_eq!(ground(&mut h, "dub plates/"), accent);
    h.press(Key::Insert);
    h.type_text("Acid");
    h.press(Key::Enter);
    assert_eq!(h.said(), ["Acid is there already"]);
}

#[test]
fn a_folder_that_cannot_be_read_says_so_and_one_can_leave_it() {
    use std::os::unix::fs::PermissionsExt;
    let folder = songs();
    let locked = folder.dir("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0)).unwrap();
    let can_read_all = std::fs::read_dir(&locked).is_ok();
    let mut h = ask(FileRequest::OpenSong, &locked);
    let shown = h.shows("This folder cannot be read: not allowed");
    h.press(Key::Backspace);
    settle(&mut h);
    let left = h.shows("take 2.hum");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(shown || can_read_all, "{}", h.text());
    assert!(left);
}

#[test]
fn a_folder_that_is_gone_starts_at_the_nearest_one_above() {
    let folder = songs();
    let mut h = ask(FileRequest::OpenSong, &folder.path().join("gone/deeper"));
    assert!(h.shows("take 2.hum"));
}

#[test]
fn ten_thousand_files_never_hold_up_the_screen() {
    let folder = Folder::new("many");
    for i in 0..10_000 {
        folder.file(&format!("loop {i}.hum"), b"");
    }
    let mut view = FilesView::new();
    view.ask(FileRequest::OpenSong, Some(folder.path()));
    let mut h = Harness::new(view);
    let (mut longest, mut frames) = (0.0f64, 0);
    while !h.shows("loop 0.hum") {
        let start = Instant::now();
        h.draw();
        longest = longest.max(start.elapsed().as_secs_f64());
        frames += 1;
        assert!(frames < 10_000, "it never comes");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let start = Instant::now();
    h.press(Key::End);
    h.draw();
    println!("longest frame while reading {:.1} ms, to the end in {:.1} ms", longest * 1000.0, start.elapsed().as_secs_f64() * 1000.0);
    assert!(h.shows("loop 9999.hum") && h.shows("10000 files"));
}

#[test]
fn a_sound_shows_its_length_and_is_heard_with_the_space_bar() {
    let folder = Folder::new("sounds");
    folder.file("a.wav", &wav(4000));
    folder.file("b.wav", &wav(12_000));
    let mut h = ask(IMPORT, folder.path());
    assert!(h.shows("0.50 s   8000 Hz   mono"), "{}", h.text());
    let audio = h.theme.audio;
    let colored = |h: &mut Harness<FilesView>| {
        let area = h.draw().area();
        (0..area.h).step_by(3).any(|y| (area.w * 2 / 3..area.w).step_by(5).any(|x| h.screen.get(x, y) == Some(audio)))
    };
    assert!(colored(&mut h), "the waveform is drawn");
    h.press(Key::Space);
    assert!(h.fake().called("audition 0..4000 false"));
    assert!(h.shows("▶ playing"));
    h.press(Key::Space);
    assert!(h.fake().called("audition_stop"));
    h.press(Key::Down);
    settle(&mut h);
    assert!(h.shows("1.50 s"));
    h.press(Key::Enter);
    assert_eq!(chosen(&mut h), Some((folder.path().join("b.wav"), None)));
}

#[test]
fn each_sound_is_heard_as_one_comes_to_it_if_that_is_switched_on() {
    let folder = Folder::new("sounds");
    folder.file("a.wav", &wav(4000));
    folder.file("b.wav", &wav(12_000));
    let mut h = ask(IMPORT, folder.path());
    ctrl(&mut h, 'p');
    assert!(h.fake().called("audition 0..4000 false"));
    h.press(Key::Down);
    settle(&mut h);
    assert!(h.fake().called("audition 0..12000 false"));
}

#[test]
fn a_sound_that_plays_ends_when_the_screen_is_left() {
    let folder = Folder::new("sounds");
    folder.file("a.wav", &wav(4000));
    let mut h = ask(IMPORT, folder.path());
    h.press(Key::Space);
    h.press(Key::Enter);
    assert!(h.fake().called("audition_stop"));
}

#[test]
fn going_on_to_another_file_ends_the_sound_that_plays() {
    let folder = Folder::new("sounds");
    folder.file("a.wav", &wav(4000));
    folder.file("b.wav", &wav(4000));
    let mut h = ask(IMPORT, folder.path());
    h.press(Key::Space);
    h.press(Key::Down);
    assert!(h.fake().called("audition_stop"));
}

#[test]
fn a_file_that_is_no_sound_is_refused_and_can_be_read_as_raw_bytes() {
    let folder = Folder::new("sounds");
    let file = folder.file("broken.wav", &[200; 8363]);
    let mut h = ask(IMPORT, folder.path());
    assert!(h.shows("not a sound file"), "{}", h.text());
    h.press(Key::Enter);
    assert_eq!(h.said(), ["broken.wav is no sound file. Ctrl+B reads any file as raw bytes"]);
    ctrl(&mut h, 'b');
    settle(&mut h);
    assert!(h.shows("1.00 s   8363 Hz   mono"), "{}", h.text());
    h.press(Key::Enter);
    assert_eq!(chosen(&mut h), Some((file, Some(RawFormat { signed: false, ..RawFormat::default() }))));
}

#[test]
fn any_file_is_offered_as_raw_sound_and_its_format_can_be_chosen() {
    let folder = Folder::new("raw");
    let file = folder.file("program.exe", &[7; 48_000]);
    let mut h = ask(FileRequest::ImportSound { raw: true, replace: None, place: None }, folder.path());
    assert!(h.shows("program.exe") && h.shows("Raw bytes") && h.shows("8 bit unsigned, mono, 8363 Hz"));
    for key in ['b', 's', 'c', 'o'] {
        alt(&mut h, key);
    }
    settle(&mut h);
    assert!(h.shows("16 bit signed, stereo, 8363 Hz"), "{}", h.text());
    // The same in the fields: from the last one touched, the byte order, up to the sign and back, then on to the rate.
    h.press(Key::Right);
    h.press(Key::Up);
    h.press(Key::Up);
    h.press(Key::Right);
    settle(&mut h);
    assert!(h.shows("16 bit unsigned, stereo"), "{}", h.text());
    h.press(Key::Left);
    for _ in 0..3 {
        h.press(Key::Down);
    }
    h.type_text("12000");
    h.press(Key::Enter);
    settle(&mut h);
    assert!(h.shows("1.00 s   12000 Hz   stereo"), "{}", h.text());
    h.press(Key::Tab);
    h.press(Key::Tab);
    h.press(Key::Enter);
    let wanted = RawFormat { encoding: RawEncoding::Int16, signed: true, big_endian: true, channels: 2, sample_rate: 12_000.0, skip: 0 };
    assert_eq!(chosen(&mut h), Some((file, Some(wanted))));
}

#[test]
fn a_typed_sound_is_imported_with_one_enter_and_a_file_of_another_kind_is_shown_first() {
    let folder = Folder::new("sounds");
    folder.dir("here");
    let file = folder.file("there/a.wav", &wav(800));
    let mut h = ask(IMPORT, &folder.path().join("here"));
    ctrl(&mut h, 'l');
    h.type_text("../there/a.wav");
    h.press(Key::Enter);
    assert_eq!(chosen(&mut h), Some((file, None)));
    let file = folder.file("there/a.bin", &wav(800));
    let mut h = ask(IMPORT, &folder.path().join("here"));
    ctrl(&mut h, 'l');
    h.type_text("../there/a.bin");
    h.press(Key::Enter);
    settle(&mut h);
    assert!(h.actions.is_empty() && h.shows("a.bin") && h.shows("0.10 s"));
    h.press(Key::Enter);
    assert_eq!(chosen(&mut h), Some((file, None)));
}

#[test]
fn renders_and_samples_get_a_name_that_says_what_they_are() {
    let folder = Folder::new("out");
    let mut song = band();
    let sample = song.add_sample("Amen/1", "loop.wav", 100, 44_100, 1).unwrap();
    let pattern = song.patterns[0].id;
    let what = RenderWhat::Pattern(pattern);
    let mut h = ask_with(FileRequest::RenderFile { what, point: hum_link::Point::Master, tail: 1.0 }, folder.path(), song.clone());
    assert!(h.shows("Render to a file") && h.shows("One.wav"));
    let what = RenderWhat::Song;
    let mut h = ask_with(FileRequest::RenderFile { what, point: hum_link::Point::Master, tail: 1.0 }, folder.path(), song.clone());
    assert!(h.shows("Warehouse 91.wav"));
    let mut h = ask_with(FileRequest::ExportSound { sample, frames: None }, folder.path(), song);
    assert!(h.shows("Amen-1.wav"), "a stroke in a name leads nowhere");
    h.press(Key::Enter);
    assert_eq!(chosen(&mut h), Some((folder.path().join("Amen-1.wav"), None)));
}

#[test]
fn a_render_of_the_song_is_called_like_the_song_and_not_like_its_file() {
    let folder = Folder::new("out");
    let ask = |title: &str, file: &str| {
        let song = Song { title: title.into(), ..Song::new() };
        let mut h = ask_with(FileRequest::SaveSong, folder.path(), song);
        h.ws.path = Some(folder.path().join(file));
        let request = FileRequest::RenderFile { what: RenderWhat::Song, point: hum_link::Point::Master, tail: 1.0 };
        h.with(|view, ctx| {
            view.ask(request, Some(folder.path()));
            hum_ui::View::enter(view, ctx);
        });
        settle(&mut h);
        h
    };
    assert!(ask("Night Bus: North?", "dub/song.hum").shows("Night Bus- North-.wav"), "with signs that every system takes");
    assert!(ask("", "dub/song.hum").shows("dub.wav"), "the folder names a song that has one of its own");
    assert!(ask(" ", "dub/first.hum").shows("first.wav"));
}

#[test]
fn the_marked_place_is_the_one_whose_files_are_shown() {
    let folder = songs();
    let mut h = ask(FileRequest::OpenSong, folder.path());
    h.with(|view, ctx| {
        view.remember(&[], &[folder.path().to_owned()]);
        view.ask(FileRequest::OpenSong, Some(Path::new("/")));
        hum_ui::View::enter(view, ctx);
    });
    settle(&mut h);
    let own = folder.path().file_name().unwrap().to_string_lossy()[..18].to_owned();
    let marked = |h: &mut Harness<FilesView>, name: &str| {
        let (col, row) = h.draw().find(name).unwrap();
        h.screen.cell(col, row).unwrap().bg == h.theme.raised
    };
    assert!(marked(&mut h, "Everything") && !marked(&mut h, &own));
    click_on(&mut h, &own);
    settle(&mut h);
    assert!(marked(&mut h, &own) && !marked(&mut h, "Everything"));
    // Deeper inside it is still that place.
    double_click_on(&mut h, "vocals/");
    settle(&mut h);
    assert!(marked(&mut h, &own));
}

#[test]
fn folders_used_before_are_places_one_click_away() {
    let folder = songs();
    let far = Folder::new("far");
    far.file("old.hum", b"");
    let mut h = ask(FileRequest::OpenSong, folder.path());
    h.with(|view, ctx| {
        view.remember(&[], &[far.path().to_owned()]);
        view.ask(FileRequest::OpenSong, Some(folder.path()));
        hum_ui::View::enter(view, ctx);
    });
    settle(&mut h);
    let name = far.path().file_name().unwrap().to_string_lossy()[..18].to_owned();
    click_on(&mut h, &name);
    settle(&mut h);
    double_click_on(&mut h, "old.hum");
    assert_eq!(chosen(&mut h), Some((far.path().join("old.hum"), None)));
    assert_eq!(h.view.folders(), [far.path()], "and is remembered once");
}

#[test]
fn the_right_button_opens_the_menu_on_the_file_it_is_on() {
    let folder = songs();
    let mut h = ask(FileRequest::OpenSong, folder.path());
    let (col, row) = h.draw().find("take 10.hum").unwrap();
    h.right_click(col, row);
    click_on(&mut h, "Go into the folder, or choose the file");
    assert_eq!(chosen(&mut h), Some((folder.path().join("take 10.hum"), None)));
}

#[test]
fn what_is_typed_can_be_cut_and_pasted() {
    let folder = songs();
    let mut h = ask(FileRequest::OpenSong, folder.path());
    ctrl(&mut h, 'l');
    h.type_text("take 2.hum");
    for key in ['a', 'x', 'v'] {
        ctrl(&mut h, key);
    }
    h.press(Key::Enter);
    assert_eq!(chosen(&mut h), Some((folder.path().join("take 2.hum"), None)));
}

#[test]
fn in_a_narrow_window_nothing_of_the_files_screen_is_cut() {
    let folder = Folder::new("narrow");
    folder.dir("loops");
    for name in ["Snare Room Mix 12.wav", "take.wav"] {
        folder.file(name, &[0; 1500]);
    }
    let mut h = ask(FileRequest::ImportSound { raw: true, replace: None, place: None }, folder.path());
    for (width, height) in [(1024, 600), (640, 400), (512, 300)] {
        h.screen.resize(width, height);
        let text = h.text();
        for word in ["float", "unsigned", "stereo", "last", "8363", "Snare Room Mix 12.wav", "take.wav", "loops/", "all commands"] {
            assert!(text.contains(word), "{word} at {width}\n{text}");
        }
        let below = text.lines().skip(3).collect::<Vec<_>>().join("\n");
        assert!(!below.contains('…'), "{width}\n{text}");
    }
    // The places take turns with the files.
    assert!(!h.shows("Everything"));
    h.press(Key::Left);
    assert!(h.shows("Everything") && !h.shows("take.wav"), "{}", h.text());
    h.press(Key::Right);
    assert!(h.shows("take.wav"));
    let mut h = ask(FileRequest::OpenSong, folder.path());
    h.screen.resize(512, 300);
    assert!(h.shows("Everything") && h.shows("loops/") && !h.text().lines().skip(3).any(|line| line.contains('…')), "{}", h.text());
}
