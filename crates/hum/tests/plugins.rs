//! `hum plugins`: what is found where, and what is wrong with files that hold no plugin.

mod common;

use common::{finish, plugins, Home};

#[test]
fn every_plugin_is_listed_with_its_kind_id_file_and_ports() {
    let home = Home::new();
    let folder = plugins::folder().display().to_string();
    let list = home.hum(&["plugins", "--plugins", &folder]).well();
    let wanted = format!(
        "Dubwise (effect)\n    clap com.dsds.dubwise  {folder}/Dubwise.clap\n    sound in: Main; sound out: Main\n\
         Upright (instrument)\n    clap com.dsds.upright  {folder}/Upright.clap\n    sound out: Main; notes in: Notes\n\n\
         2 plugins in {folder}\n"
    );
    assert_eq!(list, wanted);
}

#[test]
fn a_file_that_holds_no_plugin_is_named_with_the_reason() {
    let home = Home::new();
    home.write("no-plugins/Broken.clap", "nothing of the kind");
    let list = home.hum(&["plugins"]).well();
    assert!(list.starts_with(&format!("No plugins in {}\n\nFiles that could not be used:\n", home.path("no-plugins").display())), "{list}");
    assert!(list.contains("Broken.clap: the plugin file could not be loaded"), "{list}");
}

#[test]
fn a_file_that_failed_before_is_looked_into_again() {
    let home = Home::new();
    let folder = plugins::folder().display().to_string();
    assert!(home.hum(&["plugins", "--plugins", &folder]).well().contains("2 plugins in"));
    // As if one of them had failed the first time, because a library was missing or the disk was slow.
    let list = std::fs::read_dir(home.path("cache/hum")).unwrap().map(|file| file.unwrap().path());
    let list = list.into_iter().find(|file| file.extension().is_some_and(|extension| extension == "json")).unwrap();
    let mut known: serde_json::Value = serde_json::from_slice(&std::fs::read(&list).unwrap()).unwrap();
    known["files"][0][1]["found"] = serde_json::json!({"Err": "it took too long"});
    std::fs::write(&list, known.to_string()).unwrap();
    let told = home.hum(&["plugins", "--plugins", &folder]).well();
    assert!(told.contains("2 plugins in") && !told.contains("too long"), "{told}");
}

#[test]
fn folders_on_the_command_line_come_before_the_variable_and_that_before_the_settings() {
    let home = Home::new();
    let count = |command: &mut std::process::Command| finish(command, "").out.matches("clap com.dsds.").count();
    std::fs::create_dir_all(home.path("config/hum")).unwrap();
    home.write("config/hum/settings", format!("plugin_folder = {}\n", plugins::folder().display()));
    let none = home.path("no-plugins");
    assert_eq!(count(home.command().arg("plugins").env_remove("HUM_PLUGINS")), 2, "the settings count when nothing else is said");
    assert_eq!(count(home.command().arg("plugins")), 0, "the variable names a folder without plugins");
    assert_eq!(count(home.with_plugins().arg("plugins")), 2);
    assert_eq!(count(home.with_plugins().args(["plugins", "--plugins"]).arg(none)), 0);
}

#[test]
fn a_folder_that_is_not_there_is_said_to_be_missing() {
    let list = Home::new().hum(&["plugins", "--plugins", "no-plugin"]);
    assert_eq!(list.code, 0);
    assert_eq!(list.err, "note: there is no folder \"no-plugin\" to look for plugins in.\n");
}
