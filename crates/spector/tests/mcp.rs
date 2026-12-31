//! Runs the program as a client with a language model does.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// Talks to the server through the protocol, as a program with a model does.
#[test]
fn speaks_the_protocol() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_spector"))
        .arg("mcp")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut ask = |id: u32, method: &str, params: Value| -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        writeln!(input, "{request}").unwrap();
        if id == 1 {
            let ready = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
            let answer = output.next().unwrap().unwrap();
            writeln!(input, "{ready}").unwrap();
            return serde_json::from_str(&answer).unwrap();
        }
        serde_json::from_str(&output.next().unwrap().unwrap()).unwrap()
    };
    let hello = json!({
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": { "name": "test", "version": "1" }
    });
    let answer = ask(1, "initialize", hello);
    assert_eq!(answer["result"]["serverInfo"]["name"], "spector");
    let answer = ask(2, "tools/list", json!({}));
    let tools = answer["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 20, "{answer}");
    let play = tools.iter().find(|tool| tool["name"] == "play").unwrap();
    assert_eq!(play["annotations"]["readOnlyHint"], true);
    let call = json!({ "name": "play", "arguments": { "commands": ["mirar carta"] } });
    let answer = ask(3, "tools/call", call);
    let text = answer["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("sobre amarillento"), "{text}");
    let call = json!({ "name": "undo", "arguments": {} });
    let answer = ask(4, "tools/call", call);
    assert_eq!(answer["result"]["isError"], true, "{answer}");
    drop(input);
    assert!(child.wait().unwrap().success());
}
