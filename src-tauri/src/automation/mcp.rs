use serde_json::{Value, json};
use tiny_http::{Header, Request, Response};
pub(crate) fn header(request: &Request, name: &str) -> Option<String> {
    request
        .headers()
        .iter()
        .find(|header| header.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|header| header.value.as_str().to_string())
}

fn json_header() -> Header {
    Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).expect("static header")
}

pub(crate) fn reply(request: Request, status: u16, body: Option<Value>) {
    let response = match body {
        Some(body) => Response::from_string(body.to_string())
            .with_status_code(status)
            .with_header(json_header()),
        None => Response::from_string(String::new()).with_status_code(status),
    };
    let _ = request.respond(response);
}

/// Browsers send an Origin; MCP clients don't. Refuse pages that try to reach the server.
pub(crate) fn origin_allowed(origin: Option<&str>) -> bool {
    match origin {
        None => true,
        Some(origin) => {
            let origin = origin.trim().to_ascii_lowercase();
            let local = |host: &str| {
                origin
                    .strip_prefix(host)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
            };
            origin == "null" || local("http://127.0.0.1") || local("http://localhost")
        }
    }
}
pub(crate) fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

pub(crate) fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}
