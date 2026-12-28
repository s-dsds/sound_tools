//! Tools of our own, a folder that goes away, and the two ends of a line to talk over.
#![allow(dead_code)]

use hum_mcp::{Hints, Reply, Server, Tool, Tools};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

pub struct Demo {
    list: Vec<Tool>,
    /// Names of the calls carried out, in order.
    pub log: Vec<String>,
    /// Put-off work: ticket to the number of times it is still to say "not yet".
    pub slow: BTreeMap<u64, u64>,
    pub cancelled: Vec<u64>,
    /// Everything put off waits until this is true.
    pub hold: bool,
    /// Happens during the call of "stopped".
    pub meanwhile: Vec<Box<dyn FnOnce()>>,
}

impl Demo {
    pub fn new() -> Demo {
        let tool = |name: &str| Tool {
            name: name.into(),
            title: format!("The {name} tool"),
            description: format!("Does {name}."),
            input: json!({"type": "object"}),
            hints: Hints::READS,
        };
        let list = ["echo", "fail", "slow", "picture", "crash", "data", "stopped"].map(tool).to_vec();
        Demo { list, log: vec![], slow: BTreeMap::new(), cancelled: vec![], hold: false, meanwhile: vec![] }
    }
}

impl Tools for Demo {
    fn list(&self) -> &[Tool] {
        &self.list
    }

    fn instructions(&self) -> &str {
        "A demo. Call echo."
    }

    fn call(&mut self, name: &str, arguments: &Value) -> Reply {
        self.log.push(name.into());
        match name {
            "echo" => Reply::text(arguments["text"].as_str().unwrap_or("nothing")),
            "fail" => Reply::error("Row 071 is outside. Nothing was changed."),
            "slow" => {
                let ticket = self.log.len() as u64;
                self.slow.insert(ticket, arguments["times"].as_u64().unwrap_or(0));
                Reply::later(ticket)
            }
            "picture" => Reply::text("a wave").with_png(vec![0x89, b'P', b'N', b'G']),
            // As if it had taken a minute, until the user had enough of it.
            "stopped" => {
                std::mem::take(&mut self.meanwhile).into_iter().for_each(|work| work());
                Reply { gave_up: true, ..Reply::error("Stopped.") }
            }
            "data" => Reply::text("{\"peak\":-1.5}").with_structured(json!({"peak": -1.5})),
            _ => panic!("the crash tool crashes"),
        }
    }

    fn later(&mut self, ticket: u64) -> Option<Reply> {
        if self.hold {
            return None;
        }
        let left = self.slow.get_mut(&ticket)?;
        if *left > 0 {
            *left -= 1;
            return None;
        }
        self.slow.remove(&ticket);
        Some(Reply::text(format!("slow {ticket} done")))
    }

    fn cancel(&mut self, ticket: u64) {
        self.slow.remove(&ticket);
        self.cancelled.push(ticket);
    }
}

/// A folder in the system's place for temporary files, removed with this value.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Folder {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let name = format!("hum-mcp-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Folder(path)
    }

    pub fn socket(&self) -> PathBuf {
        self.0.join("hum").join("mcp.sock")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One end of a stream that carries lines, read without waiting.
pub struct Line {
    pub stream: UnixStream,
    held: Vec<u8>,
    pub ended: bool,
}

impl Line {
    pub fn new(stream: UnixStream) -> Line {
        stream.set_nonblocking(true).unwrap();
        Line { stream, held: vec![], ended: false }
    }

    /// Connects to a server's socket and greets it.
    pub fn greeted(socket: &Path) -> Line {
        let mut line = Line::new(UnixStream::connect(socket).unwrap());
        line.send(&json!({"hum": {"version": hum_mcp::VERSION}}));
        line
    }

    pub fn send(&mut self, message: &Value) {
        self.send_raw(format!("{message}\n").as_bytes());
    }

    pub fn send_raw(&mut self, bytes: &[u8]) {
        self.stream.set_nonblocking(false).unwrap();
        self.stream.write_all(bytes).unwrap();
        self.stream.set_nonblocking(true).unwrap();
    }

    pub fn fetch(&mut self) {
        let mut buffer = [0; 64 << 10];
        while !self.ended {
            match self.stream.read(&mut buffer) {
                Ok(0) => self.ended = true,
                Ok(n) => self.held.extend_from_slice(&buffer[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => return,
                Err(_) => self.ended = true,
            }
        }
    }

    /// The next whole line that has arrived. Fails the test if it is not one line of JSON.
    pub fn next(&mut self) -> Option<Value> {
        self.fetch();
        let end = self.held.iter().position(|b| *b == b'\n')?;
        let line: Vec<u8> = self.held.drain(..=end).collect();
        Some(serde_json::from_slice(&line).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&line))))
    }
}

/// Runs `step` until it gives something. Two seconds are plenty for anything here; a busy machine gets twenty.
pub fn wait<T>(what: &str, mut step: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(done) = step() {
            return done;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "waited in vain for {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The next line, while the server is polled as Hum's main loop would.
pub fn next(line: &mut Line, server: &mut Server, tools: &mut Demo) -> Value {
    wait("a line", || {
        server.poll(tools);
        line.next()
    })
}

pub fn call(id: impl Into<Value>, name: &str, arguments: Value) -> Value {
    let id: Value = id.into();
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": arguments}})
}

pub fn text_of(answer: &Value) -> &str {
    answer["result"]["content"][0]["text"].as_str().unwrap_or_else(|| panic!("no text in {answer}"))
}
