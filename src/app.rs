use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::agents::{load_agents, load_skills, AgentProfile, Skill};
use crate::api::{self, ApiEvent, Message, Role};
use crate::config::{Config, ProviderKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// First-launch / Ctrl+K credential prompt.
    Setup,
    /// Normal chat screen.
    Normal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupField {
    Key,
    BaseUrl,
    Model,
}

impl SetupField {
    pub fn next(self, dir: i32) -> Self {
        const ALL: [SetupField; 3] = [SetupField::Key, SetupField::BaseUrl, SetupField::Model];
        let idx = ALL.iter().position(|f| *f == self).unwrap_or(0) as i32;
        ALL[(idx + dir).rem_euclid(ALL.len() as i32) as usize]
    }
}

/// One rendered chat line.
#[derive(Debug, Clone)]
pub struct ChatLine {
    pub text: String,
    /// Assistant replies render cyan, errors red, the rest gray.
    pub kind: LineKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    User,
    Assistant,
    Error,
    Info,
    /// A `/btw` side-question answer.
    Btw,
}

/// A slash command shown in the `/` hint list.
#[derive(Debug, Clone, Copy)]
pub struct CommandSpec {
    pub name: &'static str,
    pub desc: &'static str,
    pub usage: &'static str,
}

pub const COMMANDS: [CommandSpec; 23] = [
    CommandSpec { name: "model", desc: "choose model", usage: "/model [name]" },
    CommandSpec { name: "effort", desc: "reasoning effort", usage: "/effort [low|medium|high|xhigh|max]" },
    CommandSpec { name: "cd", desc: "change working directory", usage: "/cd [path]" },
    CommandSpec { name: "keys", desc: "API key setup", usage: "/keys" },
    CommandSpec { name: "settings", desc: "open settings", usage: "/settings" },
    CommandSpec { name: "theme", desc: "UI theme", usage: "/theme [name]" },
    CommandSpec { name: "agents", desc: "manage agents", usage: "/agents" },
    CommandSpec { name: "skills", desc: "toggle skills", usage: "/skills" },
    CommandSpec { name: "build", desc: "improve prompt, then build app", usage: "/build <description>" },
    CommandSpec { name: "btw", desc: "ask a side question", usage: "/btw <question>" },
    CommandSpec { name: "new", desc: "new chat tab", usage: "/new" },
    CommandSpec { name: "memory", desc: "list/manage memory", usage: "/memory [add|forget|clear|on|off]" },
    CommandSpec { name: "mcp", desc: "manage MCP servers", usage: "/mcp [add|remove|list|tools]" },
    CommandSpec { name: "customadd", desc: "add a custom provider", usage: "/customadd <name> [base_url]" },
    CommandSpec { name: "rewind", desc: "undo last /build", usage: "/rewind" },
    CommandSpec { name: "fork", desc: "branch current chat", usage: "/fork" },
    CommandSpec { name: "focus", desc: "toggle distraction-free mode", usage: "/focus" },
    CommandSpec { name: "erase", desc: "factory reset (code required)", usage: "/erase" },
    CommandSpec { name: "clear", desc: "clear conversation", usage: "/clear" },
    CommandSpec { name: "update", desc: "check for updates and install them", usage: "/update" },
    CommandSpec { name: "system", desc: "view/edit the system prompt", usage: "/system [set <text>|reset]" },
    CommandSpec { name: "help", desc: "list commands", usage: "/help" },
    CommandSpec { name: "quit", desc: "exit CatCode CLI", usage: "/quit" },
];

/// One argument-completion entry (`/theme <value>`, `/cd <path>`, …).
/// `value` replaces the whole argument after the command when accepted.
#[derive(Debug, Clone)]
pub struct ArgSuggestion {
    pub label: String,
    pub value: String,
    pub desc: String,
}

/// Click targets registered by the renderer each frame (see ui::draw).
#[derive(Debug, Clone, Copy)]
pub enum HitAction {
    ChatTab(usize),
    ChatTabClose(usize),
    CmdSuggest(usize),
    ArgSuggest(usize),
    SettingsItem(usize),
    ThemeItem(usize),
    AgentItem(usize),
    SkillItem(usize),
    McpItem(usize),
    ModelItem(usize),
    EffortItem(usize),
    ResetYes,
    ResetNo,
    InputBox(u16, u16),
}

#[derive(Debug, Clone, Copy)]
pub struct HitZone {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    pub action: HitAction,
}

/// Snapshot taken before a `/build` write: files created by the build and
/// backups of files it overwrote, restorable via `/rewind`.
#[derive(Debug, Clone)]
pub struct BuildSnapshot {
    pub dir: std::path::PathBuf,
    pub created: Vec<String>,
    pub backups: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingKind {
    /// Ordinary chat request.
    Chat,
    /// `/build` first stage: asking the AI to improve the build prompt.
    BuildImprove,
    /// `/build` second stage: AI must emit files; app extracts + writes them.
    Build,
}

/// One chat tab's snapshot (history + rendered lines).
#[derive(Debug, Clone)]
pub struct ChatSession {
    pub title: String,
    pub history: Vec<Message>,
    pub lines: Vec<ChatLine>,
}

impl Default for ChatSession {
    fn default() -> Self {
        Self {
            title: "new chat".to_string(),
            history: Vec::new(),
            lines: Vec::new(),
        }
    }
}

/// State of the Ctrl+K / `/model` picker modal.
pub struct ModelPicker {
    pub provider: ProviderKind,
    pub filter: String,
    pub items: Vec<String>,
    pub selected: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetStage {
    /// Entering the 4-digit code from the environment.
    Entry,
    /// Code accepted; asking for final confirmation.
    Confirm,
}

/// State of the `/reset` factory-reset modal.
pub struct ResetState {
    pub input: String,
    pub stage: ResetStage,
    /// Confirmation selection: false = "No" (the safe default).
    pub confirm_yes: bool,
    pub error: Option<String>,
}

impl ResetState {
    pub fn new(code_configured: bool) -> Self {
        Self {
            input: String::new(),
            stage: ResetStage::Entry,
            confirm_yes: false,
            error: if code_configured {
                None
            } else {
                Some("No reset code configured — run setup.ps1 first.".to_string())
            },
        }
    }
}

/// Effort levels in picker order.
pub const EFFORT_LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// Glyph pair animated for each effort level (⬥→◆ low, ◆↔◇ medium,
/// ◇↔◈ high, ◈↔⬥ xhigh/max) — see `App::animated_glyph_for`.

/// State of the API setup modal.
pub struct SetupState {
    pub provider: ProviderKind,
    pub field: SetupField,
    pub key_input: String,
    pub base_url_input: String,
    pub model_input: String,
    pub error: Option<String>,
}

impl SetupState {
    pub fn from_config(config: &Config, provider: ProviderKind) -> Self {
        let model = config.provider(provider).model.clone();
        Self {
            provider,
            field: SetupField::Key,
            key_input: config.provider(provider).api_key.clone(),
            base_url_input: config.base_url(provider),
            model_input: if model.trim().is_empty() {
                provider.default_model().to_string()
            } else {
                model
            },
            error: None,
        }
    }
}

/// Root application state.
pub struct App {
    pub mode: Mode,
    pub config: Config,
    pub setup: SetupState,
    pub input: String,
    pub status: String,
    pub should_quit: bool,
    /// Full conversation sent to the provider (user + assistant only).
    pub history: Vec<Message>,
    /// Rendered conversation lines (includes errors/info that are never sent).
    pub lines: Vec<ChatLine>,
    /// True while a background request is in flight.
    pub pending: bool,
    api_tx: Sender<ApiEvent>,
    api_rx: Receiver<ApiEvent>,
    /// Open model picker (Ctrl+K / /model), if any.
    pub picker: Option<ModelPicker>,
    /// Highlighted index into the current `/` suggestion list.
    pub cmd_highlight: usize,
    /// Highlighted index into the argument suggestion list.
    pub arg_highlight: usize,
    /// Open effort picker: selected index into EFFORT_LEVELS.
    pub effort_picker: Option<usize>,
    /// When the in-flight request was sent (for the thinking timer).
    pub pending_since: Option<Instant>,
    /// Seconds the last reply took.
    pub last_think_secs: Option<f64>,
    /// Tokens reported for the last reply.
    pub last_tokens: Option<u32>,
    /// Cumulative tokens reported this session.
    pub total_tokens: u64,
    /// Last user activity (drives idle hints).
    pub last_activity: Instant,
    /// Open `/reset` modal, if any.
    pub reset: Option<ResetState>,
    /// Chat tabs; `sessions[active_tab]` mirrors the live history/lines
    /// only after a stash (on switch), live fields stay authoritative.
    pub sessions: Vec<ChatSession>,
    pub active_tab: usize,
    /// What the in-flight request is for (chat vs /build improve stage).
    pub pending_kind: PendingKind,
    /// Generation of the current main request (Esc-cancel bumps it so the
    /// late reply from the background thread is ignored).
    pub request_seq: u64,
    /// Generation of the current `/btw` side request, if any.
    pub btw_seq: u64,
    pub btw_pending: bool,
    pub btw_since: Option<Instant>,
    /// Submitted prompts/commands, oldest first (↑/↓ recall in the input).
    pub prompt_history: Vec<String>,
    pub history_index: Option<usize>,
    /// Input stashed when history navigation started.
    pub history_draft: Option<String>,
    /// Chat scroll offset from the bottom (0 = pinned to latest).
    pub scroll_offset: usize,
    /// Text cursor position in the input (chars from the start).
    pub cursor: usize,
    /// In-flight tab-title requests: (seq, tab index).
    pub title_requests: Vec<(u64, usize)>,
    pub title_seq: u64,
    /// Connected MCP clients (spawned at startup / via /mcp).
    pub mcp_clients: Arc<Mutex<Vec<crate::mcp::McpClient>>>,
    pub mcp_open: bool,
    pub mcp_selected: usize,
    /// Last `/build` snapshot for `/rewind`.
    pub last_snapshot: Option<BuildSnapshot>,
    /// Distraction-free mode: mascot strip hidden.
    pub focus_mode: bool,
    /// Agent profiles loaded from AGENTS folders (+ built-in main).
    pub agents: Vec<AgentProfile>,
    pub agents_open: bool,
    pub agents_selected: usize,
    /// Some(name) while typing a new-agent name inside the agents modal.
    pub agent_creating: Option<String>,
    /// Skills loaded from SKILLS folders.
    pub skills: Vec<Skill>,
    pub skills_open: bool,
    pub skills_selected: usize,
    pub settings_open: bool,
    pub settings_selected: usize,
    /// Open theme picker: selected index into ui theme names.
    pub theme_picker: Option<usize>,
    /// Click targets from the last rendered frame.
    pub hit_zones: std::cell::RefCell<Vec<HitZone>>,
    /// Whether terminal mouse capture is on (enables clickable tabs/wheel,
    /// but blocks terminal text selection — F2 toggles it off for copying).
    pub mouse_capture: bool,
    /// Real model lists fetched from each provider's `/models` endpoint,
    /// keyed by provider. Only ever populated from the provider itself —
    /// never from hardcoded presets.
    pub models_cache: HashMap<ProviderKind, Vec<String>>,
    /// Providers whose model list fetch is currently in flight.
    pub models_loading: HashSet<ProviderKind>,
    /// Last fetch failure per provider (shown in the picker status line).
    pub models_errors: HashMap<ProviderKind, String>,
    /// Reply being revealed letter by letter (like opencode streaming).
    /// The full text already sits in history; only its on-screen reveal
    /// is paced. Flushed instantly on submit / tab switch.
    pub streaming_text: Option<String>,
    pub streaming_since: Option<Instant>,
}

impl App {
    pub fn new(config: Config, load_status: Option<String>) -> Self {
        let mode = if config.needs_setup() {
            Mode::Setup
        } else {
            Mode::Normal
        };
        let setup = SetupState::from_config(&config, config.active_kind());
        let status = load_status.unwrap_or_else(|| {
            if mode == Mode::Setup {
                "First launch - paste your API key to get started.".to_string()
            } else {
                "Ready.".to_string()
            }
        });
        let (api_tx, api_rx) = mpsc::channel();
        let mcp_clients: Arc<Mutex<Vec<crate::mcp::McpClient>>> =
            Arc::new(Mutex::new(Vec::new()));
        if !config.mcp_servers.is_empty() {
            crate::mcp::connect_all(
                config.mcp_servers.clone(),
                mcp_clients.clone(),
                api_tx.clone(),
            );
        }
        Self {
            mode,
            config,
            setup,
            input: String::new(),
            status,
            should_quit: false,
            history: Vec::new(),
            lines: Vec::new(),
            pending: false,
            api_tx,
            api_rx,
            picker: None,
            cmd_highlight: 0,
            arg_highlight: 0,
            effort_picker: None,
            pending_since: None,
            last_think_secs: None,
            last_tokens: None,
            total_tokens: 0,
            last_activity: Instant::now(),
            reset: None,
            sessions: vec![ChatSession::default()],
            active_tab: 0,
            pending_kind: PendingKind::Chat,
            request_seq: 0,
            btw_seq: 0,
            btw_pending: false,
            btw_since: None,
            prompt_history: Vec::new(),
            history_index: None,
            history_draft: None,
            scroll_offset: 0,
            cursor: 0,
            title_requests: Vec::new(),
            title_seq: 0,
            mcp_clients,
            mcp_open: false,
            mcp_selected: 0,
            last_snapshot: None,
            focus_mode: false,
            agents: load_agents(),
            agents_open: false,
            agents_selected: 0,
            agent_creating: None,
            skills: load_skills(),
            skills_open: false,
            skills_selected: 0,
            settings_open: false,
            settings_selected: 0,
            theme_picker: None,
            hit_zones: std::cell::RefCell::new(Vec::new()),
            mouse_capture: true,
            models_cache: HashMap::new(),
            models_loading: HashSet::new(),
            models_errors: HashMap::new(),
            streaming_text: None,
            streaming_since: None,
        }
    }

    /// Drain finished API responses (called every frame by the event loop).
    pub fn poll_api(&mut self) {
        // Advance the letter-by-letter reveal of the latest reply.
        if self.streaming_text.is_some()
            && self
                .streaming_text
                .as_ref()
                .map(|t| self.streamed_chars() >= t.chars().count())
                .unwrap_or(false)
        {
            self.flush_streaming();
        }
        while let Ok(event) = self.api_rx.try_recv() {
            if let ApiEvent::Local(text) = event {
                self.push_line("info", text, LineKind::Info);
                continue;
            }
            if let ApiEvent::ModelsList { kind, result } = event {
                self.models_loading.remove(&kind);
                match result {
                    Ok(models) => {
                        self.models_errors.remove(&kind);
                        let count = models.len();
                        if count > 0 {
                            self.models_cache.insert(kind, models);
                        }
                        if self.picker.as_ref().map(|p| p.provider) == Some(kind) {
                            let items = self.model_items_for(kind);
                            let current =
                                self.config.provider(kind).model.trim().to_string();
                            if let Some(picker) = &mut self.picker {
                                picker.items = items;
                                picker.selected = picker
                                    .items
                                    .iter()
                                    .position(|m| m == &current)
                                    .unwrap_or_else(|| {
                                        picker
                                            .selected
                                            .min(picker.items.len().saturating_sub(1))
                                    });
                            }
                            self.status = format!("Loaded {count} models from the provider.");
                        }
                    }
                    Err(error) => {
                        self.models_errors.insert(kind, error.clone());
                        if self.picker.as_ref().map(|p| p.provider) == Some(kind) {
                            self.status = format!(
                                "Couldn't fetch models ({error}) — type a name in Filter to use it."
                            );
                        }
                    }
                }
                continue;
            }
            let (request_id, purpose) = match &event {
                ApiEvent::Reply { request_id, purpose, .. } => (*request_id, *purpose),
                ApiEvent::Failed { request_id, purpose, .. } => (*request_id, *purpose),
                ApiEvent::Local(_) => unreachable!("Local handled above"),
                ApiEvent::ModelsList { .. } => unreachable!("ModelsList handled above"),
            };
            if purpose == api::PURPOSE_TITLE {
                if let Some(pos) = self.title_requests.iter().position(|(id, _)| *id == request_id) {
                    let (_, tab_idx) = self.title_requests.remove(pos);
                    if let ApiEvent::Reply { text, .. } = event {
                        let clean = sanitize_title(&text);
                        if !clean.is_empty() && tab_idx < self.sessions.len() {
                            self.sessions[tab_idx].title = clean;
                        }
                    }
                }
                continue;
            }
            if purpose == api::PURPOSE_BTW {
                // Stale (cancelled/superseded) side answers are dropped.
                if request_id != self.btw_seq {
                    continue;
                }
                self.btw_pending = false;
                self.btw_since = None;
                self.touch();
                match event {
                    ApiEvent::Reply { text, tokens, .. } => {
                        if let Some(n) = tokens {
                            self.total_tokens += n as u64;
                        }
                        self.push_line("btw", text, LineKind::Btw);
                    }
                    ApiEvent::Failed { error, .. } => {
                        self.push_line("error", format!("btw failed: {error}"), LineKind::Error);
                        if !self.pending {
                            self.status = format!("btw failed: {}", truncate(&error, 60));
                        }
                    }
                    ApiEvent::Local(_) => unreachable!("Local handled above"),
                    ApiEvent::ModelsList { .. } => unreachable!("ModelsList handled above"),
                }
                continue;
            }
            // Stale main replies (cancelled via Esc or superseded) are dropped
            // without touching the current request's timers/state.
            if request_id != self.request_seq {
                continue;
            }
            self.pending = false;
            let took = self
                .pending_since
                .take()
                .map(|t| t.elapsed().as_secs_f64());
            self.last_think_secs = took;
            self.touch();
            match event {
                ApiEvent::Reply { text, tokens, .. } => {
                    self.last_tokens = tokens;
                    if let Some(n) = tokens {
                        self.total_tokens += n as u64;
                    }
                    if self.pending_kind == PendingKind::BuildImprove {
                        // Stage 1 done: show the improved prompt, then hand it
                        // to the main AI as the build instruction (stage 2).
                        self.pending_kind = PendingKind::Chat;
                        let improved = text.trim().to_string();
                        self.push_line(
                            "info",
                            "Improved build prompt:".to_string(),
                            LineKind::Info,
                        );
                        self.push_line("cat", improved.clone(), LineKind::Assistant);
                        self.history.push(Message {
                            role: Role::User,
                            content: format!("Build the following app:\n\n{improved}"),
                        });
                        self.push_line(
                            "info",
                            "Sending improved prompt to the main AI\u{2026}".to_string(),
                            LineKind::Info,
                        );
                        self.spawn_chat_request(true);
                    } else {
                        let was_build = self.pending_kind == PendingKind::Build;
                        self.pending_kind = PendingKind::Chat;
                        self.history.push(Message {
                            role: Role::Assistant,
                            content: text.clone(),
                        });
                        self.status.clear();
                        if was_build {
                            // Build output is mostly file blocks for the
                            // extractor; show it whole, not drip-fed.
                            self.push_line("cat", text.clone(), LineKind::Assistant);
                            self.extract_and_write_build_files(&text);
                        } else {
                            // Reveal letter by letter, like opencode
                            // streaming, instead of dumping one big block.
                            self.streaming_text = Some(text);
                            self.streaming_since = Some(Instant::now());
                        }
                    }
                }
                ApiEvent::Failed { error, .. } => {
                    self.pending_kind = PendingKind::Chat;
                    self.push_line("error", error.clone(), LineKind::Error);
                    self.status = format!("Request failed: {}", truncate(&error, 80));
                }
                ApiEvent::Local(_) => unreachable!("Local handled above"),
                ApiEvent::ModelsList { .. } => unreachable!("ModelsList handled above"),
            }
        }
    }

    fn touch(&mut self) {
        self.last_activity = Instant::now();
    }

    /// Chars of the in-flight reveal to show by now: proportional pacing
    /// (~900 chars/sec, whole reveal clamped to 0.6-3.5 seconds).
    pub fn streamed_chars(&self) -> usize {
        let (Some(full), Some(since)) = (&self.streaming_text, self.streaming_since) else {
            return 0;
        };
        let total = full.chars().count();
        let secs = (total as f64 / 900.0).clamp(0.6, 3.5);
        let p = (since.elapsed().as_secs_f64() / secs).min(1.0);
        (total as f64 * p) as usize
    }

    /// Finish any in-progress reveal instantly (submit, tab switch).
    pub fn flush_streaming(&mut self) {
        if let Some(text) = self.streaming_text.take() {
            self.streaming_since = None;
            self.push_line("cat", text, LineKind::Assistant);
        }
    }

    /// Seconds the current request has been running (0 when idle).
    pub fn pending_elapsed(&self) -> f64 {
        self.pending_since
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0)
    }

    /// Seconds the current `/btw` side request has been running.
    pub fn btw_elapsed(&self) -> f64 {
        self.btw_since
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0)
    }

    /// True while an animated glyph should play (thinking or choosing effort).
    pub fn animating(&self) -> bool {
        self.pending || self.btw_pending || self.effort_picker.is_some()
    }

    /// Current animation glyph for the active effort level.
    /// Static effort glyph when idle.
    pub fn animated_glyph(&self) -> &'static str {
        if !self.animating() {
            return Self::effort_glyph(self.config.effort_level());
        }
        Self::animated_glyph_for(self.config.effort_level())
    }

    /// Alternating glyph pair for a level:
    /// low ⬥↔◆ · medium ◆↔◇ · high ◇↔◈ · xhigh/max ◈↔⬥.
    pub fn effort_pair(level: &str) -> (&'static str, &'static str) {
        match level {
            "low" => ("\u{2b25}", "\u{25c6}"),
            "high" => ("\u{25c7}", "\u{25c8}"),
            "xhigh" | "max" => ("\u{25c8}", "\u{2b25}"),
            _ => ("\u{25c6}", "\u{25c7}"), // medium
        }
    }

    /// Animated glyph for an arbitrary level (effort picker rows):
    /// toggles between the level's pair every 300ms.
    pub fn animated_glyph_for(level: &str) -> &'static str {
        let (a, b) = Self::effort_pair(level);
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        if (ms / 300) % 2 == 0 { a } else { b }
    }

    /// Static glyph per effort level.
    pub fn effort_glyph(level: &str) -> &'static str {
        match level {
            "low" => "\u{2b25}",
            "high" => "\u{25c7}",
            "xhigh" => "\u{25c8}",
            "max" => "\u{2b25}",
            _ => "\u{25c6}", // medium
        }
    }

    /// Rotating gray hint shown after ~8s idle with an empty input.
    pub fn idle_hint(&self) -> Option<&'static str> {
        if self.mode != Mode::Normal
            || self.pending
            || self.picker.is_some()
            || self.effort_picker.is_some()
            || self.reset.is_some()
            || self.theme_picker.is_some()
            || self.settings_open
            || self.agents_open
            || self.skills_open
            || self.mcp_open
            || !self.input.is_empty()
        {
            return None;
        }
        let secs = self.last_activity.elapsed().as_secs();
        if secs < 8 {
            return None;
        }
        const HINTS: [&str; 8] = [
            "type a prompt \u{2014} Enter sends",
            "/ for commands \u{b7} Tab completes",
            "Ctrl+K choose model",
            "/effort reasoning level",
            "/cd switch directory",
            "/keys API setup",
            "/erase factory reset",
            "\u{2191}\u{2193} prompt history",
        ];
        Some(HINTS[(((secs - 8) / 5) as usize) % HINTS.len()])
    }

    fn set_effort(&mut self, level: &str) {
        self.config.effort = level.to_string();
        match self.config.save() {
            Ok(_) => {
                self.push_line(
                    "info",
                    format!("Effort: {level}"),
                    LineKind::Info,
                );
                self.status.clear();
            }
            Err(err) => {
                self.push_line("error", format!("Could not save: {err}"), LineKind::Error);
                self.status = format!("Could not save: {}", truncate(&err, 60));
            }
        }
    }

    /// Reset codes provisioned by setup.ps1: values of environment variables
    /// whose NAME is 24 alphanumeric symbols and whose value is exactly
    /// 4 digits. The code itself is never stored in the config file, and
    /// the variable name is random per install, so there is no fixed name
    /// to look up (or echo) — discovery is by shape.
    fn reset_code_candidates() -> Vec<String> {
        std::env::vars()
            .filter_map(|(k, v)| {
                let name_ok = k.len() == 24 && k.bytes().all(|b| b.is_ascii_alphanumeric());
                let value_ok = v.len() == 4 && v.bytes().all(|b| b.is_ascii_digit());
                if name_ok && value_ok {
                    Some(v)
                } else {
                    None
                }
            })
            .collect()
    }

    fn open_reset(&mut self) {
        let configured = !Self::reset_code_candidates().is_empty();
        self.reset = Some(ResetState::new(configured));
        self.status = "Factory reset.".to_string();
    }

    /// Returns true when the entered code moves the modal to confirmation.
    fn submit_reset_code(&mut self) {
        let Some(state) = &self.reset else { return };
        if state.input.len() != 4 {
            if let Some(s) = &mut self.reset {
                s.error = Some("Enter all 4 digits.".to_string());
            }
            return;
        }
        if Self::reset_code_candidates().contains(&state.input) {
            if let Some(s) = &mut self.reset {
                s.stage = ResetStage::Confirm;
                s.confirm_yes = false;
                s.error = None;
            }
        } else if let Some(s) = &mut self.reset {
            s.input.clear();
            s.error = Some("Incorrect code.".to_string());
        }
    }

    fn factory_reset(&mut self) {
        self.reset = None;
        match Config::delete_files() {
            Ok(()) => {
                self.pending = false;
                self.pending_since = None;
                self.history.clear();
                self.lines.clear();
                self.input.clear();
                self.cursor = 0;
                self.sessions = vec![ChatSession::default()];
                self.active_tab = 0;
                self.agents = load_agents();
                self.skills = load_skills();
                self.agents_open = false;
                self.skills_open = false;
                self.settings_open = false;
                self.theme_picker = None;
                self.agent_creating = None;
                self.picker = None;
                self.effort_picker = None;
                self.last_tokens = None;
                self.last_think_secs = None;
                self.total_tokens = 0;
                self.btw_seq = self.btw_seq.wrapping_add(1);
                self.btw_pending = false;
                self.btw_since = None;
                self.request_seq = self.request_seq.wrapping_add(1);
                self.pending_kind = PendingKind::Chat;
                self.prompt_history.clear();
                self.history_index = None;
                self.history_draft = None;
                self.title_requests.clear();
                self.last_snapshot = None;
                self.focus_mode = false;
                self.mcp_open = false;
                crate::mcp::lock_clients(&self.mcp_clients).clear();
                self.config = Config::default();
                self.setup = SetupState::from_config(&self.config, self.config.active_kind());
                self.mode = Mode::Setup;
                self.push_line(
                    "info",
                    "Factory reset complete \u{2014} starting setup.".to_string(),
                    LineKind::Info,
                );
                self.status = "Factory reset complete.".to_string();
            }
            Err(err) => {
                self.push_line("error", format!("Factory reset failed: {err}"), LineKind::Error);
                self.status = format!("Reset failed: {}", truncate(&err, 60));
            }
        }
    }

    fn persist(&mut self) -> bool {
        match self.config.save() {
            Ok(_) => true,
            Err(err) => {
                self.push_line("error", format!("Could not save: {err}"), LineKind::Error);
                false
            }
        }
    }

    fn theme_index(&self) -> usize {
        let cur = self.config.theme.trim().to_ascii_lowercase();
        crate::ui::theme_names()
            .iter()
            .position(|n| *n == cur)
            .unwrap_or(5) // mono, the default theme
    }

    fn set_theme(&mut self, name: &str) {
        self.config.theme = name.to_string();
        if self.persist() {
            self.push_line("info", format!("Theme: {name}"), LineKind::Info);
            self.status.clear();
        }
    }

    // --- chat tabs -------------------------------------------------------
    fn stash_session(&mut self) {
        self.flush_streaming();
        if let Some(slot) = self.sessions.get_mut(self.active_tab) {
            slot.history = self.history.clone();
            slot.lines = self.lines.clone();
        }
    }

    fn load_session(&mut self, idx: usize) {
        if let Some(slot) = self.sessions.get(idx) {
            self.history = slot.history.clone();
            self.lines = slot.lines.clone();
        }
        self.input.clear();
        self.cursor = 0;
        self.scroll_offset = 0;
        self.cmd_highlight = 0;
        self.arg_highlight = 0;
        self.history_index = None;
        self.history_draft = None;
    }

    pub fn switch_tab(&mut self, idx: usize) {
        if idx == self.active_tab || idx >= self.sessions.len() {
            return;
        }
        if self.pending {
            self.status = "Wait for the current reply first.".to_string();
            return;
        }
        self.stash_session();
        self.active_tab = idx;
        self.load_session(idx);
        self.status = format!("Tab {} of {}", idx + 1, self.sessions.len());
    }

    pub fn cycle_tab(&mut self, dir: i32) {
        if self.sessions.len() <= 1 {
            return;
        }
        let n = self.sessions.len() as i32;
        let next = (self.active_tab as i32 + dir).rem_euclid(n) as usize;
        self.switch_tab(next);
    }

    pub fn new_tab(&mut self) {
        if self.pending {
            self.status = "Wait for the current reply first.".to_string();
            return;
        }
        self.stash_session();
        self.sessions.push(ChatSession::default());
        self.active_tab = self.sessions.len() - 1;
        self.history.clear();
        self.lines.clear();
        self.input.clear();
        self.cursor = 0;
        self.cmd_highlight = 0;
        self.status = format!("New chat tab ({} total).", self.sessions.len());
    }

    // --- request assembly (system prompt = agent + skills + memory) -----
    fn build_system_messages(&self) -> Vec<Message> {
        let mut msgs = vec![Message {
            role: Role::System,
            content: self.config.effective_system_prompt(),
        }];
        // Always-on formatting rule (also when a custom system prompt is
        // set): no triple-backtick fences in replies. /build adds its own
        // later, more specific fence instruction for machine extraction.
        msgs.push(Message {
            role: Role::System,
            content: "Formatting: never use triple-backtick code fences in your replies. When showing code or commands, write them as plain indented lines with no backticks, and keep lines short enough for a terminal.".to_string(),
        });
        // Active agent instructions (fresh scan so file edits apply).
        let agents = load_agents();
        if let Some(agent) = crate::agents::find_agent(&agents, &self.config.active_agent)
            && !agent.instructions.trim().is_empty()
        {
            msgs.push(Message {
                role: Role::System,
                content: agent.instructions.clone(),
            });
        }
        // Active skills.
        for skill in load_skills() {
            if self.config.active_skills.iter().any(|id| *id == skill.id) {
                let body: String = skill.body.chars().take(8000).collect();
                msgs.push(Message {
                    role: Role::System,
                    content: format!("Skill \"{}\":\n{body}", skill.title),
                });
            }
        }
        // Persistent memory.
        if self.config.memory_enabled && !self.config.memory.is_empty() {
            let facts: Vec<String> = self
                .config
                .memory
                .iter()
                .take(100)
                .map(|f| format!("- {f}"))
                .collect();
            msgs.push(Message {
                role: Role::System,
                content: format!("Remembered user context:\n{}", facts.join("\n")),
            });
        }
        msgs
    }

    /// (model, effort) for the next request, honoring agent overrides.
    fn resolved_model_effort(&self) -> (String, String) {
        let kind = self.config.active_kind();
        let mut model = self.config.model_for(kind);
        let mut effort = self.config.effort_level().to_string();
        let agents = load_agents();
        if let Some(agent) = crate::agents::find_agent(&agents, &self.config.active_agent) {
            if !agent.model.trim().is_empty() {
                model = agent.model.trim().to_string();
            }
            let e = agent.effort.trim().to_ascii_lowercase();
            if EFFORT_LEVELS.contains(&e.as_str()) {
                effort = e;
            }
        }
        (model, effort)
    }

    fn spawn_chat_request(&mut self, build: bool) {
        let kind = self.config.active_kind();
        let api_key = self.config.provider(kind).api_key.trim().to_string();
        let base_url = self.config.base_url(kind);
        let (model, effort) = self.resolved_model_effort();
        let mut request_history = self.build_system_messages();
        if build {
            request_history.push(Message {
                role: Role::System,
                content: "BUILD MODE: Create the app by outputting every file you create in exactly this format, one block per file, with complete contents (no ellipses or placeholders):\n\n### relative/path/to/file.ext\n```\n<full file contents>\n```\n\nUse relative paths only. Do NOT claim you ran tests, builds, or commands — the app writes your files to disk and verifies the build itself, then reports the real result. After the file blocks, add only a short summary of what was created.".to_string(),
            });
        }
        request_history.extend(self.history.clone());
        // Build mode must emit file blocks, not call tools: keep MCP out of
        // build requests so the model cannot wander into a tool loop.
        let mcp_arg = if build { None } else { Some(self.mcp_clients.clone()) };
        self.pending = true;
        self.pending_kind = if build { PendingKind::Build } else { PendingKind::Chat };
        self.pending_since = Some(Instant::now());
        self.request_seq = self.request_seq.wrapping_add(1);
        let seq = self.request_seq;
        self.status = "Sending\u{2026}".to_string();
        api::spawn_request(
            self.api_tx.clone(),
            seq,
            api::PURPOSE_MAIN,
            kind,
            api_key,
            base_url,
            model,
            effort,
            request_history,
            mcp_arg,
        );
    }

    /// `/update`: check GitHub for a newer release and install it in place.
    /// Runs on a background thread; progress arrives as info lines.
    fn start_update(&mut self) {
        let current = env!("CARGO_PKG_VERSION");
        self.push_line(
            "info",
            format!("Checking for updates (current v{current})\u{2026}"),
            LineKind::Info,
        );
        crate::api::spawn_update(self.api_tx.clone());
        self.status = "Checking for updates\u{2026}".to_string();
    }

    /// Fire a `/btw` side question alongside (or instead of) the main request.
    /// Its answer lands in the chat as a btw line only — main history is untouched.
    fn spawn_btw(&mut self, question: &str) {
        let kind = self.config.active_kind();
        let api_key = self.config.provider(kind).api_key.trim().to_string();
        let base_url = self.config.base_url(kind);
        let (model, effort) = self.resolved_model_effort();
        let mut request_history = self.build_system_messages();
        request_history.extend(self.history.clone());
        request_history.push(Message {
            role: Role::User,
            content: question.to_string(),
        });
        self.btw_seq = self.btw_seq.wrapping_add(1);
        let seq = self.btw_seq;
        self.btw_pending = true;
        self.btw_since = Some(Instant::now());
        api::spawn_request(
            self.api_tx.clone(),
            seq,
            api::PURPOSE_BTW,
            kind,
            api_key,
            base_url,
            model,
            effort,
            request_history,
            None,
        );
    }

    /// Ask a small model call to name a fresh tab from its first prompt.
    /// Fire-and-forget: reply is routed back by purpose and stored by tab.
    fn spawn_title(&mut self, prompt: &str) {
        let kind = self.config.active_kind();
        let api_key = self.config.provider(kind).api_key.trim().to_string();
        if api_key.is_empty() {
            return;
        }
        let (model, effort) = self.resolved_model_effort();
        self.title_seq = self.title_seq.wrapping_add(1);
        let seq = self.title_seq;
        self.title_requests.push((seq, self.active_tab));
        api::spawn_request(
            self.api_tx.clone(),
            seq,
            api::PURPOSE_TITLE,
            kind,
            api_key,
            self.config.base_url(kind),
            model,
            effort,
            vec![
                Message {
                    role: Role::System,
                    content: "Generate a short title (max 5 words, no quotes, no punctuation) for a coding chat that starts with the user's request. Reply with ONLY the title.".to_string(),
                },
                Message { role: Role::User, content: prompt.to_string() },
            ],
            None,
        );
    }

    /// Esc while thinking: invalidate the in-flight main request. The
    /// background thread still finishes its HTTP call, but its reply is
    /// dropped by the sequence check in poll_api.
    fn cancel_pending(&mut self) {
        self.request_seq = self.request_seq.wrapping_add(1);
        self.pending = false;
        self.pending_since = None;
        self.pending_kind = PendingKind::Chat;
        self.push_line("info", "Prompt cancelled.".to_string(), LineKind::Info);
        self.status.clear();
    }

    fn cancel_btw(&mut self) {
        self.btw_seq = self.btw_seq.wrapping_add(1);
        self.btw_pending = false;
        self.btw_since = None;
        self.push_line("info", "Side question cancelled.".to_string(), LineKind::Info);
        self.status.clear();
    }

    fn insert_at_cursor(&mut self, c: char) {
        let byte = self
            .input
            .char_indices()
            .nth(self.cursor)
            .map(|(i, _)| i)
            .unwrap_or(self.input.len());
        self.input.insert(byte, c);
        self.cursor += 1;
    }

    fn backspace_at_cursor(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            if let Some(byte) = self.input.char_indices().nth(self.cursor).map(|(i, _)| i) {
                self.input.remove(byte);
            }
        }
    }

    fn delete_at_cursor(&mut self) {
        if let Some(byte) = self.input.char_indices().nth(self.cursor).map(|(i, _)| i) {
            self.input.remove(byte);
        }
    }

    fn cursor_word_left(&mut self) {
        let chars: Vec<char> = self.input.chars().collect();
        let mut i = self.cursor.min(chars.len());
        while i > 0 && chars[i - 1] == ' ' {
            i -= 1;
        }
        while i > 0 && chars[i - 1] != ' ' {
            i -= 1;
        }
        self.cursor = i;
    }

    fn cursor_word_right(&mut self) {
        let chars: Vec<char> = self.input.chars().collect();
        let mut i = self.cursor.min(chars.len());
        while i < chars.len() && chars[i] == ' ' {
            i += 1;
        }
        while i < chars.len() && chars[i] != ' ' {
            i += 1;
        }
        self.cursor = i;
    }

    pub fn close_tab(&mut self, idx: usize) {
        if idx >= self.sessions.len() {
            return;
        }
        if self.sessions.len() <= 1 {
            self.status = "Cannot close the last tab.".to_string();
            return;
        }
        if self.pending {
            self.status = "Wait for the current reply first.".to_string();
            return;
        }
        self.sessions.remove(idx);
        if self.active_tab >= self.sessions.len() {
            self.active_tab = self.sessions.len() - 1;
        } else if idx < self.active_tab {
            self.active_tab -= 1;
        }
        self.load_session(self.active_tab);
        self.status = format!("Tab closed ({} left).", self.sessions.len());
    }

    pub fn close_active_tab(&mut self) {
        let i = self.active_tab;
        self.close_tab(i);
    }

    /// Branch the current chat into a new tab with the same conversation.
    pub fn fork_tab(&mut self) {
        if self.pending {
            self.status = "Wait for the current reply first.".to_string();
            return;
        }
        self.stash_session();
        let title = format!("{} (fork)", self.sessions[self.active_tab].title);
        self.sessions.push(ChatSession {
            title,
            history: self.history.clone(),
            lines: self.lines.clone(),
        });
        self.active_tab = self.sessions.len() - 1;
        self.load_session(self.active_tab);
        self.status = "Forked chat into a new tab.".to_string();
    }

    /// Scroll the chat: positive delta moves towards older lines.
    pub fn scroll_by(&mut self, delta: i32) {
        if delta >= 0 {
            self.scroll_offset = self.scroll_offset.saturating_add(delta as usize);
        } else {
            self.scroll_offset = self.scroll_offset.saturating_sub((-delta) as usize);
        }
    }

    pub fn clear_hits(&self) {
        self.hit_zones.borrow_mut().clear();
    }

    pub fn push_hit(&self, x: u16, y: u16, w: u16, h: u16, action: HitAction) {
        self.hit_zones.borrow_mut().push(HitZone { x, y, w, h, action });
    }

    /// Dispatch a left click at terminal coordinates to the zone rendered
    /// there last frame (topmost = most recently registered wins).
    pub fn on_mouse_click(&mut self, col: u16, row: u16) {
        let found = {
            let zones = self.hit_zones.borrow();
            zones
                .iter()
                .rev()
                .find(|z| col >= z.x && col < z.x.saturating_add(z.w) && row >= z.y && row < z.y.saturating_add(z.h))
                .copied()
        };
        let Some(zone) = found else { return };
        let action = zone.action;
        self.touch();
        match action {
            HitAction::ChatTab(i) => self.switch_tab(i),
            HitAction::ChatTabClose(i) => self.close_tab(i),
            HitAction::CmdSuggest(i) => {
                let sugg = self.command_suggestions();
                if let Some(spec) = sugg.get(i) {
                    let name = spec.name;
                    self.complete_command(name);
                }
            }
            HitAction::ArgSuggest(i) => {
                let sugg = self.argument_suggestions();
                if let Some(s) = sugg.get(i) {
                    let v = s.value.clone();
                    self.complete_argument(&v);
                }
            }
            HitAction::SettingsItem(i) => {
                self.settings_selected = i;
                match i {
                    0 => {
                        self.settings_open = false;
                        self.open_model_picker();
                    }
                    1 => {
                        self.settings_open = false;
                        let cur = self.config.effort_level();
                        self.effort_picker =
                            Some(EFFORT_LEVELS.iter().position(|l| *l == cur).unwrap_or(1));
                    }
                    2 => {
                        self.settings_open = false;
                        self.open_setup();
                    }
                    3 => {
                        self.config.memory_enabled = !self.config.memory_enabled;
                        let on = self.config.memory_enabled;
                        if self.persist() {
                            self.status = format!("Memory {}.", if on { "on" } else { "off" });
                        }
                    }
                    4 => {
                        self.settings_open = false;
                        self.theme_picker = Some(self.theme_index());
                    }
                    _ => {
                        self.settings_open = false;
                        self.open_reset();
                    }
                }
            }
            HitAction::ThemeItem(i) => {
                let names = crate::ui::theme_names();
                if i < names.len() {
                    let name = names[i];
                    self.theme_picker = None;
                    self.set_theme(name);
                }
            }
            HitAction::AgentItem(i) => {
                if let Some(agent) = self.agents.get(i).cloned() {
                    self.config.active_agent = if agent.is_main() {
                        String::new()
                    } else {
                        agent.name.clone()
                    };
                    if self.persist() {
                        self.push_line("info", format!("Agent: {}", agent.name), LineKind::Info);
                    }
                }
            }
            HitAction::SkillItem(i) => {
                if let Some(skill) = self.skills.get(i).cloned() {
                    if let Some(pos) = self.config.active_skills.iter().position(|s| *s == skill.id) {
                        self.config.active_skills.remove(pos);
                    } else {
                        self.config.active_skills.push(skill.id);
                    }
                    let _ = self.persist();
                }
            }
            HitAction::ModelItem(i) => {
                if self.picker.is_some() {
                    if let Some(p) = &mut self.picker {
                        p.selected = i;
                    }
                    self.picker_select();
                }
            }
            HitAction::EffortItem(i) => {
                if i < EFFORT_LEVELS.len() {
                    self.effort_picker = None;
                    self.set_effort(EFFORT_LEVELS[i]);
                }
            }
            HitAction::ResetYes => {
                let yes = self.reset.as_ref().map(|s| s.confirm_yes).unwrap_or(false);
                if yes {
                    self.factory_reset();
                } else if let Some(s) = &mut self.reset {
                    // First click selects Yes; clicking again confirms.
                    s.confirm_yes = true;
                }
            }
            HitAction::ResetNo => {
                if let Some(s) = &mut self.reset {
                    s.confirm_yes = false;
                }
            }
            HitAction::McpItem(i) => {
                if let Some(cfg) = self.config.mcp_servers.get(i).cloned() {
                    if crate::mcp::lock_clients(&self.mcp_clients)
                        .iter()
                        .any(|c| c.name == cfg.name)
                    {
                        crate::mcp::lock_clients(&self.mcp_clients).retain(|c| c.name != cfg.name);
                        self.status = format!("MCP {} disconnected.", cfg.name);
                    } else {
                        self.status = format!("Connecting MCP {}…", cfg.name);
                        self.spawn_mcp_connect(cfg);
                    }
                }
            }
            HitAction::InputBox(ox, oy) => {
                // Approximate caret placement from the click position
                // (word-wrap boundaries make this a best-effort mapping).
                let inner_w = zone.w.saturating_sub(2).max(1) as usize;
                let row_off = row.saturating_sub(oy) as usize;
                let col_off = col.saturating_sub(ox + 2) as usize;
                self.cursor = (row_off * inner_w + col_off).min(self.input.chars().count());
            }
        }
    }

    pub fn on_mouse_scroll(&mut self, up: bool) {
        if self.mode != Mode::Normal
            || self.picker.is_some()
            || self.effort_picker.is_some()
            || self.reset.is_some()
            || self.theme_picker.is_some()
            || self.settings_open
            || self.agents_open
            || self.skills_open
            || self.mcp_open
        {
            return;
        }
        self.touch();
        self.scroll_by(if up { 3 } else { -3 });
    }

    /// Undo the last `/build`: delete files it created and restore backups
    /// of files it overwrote, from the snapshot taken before writing.
    fn rewind(&mut self) {
        let Some(snap) = self.last_snapshot.take() else {
            self.push_line(
                "info",
                "Nothing to rewind — no /build snapshot this session.".to_string(),
                LineKind::Info,
            );
            return;
        };
        let cwd = std::env::current_dir().unwrap_or_default();
        let mut changed = 0usize;
        for rel in &snap.created {
            let p = cwd.join(rel);
            if p.exists() && std::fs::remove_file(&p).is_ok() {
                changed += 1;
            }
        }
        for rel in &snap.backups {
            let from = snap.dir.join(rel);
            let to = cwd.join(rel);
            if from.exists() {
                if let Some(parent) = to.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if std::fs::copy(&from, &to).is_ok() {
                    changed += 1;
                }
            }
        }
        let _ = std::fs::remove_dir_all(&snap.dir);
        self.push_line(
            "info",
            format!("Rewound build: {changed} file(s) restored or removed."),
            LineKind::Info,
        );
        self.status.clear();
    }

    pub fn mcp_connected_names(&self) -> Vec<String> {
        crate::mcp::lock_clients(&self.mcp_clients)
            .iter()
            .map(|c| c.name.clone())
            .collect()
    }

    fn spawn_mcp_connect(&mut self, cfg: crate::config::McpServerConfig) {
        let clients = self.mcp_clients.clone();
        let tx = self.api_tx.clone();
        std::thread::spawn(move || match crate::mcp::connect(&cfg) {
            Ok(client) => {
                let name = client.name.clone();
                let n = client.tools.len();
                crate::mcp::lock_clients(&clients).push(client);
                let _ = tx.send(ApiEvent::Local(format!("MCP {name} connected ({n} tools)")));
            }
            Err(err) => {
                let _ = tx.send(ApiEvent::Local(format!("MCP {} failed: {err}", cfg.name)));
            }
        });
    }

    fn history_prev(&mut self) {
        if self.prompt_history.is_empty() {
            return;
        }
        let idx = match self.history_index {
            None => {
                self.history_draft = Some(self.input.clone());
                self.prompt_history.len() - 1
            }
            Some(0) => 0,
            Some(i) => i - 1,
        };
        self.history_index = Some(idx);
        self.input = self.prompt_history[idx].clone();
        self.cursor = self.input.chars().count();
        self.cmd_highlight = 0;
        self.arg_highlight = 0;
    }

    fn history_next(&mut self) {
        let Some(idx) = self.history_index else { return };
        if idx + 1 < self.prompt_history.len() {
            self.history_index = Some(idx + 1);
            self.input = self.prompt_history[idx + 1].clone();
        } else {
            self.history_index = None;
            self.input = self.history_draft.take().unwrap_or_default();
        }
        self.cursor = self.input.chars().count();
        self.cmd_highlight = 0;
        self.arg_highlight = 0;
    }

    /// `/build` stage 2 result handling: pull `### path` + fenced blocks out
    /// of the AI reply, write them under the working directory, list what
    /// was created, and kick off a real cargo verification build.
    fn extract_and_write_build_files(&mut self, text: &str) {
        let files = extract_files(text);
        if files.is_empty() {
            self.push_line(
                "info",
                "No file blocks found in the AI response — nothing was written. Try /build again with more detail.".to_string(),
                LineKind::Info,
            );
            return;
        }
        let cwd = std::env::current_dir().unwrap_or_default();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let snap_dir = dirs::home_dir()
            .map(|h| h.join(".catcode").join("snapshots").join(stamp.to_string()))
            .unwrap_or_default();
        let mut created: Vec<String> = Vec::new();
        let mut backups: Vec<String> = Vec::new();
        let mut created_any_code = false;
        // Snapshot each target only on its first write in this build, so a
        // duplicated path in the model output cannot clobber the backup of
        // the original file with intermediate content.
        let mut seen: HashSet<std::path::PathBuf> = HashSet::new();
        for (rel, content) in &files {
            let rel_target = match sanitize_build_path(rel) {
                Ok(p) => p,
                Err(err) => {
                    self.push_line("error", format!("Could not write {rel}: {err}"), LineKind::Error);
                    continue;
                }
            };
            let abs = cwd.join(&rel_target);
            if seen.insert(rel_target.clone()) {
                if abs.exists() {
                    let snap_path = snap_dir.join(&rel_target);
                    if let Some(parent) = snap_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if std::fs::copy(&abs, &snap_path).is_ok() {
                        backups.push(rel_target.display().to_string());
                    }
                } else {
                    created.push(rel_target.display().to_string());
                }
            }
            match write_build_file(rel, content) {
                Ok(_) => {
                    self.push_line(
                        "info",
                        format!("Created {rel} ({} bytes)", content.len()),
                        LineKind::Info,
                    );
                    if rel.ends_with(".rs") || rel == "Cargo.toml" {
                        created_any_code = true;
                    }
                }
                Err(err) => {
                    self.push_line("error", format!("Could not write {rel}: {err}"), LineKind::Error);
                }
            }
        }
        if !created.is_empty() || !backups.is_empty() {
            self.last_snapshot = Some(BuildSnapshot {
                dir: snap_dir,
                created,
                backups,
            });
        }
        if created_any_code {
            self.spawn_verification();
        }
    }

    /// Run `cargo build` on a background thread; the result returns as a
    /// Local event and is rendered as info lines in chat.
    fn spawn_verification(&mut self) {
        self.push_line("info", "Verifying: cargo build\u{2026}".to_string(), LineKind::Info);
        let tx = self.api_tx.clone();
        std::thread::spawn(move || {
            let text = match std::process::Command::new("cargo").arg("build").output() {
                Ok(out) => {
                    let mut combined = String::from_utf8_lossy(&out.stdout).to_string();
                    combined.push_str(&String::from_utf8_lossy(&out.stderr));
                    let tail: Vec<&str> = combined.lines().rev().take(12).collect();
                    let tail: Vec<&str> = tail.into_iter().rev().collect();
                    format!(
                        "Verification — cargo build {}:\n{}",
                        if out.status.success() { "OK" } else { "FAILED" },
                        tail.join("\n").trim()
                    )
                }
                Err(err) => format!("Verification — could not run cargo build: {err}"),
            };
            let _ = tx.send(ApiEvent::Local(text));
        });
    }

    /// Tiny heuristic long-term memory: "remember that X", "my name is X", …
    fn maybe_remember(&mut self, prompt: &str) {
        if !self.config.memory_enabled {
            return;
        }
        let trimmed = prompt.trim();
        let lower = trimmed.to_ascii_lowercase();
        let fact: Option<String> = if let Some(rest) = lower.strip_prefix("remember that ") {
            Some(trimmed[trimmed.len() - rest.len()..].trim().to_string())
        } else if let Some(rest) = lower.strip_prefix("remember to ") {
            Some(format!("User asked to remember to {}.", trimmed[trimmed.len() - rest.len()..].trim()))
        } else if let Some(rest) = lower.strip_prefix("my name is ") {
            Some(format!("User's name is {}.", trimmed[trimmed.len() - rest.len()..].trim()))
        } else if let Some(rest) = lower.strip_prefix("i prefer ") {
            Some(format!("User prefers {}.", trimmed[trimmed.len() - rest.len()..].trim()))
        } else if let Some(rest) = lower.strip_prefix("i live in ") {
            Some(format!("User lives in {}.", trimmed[trimmed.len() - rest.len()..].trim()))
        } else {
            None
        };
        let Some(fact) = fact.filter(|f| !f.is_empty()) else { return };
        if self.config.memory.contains(&fact) {
            return;
        }
        self.config.memory.push(fact.clone());
        while self.config.memory.len() > 100 {
            self.config.memory.remove(0);
        }
        if self.persist() {
            self.push_line("info", format!("Remembered: {fact}"), LineKind::Info);
        }
    }

    fn push_line(&mut self, _role: &'static str, text: String, kind: LineKind) {
        self.lines.push(ChatLine { text, kind });
    }

    /// Models offered in the picker for a provider: the user's own
    /// configured model first (always visible, even if the provider's
    /// list doesn't contain it), then the REAL list fetched from the
    /// provider's `/models` endpoint. No hardcoded presets — accounts
    /// with hundreds of models (e.g. OpenRouter) show all of them.
    fn model_items_for(&self, kind: ProviderKind) -> Vec<String> {
        let mut items = Vec::new();
        let current = self.config.provider(kind).model.trim().to_string();
        if !current.is_empty() {
            items.push(current);
        }
        if let Some(models) = self.models_cache.get(&kind) {
            for m in models {
                if !items.contains(m) {
                    items.push(m.clone());
                }
            }
        }
        items
    }

    /// Start a background `/models` fetch for a provider unless we already
    /// have its real list or a fetch is in flight. No-op without a key/URL.
    fn ensure_models_fetch(&mut self, kind: ProviderKind) {
        if self.models_cache.contains_key(&kind) || self.models_loading.contains(&kind) {
            return;
        }
        let key = self.config.provider(kind).api_key.trim().to_string();
        let base = self.config.base_url(kind);
        if key.is_empty() || base.trim().is_empty() {
            return;
        }
        self.models_loading.insert(kind);
        self.models_errors.remove(&kind);
        crate::api::spawn_models_request(self.api_tx.clone(), kind, key, base);
        if self.picker.as_ref().map(|p| p.provider) == Some(kind) {
            self.status =
                "Fetching models from the provider\u{2026} (or type a name in Filter)."
                    .to_string();
        }
    }

    pub fn open_model_picker(&mut self) {
        let provider = self.config.active_kind();
        let items = self.model_items_for(provider);
        self.picker = Some(ModelPicker {
            provider,
            filter: String::new(),
            items,
            selected: 0,
        });
        self.status = "Choose a model — Enter selects, Tab switches provider.".to_string();
        if self.models_cache.contains_key(&provider) {
            // Real list already loaded; ensure_models_fetch is a no-op and
            // the status above stands.
        } else if self.config.provider(provider).api_key.trim().is_empty() {
            self.status =
                "No API key for this provider yet — set one with /keys, or type a model name."
                    .to_string();
        }
        self.ensure_models_fetch(provider);
    }

    /// Models visible in the picker after applying the filter.
    /// A non-matching filter yields itself as a "use typed name" entry.
    pub fn picker_visible(&self) -> Vec<String> {
        let Some(picker) = &self.picker else {
            return Vec::new();
        };
        if picker.filter.trim().is_empty() {
            return picker.items.clone();
        }
        let needle = picker.filter.trim().to_ascii_lowercase();
        let matches: Vec<String> = picker
            .items
            .iter()
            .filter(|m| m.to_ascii_lowercase().contains(&needle))
            .cloned()
            .collect();
        if matches.is_empty() {
            vec![picker.filter.trim().to_string()]
        } else {
            matches
        }
    }

    fn picker_cycle_provider(&mut self, dir: i32) {
        let kinds = self.config.provider_kinds();
        let provider = match &self.picker {
            Some(p) => p.provider.cycle_in(&kinds, dir),
            None => return,
        };
        let items = self.model_items_for(provider);
        if let Some(picker) = &mut self.picker {
            picker.provider = provider;
            picker.items = items;
            picker.selected = 0;
        }
        self.ensure_models_fetch(provider);
    }

    fn picker_select(&mut self) {
        let Some(picker) = &self.picker else { return };
        let provider = picker.provider;
        let visible = self.picker_visible();
        if visible.is_empty() {
            return;
        }
        let idx = picker.selected.min(visible.len() - 1);
        let model = visible[idx].clone();
        self.picker = None;
        self.set_model(provider, &model);
    }

    /// Slash-command matches for the current input (`/…` with no space yet).
    pub fn command_suggestions(&self) -> Vec<&'static CommandSpec> {
        if self.picker.is_some() || self.effort_picker.is_some() || self.reset.is_some() || self.theme_picker.is_some() || self.settings_open || self.agents_open || self.skills_open || self.mcp_open || !self.input.starts_with('/') {
            return Vec::new();
        }
        let token = self.input.split_whitespace().next().unwrap_or("");
        // Once a space follows the command name we're typing its argument.
        if self.input.len() > token.len() {
            return Vec::new();
        }
        let prefix = token.trim_start_matches('/');
        COMMANDS
            .iter()
            .filter(|c| c.name.starts_with(prefix))
            .collect()
    }

    fn complete_command(&mut self, name: &str) {
        self.input = format!("/{name} ");
        self.cursor = self.input.chars().count();
        self.cmd_highlight = 0;
        self.arg_highlight = 0;
    }

    fn complete_argument(&mut self, value: &str) {
        if let Some(space) = self.input.find(' ') {
            let cmd = self.input[..space].to_string();
            self.input = format!("{cmd} {value}");
            self.cursor = self.input.chars().count();
        }
        self.arg_highlight = 0;
    }

    /// Argument completions for commands that take a list-like argument:
    /// `/theme`, `/cd`, `/effort`, `/model`, `/memory`.
    pub fn argument_suggestions(&self) -> Vec<ArgSuggestion> {
        if self.mode != Mode::Normal
            || self.picker.is_some()
            || self.effort_picker.is_some()
            || self.reset.is_some()
            || self.theme_picker.is_some()
            || self.settings_open
            || self.agents_open
            || self.skills_open
            || self.mcp_open
        {
            return Vec::new();
        }
        let Some(space) = self.input.find(' ') else {
            return Vec::new();
        };
        let cmd = self.input[..space].trim_start_matches('/');
        let arg = self.input[space + 1..].trim_start_matches(' ');
        match cmd {
            "theme" => {
                let needle = arg.to_ascii_lowercase();
                let current = self.config.theme.trim().to_ascii_lowercase();
                crate::ui::theme_names()
                    .iter()
                    .filter(|n| needle.is_empty() || n.starts_with(needle.as_str()))
                    .map(|n| ArgSuggestion {
                        label: n.to_string(),
                        value: n.to_string(),
                        desc: if *n == current { "current".to_string() } else { String::new() },
                    })
                    .collect()
            }
            "effort" => {
                let needle = arg.to_ascii_lowercase();
                EFFORT_LEVELS
                    .iter()
                    .filter(|l| needle.is_empty() || l.starts_with(needle.as_str()))
                    .map(|l| ArgSuggestion {
                        label: l.to_string(),
                        value: l.to_string(),
                        desc: Self::effort_glyph(l).to_string(),
                    })
                    .collect()
            }
            "system" => {
                let needle = arg.to_ascii_lowercase();
                ["set", "reset"]
                    .into_iter()
                    .filter(|n| needle.is_empty() || n.starts_with(needle.as_str()))
                    .map(|n| ArgSuggestion {
                        label: n.to_string(),
                        value: n.to_string(),
                        desc: if n == "set" {
                            "set a custom system prompt".to_string()
                        } else {
                            "restore the built-in default".to_string()
                        },
                    })
                    .collect()
            }
            "model" => {
                let needle = arg.to_ascii_lowercase();
                let kind = self.config.active_kind();
                let current = self.config.provider(kind).model.trim().to_string();
                self.model_items_for(kind)
                    .into_iter()
                    .filter(|m| needle.is_empty() || m.to_ascii_lowercase().contains(needle.as_str()))
                    .map(|m| {
                        let desc = if m == current { "current".to_string() } else { String::new() };
                        ArgSuggestion { label: m.clone(), value: m, desc }
                    })
                    .collect()
            }
            "cd" => complete_path(arg.trim()),
            "memory" => {
                let rest = arg.trim();
                match rest.split_once(' ') {
                    None => {
                        const SUBS: [(&str, &str); 5] = [
                            ("add", "remember a fact"),
                            ("forget", "remove by number"),
                            ("clear", "erase all memory"),
                            ("on", "enable memory"),
                            ("off", "disable memory"),
                        ];
                        SUBS.iter()
                            .filter(|(s, _)| rest.is_empty() || s.starts_with(&rest.to_ascii_lowercase()))
                            .map(|(s, d)| ArgSuggestion {
                                label: s.to_string(),
                                value: s.to_string(),
                                desc: d.to_string(),
                            })
                            .collect()
                    }
                    Some((sub, subarg)) if sub == "forget" => {
                        let needle = subarg.trim().to_ascii_lowercase();
                        self.config
                            .memory
                            .iter()
                            .enumerate()
                            .filter(|(_, f)| needle.is_empty() || f.to_ascii_lowercase().contains(needle.as_str()))
                            .map(|(i, f)| ArgSuggestion {
                                value: format!("forget {}", i + 1),
                                label: format!("{}. {f}", i + 1),
                                desc: String::new(),
                            })
                            .collect()
                    }
                    Some(_) => Vec::new(),
                }
            }
            "mcp" => {
                let rest = arg.trim();
                if rest.contains(' ') {
                    Vec::new()
                } else {
                    ["add", "remove", "list", "tools"]
                        .iter()
                        .filter(|s| rest.is_empty() || s.starts_with(&rest.to_ascii_lowercase()))
                        .map(|s| ArgSuggestion {
                            label: s.to_string(),
                            value: s.to_string(),
                            desc: String::new(),
                        })
                        .collect()
                }
            }
            _ => Vec::new(),
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        self.touch();
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // Ctrl+C never exits (it may be used for copying in the terminal);
        // Ctrl+Q is the only quit shortcut.
        if ctrl && matches!(key.code, KeyCode::Char('q')) {
            self.should_quit = true;
            return;
        }
        // F2 toggles mouse capture: OFF lets the terminal select/copy text
        // natively (clickable tabs/wheel stop working until re-enabled).
        if matches!(key.code, KeyCode::F(2)) {
            self.mouse_capture = !self.mouse_capture;
            self.status = if self.mouse_capture {
                "Mouse capture ON — clickable tabs and wheel work again.".to_string()
            } else {
                "Mouse capture OFF — drag to select text, Ctrl+C copies. F2 re-enables the mouse."
                    .to_string()
            };
            return;
        }
        match self.mode {
            Mode::Setup => self.on_setup_key(key, ctrl),
            Mode::Normal => self.on_normal_key(key, ctrl),
        }
    }

    pub fn on_paste(&mut self, text: String) {
        self.touch();
        let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
        if cleaned.is_empty() {
            return;
        }
        if let Some(state) = &mut self.reset {
            if state.stage == ResetStage::Entry {
                let configured = !Self::reset_code_candidates().is_empty();
                for c in cleaned.chars() {
                    if c.is_ascii_digit() && state.input.len() < 4 {
                        state.input.push(c);
                    }
                }
                if configured {
                    state.error = None;
                }
            }
            return;
        }
        if let Some(name) = &mut self.agent_creating {
            for c in cleaned.chars() {
                if (c.is_ascii_alphanumeric() || c == '-' || c == '_') && name.len() < 32 {
                    name.push(c);
                }
            }
            return;
        }
        if let Some(picker) = &mut self.picker {
            picker.filter.push_str(&cleaned);
            picker.selected = 0;
            return;
        }
        match self.mode {
            Mode::Setup => match self.setup.field {
                SetupField::Key => self.setup.key_input.push_str(&cleaned),
                SetupField::BaseUrl => self.setup.base_url_input.push_str(&cleaned),
                SetupField::Model => self.setup.model_input.push_str(&cleaned),
            },
            Mode::Normal => {
                for c in cleaned.chars() {
                    self.insert_at_cursor(c);
                }
                self.cmd_highlight = 0;
                self.arg_highlight = 0;
            }
        }
    }

    fn on_normal_key(&mut self, key: KeyEvent, ctrl: bool) {
        // Chat-tab shortcuts: Alt+←/→ cycle, Alt+1..9 jump.
        if key.modifiers.contains(KeyModifiers::ALT) {
            match key.code {
                KeyCode::Right => self.cycle_tab(1),
                KeyCode::Left => self.cycle_tab(-1),
                KeyCode::Char(c) if c.is_ascii_digit() && c != '0' => {
                    self.switch_tab((c as u8 - b'1') as usize)
                }
                _ => {}
            }
            return;
        }
        if ctrl {
            if key.code == KeyCode::Char('k')
                && self.picker.is_none()
                && self.effort_picker.is_none()
                && self.reset.is_none()
                && self.theme_picker.is_none()
                && !self.settings_open
                && !self.agents_open
                && !self.skills_open
                && !self.mcp_open
            {
                self.open_model_picker();
            } else if key.code == KeyCode::Char('t') && !self.agents_open && !self.skills_open {
                self.new_tab();
            } else if key.code == KeyCode::Left {
                self.cursor_word_left();
            } else if key.code == KeyCode::Right {
                self.cursor_word_right();
            } else if (key.code == KeyCode::Esc || key.code == KeyCode::Char('w'))
                && self.picker.is_none()
                && self.effort_picker.is_none()
                && self.reset.is_none()
                && self.theme_picker.is_none()
                && !self.settings_open
                && !self.agents_open
                && !self.skills_open
                && !self.mcp_open
            {
                self.close_active_tab();
            }
            return;
        }

        // Factory-reset modal owns the keyboard while open.
        if self.reset.is_some() {
            let stage = self.reset.as_ref().map(|s| s.stage);
            match stage {
                Some(ResetStage::Entry) => match key.code {
                    KeyCode::Char(c) if c.is_ascii_digit() => {
                        let configured = !Self::reset_code_candidates().is_empty();
                        if let Some(s) = &mut self.reset {
                            if s.input.len() < 4 {
                                s.input.push(c);
                            }
                            if configured {
                                s.error = None;
                            }
                        }
                    }
                    KeyCode::Backspace => {
                        if let Some(s) = &mut self.reset {
                            s.input.pop();
                        }
                    }
                    KeyCode::Enter => self.submit_reset_code(),
                    KeyCode::Esc => {
                        self.reset = None;
                        self.status = "Reset cancelled.".to_string();
                    }
                    _ => {}
                },
                Some(ResetStage::Confirm) => match key.code {
                    KeyCode::Left | KeyCode::Right | KeyCode::Tab => {
                        if let Some(s) = &mut self.reset {
                            s.confirm_yes = !s.confirm_yes;
                        }
                    }
                    KeyCode::Char('y') | KeyCode::Char('Y') => {
                        if let Some(s) = &mut self.reset {
                            s.confirm_yes = true;
                        }
                    }
                    KeyCode::Char('n') | KeyCode::Char('N') => {
                        if let Some(s) = &mut self.reset {
                            s.confirm_yes = false;
                        }
                    }
                    KeyCode::Enter => {
                        let yes = self.reset.as_ref().map(|s| s.confirm_yes).unwrap_or(false);
                        if yes {
                            self.factory_reset();
                        } else {
                            self.reset = None;
                            self.status = "Reset cancelled.".to_string();
                        }
                    }
                    KeyCode::Esc => {
                        self.reset = None;
                        self.status = "Reset cancelled.".to_string();
                    }
                    _ => {}
                },
                None => {}
            }
            return;
        }

        // Settings modal owns the keyboard while open.
        if self.settings_open {
            const N: usize = 6;
            match key.code {
                KeyCode::Up => {
                    self.settings_selected = (self.settings_selected + N - 1) % N;
                }
                KeyCode::Down => {
                    self.settings_selected = (self.settings_selected + 1) % N;
                }
                KeyCode::Enter => match self.settings_selected {
                    0 => {
                        self.settings_open = false;
                        self.open_model_picker();
                    }
                    1 => {
                        self.settings_open = false;
                        let cur = self.config.effort_level();
                        self.effort_picker =
                            Some(EFFORT_LEVELS.iter().position(|l| *l == cur).unwrap_or(1));
                    }
                    2 => {
                        self.settings_open = false;
                        self.open_setup();
                    }
                    3 => {
                        self.config.memory_enabled = !self.config.memory_enabled;
                        let on = self.config.memory_enabled;
                        if self.persist() {
                            self.status = format!("Memory {}.", if on { "on" } else { "off" });
                        }
                    }
                    4 => {
                        self.settings_open = false;
                        self.theme_picker = Some(self.theme_index());
                    }
                    _ => {
                        self.settings_open = false;
                        self.open_reset();
                    }
                },
                KeyCode::Tab => {
                    self.settings_selected = (self.settings_selected + 1) % N;
                }
                KeyCode::BackTab => {
                    self.settings_selected = (self.settings_selected + N - 1) % N;
                }
                KeyCode::Esc => self.settings_open = false,
                _ => {}
            }
            return;
        }

        // Theme picker owns the keyboard while open.
        if let Some(sel) = self.theme_picker {
            let names = crate::ui::theme_names();
            let n = names.len();
            match key.code {
                KeyCode::Up => self.theme_picker = Some((sel + n - 1) % n),
                KeyCode::Down => self.theme_picker = Some((sel + 1) % n),
                KeyCode::Enter => {
                    let name = names[sel.min(n - 1)];
                    self.theme_picker = None;
                    self.set_theme(name);
                }
                KeyCode::Char(c) if c.is_ascii_digit() && c != '0' => {
                    let i = (c as u8 - b'1') as usize;
                    if i < n {
                        self.theme_picker = None;
                        self.set_theme(names[i]);
                    }
                }
                KeyCode::Tab => self.theme_picker = Some((sel + 1) % n),
                KeyCode::BackTab => self.theme_picker = Some((sel + n - 1) % n),
                KeyCode::Esc => self.theme_picker = None,
                _ => {}
            }
            return;
        }

        // Agents modal owns the keyboard while open.
        if self.agents_open {
            if self.agent_creating.is_some() {
                match key.code {
                    KeyCode::Esc => self.agent_creating = None,
                    KeyCode::Enter => {
                        let name = self.agent_creating.take().unwrap_or_default();
                        match crate::agents::create_agent_file(&name) {
                            Ok(path) => {
                                self.agents = load_agents();
                                if self.agents_selected >= self.agents.len() {
                                    self.agents_selected = self.agents.len().saturating_sub(1);
                                }
                                self.status = format!("Created {}. Edit it, then press r to reload.", path.display());
                            }
                            Err(err) => {
                                self.status = truncate(&err, 70);
                                self.agent_creating = Some(name);
                            }
                        }
                    }
                    KeyCode::Backspace => {
                        if let Some(s) = &mut self.agent_creating {
                            s.pop();
                        }
                    }
                    KeyCode::Char(c)
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' =>
                    {
                        if let Some(s) = &mut self.agent_creating
                            && s.len() < 32
                        {
                            s.push(c);
                        }
                    }
                    _ => {}
                }
                return;
            }
            let n = self.agents.len();
            match key.code {
                KeyCode::Up if n > 0 => {
                    self.agents_selected = (self.agents_selected + n - 1) % n;
                }
                KeyCode::Down if n > 0 => {
                    self.agents_selected = (self.agents_selected + 1) % n;
                }
                KeyCode::Enter if n > 0 => {
                    let agent = self.agents[self.agents_selected.min(n - 1)].clone();
                    self.config.active_agent = if agent.is_main() {
                        String::new()
                    } else {
                        agent.name.clone()
                    };
                    if self.persist() {
                        self.push_line(
                            "info",
                            format!("Agent: {}", agent.name),
                            LineKind::Info,
                        );
                    }
                }
                KeyCode::Char('n') => self.agent_creating = Some(String::new()),
                KeyCode::Char('d') => {
                    if let Some(agent) = self.agents.get(self.agents_selected).cloned() {
                        match &agent.source {
                            Some(path) => {
                                match std::fs::remove_file(path) {
                                    Ok(()) => {
                                        self.agents = load_agents();
                                        if self.agents_selected >= self.agents.len() {
                                            self.agents_selected =
                                                self.agents.len().saturating_sub(1);
                                        }
                                        self.status = format!("Deleted agent {}.", agent.name);
                                    }
                                    Err(err) => {
                                        self.status = format!("Delete failed: {err}");
                                    }
                                }
                            }
                            None => {
                                self.status = "Built-in main agent cannot be deleted.".to_string();
                            }
                        }
                    }
                }
                KeyCode::Char('r') => {
                    self.agents = load_agents();
                    if self.agents_selected >= self.agents.len() {
                        self.agents_selected = self.agents.len().saturating_sub(1);
                    }
                    self.status = "Agents reloaded.".to_string();
                }
                KeyCode::Tab if n > 0 => {
                    self.agents_selected = (self.agents_selected + 1) % n;
                }
                KeyCode::BackTab if n > 0 => {
                    self.agents_selected = (self.agents_selected + n - 1) % n;
                }
                KeyCode::Esc => self.agents_open = false,
                _ => {}
            }
            return;
        }

        // Skills modal owns the keyboard while open.
        if self.skills_open {
            let n = self.skills.len();
            match key.code {
                KeyCode::Up if n > 0 => {
                    self.skills_selected = (self.skills_selected + n - 1) % n;
                }
                KeyCode::Down if n > 0 => {
                    self.skills_selected = (self.skills_selected + 1) % n;
                }
                KeyCode::Enter | KeyCode::Char(' ') if n > 0 => {
                    let id = self.skills[self.skills_selected.min(n - 1)].id.clone();
                    if let Some(pos) = self.config.active_skills.iter().position(|s| *s == id) {
                        self.config.active_skills.remove(pos);
                    } else {
                        self.config.active_skills.push(id);
                    }
                    let _ = self.persist();
                }
                KeyCode::Char('r') => {
                    self.skills = load_skills();
                    if self.skills_selected >= self.skills.len() {
                        self.skills_selected = self.skills.len().saturating_sub(1);
                    }
                }
                KeyCode::Tab if n > 0 => {
                    self.skills_selected = (self.skills_selected + 1) % n;
                }
                KeyCode::BackTab if n > 0 => {
                    self.skills_selected = (self.skills_selected + n - 1) % n;
                }
                KeyCode::Esc => self.skills_open = false,
                _ => {}
            }
            return;
        }

        // MCP modal owns the keyboard while open.
        if self.mcp_open {
            let n = self.config.mcp_servers.len();
            match key.code {
                KeyCode::Up | KeyCode::BackTab if n > 0 => {
                    self.mcp_selected = (self.mcp_selected + n - 1) % n;
                }
                KeyCode::Down | KeyCode::Tab if n > 0 => {
                    self.mcp_selected = (self.mcp_selected + 1) % n;
                }
                KeyCode::Enter if n > 0 => {
                    let cfg = self.config.mcp_servers[self.mcp_selected.min(n - 1)].clone();
                    if crate::mcp::lock_clients(&self.mcp_clients)
                        .iter()
                        .any(|c| c.name == cfg.name)
                    {
                        crate::mcp::lock_clients(&self.mcp_clients).retain(|c| c.name != cfg.name);
                        self.status = format!("MCP {} disconnected.", cfg.name);
                    } else {
                        self.status = format!("Connecting MCP {}…", cfg.name);
                        self.spawn_mcp_connect(cfg);
                    }
                }
                KeyCode::Char('d') if n > 0 => {
                    let name = self.config.mcp_servers[self.mcp_selected.min(n - 1)].name.clone();
                    self.config.mcp_servers.retain(|s| s.name != name);
                    crate::mcp::lock_clients(&self.mcp_clients).retain(|c| c.name != name);
                    if self.mcp_selected >= self.config.mcp_servers.len() {
                        self.mcp_selected = self.config.mcp_servers.len().saturating_sub(1);
                    }
                    let _ = self.persist();
                    self.status = format!("Removed MCP server {name}.");
                }
                KeyCode::Esc => self.mcp_open = false,
                _ => {}
            }
            return;
        }

        // Effort picker owns the keyboard while open.
        if let Some(sel) = self.effort_picker {
            match key.code {
                KeyCode::Up | KeyCode::Left => {
                    self.effort_picker = Some((sel + EFFORT_LEVELS.len() - 1) % EFFORT_LEVELS.len())
                }
                KeyCode::Down | KeyCode::Right => {
                    self.effort_picker = Some((sel + 1) % EFFORT_LEVELS.len())
                }
                KeyCode::Enter => {
                    self.effort_picker = None;
                    self.set_effort(EFFORT_LEVELS[sel]);
                }
                KeyCode::Tab => {
                    self.effort_picker = Some((sel + 1) % EFFORT_LEVELS.len())
                }
                KeyCode::BackTab => {
                    self.effort_picker = Some((sel + EFFORT_LEVELS.len() - 1) % EFFORT_LEVELS.len())
                }
                KeyCode::Esc => self.effort_picker = None,
                KeyCode::Char(c) if ('1'..='5').contains(&c) => {
                    let i = (c as u8 - b'1') as usize;
                    self.effort_picker = None;
                    self.set_effort(EFFORT_LEVELS[i]);
                }
                _ => {}
            }
            return;
        }

        // Model picker owns the keyboard while open.
        if self.picker.is_some() {
            let n = self.picker_visible().len();
            match key.code {
                KeyCode::Up if n > 0 => {
                    if let Some(p) = &mut self.picker {
                        p.selected = (p.selected + n - 1) % n;
                    }
                }
                KeyCode::Down if n > 0 => {
                    if let Some(p) = &mut self.picker {
                        p.selected = (p.selected + 1) % n;
                    }
                }
                KeyCode::Tab => self.picker_cycle_provider(1),
                KeyCode::BackTab => self.picker_cycle_provider(-1),
                KeyCode::Enter => self.picker_select(),
                KeyCode::Left if key.modifiers.contains(KeyModifiers::SHIFT) => {
                    self.picker_cycle_provider(-1)
                }
                KeyCode::Right if key.modifiers.contains(KeyModifiers::SHIFT) => {
                    self.picker_cycle_provider(1)
                }
                KeyCode::Esc => {
                    self.picker = None;
                    self.status = "Model picker closed.".to_string();
                }
                KeyCode::Backspace => {
                    if let Some(p) = &mut self.picker {
                        p.filter.pop();
                        p.selected = 0;
                    }
                }
                KeyCode::Char(c) => {
                    if let Some(p) = &mut self.picker {
                        p.filter.push(c);
                        p.selected = 0;
                    }
                }
                _ => {}
            }
            return;
        }

        let suggestions = self.command_suggestions();
        let arg_suggestions = self.argument_suggestions();
        match key.code {
            KeyCode::Left if key.modifiers.contains(KeyModifiers::SHIFT) => self.cycle_tab(-1),
            KeyCode::Right if key.modifiers.contains(KeyModifiers::SHIFT) => self.cycle_tab(1),
            KeyCode::Left => {
                self.cursor = self.cursor.saturating_sub(1);
            }
            KeyCode::Right => {
                let n = self.input.chars().count();
                self.cursor = (self.cursor + 1).min(n);
            }
            KeyCode::PageUp => self.scroll_by(5),
            KeyCode::PageDown => self.scroll_by(-5),
            KeyCode::Home if self.input.is_empty() => self.scroll_offset = usize::MAX / 2,
            KeyCode::Home => self.cursor = 0,
            KeyCode::End if self.input.is_empty() => self.scroll_offset = 0,
            KeyCode::End => {
                self.cursor = self.input.chars().count();
            }
            KeyCode::Up if key.modifiers.contains(KeyModifiers::SHIFT) => self.scroll_by(3),
            KeyCode::Down if key.modifiers.contains(KeyModifiers::SHIFT) => self.scroll_by(-3),
            KeyCode::Up if !arg_suggestions.is_empty() => {
                let n = arg_suggestions.len();
                let cur = self.arg_highlight.min(n - 1);
                self.arg_highlight = (cur + n - 1) % n;
            }
            KeyCode::Down if !arg_suggestions.is_empty() => {
                let n = arg_suggestions.len();
                let cur = self.arg_highlight.min(n - 1);
                self.arg_highlight = (cur + 1) % n;
            }
            KeyCode::Up if !suggestions.is_empty() => {
                let n = suggestions.len();
                let cur = self.cmd_highlight.min(n - 1);
                self.cmd_highlight = (cur + n - 1) % n;
            }
            KeyCode::Down if !suggestions.is_empty() => {
                let n = suggestions.len();
                let cur = self.cmd_highlight.min(n - 1);
                self.cmd_highlight = (cur + 1) % n;
            }
            KeyCode::Up if !self.prompt_history.is_empty() => self.history_prev(),
            KeyCode::Down if self.history_index.is_some() => self.history_next(),
            KeyCode::Tab if !arg_suggestions.is_empty() || !suggestions.is_empty() => {
                if !arg_suggestions.is_empty() {
                    let n = arg_suggestions.len();
                    let value = arg_suggestions[self.arg_highlight.min(n - 1)].value.clone();
                    self.complete_argument(&value);
                } else {
                    let n = suggestions.len();
                    let name = suggestions[self.cmd_highlight.min(n - 1)].name;
                    self.complete_command(name);
                }
            }
            KeyCode::Tab => self.cycle_tab(1),
            KeyCode::BackTab => self.cycle_tab(-1),
            KeyCode::Enter => {
                if !arg_suggestions.is_empty() {
                    let n = arg_suggestions.len();
                    let cand = &arg_suggestions[self.arg_highlight.min(n - 1)];
                    let token = self.input.split_whitespace().next().unwrap_or("");
                    let cur_arg = self.input[token.len()..].trim_start();
                    if cur_arg != cand.value {
                        let value = cand.value.clone();
                        self.complete_argument(&value);
                        return;
                    }
                } else if !suggestions.is_empty() {
                    let n = suggestions.len();
                    let spec = suggestions[self.cmd_highlight.min(n - 1)];
                    let token = self.input.split_whitespace().next().unwrap_or("");
                    if token != format!("/{}", spec.name) {
                        self.complete_command(spec.name);
                        return;
                    }
                }
                self.submit_prompt();
            }
            KeyCode::Delete => self.delete_at_cursor(),
            KeyCode::Esc => {
                if self.pending {
                    self.cancel_pending();
                } else if self.btw_pending {
                    self.cancel_btw();
                } else {
                    self.input.clear();
                    self.cursor = 0;
                    self.cmd_highlight = 0;
                    self.arg_highlight = 0;
                    self.history_index = None;
                    self.history_draft = None;
                    self.status = "Input cleared.".to_string();
                }
            }
            KeyCode::Backspace => {
                self.backspace_at_cursor();
                self.cmd_highlight = 0;
                self.arg_highlight = 0;
            }
            KeyCode::Char(c) => {
                self.insert_at_cursor(c);
                self.cmd_highlight = 0;
                self.arg_highlight = 0;
            }
            _ => {}
        }
    }

    fn on_setup_key(&mut self, key: KeyEvent, ctrl: bool) {
        if ctrl {
            return;
        }
        // Any editing action clears a stale validation error.
        if matches!(
            key.code,
            KeyCode::Char(_)
                | KeyCode::Backspace
                | KeyCode::Tab
                | KeyCode::BackTab
                | KeyCode::Up
                | KeyCode::Down
        ) {
            self.setup.error = None;
        }
        match key.code {
            KeyCode::Tab => self.switch_provider(1),
            KeyCode::BackTab => self.switch_provider(-1),
            KeyCode::Up => self.setup.field = self.setup.field.next(-1),
            KeyCode::Down => self.setup.field = self.setup.field.next(1),
            KeyCode::Enter => self.save_setup(),
            KeyCode::Esc => self.skip_setup(),
            KeyCode::Backspace => match self.setup.field {
                SetupField::Key => {
                    self.setup.key_input.pop();
                }
                SetupField::BaseUrl => {
                    self.setup.base_url_input.pop();
                }
                SetupField::Model => {
                    self.setup.model_input.pop();
                }
            },
            KeyCode::Char(c) => match self.setup.field {
                SetupField::Key => self.setup.key_input.push(c),
                SetupField::BaseUrl => self.setup.base_url_input.push(c),
                SetupField::Model => self.setup.model_input.push(c),
            },
            _ => {}
        }
    }

    fn open_setup(&mut self) {
        let kind = self.config.active_kind();
        self.open_setup_with(kind);
    }

    fn open_setup_with(&mut self, kind: ProviderKind) {
        self.setup = SetupState::from_config(&self.config, kind);
        self.mode = Mode::Setup;
    }

    fn switch_provider(&mut self, dir: i32) {
        let kinds = self.config.provider_kinds();
        self.setup.provider = self.setup.provider.cycle_in(&kinds, dir);
        let fresh = SetupState::from_config(&self.config, self.setup.provider);
        self.setup.key_input = fresh.key_input;
        self.setup.base_url_input = fresh.base_url_input;
        self.setup.model_input = fresh.model_input;
        self.setup.field = SetupField::Key;
        self.setup.error = None;
    }

    fn save_setup(&mut self) {
        let key = self.setup.key_input.trim().to_string();
        if key.is_empty() {
            self.setup.error = Some("API key cannot be empty.".to_string());
            return;
        }
        let url = self.setup.base_url_input.trim().to_string();
        if url.is_empty() {
            self.setup.error = Some("Base URL cannot be empty.".to_string());
            return;
        }
        if !url.starts_with("http://") && !url.starts_with("https://") {
            self.setup.error = Some("Base URL must start with http:// or https://".to_string());
            return;
        }
        let model = self.setup.model_input.trim().to_string();
        if model.is_empty() {
            self.setup.error = Some("Model cannot be empty (also required for Custom).".to_string());
            return;
        }

        let kind = self.setup.provider;
        if let ProviderKind::Custom(i) = kind {
            let _ = self.config.ensure_custom(i);
        }
        {
            let provider = self.config.provider_mut(kind);
            provider.api_key = key;
            provider.base_url = url;
            provider.model = model;
        }
        self.config.active_provider = kind.id().to_string();
        // Key/URL changed: any cached model list for this provider is stale.
        self.models_cache.remove(&kind);
        self.models_errors.remove(&kind);

        match Config::save(&self.config) {
            Ok(path) => {
                self.mode = Mode::Normal;
                self.status = format!("API key saved to {}", path.display());
                // Warm the real model list in the background for the picker.
                self.ensure_models_fetch(kind);
            }
            Err(err) => self.setup.error = Some(err),
        }
    }

    fn skip_setup(&mut self) {
        self.mode = Mode::Normal;
        self.status = if self.config.can_send() {
            "Setup cancelled.".to_string()
        } else {
            "Setup skipped - type /keys to add your API key later.".to_string()
        };
    }

    fn set_model(&mut self, kind: ProviderKind, model: &str) {
        let model = model.trim();
        if model.is_empty() {
            self.push_line("error", "Model name cannot be empty.".to_string(), LineKind::Error);
            return;
        }
        self.config.provider_mut(kind).model = model.to_string();
        self.config.active_provider = kind.id().to_string();
        let label = kind.label(&self.config);
        match self.config.save() {
            Ok(_) => {
                self.push_line(
                    "info",
                    format!("Model set to {model} ({label}) — saved."),
                    LineKind::Info,
                );
                self.status = format!("Model: {model}");
            }
            Err(err) => self.push_line("error", format!("Could not save: {err}"), LineKind::Error),
        }
    }

    fn execute_command(&mut self, prompt: &str) {
        let mut parts = prompt.splitn(2, char::is_whitespace);
        let name = parts.next().unwrap_or("").trim_start_matches('/');
        let arg = parts.next().unwrap_or("").trim();
        match name {
            "help" => {
                self.push_line("help", "Commands:".to_string(), LineKind::Info);
                for c in COMMANDS {
                    self.push_line(
                        "help",
                        format!("{}  —  {} ({})", c.usage, c.desc, c.name),
                        LineKind::Info,
                    );
                }
                self.push_line(
                    "help",
                    "Keys: F2 toggles mouse capture (OFF = select text and Ctrl+C to copy; Shift+drag also selects in most terminals) \u{b7} Esc cancels \u{b7} Ctrl+Q quits".to_string(),
                    LineKind::Info,
                );
                self.status = "Type / then Tab or arrows to pick a command.".to_string();
            }
            "model" => {
                if arg.is_empty() {
                    self.open_model_picker();
                } else {
                    let kind = self.config.active_kind();
                    self.set_model(kind, arg);
                }
            }
            "effort" => {
                if arg.is_empty() {
                    // Open the animated effort picker at the current level.
                    let cur = self.config.effort_level();
                    let idx = EFFORT_LEVELS
                        .iter()
                        .position(|l| *l == cur)
                        .unwrap_or(1);
                    self.effort_picker = Some(idx);
                    self.status = "Choose effort\u{2026}".to_string();
                } else {
                    match arg.to_ascii_lowercase().as_str() {
                        "low" | "medium" | "high" | "xhigh" | "max" => {
                            let level = arg.to_ascii_lowercase();
                            self.set_effort(&level);
                        }
                        _ => self.push_line(
                            "error",
                            format!("Unknown effort \"{arg}\". Usage: /effort low|medium|high|xhigh|max"),
                            LineKind::Error,
                        ),
                    }
                }
            }
            "cd" => {
                let cwd = std::env::current_dir()
                    .unwrap_or_else(|_| std::path::PathBuf::from("."));
                if arg.is_empty() {
                    self.push_line(
                        "info",
                        format!("Working directory: {}", cwd.display()),
                        LineKind::Info,
                    );
                    self.status = format!("cwd: {}", cwd.display());
                } else {
                    let target = if arg == "~" {
                        dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("~"))
                    } else if let Some(rest) = arg.strip_prefix("~/") {
                        dirs::home_dir()
                            .map(|h| h.join(rest))
                            .unwrap_or_else(|| std::path::PathBuf::from(arg))
                    } else {
                        std::path::PathBuf::from(arg)
                    };
                    match std::env::set_current_dir(&target) {
                        Ok(()) => {
                            let now = std::env::current_dir().unwrap_or(target);
                            self.push_line(
                                "info",
                                format!("Working directory: {}", now.display()),
                                LineKind::Info,
                            );
                            self.status = format!("cwd: {}", now.display());
                        }
                        Err(err) => self.push_line(
                            "error",
                            format!("cd {} failed: {err}", target.display()),
                            LineKind::Error,
                        ),
                    }
                }
            }
            "keys" => {
                self.push_line("info", "Opening API key setup…".to_string(), LineKind::Info);
                self.open_setup();
            }
            "settings" | "config" => {
                self.settings_open = true;
                self.settings_selected = 0;
                self.status = "Settings.".to_string();
            }
            "theme" => {
                if arg.is_empty() {
                    self.theme_picker = Some(self.theme_index());
                    self.status = "Choose a theme.".to_string();
                } else {
                    let name = arg.to_ascii_lowercase();
                    if crate::ui::theme_names().contains(&name.as_str()) {
                        self.set_theme(&name);
                    } else {
                        self.push_line(
                            "error",
                            format!(
                                "Unknown theme \"{arg}\". Available: {}",
                                crate::ui::theme_names().join(", ")
                            ),
                            LineKind::Error,
                        );
                    }
                }
            }
            "agents" => {
                self.agents = load_agents();
                if self.agents_selected >= self.agents.len() {
                    self.agents_selected = self.agents.len().saturating_sub(1);
                }
                self.agent_creating = None;
                self.agents_open = true;
                self.status = "Agents.".to_string();
            }
            "skills" => {
                self.skills = load_skills();
                if self.skills_selected >= self.skills.len() {
                    self.skills_selected = self.skills.len().saturating_sub(1);
                }
                self.skills_open = true;
                self.status = "Skills.".to_string();
            }
            "build" => {
                if arg.is_empty() {
                    self.push_line(
                        "error",
                        "Usage: /build <describe the app you want to build>".to_string(),
                        LineKind::Error,
                    );
                } else if self.pending {
                    self.status = "Still waiting for the previous reply…".to_string();
                } else if !self.config.can_send() {
                    self.push_line(
                        "error",
                        "No provider configured yet — opening API setup.".to_string(),
                        LineKind::Error,
                    );
                    self.open_setup();
                } else {
                    self.push_line("you", format!("/build {arg}"), LineKind::User);
                    if let Some(slot) = self.sessions.get_mut(self.active_tab)
                        && slot.title == "new chat"
                    {
                        slot.title = truncate(arg, 24);
                    }
                    let kind = self.config.active_kind();
                    let api_key = self.config.provider(kind).api_key.trim().to_string();
                    let base_url = self.config.base_url(kind);
                    let (model, effort) = self.resolved_model_effort();
                    self.pending = true;
                    self.pending_kind = PendingKind::BuildImprove;
                    self.pending_since = Some(Instant::now());
                    self.request_seq = self.request_seq.wrapping_add(1);
                    let seq = self.request_seq;
                    self.status = "Improving prompt\u{2026}".to_string();
                    api::spawn_request(
                        self.api_tx.clone(),
                        seq,
                        api::PURPOSE_MAIN,
                        kind,
                        api_key,
                        base_url,
                        model,
                        effort,
                        vec![
                            Message {
                                role: Role::System,
                                content: "You are a prompt-improvement agent inside CatCode CLI, a terminal coding agent. Rewrite the user's app idea into a detailed, clear, unambiguous prompt for a coding AI that will build the app. Include the goal, core features, likely tech choices when implied, and acceptance criteria. Output ONLY the improved prompt, with no preamble and no questions.".to_string(),
                            },
                            Message { role: Role::User, content: arg.to_string() },
                        ],
                        None,
                    );
                }
            }
            "btw" => {
                if arg.is_empty() {
                    self.push_line(
                        "error",
                        "Usage: /btw <side question>".to_string(),
                        LineKind::Error,
                    );
                } else if !self.config.can_send() {
                    self.push_line(
                        "error",
                        "No provider configured yet — opening API setup.".to_string(),
                        LineKind::Error,
                    );
                    self.open_setup();
                } else {
                    self.push_line("you", format!("/btw {arg}"), LineKind::User);
                    self.spawn_btw(arg);
                }
            }
            "new" => self.new_tab(),
            "memory" => {
                let mut parts = arg.splitn(2, char::is_whitespace);
                let sub = parts.next().unwrap_or("").to_ascii_lowercase();
                let rest = parts.next().unwrap_or("").trim().to_string();
                match sub.as_str() {
                    "" => {
                        let state = if self.config.memory_enabled { "on" } else { "off" };
                        self.push_line(
                            "info",
                            format!("Memory ({} entries, {state}):", self.config.memory.len()),
                            LineKind::Info,
                        );
                        let facts = self.config.memory.clone();
                        for (i, fact) in facts.iter().enumerate() {
                            self.push_line("info", format!("{}. {fact}", i + 1), LineKind::Info);
                        }
                        self.status = format!("Memory: {} entries ({state}).", self.config.memory.len());
                    }
                    "add" if !rest.is_empty() => {
                        if !self.config.memory.contains(&rest) {
                            self.config.memory.push(rest.clone());
                            if self.persist() {
                                self.push_line("info", format!("Remembered: {rest}"), LineKind::Info);
                            }
                        }
                    }
                    "forget" if !rest.is_empty() => {
                        let removed = if let Ok(n) = rest.parse::<usize>() {
                            if n >= 1 && n <= self.config.memory.len() {
                                Some(self.config.memory.remove(n - 1))
                            } else {
                                None
                            }
                        } else if let Some(pos) = self.config.memory.iter().position(|f| *f == rest) {
                            Some(self.config.memory.remove(pos))
                        } else {
                            None
                        };
                        match removed {
                            Some(fact) => {
                                if self.persist() {
                                    self.push_line("info", format!("Forgotten: {fact}"), LineKind::Info);
                                }
                            }
                            None => self.push_line(
                                "error",
                                format!("No memory entry \"{rest}\" (use /memory to list)."),
                                LineKind::Error,
                            ),
                        }
                    }
                    "clear" => {
                        self.config.memory.clear();
                        if self.persist() {
                            self.push_line("info", "Memory cleared.".to_string(), LineKind::Info);
                        }
                    }
                    "on" => {
                        self.config.memory_enabled = true;
                        if self.persist() {
                            self.push_line("info", "Memory on.".to_string(), LineKind::Info);
                        }
                    }
                    "off" => {
                        self.config.memory_enabled = false;
                        if self.persist() {
                            self.push_line("info", "Memory off (kept in config, not sent).".to_string(), LineKind::Info);
                        }
                    }
                    _ => self.push_line(
                        "error",
                        "Usage: /memory [add <fact>|forget <n|fact>|clear|on|off]".to_string(),
                        LineKind::Error,
                    ),
                }
            }
            "update" => {
                self.start_update();
            }
            "system" => {
                let lower = arg.to_ascii_lowercase();
                if arg.is_empty() {
                    let custom = !self.config.system_prompt.trim().is_empty();
                    let src = if custom { "custom" } else { "built-in default" };
                    self.push_line(
                        "info",
                        format!("System prompt ({src}):\n{}", self.config.effective_system_prompt()),
                        LineKind::Info,
                    );
                    self.push_line(
                        "info",
                        "Change it with /system set <text>, or /system reset for the built-in default.".to_string(),
                        LineKind::Info,
                    );
                } else if lower.starts_with("set ") {
                    let text = arg[4..].trim();
                    if text.is_empty() {
                        self.push_line("error", "Usage: /system set <prompt text>".to_string(), LineKind::Error);
                    } else {
                        self.config.system_prompt = text.to_string();
                        if self.persist() {
                            self.push_line("info", "System prompt updated. It applies from the next message.".to_string(), LineKind::Info);
                        }
                    }
                } else if lower == "reset" {
                    self.config.system_prompt.clear();
                    if self.persist() {
                        self.push_line("info", "System prompt reset to the built-in default.".to_string(), LineKind::Info);
                    }
                } else {
                    self.push_line("error", "Usage: /system [set <text>|reset]".to_string(), LineKind::Error);
                }
            }
            "clear" => {
                self.history.clear();
                self.lines.clear();
                if let Some(slot) = self.sessions.get_mut(self.active_tab) {
                    slot.history.clear();
                    slot.lines.clear();
                }
                self.status = "Conversation cleared.".to_string();
            }
            "mcp" => {
                let mut parts = arg.splitn(2, char::is_whitespace);
                let sub = parts.next().unwrap_or("").to_ascii_lowercase();
                let rest = parts.next().unwrap_or("").trim().to_string();
                match sub.as_str() {
                    "" => {
                        self.mcp_open = true;
                        if self.mcp_selected >= self.config.mcp_servers.len() {
                            self.mcp_selected = self.config.mcp_servers.len().saturating_sub(1);
                        }
                        self.status = "MCP servers.".to_string();
                    }
                    "add" => {
                        let mut toks = rest.split_whitespace();
                        if let (Some(name), Some(command)) = (toks.next(), toks.next()) {
                            let cfg = crate::config::McpServerConfig {
                                name: name.to_string(),
                                command: command.to_string(),
                                args: toks.map(|s| s.to_string()).collect(),
                            };
                            if let Some(existing) =
                                self.config.mcp_servers.iter_mut().find(|s| s.name == cfg.name)
                            {
                                existing.command = cfg.command.clone();
                                existing.args = cfg.args.clone();
                            } else {
                                self.config.mcp_servers.push(cfg.clone());
                            }
                            if self.persist() {
                                self.push_line(
                                    "info",
                                    format!("MCP server {} saved \u{2014} connecting\u{2026}", cfg.name),
                                    LineKind::Info,
                                );
                                self.spawn_mcp_connect(cfg);
                            }
                        } else {
                            self.push_line(
                                "error",
                                "Usage: /mcp add <name> <command> [args...] (args split on spaces, no quoting)".to_string(),
                                LineKind::Error,
                            );
                        }
                    }
                    "remove" => {
                        let name = rest.split_whitespace().next().unwrap_or("");
                        if name.is_empty() {
                            self.push_line("error", "Usage: /mcp remove <name>".to_string(), LineKind::Error);
                        } else {
                            self.config.mcp_servers.retain(|s| s.name != name);
                            crate::mcp::lock_clients(&self.mcp_clients).retain(|c| c.name != name);
                            if self.persist() {
                                self.push_line("info", format!("MCP server {name} removed."), LineKind::Info);
                            }
                        }
                    }
                    "list" => {
                        if self.config.mcp_servers.is_empty() {
                            self.push_line(
                                "info",
                                "No MCP servers configured. Add one: /mcp add <name> <command> [args...]".to_string(),
                                LineKind::Info,
                            );
                        } else {
                            let servers = self.config.mcp_servers.clone();
                            for s in &servers {
                                self.push_line(
                                    "info",
                                    format!("{}: {} {}", s.name, s.command, s.args.join(" ")),
                                    LineKind::Info,
                                );
                            }
                        }
                    }
                    "tools" => {
                        let tools: Vec<(String, String, String)> = {
                            let guard = crate::mcp::lock_clients(&self.mcp_clients);
                            guard
                                .iter()
                                .flat_map(|c| {
                                    c.tools.iter().map(move |t| {
                                        (c.name.clone(), t.name.clone(), t.description.clone())
                                    })
                                })
                                .collect()
                        };
                        if tools.is_empty() {
                            self.push_line("info", "No MCP servers connected.".to_string(), LineKind::Info);
                        } else {
                            for (server, tool, desc) in &tools {
                                self.push_line(
                                    "info",
                                    format!("{server}__{tool} \u{2014} {}", truncate(desc, 60)),
                                    LineKind::Info,
                                );
                            }
                        }
                    }
                    _ => self.push_line(
                        "error",
                        "Usage: /mcp [add <name> <cmd>...|remove <name>|list|tools]".to_string(),
                        LineKind::Error,
                    ),
                }
            }
            "rewind" => self.rewind(),
            "fork" => self.fork_tab(),
            "focus" => {
                self.focus_mode = !self.focus_mode;
                self.push_line(
                    "info",
                    format!("Focus mode {}.", if self.focus_mode { "on" } else { "off" }),
                    LineKind::Info,
                );
            }
            "customadd" => {
                let mut toks = arg.split_whitespace();
                if let Some(name) = toks.next() {
                    let url = toks.next().unwrap_or("").to_string();
                    let idx = self.config.providers.customs.len();
                    self.config.providers.customs.push(crate::config::Provider {
                        name: name.to_string(),
                        base_url: url,
                        ..Default::default()
                    });
                    if self.persist() {
                        self.push_line(
                            "info",
                            format!("Custom provider {name} added \u{2014} fill in its key and model."),
                            LineKind::Info,
                        );
                        self.open_setup_with(ProviderKind::Custom(idx));
                    }
                } else {
                    self.push_line(
                        "error",
                        "Usage: /customadd <name> [base_url]".to_string(),
                        LineKind::Error,
                    );
                }
            }
            "erase" => self.open_reset(),
            "quit" => {
                self.should_quit = true;
            }
            _ => {
                self.push_line(
                    "error",
                    format!("Unknown command \"/{name}\" — type /help."),
                    LineKind::Error,
                );
                self.status = format!("Unknown command: /{name}");
            }
        }
    }

    fn submit_prompt(&mut self) {
        let prompt = self.input.trim().to_string();
        if prompt.is_empty() {
            self.status = "Type a prompt first.".to_string();
            return;
        }
        if self.prompt_history.last() != Some(&prompt) {
            self.prompt_history.push(prompt.clone());
            while self.prompt_history.len() > 200 {
                self.prompt_history.remove(0);
            }
        }
        self.history_index = None;
        self.history_draft = None;
        // A new submission finishes any reveal still in progress first.
        self.flush_streaming();
        if prompt.starts_with('/') {
            self.input.clear();
            self.cursor = 0;
            self.cmd_highlight = 0;
            self.execute_command(&prompt);
            return;
        }
        if self.pending {
            self.status = "Still waiting for the previous reply…".to_string();
            return;
        }
        if !self.config.can_send() {
            self.push_line(
                "error",
                "No provider configured yet — opening API setup (Ctrl+K).".to_string(),
                LineKind::Error,
            );
            self.status = "No API key / model configured. Use /keys to set up.".to_string();
            self.open_setup();
            return;
        }

        self.history.push(Message {
            role: Role::User,
            content: prompt.clone(),
        });
        self.push_line("you", prompt.clone(), LineKind::User);
        let needs_title = self
            .sessions
            .get(self.active_tab)
            .map(|s| s.title == "new chat")
            .unwrap_or(false);
        if needs_title {
            // Placeholder from the prompt itself; the title agent replaces
            // it asynchronously when its reply arrives.
            if let Some(slot) = self.sessions.get_mut(self.active_tab) {
                slot.title = truncate(&prompt, 24);
            }
            self.spawn_title(&prompt);
        }
        self.maybe_remember(&prompt);
        self.input.clear();
        self.cursor = 0;
        self.scroll_offset = 0;
        self.spawn_chat_request(false);
    }
}

