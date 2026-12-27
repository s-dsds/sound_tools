//! The server inside the running Hum, spoken to directly over its socket.

mod common;

use common::{call, next, text_of, wait, Demo, Folder, Line};
use hum_mcp::Server;
use serde_json::json;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Instant;

fn mode(path: &std::path::Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn only_the_user_can_reach_the_socket_and_it_goes_away_with_the_server() {
    let folder = Folder::new();
    let server = Server::open(&folder.socket()).unwrap();
    assert_eq!(mode(&folder.socket()), 0o600);
    assert_eq!(mode(folder.socket().parent().unwrap()), 0o700);
    drop(server);
    assert!(!folder.socket().exists());
}

#[test]
fn a_folder_that_was_open_to_others_is_closed() {
    let folder = Folder::new();
    let inner = folder.socket().parent().unwrap().to_path_buf();
    fs::create_dir(&inner).unwrap();
    fs::set_permissions(&inner, fs::Permissions::from_mode(0o755)).unwrap();
    let _server = Server::open(&folder.socket()).unwrap();
    assert_eq!(mode(&inner), 0o700);
}

#[test]
fn the_socket_of_a_crashed_hum_is_replaced() {
    let folder = Folder::new();
    fs::create_dir(folder.socket().parent().unwrap()).unwrap();
    drop(UnixListener::bind(folder.socket()).unwrap());
    assert!(folder.socket().exists(), "the test needs a dead socket");
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut line = Line::greeted(&folder.socket());
    assert_eq!(next(&mut line, &mut server, &mut tools), json!({"hum": {"version": hum_mcp::VERSION}}));
}

#[test]
fn a_socket_in_use_is_refused_and_left_alone() {
    let folder = Folder::new();
    let first = Server::open(&folder.socket()).unwrap();
    let refused = Server::open(&folder.socket()).err().unwrap();
    assert!(refused.contains("Another Hum"), "{refused}");
    UnixStream::connect(folder.socket()).unwrap();
    drop(first);
    Server::open(&folder.socket()).unwrap();

    // Also one that knows nothing of our lock file.
    let other = Folder::new();
    fs::create_dir(other.socket().parent().unwrap()).unwrap();
    let _live = UnixListener::bind(other.socket()).unwrap();
    assert!(Server::open(&other.socket()).err().unwrap().contains("Another Hum"));
    UnixStream::connect(other.socket()).unwrap();
}

#[test]
fn a_file_of_the_user_in_the_way_is_not_removed() {
    let folder = Folder::new();
    fs::create_dir(folder.socket().parent().unwrap()).unwrap();
    fs::write(folder.socket(), "a poem").unwrap();
    assert!(Server::open(&folder.socket()).is_err());
    assert_eq!(fs::read_to_string(folder.socket()).unwrap(), "a poem");
}

#[test]
fn a_socket_that_took_our_place_is_not_removed_with_us() {
    let folder = Folder::new();
    let server = Server::open(&folder.socket()).unwrap();
    // Kept under another name, so that the new file cannot get the old one's number.
    fs::rename(folder.socket(), folder.0.join("old")).unwrap();
    let _other = UnixListener::bind(folder.socket()).unwrap();
    drop(server);
    assert!(folder.socket().exists());
}

#[test]
fn a_place_that_cannot_be_is_an_error_and_no_panic() {
    let folder = Folder::new();
    for path in [
        folder.0.join("no/such/mcp.sock"),
        folder.0.join("x".repeat(200)).join("mcp.sock"),
        "mcp.sock".into(),
        "/".into(),
        "/proc/hum/mcp.sock".into(),
    ] {
        assert!(Server::open(&path).is_err(), "{path:?}");
    }
}

#[test]
fn a_call_over_the_socket_is_counted_and_answered() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    assert_eq!(server.poll(&mut tools), 0);
    let mut line = Line::greeted(&folder.socket());
    line.send(&call(1, "echo", json!({"text": "one"})));
    line.send(&call(2, "echo", json!({"text": "two"})));
    let calls = wait("both calls", || {
        let calls = server.poll(&mut tools);
        assert!(calls <= 1, "one call for each connection in one frame");
        (tools.log.len() == 2).then_some(calls)
    });
    assert_eq!(calls, 1);
    assert_eq!(server.clients(), 1);
    line.next().unwrap();
    assert_eq!(text_of(&line.next().unwrap()), "one");
    assert_eq!(text_of(&line.next().unwrap()), "two");
}

