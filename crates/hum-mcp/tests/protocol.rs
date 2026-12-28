//! The protocol alone: a line in, a line out.

mod common;

use common::{call, text_of, Demo};
use hum_mcp::{Rpc, HANDSHAKE, MODERN};
use serde_json::{json, Value};

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

fn one(line: Option<String>) -> Option<Value> {
    let line = line?;
    assert!(!line.contains('\n'), "an answer is one line: {line}");
    Some(serde_json::from_str(&line).unwrap())
}

fn ask(rpc: &mut Rpc, tools: &mut Demo, message: Value) -> Option<Value> {
    one(rpc.line(&message.to_string(), tools))
}

/// Asks a new connection that has not seen `initialize`.
fn fresh(message: Value) -> Value {
    ask(&mut Rpc::new(), &mut Demo::new(), message).expect("an answer")
}

/// Asks a connection of the older kind.
fn older(message: Value) -> Value {
    let (mut rpc, mut tools) = (Rpc::new(), Demo::new());
    ask(&mut rpc, &mut tools, json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}})).unwrap();
    ask(&mut rpc, &mut tools, message).expect("an answer")
}

fn modern(id: u64, method: &str, mut params: Value) -> Value {
    params["_meta"] = json!({VERSION_KEY: MODERN, CLIENT_KEY: {}});
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn code(answer: &Value) -> i64 {
    answer["error"]["code"].as_i64().unwrap_or_else(|| panic!("no error in {answer}"))
}

#[test]
fn the_older_way_begins_with_initialize_and_gets_the_version_it_asked_for() {
    for version in HANDSHAKE {
        let params = json!({"protocolVersion": version, "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}});
        let answer = fresh(json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": params}));
        assert_eq!(answer, json!({"jsonrpc": "2.0", "id": 0, "result": {
            "protocolVersion": version, "capabilities": {"tools": {}}, "instructions": "A demo. Call echo.",
            "serverInfo": {"name": "hum", "title": "Hum", "version": hum_mcp::VERSION}}}));
    }
}

#[test]
fn an_unknown_version_in_initialize_is_offered_our_newest_of_that_kind() {
    for asked in [json!("1999-01-01"), json!(MODERN), json!(7), Value::Null] {
        let params = json!({"protocolVersion": asked});
        let answer = fresh(json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": params}));
        assert_eq!(answer["result"]["protocolVersion"], "2025-11-25");
    }
}

#[test]
fn the_older_way_gets_none_of_the_newer_fields() {
    let list = older(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}));
    assert_eq!(list["result"].as_object().unwrap().keys().collect::<Vec<_>>(), ["tools"]);
    let done = older(call(2, "echo", json!({"text": "hi"})));
    assert_eq!(done["result"], json!({"content": [{"type": "text", "text": "hi"}], "isError": false}));
    assert_eq!(older(json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}))["result"], json!({}));
}

#[test]
fn the_current_way_needs_no_beginning_and_marks_every_result() {
    let discover = fresh(modern(1, "server/discover", json!({})));
    let server = json!({SERVER_KEY: {"name": "hum", "title": "Hum", "version": hum_mcp::VERSION}});
    assert_eq!(discover["result"], json!({"resultType": "complete", "supportedVersions": [MODERN],
        "capabilities": {"tools": {}}, "instructions": "A demo. Call echo.", "ttlMs": 0, "cacheScope": "private",
        "_meta": server}));

    let list = &fresh(modern(2, "tools/list", json!({})))["result"];
    assert_eq!((&list["resultType"], &list["ttlMs"], &list["cacheScope"]), (&json!("complete"), &json!(0), &json!("private")));
    assert_eq!(list["_meta"], server);

    let done = &fresh(modern(3, "tools/call", json!({"name": "echo", "arguments": {"text": "hi"}})))["result"];
    assert_eq!((&done["resultType"], &done["isError"]), (&json!("complete"), &json!(false)));
    assert_eq!(done["_meta"], server);
}

#[test]
fn a_tool_is_listed_with_its_schema_and_all_four_hints() {
    let list = fresh(modern(1, "tools/list", json!({})));
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 7);
    assert_eq!(tools[0], json!({"name": "echo", "title": "The echo tool", "description": "Does echo.",
        "inputSchema": {"type": "object"},
        "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}}));
}

#[test]
fn a_version_we_do_not_speak_is_refused_with_those_we_do() {
    for wrong in ["2025-11-25", "2099-01-01"] {
        let mut message = modern(1, "tools/list", json!({}));
        message["params"]["_meta"][VERSION_KEY] = json!(wrong);
        let answer = fresh(message);
        assert_eq!(code(&answer), -32022);
        assert_eq!(answer["error"]["data"], json!({"supported": [MODERN], "requested": wrong}));
    }
}

#[test]
fn a_request_without_its_version_is_refused_unless_initialize_came_before() {
    let bare = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
    assert_eq!(code(&fresh(bare.clone())), -32602);
    assert!(older(bare)["result"]["tools"].is_array());

    let mut half = modern(1, "tools/list", json!({}));
    half["params"]["_meta"].as_object_mut().unwrap().remove(CLIENT_KEY);
    assert_eq!(code(&fresh(half)), -32602);
    let mut odd = modern(1, "tools/list", json!({}));
    odd["params"]["_meta"][VERSION_KEY] = json!(20260728);
    assert_eq!(code(&older(odd)), -32602);
}

#[test]
fn both_ways_can_be_mixed_on_one_connection() {
    let (mut rpc, mut tools) = (Rpc::new(), Demo::new());
    let mut ask = |m| ask(&mut rpc, &mut tools, m).unwrap();
    assert!(ask(modern(1, "tools/list", json!({})))["result"]["resultType"].is_string());
    ask(json!({"jsonrpc": "2.0", "id": 2, "method": "initialize", "params": {}}));
    assert!(ask(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}))["result"]["resultType"].is_null());
    assert!(ask(modern(4, "tools/list", json!({})))["result"]["resultType"].is_string());
}

#[test]
fn methods_of_the_other_way_and_of_things_we_do_not_offer_are_not_found() {
    for method in ["resources/list", "prompts/list", "subscriptions/listen", "ping", "no/such"] {
        assert_eq!(code(&fresh(modern(1, method, json!({})))), -32601, "{method}");
    }
    for method in ["resources/list", "server/discover", "logging/setLevel"] {
        assert_eq!(code(&older(json!({"jsonrpc": "2.0", "id": 1, "method": method}))), -32601, "{method}");
    }
}

#[test]
fn a_call_of_an_unknown_tool_or_of_the_wrong_shape_is_an_error_of_the_protocol() {
    for params in [
        json!({"name": "no_such_tool"}),
        json!({"arguments": {}}),
        json!({"name": 5}),
        json!({"name": "echo", "arguments": [1]}),
        json!({"name": "echo", "arguments": "text"}),
    ] {
        assert_eq!(code(&fresh(modern(1, "tools/call", params.clone()))), -32602, "{params}");
    }
    assert_eq!(code(&older(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": [1]}))), -32602);
    assert_eq!(code(&fresh(modern(1, "tools/list", json!({"cursor": "x"})))), -32602);
}

#[test]
fn a_call_may_leave_its_arguments_out() {
    assert_eq!(text_of(&fresh(modern(1, "tools/call", json!({"name": "echo"})))), "nothing");
    assert_eq!(text_of(&fresh(modern(1, "tools/call", json!({"name": "echo", "arguments": null})))), "nothing");
}

#[test]
fn a_tool_that_fails_or_panics_gives_a_result_that_says_so_and_the_next_call_works() {
    let (mut rpc, mut tools) = (Rpc::already_greeted(), Demo::new());
    let failed = ask(&mut rpc, &mut tools, call(1, "fail", json!({}))).unwrap();
    assert_eq!(failed["result"]["isError"], true);
    assert_eq!(text_of(&failed), "Row 071 is outside. Nothing was changed.");
    let crashed = ask(&mut rpc, &mut tools, call(2, "crash", json!({}))).unwrap();
    assert_eq!((&crashed["id"], &crashed["result"]["isError"]), (&json!(2), &json!(true)));
    assert!(text_of(&crashed).contains("the crash tool crashes"));
    assert_eq!(text_of(&ask(&mut rpc, &mut tools, call(3, "echo", json!({"text": "on"}))).unwrap()), "on");
}

#[test]
fn a_picture_and_data_come_as_the_protocol_wants_them() {
    let picture = fresh(modern(1, "tools/call", json!({"name": "picture"})));
    assert_eq!(picture["result"]["content"], json!([{"type": "text", "text": "a wave"},
        {"type": "image", "data": "iVBORw==", "mimeType": "image/png"}]));
    let data = fresh(modern(1, "tools/call", json!({"name": "data"})));
    assert_eq!(data["result"]["structuredContent"], json!({"peak": -1.5}));
}

#[test]
fn an_id_comes_back_as_it_was() {
    for id in [json!("a-1"), json!("7"), json!(7), json!(-3), json!(0), json!(u64::MAX)] {
        assert_eq!(older(call(id.clone(), "echo", json!({})))["id"], id);
    }
}

#[test]
fn an_id_of_the_wrong_kind_is_not_repeated() {
    for id in [Value::Null, json!(1.5), json!({"a": 1}), json!([1]), json!(true)] {
        let answer = older(call(id.clone(), "echo", json!({})));
        assert_eq!(code(&answer), -32600, "{id}");
        assert!(answer.get("id").is_none(), "{answer}");
    }
}

#[test]
fn broken_lines_get_an_error_without_an_id_and_blank_ones_nothing() {
    let (mut rpc, mut tools) = (Rpc::new(), Demo::new());
    let deep = "[".repeat(100_000);
    for (line, expected) in [
        ("{\"jsonrpc\":", -32700),
        ("hello", -32700),
        (deep.as_str(), -32700),
        ("5", -32600),
        ("\"text\"", -32600),
        ("[]", -32600),
        ("{}", -32600),
        ("{\"jsonrpc\":\"2.0\",\"method\":5}", -32600),
    ] {
        let answer = one(rpc.line(line, &mut tools)).unwrap();
        assert_eq!(code(&answer), expected, "{answer}");
        assert!(answer.get("id").is_none(), "{answer}");
    }
    assert_eq!(rpc.line(" \r\n", &mut tools), None);
}

#[test]
fn a_request_that_is_not_json_rpc_2_is_refused_by_its_id() {
    let answer = older(json!({"id": 4, "method": "tools/list"}));
    assert_eq!((code(&answer), &answer["id"]), (-32600, &json!(4)));
}

#[test]
fn notifications_and_stray_answers_are_never_answered() {
    for message in [
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 99}}),
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": 5}),
        json!({"jsonrpc": "2.0", "method": "no/such", "params": []}),
        json!({"jsonrpc": "2.0", "method": "tools/call", "params": {"name": "echo"}}),
        json!({"jsonrpc": "2.0", "id": 1, "result": {}}),
        json!({"jsonrpc": "2.0", "id": 1, "error": {"code": 1, "message": "x"}}),
    ] {
        let mut tools = Demo::new();
        assert_eq!(ask(&mut Rpc::already_greeted(), &mut tools, message.clone()), None, "{message}");
        assert!(tools.log.is_empty(), "a notification must not call a tool");
    }
}

#[test]
fn an_array_is_answered_with_an_array_without_the_notifications() {
    let (mut rpc, mut tools) = (Rpc::already_greeted(), Demo::new());
    let note = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let ping = json!({"jsonrpc": "2.0", "id": "p", "method": "ping"});
    let all = json!([note, ping, call(2, "echo", json!({"text": "x"})), 5]);
    let answer = ask(&mut rpc, &mut tools, all).unwrap();
    let mut ids: Vec<String> = answer.as_array().unwrap().iter().map(|a| a["id"].to_string()).collect();
    ids.sort();
    assert_eq!(ids, ["\"p\"", "2", "null"]);
    assert_eq!(ask(&mut rpc, &mut tools, json!([note])), None);
    // With work that is put off, the array waits for it.
    assert_eq!(ask(&mut rpc, &mut tools, json!([ping, call(3, "slow", json!({"times": 1}))])), None);
    assert_eq!(rpc.more(&mut tools), None);
    assert_eq!(one(rpc.more(&mut tools)).unwrap().as_array().unwrap().len(), 2);
}

#[test]
fn an_array_that_asks_for_too_much_is_refused_whole() {
    let mut tools = Demo::new();
    let all = Value::Array((0..101).map(|i| call(i, "echo", json!({}))).collect());
    assert_eq!(code(&ask(&mut Rpc::already_greeted(), &mut tools, all).unwrap()), -32600);
    assert!(tools.log.is_empty());
}

#[test]
fn text_with_line_breaks_stays_on_one_line_and_comes_back_whole() {
    let text = "a\nb\r\n\"c\" \u{2028} \u{0} \\ \u{1F39B} é";
    assert_eq!(text_of(&older(call(1, "echo", json!({"text": text})))), text);
}

#[test]
fn work_that_is_put_off_is_answered_when_it_is_done() {
    let (mut rpc, mut tools) = (Rpc::already_greeted(), Demo::new());
    assert_eq!(ask(&mut rpc, &mut tools, call("r", "slow", json!({"times": 2}))), None);
    assert!(rpc.is_busy());
    assert_eq!(text_of(&ask(&mut rpc, &mut tools, call(2, "echo", json!({"text": "meanwhile"}))).unwrap()), "meanwhile");
    assert_eq!(rpc.more(&mut tools), None);
    assert_eq!(rpc.more(&mut tools), None);
    let done = one(rpc.more(&mut tools)).unwrap();
    assert_eq!((&done["id"], text_of(&done)), (&json!("r"), "slow 1 done"));
    assert!(!rpc.is_busy());
    assert_eq!(rpc.more(&mut tools), None);
}

#[test]
fn a_cancelled_call_is_stopped_and_never_answered() {
    let (mut rpc, mut tools) = (Rpc::already_greeted(), Demo::new());
    ask(&mut rpc, &mut tools, call(7, "slow", json!({})));
    let cancel = |id: Value| json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": id}});
    // The same number as a string is another id.
    ask(&mut rpc, &mut tools, cancel(json!("7")));
    assert!(tools.cancelled.is_empty());
    assert_eq!(ask(&mut rpc, &mut tools, cancel(json!(7))), None);
    assert_eq!(tools.cancelled, [1]);
    assert_eq!(rpc.more(&mut tools), None);
}

#[test]
fn leaving_stops_the_work_that_was_put_off() {
    let (mut rpc, mut tools) = (Rpc::already_greeted(), Demo::new());
    ask(&mut rpc, &mut tools, call(1, "slow", json!({})));
    ask(&mut rpc, &mut tools, call(2, "slow", json!({})));
    rpc.leave(&mut tools);
    assert_eq!(tools.cancelled, [1, 2]);
    assert!(!rpc.is_busy());
}

#[test]
fn more_than_twenty_unfinished_calls_are_turned_away_in_plain_words() {
    let (mut rpc, mut tools) = (Rpc::already_greeted(), Demo::new());
    tools.hold = true;
    for id in 0..20 {
        assert_eq!(ask(&mut rpc, &mut tools, call(id, "slow", json!({}))), None);
    }
    let refused = ask(&mut rpc, &mut tools, call(20, "echo", json!({}))).unwrap();
    assert_eq!(refused["result"]["isError"], true);
    assert!(text_of(&refused).contains("Nothing was done"));
}
