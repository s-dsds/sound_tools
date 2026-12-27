//! One message of the protocol, understood. Both of its shapes: the older one, which begins with `initialize`, and
//! the current one, where every request says its version. The section numbers are those of
//! `docs/design/reference/mcp.md`.

use crate::tools::{Reply, Table, Tool};
use crate::VERSION;
use serde_json::{json, Value};

/// The version that needs no handshake.
pub const MODERN: &str = "2026-07-28";
/// The versions that begin with `initialize`, newest first.
pub const HANDSHAKE: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub(crate) const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
pub(crate) const CLIENT_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

pub(crate) const PARSE_ERROR: i64 = -32700;
pub(crate) const INVALID_REQUEST: i64 = -32600;
pub(crate) const NO_METHOD: i64 = -32601;
pub(crate) const INVALID_PARAMS: i64 = -32602;
pub(crate) const INTERNAL: i64 = -32603;
pub(crate) const HEADER_MISMATCH: i64 = -32020;
pub(crate) const WRONG_VERSION: i64 = -32022;

/// More messages than this in one array are refused, or a short line could ask for an endless answer.
const LONGEST_BATCH: usize = 100;

/// What can be said without calling a tool.
#[derive(Clone, Copy)]
pub(crate) struct Offer<'a> {
    pub tools: &'a [Tool],
    pub instructions: &'a str,
}

impl<'a> From<&'a Table> for Offer<'a> {
    fn from(table: &'a Table) -> Self {
        Offer { tools: &table.tools, instructions: &table.instructions }
    }
}

/// What a message asks of us.
#[derive(Debug)]
pub(crate) enum Step {
    /// Answered already.
    Answer(Value),
    Nothing,
    Call(Call),
    /// Whoever asked for the call with this id no longer wants it.
    Cancel(Value),
}

/// A call that is sound as far as the protocol goes: the tool exists, the arguments are an object or missing.
#[derive(Debug)]
pub(crate) struct Call {
    pub id: Value,
    pub modern: bool,
    params: Value,
}

impl Call {
    pub fn name(&self) -> &str {
        self.params["name"].as_str().unwrap_or("")
    }

    pub fn arguments(&self) -> Value {
        Some(&self.params["arguments"]).filter(|a| a.is_object()).cloned().unwrap_or_else(|| json!({}))
    }

    pub fn answer(&self, reply: &Reply) -> Value {
        answer(&self.id, self.modern, reply)
    }

    /// The message once more, to pass it on.
    pub fn to_json(&self) -> Value {
        json!({"jsonrpc": "2.0", "id": self.id, "method": "tools/call", "params": self.params})
    }
}

pub(crate) fn answer(id: &Value, modern: bool, reply: &Reply) -> Value {
    result(id, modern, reply.to_json(modern))
}

pub(crate) fn cancelled(id: &Value) -> Value {
    json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": id}})
}

/// Everything one line asks for. `array`: the answers belong into one array.
pub(crate) struct Asked {
    pub array: bool,
    pub steps: Vec<Step>,
}

impl Asked {
    fn one(step: Step) -> Asked {
        Asked { array: false, steps: vec![step] }
    }
}

/// `greeted` is true once this connection has sent `initialize`.
pub(crate) fn read(line: &[u8], greeted: &mut bool, offer: Offer) -> Asked {
    match serde_json::from_slice::<Value>(line) {
        Err(_) => Asked::one(Step::Answer(nameless(PARSE_ERROR, "Parse error"))),
        Ok(Value::Array(all)) if all.is_empty() || all.len() > LONGEST_BATCH => {
            Asked::one(Step::Answer(nameless(INVALID_REQUEST, "Invalid Request: an array must hold 1 to 100 messages")))
        }
        Ok(Value::Array(all)) => {
            Asked { array: true, steps: all.into_iter().map(|m| step(m, greeted, offer)).collect() }
        }
        Ok(one) => Asked::one(step(one, greeted, offer)),
    }
}

/// The answer to a line that was longer than we take.
pub(crate) fn too_long() -> Value {
    nameless(INVALID_REQUEST, "Invalid Request: the message is too long")
}

/// An error for a message whose id could not be read: the id is left out, this protocol allows no null (1.1).
pub(crate) fn nameless(code: i64, text: &str) -> Value {
    json!({"jsonrpc": "2.0", "error": {"code": code, "message": text}})
}

pub(crate) struct Fault {
    code: i64,
    text: String,
    data: Option<Value>,
}

fn fault<T>(code: i64, text: impl Into<String>) -> Result<T, Fault> {
    Err(Fault { code, text: text.into(), data: None })
}

pub(crate) fn error(id: &Value, code: i64, text: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}})
}

