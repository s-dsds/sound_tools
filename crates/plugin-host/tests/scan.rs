//! Finding plugins, with real plugin files.

mod common;

use common::{example, fixture, File};
use plugin_host::*;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn child(timeout: Duration) -> ChildScan {
    ChildScan { program: example("scan"), args: vec!["--scan".into()], timeout }
}

const PATIENT: Duration = Duration::from_secs(20);

#[test]
fn the_folders_of_the_variable_come_first_and_none_comes_twice() {
    let system = [PathBuf::from("/home/me/.clap"), PathBuf::from("/usr/lib/clap")];
    assert_eq!(search_paths_from(None, &system), system);
    let paths = search_paths_from(Some(OsStr::new("/mine::/usr/lib/clap:/other")), &system);
    assert_eq!(paths, ["/mine", "/usr/lib/clap", "/other", "/home/me/.clap"].map(PathBuf::from));
}

#[test]
fn the_places_of_the_standard_are_searched() {
    let paths = search_paths();
    assert!(paths.contains(&PathBuf::from("/usr/lib/clap")));
    assert!(paths.contains(&PathBuf::from(std::env::var_os("HOME").unwrap()).join(".clap")));
}

#[test]
fn files_are_found_in_folders_within_folders_even_if_a_link_leads_in_a_circle() {
    let file = File::new("b.clap");
    let inner = file.folder.join("maker/more");
    std::fs::create_dir_all(&inner).unwrap();
    for name in ["maker/more/a.clap", "maker/readme.txt", "maker/clap"] {
        std::fs::write(file.folder.join(name), "").unwrap();
    }
    std::os::unix::fs::symlink(&file.folder, inner.join("round")).unwrap();
    std::os::unix::fs::symlink("/nowhere", inner.join("gone.clap")).unwrap();
    let found = find_files(&[file.folder.clone(), file.folder.join("maker"), "/does/not/exist".into()]);
    assert_eq!(found, [file.path.clone(), inner.join("a.clap")]);
}

#[test]
fn an_effect_is_an_effect_whatever_ports_it_has() {
    assert_eq!(Kind::from_features(&["audio-effect", "glitch"]), Kind::Effect);
    assert_eq!(Kind::from_features(&["audio-effect", "instrument"]), Kind::Instrument);
    assert_eq!(Kind::from_features(&["note-effect"]), Kind::NoteEffect);
    assert_eq!(Kind::from_features(&["analyzer"]), Kind::Other);
    assert_eq!(Kind::from_features::<&str>(&[]), Kind::Other);
}

fn check(plugins: &[PluginInfo], path: &Path) {
    let [plugin] = plugins else { panic!("one plugin, not {plugins:?}") };
    assert_eq!((plugin.path.as_path(), plugin.id.as_str(), plugin.name.as_str()), (path, fixture::ID, "Fixture"));
    assert_eq!((plugin.vendor.as_str(), plugin.version.as_str()), ("Tests", "1.2.3"));
    assert_eq!(plugin.description, "For the tests of plugin-host.");
    assert_eq!((plugin.features.as_slice(), plugin.kind), (["instrument".to_owned(), "audio-effect".into()].as_slice(), Kind::Instrument));
}

#[test]
fn a_plugin_file_says_what_is_in_it() {
    let file = File::new("fine.clap");
    check(&scan_file(&file.path).unwrap(), &file.path);
}

#[test]
fn a_file_that_is_no_plugin_is_an_error() {
    let file = File::new("fine.clap");
    let text = file.folder.join("text.clap");
    std::fs::write(&text, "not a library").unwrap();
    assert!(matches!(scan_file(&text), Err(Error::File(_))));
    assert!(matches!(child(PATIENT).scan(&text), Err(Error::File(_))));
    assert!(matches!(scan_file(Path::new("/nowhere.clap")), Err(Error::File(_))));
}

#[test]
fn a_child_process_scans_a_file_and_passes_on_what_it_found() {
    let file = File::new("fine, with a space.clap");
    check(&child(PATIENT).scan(&file.path).unwrap(), &file.path);
}

#[test]
fn a_plugin_that_prints_a_lot_while_it_is_scanned_does_not_get_in_the_way() {
    let file = File::new("chatter.clap");
    check(&child(PATIENT).scan(&file.path).unwrap(), &file.path);
}

#[test]
fn a_plugin_that_crashes_while_it_is_scanned_takes_only_the_child_along() {
    let file = File::new("crash.clap");
    let error = child(PATIENT).scan(&file.path).unwrap_err();
    assert!(matches!(&error, Error::Child(why) if why.contains("signal")), "{error:?}");
}

#[test]
fn a_plugin_that_hangs_while_it_is_scanned_is_given_up() {
    let file = File::new("hang.clap");
    let begun = Instant::now();
    assert_eq!(child(Duration::from_millis(300)).scan(&file.path), Err(Error::TimedOut));
    assert!(begun.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_program_that_is_not_there_is_an_error() {
    let scan = ChildScan { program: "/nowhere/scan".into(), ..child(PATIENT) };
    assert!(matches!(scan.scan(Path::new("/x.clap")), Err(Error::Child(_))));
    let scan = ChildScan { program: "/bin/true".into(), ..child(PATIENT) };
    assert!(matches!(scan.scan(Path::new("/x.clap")), Err(Error::Child(_))));
}

#[test]
fn the_catalog_scans_only_what_is_new_or_has_changed() {
    let (fine, crash) = (File::new("fine.clap"), File::new("crash.clap"));
    let files = [fine.path.clone(), crash.path.clone()];
    let mut catalog = Catalog::new();
    let scan = |path: &Path| child(PATIENT).scan(path);
    assert_eq!(catalog.update(&files, scan), 2);
    check(&catalog.plugins().cloned().collect::<Vec<_>>(), &fine.path);
    let failures: Vec<_> = catalog.failures().map(|(path, _)| path).collect();
    assert_eq!(failures, [crash.path.as_path()], "a failure is remembered");

    let saved = fine.folder.join("catalog.json");
    catalog.save(&saved).unwrap();
    let mut catalog = Catalog::load(&saved).unwrap();
    assert_eq!(catalog.update(&files, |path| panic!("{path:?} has not changed")), 0);
    assert_eq!(catalog.find(fixture::ID).unwrap().path, fine.path);

    let new = std::fs::File::options().append(true).open(&fine.path).unwrap();
    new.set_modified(std::time::SystemTime::now() + Duration::from_secs(5)).unwrap();
    let mut scanned = Vec::new();
    catalog.update(&files, |path| {
        scanned.push(path.to_owned());
        scan(path)
    });
    assert_eq!(scanned, [fine.path.clone()]);

    catalog.forget(&crash.path);
    assert_eq!(catalog.update(&files, scan), 1, "a second chance");
    assert_eq!(catalog.update(&files[1..], scan), 0);
    assert_eq!(catalog.plugins().count(), 0, "a file that is gone is forgotten");
}

#[test]
fn a_catalog_that_cannot_be_read_is_an_error_and_not_a_panic() {
    let file = File::new("fine.clap");
    let saved = file.folder.join("catalog.json");
    assert!(matches!(Catalog::load(&saved), Err(Error::Catalog(_))));
    for text in ["", "{}", "{\"version\": 99, \"files\": []}"] {
        std::fs::write(&saved, text).unwrap();
        assert!(matches!(Catalog::load(&saved), Err(Error::Catalog(_))), "{text}");
    }
}
