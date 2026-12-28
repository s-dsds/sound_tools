use crate::common::{rich, small};
use hum_song::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A folder of its own for a test, gone when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("hum-song-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn read(text: &str) -> Loaded {
    from_text(text, None).unwrap_or_else(|error| panic!("{error}\n{text}"))
}

#[test]
fn a_rich_song_is_the_same_after_saving_and_loading() {
    let folder = Folder::new("rich");
    let path = folder.0.join(FILE_NAME);
    let song = rich();
    save(&song, &path).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(loaded.repairs, []);
    assert_eq!(loaded.song, song);
    assert_eq!(to_text(&loaded.song, None), to_text(&song, None));
}

#[test]
fn numbers_of_all_kinds_survive_the_file() {
    let mut song = small().song;
    let lane = song.lanes[0].id;
    let envelope = song.add_envelope(lane, EnvTarget::CableGain(song.cables[0].id)).unwrap();
    let mut bits = 7u32;
    for _ in 0..3_000 {
        bits = bits.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let value = f32::from_bits(0x3F80_0000 | bits >> 9) - 1.0;
        let at = f64::from(value) * 1e4 / 3.0;
        song.add_envelope_point(envelope, Point { at, value, shape: Shape::Line }).unwrap();
    }
    song.machine_mut(MachineId(0)).unwrap().params[0].value = 5e-324;
    assert!(read(&to_text(&song, None)).song == song);
}

#[test]
fn a_person_can_read_the_file() {
    let text = to_text(&small().song, None);
    let expected = [
        "{\n \"format\": 1,\n \"title\": \"Small\",\n",
        "{\"id\": 1, \"name\": \"Tempo\", \"min\": 20, \"max\": 999, \"default\": 125, \"value\": 120}",
        "\n  {\"id\": 2, \"from\": 1, \"to\": 0, \"kind\": {\"audio\": {\"gain\": 1}}},\n",
        "{\"param\": {\"machine\": 3, \"param\": 0, \"digits\": 4}}",
        "\n    \"00: C-3 01 7F  E-3  40~ | 8000\",\n    \"04: G-3 .. .. .. .. O40\",\n",
        "{\"id\": 7, \"start\": 0, \"length\": 4, \"content\": {\"pattern\": {\"pattern\": 5}}}",
        "\n \"next_id\": 8\n}\n",
    ];
    for part in expected {
        assert!(text.contains(part), "{part}\nis not in\n{text}");
    }
    assert!(text.lines().all(|line| line.len() < 140), "{text}");
}

#[test]
fn a_small_edit_is_a_small_difference_in_the_file() {
    let before = rich();
    let mut after = before.clone();
    let pattern = after.patterns[0].id;
    let place = Place { track: 0, column: 0, row: 4 };
    after.edit_pattern(pattern, |pattern| pattern.set_cell_text(place, "A-5 01")).unwrap();
    let (before, after) = (to_text(&before, None), to_text(&after, None));
    assert_eq!(before.lines().count(), after.lines().count());
    assert_eq!(before.lines().zip(after.lines()).filter(|(a, b)| a != b).count(), 1);
}

