use serde_json::{Value, json};

use super::{Fault, Server};

fn call(name: &str, args: &Value) -> Result<Value, Fault> {
    match name {
        "echo" => Ok(args.clone()),
        "strict" => Err(Fault::arguments("missing `file`".to_owned())),
        _ => Err(Fault::unknown(name)),
    }
}

fn ask(line: &str) -> Option<Value> {
    let server = Server {
        name: "arc",
        version: "0.0.0",
        tools: json!({ "tools": [] }),
        call,
    };
    server
        .answer(line)
        .map(|text| serde_json::from_str(&text).unwrap())
}

#[test]
fn a_request_gets_one_answer_with_its_own_id() {
    let asked = json!({ "id": 7, "method": "tools/call", "params": { "name": "echo", "arguments": { "a": 1 } } });
    assert_eq!(
        ask(&asked.to_string()),
        Some(json!({ "jsonrpc": "2.0", "id": 7, "result": { "a": 1 } }))
    );
}

#[test]
fn a_notification_and_a_blank_line_get_no_answer() {
    assert_eq!(ask(r#"{"method":"notifications/initialized"}"#), None);
    assert_eq!(ask("  "), None);
}

#[test]
fn each_mistake_has_its_own_code() {
    let code = |line: &str| ask(line).unwrap()["error"]["code"].as_i64().unwrap();
    assert_eq!(code("{"), -32700);
    assert_eq!(code(r#"{"id":1}"#), -32600);
    assert_eq!(code(r#"{"id":1,"method":"nothing"}"#), -32601);
    assert_eq!(
        code(r#"{"id":1,"method":"tools/call","params":{"name":"nothing"}}"#),
        -32601
    );
    assert_eq!(
        code(r#"{"id":1,"method":"tools/call","params":{"name":"strict"}}"#),
        -32602
    );
}

#[test]
fn a_session_answers_line_by_line_until_the_input_ends() {
    let server = Server {
        name: "arc",
        version: "0.0.0",
        tools: json!({ "tools": [] }),
        call,
    };
    let mut output = Vec::new();
    let input = "{\"id\":1,\"method\":\"ping\"}\n\n{\"id\":2,\"method\":\"tools/list\"}\n";
    server.serve(input.as_bytes(), &mut output).unwrap();
    assert_eq!(String::from_utf8(output).unwrap().lines().count(), 2);
}
