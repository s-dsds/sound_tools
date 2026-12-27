//! The way in over HTTP, spoken to byte by byte.

mod common;

use common::{call, wait, Demo, Folder};
use hum_mcp::{fresh_token, Server, MODERN};
use serde_json::{json, Value};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;

const TOKEN: &str = "0123456789abcdef0123";

struct Desk {
    _folder: Folder,
    server: Server,
    tools: Demo,
    port: u16,
}

struct Heard {
    status: u16,
    head: String,
    body: String,
}

impl Heard {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {} {}", self.head, self.body))
    }
}

impl Desk {
    fn new() -> Desk {
        let folder = Folder::new();
        let mut server = Server::open(&folder.socket()).unwrap();
        let port = server.open_http(0, TOKEN).unwrap();
        Desk { _folder: folder, server, tools: Demo::new(), port }
    }

    fn connect(&self) -> TcpStream {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_nonblocking(true).unwrap();
        stream
    }

    /// Reads to the end of the connection, with the server polled meanwhile.
    fn hear(&mut self, mut stream: TcpStream) -> Heard {
        let mut all = Vec::new();
        wait("an answer", || {
            self.server.poll(&mut self.tools);
            let mut buffer = [0; 64 << 10];
            match stream.read(&mut buffer) {
                Ok(0) => Some(()),
                Ok(n) => {
                    all.extend_from_slice(&buffer[..n]);
                    None
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => None,
                Err(e) => panic!("{e}"),
            }
        });
        let all = String::from_utf8(all).unwrap();
        let (head, body) = all.split_once("\r\n\r\n").unwrap_or_else(|| panic!("no head: {all}"));
        let length = format!("Content-Length: {}", body.len());
        assert!(head.contains(&length) || head.contains("100 Continue"), "{head}");
        Heard { status: head[9..12].parse().unwrap(), head: head.into(), body: body.into() }
    }

    fn raw(&mut self, text: &str) -> Heard {
        let mut stream = self.connect();
        stream.write_all(text.as_bytes()).unwrap();
        self.hear(stream)
    }

    fn request(&self, extra: &str, body: &str) -> String {
        format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {TOKEN}\r\nContent-Type: application/json\r\n\
             Accept: application/json, text/event-stream\r\n{extra}Content-Length: {}\r\n\r\n{body}",
            self.port, body.len()
        )
    }

    fn post(&mut self, extra: &str, body: &Value) -> Heard {
        let text = self.request(extra, &body.to_string());
        self.raw(&text)
    }
}

fn modern(method: &str, mut params: Value) -> Value {
    params["_meta"] = json!({"io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientCapabilities": {}});
    json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
}

fn headers(method: &str, name: Option<&str>) -> String {
    let name = name.map_or(String::new(), |n| format!("Mcp-Name: {n}\r\n"));
    format!("mcp-protocol-version: {MODERN}\r\nMCP-METHOD: {method}\r\n{name}")
}

#[test]
fn the_older_kind_is_served_without_a_session() {
    let mut desk = Desk::new();
    let hello = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}});
    let heard = desk.post("", &hello);
    assert_eq!((heard.status, &heard.json()["result"]["protocolVersion"]), (200, &json!("2025-06-18")));
    assert!(heard.head.contains("Content-Type: application/json"));
    assert!(!heard.head.to_lowercase().contains("session"));
    let heard = desk.post("", &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    assert_eq!((heard.status, heard.body.as_str()), (202, ""));
    let heard = desk.post("MCP-Protocol-Version: 2025-06-18\r\n", &call(1, "echo", json!({"text": "hi"})));
    assert_eq!((heard.status, &heard.json()["result"]["content"][0]["text"]), (200, &json!("hi")));
    assert_eq!(desk.post("", &call(2, "fail", json!({}))).status, 200);
    assert_eq!(desk.post("", &call(3, "slow", json!({"times": 3}))).json()["result"]["isError"], false);
    assert_eq!(desk.post("MCP-Protocol-Version: 1999-01-01\r\n", &call(1, "echo", json!({}))).status, 400);
    assert_eq!(desk.tools.log, ["echo", "fail", "slow"]);
}

#[test]
fn the_current_kind_is_served_if_its_headers_agree_with_its_body() {
    let mut desk = Desk::new();
    let heard = desk.post(&headers("server/discover", None), &modern("server/discover", json!({})));
    assert_eq!((heard.status, &heard.json()["result"]["resultType"]), (200, &json!("complete")));
    let echo = modern("tools/call", json!({"name": "echo"}));
    assert_eq!(desk.post(&headers("tools/call", Some("echo")), &echo).status, 200);
    let without_version = headers("tools/call", Some("echo")).replace(&format!("mcp-protocol-version: {MODERN}\r\n"), "");
    for wrong in [headers("tools/call", None), headers("tools/call", Some("fail")), headers("tools/list", Some("echo")),
        without_version, String::new()]
    {
        let heard = desk.post(&wrong, &echo);
        assert_eq!((heard.status, &heard.json()["error"]["code"]), (400, &json!(-32020)), "{wrong}");
        assert_eq!(heard.json()["id"], 1);
    }
    // The header promises the current kind, the body does not keep it.
    let heard = desk.post(&headers("tools/call", Some("echo")), &call(1, "echo", json!({})));
    assert_eq!((heard.status, &heard.json()["error"]["code"]), (400, &json!(-32020)));
    assert_eq!(desk.tools.log, ["echo"]);
}

