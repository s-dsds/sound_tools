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
