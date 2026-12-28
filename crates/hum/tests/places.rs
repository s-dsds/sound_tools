//! The person at the command line may name any place; an assistant at the other end of `hum mcp` may not.

mod common;

use common::assistant::Assistant;
use common::{files_in, song, Home};
use hum::remote::{table, toolbox, Remote};
use hum_link::Fake;
use hum_mcp::Server;
use hum_ops::Workspace;
use serde_json::{json, Value};
use std::path::PathBuf;

/// The same calls for both: each reads or writes a file far from the folder that Hum is started in, or in it.
fn attempts(home: &Home, away: &Home) -> Vec<(&'static str, Value)> {
    std::fs::create_dir_all(home.path("notes")).unwrap();
    std::fs::create_dir_all(away.path("songs")).unwrap();
    let (near, far) = (home.write("notes/key.txt", "word for word"), away.write("key.txt", "word for word"));
    std::os::unix::fs::symlink(&away.0, home.path("way")).unwrap();
    let line = |file: &str| json!({"text": format!("sample K file=\"{file}\" frames=100")});
    vec![
        ("sample_load", json!({"files": ["notes/key.txt"], "raw": true})),
        ("sample_load", json!({"files": [near], "raw": true})),
        ("song_build", line("notes/key.txt")),
        ("song_build", line(far.to_str().unwrap())),
        ("song_build", line("way/key.txt")),
        ("song_save", json!({"path": away.path("songs/one")})),
        ("song_save", json!({"path": away.path("songs/one"), "overwrite": true})),
        ("song_save", json!({"path": "way/songs/../two"})),
        ("song_save", json!({"path": "three\nline"})),
        ("song_open", json!({"path": away.path("songs/one.hum")})),
        ("song_open", json!({"path": "way/songs/one"})),
    ]
}

#[test]
fn the_person_calls_and_runs_what_an_assistant_is_refused() {
    let (home, away) = (Home::new(), Home::new());
    let all = attempts(&home, &away);
    for (tool, arguments) in &all {
        home.hum(&["call", tool, &arguments.to_string()]).well();
    }
    assert!(away.path("songs/one.hum").is_file() && away.path("two.hum").is_file());
    let script: String = all.iter().map(|(tool, arguments)| format!("@{tool} {arguments}\n")).collect();
    home.write("all.txt", script.replace("\"path\":", "\"overwrite\":true,\"path\":").replace("@song_open {\"overwrite\":true,", "@song_open {"));
    let told = home.hum(&["run", "all.txt"]);
    assert!(told.code == 0 && told.out.ends_with("11 calls, all went well.\n"), "{told:?}");
}

#[test]
fn an_assistant_is_refused_all_of_it_and_leaves_nothing_behind() {
    let (home, away) = (Home::new(), Home::new());
    song::small(&away);
    let all = attempts(&home, &away);
    let (socket, toolbox) = (home.path("run/hum/mcp.sock"), toolbox());
    let (mut server, table) = (Server::open(&socket).unwrap(), table(&toolbox));
    let mut ws = Workspace::new(Box::new(Fake::with_plugins()));
    // As the window would be if somebody had named the folder it was started in.
    let _sounds = hum::pieces::settle_window(&mut ws, Some(home.path("data/hum/songs")));
    let before = (files_in(&home.0), files_in(&away.0));
    let mut assistant = Assistant::start(&home, &[]);
    for (id, (tool, arguments)) in (2u32..).zip(all) {
        let params = json!({"name": tool, "arguments": arguments});
        assistant.send(json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params}));
        let answer = assistant.answer(&mut || _ = server.poll(&mut Remote { table: &table, toolbox: &toolbox, ws: &mut ws }))["result"].clone();
        assert_eq!(answer["isError"], true, "{tool} {arguments}: {answer}");
        assert!(!answer.to_string().contains("word for word"), "{answer}");
    }
    assistant.close();
    assert_eq!((files_in(&home.0), files_in(&away.0)), before);
    assert_eq!((ws.revision(), ws.path), (1, None::<PathBuf>));
}

#[test]
fn a_device_is_read_by_nobody() {
    let home = Home::new();
    for (tool, arguments) in [
        ("song_open", json!({"path": "/dev/null"})),
        ("song_build", json!({"text": "sample K file=\"/dev/null\""})),
    ] {
        let told = home.hum(&["call", tool, &arguments.to_string()]);
        assert!(told.code == 1 && told.err.contains("this is no ordinary file"), "{told:?}");
    }
}