#[test]
fn errors_have_the_status_the_protocol_gives_them() {
    let mut desk = Desk::new();
    assert_eq!(desk.post(&headers("no/such", None), &modern("no/such", json!({}))).status, 404);
    let unknown = desk.post(&headers("tools/call", Some("x")), &modern("tools/call", json!({"name": "x"})));
    assert_eq!((unknown.status, &unknown.json()["error"]["code"]), (200, &json!(-32602)));
    let mut future = modern("tools/list", json!({}));
    future["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"] = json!("2099-01-01");
    let heard = desk.post("MCP-Protocol-Version: 2099-01-01\r\nMcp-Method: tools/list\r\n", &future);
    assert_eq!((heard.status, &heard.json()["error"]["code"]), (400, &json!(-32022)));
    let mut half = modern("tools/list", json!({}));
    half["params"]["_meta"].as_object_mut().unwrap().remove("io.modelcontextprotocol/clientCapabilities");
    let heard = desk.post(&headers("tools/list", None), &half);
    assert_eq!((heard.status, &heard.json()["error"]["code"]), (400, &json!(-32602)));
    let broken = desk.request("", "{broken");
    let heard = desk.raw(&broken);
    assert_eq!((heard.status, &heard.json()["error"]["code"]), (400, &json!(-32700)));
}

#[test]
fn web_pages_strangers_and_other_doors_are_kept_out() {
    let mut desk = Desk::new();
    let good = desk.request("", &call(1, "echo", json!({})).to_string());
    let host = format!("Host: 127.0.0.1:{}", desk.port);
    for (from, to, status) in [
        ("Content-Type", "Origin: https://example.com\r\nContent-Type", 403),
        ("Content-Type", "Origin: null\r\nContent-Type", 403),
        (host.as_str(), "Host: evil.example", 403),
        (TOKEN, "0123456789abcdef0124", 401),
        (TOKEN, "", 401),
        ("Authorization", "X-Authorization", 401),
        ("Bearer", "Basic", 401),
        ("POST /mcp", "POST /", 404),
        ("POST", "GET", 405),
        ("POST", "DELETE", 405),
        ("Content-Length: ", "Content-Length: 9999999", 413),
        ("Content-Length: ", "X-Length: ", 411),
    ] {
        let heard = desk.raw(&good.replacen(from, to, 1));
        assert_eq!(heard.status, status, "{from} -> {to}");
        assert_eq!(heard.head.contains("Allow: POST"), status == 405);
    }
    assert!(desk.tools.log.is_empty());
    let local = desk.raw(&good.replace("Host: 127.0.0.1", "Host: localhost"));
    assert_eq!(local.status, 200);
}

#[test]
fn a_body_may_come_in_pieces_and_after_a_question() {
    let mut desk = Desk::new();
    let body = call(1, "echo", json!({"text": "in pieces"})).to_string();
    let (a, b) = body.split_at(20);
    let head = desk.request("Expect: 100-continue\r\nTransfer-Encoding: chunked\r\n", "");
    let head = head.replace("Content-Length: 0\r\n", "");
    let mut stream = desk.connect();
    stream.write_all(head.as_bytes()).unwrap();
    wait("leave to go on", || {
        desk.server.poll(&mut desk.tools);
        let mut seen = [0; 25];
        stream.peek(&mut seen).is_ok_and(|n| seen[..n] == *b"HTTP/1.1 100 Continue\r\n\r\n").then_some(())
    });
    stream.write_all(format!("{:x}\r\n{a}\r\n", a.len()).as_bytes()).unwrap();
    desk.server.poll(&mut desk.tools);
    stream.write_all(format!("{:x}\r\n{b}\r\n0\r\n\r\n", b.len()).as_bytes()).unwrap();
    let heard = desk.hear(stream);
    assert!(heard.body.contains("HTTP/1.1 200 OK") && heard.body.contains("in pieces"), "{}", heard.body);
}

#[test]
fn stalled_visitors_do_not_keep_others_out() {
    let mut desk = Desk::new();
    let mut stalled: Vec<TcpStream> = (0..5).map(|_| desk.connect()).collect();
    for stream in &mut stalled {
        stream.write_all(b"POST /mcp HT").unwrap();
    }
    assert_eq!(desk.post("", &call(1, "echo", json!({}))).status, 200);
}

#[test]
fn the_current_kind_cancels_by_hanging_up() {
    let mut desk = Desk::new();
    desk.tools.hold = true;
    let text = desk.request(&headers("tools/call", Some("slow")), &modern("tools/call", json!({"name": "slow"})).to_string());
    let mut stream = desk.connect();
    stream.write_all(text.as_bytes()).unwrap();
    wait("the call", || (desk.server.poll(&mut desk.tools) == 1).then_some(()));
    drop(stream);
    wait("the cancellation", || {
        desk.server.poll(&mut desk.tools);
        (desk.tools.cancelled == [1]).then_some(())
    });
}

#[test]
fn tokens_are_long_and_never_the_same_and_short_ones_are_refused() {
    let (a, b) = (fresh_token().unwrap(), fresh_token().unwrap());
    assert!(a.len() == 48 && a != b);
    let folder = Folder::new();
    let mut server = Server::open(&folder.socket()).unwrap();
    assert!(server.open_http(0, "").is_err());
    let port = server.open_http(0, &a).unwrap();
    server.close_http();
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
}
