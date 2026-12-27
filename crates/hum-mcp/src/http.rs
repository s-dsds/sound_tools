//! The second way into the running Hum: HTTP on this computer only, for assistants' programs that prefer an address.
//! Every message is one POST that gets one answer; there are no sessions and no streams.

use crate::http_text::{self as text, Head, Part};
use crate::lines::LONGEST;
use crate::message::{self, CLIENT_KEY, HANDSHAKE, MODERN, VERSION_KEY};
use crate::rpc::Rpc;
use crate::tools::Tools;
use serde_json::Value;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

const MOST_VISITS: usize = 8;
/// To send the request, and again to fetch the answer.
const PATIENCE: Duration = Duration::from_secs(10);
const BYTES_AT_ONCE: usize = 256 << 10;

/// A new secret for the address, from the system's own source of chance.
pub fn fresh_token() -> Result<String, String> {
    let mut bytes = [0; 24];
    let read = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes));
    read.map_err(|e| format!("Cannot make a token: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub(crate) struct Http {
    listener: TcpListener,
    port: u16,
    token: String,
    visits: Vec<Visit>,
}

impl Http {
    pub fn open(port: u16, token: &str) -> Result<Http, String> {
        if token.len() < 16 {
            return Err("The token for assistants is too short: it must have at least 16 characters.".into());
        }
        let say = |e: std::io::Error| format!("Cannot listen on 127.0.0.1, port {port}: {e}");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(say)?;
        listener.set_nonblocking(true).map_err(say)?;
        let port = listener.local_addr().map_err(say)?.port();
        Ok(Http { listener, port, token: token.into(), visits: Vec::new() })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn poll(&mut self, tools: &mut dyn Tools) -> usize {
        // The others wait in the system's own queue.
        while self.visits.len() < MOST_VISITS {
            match self.listener.accept() {
                Ok((stream, _)) if stream.set_nonblocking(true).is_ok() => self.visits.push(Visit::new(stream)),
                Err(e) if e.kind() != ErrorKind::Interrupted => break,
                _ => {}
            }
        }
        let mut calls = 0;
        for visit in &mut self.visits {
            calls += visit.turn(self.port, &self.token, tools) as usize;
        }
        self.visits.retain(|v| !matches!(v.state, State::Over));
        calls
    }
}

enum State {
    Reading,
    /// The current kind of client gives up by closing the connection; the older kind says so.
    Working { modern: bool },
    Sending,
    Over,
}

struct Visit {
    stream: TcpStream,
    since: Instant,
    state: State,
    held: Vec<u8>,
    encouraged: bool,
    out: Vec<u8>,
    rpc: Rpc,
}

impl Visit {
    fn new(stream: TcpStream) -> Visit {
        Visit {
            stream,
            since: Instant::now(),
            state: State::Reading,
            held: Vec::new(),
            encouraged: false,
            out: Vec::new(),
            // There is no connection to remember a handshake on: whoever knows the token is as good as greeted.
            rpc: Rpc::already_greeted(),
        }
    }

    /// One step further. True if a call was carried out.
    fn turn(&mut self, port: u16, token: &str, tools: &mut dyn Tools) -> bool {
        let mut called = false;
        if matches!(self.state, State::Reading) {
            let open = self.read();
            self.understand(port, token, tools);
            if matches!(self.state, State::Reading) {
                if !open {
                    self.state = State::Over;
                } else if self.since.elapsed() > PATIENCE {
                    self.reply(408, "");
                }
            }
        }
        if let State::Working { modern } = self.state {
            if modern && !self.read() {
                self.rpc.leave(tools);
                self.state = State::Over;
                return false;
            }
            called = self.rpc.work(tools);
            self.rpc.look(tools);
            if let Some(line) = self.rpc.next_out() {
                self.reply(status(&line, modern), &line);
            }
        }
        self.send();
        called
    }

    /// False once the other side has closed.
    fn read(&mut self) -> bool {
        let mut buffer = [0; 16 << 10];
        let mut taken = 0;
        while taken < BYTES_AT_ONCE {
            match self.stream.read(&mut buffer) {
                Ok(0) => return false,
                Ok(n) => {
                    taken += n;
                    if matches!(self.state, State::Reading) {
                        self.held.extend_from_slice(&buffer[..n]);
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => return false,
            }
        }
        true
    }

    fn understand(&mut self, port: u16, token: &str, tools: &mut dyn Tools) {
        let (head, at) = match text::head(&self.held) {
            Part::Wait => return,
            Part::Bad(status) => return self.reply(status, ""),
            Part::Done(done) => done,
        };
        if let Some(status) = refusal(&head, port, token) {
            return self.reply(status, "");
        }
        if !self.encouraged && head.header("expect").is_some_and(|v| v.eq_ignore_ascii_case("100-continue")) {
            self.encouraged = true;
            self.out.extend_from_slice(b"HTTP/1.1 100 Continue\r\n\r\n");
        }
        let body = match text::body(&head, &self.held[at..], LONGEST) {
            Part::Wait => return,
            Part::Bad(status) => return self.reply(status, ""),
            Part::Done(body) => body,
        };
        self.held = Vec::new();
        let modern = match era(&head, &body) {
            Ok(modern) => modern,
            Err(answer) => return self.reply(400, &answer.to_string()),
        };
        self.rpc.take(&body, tools);
        match self.rpc.next_out() {
            Some(line) => self.reply(status(&line, modern), &line),
            None if self.rpc.is_busy() => self.state = State::Working { modern },
            None => self.reply(202, ""),
        }
    }

    fn reply(&mut self, status: u16, body: &str) {
        self.out.extend_from_slice(&text::answer(status, body));
        self.held = Vec::new();
        self.since = Instant::now();
        self.state = State::Sending;
    }

    fn send(&mut self) {
        let mut sent = 0;
        while sent < self.out.len() {
            match self.stream.write(&self.out[sent..]) {
                Ok(n) if n > 0 => sent += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                _ if matches!(self.state, State::Sending) => return self.state = State::Over,
                _ => break,
            }
        }
        self.out.drain(..sent);
        if matches!(self.state, State::Sending) {
            if self.out.is_empty() {
                self.linger();
            } else if self.since.elapsed() > PATIENCE {
                self.state = State::Over;
            }
        }
    }

    /// Everything is sent. Closing while the other side still sends would throw away the answer it has not read yet,
    /// so what it sends is fetched first, for a while.
    fn linger(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Write);
        if !self.read() || self.since.elapsed() > PATIENCE {
            self.state = State::Over;
        }
    }
}

/// Who may come in at all, before anything of the message is looked at (3.4).
fn refusal(head: &Head, port: u16, token: &str) -> Option<u16> {
    let hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    let ours = |host: &str| hosts.iter().any(|h| h.eq_ignore_ascii_case(host));
    let given = head.header("authorization").and_then(|v| v.split_once(' '));
    let given = given.filter(|(kind, _)| kind.eq_ignore_ascii_case("bearer")).map_or("", |(_, token)| token.trim());
    if head.path != "/mcp" {
        Some(404)
    } else if !head.header("host").is_some_and(ours) || head.has("origin") {
        // Only web pages send an origin, and no web page has business here.
        Some(403)
    } else if !same(given, token) {
        Some(401)
    } else if head.method != "POST" {
        Some(405)
    } else {
        None
    }
}

/// Compares in the same time wherever the difference is, so that a token cannot be guessed letter by letter.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

/// Which kind of protocol the request speaks, after checking that its headers say the same as its body (3.3).
fn era(head: &Head, body: &[u8]) -> Result<bool, Value> {
    let message = serde_json::from_slice::<Value>(body).unwrap_or_default();
    let refuse = |code, text: &str| match message.get("id").filter(|id| id.is_string() || id.is_number()) {
        Some(id) => message::error(id, code, text),
        None => message::nameless(code, text),
    };
    let said = head.header("mcp-protocol-version");
    let meant = message["params"]["_meta"][VERSION_KEY].as_str();
    if meant.is_none() && said != Some(MODERN) {
        return match said {
            Some(v) if !HANDSHAKE.contains(&v) => {
                Err(refuse(message::INVALID_REQUEST, "unknown version in MCP-Protocol-Version"))
            }
            None if head.has("mcp-protocol-version") => {
                Err(refuse(message::INVALID_REQUEST, "two versions in MCP-Protocol-Version"))
            }
            _ => Ok(false),
        };
    }
    let mut pairs = vec![
        ("MCP-Protocol-Version", said, meant),
        ("Mcp-Method", head.header("mcp-method"), message["method"].as_str()),
    ];
    if matches!(message["method"].as_str(), Some("tools/call")) {
        pairs.push(("Mcp-Name", head.header("mcp-name"), message["params"]["name"].as_str()));
    }
    match pairs.into_iter().find(|(_, header, body)| header.is_none() || header != body) {
        Some((name, ..)) => {
            Err(refuse(message::HEADER_MISMATCH, &format!("the header {name} is missing or differs from the body")))
        }
        None => Ok(true),
    }
}

fn status(answer: &str, modern: bool) -> u16 {
    let answer = serde_json::from_str::<Value>(answer).unwrap_or_default();
    let missing = |text: &str| text.contains(CLIENT_KEY) || text.contains(VERSION_KEY);
    match answer["error"]["code"].as_i64() {
        Some(message::PARSE_ERROR | message::INVALID_REQUEST | message::WRONG_VERSION) => 400,
        Some(message::INVALID_PARAMS) if missing(answer["error"]["message"].as_str().unwrap_or("")) => 400,
        Some(message::NO_METHOD) if modern => 404,
        _ => 200,
    }
}