/// Folder completions for `/cd <partial-path>`:
/// lists subdirectories of the directory part typed so far, plus `.`/`..`.
/// Supports relative paths, `~`, `~/…`, and Windows separators.
fn complete_path(arg: &str) -> Vec<ArgSuggestion> {
    if arg == "~" {
        return vec![ArgSuggestion {
            label: "~/".to_string(),
            value: "~/".to_string(),
            desc: "home".to_string(),
        }];
    }
    let sep = arg.rfind(|c| c == '/' || c == '\\');
    let (dir_part, prefix, base): (&str, &str, &str) = match sep {
        Some(i) => (&arg[..i], &arg[i + 1..], &arg[..i + 1]),
        None => ("", arg, ""),
    };
    let resolved: std::path::PathBuf = if dir_part.is_empty() {
        if base.is_empty() {
            std::path::PathBuf::from(".")
        } else {
            std::path::PathBuf::from(base) // arg started with a separator (root)
        }
    } else if dir_part == "~" {
        dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("~"))
    } else if let Some(rest) = dir_part
        .strip_prefix("~/")
        .or_else(|| dir_part.strip_prefix("~\\"))
    {
        dirs::home_dir()
            .map(|h| h.join(rest))
            .unwrap_or_else(|| std::path::PathBuf::from(dir_part))
    } else {
        std::path::PathBuf::from(dir_part)
    };

    let mut out: Vec<ArgSuggestion> = Vec::new();
    let push = |out: &mut Vec<ArgSuggestion>, name: &str| {
        out.push(ArgSuggestion {
            label: format!("{name}/"),
            value: format!("{base}{name}/"),
            desc: String::new(),
        });
    };
    for special in [".", ".."] {
        if special.starts_with(prefix) {
            if special == ".." && resolved.parent().is_none() {
                continue;
            }
            push(&mut out, special);
        }
    }
    if let Ok(rd) = std::fs::read_dir(&resolved) {
        let needle = prefix.to_ascii_lowercase();
        let mut dirs: Vec<String> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.is_dir() {
                    Some(e.file_name().to_string_lossy().to_string())
                } else {
                    None
                }
            })
            .filter(|n| needle.is_empty() || n.to_ascii_lowercase().starts_with(needle.as_str()))
            .collect();
        dirs.sort_by_key(|n| n.to_ascii_lowercase());
        for name in dirs {
            push(&mut out, &name);
        }
    }
    // Confirmation entry: accepting it leaves the path exactly as typed,
    // so Enter executes `/cd <path>` instead of completing further.
    out.push(ArgSuggestion {
        label: "OK".to_string(),
        value: arg.to_string(),
        desc: "confirm this folder".to_string(),
    });
    out
}