#[test]
fn state_is_text_when_it_is_text_and_base64_otherwise() {
    let mut song = small().song;
    let state = |song: &mut Song, state| song.machine_mut(MachineId(1)).unwrap().state = Some(state);
    state(&mut song, Blob::Text("{\"cutoff\": 1}\nend".into()));
    let text = to_text(&song, None);
    assert!(text.contains(r#""state": {"text": ["{\"cutoff\": 1}", "end"]}"#), "{text}");
    state(&mut song, Blob::Bytes(vec![0, 159, 146, 150]));
    assert!(to_text(&song, None).contains(r#""state": {"base64": "AJ+Slg=="}"#));
    for blob in [
        Blob::Text(String::new()),
        Blob::Text("\n\r\n\u{0}é".into()),
        Blob::Bytes(vec![]),
        Blob::Bytes(b"plain".to_vec()),
        Blob::Bytes((0..100_000u32).map(|i| (i.wrapping_mul(i) >> 7) as u8).collect()),
    ] {
        state(&mut song, blob);
        assert!(read(&to_text(&song, None)).song == song);
    }
}

#[test]
fn missing_fields_get_their_usual_values() {
    assert_eq!(read("{\"format\": 1}").song, Song { tidy: false, ..Song::new() });
    let text = r#"{"format": 1, "some_later_field": [1],
        "machines": [{"id": 0, "kind": "master"},
                     {"id": 1, "kind": {"plugin": {"id": "x"}}, "ports": {"note_in": ["N"], "audio_out": ["O"]},
                      "params": [{"id": 4, "default": 0.5}]}],
        "cables": [{"id": 2, "from": 1, "to": 0, "kind": {"audio": {}}}],
        "instruments": [{"number": 1, "machine": 1}],
        "patterns": [{"id": 3, "rows": 8, "cells": "0: C-5 1 | 80~\n4: ===",
                      "tracks": [{"columns": [{"notes": {}}]}, {"columns": [{"param": {"machine": 1, "param": 4}}]}]}],
        "lanes": [{"id": 4, "clips": [{"id": 5, "length": 4, "content": {"pattern": {"pattern": 3}}}]}],
        "samples": [{"id": 6, "file": "a.wav"}],
        "next_id": 7}"#;
    let Loaded { song, repairs, .. } = read(text);
    assert_eq!(repairs.iter().map(|problem| problem.kind).collect::<Vec<_>>(), [ProblemKind::BuiltIn; 3], "{repairs:?}");
    let param = &song.machine(MachineId(1)).unwrap().params[0];
    assert_eq!((param.name.as_str(), param.max, param.value, param.automatable), ("Parameter 4", 1.0, 0.5, true));
    assert_eq!(song.cables[0].kind, CableKind::Audio { from_port: 0, to_port: 0, gain: 1.0, pan: 0.0 });
    assert_eq!(song.patterns[0].to_text(TextForm::Sparse), "00: C-5 01 | 80~\n04: ===\n");
    assert_eq!((song.samples[0].root, song.samples[0].rate), (60, 48_000));
    assert_eq!(song.tempo(), 125.0);
}

#[test]
fn a_file_that_is_no_song_or_cannot_be_understood_is_refused() {
    let error = |text: &str| from_text(text, None).unwrap_err();
    assert!(matches!(error("RIFF...."), FileError::NotASong(_)));
    assert!(matches!(error("{\"title\": \"x\"}"), FileError::NotASong(_)));
    assert!(matches!(error("{\"format\": \"1\"}"), FileError::NotASong(_)));
    assert!(matches!(error("{\"format\": 0}"), FileError::NotASong(_)));
    // Even if nothing else in it can be understood.
    assert!(matches!(error("{\"format\": 2, \"machines\": 5}"), FileError::TooNew { format: 2 }));
    assert!(matches!(error("{\"format\": 99999999999, \"lpb\": \"four\"}"), FileError::TooNew { format: u32::MAX }));
}

#[test]
fn what_no_part_of_a_song_asks_for_is_counted_and_the_first_is_named() {
    for song in [Song::new(), small().song, rich()] {
        assert_eq!(read(&to_text(&song, None)).unknown, Unknown::default(), "what this Hum writes it knows");
    }
    let text = to_text(&small().song, None);
    let with = |after: &str, more: &str| {
        assert!(text.contains(after), "{after}");
        text.replacen(after, &format!("{after}{more}"), 1)
    };
    for (after, more, place) in [
        ("{", "\"mood\": {\"title\": [1, 2]}, ", "\"mood\""),
        ("{\"id\": 1, \"name\": \"Tempo\", ", "\"mutted\": true, ", "\"mutted\" in machines 1, params 2"),
        ("{\"audio\": {", "\"gian\": 0.5, ", "\"gian\" in cables 1, kind"),
        ("{\"param\": {", "\"curve\": null, ", "\"curve\" in patterns 1, tracks 1, columns 3"),
        ("{\"id\": 7, ", "\"color\": 3, ", "\"color\" in lanes 1, clips 1"),
    ] {
        let loaded = read(&with(after, more));
        assert_eq!(loaded.unknown, Unknown { keys: 1, first: Some(place.to_owned()), format: None });
        assert_eq!((loaded.song, loaded.repairs), (small().song, vec![]), "all else is as it was");
    }
    let two = with("{", "\"mood\": 1, ").replacen("\"next_id\"", "\"one\\nmore\": 2, \"next_id\"", 1);
    let unknown = read(&two).unknown;
    assert_eq!(unknown.to_string(), "2 keys of the file are not known here (the first: \"mood\")");
}

#[test]
fn a_song_of_a_later_format_opens_if_it_can_be_read_and_the_format_is_told() {
    let text = to_text(&small().song, None).replacen("\"format\": 1", "\"format\": 2, \"mood\": 1", 1);
    let loaded = read(&text);
    assert_eq!((loaded.song.format, &loaded.unknown.format), (FORMAT, &Some(2)));
    let told = "the file was written by a newer Hum (format 2, this one knows 1); 1 key of the file is not known here: \"mood\"";
    assert_eq!(loaded.unknown.to_string(), told);
}

#[test]
fn an_error_in_the_file_names_its_place() {
    let place = |text: &str| match from_text(text, None).unwrap_err() {
        FileError::Broken { line, column, message } => (line, column, message),
        other => panic!("{other}"),
    };
    let (line, column, message) = place("{\"format\": 1,\n \"lpb\": \"four\"\n}");
    assert_eq!((line, column), (2, 14), "{message}");
    assert!(message.contains("expected u8") && !message.contains("line"), "{message}");
    let (line, _, _) = place("{\"format\": 1,\n \"title\": \"a\"\n \"lpb\": 4}");
    assert_eq!(line, 3);
    let text = to_text(&small().song, None);
    let (line, _, message) = place(&text.replace("04: G-3", "04: H-3"));
    assert!(message.contains("pattern 5 \"A\", cells: line 2, column 5: \"H-3\" is not a note"), "{message}");
    let end = text.lines().position(|line| line.contains("0F: ")).unwrap() + 3;
    assert_eq!(line, end + 1, "right behind the pattern");
    let (_, _, message) = place(&text.replace("\"rows\": 16", "\"rows\": 4000000000"));
    assert!(message.contains("a pattern has 1 to 65536"), "{message}");
}

#[test]
fn what_is_broken_in_the_song_is_whole_in_the_file() {
    let mut song = small().song;
    let mut fixed = song.clone();
    Arc::make_mut(&mut song.patterns[0]).tracks[0].columns.truncate(2);
    song.cables[0].kind = CableKind::Audio { from_port: 0, to_port: 0, gain: f32::NAN, pan: 0.0 };
    song.machines.retain(|machine| machine.name != "Echo");
    let loaded = read(&to_text(&song, None));
    assert_eq!(loaded.repairs, []);
    fixed = {
        let mut song = fixed;
        song.edit_pattern(song.patterns[0].id, |pattern| pattern.remove_column(0, 2)).unwrap();
        song.remove_machine(MachineId(3)).unwrap();
        song
    };
    assert_eq!(loaded.song, fixed);
}

#[test]
fn samples_inside_the_songs_folder_are_named_from_there() {
    let folder = Folder::new("samples");
    let mut song = Song::new();
    let inside = folder.0.join("samples/a b.wav");
    for file in [inside.to_str().unwrap(), "/elsewhere/b.wav", "samples/c.wav"] {
        song.add_sample("", file, 1, 48_000, 1).unwrap();
    }
    let tricky = format!("{}/../d.wav", folder.0.display());
    song.add_sample("", &tricky, 1, 48_000, 1).unwrap();
    let path = folder.0.join(FILE_NAME);
    save(&song, &path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    for file in ["\"samples/a b.wav\"", "\"/elsewhere/b.wav\"", "\"samples/c.wav\"", tricky.as_str()] {
        assert!(text.contains(file), "{file} is not in {text}");
    }
    let loaded = load(&path).unwrap().song;
    let expected = [inside.clone(), "/elsewhere/b.wav".into(), folder.0.join("samples/c.wav"), tricky.into()];
    assert_eq!(loaded.samples.iter().map(|sample| PathBuf::from(&sample.file)).collect::<Vec<_>>(), expected);

    std::fs::create_dir(folder.0.join("samples")).unwrap();
    std::fs::write(&inside, b"x").unwrap();
    let missing = missing_samples(&loaded, &folder.0);
    let ids: Vec<_> = loaded.samples[1..].iter().map(|sample| sample.id).collect();
    assert_eq!(missing.iter().map(|(id, _)| *id).collect::<Vec<_>>(), ids);
    assert_eq!(missing[1].1, folder.0.join("samples/c.wav"));
    assert_eq!(missing_samples(&song, &folder.0).len(), 3, "also with a name from the folder");
}

#[test]
fn saving_replaces_the_old_file_whole_and_leaves_nothing_else_behind() {
    let folder = Folder::new("replace");
    let path = folder.0.join("my song.hum");
    save(&rich(), &path).unwrap();
    save(&small().song, &path).unwrap();
    assert_eq!(load(&path).unwrap().song, small().song);
    let link = folder.0.join("link.hum");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    save(&rich(), &link).unwrap();
    assert!(link.is_symlink());
    assert_eq!(load(&path).unwrap().song, rich());
    let mut names: Vec<_> = std::fs::read_dir(&folder.0).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names, ["link.hum", "my song.hum"]);
}

#[test]
fn a_save_that_fails_says_so_and_leaves_the_place_as_it_was() {
    let folder = Folder::new("fails");
    let error = save(&Song::new(), &folder.0.join("none/song.hum")).unwrap_err();
    assert!(matches!(&error, FileError::Io { .. }));
    assert!(error.to_string().contains("none/song.hum"), "{error}");
    // A folder in the place of the file: the new file is written, but cannot take its place.
    let taken = folder.0.join("taken.hum");
    std::fs::create_dir(&taken).unwrap();
    std::fs::write(taken.join("x"), b"x").unwrap();
    assert!(save(&Song::new(), &taken).is_err());
    assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 1, "the new file is taken away again");
    let error = load(Path::new("/nowhere/song.hum")).unwrap_err();
    assert!(error.to_string().starts_with("cannot open \"/nowhere/song.hum\""), "{error}");
}

#[test]
fn only_an_ordinary_file_of_a_sensible_size_is_read_as_a_song() {
    let folder = Folder::new("odd");
    let refused = |path: &Path, why: &str| {
        let error = load(path).unwrap_err().to_string();
        assert!(error.ends_with(why), "{error}");
    };
    refused(Path::new("/dev/null"), "this is no ordinary file");
    refused(&folder.0, "this is no ordinary file");
    // With a hole in it, so that it takes no room.
    let large = folder.0.join("large.hum");
    std::fs::File::create(&large).unwrap().set_len((1 << 30) + 1).unwrap();
    refused(&large, "it is too large for a song");
    // One would wait at a pipe for ever, so another thread asks.
    let pipe = folder.0.join("pipe.hum");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let (say, said) = std::sync::mpsc::channel();
    std::thread::spawn(move || say.send(load(&pipe).map(|_| ()).unwrap_err().to_string()));
    let error = said.recv_timeout(std::time::Duration::from_secs(10)).expect("nothing waits");
    assert!(error.ends_with("this is no ordinary file"), "{error}");
    // A link to a song is a song.
    let (song, link) = (folder.0.join("song.hum"), folder.0.join("link.hum"));
    save(&small().song, &song).unwrap();
    std::os::unix::fs::symlink(&song, &link).unwrap();
    assert_eq!(load(&link).unwrap().song, load(&song).unwrap().song);
}

/// A song with patterns of these numbers of rows and note columns.
fn crowded(patterns: &[(u32, usize)]) -> String {
    let pattern = |(i, (rows, columns)): (usize, &(u32, usize))| {
        let columns = vec!["{\"notes\":{}}"; *columns].join(",");
        format!("{{\"id\":{},\"name\":\"P{i}\",\"rows\":{rows},\"tracks\":[{{\"name\":\"T\",\"columns\":[{columns}]}}]}}", i + 10)
    };
    let patterns: Vec<String> = patterns.iter().enumerate().map(pattern).collect();
    format!("{{\"format\":1,\"patterns\":[{}]}}", patterns.join(","))
}

#[test]
fn a_small_file_that_asks_for_endless_cells_is_refused_before_they_are_made() {
    assert_eq!(read(&crowded(&[(64, 3), (65_536, 2)])).song.patterns.len(), 2);
    // Without the song: it would fill the disk with its cells if the test failed.
    let refused = |text: &str| from_text(text, None).map(|_| "it was read").unwrap_err().to_string();
    // Just above what one pattern holds, and just above what they hold together.
    let why = refused(&crowded(&[(64, 1), (65_536, 257)]));
    assert!(why.contains("\"P1\"") && why.contains("257 columns") && why.contains("65536 rows"), "{why}");
    let why = refused(&crowded(&[(65_536, 206); 5]));
    assert!(why.contains("patterns") && why.contains("67502080"), "{why}");
    // What is wrong behind them does not let them through.
    let ending = |end: &str| crowded(&[(65_536, 256); 9]).replace("]}]}]}", &format!("]}}]}}{end}]}}"));
    assert!(refused(&ending(",{\"rows\":\"many\"}")).contains("damaged"));
    assert!(refused(&ending(",{\"rows\":70000}")).contains("together"));
}

#[test]
fn a_song_is_not_written_through_a_link_that_has_the_name_of_an_unfinished_one() {
    let folder = std::env::temp_dir().join(format!("hum-song-part-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (mine, link) = (folder.join("mine"), folder.join(format!(".song.hum.{}.part", std::process::id())));
    std::fs::write(&mine, "the person's").unwrap();
    std::os::unix::fs::symlink(&mine, &link).unwrap();
    save(&Song::new(), &folder.join("song.hum")).unwrap();
    let (kept, whole) = (std::fs::read(&mine).unwrap(), load(&folder.join("song.hum")).is_ok());
    let names = std::fs::read_dir(&folder).unwrap().count();
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(kept == b"the person's" && whole);
    assert_eq!(names, 3, "nothing is left lying around");
}
