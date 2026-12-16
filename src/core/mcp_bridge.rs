use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct McpSettings {
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpRequest {
    pub id: String,
    pub client_name: String,
    pub tool: String,
    #[serde(default)]
    pub args: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpResponse {
    pub id: String,
    pub ok: bool,
    #[serde(default)]
    pub result: Value,
    #[serde(default)]
    pub error: Option<String>,
}

pub struct PendingMcpCall {
    pub request: McpRequest,
    pub responder: mpsc::Sender<McpResponse>,
}

pub struct McpBridgeHandle {
    socket_path: PathBuf,
    shutdown: Arc<AtomicBool>,
    receiver: mpsc::Receiver<PendingMcpCall>,
}

impl Drop for McpBridgeHandle {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = fs::remove_file(&self.socket_path);
    }
}

impl McpBridgeHandle {
    pub fn start(socket_path: PathBuf) -> Result<Self, String> {
        if let Some(parent) = socket_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Failed creating runtime socket dir: {err}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
            }
        }
        if socket_path.exists() {
            let _ = fs::remove_file(&socket_path);
        }
        let listener = UnixListener::bind(&socket_path).map_err(|err| {
            format!(
                "Failed binding agent socket {}: {err}",
                socket_path.display()
            )
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600))
                .map_err(|err| format!("Failed chmod 0600 on agent socket: {err}"))?;
        }
        listener
            .set_nonblocking(true)
            .map_err(|err| format!("Failed configuring nonblocking socket: {err}"))?;

        let (tx, rx) = mpsc::channel::<PendingMcpCall>();
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&shutdown);

        thread::Builder::new()
            .name("pane-mcp-socket".to_string())
            .spawn(move || {
                while !stop_flag.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _addr)) => {
                            let call_tx = tx.clone();
                            thread::spawn(move || handle_unix_client(stream, call_tx));
                        }
                        Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(40));
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|err| format!("Failed spawning MCP socket listener thread: {err}"))?;

        Ok(Self {
            socket_path,
            shutdown,
            receiver: rx,
        })
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    pub fn try_recv(&self) -> Option<PendingMcpCall> {
        self.receiver.try_recv().ok()
    }
}

pub fn default_socket_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("pane").join("agent.sock")
}

fn handle_unix_client(stream: UnixStream, tx: mpsc::Sender<PendingMcpCall>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let Ok(writer_stream) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
        return;
    }
    let response = match serde_json::from_str::<McpRequest>(line.trim()) {
        Ok(req) => {
            let req_id = req.id.clone();
            let (resp_tx, resp_rx) = mpsc::channel();
            if tx
                .send(PendingMcpCall {
                    request: req,
                    responder: resp_tx,
                })
                .is_err()
            {
                McpResponse {
                    id: req_id,
                    ok: false,
                    result: Value::Null,
                    error: Some("Pane browser bridge is shutting down.".to_string()),
                }
            } else {
                resp_rx
                    .recv_timeout(Duration::from_secs(60))
                    .unwrap_or_else(|_| McpResponse {
                        id: req_id,
                        ok: false,
                        result: Value::Null,
                        error: Some(
                            "Timed out waiting for user consent or tab response.".to_string(),
                        ),
                    })
            }
        }
        Err(err) => McpResponse {
            id: String::new(),
            ok: false,
            result: Value::Null,
            error: Some(format!("Malformed request JSON: {err}")),
        },
    };
    if let Ok(mut encoded) = serde_json::to_string(&response) {
        encoded.push('\n');
        let mut writer = io::BufWriter::new(writer_stream);
        let _ = writer.write_all(encoded.as_bytes());
        let _ = writer.flush();
    }
}

