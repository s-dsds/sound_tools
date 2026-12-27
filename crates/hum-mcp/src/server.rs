//! The way into the running Hum. Everything happens in [`Server::poll`], on the thread that owns the song, and
//! nothing in it waits for anybody.

use crate::http::Http;
use crate::lines::{Line, Lines, LONGEST};
use crate::message;
use crate::place::{Greeting, Place};
use crate::rpc::Rpc;
use crate::tools::Tools;
use crate::VERSION;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

/// Connections at a time. An assistant's program holds one for each copy of `hum mcp` it runs.
const MOST_CLIENTS: usize = 16;
/// What one client may do in one poll, so that a flood from one leaves time for the screen and for the others.
const LINES_AT_ONCE: usize = 64;
const BYTES_AT_ONCE: usize = 256 << 10;
/// A client that does not fetch its answers gets no new ones worked out.
const MOST_UNSENT: usize = 1 << 20;
/// How long a connection may stay without saying who it is.
const GREETING_TIME: Duration = Duration::from_secs(10);

/// Listens for assistants while it lives. Dropping it closes every connection and removes the socket.
pub struct Server {
    place: Place,
    clients: Vec<Client>,
    http: Option<Http>,
}

impl Server {
    /// Listens on a socket at this path, in a folder of its own: the folder is made if it is missing (but not the one
    /// above it) and closed to everybody but the user. The error is a sentence for the user.
    pub fn open(socket: &Path) -> Result<Server, String> {
        Ok(Server { place: Place::open(socket)?, clients: Vec::new(), http: None })
    }

    /// Also answers over HTTP on `127.0.0.1`, at `/mcp`, to those who know the token. Port 0 takes any free one; the
    /// one it became is given back.
    pub fn open_http(&mut self, port: u16, token: &str) -> Result<u16, String> {
        let http = Http::open(port, token)?;
        let port = http.port();
        self.http = Some(http);
        Ok(port)
    }

    pub fn close_http(&mut self) {
        self.http = None;
    }

    pub fn socket(&self) -> &Path {
        self.place.path()
    }

    /// How many assistants' programs are connected through the socket.
    pub fn clients(&self) -> usize {
        self.clients.iter().filter(|c| c.greeted).count()
    }

    /// Takes in what has arrived and answers it. Call it once per frame, at least some twenty times a second. Each
    /// connection gets at most one call carried out per poll. Gives the number of calls carried out.
    pub fn poll(&mut self, tools: &mut dyn Tools) -> usize {
        self.accept();
        let mut calls = 0;
        for client in &mut self.clients {
            calls += client.turn(tools) as usize;
        }
        self.clients.retain(|c| !c.gone);
        calls + self.http.as_mut().map_or(0, |http| http.poll(tools))
    }

    fn accept(&mut self) {
        // Bounded, so that somebody who connects in a loop cannot hold the frame.
        for _ in 0..MOST_CLIENTS {
            match self.place.listener.accept() {
                Ok((stream, _)) => {
                    let full = self.clients.len() >= MOST_CLIENTS;
                    let refused = full.then_some("Too many assistants are connected to Hum. Close one of them.");
                    let Some(client) = Client::new(stream, refused) else { continue };
                    if !client.gone {
                        self.clients.push(client);
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    }
}

struct Client {
    stream: UnixStream,
    since: Instant,
    lines: Lines,
    out: Vec<u8>,
    rpc: Rpc,
    greeted: bool,
    gone: bool,
}

impl Client {
    fn new(stream: UnixStream, refused: Option<&str>) -> Option<Client> {
        stream.set_nonblocking(true).ok()?;
        let mut client = Client {
            stream,
            since: Instant::now(),
            lines: Lines::new(LONGEST),
            out: Vec::new(),
            // The other end has checked the handshake; it passes on only calls.
            rpc: Rpc::already_greeted(),
            greeted: false,
            gone: false,
        };
        client.say(&Greeting::ours(refused).to_line());
        client.send();
        client.gone |= refused.is_some();
        Some(client)
    }

    /// True if a call was carried out.
    fn turn(&mut self, tools: &mut dyn Tools) -> bool {
        self.send();
        let mut called = false;
        if self.out.len() < MOST_UNSENT {
            self.read();
            for _ in 0..LINES_AT_ONCE {
                // What is left waits its turn unread, rather than being turned away.
                if self.gone || self.rpc.is_full() {
                    break;
                }
                let Some(line) = self.lines.next() else { break };
                self.hear(line, tools);
            }
            // Not for somebody who has left: nobody would learn what was done.
            called = !self.gone && self.rpc.work(tools);
            if self.rpc.was_given_up() {
                self.turn_away(tools);
            }
        }
        self.rpc.look(tools);
        while let Some(line) = self.rpc.next_out() {
            self.say(&line);
        }
        self.send();
        self.gone |= !self.greeted && self.since.elapsed() > GREETING_TIME;
        if self.gone {
            self.rpc.leave(tools);
        }
        called
    }

    /// Refuses the calls that came in while the one went on that the user gave up.
    fn turn_away(&mut self, tools: &mut dyn Tools) {
        // What was read before, and then what is in the socket.
        for _ in 0..2 {
            self.read();
            while let Some(line) = self.lines.next().filter(|_| !self.gone) {
                self.hear(line, tools);
                if self.rpc.is_full() {
                    self.rpc.turn_away();
                }
            }
        }
        self.rpc.turn_away();
    }

    fn hear(&mut self, line: Line, tools: &mut dyn Tools) {
        match line {
            Line::Text(line) if self.greeted => self.rpc.take(&line, tools),
            Line::TooLong if self.greeted => self.rpc.refuse(message::too_long()),
            Line::Text(line) if Greeting::read(&line).is_some_and(|g| g.version == VERSION) => self.greeted = true,
            // Another version, or no `hum mcp` at all. Our own greeting is on its way and says enough.
            _ => self.gone = true,
        }
    }

    fn read(&mut self) {
        if !self.lines.is_empty() {
            return;
        }
        let mut buffer = [0; 16 << 10];
        let mut taken = 0;
        // On to the end even when a line is complete: the end may be that the client has left.
        while taken < BYTES_AT_ONCE {
            match self.stream.read(&mut buffer) {
                Ok(0) => return self.gone = true,
                Ok(n) => {
                    taken += n;
                    self.lines.feed(&buffer[..n]);
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => return,
                Err(_) => return self.gone = true,
            }
        }
    }

    fn say(&mut self, line: &str) {
        self.out.extend_from_slice(line.as_bytes());
        self.out.push(b'\n');
    }

    fn send(&mut self) {
        let mut sent = 0;
        while sent < self.out.len() && !self.gone {
            match self.stream.write(&self.out[sent..]) {
                Ok(0) => self.gone = true,
                Ok(n) => sent += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => self.gone = true,
            }
        }
        self.out.drain(..sent);
    }
}
