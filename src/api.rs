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
    /// Real model ids fetched from the provider's `GET /models` endpoint
    /// (the account's actual list, never a hardcoded preset).
    ModelsList { kind: ProviderKind, result: Result<Vec<String>, String> },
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

/// Fire off a `GET {base_url}/models` on a background thread; the result
/// arrives as `ApiEvent::ModelsList` for the model picker.
pub fn spawn_models_request(
    tx: Sender<ApiEvent>,
    kind: ProviderKind,
    api_key: String,
    base_url: String,
) {
    std::thread::spawn(move || {
        let result = fetch_models(kind, &api_key, &base_url);
        let _ = tx.send(ApiEvent::ModelsList { kind, result });
    });
}

/// Fetch the provider account's real model list from `GET {base_url}/models`.
/// Handles both the OpenAI shape (`data[].id`, also Anthropic/OpenRouter/…)
/// and the native Google shape (`models[].name` with a `models/` prefix).
pub fn fetch_models(kind: ProviderKind, api_key: &str, base_url: &str) -> Result<Vec<String>, String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("no base URL configured for this provider".to_string());
    }
    let key = api_key.trim();
    if key.is_empty() {
        return Err("no API key configured — run /keys first".to_string());
    }
    let url = format!("{base}/models");
    let agent = build_agent()?;
    let mut req = agent.get(&url).timeout(Duration::from_secs(30));
    req = match kind {
        ProviderKind::Anthropic => req
            .set("x-api-key", key)
            .set("anthropic-version", "2023-06-01"),
        // Native Gemini base (…/v1beta) wants the key in x-goog-api-key;
        // the OpenAI-compatible base (…/v1beta/openai) takes Bearer like the rest.
        ProviderKind::Google if !base.contains("/openai") => req.set("x-goog-api-key", key),
        _ => req.set("Authorization", &format!("Bearer {key}")),
    };
    let body = req
        .call()
        .map_err(|e| http_error(&url, e))?
        .into_string()
        .map_err(|e| format!("failed to read models from {url}: {e}"))?;
    let parsed: Value =
        serde_json::from_str(&body).map_err(|e| format!("invalid JSON from {url}: {e}"))?;

    let models = extract_model_ids(&parsed);
    if models.is_empty() {
        return Err(format!(
            "provider returned no models: {}",
            truncate(&parsed.to_string(), 200)
        ));
    }
    Ok(models)
}

/// Pull model ids out of a `/models` response: OpenAI shape (`data[].id`)
/// or native Google shape (`models[].name`, `models/` prefix stripped).
/// Order is preserved; duplicates and blanks are dropped.
fn extract_model_ids(parsed: &Value) -> Vec<String> {
    let mut models: Vec<String> = Vec::new();
    let mut push = |id: &str| {
        let id = id.trim();
        if !id.is_empty() && !models.iter().any(|m| m == id) {
            models.push(id.to_string());
        }
    };
    if let Some(data) = parsed.get("data").and_then(|d| d.as_array()) {
        for entry in data {
            if let Some(id) = entry.get("id").and_then(|v| v.as_str()) {
                push(id);
            }
        }
    } else if let Some(list) = parsed.get("models").and_then(|m| m.as_array()) {
        for entry in list {
            if let Some(name) = entry.get("name").and_then(|v| v.as_str()) {
                push(name.strip_prefix("models/").unwrap_or(name));
            }
        }
    }
    models
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_openai_shape_and_dedupes() {
        let v = json!({"data": [{"id": "gpt-a"}, {"id": "gpt-b"}, {"id": "gpt-a"}, {"id": " "}]});
        assert_eq!(extract_model_ids(&v), vec!["gpt-a", "gpt-b"]);
    }

    #[test]
    fn extracts_google_shape_stripping_prefix() {
        let v = json!({"models": [{"name": "models/gemini-1"}, {"name": "models/gemini-2"}]});
        assert_eq!(extract_model_ids(&v), vec!["gemini-1", "gemini-2"]);
    }

    #[test]
    fn empty_for_unknown_shape() {
        assert!(extract_model_ids(&json!({"nope": []})).is_empty());
    }

    #[test]
    fn newer_version_detection() {
        assert!(is_newer_version("1.0.4", "1.0.3"));
        assert!(is_newer_version("1.1.0", "1.0.9"));
        assert!(is_newer_version("v2.0.0", "1.9.9"));
        assert!(!is_newer_version("1.0.3", "1.0.3"));
        assert!(!is_newer_version("1.0.2", "1.0.3"));
    }
}

/// `/update` backend: check GitHub for the latest release and, when newer,
/// download this platform's asset and replace the running executable.
/// Progress is reported as `ApiEvent::Local` lines.
pub fn spawn_update(tx: Sender<ApiEvent>) {
    std::thread::spawn(move || {
        let report = |text: String| {
            let _ = tx.send(ApiEvent::Local(text));
        };
        match run_update() {
            Ok(lines) => {
                for line in lines {
                    report(line);
                }
            }
            Err(err) => {
                if err.contains("rate limit") {
                    report(
                        "Update failed: GitHub rate-limited this network's shared IP. Wait a few minutes and try /update again, or download the new binary manually from the releases page."
                            .to_string(),
                    );
                } else {
                    report(format!("Update failed: {}", truncate(&err, 220)));
                }
            }
        }
    });
}

