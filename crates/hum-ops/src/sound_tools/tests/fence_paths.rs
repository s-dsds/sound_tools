//! Names, links and what a refusal tells: that the fence is asked before the disk is, and that nobody walks around it.

use super::fence::{asked, denied, far_away, guarded, names_in, person, with_bass};
use super::*;
use std::os::unix::fs::symlink;
use std::path::Path;

#[test]
fn a_song_that_the_person_opened_through_a_link_to_another_folder_is_saved_by_the_person_alone() {
    let folder = Folder::new();
    let mut ws = guarded(&folder);
    person(&mut ws, Deed::SaveSong(Some(folder.join("album/song.hum"))));
    person(&mut ws, Deed::SaveSong(Some(folder.join("dub/near.hum"))));
    symlink("../album/song.hum", folder.join("dub/far-link.hum")).unwrap();
    symlink("near.hum", folder.join("dub/near-link.hum")).unwrap();
    person(&mut ws, Deed::OpenSong(folder.join("dub/far-link.hum")));
    asked(&mut ws, "song_set", json!({"title": "Changed"}));
    let before = fs::read(folder.join("album/song.hum")).unwrap();
    for arguments in [json!({}), json!({"path": "far-link"}), json!({"path": folder.join("dub/far-link.hum"), "overwrite": true})] {
        let why = denied(&mut ws, "song_save", arguments);
        assert!(why.contains("The user can save it in Hum"), "{why}");
    }
    assert!(fs::read(folder.join("album/song.hum")).unwrap() == before);
    asked(&mut ws, "song_save", json!({"path": "mine"}));
    // The person writes through it, and a link that stays in its folder hides nothing.
    person(&mut ws, Deed::OpenSong(folder.join("dub/far-link.hum")));
    call(&mut ws, "song_set", json!({"title": "By hand"}));
    person(&mut ws, Deed::SaveSong(None));
    assert!(folder.join("dub/far-link.hum").is_symlink());
    assert_eq!(hum_song::load(&folder.join("album/song.hum")).unwrap().song.title, "By hand");
    person(&mut ws, Deed::OpenSong(folder.join("dub/near-link.hum")));
    asked(&mut ws, "song_save", json!({}));
}

#[test]
fn what_is_refused_outside_is_told_in_the_words_it_was_asked_in_and_not_whether_it_is_there() {
    let folder = Folder::new();
    let mut ws = guarded(&folder);
    person(&mut ws, Deed::SaveSong(Some(folder.join("dub/song.hum"))));
    fs::create_dir_all(folder.join("away/is")).unwrap();
    fs::create_dir_all(folder.join("dub/set")).unwrap();
    fs::copy(folder.join("dub/song.hum"), folder.join("dub/set/song.hum")).unwrap();
    fs::write(folder.join("away/file"), "made up").unwrap();
    symlink(folder.join("away/is"), folder.join("dub/to-is")).unwrap();
    symlink(folder.join("away/no"), folder.join("dub/to-no")).unwrap();
    symlink(folder.join("away/file"), folder.join("dub/to-file.hum")).unwrap();
    symlink(folder.join("away/no"), folder.join("dub/to-none.hum")).unwrap();
    let whole = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    for (is, no) in [
        (whole("away/is"), whole("away/no")),
        (whole("away/file"), whole("away/no")),
        (whole("away/is/"), whole("away/no/")),
        ("../away/is".into(), "../away/no".into()),
        ("to-is".into(), "to-no".into()),
        ("to-is/x".into(), "to-no/x".into()),
        ("to-file.hum".into(), "to-none.hum".into()),
        // Through a place outside and back again.
        (whole("away/is/../../dub/set"), whole("away/no/../../dub/set")),
        ("../away/is/../../dub/set".into(), "../away/no/../../dub/set".into()),
    ] {
        for tool in ["song_open", "song_save"] {
            let told = [&is, &no].map(|name| denied(&mut ws, tool, json!({"path": name})));
            assert!(told[0].contains(&format!("not at \"{is}\"")) || !is.starts_with('/'), "{}", told[0]);
            assert_eq!(told[0].replace(&is, "X").replace(&whole("dub/to-file.hum"), "X"), told[1].replace(&no, "X").replace(&whole("dub/to-none.hum"), "X"));
        }
    }
    for back in [whole("away/is/../../sounds/Kick.wav"), whole("away/no/../../sounds/Kick.wav"), whole("sounds/.private/../Kick.wav")] {
        assert!(denied(&mut ws, "sample_load", json!({"files": [back]})).contains("is outside the folders"));
    }
    for name in ["set", "set/", "set/song", "set/../set", "../dub/set", "./set/song.hum"] {
        asked(&mut ws, "song_open", json!({"path": whole("dub/set")}));
        person(&mut ws, Deed::OpenSong(folder.join("dub/song.hum")));
        asked(&mut ws, "song_open", json!({"path": name}));
        person(&mut ws, Deed::OpenSong(folder.join("dub/song.hum")));
    }
}

