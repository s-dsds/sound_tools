//! `hum mcp` as an assistant's program meets it: started as a child, spoken to over its input and output, with a
//! running Hum behind it and without one.

mod common;

use common::Home;
use hum::remote::{table, Remote};
use hum_link::Fake;
use hum_mcp::{Server, Table};
use hum_ops::{Effect, Reply, Tool, Toolbox, Workspace};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Busy machines are slow; nothing here takes longer than a moment on an idle one.
const PATIENCE: Duration = Duration::from_secs(30);

struct Assistant {
    bridge: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Assistant {
    /// Starts the program and shakes hands.
    fn start(home: &Home, words: &[&str]) -> Assistant {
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

    fn send(&mut self, message: Value) {
        writeln!(self.input.as_mut().unwrap(), "{message}").unwrap();
    }

    fn ask(&mut self, id: u32, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        self.answer(&mut || ())
    }

    /// The next line, while `meanwhile` is done over and over: the running Hum's frames.
    fn answer(&mut self, meanwhile: &mut dyn FnMut()) -> Value {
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
    fn close(mut self) {
        drop(self.input.take());
        assert!(self.bridge.wait().unwrap().success());
        assert_eq!(self.lines.try_iter().count(), 0, "nothing but the protocol goes to standard output");
    }
}

/// What the window program holds.
struct Running {
    server: Server,
    toolbox: Toolbox,
    table: Table,
    ws: Workspace,
}

impl Running {
    fn open(socket: &Path) -> Running {
        let mut toolbox = Toolbox::new();
        toolbox.add(Tool {
            // The bridge passes on only names it knows, so one of its own is replaced here.
            name: Toolbox::new().tools().first().expect("there are tools").name,
            title: "Name the song",
            description: "Sets the title.".into(),
            schema: json!({"type": "object", "properties": {"title": {"type": "string"}}}),
            effect: Effect::Changes,
            idempotent: true,
            run: |ws, arguments| {
                let title = arguments["title"].as_str().ok_or("Give a title, as text. Nothing was changed.")?.to_owned();
                ws.edit("Title", |song| Ok(song.title = title))?;
                Ok(Reply { text: format!("Now \"{}\".", ws.song().title), image: Some(vec![1, 2, 3]) })
            },
        });
        let server = Server::open(socket).unwrap();
        Running { server, table: table(&toolbox), toolbox, ws: Workspace::new(Box::new(Fake::new())) }
    }

    fn frame(&mut self) {
        self.server.poll(&mut Remote { table: &self.table, toolbox: &self.toolbox, ws: &mut self.ws });
    }
}

#[test]
fn an_assistant_sees_every_tool_while_hum_is_closed_and_is_told_what_to_do_when_it_calls_one() {
    let home = Home::new();
    let mut assistant = Assistant::start(&home, &[]);
    let list = assistant.ask(2, "tools/list", json!({}));
    let names = |all: &Value| all.as_array().unwrap().iter().map(|tool| tool["name"].clone()).collect::<Vec<_>>();
    let known: Vec<Value> = Toolbox::new().tools().iter().map(|tool| tool.name.into()).collect();
    assert_eq!(names(&list["result"]["tools"]), known);
    for (shown, tool) in list["result"]["tools"].as_array().unwrap().iter().zip(Toolbox::new().tools()) {
        assert_eq!((&shown["inputSchema"], &shown["description"]), (&tool.schema, &tool.description.as_str().into()));
        assert_eq!(shown["annotations"]["readOnlyHint"], tool.effect == Effect::Reads, "{}", tool.name);
        assert_eq!(shown["annotations"]["destructiveHint"], tool.effect == Effect::CanLose, "{}", tool.name);
    }
    if let Some(name) = known.first() {
        let answer = assistant.ask(3, "tools/call", json!({"name": name, "arguments": {}}));
        assert_eq!(answer["result"]["isError"], true);
        assert!(answer["result"]["content"][0]["text"].as_str().unwrap().contains("Hum is not running"), "{answer}");
    }
    assistant.close();
}

#[test]
#[ignore = "needs one tool in the box: hum-ops has none yet"]
fn a_call_reaches_the_open_song_as_one_step_of_undo_and_its_answer_comes_back_whole() {
    let home = Home::new();
    // Not the usual place, so that the option is seen to count.
    let socket = home.path("run/elsewhere/hum.sock");
    let mut running = Running::open(&socket);
    let mut assistant = Assistant::start(&home, &["--socket", socket.to_str().unwrap()]);
    let name = running.table.tools[0].name.clone();
    let mut call = |id: u32, arguments: Value, running: &mut Running| {
        let params = json!({"name": name, "arguments": arguments});
        assistant.send(json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params}));
        assistant.answer(&mut || running.frame())["result"].clone()
    };
    let answer = call(2, json!({"title": "Dub One"}), &mut running);
    assert_eq!(answer["content"][0]["text"], "Now \"Dub One\".");
    assert_eq!(answer["content"][1], json!({"type": "image", "data": "AQID", "mimeType": "image/png"}));
    assert_eq!(answer["isError"], false);
    let refused = call(3, json!({}), &mut running);
    assert_eq!((&refused["isError"], &refused["content"][0]["text"]),
        (&json!(true), &json!("Give a title, as text. Nothing was changed.")));
    assistant.close();
    assert_eq!(running.ws.song().title, "Dub One");
    assert_eq!(running.ws.undo().as_deref(), Some("Title"));
    assert_eq!(running.ws.undo(), None);
}

#[test]
#[ignore = "needs one tool in the box: hum-ops has none yet"]
fn the_usual_place_is_in_the_folder_for_running_programs() {
    let home = Home::new();
    let mut running = Running::open(&home.path("run/hum/mcp.sock"));
    let mut assistant = Assistant::start(&home, &[]);
    let name = running.table.tools[0].name.clone();
    assistant.send(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": name, "arguments": {"title": "One"}}}));
    assert_eq!(assistant.answer(&mut || running.frame())["result"]["isError"], false);
    assistant.close();
}
