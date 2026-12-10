use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::config::ProviderKind;

/// A chat message. `content` is plain text.
#[derive(Debug, Clone)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
}

impl Role {
    fn as_str(self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        }
    }
}

/// Why a request was sent: 0 = main chat/build, 1 = `/btw` side question,
/// 2 = tab-title generation. The UI routes replies by purpose.
pub const PURPOSE_MAIN: u8 = 0;
pub const PURPOSE_BTW: u8 = 1;
pub const PURPOSE_TITLE: u8 = 2;

/// Events delivered back to the UI thread over a channel.
#[derive(Debug, Clone)]
pub enum ApiEvent {
    /// Full assistant reply text + total tokens reported by the provider, if any.
    /// `request_id` matches the id passed to `spawn_request` (stale/cancelled
    /// requests are ignored by the UI).
    Reply { request_id: u64, purpose: u8, text: String, tokens: Option<u32> },
    /// Human-readable failure (network, HTTP status, bad JSON...).
    Failed { request_id: u64, purpose: u8, error: String },
    /// Locally produced result (e.g. /build verification output).
    Local(String),
}

/// Fire off a non-streaming chat request on a background thread.
/// The result arrives on `tx` as an `ApiEvent`; the UI polls with `try_recv`.
pub fn spawn_request(
    tx: Sender<ApiEvent>,
    request_id: u64,
    purpose: u8,
    kind: ProviderKind,
    api_key: String,
    base_url: String,
    model: String,
    effort: String,
    history: Vec<Message>,
    mcp: Option<std::sync::Arc<std::sync::Mutex<Vec<crate::mcp::McpClient>>>>,
) {
    std::thread::spawn(move || {
        let outcome = match kind {
            ProviderKind::Anthropic => {
                anthropic_request(&base_url, &api_key, &model, &effort, &history)
            }
            _ => openai_request(&base_url, &api_key, &model, &effort, &history, mcp.as_ref()),
        };
        let event = match outcome {
            Ok((text, tokens)) => ApiEvent::Reply { request_id, purpose, text, tokens },
            Err(error) => ApiEvent::Failed { request_id, purpose, error },
        };
        let _ = tx.send(event);
    });
}

/// Build an agent with the native-tls (Windows schannel) connector.
///
/// ureq's `native-tls` feature is never used by the `ureq::post` shortcuts —
/// without the rustls `tls` feature their default connector just fails HTTPS
/// with "no TLS backend is configured". Passing a connector explicitly via
/// `AgentBuilder::tls_connector` is the intended way to enable it.
fn build_agent() -> Result<ureq::Agent, String> {
    let connector = ureq::native_tls::TlsConnector::new()
        .map_err(|e| format!("failed to initialize TLS (native-tls): {e}"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(connector))
        .build())
}

fn execute_mcp_tool(
    clients: &std::sync::Arc<std::sync::Mutex<Vec<crate::mcp::McpClient>>>,
    full_name: &str,
    args: Value,
) -> String {
    let Some((server, tool)) = full_name.split_once("__") else {
        return format!("Error: malformed tool name {full_name}");
    };
    let mut guard = crate::mcp::lock_clients(clients);
    let Some(client) = guard
        .iter_mut()
        .find(|c| crate::mcp::sanitize_name(&c.name) == server)
    else {
        return format!("Error: no connected MCP server for {server}");
    };
    match client.call_tool(tool, args) {
        Ok(text) => text,
        Err(err) => format!("Error: {err}"),
    }
}

