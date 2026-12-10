//! Minimal MCP (Model Context Protocol) client over stdio.
//!
//! Servers are spawned from `config.mcp_servers`, spoken to with
//! newline-delimited JSON-RPC: `initialize`, `notifications/initialized`,
//! `tools/list`, then `tools/call` during chat requests (OpenAI-compatible
//! providers only; see api.rs).

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::api::ApiEvent;
use crate::config::McpServerConfig;

#[derive(Debug, Clone)]
pub struct McpTool {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

pub struct McpClient {
    pub name: String,
    pub tools: Vec<McpTool>,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// Tool names are exposed to models as `{server}__{tool}`; sanitize the
/// server part so it is a valid identifier fragment.
pub fn sanitize_name(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect()
}

impl McpClient {
    fn send(&mut self, method: &str, params: Value) -> Result<u64, String> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let mut line = req.to_string();
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .map_err(|e| format!("write to {}: {e}", self.name))?;
        self.stdin
            .flush()
            .map_err(|e| format!("flush to {}: {e}", self.name))?;
        Ok(id)
    }

    fn notify(&mut self, method: &str) -> Result<(), String> {
        let req = json!({ "jsonrpc": "2.0", "method": method });
        let mut line = req.to_string();
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .map_err(|e| format!("write to {}: {e}", self.name))?;
        self.stdin
            .flush()
            .map_err(|e| format!("flush to {}: {e}", self.name))
    }

    fn read_response(&mut self, id: u64) -> Result<Value, String> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = self
                .stdout
                .read_line(&mut line)
                .map_err(|e| format!("read from {}: {e}", self.name))?;
            if n == 0 {
                return Err(format!("{} closed the connection", self.name));
            }
            let Ok(parsed) = serde_json::from_str::<Value>(line.trim()) else {
                continue; // skip any non-JSON noise on stdout
            };
            if parsed.get("id").and_then(|v| v.as_u64()) != Some(id) {
                continue; // notification or out-of-order message
            }
            if let Some(err) = parsed.get("error") {
                let msg = err
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("unknown MCP error");
                return Err(format!("{}: {msg}", self.name));
            }
            return Ok(parsed.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.send(method, params)?;
        self.read_response(id)
    }

    /// Call one tool; returns its text content (or the raw JSON fallback).
    pub fn call_tool(&mut self, name: &str, arguments: Value) -> Result<String, String> {
        let result = self.request("tools/call", json!({ "name": name, "arguments": arguments }))?;
        let is_error = result.get("isError").and_then(|v| v.as_bool()).unwrap_or(false);
        let text = result
            .get("content")
            .and_then(|c| c.as_array())
            .map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| result.to_string());
        if is_error {
            Ok(format!("Tool error: {text}"))
        } else {
            Ok(text)
        }
    }
}

fn spawn_server(cfg: &McpServerConfig) -> Result<Child, String> {
    let mut cmd = Command::new(&cfg.command);
    cmd.args(&cfg.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    match cmd.spawn() {
        Ok(child) => Ok(child),
        Err(first) => {
            // Windows .cmd shims (npx.cmd etc.) cannot be spawned directly;
            // retry through cmd /C.
            let mut fallback = Command::new("cmd");
            fallback
                .arg("/C")
                .arg(&cfg.command)
                .args(&cfg.args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            fallback
                .spawn()
                .map_err(|second| format!("spawn {} failed: {first} (via cmd: {second})", cfg.command))
        }
    }
}

/// Connect one server: spawn, initialize handshake, fetch tools/list.
pub fn connect(cfg: &McpServerConfig) -> Result<McpClient, String> {
    let mut child = spawn_server(cfg)?;
    let stdin = child.stdin.take().ok_or("server stdin unavailable")?;
    let stdout = child.stdout.take().ok_or("server stdout unavailable")?;
    let mut client = McpClient {
        name: cfg.name.clone(),
        tools: Vec::new(),
        child,
        stdin,
        stdout: BufReader::new(stdout),
        next_id: 1,
    };
    client.request(
        "initialize",
        json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "catcode-cli", "version": env!("CARGO_PKG_VERSION") }
        }),
    )?;
    client.notify("notifications/initialized")?;
    let listed = client.request("tools/list", json!({}))?;
    if let Some(tools) = listed.get("tools").and_then(|t| t.as_array()) {
        client.tools = tools
            .iter()
            .filter_map(|t| {
                let name = t.get("name").and_then(|n| n.as_str())?.to_string();
                Some(McpTool {
                    name,
                    description: t
                        .get("description")
                        .and_then(|d| d.as_str())
                        .unwrap_or("")
                        .to_string(),
                    schema: t
                        .get("inputSchema")
                        .cloned()
                        .unwrap_or_else(|| json!({ "type": "object" })),
                })
            })
            .collect();
    }
    Ok(client)
}

pub fn lock_clients(
    clients: &Arc<Mutex<Vec<McpClient>>>,
) -> std::sync::MutexGuard<'_, Vec<McpClient>> {
    clients.lock().unwrap_or_else(|p| p.into_inner())
}

/// Connect every configured server on a background thread, reporting each
/// outcome back to the UI as a Local event.
pub fn connect_all(
    configs: Vec<McpServerConfig>,
    clients: Arc<Mutex<Vec<McpClient>>>,
    tx: Sender<ApiEvent>,
) {
    std::thread::spawn(move || {
        for cfg in &configs {
            match connect(cfg) {
                Ok(client) => {
                    let name = client.name.clone();
                    let n_tools = client.tools.len();
                    lock_clients(&clients).push(client);
                    let _ = tx.send(ApiEvent::Local(format!(
                        "MCP {name} connected ({n_tools} tools)"
                    )));
                }
                Err(err) => {
                    let _ = tx.send(ApiEvent::Local(format!("MCP {} failed: {err}", cfg.name)));
                }
            }
        }
    });
}