/// Extract files from a `/build` reply: `### path` (or `## path` / `File: path`)
/// headings followed shortly by a fenced code block.
fn extract_files(text: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<(String, String)> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim();
        let clean_path = |raw: &str| -> String {
            let p = raw.trim();
            let p = p.strip_prefix("File:").unwrap_or(p).trim();
            let p = p.trim_matches(|c| c == '`' || c == '*').trim();
            p.trim_end_matches(':').trim().to_string()
        };
        let heading_path: Option<String> = if t.starts_with('#') {
            let p = clean_path(t.trim_start_matches('#'));
            if p.contains('/') || p.contains('.') {
                Some(p)
            } else {
                None
            }
        } else if t.starts_with("File:") {
            Some(clean_path(t))
        } else {
            // Bare path line, e.g. "src/main.rs:" or "`src/main.rs`".
            let p = clean_path(t);
            if !p.is_empty()
                && !p.chars().any(|c| c.is_whitespace())
                && (p.contains('/') || p.contains('.'))
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
            {
                Some(p)
            } else {
                None
            }
        };
        if let Some(path) = heading_path.filter(|p| !p.is_empty()) {
            // The opening fence should be within the next few lines.
            let mut fence: Option<usize> = None;
            let mut j = i + 1;
            while j < lines.len() && j <= i + 6 {
                if lines[j].trim_start().starts_with("```") {
                    fence = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(mut k) = fence {
                k += 1;
                let mut content = String::new();
                while k < lines.len() && !lines[k].trim_start().starts_with("```") {
                    content.push_str(lines[k]);
                    content.push('\n');
                    k += 1;
                }
                out.push((path, content));
                i = k + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Write one extracted file under the working directory, rejecting absolute
/// paths and `..` escapes.
fn sanitize_build_path(rel: &str) -> Result<std::path::PathBuf, String> {
    let cleaned = rel.replace('\\', "/");
    if cleaned.starts_with('/') || cleaned.contains(':') {
        return Err("absolute paths are not allowed".to_string());
    }
    let mut target = std::path::PathBuf::new();
    for part in cleaned.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err("path escapes the working directory".to_string());
        }
        target.push(part);
    }
    if target.as_os_str().is_empty() {
        return Err("empty path".to_string());
    }
    Ok(target)
}

fn write_build_file(rel: &str, content: &str) -> Result<std::path::PathBuf, String> {
    let target = sanitize_build_path(rel)?;
    let cwd = std::env::current_dir().map_err(|e| format!("cwd: {e}"))?;
    let abs = cwd.join(&target);
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    std::fs::write(&abs, content).map_err(|e| format!("write {}: {e}", abs.display()))?;
    Ok(abs)
}

/// Sliding window for text that doesn't fit: if it fits, returned as-is;
/// otherwise a `width`-char window cycles through it forever (with a
/// ` ··· ` separator), advancing every 300ms.
pub fn marquee_text(text: &str, width: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= width || width == 0 {
        return text.to_string();
    }
    let mut cycle: Vec<char> = chars.clone();
    cycle.extend(" \u{b7}\u{b7}\u{b7} ".chars());
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let offset = ((ms / 300) as usize) % cycle.len();
    (0..width)
        .map(|i| cycle[(offset + i) % cycle.len()])
        .collect()
}

/// Clean an AI-generated tab title: first line, no surrounding quotes.
fn sanitize_title(text: &str) -> String {
    let first = text.lines().next().unwrap_or("").trim();
    let cleaned = first.trim_matches(|c| c == '"' || c == '\'' || c == '`' || c == '.').trim();
    cleaned.chars().take(28).collect()
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let head: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{head}\u{2026}")
}