fn openai_request(
    base: &str,
    key: &str,
    model: &str,
    effort: &str,
    history: &[Message],
    mcp: Option<&std::sync::Arc<std::sync::Mutex<Vec<crate::mcp::McpClient>>>>,
) -> Result<(String, Option<u32>), String> {
    let mut messages: Vec<Value> = history
        .iter()
        .map(|m| json!({ "role": m.role.as_str(), "content": m.content }))
        .collect();

    // MCP tool definitions (namespaced `{server}__{tool}`), if any connected.
    let tool_defs: Vec<Value> = match mcp {
        Some(clients) => {
            let guard = crate::mcp::lock_clients(clients);
            guard
                .iter()
                .flat_map(|c| {
                    c.tools.iter().map(move |t| {
                        json!({
                            "type": "function",
                            "function": {
                                "name": format!("{}__{}", crate::mcp::sanitize_name(&c.name), t.name),
                                "description": t.description,
                                "parameters": t.schema,
                            }
                        })
                    })
                })
                .collect()
        }
        None => Vec::new(),
    };
    let has_tools = !tool_defs.is_empty();
    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
    let mut total_tokens: Option<u32> = None;

    // Tool-calling loop: send, execute any MCP tool calls, send results back.
    for _round in 0..6 {
    let mut body = json!({ "model": model, "messages": messages.clone() });
    // Only reasoning models accept this; "medium" is the API default, so omit it
    // to stay compatible with plain chat models / custom endpoints.
    if effort != "medium" {
        // OpenAI-compatible APIs accept low|medium|high only.
        let mapped = match effort {
            "low" => "low",
            "xhigh" | "max" => "high",
            _ => "high",
        };
        body["reasoning_effort"] = json!(mapped);
    }
    if has_tools {
        body["tools"] = json!(tool_defs);
    }
    let resp = build_agent()?.post(&url)
        .set("Authorization", &format!("Bearer {key}"))
        .timeout(Duration::from_secs(120))
        .send_json(body)
        .map_err(|e| http_error(&url, e))?;

    let parsed: Value = resp
        .into_json()
        .map_err(|e| format!("invalid JSON from {url}: {e}"))?;
    if let Some(u) = parsed
        .get("usage")
        .and_then(|u| u.get("total_tokens"))
        .and_then(|t| t.as_u64())
    {
        total_tokens = Some(total_tokens.unwrap_or(0) + u as u32);
    }
    let message: Value = parsed
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .cloned()
        .ok_or_else(|| {
            format!(
                "unexpected response shape: {}",
                truncate(&parsed.to_string(), 200)
            )
        })?;

    let tool_calls: Vec<Value> = if has_tools {
        message
            .get("tool_calls")
            .and_then(|t| t.as_array())
            .cloned()
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    if tool_calls.is_empty() {
        let text = message
            .get("content")
            .and_then(|c| c.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                format!(
                    "unexpected response shape: {}",
                    truncate(&parsed.to_string(), 200)
                )
            })?;
        return Ok((text, total_tokens));
    }

    messages.push(message);
    let Some(clients) = mcp else {
        return Err("model requested tool calls but no MCP servers are connected".to_string());
    };
    for call in &tool_calls {
        let call_id = call.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let fname = call
            .get("function")
            .and_then(|f| f.get("name"))
            .and_then(|n| n.as_str())
            .unwrap_or("");
        let args_str = call
            .get("function")
            .and_then(|f| f.get("arguments"))
            .and_then(|a| a.as_str())
            .unwrap_or("{}");
        let args: Value = serde_json::from_str(args_str).unwrap_or_else(|_| json!({}));
        let result = execute_mcp_tool(clients, fname, args);
        messages.push(json!({ "role": "tool", "tool_call_id": call_id, "content": result }));
    }
    } // tool loop
    Err("MCP tool loop exceeded 6 rounds without a final answer".to_string())
}

fn anthropic_request(
    base: &str,
    key: &str,
    model: &str,
    effort: &str,
    history: &[Message],
) -> Result<(String, Option<u32>), String> {
    // Anthropic takes system instructions as a top-level field, not a message role.
    let system_text: String = history
        .iter()
        .filter(|m| m.role == Role::System)
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    let messages: Vec<Value> = history
        .iter()
        .filter(|m| m.role != Role::System)
        .map(|m| json!({ "role": m.role.as_str(), "content": m.content }))
        .collect();
    let mut body = json!({
        "model": model,
        "max_tokens": 4096,
        "messages": messages,
    });
    if !system_text.trim().is_empty() {
        body["system"] = json!(system_text);
    }
    if effort != "medium" {
        let budget: u64 = match effort {
            "low" => 1024,
            "xhigh" => 12288,
            "max" => 16384,
            _ => 8192, // "high"
        };
        body["thinking"] = json!({ "type": "enabled", "budget_tokens": budget });
        body["max_tokens"] = json!(budget + 4096);
    }

    let url = format!("{}/messages", base.trim_end_matches('/'));
    let resp = build_agent()?.post(&url)
        .set("x-api-key", key)
        .set("anthropic-version", "2023-06-01")
        .timeout(Duration::from_secs(120))
        .send_json(body)
        .map_err(|e| http_error(&url, e))?;

    let parsed: Value = resp
        .into_json()
        .map_err(|e| format!("invalid JSON from {url}: {e}"))?;
    // `content` is a list of blocks; concatenate every text block.
    let text: String = parsed
        .get("content")
        .and_then(|c| c.as_array())
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    if text.trim().is_empty() {
        return Err(format!(
            "unexpected response shape: {}",
            truncate(&parsed.to_string(), 200)
        ));
    }
    let tokens = parsed
        .get("usage")
        .and_then(|u| {
            let inp = u.get("input_tokens").and_then(|t| t.as_u64());
            let out = u.get("output_tokens").and_then(|t| t.as_u64());
            match (inp, out) {
                (Some(i), Some(o)) => Some(i + o),
                (Some(i), None) => Some(i),
                (None, Some(o)) => Some(o),
                _ => None,
            }
        })
        .map(|n| n as u32);
    Ok((text.trim().to_string(), tokens))
}

/// Turn a ureq failure into a readable message, including the API's own error body.
fn http_error(url: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, resp) => {
            let body = resp
                .into_string()
                .unwrap_or_default();
            let detail = extract_error_message(&body)
                .map(|m| truncate(&m, 300))
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| truncate(&body, 300));
            if detail.is_empty() {
                format!("HTTP {code} from {url}")
            } else {
                format!("HTTP {code}: {detail}")
            }
        }
        ureq::Error::Transport(t) => format!("request to {url} failed: {t}"),
    }
}

/// Pull `error.message` (OpenAI) or `error.message` (Anthropic) out of an error body.
fn extract_error_message(body: &str) -> Option<String> {
    let parsed: Value = serde_json::from_str(body).ok()?;
    parsed
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
        .map(|s| s.to_string())
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let head: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{head}\u{2026}")
}