#[test]
fn thirty_calls_at_once_are_all_carried_out_in_order() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut line = Line::greeted(&folder.socket());
    for id in 0..30 {
        line.send(&call(id, "echo", json!({"text": id.to_string()})));
    }
    next(&mut line, &mut server, &mut tools);
    for id in 0..30 {
        let answer = next(&mut line, &mut server, &mut tools);
        assert_eq!((&answer["id"], text_of(&answer)), (&json!(id), id.to_string().as_str()));
    }
}

#[test]
fn a_cancellation_right_behind_a_call_that_still_waits_stops_it() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut line = Line::greeted(&folder.socket());
    line.send(&call(1, "echo", json!({})));
    line.send(&call(2, "fail", json!({})));
    line.send(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 2}}));
    line.send(&call(3, "echo", json!({})));
    let ids: Vec<_> = (0..3).map(|_| next(&mut line, &mut server, &mut tools)["id"].clone()).collect();
    assert_eq!(ids, [json!(null), json!(1), json!(3)], "the greeting and two answers");
    assert_eq!(tools.log, ["echo", "echo"]);
}

#[test]
fn a_client_that_leaves_takes_its_waiting_calls_with_it() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut line = Line::greeted(&folder.socket());
    line.send(&call(1, "slow", json!({})));
    tools.hold = true;
    wait("the call", || (server.poll(&mut tools) == 1).then_some(()));
    line.send(&call(2, "echo", json!({})));
    drop(line);
    wait("the end", || {
        server.poll(&mut tools);
        (server.clients() == 0).then_some(())
    });
    assert_eq!((tools.cancelled.as_slice(), tools.log.len()), ([1].as_slice(), 1));
}

#[test]
fn once_the_user_has_given_a_call_up_those_that_wait_behind_it_are_refused_and_later_ones_are_not() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let (mut line, mut other) = (Line::greeted(&folder.socket()), Line::greeted(&folder.socket()));
    line.send(&call(0, "stopped", json!({})));
    (1..4).for_each(|id| line.send(&call(id, "echo", json!({}))));
    other.send(&call("other", "echo", json!({"text": "ok"})));
    // More of them than may wait at a time come in while it goes on, and one is taken back.
    let mut late = Line::new(line.stream.try_clone().unwrap());
    tools.meanwhile.push(Box::new(move || {
        (4..40).for_each(|id| late.send(&call(id, "echo", json!({}))));
        late.send(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 39}}));
    }));
    next(&mut line, &mut server, &mut tools);
    assert_eq!(text_of(&next(&mut line, &mut server, &mut tools)), "Stopped.");
    for id in 1..39 {
        let answer = next(&mut line, &mut server, &mut tools);
        assert_eq!((&answer["id"], &answer["result"]["isError"]), (&json!(id), &json!(true)));
        assert!(text_of(&answer).contains("gave up") && text_of(&answer).contains("Nothing was done"), "{answer}");
    }
    next(&mut other, &mut server, &mut tools);
    assert_eq!(text_of(&next(&mut other, &mut server, &mut tools)), "ok", "somebody else has nothing to do with it");
    line.send(&call(40, "echo", json!({"text": "again"})));
    assert_eq!(text_of(&next(&mut line, &mut server, &mut tools)), "again");
    assert_eq!(tools.log, ["stopped", "echo", "echo"]);
}

