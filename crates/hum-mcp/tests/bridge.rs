//! `hum mcp` as an assistant's program meets it, with a running Hum behind it and without one.

mod common;

use common::{call, next, text_of, wait, Demo, Folder, Line};
use hum_mcp::{serve, Server, Table, MODERN};
use serde_json::{json, Value};
use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::thread::JoinHandle;

/// An assistant's program and the bridge it started.
struct Assistant {
    line: Line,
    bridge: JoinHandle<std::io::Result<()>>,
}

impl Assistant {
    fn start(socket: &Path) -> Assistant {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let (socket, output) = (socket.to_path_buf(), theirs.try_clone().unwrap());
        let bridge = std::thread::spawn(move || serve(theirs, output, &Table::of(&Demo::new()), &socket));
        Assistant { line: Line::new(ours), bridge }
    }

    fn greeted(socket: &Path) -> Assistant {
        let mut assistant = Assistant::start(socket);
        let params = json!({"protocolVersion": "2025-06-18", "capabilities": {}});
        assistant.line.send(&json!({"jsonrpc": "2.0", "id": "i", "method": "initialize", "params": params}));
        assert_eq!(assistant.next()["result"]["protocolVersion"], "2025-06-18");
        assistant.line.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        assistant
    }

    /// The next answer, without anybody else doing anything meanwhile.
    fn next(&mut self) -> Value {
        wait("an answer", || self.line.next())
    }

    fn close(self) {
        self.line.stream.shutdown(std::net::Shutdown::Write).unwrap();
        wait("the bridge to end", || self.bridge.is_finished().then_some(()));
        self.bridge.join().unwrap().unwrap();
    }
}

fn is_failure(answer: &Value) -> bool {
    answer["result"]["isError"] == true
}

#[test]
fn a_client_can_connect_and_list_the_tools_while_hum_is_closed() {
    let folder = Folder::new();
    let mut a = Assistant::greeted(&folder.socket());
    a.line.send(&json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}));
    assert_eq!(a.next(), json!({"jsonrpc": "2.0", "id": 1, "result": {}}));
    a.line.send(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
    assert_eq!(a.next()["result"]["tools"].as_array().unwrap().len(), 7);
    let meta = json!({"io.modelcontextprotocol/protocolVersion": MODERN, "io.modelcontextprotocol/clientCapabilities": {}});
    a.line.send(&json!({"jsonrpc": "2.0", "id": 3, "method": "server/discover", "params": {"_meta": meta}}));
    assert_eq!(a.next()["result"]["supportedVersions"], json!([MODERN]));
    a.line.send_raw(b"nonsense\n");
    assert_eq!(a.next()["error"]["code"], -32700);
    a.close();
}

#[test]
fn a_call_while_hum_is_closed_says_what_the_user_must_do_and_works_once_hum_is_there() {
    let folder = Folder::new();
    let mut a = Assistant::greeted(&folder.socket());
    a.line.send(&call(1, "echo", json!({})));
    let answer = a.next();
    assert!(is_failure(&answer) && answer["id"] == 1);
    assert!(text_of(&answer).contains("Hum is not running") && text_of(&answer).contains("start Hum"));

    // A name that is no tool is the client's mistake, whether Hum runs or not.
    a.line.send(&call(2, "no_such_tool", json!({})));
    assert_eq!(a.next()["error"]["code"], -32602);

    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    a.line.send(&call(3, "echo", json!({"text": "there"})));
    assert_eq!(text_of(&next(&mut a.line, &mut server, &mut tools)), "there");
    a.close();
}

#[test]
fn every_kind_of_answer_comes_through_whole() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut a = Assistant::greeted(&folder.socket());
    let mut ask = |id: &str, name: &str, arguments: Value| {
        a.line.send(&call(id, name, arguments));
        let answer = next(&mut a.line, &mut server, &mut tools);
        assert_eq!(answer["id"], id);
        answer["result"].clone()
    };
    let text = "line\nbreak \u{2028} é \"q\"";
    assert_eq!(ask("a", "echo", json!({"text": text}))["content"][0]["text"], text);
    assert_eq!(ask("b", "fail", json!({}))["isError"], true);
    assert_eq!(ask("c", "crash", json!({}))["isError"], true);
    assert_eq!(ask("d", "picture", json!({}))["content"][1]["data"], "iVBORw==");
    assert_eq!(ask("e", "data", json!({}))["structuredContent"]["peak"], -1.5);
    assert_eq!(ask("f", "slow", json!({"times": 5}))["content"][0]["text"], "slow 6 done");
    let big = "x".repeat(1 << 20);
    assert_eq!(ask("g", "echo", json!({"text": big}))["content"][0]["text"], big.as_str());
}

#[test]
fn a_call_of_the_current_kind_is_answered_in_kind() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut a = Assistant::start(&folder.socket());
    let mut message = call(1, "echo", json!({"text": "hi"}));
    message["params"]["_meta"] = json!({"io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientCapabilities": {}, "progressToken": 5});
    a.line.send(&message);
    assert_eq!(next(&mut a.line, &mut server, &mut tools)["result"]["resultType"], "complete");
    // Without its version and without initialize it is refused here, and Hum never hears of it.
    a.line.send(&call(2, "echo", json!({})));
    assert_eq!(a.next()["error"]["code"], -32602);
    assert_eq!(tools.log.len(), 1);
}