/// What is wrong with such a file would tell what is in it.
#[test]
fn a_link_with_the_name_of_a_song_is_opened_only_if_it_leads_to_one() {
    let folder = Folder::new();
    let mut ws = guarded(&folder);
    person(&mut ws, Deed::SaveSong(Some(folder.join("dub/song.hum"))));
    fs::write(folder.join("dub/app.json"), r#"{"format": 1, "lpb": "made-up-secret"}"#).unwrap();
    fs::write(folder.join("dub/plain.txt"), "a secret").unwrap();
    for (to, link) in [("app.json", "one"), ("plain.txt", "two"), ("gone.json", "three"), ("song.hum", "four")] {
        symlink(to, folder.join("dub").join(link).with_extension("hum")).unwrap();
    }
    let told = ["one", "two", "three"].map(|name| denied(&mut ws, "song_open", json!({"path": name})).replace(name, "X"));
    assert!(!told[0].contains("secret") && told[0] == told[1] && told[1] == told[2], "{told:?}");
    asked(&mut ws, "song_open", json!({"path": "four"}));
}

#[test]
fn a_song_that_names_a_sound_of_another_song_in_the_folder_for_songs_does_not_open_it() {
    let folder = Folder::new();
    let mut ws = guarded(&folder);
    ws.places.cache = Some(folder.join("cache"));
    for private in ["data/songs/other-samples", "cache/unsaved-1"] {
        fs::create_dir_all(folder.join(private)).unwrap();
        let take = folder.wav(&format!("{private}/Take.wav"), &sine(300.0, -6.0, 0.1)).to_str().unwrap().to_owned();
        person(&mut ws, Deed::NewSong);
        ws.edit("Names it", |song| Ok(_ = song.add_sample("Mine", &take, 4800, 48_000, 2)?)).unwrap();
        // Also where the song itself lies in that folder.
        for home in ["dub/song.hum", "data/songs/one.hum"] {
            fs::create_dir_all(folder.join(home).parent().unwrap()).unwrap();
            hum_song::save(ws.song(), &folder.join(home)).unwrap();
            person(&mut ws, Deed::OpenSong(folder.join(home)));
            for (tool, arguments) in [("sample_read", json!({"sample": "Mine"})), ("sample_edit", json!({"sample": "Mine", "op": "copy", "as": "Got"}))] {
                let why = denied(&mut ws, tool, arguments);
                assert!(why.contains("outside"), "{why}");
            }
            asked(&mut ws, "song_save", json!({}));
            assert!(!pool::sounds_folder(&folder.join(home)).exists(), "nothing was brought along");
        }
    }
}

#[test]
fn undo_leads_back_to_every_folder_that_the_song_had_for_its_sounds() {
    let folder = Folder::new();
    let mut ws = guarded(&folder);
    ws.places.cache = Some(folder.join("cache"));
    asked(&mut ws, "sample_load", json!({"files": ["Kick.wav"]}));
    asked(&mut ws, "song_save", json!({"path": "one"}));
    asked(&mut ws, "song_save", json!({"path": "far/two"}));
    // By the person as well, and to where an assistant has no business.
    person(&mut ws, Deed::SaveSong(Some(folder.join("away/three.hum"))));
    person(&mut ws, Deed::SaveSong(Some(folder.join("dub/four.hum"))));
    let mut folders = Vec::new();
    loop {
        asked(&mut ws, "sample_read", json!({"sample": "Kick"}));
        folders.push(Path::new(&ws.song().samples[0].file).parent().unwrap().to_owned());
        ws.undo();
        if ws.song().samples.is_empty() {
            break;
        }
    }
    folders.dedup();
    assert_eq!(folders.len(), 5, "{folders:?}");
    // They were that song's. The next one has a history of its own.
    let gone = folder.join("away/three-samples/Kick.wav").to_str().unwrap().to_owned();
    person(&mut ws, Deed::NewSong);
    ws.edit("Names it", |song| Ok(_ = song.add_sample("Mine", &gone, 100, 48_000, 2)?)).unwrap();
    denied(&mut ws, "sample_read", json!({"sample": "Mine"}));
}
