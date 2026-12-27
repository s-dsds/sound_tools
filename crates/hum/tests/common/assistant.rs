//! An assistant's program: it starts `hum mcp` and speaks to it.

use super::Home;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Busy machines are slow; nothing here takes longer than a moment on an idle one.
pub const PATIENCE: Duration = Duration::from_secs(30);

pub struct Assistant {
    bridge: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Assistant {
    /// Starts the program and shakes hands.
    pub fn start(home: &Home, words: &[&str]) -> Assistant {
        let mut command = home.command();
        command.arg("mcp").args(words).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
        let mut bridge = command.spawn().unwrap();
        let (output, input) = (bridge.stdout.take().unwrap(), bridge.stdin.take());
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let _ = send.send(line);
            }
        });
        let mut assistant = Assistant { bridge, input, lines };
        let hello = assistant.ask(1, "initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}}));
        assert_eq!(hello["result"]["serverInfo"]["name"], "hum");
        assert_eq!(hello["result"]["instructions"], hum::remote::instructions());
        assistant.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        assistant
    }

    pub fn send(&mut self, message: Value) {
        writeln!(self.input.as_mut().unwrap(), "{message}").unwrap();
    }

    pub fn ask(&mut self, id: u32, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        self.answer(&mut || ())
    }

    /// The next line, while `meanwhile` is done over and over: the running Hum's frames.
    pub fn answer(&mut self, meanwhile: &mut dyn FnMut()) -> Value {
        let start = Instant::now();
        loop {
            meanwhile();
            match self.lines.recv_timeout(Duration::from_millis(5)) {
                Ok(line) => return serde_json::from_str(&line).unwrap_or_else(|error| panic!("{error}: {line}")),
                Err(RecvTimeoutError::Timeout) => assert!(start.elapsed() < PATIENCE, "no answer"),
                Err(RecvTimeoutError::Disconnected) => panic!("hum mcp ended"),
            }
        }
    }

    /// Ends the input; the program must then end by itself, and well.
    pub fn close(mut self) {
        drop(self.input.take());
        assert!(self.bridge.wait().unwrap().success());
        assert_eq!(self.lines.try_iter().count(), 0, "nothing but the protocol goes to standard output");
    }
}