#[test]
fn two_copies_at_once_each_get_their_own_answers() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut a = Assistant::greeted(&folder.socket());
    let mut b = Assistant::greeted(&folder.socket());
    // The same ids on purpose.
    for id in 0..10 {
        a.line.send(&call(id, "echo", json!({"text": format!("a{id}")})));
        b.line.send(&call(id, "echo", json!({"text": format!("b{id}")})));
    }
    for id in 0..10 {
        assert_eq!(text_of(&next(&mut a.line, &mut server, &mut tools)), format!("a{id}"));
        assert_eq!(text_of(&next(&mut b.line, &mut server, &mut tools)), format!("b{id}"));
    }
    assert_eq!(server.clients(), 2);
    a.close();
    wait("one to leave", || {
        server.poll(&mut tools);
        (server.clients() == 1).then_some(())
    });
    b.line.send(&call("last", "echo", json!({"text": "still"})));
    assert_eq!(text_of(&next(&mut b.line, &mut server, &mut tools)), "still");
}

#[test]
fn hum_going_away_in_the_middle_is_told_for_every_open_call_and_the_next_hum_is_found() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    tools.hold = true;
    let mut a = Assistant::greeted(&folder.socket());
    a.line.send(&call("x", "slow", json!({})));
    a.line.send(&call("y", "slow", json!({})));
    wait("both calls", || {
        server.poll(&mut tools);
        (tools.log.len() == 2).then_some(())
    });
    drop(server);
    for id in ["x", "y"] {
        let answer = a.next();
        assert!(is_failure(&answer) && answer["id"] == id, "{answer}");
        assert!(text_of(&answer).contains("closed") && text_of(&answer).contains("not known"));
    }
    a.line.send(&call("z", "echo", json!({})));
    assert!(text_of(&a.next()).contains("not running"));

    let mut server = Server::open(&folder.socket()).unwrap();
    a.line.send(&call("w", "echo", json!({"text": "again"})));
    assert_eq!(text_of(&next(&mut a.line, &mut server, &mut tools)), "again");
}

#[test]
fn the_client_is_heard_while_a_call_runs_and_a_cancelled_call_is_stopped_in_hum() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    tools.hold = true;
    let mut a = Assistant::greeted(&folder.socket());
    a.line.send(&call(1, "slow", json!({})));
    wait("the call", || (server.poll(&mut tools) == 1).then_some(()));
    a.line.send(&json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}));
    assert_eq!(a.next()["id"], 2, "answered with Hum not even polled");
    a.line.send(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 1}}));
    wait("the cancellation", || {
        server.poll(&mut tools);
        (!tools.cancelled.is_empty()).then_some(())
    });
    a.line.send(&call(3, "echo", json!({"text": "next"})));
    assert_eq!(next(&mut a.line, &mut server, &mut tools)["id"], 3, "nothing more is said about call 1");
}

#[test]
fn an_array_with_calls_in_it_gets_one_array_back() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    let mut a = Assistant::greeted(&folder.socket());
    let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
    a.line.send(&json!([ping, call(2, "echo", json!({})), call(3, "fail", json!({}))]));
    let answer = next(&mut a.line, &mut server, &mut tools);
    assert_eq!(answer.as_array().unwrap().iter().map(|a| a["id"].clone()).collect::<Vec<_>>(), [1, 2, 3]);
}

#[test]
fn a_hum_of_another_version_is_named_in_the_answer() {
    let folder = Folder::new();
    std::fs::create_dir(folder.socket().parent().unwrap()).unwrap();
    let listener = UnixListener::bind(folder.socket()).unwrap();
    let mut a = Assistant::greeted(&folder.socket());
    a.line.send(&call(1, "echo", json!({})));
    let (mut hum, _) = listener.accept().unwrap();
    hum.write_all(b"{\"hum\":{\"version\":\"99.5\"}}\n").unwrap();
    let answer = a.next();
    assert!(is_failure(&answer) && text_of(&answer).contains("99.5"), "{answer}");
    // And one that has no room says so in its own words.
    a.line.send(&call(2, "echo", json!({})));
    let (mut hum, _) = listener.accept().unwrap();
    writeln!(hum, "{}", json!({"hum": {"version": hum_mcp::VERSION, "refused": "Too many."}})).unwrap();
    assert!(text_of(&a.next()).starts_with("Too many."));
}

#[test]
fn something_else_on_the_socket_does_not_hang_the_client() {
    let folder = Folder::new();
    std::fs::create_dir(folder.socket().parent().unwrap()).unwrap();
    let listener = UnixListener::bind(folder.socket()).unwrap();
    let mut a = Assistant::greeted(&folder.socket());
    a.line.send(&call(1, "echo", json!({})));
    let (mut stranger, _) = listener.accept().unwrap();
    stranger.write_all(b"220 mail ready\n").unwrap();
    assert!(is_failure(&a.next()));
}

#[test]
fn a_line_of_ten_megabytes_is_refused_and_the_next_one_is_heard() {
    let folder = Folder::new();
    let mut a = Assistant::greeted(&folder.socket());
    a.line.send_raw(&vec![b'x'; 10 << 20]);
    a.line.send_raw(b"\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n");
    assert_eq!(a.next()["error"]["code"], -32600);
    assert_eq!(a.next()["id"], 1);
}

#[test]
fn the_bridge_ends_when_its_input_ends_even_while_hum_works() {
    let folder = Folder::new();
    let (mut server, mut tools) = (Server::open(&folder.socket()).unwrap(), Demo::new());
    tools.hold = true;
    let mut a = Assistant::greeted(&folder.socket());
    a.line.send(&call(1, "slow", json!({})));
    wait("the call", || (server.poll(&mut tools) == 1).then_some(()));
    a.close();
    wait("Hum to stop the work", || {
        server.poll(&mut tools);
        (tools.cancelled == [1]).then_some(())
    });
}