pub fn call_daemon_socket(socket_path: &Path, request: &McpRequest) -> Result<McpResponse, String> {
    let mut stream = UnixStream::connect(socket_path).map_err(|err| {
        format!(
            "Cannot connect to Pane agent socket ({}): {err}. Enable Coding Agent MCP in Settings → Sync & AI while Pane is running.",
            socket_path.display()
        )
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(65)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let mut line = serde_json::to_string(request)
        .map_err(|err| format!("Failed serializing request: {err}"))?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|err| format!("Failed writing to agent socket: {err}"))?;
    stream
        .flush()
        .map_err(|err| format!("Failed flushing agent socket: {err}"))?;

    let mut reader = BufReader::new(stream);
    let mut reply_line = String::new();
    reader
        .read_line(&mut reply_line)
        .map_err(|err| format!("Failed reading agent socket reply: {err}"))?;
    serde_json::from_str(reply_line.trim())
        .map_err(|err| format!("Invalid reply from Pane browser: {err}"))
}

pub fn run_stdio_server() -> Result<(), String> {
    let socket = default_socket_path();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let client_name = std::env::var("PANE_MCP_CLIENT")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Coding Agent".to_string());

    for raw_line in stdin.lock().lines() {
        let line = raw_line.map_err(|err| format!("stdin read failed: {err}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(reply) = handle_jsonrpc_message(trimmed, &client_name, |req| {
            call_daemon_socket(&socket, &req)
        }) {
            writeln!(out, "{reply}").map_err(|err| format!("stdout write failed: {err}"))?;
            out.flush()
                .map_err(|err| format!("stdout flush failed: {err}"))?;
        }
    }
    Ok(())
}

pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "list_tabs",
            "description": "List open tabs across Pane spaces (excluding private incognito tab contents).",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "get_active_tab",
            "description": "Return the currently active non-incognito tab metadata (id, title, url).",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "open_url",
            "description": "Open an http/https or pane:// URL in a new tab in the active space.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "URL to open" }
                },
                "required": ["url"],
                "additionalProperties": false
            }
        },
        {
            "name": "read_page_text",
            "description": "Read visible document text from the active or specified non-incognito tab.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Optional target tab UUID" }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "eval_js",
            "description": "Evaluate JavaScript in the active or specified non-incognito tab (requires user session approval).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "script": { "type": "string", "description": "JavaScript expression or body to run" },
                    "tab_id": { "type": "string", "description": "Optional target tab UUID" }
                },
                "required": ["script"],
                "additionalProperties": false
            }
        }
    ])
}

pub fn handle_jsonrpc_message<F>(raw_json: &str, client_name: &str, dispatcher: F) -> Option<String>
where
    F: FnOnce(McpRequest) -> Result<McpResponse, String>,
{
    let msg: Value = match serde_json::from_str(raw_json) {
        Ok(v) => v,
        Err(err) => {
            return Some(
                json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {err}") }
                })
                .to_string(),
            );
        }
    };

    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));

    if method == "notifications/initialized" || method.starts_with("notifications/") {
        return None;
    }
    let Some(req_id) = id else {
        return None;
    };

    let response = match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "pane-browser",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        }),
        "ping" => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {}
        }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": { "tools": tool_definitions() }
        }),
        "tools/call" => {
            let tool = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            if tool.is_empty() {
                json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": { "code": -32602, "message": "Missing tool name in params.name" }
                })
            } else {
                let bridge_req = McpRequest {
                    id: req_id.to_string(),
                    client_name: client_name.to_string(),
                    tool,
                    args,
                };
                match dispatcher(bridge_req) {
                    Ok(resp) if resp.ok => {
                        let text = match &resp.result {
                            Value::String(s) => s.clone(),
                            other => serde_json::to_string_pretty(other)
                                .unwrap_or_else(|_| other.to_string()),
                        };
                        json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": {
                                "content": [{ "type": "text", "text": text }],
                                "isError": false
                            }
                        })
                    }
                    Ok(resp) => json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": resp.error.unwrap_or_else(|| "Tool rejected by user.".to_string())
                            }],
                            "isError": true
                        }
                    }),
                    Err(err) => json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": [{ "type": "text", "text": err }],
                            "isError": true
                        }
                    }),
                }
            }
        }
        other => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": { "code": -32601, "message": format!("Method not found: {other}") }
        }),
    };
    Some(response.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonrpc_initialize_and_tools_list_match_mcp_schema() {
        let init = handle_jsonrpc_message(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            "TestAgent",
            |_| unreachable!(),
        )
        .expect("init reply");
        let parsed: Value = serde_json::from_str(&init).expect("valid json");
        assert_eq!(parsed["result"]["serverInfo"]["name"], "pane-browser");

        let list = handle_jsonrpc_message(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            "TestAgent",
            |_| unreachable!(),
        )
        .expect("tools/list reply");
        let parsed_list: Value = serde_json::from_str(&list).expect("valid json");
        let tools = parsed_list["result"]["tools"]
            .as_array()
            .expect("tools array");
        assert_eq!(tools.len(), 5);

        let notify = handle_jsonrpc_message(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "TestAgent",
            |_| unreachable!(),
        );
        assert!(notify.is_none());
    }

    #[test]
    fn jsonrpc_tools_call_forwards_and_formats_response() {
        let out = handle_jsonrpc_message(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"list_tabs","arguments":{}}}"#,
            "ClaudeCode",
            |req| {
                assert_eq!(req.tool, "list_tabs");
                assert_eq!(req.client_name, "ClaudeCode");
                Ok(McpResponse {
                    id: req.id,
                    ok: true,
                    result: json!([{"title": "Pane", "url": "https://example.com"}]),
                    error: None,
                })
            },
        )
        .expect("call reply");
        let parsed: Value = serde_json::from_str(&out).expect("valid json");
        assert_eq!(parsed["result"]["isError"], false);
        assert!(parsed["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("example.com"));
    }
}