fn result(id: &Value, modern: bool, mut result: Value) -> Value {
    if modern {
        result["resultType"] = json!("complete");
        result["_meta"] = json!({SERVER_KEY: server_info()});
    }
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn server_info() -> Value {
    json!({"name": "hum", "title": "Hum", "version": VERSION})
}

fn is_id(id: &Value) -> bool {
    id.is_string() || id.is_i64() || id.is_u64()
}

fn step(message: Value, greeted: &mut bool, offer: Offer) -> Step {
    let id = message.get("id").filter(|id| is_id(id)).cloned();
    let invalid = |text: &str| {
        Step::Answer(match &id {
            Some(id) => error(id, INVALID_REQUEST, text),
            None => nameless(INVALID_REQUEST, text),
        })
    };
    let Some(method) = message["method"].as_str() else {
        // We ask nothing, so an answer from the other side is a stray one.
        if message.get("result").is_some() || message.get("error").is_some() {
            return Step::Nothing;
        }
        return invalid("Invalid Request");
    };
    if message.get("id").is_none() {
        // A notification is never answered, not even a wrong one.
        let target = &message["params"]["requestId"];
        return match method {
            "notifications/cancelled" if is_id(target) => Step::Cancel(target.clone()),
            _ => Step::Nothing,
        };
    }
    let Some(id) = &id else { return invalid("Invalid Request: the id must be a string or an integer") };
    if message["jsonrpc"] != "2.0" {
        return invalid("Invalid Request: jsonrpc must be \"2.0\"");
    }
    if !(message["params"].is_object() || message["params"].is_null()) {
        return Step::Answer(error(id, INVALID_PARAMS, "params must be an object"));
    }
    let params = &message["params"];
    let done = version_of(method, params, *greeted).and_then(|modern| {
        *greeted |= method == "initialize";
        Ok((modern, request(method, params, modern, offer)?))
    });
    match done {
        Ok((modern, Some(body))) => Step::Answer(result(id, modern, body)),
        Ok((modern, None)) => Step::Call(Call { id: id.clone(), modern, params: params.clone() }),
        Err(fault) => {
            let mut answer = error(id, fault.code, &fault.text);
            if let Some(data) = fault.data {
                answer["error"]["data"] = data;
            }
            Step::Answer(answer)
        }
    }
}

/// Which shape a request has (1.5): true for the current one.
fn version_of(method: &str, params: &Value, greeted: bool) -> Result<bool, Fault> {
    if method == "initialize" {
        return Ok(false);
    }
    match &params["_meta"][VERSION_KEY] {
        Value::String(v) if v == MODERN && params["_meta"][CLIENT_KEY].is_object() => Ok(true),
        Value::String(v) if v == MODERN => fault(INVALID_PARAMS, format!("missing _meta field {CLIENT_KEY}")),
        Value::String(v) => Err(Fault {
            code: WRONG_VERSION,
            text: "Unsupported protocol version".into(),
            data: Some(json!({"supported": [MODERN], "requested": v})),
        }),
        Value::Null if greeted || method == "ping" => Ok(false),
        Value::Null => fault(INVALID_PARAMS, format!("missing _meta field {VERSION_KEY}, and no initialize before")),
        _ => fault(INVALID_PARAMS, format!("_meta field {VERSION_KEY} must be a string")),
    }
}

/// The result of a request; `None` for a call, which is somebody else's to answer.
fn request(method: &str, params: &Value, modern: bool, offer: Offer) -> Result<Option<Value>, Fault> {
    let tools = || Value::Array(offer.tools.iter().map(Tool::to_json).collect());
    Ok(Some(match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or("");
            let version = HANDSHAKE.into_iter().find(|v| *v == asked).unwrap_or(HANDSHAKE[0]);
            json!({"protocolVersion": version, "capabilities": {"tools": {}}, "serverInfo": server_info(),
                "instructions": offer.instructions})
        }
        "ping" if !modern => json!({}),
        "server/discover" if modern => json!({"supportedVersions": [MODERN], "capabilities": {"tools": {}},
            "instructions": offer.instructions, "ttlMs": 0, "cacheScope": "private"}),
        "tools/list" if !params["cursor"].is_null() => return fault(INVALID_PARAMS, "unknown cursor"),
        "tools/list" if modern => json!({"tools": tools(), "ttlMs": 0, "cacheScope": "private"}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let Some(name) = params["name"].as_str() else { return fault(INVALID_PARAMS, "tools/call needs a name") };
            if !(params["arguments"].is_object() || params["arguments"].is_null()) {
                return fault(INVALID_PARAMS, "arguments must be an object");
            }
            if !offer.tools.iter().any(|t| t.name == name) {
                let name: String = name.chars().take(100).collect();
                return fault(INVALID_PARAMS, format!("Unknown tool: {name}"));
            }
            return Ok(None);
        }
        _ => {
            let method: String = method.chars().take(100).collect();
            return fault(NO_METHOD, format!("Method not found: {method}"));
        }
    }))
}