#[test]
fn garbage_half_a_line_and_silence_harm_nobody() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut garbage = Line::greeted(&folder.socket());
    garbage.send_raw(b"\x00\xff\xfe garbage {]\n{\"id\":\xff}\nnull\n");
    let mut half = Line::greeted(&folder.socket());
    half.send_raw(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"meth");
    let mut stranger = Line::new(UnixStream::connect(folder.socket()).unwrap());
    stranger.send_raw(b"GET / HTTP/1.1\r\n\r\n");
    let _silent = UnixStream::connect(folder.socket()).unwrap();

    // Among all of them, somebody works.
    let mut good = Line::greeted(&folder.socket());
    next(&mut good, &mut server, &mut tools);
    for id in 0..20 {
        good.send(&call(id, "echo", json!({"text": "ok"})));
        assert_eq!(text_of(&next(&mut good, &mut server, &mut tools)), "ok");
    }
    let codes: Vec<_> = (0..4).map(|_| next(&mut garbage, &mut server, &mut tools)["error"]["code"].clone()).collect();
    assert_eq!(codes, [json!(null), json!(-32700), json!(-32700), json!(-32600)]);
    assert_eq!(half.next().map(|v| v["hum"].is_object()), Some(true));
    assert_eq!(half.next(), None);
    assert!(!half.ended, "half a line may still be finished");
    wait("the stranger to be shown out", || {
        server.poll(&mut tools);
        stranger.fetch();
        stranger.ended.then_some(())
    });
}

#[test]
fn after_a_line_of_ten_megabytes_the_same_client_goes_on() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut line = Line::greeted(&folder.socket());
    let stream = line.stream.try_clone().unwrap();
    let sender = std::thread::spawn(move || {
        let mut line = Line::new(stream);
        line.send_raw(&vec![b'x'; 10 << 20]);
        line.send_raw(b"\n");
        line.send(&call("after", "echo", json!({"text": "still here"})));
    });
    wait("the sender", || {
        let start = Instant::now();
        server.poll(&mut tools);
        assert!(start.elapsed().as_millis() < 1000, "one poll took {:?}", start.elapsed());
        sender.is_finished().then_some(())
    });
    next(&mut line, &mut server, &mut tools);
    assert_eq!(next(&mut line, &mut server, &mut tools)["error"]["code"], -32600);
    let answer = next(&mut line, &mut server, &mut tools);
    assert_eq!((&answer["id"], text_of(&answer)), (&json!("after"), "still here"));
}

#[test]
fn a_client_that_never_reads_does_not_fill_the_memory_or_stop_the_others() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut deaf = Line::greeted(&folder.socket());
    let big = "x".repeat(100_000);
    let mut written = 0;
    // Our own writes stop when the server stops reading: that is the point.
    let text = format!("{}\n", call(1, "echo", json!({"text": big})));
    deaf.stream.set_nonblocking(true).unwrap();
    for _ in 0..2000 {
        use std::io::Write;
        written += deaf.stream.write(text.as_bytes()).unwrap_or(0);
        server.poll(&mut tools);
    }
    assert!(written < 20 << 20, "took {written} bytes from a client that fetches nothing");
    let mut good = Line::greeted(&folder.socket());
    next(&mut good, &mut server, &mut tools);
    good.send(&call(1, "echo", json!({"text": "ok"})));
    assert_eq!(text_of(&next(&mut good, &mut server, &mut tools)), "ok");
}

#[test]
fn the_seventeenth_client_is_told_that_there_is_no_room() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut lines: Vec<Line> = (0..17).map(|_| Line::greeted(&folder.socket())).collect();
    let mut last = lines.pop().unwrap();
    let greeting = next(&mut last, &mut server, &mut tools);
    assert!(greeting["hum"]["refused"].as_str().unwrap().contains("Too many"));
    server.poll(&mut tools);
    assert_eq!(server.clients(), 16);
}

#[test]
fn another_version_is_greeted_and_sent_away_without_its_call() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut line = Line::new(UnixStream::connect(folder.socket()).unwrap());
    line.send(&json!({"hum": {"version": "99.0"}}));
    line.send(&call(1, "echo", json!({})));
    wait("the end", || {
        server.poll(&mut tools);
        line.fetch();
        line.ended.then_some(())
    });
    assert_eq!(line.next().unwrap()["hum"]["version"], hum_mcp::VERSION);
    assert_eq!(line.next(), None);
    assert!(tools.log.is_empty());
}