fn run_update() -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    let agent = build_agent()?;
    // No api.github.com: unauthenticated API calls share a 60/hour limit
    // per IP, which shared/NAT networks exhaust easily (HTTP 403).
    // The web redirect endpoint is not API-rate-limited the same way.
    let tag = fetch_latest_tag(&agent)?;
    let latest = tag.trim_start_matches('v');
    let current = env!("CARGO_PKG_VERSION");
    if !is_newer_version(latest, current) {
        lines.push(format!("CatCode CLI v{current} is up to date (latest: {tag})."));
        return Ok(lines);
    }
    lines.push(format!("Update available: v{current} -> {tag}. Downloading\u{2026}"));
    let asset_name = expected_asset_name()
        .ok_or_else(|| format!("no release asset for {}/{}", std::env::consts::OS, std::env::consts::ARCH))?;
    let url = format!(
        "https://github.com/Me-xd-lol/catcode/releases/download/{tag}/{asset_name}"
    );
    let dest = std::env::temp_dir().join(format!(
        "catcode-update-{}{}",
        std::process::id(),
        if asset_name.ends_with(".exe") { ".exe" } else { "" }
    ));
    download_to_file(&agent, &url, &dest)?;
    lines.push("Download complete. Installing\u{2026}".to_string());
    replace_current_exe(&dest)?;
    lines.push(format!(
        "Updated to {tag}. Restart CatCode CLI to use the new version (the old binary was kept as .old next to the executable on Windows)."
    ));
    Ok(lines)
}

fn expected_asset_name() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("catcode-windows-x86_64.exe"),
        ("linux", "x86_64") => Some("catcode-linux-x86_64"),
        ("macos", "aarch64") => Some("catcode-macos-arm64"),
        _ => None,
    }
}

/// Latest release tag via the web redirect: GET /releases/latest answers
/// with a 302 to /releases/tag/vX.Y.Z, and ureq hands back the final URL.
fn fetch_latest_tag(agent: &ureq::Agent) -> Result<String, String> {
    let url = "https://github.com/Me-xd-lol/catcode/releases/latest";
    let resp = agent
        .get(url)
        .set("User-Agent", "catcode-cli")
        .timeout(Duration::from_secs(30))
        .call()
        .map_err(|e| http_error_short(url, e))?;
    let final_url = resp.get_url().to_string();
    let tag = final_url.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    if tag.starts_with('v') && tag.contains('.') {
        Ok(tag.to_string())
    } else {
        Err(format!("unexpected redirect from GitHub releases: {final_url}"))
    }
}

/// Like http_error but never dumps raw response bodies (HTML pages or
/// JSON) into the chat; only a clean extracted message or the status.
fn http_error_short(url: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            match extract_error_message(&body) {
                Some(msg) => format!("HTTP {code}: {}", truncate(&msg, 160)),
                None => format!("HTTP {code} from {url}"),
            }
        }
        ureq::Error::Transport(t) => format!("request to {url} failed: {t}"),
    }
}

fn download_to_file(agent: &ureq::Agent, url: &str, dest: &std::path::Path) -> Result<(), String> {
    let resp = agent
        .get(url)
        .set("User-Agent", "catcode-cli")
        .timeout(Duration::from_secs(300))
        .call()
        .map_err(|e| http_error_short(url, e))?;
    let mut reader = resp.into_reader();
    let mut file = std::fs::File::create(dest)
        .map_err(|e| format!("create {}: {e}", dest.display()))?;
    std::io::copy(&mut reader, &mut file)
        .map_err(|e| format!("download {}: {e}", dest.display()))?;
    Ok(())
}

/// Replace the running executable with the downloaded one. Windows can move
/// (rename) a running .exe but not overwrite it, so the live binary is first
/// renamed aside and restored if the swap fails.
fn replace_current_exe(new_binary: &std::path::Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    #[cfg(windows)]
    {
        let old_path = exe.with_extension("old");
        let _ = std::fs::remove_file(&old_path);
        std::fs::rename(&exe, &old_path)
            .map_err(|e| format!("set running binary aside ({}): {e}", exe.display()))?;
        match std::fs::rename(new_binary, &exe) {
            Ok(()) => Ok(()),
            Err(err) => {
                let _ = std::fs::rename(&old_path, &exe);
                Err(format!("install new binary ({}): {err}", exe.display()))
            }
        }
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(new_binary, &exe)
            .map_err(|e| format!("install new binary ({}): {e}", exe.display()))
    }
}

fn version_parts(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches('v')
        .split('.')
        .map(|p| p.trim().parse::<u64>().unwrap_or(0))
        .collect()
}

/// True when `latest` is a strictly newer x.y.z than `current`.
fn is_newer_version(latest: &str, current: &str) -> bool {
    let mut a = version_parts(latest);
    let mut b = version_parts(current);
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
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
        "max_tokens": 8192,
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
