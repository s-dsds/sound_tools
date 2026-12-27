//! `hum mcp`: the small program an assistant's client starts and talks to over standard input and output. It answers
//! by itself what does not need the song, so that a client can connect while Hum is closed, and passes the calls on
//! to the running Hum.

use crate::lines::{Line, Lines, LONGEST};
use crate::message::{self, Call, Step};
use crate::place::Greeting;
use crate::rpc::Groups;
use crate::tools::{Reply, Table};
use crate::VERSION;
use serde_json::Value;
use std::io::{self, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

/// How long a Hum that took the connection may stay silent before the assistant is told. Clients themselves wait 60
/// seconds and then say nothing useful.
const PATIENCE: Duration = Duration::from_secs(45);
/// The longest answer from Hum: a picture, and room to spare.
const LONGEST_ANSWER: usize = 64 << 20;

const NOT_RUNNING: &str = "Hum is not running, or assistants are not allowed in it. Nothing was done. Ask the user to \
    start Hum and to allow assistants there, then call this again.";
const CLOSED: &str = "Hum was closed, or stopped allowing assistants, before it answered this call. Whether the call was \
    carried out is not known. Ask the user to start Hum again and to allow assistants there; then read the song before \
    you go on.";
const SILENT: &str = "Hum is running but does not answer. It may be busy, or a window in it may be waiting for the user. \
    Nothing was done. Ask the user to look at Hum, then call this again.";
const NO_ROOM: &str = "The connection to Hum could not be set up: this computer has no room for another thread. Nothing \
    was done.";

/// The whole of `hum mcp`: talks over standard input and output until the input ends. The program must not print
/// anything else to standard output, before or during this.
pub fn run(table: &Table, socket: &Path) -> io::Result<()> {
    serve(io::stdin().lock(), io::stdout(), table, socket)
}

/// [`run`] over any two streams.
pub fn serve(input: impl Read, output: impl Write + Send + 'static, table: &Table, socket: &Path) -> io::Result<()> {
    serve_for(input, output, table, socket, PATIENCE)
}

fn serve_for(
    mut input: impl Read, output: impl Write + Send + 'static, table: &Table, socket: &Path, patience: Duration,
) -> io::Result<()> {
    let bridge = Arc::new(Bridge {
        socket: socket.to_path_buf(),
        patience,
        out: Mutex::new(Box::new(output)),
        deaf: AtomicBool::new(false),
        state: Mutex::default(),
    });
    let mut greeted = false;
    let mut lines = Lines::new(LONGEST);
    let mut buffer = vec![0; 64 << 10];
    let ended = loop {
        match input.read(&mut buffer) {
            Ok(0) => break Ok(()),
            Ok(n) => lines.feed(&buffer[..n]),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => break Err(e),
        }
        while let Some(line) = lines.next() {
            match line {
                Line::TooLong => bridge.write(&message::too_long().to_string()),
                Line::Text(line) => {
                    let asked = message::read(&line, &mut greeted, table.into());
                    bridge.answer(asked);
                }
            }
        }
        if bridge.deaf.load(Ordering::Relaxed) {
            break Ok(());
        }
    };
    bridge.hang_up();
    ended
}

struct Bridge {
    socket: PathBuf,
    patience: Duration,
    out: Mutex<Box<dyn Write + Send>>,
    /// The client no longer reads.
    deaf: AtomicBool,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    groups: Groups,
    link: Option<Link>,
    links_made: u64,
    /// Calls that Hum has not answered yet.
    open: Vec<Open>,
}

/// A connection to the running Hum.
struct Link {
    number: u64,
    to_hum: Sender<String>,
    stream: UnixStream,
}

struct Open {
    link: u64,
    group: u64,
    call: Call,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Bridge {
    fn answer(self: &Arc<Self>, asked: message::Asked) {
        let mut ready = Vec::new();
        {
            let mut state = lock(&self.state);
            let group = state.groups.open(asked.array, asked.steps.len());
            for step in asked.steps {
                let line = match step {
                    Step::Answer(answer) => state.groups.close(group, Some(answer)),
                    Step::Nothing => state.groups.close(group, None),
                    Step::Cancel(id) => {
                        ready.extend(state.cancel(&id));
                        state.groups.close(group, None)
                    }
                    Step::Call(call) => match self.pass_on(&mut state, group, call) {
                        Ok(()) => None,
                        Err((call, why)) => state.groups.close(group, Some(call.answer(&Reply::error(why)))),
                    },
                };
                ready.extend(line);
            }
        }
        // Without the lock: a client that is slow to read must not stop Hum's answers from being sorted.
        for line in ready {
            self.write(&line);
        }
    }

    fn write(&self, line: &str) {
        let mut out = lock(&self.out);
        let whole = [line.as_bytes(), b"\n"].concat();
        if out.write_all(&whole).and_then(|_| out.flush()).is_err() {
            self.deaf.store(true, Ordering::Relaxed);
        }
    }

    fn pass_on(self: &Arc<Self>, state: &mut State, group: u64, call: Call) -> Result<(), (Call, &'static str)> {
        if state.link.is_none() {
            match self.connect(state.links_made + 1) {
                Ok(link) => state.link = Some(link),
                Err(why) => return Err((call, why)),
            }
            state.links_made += 1;
        }
        let Some(link) = &state.link else { return Err((call, NOT_RUNNING)) };
        // If this fails, the listening thread is about to notice too, and answers for all open calls.
        let _ = link.to_hum.send(call.to_json().to_string());
        let link = link.number;
        state.open.push(Open { link, group, call });
        Ok(())
    }

    fn connect(self: &Arc<Self>, number: u64) -> Result<Link, &'static str> {
        let stream = UnixStream::connect(&self.socket).map_err(|_| NOT_RUNNING)?;
        let copies = stream.try_clone().and_then(|a| Ok((a, stream.try_clone()?)));
        let (heard, spoken) = copies.map_err(|_| NO_ROOM)?;
        let (to_hum, waiting) = channel();
        let _ = to_hum.send(Greeting::ours(None).to_line());
        // Two threads, so that a Hum that is slow to take in or to answer never keeps us from hearing the client.
        let threads = thread::Builder::new().spawn(move || speak(spoken, waiting)).and_then(|_| {
            let bridge = self.clone();
            thread::Builder::new().spawn(move || bridge.listen(number, heard))
        });
        match threads {
            Ok(_) => Ok(Link { number, to_hum, stream }),
            Err(_) => {
                let _ = stream.shutdown(Shutdown::Both);
                Err(NO_ROOM)
            }
        }
    }

    /// Hears one connection to its end, and then answers for whatever Hum left open.
    fn listen(&self, number: u64, mut stream: UnixStream) {
        let why = self.hear(&mut stream).unwrap_or_else(|| CLOSED.to_string());
        let _ = stream.shutdown(Shutdown::Both);
        let mut ready = Vec::new();
        {
            let mut state = lock(&self.state);
            if state.link.as_ref().is_some_and(|l| l.number == number) {
                state.link = None;
            }
            let (lost, others) = std::mem::take(&mut state.open).into_iter().partition(|o| o.link == number);
            state.open = others;
            let lost: Vec<Open> = lost;
            for open in lost {
                ready.extend(state.groups.close(open.group, Some(open.call.answer(&Reply::error(&why)))));
            }
        }
        for line in ready {
            self.write(&line);
        }
    }

    /// Gives the reason if there is a better one than that the connection ended.
    fn hear(&self, stream: &mut UnixStream) -> Option<String> {
        stream.set_read_timeout(Some(self.patience)).ok()?;
        let mut lines = Lines::new(LONGEST_ANSWER);
        let mut buffer = vec![0; 64 << 10];
        let mut greeted = false;
        loop {
            match stream.read(&mut buffer) {
                Ok(0) => return None,
                Ok(n) => lines.feed(&buffer[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock && !greeted => return Some(SILENT.into()),
                Err(_) => return None,
            }
            while let Some(line) = lines.next() {
                let Line::Text(line) = line else { return None };
                if greeted {
                    self.deliver(&line);
                    continue;
                }
                let greeting = Greeting::read(&line)?;
                if greeting.version != VERSION {
                    return Some(other_version(&greeting.version));
                }
                if let Some(why) = greeting.refused {
                    return Some(format!("{why} Nothing was done."));
                }
                greeted = true;
                stream.set_read_timeout(None).ok()?;
            }
        }
    }

    fn deliver(&self, line: &[u8]) {
        let Ok(answer) = serde_json::from_slice::<Value>(line) else { return };
        let ready = {
            let mut state = lock(&self.state);
            // One we do not know was cancelled in the meantime.
            let Some(at) = state.open.iter().position(|o| o.call.id == answer["id"]) else { return };
            let open = state.open.remove(at);
            state.groups.close(open.group, Some(answer))
        };
        if let Some(line) = ready {
            self.write(&line);
        }
    }

    fn hang_up(&self) {
        let mut state = lock(&self.state);
        // Nobody reads the answers any more.
        state.open.clear();
        if let Some(link) = state.link.take() {
            let _ = link.stream.shutdown(Shutdown::Both);
        }
    }
}

impl State {
    fn cancel(&mut self, id: &Value) -> Option<String> {
        let at = self.open.iter().position(|o| o.call.id == *id)?;
        let open = self.open.remove(at);
        if let Some(link) = self.link.as_ref().filter(|l| l.number == open.link) {
            let _ = link.to_hum.send(message::cancelled(id).to_string());
        }
        self.groups.close(open.group, None)
    }
}

fn speak(mut stream: UnixStream, waiting: Receiver<String>) {
    for mut line in waiting {
        line.push('\n');
        // The other thread hears of it and says so.
        if stream.write_all(line.as_bytes()).is_err() {
            return;
        }
    }
}

fn other_version(theirs: &str) -> String {
    format!(
        "This assistant is connected through version {VERSION} of Hum, but the Hum that is running is version {theirs}. \
         Nothing was done. Ask the user to close and start the assistant's program again, and to check that its settings \
         name the same Hum that they run."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixListener;

    #[test]
    fn a_hum_that_is_stuck_is_told_after_a_while() {
        let folder = std::env::temp_dir().join(format!("hum-mcp-silent-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let socket = folder.join("mcp.sock");
        // Takes the connection, as the system does for a program that is stuck, and never says a word.
        let _stuck = UnixListener::bind(&socket).unwrap();
        let (mut ours, theirs) = UnixStream::pair().unwrap();
        let output = theirs.try_clone().unwrap();
        let tool = json!({"type": "object"});
        let tool = crate::Tool {
            name: "echo".into(), title: String::new(), description: String::new(), input: tool, hints: crate::Hints::READS,
        };
        let table = Table { instructions: String::new(), tools: vec![tool] };
        let bridge = {
            let socket = socket.clone();
            thread::spawn(move || serve_for(theirs, output, &table, &socket, Duration::from_millis(50)))
        };
        ours.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n").unwrap();
        ours.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"echo\"}}\n").unwrap();
        ours.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut lines = BufReader::new(ours.try_clone().unwrap()).lines();
        lines.next().unwrap().unwrap();
        let answer: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert_eq!(answer["result"]["isError"], true);
        assert!(answer["result"]["content"][0]["text"].as_str().unwrap().contains("does not answer"));
        ours.shutdown(Shutdown::Write).unwrap();
        bridge.join().unwrap().unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
